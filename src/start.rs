// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What a start of the program is for (pure), and how one start tells another
//! what it wants. The explorer and the task manager are windows of their own,
//! each in its own process: when one hangs, the other can end it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::files::pick::Request;
use crate::ready::READY;
use crate::setup::WELCOME;
use crate::setup::Leaving;
use crate::taskmgr::view::Role;

/// How the two entries on the taskbar start it.
pub const TASKS: &str = "--tasks";
pub const FILES: &str = "--files";
/// Shows a file in its folder.
const SELECT: &str = "--select";
/// A folder in a window of its own, beside the one there is; without a folder
/// it is Home.
const WINDOW: &str = "--window";
/// Asks which app holds this.
const WHO: &str = "--who";
/// Shows one of the places below: the icons on the desktop are for these.
pub const PLACE: &str = "--place";
pub const THIS_PC: &str = "this-pc";
pub const OWN_FILES: &str = "own-files";
pub const NETWORK: &str = "network";

/// What is to be shown first.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Begin {
    /// As the window begins by itself.
    Usual,
    Folder(PathBuf),
    /// This file, in its folder.
    File(PathBuf),
    /// Who holds this file or folder.
    WhoHolds(PathBuf),
    /// `THIS_PC`, `OWN_FILES` or `NETWORK`.
    Place(&'static str),
    /// It was downloaded, and asks whether to install it; whether over an older one.
    Install(bool),
    /// It is to be taken off this PC.
    Leave(Leaving),
    /// It was just installed.
    Welcome,
    /// In a window of its own; an empty path is Home.
    Alone(PathBuf),
    /// The task manager, out of sight, until it is wanted.
    Ready,
    /// Another program asks for a file.
    Pick(Box<Request>),
}

/// The place with this name; This PC for one that nobody knows.
fn place(name: &str) -> &'static str {
    [OWN_FILES, NETWORK].into_iter().find(|p| *p == name).unwrap_or(THIS_PC)
}

/// What the arguments ask for. `is_dir` looks at the drive.
pub fn wanted(args: &[String], is_dir: impl Fn(&Path) -> bool) -> (Role, Begin) {
    let path = |arg: &String| std::path::absolute(crate::defaults::folder_in(arg)).ok();
    match args {
        [what, file, ..] if what == SELECT => (Role::Files, path(file).map_or(Begin::Usual, Begin::File)),
        [what, file, ..] if what == WHO => (Role::Tasks, path(file).map_or(Begin::Usual, Begin::WhoHolds)),
        [what, name, ..] if what == PLACE => (Role::Files, Begin::Place(place(name))),
        [what] if what == WINDOW => (Role::Files, Begin::Alone(PathBuf::new())),
        [what, folder, ..] if what == WINDOW => (Role::Files, path(folder).filter(|p| is_dir(p)).map_or(Begin::Alone(PathBuf::new()), Begin::Alone)),
        [what, ..] if what == READY => (Role::Tasks, Begin::Ready),
        [what, ..] if what == FILES => (Role::Files, Begin::Usual),
        [what, ..] if what == WELCOME => (Role::Files, Begin::Welcome),
        [first, ..] if !first.starts_with("--") => match path(first).filter(|p| is_dir(p)) {
            Some(folder) => (Role::Files, Begin::Folder(folder)),
            None => (Role::Tasks, Begin::Usual),
        },
        _ => (Role::Tasks, Begin::Usual),
    }
}

impl Begin {
    /// The arguments that ask a new process for it.
    pub fn args(&self, role: Role) -> Vec<OsString> {
        match self {
            Begin::Welcome => vec![WELCOME.into()],
            Begin::Ready => vec![READY.into()],
            // Only ever begun by a start without anything.
            Begin::Install(_) | Begin::Leave(_) | Begin::Pick(_) => Vec::new(),
            Begin::Usual => vec![if role == Role::Files { FILES } else { TASKS }.into()],
            Begin::Folder(p) => vec![p.into()],
            Begin::Alone(p) => std::iter::once(WINDOW.into()).chain((!p.as_os_str().is_empty()).then(|| p.into())).collect(),
            Begin::File(p) => vec![SELECT.into(), p.into()],
            Begin::WhoHolds(p) => vec![WHO.into(), p.into()],
            Begin::Place(p) => vec![PLACE.into(), p.into()],
        }
    }

    /// As one window hands it to another: a number, and a text.
    pub fn sent(&self) -> Option<(usize, String)> {
        let (kind, path) = match self {
            Begin::Usual | Begin::Install(_) | Begin::Leave(_) | Begin::Alone(_) | Begin::Ready | Begin::Pick(_) => return None,
            Begin::Welcome => return Some((MARK + 5, String::new())),
            Begin::Folder(p) => (1, p),
            Begin::File(p) => (2, p),
            Begin::WhoHolds(p) => (3, p),
            Begin::Place(p) => return Some((MARK + 4, p.to_string())),
        };
        Some((MARK + kind, path.display().to_string()))
    }

    /// None: it isn't from us, or it isn't a whole path.
    pub fn received(number: usize, text: &[u8]) -> Option<Begin> {
        if number == MARK + 5 {
            return Some(Begin::Welcome);
        }
        if number == MARK + 4 {
            return Some(Begin::Place(place(std::str::from_utf8(text).ok()?)));
        }
        let path = PathBuf::from(std::str::from_utf8(text).ok()?);
        let make = match number.checked_sub(MARK)? {
            1 => Begin::Folder,
            2 => Begin::File,
            3 => Begin::WhoHolds,
            _ => return None,
        };
        path.is_absolute().then(|| make(path))
    }
}

/// Says that a message is from another start of ours.
const MARK: usize = 0x5049_5850;

/// Starts the program again for something else.
pub fn another(role: Role, begin: &Begin) {
    // With an administrator's rights nothing of the user's is opened.
    if crate::stand_in::is_alone() {
        return;
    }
    if let Err(e) = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(begin.args(role)).spawn()) {
        crate::log::debug(&format!("the other window didn't open: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(args: &[&str]) -> (Role, Begin) {
        wanted(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>(), |p| p == Path::new(r"C:\Work") || p == Path::new(r"C:\"))
    }

    #[test]
    fn each_start_opens_its_own_window() {
        assert_eq!((of(&[]), of(&["--tasks", r"C:\Windows\System32\taskmgr.exe", "/4"])), ((Role::Tasks, Begin::Usual), (Role::Tasks, Begin::Usual)));
        assert_eq!((of(&["--files"]), of(&["--after", "77"])), ((Role::Files, Begin::Usual), (Role::Tasks, Begin::Usual)));
        assert_eq!(of(&[r"C:\Work"]), (Role::Files, Begin::Folder(r"C:\Work".into())));
        assert_eq!(of(&["C:\""]), (Role::Files, Begin::Folder(r"C:\".into())), "as Windows hands over a drive");
        assert_eq!(of(&[r"C:\nothing"]), (Role::Tasks, Begin::Usual));
        assert_eq!(of(&["--select", r"C:\Work\a.txt"]), (Role::Files, Begin::File(r"C:\Work\a.txt".into())));
        assert_eq!(of(&["--who", r"C:\Work"]), (Role::Tasks, Begin::WhoHolds(r"C:\Work".into())));
        assert_eq!((of(&["--place", "own-files"]), of(&["--place", "nothing we know"])), ((Role::Files, Begin::Place(OWN_FILES)), (Role::Files, Begin::Place(THIS_PC))));
    }

    #[test]
    fn what_is_asked_for_arrives_as_it_was() {
        for (role, begin) in [(Role::Files, Begin::Folder(r"C:\Work".into())), (Role::Files, Begin::File(r"C:\Work\ছবি 1.txt".into())), (Role::Tasks, Begin::WhoHolds(r"C:\Work".into())), (Role::Files, Begin::Usual), (Role::Tasks, Begin::Usual), (Role::Files, Begin::Place(THIS_PC)), (Role::Files, Begin::Place(NETWORK)), (Role::Files, Begin::Welcome), (Role::Files, Begin::Alone(PathBuf::new())), (Role::Tasks, Begin::Ready), (Role::Files, Begin::Alone(r"C:\Work".into()))] {
            let args: Vec<String> = begin.args(role).into_iter().map(|a| a.into_string().unwrap()).collect();
            assert_eq!(wanted(&args, |_| true), (role, begin.clone()));
            if let Some((number, text)) = begin.sent() {
                assert_eq!(Begin::received(number, text.as_bytes()), Some(begin));
            }
        }
        assert_eq!((Begin::received(0, br"C:\Work"), Begin::received(MARK + 1, b"Work"), Begin::received(MARK + 9, br"C:\Work"), Begin::received(MARK + 1, &[0xFF])), (None, None, None, None));
    }
}
