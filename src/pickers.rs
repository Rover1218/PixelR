// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! PixelR's window where other programs open or save a file. Windows makes that
//! window from two classes that any user may lead elsewhere for themselves: to
//! our library (the folder `dialog`), which this program carries and puts into a
//! place of its own (`home`). Nothing runs for it in the background: the library is loaded into the
//! program that asks, starts `pixelr --pick`, and shows Windows' own window
//! whenever that doesn't answer. Programs of 32 bits and those that run as
//! administrator keep Windows' own.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::IMAGE_FILE_MACHINE;
use windows::Win32::System::Threading::{GetCurrentProcess, IsWow64Process2};
use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog};
use windows::core::HSTRING;

use crate::defaults::{Keys, classes, same};

/// Empty where it wasn't built along: in tests.
static LIBRARY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/pixelr-dialog.dll"));
/// FileOpenDialog and FileSaveDialog.
const CLASSES: [&str; 2] = ["{DC1C5A9C-E88A-4dde-A5A1-60F82A20AEF7}", "{C0B4E2F3-BA21-4773-8DBA-335EC946EB8B}"];
const MODEL: &str = "ThreadingModel";
/// A process of our own looks whether Windows loads it; the library's name follows.
pub const CHECK: &str = "--pick-check";
const BEGINS: &str = "pixelr-dialog-";
const ENDS: &str = ".dll";
/// Says which program the library starts.
const PROGRAM: &str = "program.txt";
/// The programs that get Windows' own window: a name in each line.
pub const APPS: &str = "dialog-apps.txt";

fn key(class: &str) -> String {
    format!(r"CLSID\{class}\InProcServer32")
}

/// Where the library lies, for this user. Not beside the program: programs have
/// to be able to load it when PixelR's folder is gone, and show Windows' own
/// window then. With no library there they could open no file at all.
pub fn home() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default().join(r"PixelR\dialog")
}

/// Whether this build has it, and this PC can use it: on one with an ARM
/// processor programs of both kinds run, and look in the same place.
pub fn is_here() -> bool {
    const X64: u16 = 0x8664;
    static HERE: OnceLock<bool> = OnceLock::new();
    *HERE.get_or_init(|| {
        let (mut own, mut pc) = (IMAGE_FILE_MACHINE::default(), IMAGE_FILE_MACHINE::default());
        let known = unsafe { IsWow64Process2(GetCurrentProcess(), &mut own, Some(&mut pc)) }.is_ok();
        !LIBRARY.is_empty() && known && pc.0 == X64
    })
}

/// The library each of the two classes leads to, where that is ours.
fn libraries_of(at: &Keys) -> [Option<PathBuf>; 2] {
    CLASSES.map(|c| at.read(&key(c), "").filter(|_| at.is_ours(&key(c), "")).map(PathBuf::from))
}

/// The program that a library starts.
fn program_of(library: &Path) -> Option<PathBuf> {
    std::fs::read_to_string(library.with_file_name(PROGRAM)).ok().map(|t| PathBuf::from(t.trim()))
}

/// Whether files are chosen in the PixelR at `exe`; also where only one of the
/// two windows is ours still.
fn leads_to(at: &Keys, exe: &Path) -> bool {
    libraries_of(at).iter().flatten().any(|l| program_of(l).is_some_and(|p| same(&p, exe)))
}

pub fn is_on(exe: &Path) -> bool {
    leads_to(&classes(), exe)
}

fn lead(at: &Keys, library: &Path) -> windows::core::Result<()> {
    for c in CLASSES {
        at.write(&key(c), MODEL, "Apartment")?;
        at.put(&key(c), "", &library.display().to_string())?;
    }
    Ok(())
}

/// Windows' own again: only what is ours is taken away.
fn lead_back(at: &Keys) -> windows::core::Result<()> {
    for k in CLASSES.map(key) {
        if at.is_ours(&k, "") {
            at.forget(&k, MODEL)?;
        }
        at.take_back(&k, "")?;
    }
    Ok(())
}

/// Another program has put its own there.
fn is_taken(at: &Keys) -> bool {
    CLASSES.map(key).iter().any(|k| at.has(k, "") && !at.is_ours(k, ""))
}

/// Each version has a name of its own: the one before may be loaded in programs
/// that run.
fn name_of(library: &[u8]) -> String {
    let sum: String = crate::update::sha256(library).unwrap_or_default()[..6].iter().map(|b| format!("{b:02x}")).collect();
    format!("{BEGINS}{sum}{ENDS}")
}

/// Writes a file whole, and then gives it its name.
fn write(to: &Path, bytes: &[u8]) -> io::Result<()> {
    let new = to.with_extension("new");
    let mut f = std::fs::File::create(&new)?;
    io::Write::write_all(&mut f, bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&new, to)
}

/// Puts the library into `dir`, and says there which program is ours. The one
/// before stays: Windows still leads to it.
fn put(dir: &Path, library: &[u8], exe: &Path) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    write(&dir.join(PROGRAM), exe.to_str().ok_or(io::ErrorKind::InvalidFilename)?.as_bytes())?;
    let to = dir.join(name_of(library));
    if std::fs::read(&to).ok().as_deref() != Some(library) {
        write(&to, library)?;
    }
    Ok(to)
}

/// Takes libraries away that nobody uses any more.
fn sweep(dir: &Path, but: Option<&Path>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        if name.starts_with(BEGINS) && (name.ends_with(ENDS) || name.ends_with(".new")) && but.is_none_or(|b| !same(b, &e.path())) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Turns it on or off. Takes a moment.
pub fn switch(on: bool) -> Result<(), String> {
    let at = classes();
    let words = |e: windows::core::Error| e.message();
    if !on {
        lead_back(&at).map_err(words)?;
        sweep(&home(), None);
        return Ok(());
    }
    if !is_here() {
        return Err("This PC or this PixelR can't do that.".into());
    }
    // Windows doesn't look at what a user has set for a program with more rights.
    if crate::ready::is_raised().unwrap_or(true) {
        return Err("Start PixelR without an administrator's rights for that.".into());
    }
    if is_taken(&at) {
        // Half of it is no use to anybody.
        lead_back(&at).map_err(words)?;
        return Err("Another program has set this. Turn it off there first.".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let library = put(&home(), LIBRARY, &exe).map_err(|e| e.to_string())?;
    lead(&at, &library).map_err(words)?;
    // Windows may refuse to load it: no program could open a file any more then.
    let loads = loads(&exe, &library);
    if !loads {
        lead_back(&at).map_err(words)?;
    }
    sweep(&home(), Some(&library).filter(|_| loads).map(PathBuf::as_path));
    if loads { Ok(()) } else { Err("Windows doesn't let programs load it, so everything is as it was.".into()) }
}

/// Has a process of its own make such a window, unseen, and look whose it is.
fn loads(exe: &Path, library: &Path) -> bool {
    let name = library.file_name().unwrap_or_default();
    std::process::Command::new(exe).arg(CHECK).arg(name).status().is_ok_and(|s| s.success())
}

/// What that process does; the number is for the one that started it.
pub fn check(library: &str) -> i32 {
    // SAFETY: plain calls; the object is let go before the process ends.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let made = CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).is_ok();
        i32::from(!(made && GetModuleHandleW(&HSTRING::from(library)).is_ok()))
    }
}

/// Gives the windows back that would lead to nothing: something may have taken
/// the library away, a virus scanner for one. Costs next to nothing, so it is
/// looked again and again.
pub fn look_after() {
    let at = classes();
    // A test never changes what the programs of whoever runs it do.
    if !cfg!(test) && is_broken(&at) {
        crate::log::debug("other programs choose their files in Windows' own window again: the library was gone");
        let _ = lead_back(&at);
    }
}

fn is_broken(at: &Keys) -> bool {
    let all = libraries_of(at);
    all.iter().flatten().any(|l| !l.is_file()) || all.iter().flatten().count() == 1
}

/// After PixelR was moved or renewed: the library goes along.
pub fn follow() {
    look_after();
    let Ok(exe) = std::env::current_exe() else { return };
    let [Some(now), Some(_)] = libraries_of(&classes()) else { return };
    let program = program_of(&now);
    let is_ours = program.as_ref().is_some_and(|p| same(p, &exe));
    let is_old = now.file_name().is_none_or(|n| *n != *name_of(LIBRARY));
    // One that leads to another copy which is still there belongs to that.
    let is_lost = program.is_none_or(|p| !p.is_file());
    if is_here() && !crate::ready::is_raised().unwrap_or(true) && (is_ours && is_old || is_lost) {
        crate::shell::aside("pickers", || {
            if let Err(e) = switch(true) {
                crate::log::debug(&format!("other programs' files: {e}"));
            }
        });
    }
}

/// PixelR goes, and takes this with it. A program that has loaded the library
/// keeps the file until it ends.
pub fn leave() {
    let dir = home();
    sweep(&dir, None);
    for name in [PROGRAM, APPS, "dialog.log"] {
        let _ = std::fs::remove_file(dir.join(name));
    }
    let _ = std::fs::remove_dir(&dir);
    let _ = dir.parent().map(std::fs::remove_dir);
}

/// Whether other programs' files are chosen in the PixelR at `exe`, or in one
/// that is no longer there.
pub fn depends_on(exe: &Path) -> bool {
    is_on(exe) || libraries_of(&classes()).iter().flatten().any(|l| program_of(l).is_none_or(|p| !p.is_file()))
}

pub fn give_back() -> Result<(), String> {
    lead_back(&classes()).map_err(|e| e.message())
}

/// All programs get this window again, also those that were given Windows' own.
pub fn forget_apps() {
    let _ = std::fs::remove_file(home().join(APPS));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defaults::tests::Trial;
    use crate::kept::TestDir;

    const EXE: &str = r"C:\Mine\pixelr.exe";

    #[test]
    fn both_windows_lead_to_the_library_and_back_again() {
        let at = Trial::new("pickers");
        let dir = TestDir::new("pickers");
        assert!(!is_taken(&at.0) && !is_broken(&at.0) && !leads_to(&at.0, Path::new(EXE)));
        let library = put(&dir.0, b"a library", Path::new(EXE)).unwrap();
        lead(&at.0, &library).unwrap();
        assert!(leads_to(&at.0, Path::new(EXE)) && !leads_to(&at.0, Path::new(r"D:\pixelr.exe")) && !is_taken(&at.0) && !is_broken(&at.0));
        assert_eq!(at.0.read(&key(CLASSES[1]), MODEL).as_deref(), Some("Apartment"));
        // A virus scanner has taken it away.
        std::fs::remove_file(&library).unwrap();
        assert!(is_broken(&at.0));
        lead_back(&at.0).unwrap();
        assert!(CLASSES.iter().all(|c| at.0.is_empty(&format!(r"CLSID\{c}"))) && !is_broken(&at.0), "nothing of it stays");
        lead_back(&at.0).unwrap();
    }

    #[test]
    fn what_another_program_has_put_there_stays() {
        let at = Trial::new("pickers taken");
        at.0.write(&key(CLASSES[0]), "", r"C:\Other\other.dll").unwrap();
        at.0.write(&key(CLASSES[0]), MODEL, "Both").unwrap();
        assert!(is_taken(&at.0) && libraries_of(&at.0) == [None, None]);
        lead_back(&at.0).unwrap();
        assert_eq!((at.0.read(&key(CLASSES[0]), "").as_deref(), at.0.read(&key(CLASSES[0]), MODEL).as_deref()), (Some(r"C:\Other\other.dll"), Some("Both")));
        // Ours, and one of the two taken by somebody since: the other is given back.
        let mine = Trial::new("pickers changed");
        let dir = TestDir::new("pickers changed");
        lead(&mine.0, &put(&dir.0, b"x", Path::new(EXE)).unwrap()).unwrap();
        mine.0.write(&key(CLASSES[0]), "", r"C:\Other\other.dll").unwrap();
        assert!(is_broken(&mine.0) && leads_to(&mine.0, Path::new(EXE)), "it can still be switched off");
        lead_back(&mine.0).unwrap();
        assert_eq!(mine.0.read(&key(CLASSES[0]), "").as_deref(), Some(r"C:\Other\other.dll"));
        assert!(mine.0.is_empty(&key(CLASSES[1])));
    }

    #[test]
    fn each_version_lies_there_under_its_own_name() {
        let dir = TestDir::new("pickers put");
        let old = put(&dir.0, b"one", Path::new(EXE)).unwrap();
        assert_eq!(put(&dir.0, b"one", Path::new(EXE)).unwrap(), old);
        // One that is only half there is written again.
        std::fs::write(&old, b"o").unwrap();
        put(&dir.0, b"one", Path::new(EXE)).unwrap();
        assert_eq!(std::fs::read(&old).unwrap(), b"one");
        let new = put(&dir.0, b"two", Path::new(r"D:\new\pixelr.exe")).unwrap();
        assert!(new != old && old.is_file(), "Windows leads to the old one until the new one is known to work");
        assert_eq!(program_of(&new).as_deref(), Some(Path::new(r"D:\new\pixelr.exe")));
        std::fs::write(dir.0.join("mine.dll"), "x").unwrap();
        sweep(&dir.0, Some(&new));
        assert!(!old.exists() && new.is_file() && dir.0.join("mine.dll").is_file());
    }
}
