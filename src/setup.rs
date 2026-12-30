// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Putting PixelR on a PC, and taking it off again: the program does both by
//! itself, so what one downloads is one file. It goes into the user's own
//! programs folder, which needs no administrator, and Windows lists it among the
//! installed apps. Taking it off gives folders and Task Manager back to Windows
//! first: otherwise nothing would open them any more.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RegDeleteTreeW, RegSetKeyValueW};
use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, FOLDERID_Programs, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MESSAGEBOX_STYLE, MessageBoxW, PostMessageW, WM_CLOSE};
use windows::core::{GUID, HSTRING};

use crate::defaults::{Defaults, What, same};
use crate::lang::tr;
use crate::taskmgr::sys::{ProcReader, exe_path};
use crate::taskmgr::view::Role;
use crate::{autostart, background, defaults, links};

/// Windows starts this from its list of installed apps.
pub const UNINSTALL: &str = "--uninstall";
/// That starts a copy in the folder for passing things: a program can't delete
/// itself. The copy asks, and does it.
pub const LEAVE: &str = "--leave";
/// The first start after it was installed.
pub const WELCOME: &str = "--welcome";

const PROGRAM: &str = "pixelr.exe";
const DATA: &str = "data";
/// Says that it is used from the folder it lies in.
const HERE: &str = "used here.txt";
/// By any of these a folder with what it keeps is known.
const OURS: [&str; 5] = [HERE, "usage.json", "tabs.json", "settings.json", "names.bin"];
const STILL_OPEN: &str = "Another PixelR is still doing something. Wait until it is done, then try again.";
const LISTED: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PixelR";

/// What a window is opened for before it can be used.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    /// It was downloaded, and isn't installed. Whether an older one is.
    Install { update: bool },
    /// It is new here: what is it to do?
    Choose,
    /// Is it to go?
    Leave(Leaving),
}

/// What there is to say before PixelR goes, and what was chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Leaving {
    /// It stands in for one of Windows' own programs, which come back.
    pub leads: bool,
    /// Windows will ask for an administrator.
    pub admin: bool,
    /// What it has kept goes too.
    pub all: bool,
    pub gone: bool,
}

/// Set in the copy that takes PixelR off: it goes by what the installed one keeps.
static LEAVES: OnceLock<PathBuf> = OnceLock::new();

/// The folder of the one that is to go, in the program that takes it off.
pub fn leaves() -> Option<&'static Path> {
    LEAVES.get().map(PathBuf::as_path)
}

/// What the window begins with. None: nothing is installed.
pub fn leaving() -> Option<Leaving> {
    let dir = LEAVES.get_or_init(|| place().unwrap_or_default());
    let exe = dir.join(PROGRAM);
    let leads = defaults::depends_on(&exe);
    exe.is_file().then_some(Leaving { leads: leads.folders || leads.tasks || leads.pickers, admin: leads.tasks || leads.network, ..Leaving::default() })
}

fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = p.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(p.0.cast()));
        path
    }
}

/// Where it is installed.
fn place() -> Option<PathBuf> {
    known(&FOLDERID_LocalAppData).map(|l| l.join(r"Programs\PixelR"))
}

/// Everywhere something of it goes; a test has places of its own.
struct Spots {
    dir: PathBuf,
    /// The Start menu.
    programs: PathBuf,
    /// The entry among the installed apps.
    listed: String,
}

impl Spots {
    fn real() -> Option<Spots> {
        Some(Spots { dir: place()?, programs: known(&FOLDERID_Programs)?, listed: LISTED.into() })
    }

    /// Puts the program there, with its entries. Answers with where it is.
    fn fill(&self, exe: &Path) -> Result<PathBuf, String> {
        let program = put(exe, &self.dir).map_err(|e| format!("It couldn't be put into {}: {e}", self.dir.display()))?;
        links::make(&program, &self.programs).map_err(|e| format!("The entries in the Start menu weren't made: {}", e.message()))?;
        list(&self.listed, &program, env!("CARGO_PKG_VERSION")).map_err(|e| e.message())?;
        Ok(program)
    }

    /// Takes the entries away again: those that start this very program.
    fn empty(&self) {
        for role in [Role::Files, Role::Tasks] {
            let link = self.programs.join(format!("{}.lnk", links::title(role)));
            if links::leads_to(&link).is_some_and(|p| same(&p, &self.dir.join(PROGRAM))) {
                let _ = std::fs::remove_file(link);
            }
        }
        let _ = unlist(&self.listed);
    }

    /// Everything goes, and the entries last: so it can be tried again from
    /// Windows' list should a file stay.
    fn leave(&self, all: bool) -> Result<(), String> {
        clear(&self.dir, all);
        if self.dir.join(PROGRAM).exists() {
            return Err("Something still uses PixelR's file, so it is still there. Try again in a moment.".into());
        }
        self.empty();
        Ok(())
    }
}

/// Whether the program in `dir` was never used there: it keeps what it knows
/// beside it. Anybody may have a folder called "data".
fn is_new(dir: &Path, place: &Path) -> bool {
    let data = dir.join(DATA);
    !same(dir, place) && !OURS.iter().any(|f| data.join(f).exists())
}

/// What this start is for. None: it is settled in here.
pub fn stage() -> Option<Stage> {
    let exe = std::env::current_exe().ok()?;
    let place = place()?;
    is_new(exe.parent()?, &place).then(|| Stage::Install { update: place.join(PROGRAM).exists() })
}

/// It is used from where it lies: from now on it keeps its things there.
/// Starts it once more for that.
pub fn stay() -> Result<(), String> {
    let kept = |e: std::io::Error| format!("It can't keep anything in this folder: {e}");
    let data = crate::kept::data_dir();
    std::fs::create_dir_all(&data).and_then(|()| std::fs::write(data.join(HERE), "PixelR keeps its things in this folder.\r\n")).map_err(kept)?;
    // Another copy's window would be shown in place of a new one.
    if !close_all(None, Duration::from_secs(10)) {
        return Err(STILL_OPEN.into());
    }
    std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg(WELCOME).spawn()).map(drop).map_err(|e| e.to_string())
}

/// Puts the program into `dir`: all of the new one is there before the old one
/// is touched, and one that runs can at least be renamed.
fn put(exe: &Path, dir: &Path) -> std::io::Result<PathBuf> {
    put_as(PROGRAM, dir, |new| std::fs::copy(exe, new).map(drop))
}

/// The same for a program called `name`; `write` makes the new file.
fn put_as(name: &str, dir: &Path, write: impl Fn(&Path) -> std::io::Result<()>) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    // Two windows may do this at the same moment: each has a file of its own.
    let (new, to) = (dir.join(format!("pixelr-{}.new", std::process::id())), dir.join(name));
    if let Err(e) = write(&new) {
        let _ = std::fs::remove_file(&new);
        return Err(e);
    }
    let old = dir.join(format!("pixelr-{}.old", std::process::id()));
    let had = to.exists();
    if had {
        std::fs::rename(&to, &old)?;
    }
    if let Err(e) = std::fs::rename(&new, &to) {
        if had {
            let _ = std::fs::rename(&old, &to);
        }
        let _ = std::fs::remove_file(&new);
        return Err(e);
    }
    sweep(dir);
    Ok(to)
}

/// Puts a newer version, `file`, in the place of `exe`, wherever that lies.
pub fn renew(exe: &Path, file: &[u8], version: &str) -> Result<PathBuf, String> {
    let (Some(dir), Some(name)) = (exe.parent(), exe.file_name().and_then(|n| n.to_str())) else { return Err("Windows doesn't say where PixelR is.".into()) };
    let program = put_as(name, dir, |new| {
        let mut to = std::fs::File::create(new)?;
        std::io::Write::write_all(&mut to, file)?;
        // All of it is on the drive before the old one is renamed.
        to.sync_all()
    });
    let program = program.map_err(|e| format!("The new version couldn't be put into {}: {e}", dir.display()))?;
    // Windows' list of installed apps names the version.
    if let Some(spots) = Spots::real().filter(|s| same(&s.dir, dir))
        && let Err(e) = list(&spots.listed, &program, version)
    {
        crate::log::debug(&format!("the installed apps name the old version: {e}"));
    }
    Ok(program)
}

/// Older ones that no longer run, and new ones that never got to their place.
fn sweep(dir: &Path) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        if name == "pixelr.new" || (name.starts_with("pixelr-") && (name.ends_with(".old") || name.ends_with(".new"))) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// `file` is a program that ran at `place` until a newer one was put there.
pub fn is_old(file: &Path, place: &Path) -> bool {
    let name = file.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    name.starts_with("pixelr-") && name.ends_with(".old") && file.parent().zip(place.parent()).is_some_and(|(a, b)| same(a, b))
}

/// Whether what is called this is a PixelR that runs: also one that a newer one
/// has taken the place of.
fn is_ours(name: &str) -> bool {
    let name = name.to_lowercase();
    name.starts_with("pixelr") && (name.ends_with(".exe") || name.ends_with(".old"))
}

/// Has Windows list it among the installed apps.
fn list(key: &str, exe: &Path, version: &str) -> windows::core::Result<()> {
    let dir = exe.parent().unwrap_or(exe);
    let size = std::fs::metadata(exe).map_or(0, |m| m.len() / 1024) as u32;
    let text = |name: &str, text: &str| {
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(wide.as_ptr().cast()), (wide.len() * 2) as u32) }.ok()
    };
    let number = |name: &str, n: u32| unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_DWORD.0, Some((&raw const n).cast()), 4) }.ok();
    text("DisplayName", "PixelR")?;
    text("DisplayVersion", version)?;
    text("Publisher", "PixelR")?;
    text("DisplayIcon", &exe.display().to_string())?;
    text("InstallLocation", &dir.display().to_string())?;
    text("UninstallString", &format!("\"{}\" {UNINSTALL}", exe.display()))?;
    number("EstimatedSize", size)?;
    number("NoModify", 1)?;
    number("NoRepair", 1)
}

fn unlist(key: &str) -> windows::core::Result<()> {
    match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        other => other.ok(),
    }
}

/// Installs this very program and opens what was installed. Takes a moment, and
/// COM on this thread.
pub fn install() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let spots = Spots::real().ok_or("Windows doesn't say where programs go.")?;
    // Also one from another folder: its window would be shown in place of the
    // new one's. One that is still copying files finishes first.
    if !close_all(None, Duration::from_secs(20)) {
        return Err(STILL_OPEN.into());
    }
    let program = spots.fill(&exe)?;
    // What opened in another copy opens in this one now, Task Manager too.
    autostart::lead(&program);
    defaults::note_own_program(&program);
    if let Err(e) = defaults::lead_folders(&program) {
        crate::log::debug(&format!("folders still open in another PixelR: {e}"));
    }
    // What it kept until now goes on; else it asks what it is to do.
    let fresh = !spots.dir.join(DATA).exists();
    std::process::Command::new(&program).arg(if fresh { WELCOME } else { crate::start::FILES }).spawn().map(drop).map_err(|e| e.to_string())
}

/// Asks every other window of PixelR to close, also the one that counts, and
/// waits for them. `only`: those of the program with this path. False: one is
/// still there.
fn close_all(only: Option<&Path>, longest: Duration) -> bool {
    let mine = |pid: u32| {
        let Some(path) = exe_path(pid).filter(|_| pid != std::process::id()).map(PathBuf::from) else { return false };
        only.map_or_else(|| path.file_name().is_some_and(|n| is_ours(&n.to_string_lossy())), |o| same(o, &path) || is_old(&path, o))
    };
    defaults::stop_settling();
    let ask = || {
        for class in [crate::window::class(Role::Files), crate::window::class(Role::Tasks), crate::window::PICKS, background::CLASS] {
            let mut last: Option<HWND> = None;
            while let Ok(hwnd) = unsafe { FindWindowExW(None, last, class, None) } {
                let mut pid = 0;
                unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
                if mine(pid) {
                    let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
                }
                last = Some(hwnd);
            }
        }
    };
    let end = Instant::now() + longest;
    loop {
        // Again and again: one that was just starting had no window before.
        ask();
        if !ProcReader::default().read().iter().any(|p| is_ours(&p.image) && mine(p.id.pid)) {
            return true;
        }
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn say(text: &str, how: MESSAGEBOX_STYLE) {
    unsafe { MessageBoxW(None, &HSTRING::from(tr(text).as_ref()), windows::core::w!("PixelR"), how | MB_SETFOREGROUND) };
}

/// Windows' list of installed apps wants PixelR gone. A copy elsewhere asks and
/// does it, so that the last file can go too. The number is for Windows.
pub fn uninstall() -> i32 {
    crate::lang::begin();
    let (Ok(exe), Some(dir)) = (std::env::current_exe(), place()) else { return 1 };
    if !exe.parent().is_some_and(|d| same(d, &dir)) {
        say("This PixelR was never installed. Switch off in its Settings what it does in the place of Windows, then delete its folder.", MB_OK | MB_ICONINFORMATION);
        return 1;
    }
    let copy = std::env::temp_dir().join(format!("pixelr-gone-{}.exe", std::process::id()));
    let begun = std::fs::copy(&exe, &copy).and_then(|_| std::process::Command::new(&copy).arg(LEAVE).spawn());
    if let Err(e) = begun {
        crate::log::debug(&format!("it can't be taken off: {e}"));
        say("There is no room for the last step. Nothing was deleted.", MB_OK | MB_ICONWARNING);
        return 1;
    }
    0
}

/// What has to be switched off before it goes. Windows asks at most once.
fn to_leave(leads: Defaults) -> Vec<What> {
    let raised = match (leads.tasks, leads.network) {
        (true, true) => Some(What::Both),
        (true, false) => Some(What::Tasks),
        (false, true) => Some(What::Network),
        (false, false) => None,
    };
    leads.folders.then_some(What::Folders).into_iter().chain(raised).collect()
}

/// Takes it off this PC. Takes a while, and COM on this thread.
pub fn leave(all: bool) -> Result<(), String> {
    let spots = Spots::real().ok_or("Windows doesn't say where programs go.")?;
    let exe = spots.dir.join(PROGRAM);
    // Before anything is changed: what still runs could not be taken away.
    if !close_all(Some(&exe), Duration::from_secs(20)) {
        return Err("PixelR is still doing something. Wait until it is done, then try again.".into());
    }
    // What would lead nowhere without it. What another copy does stays.
    for what in to_leave(defaults::depends_on(&exe)) {
        let _ = defaults::switch(what, false);
    }
    // Windows' own window for other programs' files.
    if crate::pickers::depends_on(&exe) && crate::pickers::give_back().is_ok() {
        crate::pickers::leave();
    }
    let leads = defaults::depends_on(&exe);
    if leads.folders || leads.tasks || leads.network || leads.pickers {
        return Err("Windows still opens PixelR in the place of its own programs, so it stays. Try again and allow the change.".into());
    }
    autostart::leave(&exe);
    defaults::forget_own_program(&exe);
    spots.leave(all)
}

/// Deletes what is ours in `dir`, by name, and the folder when nothing else is
/// in it.
fn clear(dir: &Path, all: bool) {
    // Windows may still have a hand on the program for a moment.
    for _ in 0..20 {
        let _ = std::fs::remove_file(dir.join(PROGRAM));
        if !dir.join(PROGRAM).exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    if dir.join(PROGRAM).exists() {
        // It stays, and with it what it needs.
        return;
    }
    let _ = std::fs::remove_file(dir.join("pixelr.new"));
    sweep(dir);
    if all {
        // A link in its place leads somewhere else: only the link would go.
        let data = dir.join(DATA);
        let is_link = std::fs::symlink_metadata(&data).is_ok_and(|m| m.file_type().is_symlink());
        let _ = if is_link { std::fs::remove_dir(&data) } else { std::fs::remove_dir_all(&data) };
    }
    let _ = std::fs::remove_dir(dir);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};

    #[test]
    fn a_download_is_new_and_one_that_was_used_is_not() {
        let dir = TestDir::new("setup new");
        let place = dir.0.join("Programs");
        assert!(is_new(&dir.0, &place));
        assert!(!is_new(&dir.0.join("PROGRAMS"), &place), "it is the installed one");
        std::fs::create_dir(dir.0.join(DATA)).unwrap();
        assert!(is_new(&dir.0, &place), "a folder of that name may be anybody's");
        std::fs::write(dir.0.join(DATA).join("tabs.json"), "{}").unwrap();
        assert!(!is_new(&dir.0, &place), "it has kept something here");
    }

    #[test]
    fn a_new_version_takes_the_place_of_the_old_one_and_what_was_kept_stays() {
        let dir = TestDir::new("setup put");
        let to = dir.0.join("PixelR");
        let (one, two) = (dir.0.join("one.exe"), dir.0.join("two.exe"));
        std::fs::write(&one, "1").unwrap();
        std::fs::write(&two, "2").unwrap();
        assert_eq!(put(&one, &to).unwrap(), to.join(PROGRAM));
        std::fs::create_dir(to.join(DATA)).unwrap();
        std::fs::write(to.join(DATA).join("usage.json"), "{}").unwrap();
        put(&two, &to).unwrap();
        assert_eq!(std::fs::read_to_string(to.join(PROGRAM)).unwrap(), "2");
        assert_eq!(std::fs::read_dir(&to).unwrap().count(), 2, "the old one is gone");
        // Taken off: only what is ours goes.
        std::fs::write(to.join("letter.txt"), "mine").unwrap();
        clear(&to, false);
        assert!(!to.join(PROGRAM).exists() && to.join(DATA).join("usage.json").exists());
        clear(&to, true);
        assert_eq!(std::fs::read_dir(&to).unwrap().map(|e| e.unwrap().file_name()).collect::<Vec<_>>(), ["letter.txt"]);
        std::fs::remove_file(to.join("letter.txt")).unwrap();
        clear(&to, true);
        assert!(!to.exists());
    }

    #[test]
    fn a_newer_version_comes_in_the_place_of_one_that_runs() {
        let dir = TestDir::new("setup renew");
        let exe = dir.0.join("My PixelR.exe");
        std::fs::write(&exe, "old").unwrap();
        // One that runs can be read and renamed, but not written.
        let runs = std::fs::File::options().read(true).share_mode(1 | 4).open(&exe).unwrap();
        assert_eq!(renew(&exe, b"new", "9.0.0").unwrap(), exe);
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
        drop(runs);
        sweep(&dir.0);
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
    }

    #[test]
    fn nothing_is_lost_when_the_new_one_cant_be_written() {
        let dir = TestDir::new("setup full");
        std::fs::write(dir.0.join(PROGRAM), "old").unwrap();
        let full = |new: &Path| std::fs::write(new, "ne").and(Err(std::io::ErrorKind::StorageFull.into()));
        assert!(put_as(PROGRAM, &dir.0, full).is_err());
        assert_eq!(std::fs::read_to_string(dir.0.join(PROGRAM)).unwrap(), "old");
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1, "and no half one stays");
    }

    #[test]
    fn a_window_that_still_runs_the_old_version_is_one_of_ours() {
        assert!(["pixelr.exe", "PixelR.EXE", "PixelR-0.1.0-x64.exe", "pixelr-812.old"].into_iter().all(is_ours));
        assert!(["pixelperch.exe", "pixelr", "pixelr-812.new", "old.exe"].into_iter().all(|n| !is_ours(n)));
        let at = |p: &str| is_old(Path::new(p), Path::new(r"C:\Apps\PixelR\pixelr.exe"));
        assert!(at(r"C:\Apps\PixelR\pixelr-812.old"));
        assert!(!at(r"C:\Apps\PixelR\pixelr.exe") && !at(r"C:\Apps\Other\pixelr-812.old"));
    }

    #[test]
    fn windows_asks_at_most_once_when_it_goes() {
        let of = |folders, tasks, network| to_leave(Defaults { folders, tasks, network, ..Defaults::default() });
        assert_eq!((of(true, true, true), of(false, true, false)), (vec![What::Folders, What::Both], vec![What::Tasks]));
        assert_eq!((of(true, false, true), of(false, false, false)), (vec![What::Folders, What::Network], vec![]));
    }

    #[test]
    fn windows_is_told_how_to_take_it_off() {
        let key = format!(r"Software\PixelR test {} listed", std::process::id());
        let dir = TestDir::new("setup list");
        let exe = dir.0.join(PROGRAM);
        std::fs::write(&exe, vec![0; 5000]).unwrap();
        list(&key, &exe, "1.2.3").unwrap();
        let mut buf = [0u16; 600];
        let mut len = size_of_val(&buf) as u32;
        unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key.as_str()), windows::core::w!("UninstallString"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) }.ok().unwrap();
        assert_eq!(String::from_utf16_lossy(buf.split(|c| *c == 0).next().unwrap()), format!("\"{}\" --uninstall", exe.display()));
        unlist(&key).unwrap();
        unlist(&key).unwrap();
    }

    #[test]
    fn it_is_installed_and_taken_off_again_with_everything_that_belongs_to_it() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let dir = TestDir::new("setup whole");
        let spots = Spots { dir: dir.0.join("Programs").join("PixelR"), programs: dir.0.join("Start menu"), listed: format!(r"Software\PixelR test {} whole", std::process::id()) };
        std::fs::create_dir(&spots.programs).unwrap();
        // Another program's entry, and an entry of our name for a PixelR elsewhere.
        std::fs::write(spots.programs.join("Other.lnk"), "x").unwrap();
        let exe = dir.0.join("pixelr download.exe");
        std::fs::write(&exe, vec![7; 4096]).unwrap();
        let program = spots.fill(&exe).unwrap();
        assert_eq!(std::fs::read(&program).unwrap().len(), 4096);
        assert_eq!(links::leads_to(&spots.programs.join("PixelR Files.lnk")).as_deref(), Some(program.as_path()));
        assert_eq!(std::fs::read_dir(&spots.programs).unwrap().count(), 3);
        // One leads to another copy by now: it stays.
        let elsewhere = dir.0.join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        std::fs::copy(&exe, elsewhere.join(PROGRAM)).unwrap();
        links::make(&elsewhere.join(PROGRAM), &elsewhere).unwrap();
        std::fs::copy(elsewhere.join("PixelR Files.lnk"), spots.programs.join("PixelR Files.lnk")).unwrap();
        // While somebody uses its file it stays in Windows' list.
        let held = std::fs::File::options().read(true).share_mode(1).open(&program).unwrap();
        assert!(spots.leave(true).is_err() && spots.programs.join("PixelR Task Manager.lnk").exists());
        drop(held);
        spots.leave(true).unwrap();
        assert!(!spots.dir.exists());
        let mut left: Vec<String> = std::fs::read_dir(&spots.programs).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["Other.lnk", "PixelR Files.lnk"]);
        assert!(!spots.dir.exists() && exe.exists());
    }
}
