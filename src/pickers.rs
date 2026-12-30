// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! PixelR's window where other programs open or save a file. Windows makes that
//! window from two classes that any user may lead elsewhere for themselves: to
//! our library (the folder `dialog`), which this program carries and puts beside
//! itself. Nothing runs for it in the background: the library is loaded into the
//! program that asks, starts `pixelr --pick`, and shows Windows' own window
//! whenever that doesn't answer. Programs of 32 bits and those that run as
//! administrator keep Windows' own.

use std::io;
use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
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

fn key(class: &str) -> String {
    format!(r"CLSID\{class}\InProcServer32")
}

/// Whether this build has it.
pub fn is_here() -> bool {
    !LIBRARY.is_empty()
}

/// The library both classes lead to, if that is ours.
fn library_of(at: &Keys) -> Option<PathBuf> {
    let [open, save] = CLASSES.map(|c| at.read(&key(c), "").filter(|_| at.is_ours(&key(c), "")));
    Some(PathBuf::from(open?)).filter(|l| save.is_some_and(|s| same(Path::new(&s), l)))
}

/// Whether files are chosen in the PixelR in this folder.
fn leads_to(at: &Keys, dir: &Path) -> bool {
    library_of(at).is_some_and(|l| l.parent().is_some_and(|d| same(d, dir)))
}

/// The same for the program at `exe`.
pub fn is_on(exe: &Path) -> bool {
    exe.parent().is_some_and(|dir| leads_to(&classes(), dir))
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

/// Puts it into `dir`, and takes older ones away that nobody uses any more.
fn put(dir: &Path, library: &[u8]) -> io::Result<PathBuf> {
    let to = dir.join(name_of(library));
    if std::fs::read(&to).ok().as_deref() != Some(library) {
        let new = to.with_extension("new");
        std::fs::write(&new, library)?;
        std::fs::rename(&new, &to)?;
    }
    sweep(dir, Some(&to));
    Ok(to)
}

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
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("Windows doesn't say where PixelR is.")?;
    if !on {
        lead_back(&at).map_err(words)?;
        sweep(dir, None);
        return Ok(());
    }
    if !is_here() {
        return Err("This PixelR was built without that.".into());
    }
    if is_taken(&at) {
        return Err("Another program has set this. Turn it off there first.".into());
    }
    let library = put(dir, LIBRARY).map_err(|e| e.to_string())?;
    lead(&at, &library).map_err(words)?;
    // Windows may refuse to load it: no program could open a file any more then.
    if loads(&exe, &library) {
        return Ok(());
    }
    lead_back(&at).map_err(words)?;
    sweep(dir, None);
    Err("Windows doesn't let programs load it, so everything is as it was.".into())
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

/// After PixelR was moved or renewed: the library goes along.
pub fn follow() {
    let Ok(exe) = std::env::current_exe() else { return };
    let (at, Some(dir)) = (classes(), exe.parent()) else { return };
    let Some(now) = library_of(&at) else { return };
    let is_old = leads_to(&at, dir) && now.file_name().is_none_or(|n| *n != *name_of(LIBRARY));
    // One that leads to another copy which is still there belongs to that.
    if is_here() && (is_old || !now.is_file()) {
        crate::shell::aside("pickers", || {
            if let Err(e) = switch(true) {
                crate::log::debug(&format!("other programs' files: {e}"));
            }
        });
    }
}

/// PixelR goes: nothing of this stays in its folder. A program that has loaded
/// it keeps the file until it ends, so then it is moved out of the way.
pub fn leave(dir: &Path) {
    sweep(dir, None);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        if name.starts_with(BEGINS) && name.ends_with(ENDS) {
            let _ = std::fs::rename(e.path(), std::env::temp_dir().join(format!("{}-{name}", std::process::id())));
        }
    }
}

/// Whether other programs' files are chosen in the PixelR at `exe`, or in one
/// that is no longer there.
pub fn depends_on(exe: &Path) -> bool {
    is_on(exe) || library_of(&classes()).is_some_and(|l| !l.is_file())
}

pub fn give_back() -> Result<(), String> {
    lead_back(&classes()).map_err(|e| e.message())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defaults::tests::Trial;
    use crate::kept::TestDir;

    #[test]
    fn both_windows_lead_to_the_library_and_back_again() {
        let at = Trial::new("pickers");
        let dir = TestDir::new("pickers");
        assert!(library_of(&at.0).is_none() && !is_taken(&at.0));
        let library = put(&dir.0, b"a library").unwrap();
        lead(&at.0, &library).unwrap();
        assert!(leads_to(&at.0, &dir.0) && !leads_to(&at.0, &dir.0.join("other")) && !is_taken(&at.0));
        assert_eq!(at.0.read(&key(CLASSES[1]), MODEL).as_deref(), Some("Apartment"));
        lead_back(&at.0).unwrap();
        assert!(CLASSES.iter().all(|c| at.0.is_empty(&format!(r"CLSID\{c}"))), "nothing of it stays");
        lead_back(&at.0).unwrap();
    }

    #[test]
    fn what_another_program_has_put_there_stays() {
        let at = Trial::new("pickers taken");
        at.0.write(&key(CLASSES[0]), "", r"C:\Other\other.dll").unwrap();
        at.0.write(&key(CLASSES[0]), MODEL, "Both").unwrap();
        assert!(is_taken(&at.0) && library_of(&at.0).is_none());
        lead_back(&at.0).unwrap();
        assert_eq!((at.0.read(&key(CLASSES[0]), "").as_deref(), at.0.read(&key(CLASSES[0]), MODEL).as_deref()), (Some(r"C:\Other\other.dll"), Some("Both")));
        // Ours, and changed by somebody since.
        let mine = Trial::new("pickers changed");
        lead(&mine.0, Path::new(r"C:\Mine\pixelr-dialog-1.dll")).unwrap();
        mine.0.write(&key(CLASSES[0]), "", r"C:\Other\other.dll").unwrap();
        lead_back(&mine.0).unwrap();
        assert_eq!(mine.0.read(&key(CLASSES[0]), "").as_deref(), Some(r"C:\Other\other.dll"));
        assert!(mine.0.is_empty(&key(CLASSES[1])));
    }

    #[test]
    fn each_version_lies_there_under_its_own_name() {
        let dir = TestDir::new("pickers put");
        let old = put(&dir.0, b"one").unwrap();
        assert_eq!(put(&dir.0, b"one").unwrap(), old);
        // Loaded by a program: it can't be taken away yet, and nothing goes wrong.
        let held = std::fs::File::open(&old).unwrap();
        let new = put(&dir.0, b"two").unwrap();
        drop(held);
        assert!(new != old && std::fs::read(&new).unwrap() == b"two");
        std::fs::write(dir.0.join("mine.dll"), "x").unwrap();
        leave(&dir.0);
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1, "only what isn't ours");
    }
}
