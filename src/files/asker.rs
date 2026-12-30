// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The other program behind a window that chooses a file (`pick`): the pipe to
//! it, and what is kept for each program.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_TIMEOUT};
use windows::Win32::System::Pipes::{GetNamedPipeServerProcessId, PeekNamedPipe};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};

use super::pick::{Answer, PIPE, Request};
use crate::kept;

/// More than this isn't a question.
const MOST: usize = 1 << 20;
/// So many programs are remembered.
const KEPT: usize = 200;

/// Who has asked. It waits until it has an answer, or this is gone.
pub struct Asker {
    pipe: File,
}

/// Hears what is asked, through the pipe with this name.
pub fn hear(name: &str) -> io::Result<(Request, Asker)> {
    if !name.starts_with(PIPE) || name[PIPE.len()..].contains(['\\', '/']) {
        return Err(io::Error::other("that isn't one of our pipes"));
    }
    let mut pipe = File::options().read(true).write(true).open(name)?;
    let ask = read(&mut pipe)?;
    Ok((ask, Asker { pipe }))
}

/// Four bytes say how much there is, then it comes.
fn read(from: &mut impl Read) -> io::Result<Request> {
    let mut len = [0; 4];
    from.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > MOST {
        return Err(io::Error::other("that is no question"));
    }
    let mut body = vec![0; len];
    from.read_exact(&mut body)?;
    Ok(serde_json::from_slice(&body)?)
}

fn write(to: &mut impl Write, answer: &Answer) -> io::Result<()> {
    let body = serde_json::to_vec(answer)?;
    to.write_all(&(body.len() as u32).to_le_bytes())?;
    to.write_all(&body)?;
    to.flush()
}

impl Asker {
    pub fn answer(mut self, answer: &Answer) {
        if let Err(e) = write(&mut self.pipe, answer) {
            crate::log::debug(&format!("the program that asked didn't hear the answer: {e}"));
        }
    }

    /// Calls `gone` when the program has ended, or has let go of its end of the
    /// pipe: nobody waits for an answer then.
    pub fn watch(&self, gone: impl FnOnce() + Send + 'static) {
        const LOOKS_MS: u32 = 500;
        let Ok(pipe) = self.pipe.try_clone() else { return };
        let mut pid = 0;
        // SAFETY: plain calls; the handle is closed at the end.
        let process = unsafe { GetNamedPipeServerProcessId(HANDLE(self.pipe.as_raw_handle()), &mut pid).and_then(|()| OpenProcess(PROCESS_SYNCHRONIZE, false, pid)) };
        let Ok(process) = process else { return };
        let process = process.0 as usize;
        crate::shell::aside("asker", move || unsafe {
            let process = HANDLE(process as *mut _);
            while WaitForSingleObject(process, LOOKS_MS) == WAIT_TIMEOUT && PeekNamedPipe(HANDLE(pipe.as_raw_handle()), None, 0, None, None, None).is_ok() {}
            let _ = CloseHandle(process);
            gone();
        });
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// Where each program's file was chosen last, by the program's name in small letters.
    folders: BTreeMap<String, PathBuf>,
}

fn file() -> PathBuf {
    kept::data_dir().join("picks.json")
}

/// Where a file for this program was chosen last, while that is still there.
pub fn last_folder(app: &str) -> Option<PathBuf> {
    kept::load::<Kept>(&file()).ok()?.folders.remove(&app.to_lowercase()).filter(|f| f.is_dir())
}

pub fn keep_folder(app: &str, folder: &Path) {
    let keep = |k: Kept| {
        let mut folders = k.folders;
        while folders.len() >= KEPT {
            folders.pop_first();
        }
        folders.insert(app.to_lowercase(), folder.to_path_buf());
        kept::save(&file(), &Kept { folders })
    };
    if app.is_empty() {
        return;
    }
    if let Err(e) = kept::load(&file()).and_then(keep) {
        crate::log::debug(&format!("where a file was chosen isn't kept: {e}"));
    }
}

/// The programs that get Windows' own window: a name in each line. The library
/// reads this inside of those programs.
pub fn windows_apps() -> PathBuf {
    crate::pickers::home().join(crate::pickers::APPS)
}

pub fn give_windows(app: &str) -> io::Result<()> {
    let file = windows_apps();
    let old = match std::fs::read_to_string(&file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        other => other.unwrap_or_default(),
    };
    match with_app(&old, app) {
        Some(new) => std::fs::write(&file, new),
        None => Ok(()),
    }
}

/// None: it is in there already, or it is no name.
fn with_app(old: &str, app: &str) -> Option<String> {
    let app = app.trim();
    let is_name = !app.is_empty() && !app.contains(['\r', '\n', '#', '!']);
    if !is_name || old.lines().any(|l| l.trim().eq_ignore_ascii_case(app)) {
        return None;
    }
    let end = if old.is_empty() || old.ends_with('\n') { "" } else { "\n" };
    Some(format!("{old}{end}{app}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_question_that_makes_sense_is_heard() {
        let of = |body: &[u8]| read(&mut [&(body.len() as u32).to_le_bytes(), body].concat().as_slice());
        assert_eq!(of(br#"{"mode":"Folder","app":"x.exe"}"#).unwrap().app, "x.exe");
        assert!(of(b"no json").is_err() && of(br#"{"mode":7}"#).is_err());
        assert!(read(&mut [255u8; 4].as_slice()).is_err() && read(&mut [9u8, 0, 0, 0, 1].as_slice()).is_err());
        let mut out = Vec::new();
        write(&mut out, &Answer { ok: true, paths: vec!["C:\\a".into()], ..Answer::default() }).unwrap();
        assert_eq!(out.len(), 4 + u32::from_le_bytes(out[..4].try_into().unwrap()) as usize);
        for name in [r"\\.\pipe\other", r"\\server\pipe\PixelR-pick-1", r"C:\file", r"\\.\pipe\PixelR-pick-..\x"] {
            assert!(hear(name).is_err(), "{name}");
        }
    }

    #[test]
    fn a_program_is_written_down_once() {
        assert_eq!(with_app("", "a.exe").as_deref(), Some("a.exe\n"));
        assert_eq!(with_app("# mine\nb.exe", "a.exe").as_deref(), Some("# mine\nb.exe\na.exe\n"));
        assert!(with_app("A.EXE\n", "a.exe").is_none() && with_app("", " ").is_none() && with_app("", "a\nb").is_none());
    }
}
