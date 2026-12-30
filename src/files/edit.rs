// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Changes what is in a ZIP. A new one is written beside it, with what stays
//! copied as it is, and checked; only then does it take the old one's place,
//! which goes into the Recycle Bin. So it can be taken back, and nothing that
//! happens on the way costs a file.

use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use windows::Win32::Foundation::HWND;

use super::archive::{self, Counted, Done, Fail, Level, Progress};
use super::bin;
use super::ops::{self, Op, Undo};

/// What is to be different in a ZIP.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Edit {
    pub archive: PathBuf,
    /// The folder in it that `add` goes to, with `/`; nothing at its top.
    pub folder: String,
    pub add: Vec<PathBuf>,
    /// These files and folders in it, by their whole names.
    pub remove: BTreeSet<String>,
}

/// Whether what is in this archive can be changed: a ZIP, all of it in one file.
pub fn may_change(archive: &Path) -> bool {
    let end = archive.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    ["zip", "cbz"].contains(&end.as_str())
}

/// A name with `/`, without one at its end.
fn whole_name(name: &str) -> String {
    name.replace('\\', "/").trim_end_matches('/').to_string()
}

/// The same in small letters: where Windows would see one file.
fn plain(name: &str) -> String {
    whole_name(name).to_lowercase()
}

fn is_in(name: &str, folder: &str) -> bool {
    name == folder || name.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

/// Does it. `owner`: the window Windows' questions belong to.
pub fn change(edit: &Edit, owner: Option<HWND>, progress: &Progress) -> Done<ops::Done> {
    let archive = edit.archive.as_path();
    if !archive::is_zip(archive) && std::fs::metadata(archive)?.len() > 22 {
        return Err(Fail::Other("Only a ZIP can be changed. Unpack this one, then pack it again.".into()));
    }
    if super::eat::is_begun(archive) {
        return Err(Fail::Other(archive::BEGUN.into()));
    }
    let dir = archive.parent().unwrap_or(Path::new(""));
    let new = archive::unused(dir, &format!("{}.changing", archive::stem(archive)), ".zip");
    let replaced = write(edit, &new, progress).map_err(archive::plain).inspect_err(|_| drop(std::fs::remove_file(&new)))?;
    if let Ok(zone) = std::fs::read(format!("{}:Zone.Identifier", archive.display())) {
        let _ = archive::note(&new, &zone);
    }
    // From here on it is finished, whatever is pressed.
    let quiet = Progress::default();
    let binned = ops::remove(&Op::Recycle(vec![archive.to_path_buf()]), owner, &quiet, |_| {});
    let gone = std::fs::symlink_metadata(archive).is_err();
    if !gone {
        let _ = std::fs::remove_file(&new);
        return Err(Fail::Other(binned.err().map_or_else(|| "The archive stayed as it was.".into(), |e| e.message())));
    }
    // The old one is away, whatever else was said: the new one is all there is.
    let undo = binned.ok().and_then(|d| d.undo);
    if let Err(e) = bin::move_there(&new, archive) {
        // The old one is in the Recycle Bin, and the new one is whole.
        return Err(Fail::Other(format!("The changed archive is called “{}” now: {}", new.file_name().unwrap_or_default().to_string_lossy(), e.message())));
    }
    let swap = |old| Undo::Both(Box::new(Undo::Remove(vec![archive.to_path_buf()])), Box::new(old));
    let trouble = (replaced > 0).then(|| format!("{} in it took the place of older ones. Undo brings those back.", crate::taskmgr::words::count(replaced, "file", "files")));
    Ok(ops::Done { whole: true, undo: undo.map(swap), trouble })
}

/// Writes the changed archive to `new` and checks it. Answers with how many
/// files took the place of older ones.
fn write(edit: &Edit, new: &Path, progress: &Progress) -> Done<usize> {
    let mut old = zip::ZipArchive::new(BufReader::with_capacity(1 << 20, File::open(&edit.archive)?))?;
    if !super::eat::is_all_listed(&mut old)? {
        return Err(Fail::Other("There is something in this ZIP that isn't in its list, so it can't be changed. Unpack it, then pack it again.".into()));
    }
    let mut jobs = archive::gather(&edit.add)?;
    for j in &mut jobs {
        j.name = if edit.folder.is_empty() { j.name.clone() } else { format!("{}/{}", edit.folder, j.name) };
    }
    let (len, more) = (std::fs::metadata(&edit.archive)?.len(), jobs.iter().map(|j| j.size).sum::<u64>());
    if archive::free_room(new.parent().unwrap_or(new)).is_some_and(|free| len + more > free) {
        return Err(Fail::NoRoom);
    }
    progress.total.store(len + 2 * more, Ordering::Relaxed);
    let coming: HashMap<String, bool> = jobs.iter().map(|j| (plain(&j.name), j.is_dir)).collect();
    // By their very names: an archive from elsewhere may have `a` and `A`.
    let going: Vec<String> = edit.remove.iter().map(|r| whole_name(r)).collect();
    let mut went = vec![false; going.len()];
    let mut out = zip::ZipWriter::new(BufWriter::with_capacity(1 << 20, File::create_new(new)?));
    out.set_raw_comment(old.comment().into())?;
    let (mut kept, mut replaced) = (Vec::new(), 0);
    for i in 0..old.len() {
        let file = old.by_index_raw(i)?;
        if file.encrypted() {
            return Err(Fail::Other("This ZIP has a password. Unpack it, then pack it again.".into()));
        }
        let whole = file.name()?.into_owned();
        let name = plain(&whole);
        if let Some(n) = going.iter().position(|g| is_in(&whole_name(&whole), g)) {
            went[n] = true;
            continue;
        }
        match coming.get(&name) {
            // A folder that is there on both sides stays one.
            Some(true) if file.is_dir() => continue,
            Some(is_dir) if *is_dir != file.is_dir() => return Err(Fail::Other(format!("“{}” is a folder on one side and a file on the other.", whole))),
            Some(_) => {
                replaced += 1;
                continue;
            }
            None => {}
        }
        kept.push((whole, file.crc32(), file.size()));
        let size = file.compressed_size() as usize;
        out.raw_copy_file(file)?;
        progress.add(size)?;
    }
    if went.contains(&false) {
        // Its name is written in letters of another kind than we take them for.
        return Err(Fail::Other("One of these wasn't found in the archive, so nothing was changed.".into()));
    }
    archive::add_to_zip(&mut out, &jobs, Level::Normal, None, progress, new)?;
    // The folder one is in stays, also when it is empty now.
    let folder = whole_name(&edit.folder);
    if !folder.is_empty() && !going.iter().any(|g| is_in(&folder, g)) && !kept.iter().map(|k| k.0.as_str()).chain(jobs.iter().map(|j| j.name.as_str())).any(|n| is_in(&plain(n), &folder.to_lowercase())) {
        out.add_directory(edit.folder.as_str(), zip::write::SimpleFileOptions::default())?;
    }
    let file = out.finish()?.into_inner().map_err(|e| e.into_error())?;
    file.sync_all()?;
    drop(file);
    check(new, &kept, &jobs, progress)?;
    Ok(replaced)
}

/// Whether what stays is there as it was, and what is new can be read again.
fn check(new: &Path, kept: &[(String, u32, u64)], jobs: &[archive::Job], progress: &Progress) -> Done<()> {
    let bad = || Fail::Other("The changed archive wasn't right, so the old one stays.".into());
    let mut zip = zip::ZipArchive::new(BufReader::with_capacity(1 << 20, File::open(new)?))?;
    let mut there = HashMap::new();
    for i in 0..zip.len() {
        there.insert(zip.by_index_raw(i)?.name()?.into_owned(), i);
    }
    for (name, crc, size) in kept {
        let i = there.remove(name).ok_or_else(bad)?;
        let f = zip.by_index_raw(i)?;
        if (f.crc32(), f.size()) != (*crc, *size) {
            return Err(bad());
        }
    }
    for j in jobs.iter().filter(|j| !j.is_dir) {
        let i = there.remove(&j.name).ok_or_else(bad)?;
        // Reading it to its end compares it with its sum.
        let f = zip.by_index(i)?;
        if f.size() != io::copy(&mut Counted(f, progress), &mut io::sink())? {
            return Err(bad());
        }
    }
    io::sink().flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::archive::{Kind, Plan, list, pack, unpack};
    use crate::kept::TestDir;

    fn names(zip: &Path) -> Vec<String> {
        let mut all: Vec<String> = list(zip, None).unwrap().into_iter().map(|i| i.name).collect();
        all.sort();
        all
    }

    /// A ZIP of `Trip` with some files in it.
    fn trip(dir: &TestDir, password: Option<&str>) -> PathBuf {
        let from = dir.0.join("Trip");
        std::fs::create_dir_all(from.join("in/deep")).unwrap();
        for (name, text) in [("a.txt", "old a"), ("in/ছবি.txt", "picture"), ("in/deep/c.txt", "c c c")] {
            std::fs::write(from.join(name), text.repeat(500)).unwrap();
        }
        let zip = pack(&[from], &dir.0, &Plan { password: password.map(str::to_string), ..Plan::new("Trip", Kind::Zip) }, &Progress::default()).unwrap();
        std::fs::remove_dir_all(dir.0.join("Trip")).unwrap();
        zip
    }

    fn com() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
    }

    #[test]
    fn files_are_added_and_deleted_and_it_can_be_taken_back() {
        com();
        let dir = TestDir::new("edit");
        let zip = trip(&dir, None);
        let before = std::fs::read(&zip).unwrap();
        let new = dir.0.join("new");
        std::fs::create_dir_all(new.join("more")).unwrap();
        std::fs::write(new.join("A.TXT"), "new a").unwrap();
        std::fs::write(new.join("more/d.txt"), "d").unwrap();
        let edit = Edit { archive: zip.clone(), folder: "Trip".into(), add: vec![new.join("A.TXT"), new.join("more")], remove: ["Trip/in/deep".to_string()].into() };
        let done = change(&edit, None, &Progress::default()).unwrap();
        let files = |zip: &Path| names(zip).into_iter().filter(|n| n.ends_with("txt") || n.ends_with("TXT")).collect::<Vec<_>>();
        assert_eq!(files(&zip), ["Trip/A.TXT", "Trip/in/ছবি.txt", "Trip/more/d.txt"]);
        assert!(done.trouble.unwrap().starts_with("1 file"), "one took the place of an older one");
        let out = unpack(&zip, &dir.0, None, None, &Progress::default()).unwrap();
        assert_eq!((std::fs::read_to_string(out.join("A.TXT")).unwrap(), std::fs::read_to_string(out.join("in/ছবি.txt")).unwrap()), ("new a".into(), "picture".repeat(500)));
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 3, "the archive, what came out of it, and what was added");
        // Back, and once more.
        let back = ops::run(&Op::Back(done.undo.unwrap()), None).unwrap();
        assert_eq!(std::fs::read(&zip).unwrap(), before);
        let again = ops::run(&Op::Again(back.undo.unwrap()), None).unwrap();
        assert_eq!(files(&zip).len(), 3);
        ops::run(&Op::Back(again.undo.unwrap()), None).unwrap();
        assert_eq!(std::fs::read(&zip).unwrap(), before);
    }

    #[test]
    fn only_the_very_one_is_deleted() {
        com();
        let dir = TestDir::new("edit twins");
        let zip = dir.0.join("twins.zip");
        let mut out = zip::ZipWriter::new(File::create(&zip).unwrap());
        for n in ["a.txt", "A.txt", "in/a.txt"] {
            out.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            out.write_all(n.as_bytes()).unwrap();
        }
        out.finish().unwrap();
        change(&Edit { archive: zip.clone(), remove: ["a.txt".to_string()].into(), ..Edit::default() }, None, &Progress::default()).unwrap();
        assert_eq!(names(&zip), ["A.txt", "in/a.txt"]);
    }

    #[test]
    fn a_folder_stays_when_its_last_file_goes() {
        com();
        let dir = TestDir::new("edit last");
        let zip = trip(&dir, None);
        let edit = Edit { archive: zip.clone(), folder: "Trip/in/deep".into(), add: Vec::new(), remove: ["Trip/in/deep/c.txt".to_string()].into() };
        change(&edit, None, &Progress::default()).unwrap();
        assert!(names(&zip).iter().any(|n| n.trim_end_matches('/') == "Trip/in/deep") && !names(&zip).iter().any(|n| n.ends_with("c.txt")));
    }

    #[test]
    fn what_cant_be_done_leaves_everything_as_it_was() {
        com();
        let dir = TestDir::new("edit not");
        let zip = trip(&dir, Some("secret"));
        let before = std::fs::read(&zip).unwrap();
        std::fs::write(dir.0.join("x.txt"), "x").unwrap();
        std::fs::create_dir(dir.0.join("in")).unwrap();
        let edit = |zip: &Path, add: &str| Edit { archive: zip.into(), folder: "Trip".into(), add: vec![dir.0.join(add)], remove: BTreeSet::new() };
        assert!(change(&edit(&zip, "x.txt"), None, &Progress::default()).is_err(), "it has a password");
        let stopped = Progress::default();
        stopped.stop.store(true, Ordering::Relaxed);
        std::fs::remove_file(&zip).unwrap();
        let open = trip(&dir, None);
        let plain = std::fs::read(&open).unwrap();
        assert_eq!(change(&edit(&open, "x.txt"), None, &stopped), Err(Fail::Cancelled));
        // A file of the name a folder has in it.
        std::fs::remove_dir(dir.0.join("in")).unwrap();
        std::fs::write(dir.0.join("in"), "x").unwrap();
        assert!(change(&edit(&open, "in"), None, &Progress::default()).is_err());
        let not = dir.0.join("not.zip");
        std::fs::write(&not, vec![7; 4000]).unwrap();
        assert!(change(&edit(&not, "x.txt"), None, &Progress::default()).is_err());
        assert!(std::fs::read(&open).unwrap() == plain && before != plain);
        let left: BTreeSet<String> = std::fs::read_dir(&dir.0).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left, ["Trip.zip", "in", "not.zip", "x.txt"].map(String::from).into());
        assert!(may_change(Path::new("a.ZIP")) && !may_change(Path::new("a.7z")) && !may_change(Path::new("a.zip.001")));
    }
}
