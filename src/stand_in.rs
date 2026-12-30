// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What Windows starts in Task Manager's place, for everybody on this PC and
//! sometimes as administrator. So it has to lie where only an administrator can
//! write, in Program Files: any program could put something else in the place of
//! a file in the user's own folders. It is a copy of PixelR that only leads on
//! to the user's own one, and that never with more rights than the user has.

use std::fs::File;
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{DuplicateTokenEx, GetTokenInformation, SecurityImpersonation, TOKEN_ELEVATION_TYPE, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_QUERY, TokenElevationType, TokenElevationTypeFull, TokenPrimary};
use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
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

/// Whether the copy there is another version than the program at `exe`.
pub fn is_outdated(exe: &Path) -> bool {
    guarded().is_some_and(|g| are_different(g, exe))
}

/// By their first page, which says when they were made and how large each part
/// is. False when one of them can't be read: then nothing is known.
fn are_different(a: &Path, b: &Path) -> bool {
    const PAGE: u64 = 4096;
    let begin = |p: &Path| -> io::Result<(u64, Vec<u8>)> {
        let (file, mut page) = (File::open(p)?, Vec::new());
        let size = file.metadata()?.len();
        io::Read::read_to_end(&mut io::Read::take(file, PAGE), &mut page)?;
        Ok((size, page))
    };
    matches!((begin(a), begin(b)), (Ok(a), Ok(b)) if a != b)
}

/// This very program's file, held so that nobody can change or move it. Windows
/// says where the file that runs is now, also when it was renamed meanwhile and
/// another one lies in its place.
fn own_file() -> io::Result<(File, PathBuf)> {
    let runs = || crate::taskmgr::sys::exe_path(std::process::id()).map(PathBuf::from).ok_or(io::ErrorKind::NotFound);
    let at = runs()?;
    let file = File::options().read(true).share_mode(FILE_SHARE_READ.0).open(&at)?;
    if runs()? == at { Ok((file, at)) } else { Err(io::Error::other("the program was moved meanwhile")) }
}

/// Puts a copy of this program there, as administrator: all of it is there
/// before an older one is touched.
pub fn put() -> io::Result<PathBuf> {
    let to = guarded().ok_or(io::ErrorKind::NotFound)?.to_path_buf();
    let (mut file, at) = own_file()?;
    if same(&at, &to) {
        return Ok(to);
    }
    let dir = to.parent().ok_or(io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(dir)?;
    let new = dir.join("pixelr.new");
    io::copy(&mut file, &mut File::create(&new)?)?;
    // One that runs can't be written over, but it can be renamed.
    let old = dir.join("pixelr.old");
    let _ = std::fs::remove_file(&old);
    if to.exists() {
        std::fs::rename(&to, &old)?;
    }
    if let Err(e) = std::fs::rename(&new, &to) {
        // Windows starts what is called like this, for everybody: it has to be there.
        let _ = std::fs::rename(&old, &to);
        return Err(e);
    }
    let _ = std::fs::remove_file(&old);
    Ok(to)
}

/// Takes it away again, by name, and the folder when nothing else is in it.
pub fn take_away() {
    let Some(at) = guarded() else { return };
    // One that was just told to end needs a moment for that.
    for _ in 0..50 {
        for name in ["pixelr.exe", "pixelr.new", "pixelr.old"] {
            let _ = std::fs::remove_file(at.with_file_name(name));
        }
        if !at.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if let Some(dir) = at.parent() {
        // What it kept while it was alone. Nobody else can have put anything there.
        let _ = std::fs::remove_dir_all(dir.join("data"));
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
    let own = crate::defaults::own_program().filter(|p| !is_it(p) && p.is_file());
    let begun = |e: io::Result<()>| e.inspect_err(|e| crate::log::debug(&format!("Task Manager wasn't led on: {e}"))).is_ok();
    if !ready::is_raised().unwrap_or(true) {
        return own.is_some_and(|own| begun(std::process::Command::new(own).arg(TASKS).creation_flags(HIGH_PRIORITY_CLASS.0).spawn().map(drop)));
    }
    // Whatever the user's folders and settings say is only done with the user's rights.
    own.is_some_and(|own| begun(as_the_desktop(&own, TASKS))) || std::env::current_exe().is_ok_and(|me| begun(as_the_desktop(&me, TASKS)))
}

/// This copy, as administrator: only when there is no desktop to lead on to. It
/// touches nothing then that the user could have changed.
pub fn is_alone() -> bool {
    static ALONE: OnceLock<bool> = OnceLock::new();
    *ALONE.get_or_init(|| std::env::current_exe().is_ok_and(|me| is_it(&me)) && ready::is_raised().unwrap_or(true))
}

/// Windows has started us as administrator; the user's own program doesn't get
/// that: it is started with the rights the desktop has, and `args` as they are.
pub fn as_the_desktop(exe: &Path, args: &str) -> io::Result<()> {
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
        // A desktop that is administrator itself has no fewer rights to give.
        let (mut kind, mut len) = (TOKEN_ELEVATION_TYPE::default(), 0);
        GetTokenInformation(theirs.0, TokenElevationType, Some((&raw mut kind).cast()), size_of_val(&kind) as u32, &mut len).map_err(other)?;
        if kind == TokenElevationTypeFull {
            return Err(io::Error::other("the desktop runs as administrator"));
        }
        let mut same_rights = HANDLE::default();
        DuplicateTokenEx(theirs.0, TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_SESSIONID, None, SecurityImpersonation, TokenPrimary, &mut same_rights).map_err(other)?;
        let same_rights = Closed(same_rights);
        let program = HSTRING::from(exe);
        let mut line: Vec<u16> = format!("\"{}\" {args}", exe.display()).encode_utf16().chain([0]).collect();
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
    fn what_is_copied_is_the_program_that_runs() {
        let (mut file, at) = own_file().unwrap();
        assert!(same(&at, &std::env::current_exe().unwrap()));
        let mut begin = [0; 2];
        io::Read::read_exact(&mut file, &mut begin).unwrap();
        assert_eq!(&begin, b"MZ");
        assert!(File::options().write(true).open(&at).is_err(), "nobody can change it meanwhile");
    }

    #[test]
    fn another_version_is_told_by_its_first_page() {
        let dir = crate::kept::TestDir::new("stand-in version");
        let at = |name: &str, text: &[u8]| {
            let p = dir.0.join(name);
            std::fs::write(&p, text).unwrap();
            p
        };
        let (one, same, other) = (at("a", b"MZ made at 1"), at("b", b"MZ made at 1"), at("c", b"MZ made at 2"));
        assert!(!are_different(&one, &same) && are_different(&one, &other));
        assert!(!are_different(&one, &dir.0.join("none")), "without a copy nothing is old");
    }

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
