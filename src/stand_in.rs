// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What Windows starts in Task Manager's place, for everybody on this PC and
//! sometimes as administrator. So it has to lie where only an administrator can
//! write, in Program Files: any program could put something else in the place of
//! a file in the user's own folders. It is a copy of PixelR that only leads on
//! to the user's own one, and that never with more rights than the user has.

use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{DuplicateTokenEx, SecurityImpersonation, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_QUERY, TokenPrimary};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Threading::{
    CREATE_PROCESS_LOGON_FLAGS, CreateProcessWithTokenW, HIGH_PRIORITY_CLASS, OpenProcess, OpenProcessToken, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
};
use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use crate::defaults::same;
use crate::ready;
use crate::start::TASKS;

/// Started by Windows instead of Task Manager; its own arguments follow.
pub const STAND_IN: &str = "--stand-in";

/// Where the copy lies.
pub fn guarded() -> Option<&'static Path> {
    static AT: OnceLock<Option<PathBuf>> = OnceLock::new();
    AT.get_or_init(|| {
        // SAFETY: the text is given back once it was read.
        unsafe {
            let text = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None).ok()?;
            let path = text.to_string().ok().map(|t| PathBuf::from(t).join(r"PixelR\pixelr.exe"));
            CoTaskMemFree(Some(text.0.cast()));
            path
        }
    })
    .as_deref()
}

/// Whether this is that copy.
pub fn is_it(exe: &Path) -> bool {
    guarded().is_some_and(|g| same(g, exe))
}

/// Puts the copy there, as administrator: all of it is there before an older one
/// is touched.
pub fn put(exe: &Path) -> io::Result<PathBuf> {
    let to = guarded().ok_or(io::ErrorKind::NotFound)?.to_path_buf();
    if same(exe, &to) {
        return Ok(to);
    }
    let dir = to.parent().ok_or(io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(dir)?;
    let new = dir.join("pixelr.new");
    std::fs::copy(exe, &new)?;
    // One that runs can't be written over, but it can be renamed.
    let old = dir.join("pixelr.old");
    let _ = std::fs::remove_file(&old);
    if to.exists() {
        std::fs::rename(&to, &old)?;
    }
    std::fs::rename(&new, &to)?;
    let _ = std::fs::remove_file(&old);
    Ok(to)
}

/// Takes it away again, by name, and the folder when nothing else is in it.
pub fn take_away() {
    let Some(at) = guarded() else { return };
    for name in ["pixelr.exe", "pixelr.new", "pixelr.old"] {
        let _ = std::fs::remove_file(at.with_file_name(name));
    }
    if let Some(dir) = at.parent() {
        let _ = std::fs::remove_dir(dir);
    }
}

/// What Windows' call comes to. False: there is nobody to lead on to, so this
/// copy is the task manager itself.
pub fn leads_on() -> bool {
    ready::go_first();
    // One that waits, or is open, whichever version it is.
    if ready::show_any() {
        return true;
    }
    let Some(own) = crate::defaults::own_program().filter(|p| !is_it(p) && p.is_file()) else { return false };
    let raised = ready::is_raised().unwrap_or(true);
    let begun = if raised { as_the_desktop(&own) } else { std::process::Command::new(&own).arg(TASKS).creation_flags(HIGH_PRIORITY_CLASS.0).spawn().map(drop) };
    begun.inspect_err(|e| crate::log::debug(&format!("the user's own PixelR didn't start: {e}"))).is_ok()
}

/// Windows has started us as administrator; the user's own program doesn't get
/// that: it is started with the rights the desktop has.
fn as_the_desktop(exe: &Path) -> io::Result<()> {
    struct Closed(HANDLE);
    impl Drop for Closed {
        fn drop(&mut self) {
            // SAFETY: ours, and closed once.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    let other = |e: windows::core::Error| io::Error::other(e.message());
    // SAFETY: every handle is closed by `Closed`, and the texts live until the end.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid));
        if pid == 0 {
            return Err(io::Error::other("there is no desktop"));
        }
        let desktop = Closed(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(other)?);
        let mut theirs = HANDLE::default();
        OpenProcessToken(desktop.0, TOKEN_DUPLICATE | TOKEN_QUERY, &mut theirs).map_err(other)?;
        let theirs = Closed(theirs);
        let mut same_rights = HANDLE::default();
        DuplicateTokenEx(theirs.0, TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_SESSIONID, None, SecurityImpersonation, TokenPrimary, &mut same_rights).map_err(other)?;
        let same_rights = Closed(same_rights);
        let program = HSTRING::from(exe);
        let mut line: Vec<u16> = format!("\"{}\" {TASKS}", exe.display()).encode_utf16().chain([0]).collect();
        let begin = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
        let mut made = PROCESS_INFORMATION::default();
        CreateProcessWithTokenW(same_rights.0, CREATE_PROCESS_LOGON_FLAGS(0), PCWSTR(program.as_ptr()), Some(PWSTR(line.as_mut_ptr())), PROCESS_CREATION_FLAGS(0), None, PCWSTR::null(), &begin, &mut made).map_err(other)?;
        drop((Closed(made.hProcess), Closed(made.hThread)));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_lies_where_only_an_administrator_can_write() {
        let at = guarded().unwrap();
        assert!(at.is_absolute() && at.ends_with(r"PixelR\pixelr.exe"));
        // Tests don't run as administrator: a file can't be made there.
        let folder = at.parent().unwrap().parent().unwrap();
        if !crate::shell::is_admin() {
            assert!(std::fs::File::create_new(folder.join(format!("PixelR test {}", std::process::id()))).is_err());
        }
        assert!(is_it(at) && !is_it(&std::env::current_exe().unwrap()));
    }
}
