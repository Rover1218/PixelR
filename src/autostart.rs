// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Counting in the background: an entry of the user's own that starts
//! `pixelr --count` at sign-in. Only ever written when the user asks for it.

use std::path::Path;

use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW};
use windows::core::{PCWSTR, w};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("PixelR");
/// The one that sees to the taskbar's icon after a sign-in, where folders open here.
const SETTLE_NAME: PCWSTR = w!("PixelR folders");
/// How the program is started to only count.
pub const COUNT: &str = "--count";

fn command(exe: &Path) -> String {
    format!("\"{}\" {COUNT}", exe.display())
}

/// Whether it is started at sign-in.
pub fn is_on() -> bool {
    read(NAME).is_some()
}

fn read(name: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = size_of_val(&buf) as u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) }.ok().ok()?;
    Some(String::from_utf16_lossy(buf.split(|c| *c == 0).next()?))
}

/// Has it started at sign-in, or no longer.
pub fn set(on: bool) -> windows::core::Result<()> {
    write(NAME, on.then(|| command(&std::env::current_exe().unwrap_or_default())))
}

/// Has the taskbar's icon seen to at each sign-in, or no longer.
pub fn set_settle(on: bool) -> windows::core::Result<()> {
    let wanted = on.then(|| format!("\"{}\" {}", std::env::current_exe().unwrap_or_default().display(), crate::defaults::SETTLE));
    if read(SETTLE_NAME) == wanted { Ok(()) } else { write(SETTLE_NAME, wanted) }
}

/// A program that was moved is started from where it is now. Another copy that
/// is still there goes on counting.
pub fn repoint() {
    let exe = std::env::current_exe().unwrap_or_default();
    if read(NAME).is_some_and(|was| is_for(&was, &exe)) {
        lead(&exe);
    }
}

/// Where a PixelR is started at sign-in, it is this one from now on.
pub fn lead(exe: &Path) {
    let now = command(exe);
    if read(NAME).is_some_and(|was| was != now)
        && let Err(e) = write(NAME, Some(now))
    {
        crate::log::debug(&format!("the sign-in entry wasn't updated: {e}"));
    }
}

/// Takes away both entries when they start `exe`, or a PixelR that is gone.
pub fn leave(exe: &Path) {
    for name in [NAME, SETTLE_NAME] {
        if read(name).is_some_and(|c| is_for(&c, exe))
            && let Err(e) = write(name, None)
        {
            crate::log::debug(&format!("a sign-in entry stays: {e}"));
        }
    }
}

fn is_for(command: &str, exe: &Path) -> bool {
    let program = crate::defaults::program(command);
    crate::defaults::same(program, exe) || !program.exists()
}

fn write(name: PCWSTR, command: Option<String>) -> windows::core::Result<()> {
    unsafe {
        match command {
            Some(c) => {
                let wide: Vec<u16> = c.encode_utf16().chain([0]).collect();
                RegSetKeyValueW(HKEY_CURRENT_USER, RUN, name, REG_SZ.0, Some(wide.as_ptr().cast()), (wide.len() * 2) as u32).ok()
            }
            None => match RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, name) {
                ERROR_FILE_NOT_FOUND => Ok(()),
                other => other.ok(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::HSTRING;

    #[test]
    fn an_entry_is_written_read_and_taken_away() {
        // An entry of the test's own, which does nothing if it were left.
        let name = HSTRING::from(format!("PixelR test {}", std::process::id()));
        let name = PCWSTR(name.as_ptr());
        assert_eq!(read(name), None);
        write(name, Some("\"C:\\nothing here.exe\"".into())).unwrap();
        assert_eq!(read(name).as_deref(), Some("\"C:\\nothing here.exe\""));
        write(name, None).unwrap();
        assert_eq!(read(name), None);
        write(name, None).unwrap();
    }

    #[test]
    fn only_the_entries_of_a_program_that_goes_go_with_it() {
        let here = std::env::current_exe().unwrap();
        assert!(is_for(&command(&here), &here) && is_for(&command(Path::new(r"C:\nothing here.exe")), &here));
        assert!(!is_for(&command(Path::new(r"C:\Windows\explorer.exe")), &here), "another copy is still used");
    }

    #[test]
    fn a_path_with_spaces_stays_one_program() {
        assert_eq!(command(Path::new(r"C:\My Apps\pixelr.exe")), r#""C:\My Apps\pixelr.exe" --count"#);
    }
}
