// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The task manager is for when everything else is stuck, so it has to open then.
//! Starting a program takes long on a PC that is full and busy: so its window
//! waits out of sight, loaded and drawn, with its memory held, and is only
//! shown. What has to be started nevertheless goes before other programs.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LUID, WPARAM};
use windows::Win32::Security::{AdjustTokenPrivileges, GetTokenInformation, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_INC_WORKING_SET_NAME, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_ELEVATION_TYPE, TOKEN_PRIVILEGES, TOKEN_QUERY, TokenElevationType, TokenElevationTypeFull};
use windows::Win32::System::Memory::{SETPROCESSWORKINGSETSIZEEX_FLAGS, SetProcessWorkingSetSizeEx};
use windows::Win32::System::ProcessStatus::{K32EmptyWorkingSet, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, GetCurrentProcess, HIGH_PRIORITY_CLASS, OpenProcessToken, PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling, SetPriorityClass,
    SetProcessInformation,
};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, IsHungAppWindow, IsWindowVisible, PostMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_CLOSE};

use crate::taskmgr::view::Role;
use crate::window;

/// Starts the task manager to wait out of sight.
pub const READY: &str = "--ready";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// The user doesn't want it.
    off: bool,
}

fn file() -> PathBuf {
    crate::kept::data_dir().join("ready.json")
}

/// Whether the task manager is to wait when nobody uses it.
pub fn is_wanted() -> bool {
    !crate::kept::load::<Kept>(&file()).unwrap_or_default().off
}

pub fn want(on: bool) -> std::io::Result<()> {
    crate::kept::save(&file(), &Kept { off: !on })
}

/// This program goes before others from now on, and Windows doesn't slow it down
/// to save power. For the task manager, and for what opens it.
pub fn go_first() {
    let state = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED, StateMask: 0 };
    // SAFETY: about this very process, with a state that is there for the call.
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS);
        let _ = SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, (&raw const state).cast(), size_of_val(&state) as u32);
    }
}

const MB: usize = 1 << 20;
/// How long one that waits gets to end.
const GOES_MS: u32 = 3000;

/// How much of what is in use now is held: enough to be shown, and never so
/// much that it would be missed elsewhere.
fn held(in_use: usize) -> (usize, usize) {
    let least = in_use.clamp(4 * MB, 120 * MB);
    (least, least + 64 * MB)
}

/// What this program has in memory now.
pub fn in_use() -> windows::core::Result<usize> {
    let mut now = PROCESS_MEMORY_COUNTERS { cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
    // SAFETY: about this very process, with its size.
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut now, now.cb) }.ok()?;
    Ok(now.WorkingSetSize)
}

/// What isn't needed right now goes back to Windows, and nothing is held any
/// more. What is used again comes back by itself, from memory as a rule.
pub fn give_back() -> windows::core::Result<()> {
    const LEAST_IS_NO_LIMIT: u32 = 2;
    const MOST_IS_NO_LIMIT: u32 = 8;
    // SAFETY: plain calls about this very process.
    unsafe {
        let me = GetCurrentProcess();
        SetProcessWorkingSetSizeEx(me, MB, 64 * MB, SETPROCESSWORKINGSETSIZEEX_FLAGS(LEAST_IS_NO_LIMIT | MOST_IS_NO_LIMIT))?;
        K32EmptyWorkingSet(me).ok()
    }
}

/// What this program has in memory now stays there, however full it gets.
pub fn hold_memory() -> windows::core::Result<()> {
    const LEAST_FOR_SURE: u32 = 1;
    const MOST_IS_NO_LIMIT: u32 = 8;
    // SAFETY: plain calls about this very process.
    unsafe {
        let me = GetCurrentProcess();
        may_hold(me)?;
        let (least, most) = held(in_use()?);
        SetProcessWorkingSetSizeEx(me, least, most, SETPROCESSWORKINGSETSIZEEX_FLAGS(LEAST_FOR_SURE | MOST_IS_NO_LIMIT))
    }
}

/// Every user has the right to that, but it has to be taken.
unsafe fn may_hold(me: HANDLE) -> windows::core::Result<()> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(me, TOKEN_ADJUST_PRIVILEGES, &mut token)?;
        let mut id = LUID::default();
        let done = LookupPrivilegeValueW(None, SE_INC_WORKING_SET_NAME, &mut id).and_then(|()| {
            let p = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Luid: id, Attributes: SE_PRIVILEGE_ENABLED }] };
            AdjustTokenPrivileges(token, false, Some(&p), 0, None, None)
        });
        let _ = CloseHandle(token);
        done
    }
}

fn waiting() -> Option<HWND> {
    unsafe { FindWindowW(window::class(Role::Tasks), None) }.ok()
}

/// Whether this one may wait. One with more rights than the user has otherwise
/// may not: it would be there later without Windows having asked.
pub fn may_wait() -> bool {
    is_wanted() && !is_raised().unwrap_or(true)
}

/// Whether Windows has asked for this program to be an administrator.
pub fn is_raised() -> windows::core::Result<bool> {
    // SAFETY: the token is closed, and the answer has the size that is told.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let (mut kind, mut len) = (TOKEN_ELEVATION_TYPE::default(), 0);
        let done = GetTokenInformation(token, TokenElevationType, Some((&raw mut kind).cast()), size_of_val(&kind) as u32, &mut len);
        let _ = CloseHandle(token);
        done.map(|()| kind == TokenElevationTypeFull)
    }
}

/// Shows the task manager that waits, or the one that is open. False: there is
/// none, or it is stuck itself.
pub fn show() -> bool {
    // Never another version's that only waits.
    if let Ok(exe) = std::env::current_exe() {
        send_away_old(&exe);
    }
    show_any()
}

/// The same, whichever version it is.
pub fn show_any() -> bool {
    let Some(hwnd) = waiting().filter(|w| !unsafe { IsHungAppWindow(*w) }.as_bool()) else { return false };
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        // Only who has the keyboard now can hand it on.
        let _ = AllowSetForegroundWindow(pid);
        PostMessageW(Some(hwnd), window::WM_SHOW, WPARAM(0), LPARAM(0)).is_ok()
    }
}

/// Starts one that waits, unless there is one. Before other programs, from its
/// very beginning.
pub fn prepare() {
    if may_wait() && waiting().is_none() {
        start(READY);
    }
}

/// Starts the task manager to be used now.
pub fn open_now() {
    start(crate::start::TASKS);
}

fn start(how: &str) {
    use std::os::windows::process::CommandExt;
    let begun = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg(how).creation_flags(HIGH_PRIORITY_CLASS.0 | CREATE_NO_WINDOW.0).spawn());
    if let Err(e) = begun {
        crate::log::debug(&format!("the task manager didn't start: {e}"));
    }
}

/// One that waits and isn't this very program: an older version, after an
/// update. It goes; one that is in use stays.
pub fn send_away_old(exe: &Path) {
    send_away(|pid| crate::taskmgr::sys::exe_path(pid).is_none_or(|p| !crate::defaults::same(Path::new(&p), exe)));
}

/// The user doesn't want one to wait any more.
pub fn send_away_waiting() {
    send_away(|_| true);
}

/// Only one that is out of sight. Mostly it is gone when this returns.
fn send_away(goes: impl Fn(u32) -> bool) {
    let Some(hwnd) = waiting() else { return };
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if !IsWindowVisible(hwnd).as_bool() && goes(pid) {
            SendMessageTimeoutW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, GOES_MS, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enough_is_held_and_never_too_much() {
        assert_eq!(held(40 * MB), (40 * MB, 104 * MB));
        assert_eq!((held(0).0, held(900 * MB).0), (4 * MB, 120 * MB));
    }

    #[test]
    fn it_is_known_who_was_given_more_rights() {
        // Tests run as the user who builds: asked for or not, there is an answer.
        assert!(is_raised().is_ok());
    }

    fn limits() -> (usize, u32) {
        let (mut least, mut most, mut flags) = (0, 0, 0);
        unsafe { windows::Win32::System::Memory::GetProcessWorkingSetSizeEx(GetCurrentProcess(), &mut least, &mut most, &mut flags) }.unwrap();
        (least, flags)
    }

    /// One test, as both are about this whole process.
    #[test]
    fn memory_can_be_held_by_every_user_and_given_back() {
        hold_memory().unwrap();
        let (least, flags) = limits();
        assert!(least >= 4 * MB && flags & 1 == 1, "{least} {flags}");
        let unused = vec![1u8; 64 * MB];
        let before = in_use().unwrap();
        give_back().unwrap();
        let (least, flags) = limits();
        assert!(least < 4 * MB && flags & 1 == 0, "{least} {flags}");
        // Other tests go on meanwhile, so not to the last byte.
        let after = in_use().unwrap();
        assert!(after + 32 * MB < before, "{before} {after}");
        assert_eq!(unused[63 * MB], 1, "it is still there, only elsewhere");
    }
}
