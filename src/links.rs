// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The two entries in the Start menu. Each carries the name its window goes by,
//! so Windows shows them as two programs, and one that is pinned to the
//! taskbar stays one button when it is opened.

use std::path::Path;

use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{IShellLinkW, SetCurrentProcessExplicitAppUserModelID, ShellLink};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::core::{GUID, HSTRING, Interface, Result};

use crate::start::{FILES, TASKS};
use crate::taskmgr::view::Role;

/// `pixelr --links <folder>` makes the entries.
pub const LINKS: &str = "--links";

/// What a window is called.
pub fn title(role: Role) -> &'static str {
    match role {
        Role::Tasks => "PixelR Task Manager",
        Role::Files => "PixelR Files",
    }
}

/// The number of its icon in the program, counted from 1.
pub fn icon(role: Role) -> usize {
    match role {
        Role::Tasks => 1,
        Role::Files => 2,
    }
}

fn id(role: Role) -> &'static str {
    match role {
        Role::Tasks => "PixelR.Tasks",
        Role::Files => "PixelR.Files",
    }
}

/// Windows is to take this process for one of the two.
pub fn go_by(role: Role) {
    if let Err(e) = unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(id(role))) } {
        crate::log::debug(&format!("the taskbar won't tell the windows apart: {e}"));
    }
}

/// Makes both entries for `exe` in `folder`; those that are there are renewed.
pub fn make(exe: &Path, folder: &Path) -> Result<()> {
    /// PKEY_AppUserModel_ID
    const NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
    for (role, arg, about) in [(Role::Files, FILES, "File explorer"), (Role::Tasks, TASKS, "Task manager")] {
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe))?;
            link.SetArguments(&HSTRING::from(arg))?;
            link.SetDescription(&HSTRING::from(about))?;
            link.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap_or(exe)))?;
            link.SetIconLocation(&HSTRING::from(exe), icon(role) as i32 - 1)?;
            let store: IPropertyStore = link.cast()?;
            store.SetValue(&NAME, &PROPVARIANT::from(id(role)))?;
            store.Commit()?;
            link.cast::<IPersistFile>()?.Save(&HSTRING::from(folder.join(format!("{}.lnk", title(role))).as_path()), true)?;
        }
    }
    Ok(())
}

/// A shortcut to this in `folder`, beside what is there. Takes COM on this thread.
pub fn shortcut(to: &Path, folder: &Path) -> Result<std::path::PathBuf> {
    let name = to.file_name().map_or_else(|| to.display().to_string().replace([':', '\\'], ""), |n| n.to_string_lossy().into_owned());
    let at = crate::files::ops::free_place(folder, &format!("{name}.lnk"));
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(to))?;
        if let Some(dir) = to.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir))?;
        }
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(at.as_path()), true)?;
    }
    Ok(at)
}

/// The program an entry starts. None: there is none, or it can't be read.
pub fn leads_to(link: &Path) -> Option<std::path::PathBuf> {
    let mut buf = [0u16; 1024];
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(link), STGM_READ).ok()?;
        l.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
    }
    Some(String::from_utf16_lossy(buf.split(|c| *c == 0).next()?).into()).filter(|p: &std::path::PathBuf| !p.as_os_str().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    #[test]
    fn each_entry_opens_its_window_under_its_own_name() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let dir = TestDir::new("links");
        let exe = std::env::current_exe().unwrap();
        make(&exe, &dir.0).unwrap();
        make(&exe, &dir.0).unwrap();
        for (role, arg) in [(Role::Files, FILES), (Role::Tasks, TASKS)] {
            let mut buf = [0u16; 260];
            unsafe {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                link.cast::<IPersistFile>().unwrap().Load(&HSTRING::from(dir.0.join(format!("{}.lnk", title(role))).as_path()), STGM_READ).unwrap();
                link.GetArguments(&mut buf).unwrap();
            }
            assert_eq!(String::from_utf16_lossy(buf.split(|c| *c == 0).next().unwrap()), arg);
        }
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 2);
    }
}
