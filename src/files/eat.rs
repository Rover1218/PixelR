// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Unpacks a ZIP that there is no room for beside what is in it: as soon as
//! some of its files are out, checked and on the disk itself, their part of the
//! archive is given back to the drive. In the end only the files are left. (The
//! idea is HatchZip's, Apache-2.0 or MIT; no code of it is in here.)
//!
//! It can be stopped, or the power can go, at any moment: what is out is written
//! down before its part of the archive goes, in a note on the archive itself,
//! and unpacking it again goes on from there.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, Write};
use std::ops::Range;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::SystemTime;

use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ATTRIBUTE_COMPRESSED, FILE_ATTRIBUTE_ENCRYPTED, FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_INFO, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_READ, FileDispositionInfo,
    GetFileInformationByHandle, LocalFileTimeToFileTime, SetFileInformationByHandle,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{FILE_ZERO_DATA_INFORMATION, FSCTL_SET_SPARSE, FSCTL_SET_ZERO_DATA};
use windows::Win32::System::Time::SystemTimeToFileTime;

use super::archive::{self, Counted, Done, Fail, Progress};
use super::journal;
use super::sizes::is_away;

/// The note on the archive.
const NOTE: &str = "PixelR.unpacking";
/// So much comes out before its part of the archive goes, if there is room.
const BATCH: u64 = 64 << 20;
const BATCH_FILES: usize = 256;
/// So much stays free on the drive all the time.
const MARGIN: u64 = 32 << 20;
/// NTFS gives back parts of this size, and at such places.
const STEP: u64 = 64 << 10;
/// Behind a file there may be its sum and its sizes, and nothing else.
const BETWEEN: u64 = 24;
/// What a file is called, in the new folder, until all of it is there.
const HALF: &str = "~ PixelR is unpacking.tmp";

fn note(archive: &Path) -> PathBuf {
    let mut name = archive.as_os_str().to_owned();
    name.push(format!(":{NOTE}"));
    name.into()
}

/// Whether parts of this archive are gone already.
pub fn is_begun(archive: &Path) -> bool {
    std::fs::metadata(note(archive)).is_ok()
}

/// Whether this can be tried with it: a ZIP, by its name.
pub fn may_try(archive: &Path) -> bool {
    archive.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

/// One thing in the archive.
struct One {
    index: usize,
    /// Its part of the archive: its head and what is squeezed.
    part: Range<u64>,
    size: u64,
    /// Where it goes, from the new folder on.
    to: PathBuf,
    is_dir: bool,
}

/// What was written down.
struct Begun {
    /// The folder it goes to, and the drive's own number for it: another one
    /// may have that name by now.
    root: PathBuf,
    id: u64,
    /// Which are out, with their parts of the archive: those can't be read
    /// there any more.
    out: BTreeMap<usize, Range<u64>>,
    /// How much of the note is whole.
    len: u64,
}

fn begun(archive: &Path) -> Option<Begun> {
    let text = std::fs::read(note(archive)).ok()?;
    // What was cut off while it was written isn't counted.
    let len = text.iter().rposition(|b| *b == b'\n')? + 1;
    let whole = std::str::from_utf8(&text[..len]).ok()?;
    // Another folder may have been begun since: the last one counts.
    let (root, id) = whole.lines().filter(|l| l.starts_with('[')).filter_map(|l| serde_json::from_str::<(PathBuf, u64)>(l).ok()).next_back()?;
    let part = |l: &str| {
        let mut all = l.split(' ').map(|n| n.parse::<u64>().ok());
        Some((all.next()?? as usize, all.next()??..all.next()??))
    };
    Some(Begun { root, id, out: whole.lines().filter_map(part).collect(), len: len as u64 })
}

/// How one that is out is written down.
fn line(index: usize, part: &Range<u64>) -> String {
    format!("{index} {} {}\n", part.start, part.end)
}

/// What is in it, in the order it lies there. An error where this way of
/// unpacking isn't safe: then nothing was changed. `out`: those that are out
/// already aren't looked at.
fn contents<R: io::Read + io::Seek>(zip: &mut zip::ZipArchive<R>, password: Option<&str>, out: &BTreeMap<usize, Range<u64>>) -> Done<Vec<One>> {
    let cant = |why: &str| Fail::Other(format!("This archive can't be used up while it is unpacked: {why}"));
    let (mut all, mut taken, mut locked) = (Vec::with_capacity(zip.len()), BTreeMap::new(), None);
    let end = zip.central_directory_start();
    for index in (0..zip.len()).filter(|i| !out.contains_key(i)) {
        let f = zip.by_index_raw(index)?;
        let name = f.name()?.into_owned();
        if f.is_symlink() {
            return Err(cant("there are links in it."));
        }
        if !matches!(f.compression(), zip::CompressionMethod::Stored | zip::CompressionMethod::Deflated) {
            return Err(cant("it was packed in a way only the usual unpacking knows."));
        }
        let to = archive::inside(&name).ok_or(Fail::Escapes)?;
        if let Some(before) = taken.insert(to.to_string_lossy().to_lowercase(), f.is_dir())
            && !(before && f.is_dir())
        {
            return Err(cant("two of its files have the same name."));
        }
        if f.is_dir() && f.size().max(f.compressed_size()) > 0 {
            return Err(cant("one of its folders is a file too."));
        }
        if to.components().next().is_some_and(|c| c.as_os_str().eq_ignore_ascii_case(HALF)) {
            return Err(cant("two of its files have the same name."));
        }
        if f.encrypted() && !f.is_dir() {
            locked = locked.or(Some(index));
        }
        let start = f.data_start().ok_or_else(|| cant("it doesn't say where its files are."))?;
        all.push(One { index, part: f.header_start()..start + f.compressed_size(), size: f.size(), to, is_dir: f.is_dir() });
    }
    if let Some(i) = locked {
        let password = password.ok_or(Fail::NeedsPassword)?;
        zip.by_index_decrypt(i, password.as_bytes()).map_err(|e| if matches!(e, zip::result::ZipError::InvalidPassword) { Fail::WrongPassword } else { e.into() })?;
    }
    // One that is a file here and a folder there would only be met halfway.
    let is_file = |p: &Path| taken.get(&p.to_string_lossy().to_lowercase()) == Some(&false);
    if all.iter().any(|o: &One| o.to.ancestors().skip(1).any(is_file)) {
        return Err(cant("one of its folders is a file too."));
    }
    all.sort_by_key(|o| o.part.start);
    // What was written down has to be about this very archive.
    for (i, part) in out {
        let f = zip.by_index_data(*i)?;
        if f.header_start() != part.start || part.end - part.start < f.compressed_size() {
            return Err(cant("the note on it is about another one."));
        }
    }
    let parts = all.iter().map(|o| o.part.clone()).chain(out.values().cloned()).collect();
    match laid_out(parts, end) {
        Layout::Whole => Ok(all),
        Layout::Shared => Err(cant("some of its files share a part of it.")),
        // At the end the archive is deleted: nothing in it may be unknown.
        Layout::Hidden => Err(cant("there is something in it that isn't in its list.")),
    }
}

#[derive(PartialEq, Debug)]
enum Layout {
    /// What is listed is all there is.
    Whole,
    Shared,
    /// Between or before the files there is more than their sums.
    Hidden,
}

/// How the files' parts lie in an archive whose list begins at `end`. Some
/// hold more than they list: two files of one name, more of them than can be
/// counted, or another file at the beginning.
fn laid_out(mut parts: Vec<Range<u64>>, end: u64) -> Layout {
    parts.sort_by_key(|p| p.start);
    let mut at = 0;
    for (i, p) in parts.iter().enumerate() {
        if p.start < at {
            return Layout::Shared;
        }
        if p.start - at > if i == 0 { 0 } else { BETWEEN } {
            return Layout::Hidden;
        }
        at = p.end;
    }
    let behind = if parts.is_empty() { 0 } else { BETWEEN };
    if at > end { Layout::Shared } else if end - at <= behind { Layout::Whole } else { Layout::Hidden }
}

/// Whether everything in this ZIP is in its list too.
pub fn is_all_listed<R: io::Read + io::Seek>(zip: &mut zip::ZipArchive<R>) -> Done<bool> {
    let (mut parts, end) = (Vec::with_capacity(zip.len()), zip.central_directory_start());
    for i in 0..zip.len() {
        let f = zip.by_index_raw(i)?;
        let Some(start) = f.data_start() else { return Ok(false) };
        parts.push(f.header_start()..start + f.compressed_size());
    }
    Ok(laid_out(parts, end) == Layout::Whole)
}

/// What can be given back once everything up to `done` is out: whole steps of
/// parts that lie next to each other. `all`: in the order they lie.
fn holes<'a>(all: impl Iterator<Item = &'a Range<u64>>) -> Vec<Range<u64>> {
    let mut parts: Vec<Range<u64>> = Vec::new();
    for part in all {
        match parts.last_mut() {
            Some(last) if part.start - last.end <= BETWEEN => last.end = part.end,
            _ => parts.push(part.clone()),
        }
    }
    parts.iter().map(|p| p.start.next_multiple_of(STEP)..p.end / STEP * STEP).filter(|p| p.start < p.end).collect()
}

fn on_disk(size: u64) -> u64 {
    // A little for its name too.
    size.next_multiple_of(4096) + 1024
}

/// How many are taken out before their parts go, one number for each time.
/// None: there isn't room enough even so. `free`: what is free now; `same`: the
/// archive lies on the drive the files go to.
fn batches(all: &[One], free: u64, same: bool) -> Option<Vec<usize>> {
    let (mut free, mut given, mut at, mut sizes) = (free, 0u64, 0, Vec::new());
    while at < all.len() {
        let (mut n, mut sum) = (0, 0);
        while let Some(o) = all.get(at + n) {
            let next = sum + on_disk(o.size);
            if next + MARGIN > free || (n > 0 && (next > BATCH || n == BATCH_FILES)) {
                break;
            }
            (n, sum) = (n + 1, next);
        }
        if n == 0 {
            return None;
        }
        at += n;
        free -= sum;
        if same {
            let now: u64 = holes(all[..at].iter().map(|o| &o.part)).iter().map(|h| h.end - h.start).sum();
            free += now - given;
            given = now;
        }
        sizes.push(n);
    }
    Some(sizes)
}

fn control(file: &File, code: u32, input: Option<&FILE_ZERO_DATA_INFORMATION>) -> windows::core::Result<()> {
    let (at, len) = input.map_or((None, 0), |i| (Some(std::ptr::from_ref(i).cast()), size_of_val(i) as u32));
    let mut got = 0;
    // SAFETY: the handle is open, and `input` lives as long as the call.
    unsafe { DeviceIoControl(HANDLE(file.as_raw_handle()), code, at, len, None, 0, Some(&mut got), None) }
}

fn give_back(file: &File, part: &Range<u64>) -> windows::core::Result<()> {
    control(file, FSCTL_SET_ZERO_DATA, Some(&FILE_ZERO_DATA_INFORMATION { FileOffset: part.start as i64, BeyondFinalZero: part.end as i64 }))
}

/// Whether parts of this very file can be given back, and nobody else has it
/// under another name.
fn suits(file: &File) -> Done<()> {
    let cant = |why: &str| Err(Fail::Other(format!("This archive can't be used up while it is unpacked: {why}")));
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }.map_err(|e| Fail::Other(e.message()))?;
    if info.nNumberOfLinks > 1 {
        return cant("it has a second name somewhere else.");
    }
    let odd = (FILE_ATTRIBUTE_COMPRESSED | FILE_ATTRIBUTE_ENCRYPTED | FILE_ATTRIBUTE_REPARSE_POINT).0;
    if info.dwFileAttributes & odd != 0 || is_away(info.dwFileAttributes) {
        return cant("Windows keeps it in a special way.");
    }
    // Only NTFS and ReFS can do it.
    if control(file, FSCTL_SET_SPARSE, None).is_err() {
        return cant("its drive can't give back a part of a file.");
    }
    Ok(())
}

/// A time as a ZIP has it, by the clock on the wall.
fn time_of(t: zip::DateTime) -> Option<SystemTime> {
    const TO_1970: u64 = 116_444_736_000_000_000;
    let s = windows::Win32::Foundation::SYSTEMTIME { wYear: t.year(), wMonth: t.month().into(), wDay: t.day().into(), wHour: t.hour().into(), wMinute: t.minute().into(), wSecond: t.second().into(), ..Default::default() };
    let (mut local, mut utc) = (FILETIME::default(), FILETIME::default());
    unsafe {
        SystemTimeToFileTime(&s, &mut local).ok()?;
        LocalFileTimeToFileTime(&local, &mut utc).ok()?;
    }
    let ticks = (u64::from(utc.dwHighDateTime) << 32 | u64::from(utc.dwLowDateTime)).checked_sub(TO_1970)?;
    SystemTime::UNIX_EPOCH.checked_add(std::time::Duration::from_nanos(ticks.checked_mul(100)?))
}

/// Whether the note may lead there. It came with the archive, so it may be
/// somebody else's: only a real folder beside the archive, or in the one that
/// was chosen, with no way around in its path.
fn may_go_on_in(root: &Path, archive: &Path, dir: &Path) -> bool {
    use std::path::{Component, Prefix};
    let plain = root.components().all(|c| match c {
        Component::Normal(_) | Component::RootDir => true,
        Component::Prefix(p) => matches!(p.kind(), Prefix::Disk(_) | Prefix::UNC(..)),
        _ => false,
    });
    let beside = root.parent().is_some_and(|p| p == dir || Some(p) == archive.parent());
    plain && beside && std::fs::symlink_metadata(super::folder::long(root)).is_ok_and(|m| m.is_dir() && !m.is_symlink())
}

/// Unpacks into `dir` and uses the archive up. Returns what is there now. When
/// it fails or is stopped, what is out stays, and so does the rest of the
/// archive.
pub fn unpack(archive: &Path, dir: &Path, password: Option<&str>, progress: &Progress) -> Done<PathBuf> {
    // Nobody else may write to it, or take it away, meanwhile.
    let file = File::options().access_mode(FILE_GENERIC_READ.0 | FILE_GENERIC_WRITE.0 | DELETE.0).share_mode(FILE_SHARE_READ.0).open(archive)?;
    let mut zip = zip::ZipArchive::new(BufReader::with_capacity(1 << 20, &file))?;
    let before = begun(archive);
    let mut out = before.as_ref().map(|b| b.out.clone()).unwrap_or_default();
    let left = contents(&mut zip, password, &out)?;
    progress.total.store(left.iter().map(|o| o.size).sum(), Ordering::Relaxed);
    let same = drive(archive) == drive(dir);
    let batches = batches(&left, archive::free_room(dir).unwrap_or(u64::MAX), same).ok_or(Fail::NoRoom)?;
    suits(&file)?;
    // Until here nothing was changed.
    let mut book = File::options().create(true).write(true).truncate(false).open(note(archive))?;
    // What is known stays as it is: only half a line at its end goes.
    book.set_len(before.as_ref().map_or(0, |b| b.len))?;
    book.seek(io::SeekFrom::End(0))?;
    let root = match before {
        Some(b) if b.id != 0 && may_go_on_in(&b.root, archive, dir) && journal::id_of(&b.root) == Some(b.id) => b.root,
        _ => {
            let root = archive::unused(dir, &archive::stem(archive), "");
            std::fs::create_dir(&root)?;
            let id = journal::id_of(&root).unwrap_or(0);
            book.write_all(format!("{}\n", serde_json::to_string(&(&root, id)).map_err(|e| Fail::Other(e.to_string()))?).as_bytes())?;
            root
        }
    };
    book.sync_all()?;
    // Half of a file from the last time. The folder is the very one that was
    // made for this, and nothing in the archive is called like that.
    let _ = std::fs::remove_file(super::folder::long(&root.join(HALF)));
    let zone = std::fs::read(format!("{}:Zone.Identifier", archive.display())).ok();
    let mut at = 0;
    let done = batches.iter().try_for_each(|n| {
        let batch = &left[at..at + n];
        at += n;
        for o in batch {
            take_out(&mut zip, o, &root, password, zone.as_deref(), progress)?;
        }
        // First it is known to be out, then its part goes.
        book.write_all(batch.iter().map(|o| line(o.index, &o.part)).collect::<String>().as_bytes())?;
        book.sync_all()?;
        out.extend(batch.iter().map(|o| (o.index, o.part.clone())));
        let mut parts: Vec<&Range<u64>> = out.values().collect();
        parts.sort_by_key(|p| p.start);
        for hole in holes(parts.into_iter()) {
            give_back(&file, &hole).map_err(|e| Fail::Other(e.message()))?;
        }
        Ok(())
    });
    drop((zip, book));
    match done.map_err(archive::plain) {
        Err(Fail::Cancelled) => return Err(Fail::Other(format!("Stopped. What is out is in “{}”. Unpack the archive again to go on.", name(&root)))),
        Err(why) => return Err(Fail::Other(format!("{} What is out is in “{}”, and the rest is still in the archive.", why.words(), name(&root)))),
        Ok(()) => {}
    }
    // Only its list is left of it. This very file goes, whatever has its name.
    let gone = FILE_DISPOSITION_INFO { DeleteFile: 1 };
    // SAFETY: the handle is open, and `gone` is what this call wants.
    unsafe { SetFileInformationByHandle(HANDLE(file.as_raw_handle()), FileDispositionInfo, (&raw const gone).cast(), size_of_val(&gone) as u32) }.map_err(|e| Fail::Other(e.message()))?;
    drop(file);
    Ok(archive::lift(dir, &root, archive::PATIENCE).unwrap_or(root))
}

fn name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn drive(path: &Path) -> Option<String> {
    let full = std::path::absolute(path).ok()?;
    full.components().next().map(|c| c.as_os_str().to_string_lossy().to_lowercase())
}

/// Whether the file at `there` is what `from` still has to say.
fn is_same(from: &mut impl io::Read, there: &Path, progress: &Progress) -> io::Result<bool> {
    let mut there = BufReader::with_capacity(1 << 20, File::open(there)?);
    let (mut a, mut b) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    let mut from = Counted(from, progress);
    loop {
        let n = from.read(&mut a)?;
        if n == 0 {
            // To its end, so its sum was compared too.
            return Ok(there.read(&mut b)? == 0);
        }
        if there.read_exact(&mut b[..n]).is_err() || a[..n] != b[..n] {
            return Ok(false);
        }
    }
}

/// Whether a link lies on the way from `root` to `to`: it could lead anywhere.
/// PixelR makes none itself, so one that is there was put there by somebody.
fn leads_away(root: &Path, to: &Path) -> bool {
    let mut at = root.to_path_buf();
    to.components().any(|c| {
        at.push(c);
        std::fs::symlink_metadata(super::folder::long(&at)).is_ok_and(|m| m.is_symlink())
    })
}

/// One file, whole and on the disk itself; its sum was compared.
fn take_out<R: io::Read + io::Seek>(zip: &mut zip::ZipArchive<R>, o: &One, root: &Path, password: Option<&str>, zone: Option<&[u8]>, progress: &Progress) -> Done<()> {
    let to = super::folder::long(&root.join(&o.to));
    if leads_away(root, Path::new(&o.to)) {
        return Err(Fail::Escapes);
    }
    if o.is_dir {
        return Ok(std::fs::create_dir_all(&to)?);
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut from = match password {
        Some(p) => zip.by_index_decrypt(o.index, p.as_bytes())?,
        None => zip.by_index(o.index)?,
    };
    if std::fs::symlink_metadata(&to).is_ok() {
        // It came out the last time, but that wasn't written down any more.
        return match is_same(&mut from, &to, progress)? {
            true => {
                File::options().write(true).open(&to)?.sync_all()?;
                zone.map_or(Ok(()), |z| Ok(archive::note(&root.join(&o.to), z)?))
            }
            false => Err(Fail::Other(format!("There is another “{}” in the new folder already.", name(&o.to)))),
        };
    }
    let time = from.last_modified().and_then(time_of);
    // Under a name of its own until it is whole.
    let half = super::folder::long(&root.join(HALF));
    let write = || -> Done<()> {
        let mut out = BufWriter::with_capacity(1 << 20, File::create_new(&half)?);
        if io::copy(&mut Counted(from, progress), &mut out)? != o.size {
            return Err(Fail::Other(format!("“{}” is damaged.", name(&o.to))));
        }
        let out = out.into_inner().map_err(io::IntoInnerError::into_error)?;
        if let Some(t) = time {
            let _ = out.set_modified(t);
        }
        if !archive::renamed(&half, &to, archive::PATIENCE) {
            return Err(Fail::Other(format!("There is another “{}” in the new folder already.", name(&o.to))));
        }
        // Its name is on the disk too then.
        Ok(out.sync_all()?)
    };
    let done = write();
    if done.is_err() {
        let _ = std::fs::remove_file(&half);
    } else if let Some(zone) = zone {
        archive::note(&root.join(&o.to), zone)?;
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::archive::{Kind, Level, Plan, pack};
    use crate::kept::TestDir;
    use std::collections::HashMap;
    use windows::Win32::Storage::FileSystem::GetCompressedFileSizeW;
    use windows::core::HSTRING;

    /// Bytes that can't be squeezed.
    fn noise(n: usize, seed: u32) -> Vec<u8> {
        let mut x = seed | 1;
        (0..n).map(|_| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as u8 }).collect()
    }

    fn made(dir: &TestDir, password: Option<&str>) -> (PathBuf, HashMap<PathBuf, Vec<u8>>) {
        let from = dir.0.join("from").join("Game");
        let mut all = HashMap::new();
        for i in 0..12u32 {
            let name = PathBuf::from(format!("part {}/ছবি {i}.bin", i % 3));
            let data = if i % 4 == 0 { vec![7; 900_000] } else { noise(700_000 + i as usize * 1000, i + 9) };
            std::fs::create_dir_all(from.join(&name).parent().unwrap()).unwrap();
            std::fs::write(from.join(&name), &data).unwrap();
            all.insert(name, data);
        }
        std::fs::create_dir(from.join("empty")).unwrap();
        let zip = pack(&[from.clone()], &dir.0, &Plan { level: Level::Fast, password: password.map(str::to_string), ..Plan::new("Game", Kind::Zip) }, &Progress::default()).unwrap();
        std::fs::remove_dir_all(dir.0.join("from")).unwrap();
        (zip, all)
    }

    fn is_all_there(root: &Path, all: &HashMap<PathBuf, Vec<u8>>) -> bool {
        all.iter().all(|(n, d)| std::fs::read(root.join(n)).is_ok_and(|t| t == *d)) && root.join("empty").is_dir()
    }

    fn room_of(file: &Path) -> u64 {
        u64::from(unsafe { GetCompressedFileSizeW(&HSTRING::from(file), None) })
    }

    #[test]
    fn nothing_goes_through_a_link_in_the_folder() {
        let dir = TestDir::new("eat link");
        let (root, outside) = (dir.0.join("a"), dir.0.join("outside"));
        std::fs::create_dir_all(root.join("fine")).unwrap();
        std::fs::create_dir(&outside).unwrap();
        assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(root.join("in")).arg(&outside).stdout(std::process::Stdio::null()).status().unwrap().success());
        assert!(leads_away(&root, Path::new("in/x.txt")) && leads_away(&root, Path::new("in")));
        assert!(!leads_away(&root, Path::new("fine/x.txt")) && !leads_away(&root, Path::new("new/deep/x.txt")));
    }

    #[test]
    fn a_note_from_somebody_else_leads_nowhere_else() {
        let dir = TestDir::new("eat note");
        let (archive, own, inner) = (dir.0.join("a.zip"), dir.0.join("a"), dir.0.join("a").join("b"));
        std::fs::create_dir_all(&inner).unwrap();
        assert!(may_go_on_in(&own, &archive, &dir.0) && may_go_on_in(&own, Path::new(r"D:\x.zip"), &dir.0));
        for bad in [PathBuf::from(r"C:\"), inner.join(".."), own.join(".."), inner, dir.0.clone(), PathBuf::from(r"\\.\C:\"), PathBuf::from("a")] {
            assert!(!may_go_on_in(&bad, &archive, &dir.0), "{}", bad.display());
        }
        // A link in its place.
        let link = dir.0.join("link");
        assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&own).stdout(std::process::Stdio::null()).status().unwrap().success());
        assert!(!may_go_on_in(&link, &archive, &dir.0));
    }

    #[test]
    fn everything_comes_out_and_the_archive_is_used_up() {
        for password in [None, Some("geheim ছবি")] {
            let dir = TestDir::new("eat");
            let (zip, all) = made(&dir, password);
            if password.is_some() {
                assert_eq!((unpack(&zip, &dir.0, None, &Progress::default()), unpack(&zip, &dir.0, Some("no"), &Progress::default())), (Err(Fail::NeedsPassword), Err(Fail::WrongPassword)));
                assert!(zip.exists() && !is_begun(&zip) && std::fs::read_dir(&dir.0).unwrap().count() == 1, "nothing was changed");
            }
            let out = unpack(&zip, &dir.0, password, &Progress::default()).unwrap();
            assert_eq!(out, dir.0.join("Game"));
            assert!(is_all_there(&out, &all) && !zip.exists());
            assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
        }
    }

    #[test]
    fn it_goes_on_where_it_was_stopped_and_gives_room_back_on_the_way() {
        let dir = TestDir::new("eat stop");
        let (zip, all) = made(&dir, None);
        // As if there were hardly any room: one file at a time, and stopped after some.
        let file = File::options().read(true).write(true).open(&zip).unwrap();
        let mut a = zip::ZipArchive::new(&file).unwrap();
        let list = contents(&mut a, None, &BTreeMap::new()).unwrap();
        assert!(list.windows(2).all(|w| w[0].part.end <= w[1].part.start));
        let whole = room_of(&zip);
        let root = dir.0.join("Game");
        std::fs::create_dir(&root).unwrap();
        let mut text = format!("{}\n", serde_json::to_string(&(&root, journal::id_of(&root).unwrap())).unwrap());
        // Those that could be squeezed lie anywhere: most of the files.
        let most = list.len() - 4;
        for o in &list[..most] {
            take_out(&mut a, o, &root, None, None, &Progress::default()).unwrap();
            text += &line(o.index, &o.part);
        }
        suits(&file).unwrap();
        // The last line was cut off in the middle: that one doesn't count.
        std::fs::write(note(&zip), format!("{text}1 2")).unwrap();
        for h in holes(list[..most].iter().map(|o| &o.part)) {
            give_back(&file, &h).unwrap();
        }
        drop(a);
        drop(file);
        assert!(room_of(&zip) < whole * 2 / 3, "{} of {whole}", room_of(&zip));
        // Half of a file that was being written.
        std::fs::write(root.join(HALF), "half").unwrap();
        // One is out that wasn't written down any more: stopped within a batch.
        let mut b = zip::ZipArchive::new(File::open(&zip).unwrap()).unwrap();
        take_out(&mut b, list.iter().skip(most).find(|o| !o.is_dir).unwrap(), &root, None, None, &Progress::default()).unwrap_err();
        let _ = std::fs::remove_file(root.join(HALF));
        take_out(&mut b, list.iter().skip(most).find(|o| !o.is_dir).unwrap(), &root, None, None, &Progress::default()).unwrap();
        drop(b);
        std::fs::write(root.join(HALF), "half").unwrap();
        assert!(is_begun(&zip));
        // The usual way can't do it any more, and says so.
        assert!(archive::unpack(&zip, &dir.0, None, None, &Progress::default()).is_err() && zip.exists());
        let progress = Progress::default();
        let out = unpack(&zip, &dir.0, None, &progress).unwrap();
        assert!(is_all_there(&out, &all) && !zip.exists());
        assert!(progress.total.load(Ordering::Relaxed) < all.values().map(|d| d.len() as u64).sum::<u64>(), "only the rest");
    }

    #[test]
    fn stopping_loses_nothing() {
        let dir = TestDir::new("eat stopped");
        let (zip, all) = made(&dir, None);
        let stopped = Progress::default();
        stopped.stop.store(true, Ordering::Relaxed);
        assert!(matches!(unpack(&zip, &dir.0, None, &stopped), Err(Fail::Other(w)) if w.starts_with("Stopped.")));
        assert!(zip.exists());
        let out = unpack(&zip, &dir.0, None, &Progress::default()).unwrap();
        assert!(is_all_there(&out, &all));
    }

    #[test]
    fn stopped_in_the_middle_of_a_batch_it_goes_on_and_loses_nothing() {
        let dir = TestDir::new("eat middle");
        let (zip, all) = made(&dir, None);
        // It stops itself when some of the bytes are out.
        for part in [1u64, 3, 7] {
            let progress = Progress::default();
            std::thread::scope(|s| {
                let run = s.spawn(|| unpack(&zip, &dir.0, None, &progress));
                while !run.is_finished() {
                    if progress.done.load(Ordering::Relaxed) > part * 600_000 {
                        progress.stop.store(true, Ordering::Relaxed);
                    }
                    std::thread::yield_now();
                }
            });
            if !zip.exists() {
                break;
            }
        }
        let out = if zip.exists() { unpack(&zip, &dir.0, None, &Progress::default()).unwrap() } else { dir.0.join("Game") };
        assert!(is_all_there(&out, &all) && !zip.exists());
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1, "nothing half is left");
    }

    /// A ZIP of these, stored as they are.
    fn zip_of(file: &Path, all: &[(&str, &str)]) {
        let mut out = zip::ZipWriter::new(File::create(file).unwrap());
        for (n, text) in all {
            out.start_file(*n, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).unwrap();
            out.write_all(text.as_bytes()).unwrap();
        }
        out.finish().unwrap();
    }

    #[test]
    fn odd_archives_are_refused_before_anything_is_changed() {
        let dir = TestDir::new("eat odd");
        let zip = dir.0.join("odd.zip");
        let refused = |all: &[(&str, &str)]| {
            zip_of(&zip, all);
            let before = std::fs::read(&zip).unwrap();
            let done = unpack(&zip, &dir.0, None, &Progress::default());
            assert!(std::fs::read(&zip).unwrap() == before && !is_begun(&zip) && std::fs::read_dir(&dir.0).unwrap().count() == 1, "{all:?}");
            done.is_err()
        };
        assert!(refused(&[("a", "file"), ("a/b", "in it")]) && refused(&[("x/y/z", "1"), ("X/Y", "2")]), "a folder that is a file");
        assert!(refused(&[(HALF, "mine")]) && refused(&[("../out", "1")]));
        // Its list was emptied: there is still something in it.
        zip_of(&zip, &[("a", "all there is")]);
        let mut bytes = std::fs::read(&zip).unwrap();
        let end = bytes.windows(4).rposition(|w| w == b"PK\x05\x06").unwrap();
        bytes[end + 8..end + 12].fill(0);
        std::fs::write(&zip, &bytes).unwrap();
        assert!(unpack(&zip, &dir.0, None, &Progress::default()).is_err() && std::fs::read(&zip).unwrap() == bytes);
        // One whose name is like a half one's was before is a file like any other.
        zip_of(&zip, &[("a.unpacking", "first"), ("a", "second")]);
        let out = unpack(&zip, &dir.0, None, &Progress::default()).unwrap();
        assert_eq!((std::fs::read_to_string(out.join("a.unpacking")).unwrap(), std::fs::read_to_string(out.join("a")).unwrap()), ("first".into(), "second".into()));
    }

    #[test]
    fn another_folder_of_that_name_is_left_alone() {
        let dir = TestDir::new("eat other");
        let (zip, all) = made(&dir, None);
        let stopped = Progress::default();
        stopped.stop.store(true, Ordering::Relaxed);
        assert!(unpack(&zip, &dir.0, None, &stopped).is_err());
        let first = begun(&zip).unwrap().root;
        // The user has renamed it, and made another one with files of the same names.
        std::fs::rename(&first, dir.0.join("mine")).unwrap();
        let name = all.keys().next().unwrap();
        std::fs::create_dir_all(first.join("Game").join(name).parent().unwrap()).unwrap();
        std::fs::write(first.join("Game").join(name), "my own").unwrap();
        let out = unpack(&zip, &dir.0, None, &Progress::default()).unwrap();
        assert!(is_all_there(&out, &all) && out != first);
        assert_eq!(std::fs::read_to_string(first.join("Game").join(name)).unwrap(), "my own");
    }

    #[test]
    fn what_the_list_doesnt_name_is_never_thrown_away() {
        const N: u64 = 1000;
        let of = |parts: &[(u64, u64)], end| laid_out(parts.iter().map(|p| p.0..p.1).collect(), end);
        assert_eq!(of(&[(0, 50), (66, N)], N + 24), Layout::Whole, "with their sums between");
        assert_eq!((of(&[(0, 50), (100, N)], N), of(&[(10, N)], N), of(&[(0, 50)], N)), (Layout::Hidden, Layout::Hidden, Layout::Hidden), "between, before, behind");
        assert_eq!((of(&[(0, 50), (40, N)], N), of(&[(0, N + 5)], N)), (Layout::Shared, Layout::Shared));
        // A real one with two files of the same name: only the last is listed.
        let dir = TestDir::new("eat hidden");
        let zip = dir.0.join("two.zip");
        let mut out = zip::ZipWriter::new(File::create(&zip).unwrap());
        let how = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (n, text) in [("a.txt", "the first"), ("b.txt", "the second")] {
            out.start_file(n, how).unwrap();
            out.write_all(text.as_bytes()).unwrap();
        }
        out.finish().unwrap();
        let mut bytes = std::fs::read(&zip).unwrap();
        while let Some(i) = bytes.windows(5).position(|w| w == b"b.txt") {
            bytes[i] = b'a';
        }
        std::fs::write(&zip, &bytes).unwrap();
        assert!(matches!(unpack(&zip, &dir.0, None, &Progress::default()), Err(Fail::Other(w)) if w.contains("isn't in its list")));
        assert!(std::fs::read(&zip).unwrap() == bytes && !is_begun(&zip));
        assert!(!is_all_listed(&mut zip::ZipArchive::new(File::open(&zip).unwrap()).unwrap()).unwrap());
    }

    #[test]
    fn a_damaged_file_stops_it_and_its_part_stays() {
        let dir = TestDir::new("eat damaged");
        let (zip, _) = made(&dir, None);
        let mut a = zip::ZipArchive::new(File::open(&zip).unwrap()).unwrap();
        let list = contents(&mut a, None, &BTreeMap::new()).unwrap();
        drop(a);
        let bad = list.iter().filter(|o| o.size > 600_000 && o.part.end - o.part.start > 600_000).nth(3).unwrap();
        let mut bytes = std::fs::read(&zip).unwrap();
        bytes[bad.part.start as usize + 300_000] ^= 0xFF;
        std::fs::write(&zip, &bytes).unwrap();
        assert!(matches!(unpack(&zip, &dir.0, None, &Progress::default()), Err(Fail::Other(_))));
        let left = std::fs::read(&zip).unwrap();
        assert_eq!(left.len(), bytes.len());
        assert!(left[bad.part.start as usize..bad.part.end as usize] == bytes[bad.part.start as usize..bad.part.end as usize]);
    }

    #[test]
    fn it_is_known_before_whether_there_is_room() {
        let one = |i: u64, size: u64, packed: u64| One { index: i as usize, part: i * packed..(i + 1) * packed, size, to: PathBuf::new(), is_dir: false };
        const MB: u64 = 1 << 20;
        // Ten of 100 MB each, that take 90 MB in the archive.
        let all: Vec<One> = (0..10).map(|i| one(i, 100 * MB, 90 * MB)).collect();
        assert_eq!(batches(&all, 2000 * MB, true), Some(vec![1; 10]));
        assert_eq!(batches(&all, 250 * MB, true).map(|b| b.len()), Some(10), "a tenth more each time");
        assert_eq!((batches(&all, 120 * MB, true), batches(&all, 250 * MB, false)), (None, None));
        let small: Vec<One> = (0..1000).map(|i| one(i, 1000, 900)).collect();
        assert_eq!(batches(&small, 1000 * MB, true).unwrap().iter().sum::<usize>(), 1000);
        assert!(batches(&small, 1000 * MB, true).unwrap().iter().all(|n| *n <= BATCH_FILES));
        // Only whole steps that belong to files that are out.
        assert_eq!(holes(all[..1].iter().map(|o| &o.part)), [0..90 * MB]);
        assert!(holes([STEP + 5..2 * STEP + 10].iter()).is_empty());
        assert_eq!(holes([10..3 * STEP, 4 * STEP + 1..9 * STEP, 9 * STEP + 16..10 * STEP].iter()), [STEP..3 * STEP, 5 * STEP..10 * STEP]);
    }

    #[test]
    fn a_file_with_a_second_name_is_left_alone() {
        let dir = TestDir::new("eat linked");
        let (zip, _) = made(&dir, None);
        std::fs::hard_link(&zip, dir.0.join("other.zip")).unwrap();
        let before = std::fs::read(&zip).unwrap();
        assert!(unpack(&zip, &dir.0, None, &Progress::default()).is_err());
        assert!(std::fs::read(dir.0.join("other.zip")).unwrap() == before && !dir.0.join("Game").exists());
    }
}
