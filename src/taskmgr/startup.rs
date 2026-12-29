// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What starts with Windows for this user: Run entries and the Startup
//! folders. Switching one off is written where Windows' own Task Manager
//! writes it, so both show the same, and nothing is ever deleted.

use std::path::PathBuf;

use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY, REG_BINARY, REG_SAM_FLAGS, REG_VALUE_TYPE, RRF_RT_REG_BINARY, RegCloseKey, RegEnumValueW, RegGetValueW,
    RegOpenKeyExW, RegSetKeyValueW,
};
use windows::Win32::UI::Shell::{FOLDERID_CommonStartup, FOLDERID_Startup, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::{GUID, HSTRING, PCWSTR, PWSTR, Result};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

/// Where an entry stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Place {
    /// This user's.
    Mine,
    /// Every user's: changing it takes an administrator.
    All,
    /// Every user's, for 32-bit programs.
    All32,
    MyFolder,
    AllFolder,
}

impl Place {
    /// The part of the registry that says whether it is on.
    fn approved(self) -> (HKEY, String) {
        let (root, name) = match self {
            Place::Mine => (HKEY_CURRENT_USER, "Run"),
            Place::All => (HKEY_LOCAL_MACHINE, "Run"),
            Place::All32 => (HKEY_LOCAL_MACHINE, "Run32"),
            Place::MyFolder => (HKEY_CURRENT_USER, "StartupFolder"),
            Place::AllFolder => (HKEY_LOCAL_MACHINE, "StartupFolder"),
        };
        (root, format!(r"{APPROVED}\{name}"))
    }

    pub fn is_mine(self) -> bool {
        matches!(self, Place::Mine | Place::MyFolder)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub place: Place,
    /// Its name in the registry, or the file's.
    pub name: String,
    pub command: String,
    pub on: bool,
}

/// With what `%NAME%` stands for in place of it.
pub fn unfolded(text: &str) -> String {
    let mut parts = text.split('%');
    let mut out = parts.next().unwrap_or_default().to_string();
    while let Some(name) = parts.next() {
        match (std::env::var(name), parts.next()) {
            (Ok(value), Some(after)) => out += &(value + after),
            (_, Some(after)) => out += &format!("%{name}%{after}"),
            (_, None) => out += &format!("%{name}"),
        }
    }
    out
}

/// The program in a command line: in quotes, or up to its ".exe".
pub fn program_of(command: &str) -> String {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        return rest.split('"').next().unwrap_or_default().to_string();
    }
    let lower = command.to_ascii_lowercase();
    lower.find(".exe").map_or_else(|| command.split_whitespace().next().unwrap_or_default().to_string(), |i| command[..i + 4].to_string())
}

/// Windows' mark: an even first number is on, an odd one off; none is on.
fn is_on(mark: Option<&[u8]>) -> bool {
    mark.and_then(|m| m.first()).is_none_or(|b| b % 2 == 0)
}

pub fn entries() -> Vec<Entry> {
    let run = |place: Place, root: HKEY, view: REG_SAM_FLAGS| {
        values(root, RUN, view).into_iter().filter(|(_, command)| !command.trim().is_empty()).map(move |(name, command)| (place, name, command)).collect::<Vec<_>>()
    };
    let folder = |place: Place, id: &GUID| files(id).into_iter().map(move |(name, path)| (place, name, path)).collect::<Vec<_>>();
    [
        run(Place::Mine, HKEY_CURRENT_USER, REG_SAM_FLAGS(0)),
        run(Place::All, HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY),
        run(Place::All32, HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY),
        folder(Place::MyFolder, &FOLDERID_Startup),
        folder(Place::AllFolder, &FOLDERID_CommonStartup),
    ]
    .into_iter()
    .flatten()
    .map(|(place, name, command)| Entry { on: is_on(mark(place, &name).as_deref()), place, name, command })
    .collect()
}

/// The names and texts of a key's values.
pub fn values(root: HKEY, path: &str, view: REG_SAM_FLAGS) -> Vec<(String, String)> {
    let mut key = HKEY::default();
    let mut all = Vec::new();
    unsafe {
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ | view, &mut key) != ERROR_SUCCESS {
            return all;
        }
        for i in 0.. {
            let (mut name, mut data) = ([0u16; 512], [0u16; 4096]);
            let (mut name_len, mut data_len) = (name.len() as u32, size_of_val(&data) as u32);
            let mut kind = 0u32;
            match RegEnumValueW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut name_len, None, Some(&mut kind), Some(data.as_mut_ptr().cast()), Some(&mut data_len)) {
                ERROR_SUCCESS => {}
                // Longer than any command: the ones after it still count.
                ERROR_MORE_DATA => continue,
                _ => break,
            }
            // Texts only: plain, or with %names% in them.
            if [1, 2].contains(&kind) {
                let text = String::from_utf16_lossy(data[..data_len as usize / 2].split(|c| *c == 0).next().unwrap_or_default());
                all.push((String::from_utf16_lossy(&name[..name_len as usize]), text));
            }
        }
        let _ = RegCloseKey(key);
    }
    all
}

/// The files of a Startup folder: their names and paths.
fn files(folder: &GUID) -> Vec<(String, String)> {
    let path = unsafe {
        let Ok(p) = SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None) else { return Vec::new() };
        let path = p.to_string().map(PathBuf::from);
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0.cast()));
        path
    };
    let Some(inside) = path.ok().and_then(|p| std::fs::read_dir(p).ok()) else { return Vec::new() };
    inside
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path().to_string_lossy().into_owned()))
        .filter(|(name, _)| !name.eq_ignore_ascii_case("desktop.ini"))
        .collect()
}

fn mark(place: Place, name: &str) -> Option<Vec<u8>> {
    let (root, path) = place.approved();
    let mut buf = [0u8; 64];
    let mut len = buf.len() as u32;
    let read = unsafe { RegGetValueW(root, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_BINARY, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
    (read == ERROR_SUCCESS).then(|| buf[..len as usize].to_vec())
}

/// Switches an entry on or off. Those of all users take an administrator.
pub fn set(place: Place, name: &str, on: bool) -> Result<()> {
    let (root, path) = place.approved();
    // Twelve bytes, as Windows writes them: the mark, and when it was set.
    let bytes = [if on { 2u8 } else { 3 }, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let kind: REG_VALUE_TYPE = REG_BINARY;
    unsafe { RegSetKeyValueW(root, &HSTRING::from(path), PCWSTR(HSTRING::from(name).as_ptr()), kind.0, Some(bytes.as_ptr().cast()), bytes.len() as u32) }.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_in_a_path_are_replaced_by_what_they_stand_for() {
        let windows = std::env::var("WINDIR").unwrap();
        assert_eq!(unfolded(r"%WINDIR%\a%WinDir%.exe"), format!(r"{windows}\a{windows}.exe"));
        assert_eq!((unfolded("plain").as_str(), unfolded("100% of %PIXELR_NONE% x").as_str(), unfolded("%WINDIR").as_str()), ("plain", "100% of %PIXELR_NONE% x", "%WINDIR"));
    }

    #[test]
    fn the_program_is_taken_out_of_its_command() {
        assert_eq!(program_of(r#""C:\My Apps\a.exe" --quiet"#), r"C:\My Apps\a.exe");
        assert_eq!(program_of(r"C:\My Apps\a.EXE -x"), r"C:\My Apps\a.EXE");
        assert_eq!(program_of("rundll32 thing"), "rundll32");
        assert_eq!(program_of(""), "");
    }

    #[test]
    fn windows_marks_say_what_is_on() {
        assert!(is_on(None) && is_on(Some(&[2, 0])) && is_on(Some(&[6, 0])));
        assert!(!is_on(Some(&[3, 0])) && !is_on(Some(&[7])));
    }

    #[test]
    fn a_mark_is_written_and_read_again() {
        // A name no program has; taken away at the end.
        let name = format!("PixelR test {}", std::process::id());
        set(Place::Mine, &name, false).unwrap();
        assert!(!is_on(mark(Place::Mine, &name).as_deref()));
        set(Place::Mine, &name, true).unwrap();
        assert_eq!(mark(Place::Mine, &name).map(|m| (m.len(), is_on(Some(&m)))), Some((12, true)));
        let (root, path) = Place::Mine.approved();
        unsafe { windows::Win32::System::Registry::RegDeleteKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name.as_str())) }.ok().unwrap();
        assert_eq!(mark(Place::Mine, &name), None);
    }

    #[test]
    fn reading_the_entries_works() {
        assert!(entries().iter().all(|e| !e.name.is_empty() || !e.command.is_empty()));
    }
}
