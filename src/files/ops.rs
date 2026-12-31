// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Changing files: always through Windows' own engine, which asks before it
//! writes over something, shows how far it is, asks for an administrator when
//! it takes one, and puts deleted files into the Recycle Bin.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::archive::Progress;
use super::bin::{self, Binned};
use super::{erase, far, folder, journal};

use windows::Win32::Foundation::{E_FAIL, HWND};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::{
    FILEOPERATION_FLAGS, FOF_ALLOWUNDO, FOF_NOCONFIRMMKDIR, FOF_RENAMEONCOLLISION, FOF_WANTNUKEWARNING, FOFX_ADDUNDORECORD, FOFX_RECYCLEONDELETE, FOFX_SHOWELEVATIONPROMPT, FileOperation,
    IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, ILGetSize, IShellItem, SHCreateItemFromIDList, SHCreateItemFromParsingName, SHGetIDListFromObject, SIGDN_FILESYSPATH,
};
use windows::core::{HRESULT, HSTRING, PCWSTR, Ref, Result, implement};

#[derive(Clone, PartialEq, Debug)]
pub enum Op {
    Copy { files: Vec<PathBuf>, to: PathBuf },
    Move { files: Vec<PathBuf>, to: PathBuf },
    /// Into the Recycle Bin.
    Recycle(Vec<PathBuf>),
    /// For good: Windows asks first.
    Delete(Vec<PathBuf>),
    /// Each with its new name.
    Rename(Vec<(PathBuf, String)>),
    NewFolder { dir: PathBuf, name: String },
    /// An empty file.
    NewFile { dir: PathBuf, name: String },
    /// A new folder, and these go into it.
    Gather { dir: PathBuf, name: String, files: Vec<PathBuf> },
    /// The same files and folders in a second place, without taking room twice.
    Link { files: Vec<PathBuf>, to: PathBuf },
    /// Something in this folder that leads to each of them.
    Shortcut { files: Vec<PathBuf>, to: PathBuf },
    /// Takes something back.
    Back(Undo),
    /// Does again what was taken back.
    Again(Undo),
}

/// What happens to files that go to another folder.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Copy,
    Move,
    Link,
}

impl Way {
    pub fn op(self, files: Vec<PathBuf>, to: PathBuf) -> Op {
        match self {
            Way::Copy => Op::Copy { files, to },
            Way::Move => Op::Move { files, to },
            Way::Link => Op::Link { files, to },
        }
    }
}

/// Where what an operation did belongs: among what can be taken back, or among
/// what can be done again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Turn {
    New,
    Back,
    Again,
}

impl Op {
    /// The folders that have something else in them afterwards.
    pub fn folders(&self) -> Vec<PathBuf> {
        let of = |files: &[PathBuf]| files.iter().filter_map(|f| f.parent()).map(Path::to_path_buf).collect::<Vec<_>>();
        let mut all = match self {
            Op::Copy { to, .. } => vec![to.clone()],
            Op::Move { files, to } => [of(files), vec![to.clone()]].concat(),
            Op::Recycle(files) | Op::Delete(files) => of(files),
            Op::Rename(_) => Vec::new(),
            Op::NewFolder { dir, .. } | Op::NewFile { dir, .. } => vec![dir.clone()],
            Op::Gather { dir, files, .. } => [of(files), vec![dir.clone()]].concat(),
            Op::Link { to, .. } | Op::Shortcut { to, .. } => vec![to.clone()],
            Op::Back(undo) | Op::Again(undo) => undo.folders(),
        };
        all.sort();
        all.dedup();
        all
    }

    pub fn turn(&self) -> Turn {
        match self {
            Op::Back(_) => Turn::Back,
            Op::Again(_) => Turn::Again,
            _ => Turn::New,
        }
    }
}

/// Why a name can't be given to a file, in words.
pub fn bad_name(name: &str) -> Option<&'static str> {
    if name.trim().is_empty() {
        return Some("It needs a name.");
    }
    if name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*']) || name.chars().any(char::is_control) {
        return Some("A name can't have any of these: < > : \" / \\ | ? *");
    }
    // To Windows these are devices, whatever comes after the dot.
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_uppercase();
    let numbered = ["COM", "LPT"].iter().any(|d| stem.strip_prefix(d).is_some_and(|n| n.chars().count() == 1 && n.contains(['1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³'])));
    if numbered || ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) {
        return Some("Windows keeps this name for itself.");
    }
    name.ends_with(['.', ' ']).then_some("A name can't end with a dot or a space.")
}

/// A place in `dir` for something called like this: where the name is taken it gets a number.
pub fn free_place(dir: &Path, name: &str) -> PathBuf {
    let is_free = |p: &PathBuf| std::fs::symlink_metadata(folder::long(p)).is_err();
    let (stem, end) = match name.rfind('.').filter(|i| *i > 0) {
        Some(i) => name.split_at(i),
        None => (name, ""),
    };
    std::iter::once(name.to_string()).chain((2..).map(|n| format!("{stem} ({n}){end}"))).map(|n| dir.join(n)).find(is_free).unwrap_or_else(|| dir.join(name))
}

/// A second place for the same file or folder. It never goes over anything.
fn link(from: &Path, to: &Path) -> std::result::Result<PathBuf, String> {
    /// What Windows says when it is another drive, and when the drive knows no links.
    const NOT_THE_SAME_DRIVE: i32 = 17;
    const NOT_KNOWN: i32 = 1;
    let name = from.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or("A whole drive can't have a link.")?;
    let at = free_place(to, &name);
    let is_dir = std::fs::metadata(folder::long(from)).map_err(|e| e.to_string())?.is_dir();
    let made = if is_dir { junction(from, &at) } else { std::fs::hard_link(folder::long(from), folder::long(&at)) };
    match made {
        Ok(()) => Ok(at),
        Err(e) if e.raw_os_error() == Some(NOT_THE_SAME_DRIVE) => Err("A link to a file stays on the drive the file is on. For another drive take a shortcut.".into()),
        Err(e) if e.raw_os_error() == Some(NOT_KNOWN) => Err("This drive can't have links.".into()),
        Err(e) => Err(e.to_string()),
    }
}

/// A folder that leads to another one: the kind that takes no administrator.
fn junction(to: &Path, at: &Path) -> std::io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT};
    const SET_REPARSE_POINT: u32 = 0x0009_00A4;
    const MOUNT_POINT: u32 = 0xA000_0003;
    let text = to.display().to_string();
    if text.starts_with(r"\\") {
        return Err(std::io::Error::other("A folder on another computer can't have a link. Take a shortcut."));
    }
    let wide = |t: &str| t.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (real, shown) = (wide(&format!(r"\??\{text}")), wide(&text));
    // Lengths in bytes, without the nothing at each end.
    let bytes = |v: &[u16]| (v.len() * 2) as u16;
    let head: [u16; 4] = [0, bytes(&real) - 2, bytes(&real), bytes(&shown) - 2];
    let rest: Vec<u16> = head.into_iter().chain(real).chain(shown).collect();
    let mut data: Vec<u16> = vec![MOUNT_POINT as u16, (MOUNT_POINT >> 16) as u16, bytes(&rest), 0];
    data.extend(rest);
    std::fs::create_dir(folder::long(at))?;
    let set = || -> std::io::Result<()> {
        let dir = std::fs::OpenOptions::new().write(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0).open(folder::long(at))?;
        let mut got = 0;
        // SAFETY: the folder is open, and `data` is as long as is said.
        unsafe { windows::Win32::System::IO::DeviceIoControl(HANDLE(dir.as_raw_handle()), SET_REPARSE_POINT, Some(data.as_ptr().cast()), (data.len() * 2) as u32, None, 0, Some(&mut got), None) }.map_err(Into::into)
    };
    set().inspect_err(|_| {
        // Empty as it was made.
        let _ = std::fs::remove_dir(folder::long(at));
    })
}

/// Makes something new for each of these. What was made before one failed stays,
/// and can be taken back.
fn made_for_each(files: &[PathBuf], make: impl Fn(&Path) -> std::result::Result<PathBuf, String>) -> Result<Done> {
    let mut new = Vec::new();
    let mut trouble = None;
    for f in files {
        match make(f) {
            Ok(at) => new.push(at),
            Err(why) => trouble = trouble.or(Some(why)),
        }
    }
    match (new.is_empty(), trouble) {
        (true, Some(why)) => Err(windows::core::Error::new(E_FAIL, why)),
        (_, trouble) => Ok(Done { whole: trouble.is_none(), undo: (!new.is_empty()).then_some(Undo::Remove(new)), trouble }),
    }
}

fn is_whole_drive(path: &Path) -> bool {
    !far::is_far(path) && path.file_name().is_none()
}

/// Whether Windows' engine can't give these their new names: they swap them,
/// or one has a name it takes for another.
fn needs_us(pairs: &[(PathBuf, PathBuf)]) -> bool {
    let small = |p: &Path| p.display().to_string().to_lowercase();
    let old: HashSet<String> = pairs.iter().map(|(f, _)| small(f)).collect();
    pairs.iter().any(|(f, t)| folder::is_mistaken(f) || folder::is_mistaken(t) || (old.contains(&small(t)) && small(f) != small(t)))
}

/// Gives all of them their new names, or none: first out of each other's way,
/// then to where they go. Never over another one.
fn rename_all(pairs: &[(PathBuf, PathBuf)]) -> Result<()> {
    let aside: Vec<PathBuf> = pairs.iter().enumerate().map(|(i, (f, _))| f.with_file_name(format!("~renaming {i} {}", std::process::id()))).collect();
    // The steps that were done, each as from where to where.
    let mut done: Vec<(&Path, &Path)> = Vec::new();
    let steps = pairs.iter().zip(&aside).map(|((f, _), a)| (f.as_path(), a.as_path())).chain(pairs.iter().zip(&aside).map(|((_, t), a)| (a.as_path(), t.as_path())));
    for (from, to) in steps {
        if let Err(e) = bin::move_there(from, to) {
            // Somebody may have taken an old name in between. Then it is said
            // what that one is called now: it isn't lost.
            let stuck = done.iter().rev().filter(|(from, to)| bin::move_there(to, from).is_err()).last();
            let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            return Err(stuck.map_or(e.clone(), |(from, to)| windows::core::Error::new(E_FAIL, format!("{} “{}” is called “{}” now.", e.message(), name(from), name(to)))));
        }
        done.push((from, to));
    }
    Ok(())
}

fn item(path: &Path) -> Result<IShellItem> {
    if folder::is_mistaken(path) {
        // It would do it to the one beside it, whose name has no such end.
        return Err(windows::core::Error::new(E_FAIL, "Windows can't work with a name that ends with a dot or a space. Rename it first."));
    }
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }
}

/// How to take something back.
#[derive(Clone, PartialEq, Debug)]
pub enum Undo {
    /// Where each is now, and where it was.
    MoveBack(Vec<(PathBuf, PathBuf)>),
    /// What is new goes into the Recycle Bin.
    Remove(Vec<PathBuf>),
    /// Out of the Recycle Bin: Windows' own name for the thing there, and
    /// where it was.
    Restore(Vec<(Vec<u8>, PathBuf)>),
    /// The same for what we moved there ourselves.
    Unbin(Binned),
    /// These very files go into the Recycle Bin again, each with the drive's own
    /// number for it: another one that has the name by now stays.
    Rebin(Vec<(PathBuf, u64)>),
    /// The folder that was made for something goes, but only when nothing is left in it.
    Leave(PathBuf),
    /// It is made again.
    Make(PathBuf),
    /// These pictures were turned, to the right or to the left.
    Turn(Vec<PathBuf>, bool),
    Both(Box<Undo>, Box<Undo>),
}

impl Undo {
    fn folders(&self) -> Vec<PathBuf> {
        let of = |f: &PathBuf| f.parent().map(Path::to_path_buf);
        match self {
            Undo::MoveBack(all) => all.iter().flat_map(|(now, was)| [of(now), of(was)]).flatten().collect(),
            Undo::Remove(files) | Undo::Turn(files, _) => files.iter().filter_map(of).collect(),
            Undo::Leave(dir) | Undo::Make(dir) => of(dir).into_iter().collect(),
            Undo::Rebin(files) => files.iter().filter_map(|f| of(&f.0)).collect(),
            Undo::Restore(all) => all.iter().filter_map(|(_, was)| of(was)).collect(),
            Undo::Unbin(all) => all.iter().filter_map(|(_, was)| of(was)).collect(),
            Undo::Both(a, b) => [a.folders(), b.folders()].concat(),
        }
    }

    /// That these are deleted once more. None: there is nothing to say so of.
    fn rebin(files: Vec<PathBuf>) -> Option<Undo> {
        let all: Vec<(PathBuf, u64)> = files.into_iter().filter_map(|f| Some((f.clone(), journal::id_of(&f)?))).collect();
        (!all.is_empty()).then_some(Undo::Rebin(all))
    }

    fn and(self, other: Option<Undo>) -> Undo {
        match other {
            Some(o) => Undo::Both(Box::new(self), Box::new(o)),
            None => self,
        }
    }
}

/// How it went.
#[derive(Clone, PartialEq, Debug)]
pub struct Done {
    /// The user didn't stop it.
    pub whole: bool,
    /// None: it can't be taken back.
    pub undo: Option<Undo>,
    /// What went wrong with a part of it.
    pub trouble: Option<String>,
}

/// Writes down what Windows does with each file.
#[derive(Default)]
struct Notes {
    moved: Vec<(PathBuf, PathBuf)>,
    new: Vec<PathBuf>,
    recycled: Vec<(Vec<u8>, PathBuf)>,
    /// Files that were there before and are written over.
    over: Vec<PathBuf>,
}

#[implement(IFileOperationProgressSink)]
struct Sink(Arc<Mutex<Notes>>);

impl Sink {
    fn notes(&self) -> MutexGuard<'_, Notes> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn path_of(item: Ref<IShellItem>) -> Option<PathBuf> {
    let name = unsafe { item.as_ref()?.GetDisplayName(SIGDN_FILESYSPATH) }.ok()?;
    let path = unsafe { name.to_string() }.ok().map(PathBuf::from);
    unsafe { CoTaskMemFree(Some(name.0.cast())) };
    path
}

/// The shell's own name for a thing, as bytes that can be kept.
fn id_of(item: Ref<IShellItem>) -> Option<Vec<u8>> {
    unsafe {
        let id = SHGetIDListFromObject(item.as_ref()?).ok()?;
        let bytes = std::slice::from_raw_parts(id.cast::<u8>(), ILGetSize(Some(id)) as usize).to_vec();
        CoTaskMemFree(Some(id.cast()));
        Some(bytes)
    }
}

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn PostRenameItem(&self, _: u32, item: Ref<IShellItem>, _: &PCWSTR, done: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        if let (true, Some(from), Some(to)) = (done.is_ok(), path_of(item), path_of(new)) {
            self.notes().moved.push((to, from));
        }
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, item: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, done: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        if let (true, Some(from), Some(to)) = (done.is_ok(), path_of(item), path_of(new)) {
            self.notes().moved.push((to, from));
        }
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, to: Ref<IShellItem>, name: &PCWSTR) -> Result<()> {
        // One that is written over isn't new: taking the copy away again would
        // not bring the old one back.
        let name = unsafe { name.to_string() }.unwrap_or_default();
        if let Some(there) = path_of(to).map(|dir| dir.join(&name)).filter(|p| !name.is_empty() && p.exists()) {
            self.notes().over.push(there);
        }
        Ok(())
    }
    fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, done: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        if let (true, Some(new)) = (done.is_ok(), path_of(new)) {
            let mut notes = self.notes();
            if !notes.over.contains(&new) {
                notes.new.push(new);
            }
        }
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, item: Ref<IShellItem>, done: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        // Nothing new: it is gone for good.
        if let (true, Some(from), Some(id)) = (done.is_ok(), path_of(item), id_of(new)) {
            self.notes().recycled.push((id, from));
        }
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, done: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        if let (true, Some(new)) = (done.is_ok(), path_of(new)) {
            self.notes().new.push(new);
        }
        Ok(())
    }
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PreDeleteItem(&self, _: u32, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

/// Two halves of what was done, taken back one after the other.
fn both(a: &Undo, b: &Undo, run: impl Fn(&Op) -> Result<Done>) -> Result<Done> {
    let a = run(&Op::Back(a.clone()))?;
    let b = match run(&Op::Back(b.clone())) {
        Ok(b) => b,
        // What was done already can still be done the other way round.
        Err(e) => return Ok(Done { whole: false, undo: a.undo, trouble: Some(e.message()) }),
    };
    // The last is the first to be done again.
    let undo = match (b.undo, a.undo) {
        (Some(b), a) => Some(b.and(a)),
        (None, a) => a,
    };
    Ok(Done { whole: a.whole && b.whole, undo, trouble: a.trouble.or(b.trouble) })
}

/// Into the Recycle Bin again, those that are still the very same files.
fn rebinned(files: &[(PathBuf, u64)], run: impl Fn(&Op) -> Result<Done>) -> Result<Done> {
    let (same, other): (Vec<_>, Vec<_>) = files.iter().partition(|(f, id)| journal::id_of(f) == Some(*id));
    let trouble = other.first().map(|(f, _)| format!("“{}” isn't the same file any more, so it was left alone.", f.file_name().unwrap_or_default().to_string_lossy()));
    if same.is_empty() {
        return Ok(Done { whole: true, undo: None, trouble });
    }
    let done = run(&Op::Back(Undo::Remove(same.into_iter().map(|f| f.0.clone()).collect())))?;
    Ok(Done { trouble: done.trouble.or(trouble), ..done })
}

/// Deletes, the quick way where that will do and with Windows' engine what is
/// left then. `show` is told what is going on.
pub fn remove(op: &Op, owner: Option<HWND>, progress: &Progress, show: impl Fn(String)) -> Result<Done> {
    remove_so(op, owner, progress, &show)
}

fn remove_so(op: &Op, owner: Option<HWND>, progress: &Progress, show: &dyn Fn(String)) -> Result<Done> {
    let say = |files: &[PathBuf]| match files {
        [one] => show(format!("Deleting {}", one.file_name().unwrap_or_default().to_string_lossy())),
        all => show(format!("Deleting {}", crate::taskmgr::words::count(all.len(), "thing", "things"))),
    };
    // What goes with the folder it is in needn't go once more by itself.
    let tops = |files: &[PathBuf]| -> Vec<PathBuf> {
        let all: HashSet<&Path> = files.iter().map(PathBuf::as_path).collect();
        files.iter().filter(|f| !f.ancestors().skip(1).any(|a| all.contains(a))).cloned().collect()
    };
    // What is on no drive only Windows' engine can work with; and a whole drive
    // nobody deletes, which it says.
    if matches!(op, Op::Recycle(files) | Op::Delete(files) if files.iter().any(|f| far::is_far(f) || is_whole_drive(f))) {
        return run(op, owner);
    }
    let stopped = || progress.stop.load(std::sync::atomic::Ordering::Relaxed);
    match op {
        // It is the same way again, seen from the other end.
        Op::Again(undo) => remove_so(&Op::Back(undo.clone()), owner, progress, show),
        Op::Recycle(files) => {
            let files = tops(files);
            say(&files);
            let (binned, rest) = bin::recycle(&files, progress);
            let undo = (!binned.is_empty()).then_some(Undo::Unbin(binned));
            if rest.is_empty() || stopped() {
                return Ok(Done { whole: rest.is_empty(), undo, trouble: None });
            }
            match (run(&Op::Recycle(rest), owner), undo) {
                (Ok(done), Some(ours)) => Ok(Done { undo: Some(ours.and(done.undo)), ..done }),
                // What was done already can still be taken back.
                (Err(e), Some(ours)) => Ok(Done { whole: false, undo: Some(ours), trouble: Some(e.message()) }),
                (done, None) => done,
            }
        }
        Op::Back(Undo::Rebin(files)) => rebinned(files, |op| remove_so(op, owner, progress, show)),
        Op::Back(Undo::Both(a, b)) => both(a, b, |op| remove_so(op, owner, progress, show)),
        // The same way back out.
        Op::Back(Undo::Remove(files)) => {
            let there: Vec<PathBuf> = tops(files).into_iter().filter(|f| std::fs::symlink_metadata(folder::long(f)).is_ok()).collect();
            say(&there);
            let (binned, rest) = bin::recycle(&there, progress);
            let ours = (!binned.is_empty()).then_some(Undo::Unbin(binned));
            if rest.is_empty() || stopped() {
                return Ok(Done { whole: rest.is_empty(), undo: ours, trouble: None });
            }
            match (run(&Op::Back(Undo::Remove(rest)), owner), ours) {
                (Ok(done), Some(ours)) => Ok(Done { undo: Some(ours.and(done.undo)), ..done }),
                (Err(e), Some(ours)) => Ok(Done { whole: false, undo: Some(ours), trouble: Some(e.message()) }),
                (done, None) => done,
            }
        }
        Op::Delete(files) => {
            let files = tops(files);
            say(&files);
            let plan = erase::plan(&files, &progress.stop);
            let rest = erase::run(&plan, progress);
            if rest.is_empty() || stopped() { Ok(Done { whole: rest.is_empty(), undo: None, trouble: None }) } else { run(&Op::Delete(rest), owner) }
        }
        _ => run(op, owner),
    }
}

/// Does it. Takes as long as it takes: on a thread of its own, with COM ready.
/// `owner` is the window its questions belong to.
pub fn run(op: &Op, owner: Option<HWND>) -> Result<Done> {
    match op {
        Op::Again(undo) => return run(&Op::Back(undo.clone()), owner),
        Op::Back(Undo::Unbin(all)) => {
            let (trouble, back) = bin::put_back(all);
            return Ok(Done { whole: true, undo: Undo::rebin(back), trouble });
        }
        Op::Back(Undo::Rebin(files)) => return rebinned(files, |op| run(op, owner)),
        Op::Back(Undo::Leave(dir)) => {
            // Windows takes away no folder that has something in it: then it stays.
            let gone = std::fs::remove_dir(folder::long(dir)).is_ok();
            return Ok(Done { whole: gone, undo: gone.then(|| Undo::Make(dir.clone())), trouble: None });
        }
        Op::Back(Undo::Make(dir)) => {
            std::fs::create_dir(folder::long(dir))?;
            return Ok(Done { whole: true, undo: Some(Undo::Leave(dir.clone())), trouble: None });
        }
        // Nothing of them was lost: the other way round they are what they were.
        Op::Back(Undo::Turn(files, right)) => return Ok(super::turn::run(files, !right, &Progress::default())),
        Op::Back(Undo::Both(a, b)) => return both(a, b, |op| run(op, owner)),
        // A whole drive, or all that a computer shares, is never what one means.
        Op::Recycle(files) | Op::Delete(files) if files.iter().any(|f| is_whole_drive(f)) => {
            return Err(windows::core::Error::new(E_FAIL, "A whole drive can't be deleted here."));
        }
        Op::Rename(all) => {
            let pairs: Vec<(PathBuf, PathBuf)> = all.iter().map(|(f, n)| (f.clone(), f.with_file_name(n))).collect();
            if needs_us(&pairs) {
                rename_all(&pairs)?;
                return Ok(Done { whole: true, undo: Some(Undo::MoveBack(pairs.into_iter().map(|(was, now)| (now, was)).collect())), trouble: None });
            }
        }
        Op::Back(Undo::MoveBack(all)) if needs_us(all) => {
            rename_all(all)?;
            return Ok(Done { whole: true, undo: Some(Undo::MoveBack(all.iter().map(|(now, was)| (was.clone(), now.clone())).collect())), trouble: None });
        }
        Op::Link { files, to } => return made_for_each(files, |f| link(f, to)),
        Op::Shortcut { files, to } => return made_for_each(files, |f| crate::links::shortcut(f, to).map_err(|e| e.message())),
        Op::Gather { dir, name, files } => {
            let made = run(&Op::NewFolder { dir: dir.clone(), name: name.clone() }, owner)?;
            let Some(Undo::Remove(new)) = &made.undo else { return Ok(made) };
            let Some(to) = new.first().cloned() else { return Ok(made) };
            // Only while there is nothing in it.
            let leave = || drop(std::fs::remove_dir(folder::long(&to)));
            return match run(&Op::Move { files: files.clone(), to: to.clone() }, owner) {
                Ok(done) => match done.undo {
                    // First they go back, then the folder goes, if it is empty by then.
                    Some(moved) => Ok(Done { undo: Some(moved.and(Some(Undo::Leave(to)))), ..done }),
                    None => {
                        leave();
                        Ok(done)
                    }
                },
                Err(e) => {
                    leave();
                    Err(e)
                }
            };
        }
        Op::NewFile { dir, name } => {
            let file = dir.join(name);
            match std::fs::File::create_new(folder::long(&file)) {
                Ok(_) => return Ok(Done { whole: true, undo: Some(Undo::Remove(vec![file])), trouble: None }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(windows::core::Error::new(E_FAIL, format!("“{name}” is there already."))),
                // Windows asks for an administrator where it takes one.
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && std::fs::symlink_metadata(folder::long(&file)).is_err() => {}
                Err(e) => return Err(e.into()),
            }
        }
        _ => {}
    }
    let none = None::<&IFileOperationProgressSink>;
    let usual = FOF_ALLOWUNDO | FOFX_ADDUNDORECORD | FOF_NOCONFIRMMKDIR | FOFX_SHOWELEVATIONPROMPT;
    let notes = Arc::new(Mutex::new(Notes::default()));
    let sink: IFileOperationProgressSink = Sink(notes.clone()).into();
    unsafe {
        let o: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        if let Some(hwnd) = owner {
            o.SetOwnerWindow(hwnd)?;
        }
        let flags: FILEOPERATION_FLAGS = match op {
            // A copy beside its original gets a number.
            Op::Copy { files, to } if files.iter().all(|f| f.parent() == Some(to)) => usual | FOF_RENAMEONCOLLISION,
            Op::Recycle(_) | Op::Back(Undo::Remove(_)) => usual | FOFX_RECYCLEONDELETE | FOF_WANTNUKEWARNING,
            Op::Delete(_) => FOFX_SHOWELEVATIONPROMPT | FOF_WANTNUKEWARNING,
            _ => usual,
        };
        o.SetOperationFlags(flags)?;
        let cookie = o.Advise(&sink)?;
        let into = |file: &Path, to: &Path| -> Result<()> {
            let (Some(dir), Some(name)) = (to.parent(), to.file_name()) else { return Ok(()) };
            o.MoveItem(&item(file)?, &item(dir)?, &HSTRING::from(name), none)
        };
        match op {
            Op::Copy { files, to } => {
                let to = item(to)?;
                for f in files {
                    o.CopyItem(&item(f)?, &to, PCWSTR::null(), none)?;
                }
            }
            Op::Move { files, to } => {
                let to = item(to)?;
                for f in files {
                    o.MoveItem(&item(f)?, &to, PCWSTR::null(), none)?;
                }
            }
            Op::Back(Undo::Remove(files)) => {
                // One that is gone already needs no taking back.
                let there: Vec<IShellItem> = files.iter().filter_map(|f| item(f).ok()).collect();
                if there.is_empty() {
                    let _ = o.Unadvise(cookie);
                    return Ok(Done { whole: true, undo: None, trouble: None });
                }
                for i in &there {
                    o.DeleteItem(i, none)?;
                }
            }
            Op::Recycle(files) | Op::Delete(files) => {
                for f in files {
                    o.DeleteItem(&item(f)?, none)?;
                }
            }
            Op::Rename(all) => {
                for (f, n) in all {
                    o.RenameItem(&item(f)?, &HSTRING::from(n.as_str()), none)?;
                }
            }
            Op::NewFile { dir, name } => o.NewItem(&item(dir)?, 0x80, &HSTRING::from(name.as_str()), PCWSTR::null(), none)?,
            Op::NewFolder { dir, name } => o.NewItem(&item(dir)?, 0x10, &HSTRING::from(name.as_str()), PCWSTR::null(), none)?,
            // Done above.
            Op::Again(_) | Op::Back(Undo::Unbin(_) | Undo::Rebin(_) | Undo::Turn(..) | Undo::Leave(_) | Undo::Make(_) | Undo::Both(..)) | Op::Gather { .. } | Op::Link { .. } | Op::Shortcut { .. } => {}
            Op::Back(Undo::MoveBack(all)) => {
                for (now, was) in all {
                    into(now, was)?;
                }
            }
            Op::Back(Undo::Restore(all)) => {
                for (id, was) in all {
                    let (Some(dir), Some(name)) = (was.parent(), was.file_name()) else { continue };
                    // Aligned as the shell wants its lists.
                    let mut list = vec![0u32; id.len().div_ceil(4) + 1];
                    std::ptr::copy_nonoverlapping(id.as_ptr(), list.as_mut_ptr().cast::<u8>(), id.len());
                    let gone: IShellItem = SHCreateItemFromIDList(list.as_ptr().cast())?;
                    o.MoveItem(&gone, &item(dir)?, &HSTRING::from(name), none)?;
                }
            }
        }
        let done = o.PerformOperations();
        let whole = !o.GetAnyOperationsAborted().is_ok_and(|a| a.as_bool());
        let _ = o.Unadvise(cookie);
        // What was stopped by the user is no error.
        if whole {
            done?;
        }
        let notes = std::mem::take(&mut *notes.lock().unwrap_or_else(PoisonError::into_inner));
        let undo = match op {
            // What was taken back can be done again.
            Op::Back(Undo::MoveBack(_)) => (!notes.moved.is_empty()).then_some(Undo::MoveBack(notes.moved)),
            Op::Back(Undo::Remove(_)) => (!notes.recycled.is_empty()).then_some(Undo::Restore(notes.recycled)),
            Op::Back(Undo::Restore(_)) => Undo::rebin(notes.moved.into_iter().map(|(now, _)| now).collect()),
            Op::Back(_) | Op::Again(_) => None,
            Op::Copy { .. } | Op::NewFolder { .. } | Op::NewFile { .. } => (!notes.new.is_empty()).then_some(Undo::Remove(notes.new)),
            Op::Move { .. } | Op::Rename(_) => (!notes.moved.is_empty()).then_some(Undo::MoveBack(notes.moved)),
            Op::Recycle(_) => (!notes.recycled.is_empty()).then_some(Undo::Restore(notes.recycled)),
            // Those were done above.
            Op::Delete(_) | Op::Gather { .. } | Op::Link { .. } | Op::Shortcut { .. } => None,
        };
        Ok(Done { whole, undo, trouble: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    fn com() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
    }

    #[test]
    fn files_are_copied_moved_and_renamed() {
        com();
        let dir = TestDir::new("ops");
        let (a, to) = (dir.0.join("চিঠি.txt"), dir.0.join("to"));
        std::fs::write(&a, "abc").unwrap();
        assert!(ok(&Op::NewFolder { dir: dir.0.clone(), name: "to".into() }));
        assert!(ok(&Op::Copy { files: vec![a.clone()], to: to.clone() }));
        assert_eq!(std::fs::read_to_string(to.join("চিঠি.txt")).unwrap(), "abc");
        assert!(ok(&Op::Rename(vec![(a.clone(), "b.txt".into())])));
        assert!(ok(&Op::Move { files: vec![dir.0.join("b.txt")], to: to.clone() }));
        assert!(to.join("b.txt").exists() && !a.exists() && !dir.0.join("b.txt").exists());
    }

    fn ok(op: &Op) -> bool {
        run(op, None).unwrap().whole
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut all: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        all.sort();
        all
    }

    #[test]
    fn a_copy_that_is_gone_already_doesnt_keep_the_others() {
        com();
        let dir = TestDir::new("gone already");
        let (a, b) = (dir.0.join("a.txt"), dir.0.join("b.txt"));
        std::fs::write(&b, "b").unwrap();
        assert!(ok(&Op::Back(Undo::Remove(vec![a, b.clone()]))));
        assert!(!b.exists());
    }

    /// A read-only file.
    fn guarded(dir: &Path) -> PathBuf {
        let file = dir.join("guarded.txt");
        if !file.exists() {
            std::fs::write(&file, "g").unwrap();
        }
        let mut marks = std::fs::metadata(&file).unwrap().permissions();
        marks.set_readonly(true);
        std::fs::set_permissions(&file, marks).unwrap();
        file
    }

    #[test]
    fn everything_but_deleting_for_good_can_be_taken_back() {
        com();
        let dir = TestDir::new("undo");
        let to = dir.0.join("to");
        std::fs::create_dir(&to).unwrap();
        for n in ["a.txt", "b.txt", "ছবি.txt"] {
            std::fs::write(dir.0.join(n), n).unwrap();
        }
        guarded(&dir.0);
        let before = names(&dir.0);
        let files: Vec<PathBuf> = ["a.txt", "ছবি.txt"].iter().map(|n| dir.0.join(n)).collect();
        for op in [
            Op::Move { files: files.clone(), to: to.clone() },
            Op::Copy { files: files.clone(), to: to.clone() },
            Op::Rename(vec![(files[0].clone(), "new.txt".into()), (files[1].clone(), "new2.txt".into())]),
            Op::NewFolder { dir: dir.0.clone(), name: "extra".into() },
            Op::NewFile { dir: dir.0.clone(), name: "ছবি new.txt".into() },
            Op::Recycle(files.clone()),
            // With one that only Windows' engine takes.
            Op::Recycle(vec![files[0].clone(), files[1].clone(), guarded(&dir.0)]),
        ] {
            let done = remove(&op, None, &Progress::default(), |_| {}).unwrap();
            assert!(done.whole && (names(&dir.0) != before || names(&to).len() == 2), "{op:?} did something");
            let after = (names(&dir.0), names(&to));
            let quiet = |op: &Op| remove(op, None, &Progress::default(), |_| {}).unwrap();
            let back = quiet(&Op::Back(done.undo.expect("it can be taken back")));
            assert_eq!((back.whole, names(&dir.0), names(&to)), (true, before.clone(), vec![]), "after {op:?}");
            assert_eq!(std::fs::read_to_string(&files[1]).unwrap(), "ছবি.txt");
            // Done again it is as it was, and that can be taken back too.
            let again = quiet(&Op::Again(back.undo.expect("it can be done again")));
            assert_eq!((again.whole, (names(&dir.0), names(&to))), (true, after), "{op:?} again");
            let back = quiet(&Op::Back(again.undo.expect("and taken back again")));
            assert_eq!((back.whole, names(&dir.0), names(&to)), (true, before.clone(), vec![]), "after {op:?} again");
            assert_eq!(std::fs::read_to_string(&files[1]).unwrap(), "ছবি.txt");
        }
    }

    #[test]
    fn doing_a_delete_again_never_takes_another_file_with_that_name() {
        com();
        let dir = TestDir::new("redo other");
        let file = dir.0.join("X.txt");
        let quiet = |op: &Op| remove(op, None, &Progress::default(), |_| {}).unwrap();
        std::fs::write(&file, "old").unwrap();
        let gone = quiet(&Op::Recycle(vec![file.clone()])).undo.unwrap();
        let back = quiet(&Op::Back(gone.clone())).undo.unwrap();
        // Somebody puts another one in its place.
        std::fs::rename(&file, dir.0.join("kept.txt")).unwrap();
        std::fs::write(&file, "new").unwrap();
        let again = quiet(&Op::Again(back));
        assert!(again.trouble.is_some_and(|t| t.contains("X.txt")) && again.undo.is_none());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
        // What isn't in the bin any more wasn't put back, whoever has its name now.
        let undone = quiet(&Op::Back(gone));
        assert!(undone.trouble.is_some() && undone.undo.is_none(), "{undone:?}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
    }

    #[test]
    fn names_windows_keeps_for_itself_are_refused() {
        for name in ["NUL", "con", "Com1.txt", "LPT9", "aux.tar.gz"] {
            assert_eq!(bad_name(name), Some("Windows keeps this name for itself."), "{name}");
        }
        assert!(["null.txt", "com10", "console", "COM", "com0"].iter().all(|n| bad_name(n).is_none()));
    }

    #[test]
    fn a_new_file_never_takes_the_place_of_another() {
        com();
        let dir = TestDir::new("new file");
        std::fs::write(dir.0.join("there.txt"), "mine").unwrap();
        let op = Op::NewFile { dir: dir.0.clone(), name: "there.txt".into() };
        assert!(run(&op, None).unwrap_err().message().contains("there already"));
        assert_eq!(std::fs::read_to_string(dir.0.join("there.txt")).unwrap(), "mine");
    }

    #[test]
    fn a_folder_and_what_is_in_it_come_back_together() {
        com();
        let dir = TestDir::new("both");
        let top = dir.0.join("top");
        std::fs::create_dir_all(&top).unwrap();
        // As many as are moved side by side.
        let mut files: Vec<PathBuf> = (0..60).map(|i| top.join(format!("{i}.txt"))).collect();
        files.iter().for_each(|f| std::fs::write(f, "x").unwrap());
        files.push(top.clone());
        let done = remove(&Op::Recycle(files), None, &Progress::default(), |_| {}).unwrap();
        assert!(done.whole && !top.exists());
        assert_eq!(run(&Op::Back(done.undo.unwrap()), None).unwrap().trouble, None);
        assert_eq!(names(&top).len(), 60);
    }

    #[test]
    fn a_name_that_ends_in_a_dot_is_never_taken_for_the_one_beside_it() {
        com();
        let dir = TestDir::new("dots");
        let long = |n: &str| super::super::folder::long(&dir.0.join(n));
        for n in ["foo", "foo.", "foo "] {
            std::fs::write(long(n), n).unwrap();
        }
        // What we do ourselves is done to the right one.
        for (n, op) in [("foo.", Op::Recycle(vec![dir.0.join("foo.")])), ("foo ", Op::Delete(vec![dir.0.join("foo ")]))] {
            let done = remove(&op, None, &Progress::default(), |_| {}).unwrap();
            assert!(done.whole && std::fs::symlink_metadata(long(n)).is_err() && std::fs::read_to_string(long("foo")).unwrap() == "foo");
            if let Some(undo) = done.undo {
                run(&Op::Back(undo), None).unwrap();
                assert_eq!(std::fs::read_to_string(long(n)).unwrap(), n);
            }
        }
        assert!(run(&Op::Rename(vec![(dir.0.join("foo."), "foo".into())]), None).is_err(), "never over the other");
        let renamed = run(&Op::Rename(vec![(dir.0.join("foo."), "better".into())]), None).unwrap();
        assert_eq!(std::fs::read_to_string(dir.0.join("better")).unwrap(), "foo.");
        assert_eq!(run(&Op::Back(renamed.undo.unwrap()), None).unwrap().trouble, None);
        assert_eq!((std::fs::read_to_string(long("foo.")).unwrap(), std::fs::read_to_string(long("foo")).unwrap()), ("foo.".into(), "foo".into()));
        for n in ["foo.", "foo "] {
            for op in [Op::Recycle(vec![dir.0.join(n)]), Op::Delete(vec![dir.0.join(n)])] {
                std::fs::write(long(n), n).unwrap();
                // Straight to Windows' engine, as when ours leaves it.
                let done = run(&op, None);
                assert_eq!(std::fs::read_to_string(long("foo")).ok().as_deref(), Some("foo"), "{op:?}: {done:?}");
            }
        }
        for n in ["foo.", "foo "] {
            let _ = std::fs::remove_file(long(n));
        }
    }

    #[test]
    fn files_can_take_each_others_names() {
        com();
        let dir = TestDir::new("swap");
        let (a, b) = (dir.0.join("1.txt"), dir.0.join("2.txt"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        let done = run(&Op::Rename(vec![(a.clone(), "2.txt".into()), (b.clone(), "1.txt".into())]), None).unwrap();
        assert_eq!((std::fs::read_to_string(&a).unwrap(), std::fs::read_to_string(&b).unwrap()), ("b".into(), "a".into()));
        run(&Op::Back(done.undo.unwrap()), None).unwrap();
        assert_eq!((std::fs::read_to_string(&a).unwrap(), std::fs::read_to_string(&b).unwrap(), names(&dir.0).len()), ("a".into(), "b".into(), 2));
        // One name is taken: then none of them changes.
        std::fs::write(dir.0.join("3.txt"), "c").unwrap();
        let swap = vec![(a.clone(), "2.txt".to_string()), (b.clone(), "3.txt".into())];
        assert!(run(&Op::Rename(swap), None).is_err());
        assert_eq!((std::fs::read_to_string(&a).unwrap(), std::fs::read_to_string(&b).unwrap(), names(&dir.0)), ("a".into(), "b".into(), vec!["1.txt".to_string(), "2.txt".into(), "3.txt".into()]));
    }

    #[test]
    fn a_whole_drive_is_never_deleted() {
        // None of these is there, should it ever try.
        for root in [r"\\pixelr-test-nowhere\share", r"\\pixelr-test-nowhere\share\", r"Q:\"] {
            for op in [Op::Recycle(vec![root.into()]), Op::Delete(vec![root.into(), r"Q:\none\a".into()])] {
                assert!(remove(&op, None, &Progress::default(), |_| {}).unwrap_err().message().contains("whole drive"), "{op:?}");
                assert!(run(&op, None).is_err());
            }
        }
    }

    #[test]
    fn a_copy_beside_its_original_gets_a_name_of_its_own() {
        com();
        let dir = TestDir::new("twice");
        let a = dir.0.join("a.txt");
        std::fs::write(&a, "abc").unwrap();
        assert!(ok(&Op::Copy { files: vec![a.clone()], to: dir.0.clone() }));
        assert_eq!((std::fs::read_dir(&dir.0).unwrap().count(), std::fs::read_to_string(&a).unwrap()), (2, "abc".into()));
    }

    #[test]
    fn a_name_is_checked_before_windows_sees_it() {
        assert!(bad_name("a.txt").is_none() && bad_name("ছবি ১").is_none());
        for bad in ["", "  ", "a/b", "a:b", "what?", "x.", "x "] {
            assert!(bad_name(bad).is_some(), "{bad:?}");
        }
    }

    #[test]
    fn a_name_that_is_taken_gets_a_number() {
        let dir = TestDir::new("ops free");
        for n in ["a.tar.gz", "note", "note (2)", ".git"] {
            std::fs::write(dir.0.join(n), "x").unwrap();
        }
        let of = |n: &str| free_place(&dir.0, n).file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!((of("new.txt"), of("a.tar.gz"), of("note"), of(".git")), ("new.txt".into(), "a.tar (2).gz".into(), "note (3)".into(), ".git (2)".into()));
    }

    #[test]
    fn a_link_is_the_same_file_or_folder_in_a_second_place() {
        let dir = TestDir::new("ops link");
        let (from, to) = (dir.0.join("from"), dir.0.join("to"));
        std::fs::create_dir_all(from.join("Trip ছবি")).unwrap();
        std::fs::create_dir(&to).unwrap();
        std::fs::write(from.join("a.txt"), "one").unwrap();
        std::fs::write(to.join("a.txt"), "another").unwrap();
        let files = vec![from.join("a.txt"), from.join("Trip ছবি")];
        let done = run(&Op::Link { files: files.clone(), to: to.clone() }, None).unwrap();
        assert_eq!(done.undo, Some(Undo::Remove(vec![to.join("a (2).txt"), to.join("Trip ছবি")])));
        assert_eq!(std::fs::read_to_string(to.join("a.txt")).unwrap(), "another", "nothing is written over");
        std::fs::write(to.join("a (2).txt"), "two").unwrap();
        assert_eq!(std::fs::read_to_string(&files[0]).unwrap(), "two");
        std::fs::write(to.join("Trip ছবি").join("b.txt"), "x").unwrap();
        assert!(files[1].join("b.txt").exists() && std::fs::symlink_metadata(to.join("Trip ছবি")).unwrap().file_type().is_symlink());
        // Taking a link away leaves what it leads to.
        std::fs::remove_dir(to.join("Trip ছবি")).unwrap();
        assert!(files[1].join("b.txt").exists());
        let gone = run(&Op::Link { files: vec![from.join("none")], to }, None);
        assert!(gone.is_err());
    }

    #[test]
    fn files_go_into_a_new_folder_in_one_step_and_back_out_of_it() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        }
        let dir = TestDir::new("ops gather");
        let files: Vec<PathBuf> = ["a.txt", "b.txt"].iter().map(|n| dir.0.join(n)).collect();
        files.iter().for_each(|f| std::fs::write(f, "x").unwrap());
        std::fs::write(dir.0.join("c.txt"), "x").unwrap();
        let done = run(&Op::Gather { dir: dir.0.clone(), name: "Both".into(), files: files.clone() }, None).unwrap();
        let both = dir.0.join("Both");
        assert!(both.join("a.txt").exists() && both.join("b.txt").exists() && !files[0].exists() && dir.0.join("c.txt").exists());
        // Back out of it, into it again, and out once more.
        let back = run(&Op::Back(done.undo.unwrap()), None).unwrap();
        assert!(back.whole && files.iter().all(|f| f.exists()) && !both.exists());
        let again = run(&Op::Again(back.undo.unwrap()), None).unwrap();
        assert!(both.join("a.txt").exists() && both.join("b.txt").exists() && !files[1].exists());
        // Something else is in it by now: that is nobody's to take away.
        std::fs::write(both.join("mine.txt"), "mine").unwrap();
        let back = run(&Op::Back(again.undo.unwrap()), None).unwrap();
        assert!(!back.whole && back.trouble.is_none() && files.iter().all(|f| f.exists()));
        assert_eq!(std::fs::read_to_string(both.join("mine.txt")).unwrap(), "mine");
        // Nothing to put into it: then there is no folder either.
        let gone = run(&Op::Gather { dir: dir.0.clone(), name: "Empty".into(), files: vec![dir.0.join("none")] }, None);
        assert!(gone.is_err() && !dir.0.join("Empty").exists());
    }

    #[test]
    fn a_shortcut_leads_to_what_it_is_for() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        }
        let dir = TestDir::new("ops shortcut");
        let file = dir.0.join("a.txt");
        std::fs::write(&file, "x").unwrap();
        let make = || run(&Op::Shortcut { files: vec![file.clone()], to: dir.0.clone() }, None).unwrap().undo;
        assert_eq!((make(), make()), (Some(Undo::Remove(vec![dir.0.join("a.txt.lnk")])), Some(Undo::Remove(vec![dir.0.join("a.txt (2).lnk")]))));
        let to = crate::links::leads_to(&dir.0.join("a.txt.lnk")).unwrap();
        assert_eq!(std::fs::canonicalize(to).unwrap(), std::fs::canonicalize(&file).unwrap());
    }
}
