// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! `pixelr --count`: counts for the History page while no window is open, with
//! an icon by the clock that shows how busy the processor is. A click opens
//! PixelR, and so does Ctrl+Alt+Esc.

use std::cell::Cell;
use std::os::windows::process::CommandExt;

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, VK_ESCAPE};
use windows::Win32::UI::Shell::{NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use crate::autostart::{self, COUNT};
use crate::ready;
use crate::taskmgr::counter::Counter;
use crate::taskmgr::{calc, sys};

pub const CLASS: PCWSTR = w!("PixelRCounting");
const WM_ICON: u32 = WM_APP + 1;
const EVERY_MS: u32 = 2000;
const OPEN: usize = 1;
const STOP: usize = 2;

thread_local! {
    /// (idle, all) processor time at the last look.
    static BEFORE: Cell<Option<(u64, u64)>> = const { Cell::new(None) };
    /// Explorer's word for "the taskbar is new": the icon has to come again.
    static TASKBAR: Cell<u32> = const { Cell::new(0) };
    /// How often it was looked, every two seconds.
    static LOOKS: Cell<u32> = const { Cell::new(0) };
}

/// Counts until it is told to end.
pub fn run() -> Result<()> {
    unsafe {
        if FindWindowW(CLASS, None).is_ok() {
            return Ok(());
        }
        let instance = GetModuleHandleW(None)?;
        let wc = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(wndproc), hInstance: instance.into(), lpszClassName: CLASS, ..Default::default() };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, w!("PixelR counting"), WS_OVERLAPPED, 0, 0, 0, 0, None, None, Some(instance.into()), None)?;
        let counter = Counter::start(|_| {}).map_err(|e| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, e.to_string()))?;
        // It has to answer the keys also when nothing else does.
        ready::go_first();
        if let Ok(exe) = std::env::current_exe() {
            ready::send_away_old(&exe);
        }
        TASKBAR.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        show(hwnd, true);
        SetTimer(Some(hwnd), 1, EVERY_MS, None);
        // Another program may have it: then there is none, that's all.
        let _ = RegisterHotKey(Some(hwnd), 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_ESCAPE.0.into());
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
        // Saves what it has.
        drop(counter);
    }
    Ok(())
}

/// Has the task manager wait, where the user wants that: also when it was ended
/// or has crashed. Not right after a sign-in, when everything starts.
fn see_to_the_other() {
    const FIRST: u32 = 10;
    const EVERY: u32 = 15;
    let n = LOOKS.get().wrapping_add(1);
    LOOKS.set(n);
    if n >= FIRST && (n - FIRST).is_multiple_of(EVERY) {
        if n == FIRST {
            // Now it has all it needs itself.
            if let Err(e) = ready::hold_memory() {
                crate::log::debug(&format!("the memory isn't held: {e}"));
            }
        }
        // One that was in use during an update waits as the old program now.
        if let Ok(exe) = std::env::current_exe() {
            ready::send_away_old(&exe);
        }
        ready::prepare();
    }
}

/// How busy the processor was since the last look, in percent.
fn busy() -> f32 {
    let Some(now) = sys::system_times() else { return 0.0 };
    let before = BEFORE.replace(Some(now)).unwrap_or(now);
    calc::cores_percent(&[before], &[now]).first().copied().unwrap_or(0.0)
}

/// The icon's pixels: a frame, filled from below. `side` pixels square, BGRA.
fn pixels(side: usize, percent: f32) -> Vec<u8> {
    const FRAME: [u8; 4] = [0xFA, 0x63, 0x6E, 0xFF];
    const FILL: [u8; 4] = [0xF0, 0xE3, 0x36, 0xFF];
    const BACK: [u8; 4] = [0x30, 0x18, 0x1C, 0xFF];
    let edge = (side / 10).max(1);
    let inner = side - 2 * edge;
    // A little is seen as soon as there is some.
    let full = ((percent.clamp(0.0, 100.0) / 100.0 * inner as f32).round() as usize).max(usize::from(percent >= 1.0));
    (0..side * side)
        .flat_map(|i| {
            let (x, y) = (i % side, i / side);
            let inside = (edge..side - edge).contains(&x) && (edge..side - edge).contains(&y);
            if !inside { FRAME } else if y >= side - edge - full { FILL } else { BACK }
        })
        .collect()
}

fn icon(percent: f32) -> Option<HICON> {
    unsafe {
        let side = GetSystemMetrics(SM_CXSMICON).max(16);
        let px = pixels(side as usize, percent);
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: side, biHeight: -side, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let colour = CreateDIBSection(None, &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        std::ptr::copy_nonoverlapping(px.as_ptr(), bits.cast::<u8>(), px.len());
        let mask = CreateBitmap(side, side, 1, 1, None);
        let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: colour, ..Default::default() });
        let _ = DeleteObject(colour.into());
        let _ = DeleteObject(mask.into());
        icon.ok()
    }
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, ..Default::default() }
}

/// Puts the icon by the clock, or draws it anew.
fn show(hwnd: HWND, first: bool) {
    let percent = busy();
    let Some(icon) = icon(percent) else { return };
    let mut d = data(hwnd);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = WM_ICON;
    d.hIcon = icon;
    let m = sys::memory();
    let tip = format!("PixelR · processor {percent:.0}% · memory {:.0}%", m.used as f64 * 100.0 / m.total.max(1) as f64);
    for (to, from) in d.szTip.iter_mut().zip(tip.encode_utf16().chain([0])) {
        *to = from;
    }
    unsafe {
        let _ = Shell_NotifyIconW(if first { NIM_ADD } else { NIM_MODIFY }, &d);
        let _ = DestroyIcon(icon);
    }
}

/// One that waits is only shown: nothing has to be started for that.
fn open() {
    if !ready::show() {
        ready::open_now();
    }
}

fn menu(hwnd: HWND) {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(m, MF_STRING, OPEN, w!("Open PixelR"));
        let _ = AppendMenuW(m, MF_STRING, STOP, w!("Stop counting in the background"));
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // Or the menu stays when one clicks beside it.
        let _ = SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, None, hwnd, None);
        let _ = DestroyMenu(m);
        match chosen.0 as usize {
            OPEN => open(),
            STOP => {
                if let Err(e) = autostart::set(false) {
                    crate::log::debug(&format!("the sign-in entry stays: {e}"));
                }
                let _ = DestroyWindow(hwnd);
            }
            _ => {}
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_ICON if lparam.0 as u32 & 0xFFFF == WM_LBUTTONUP => open(),
            WM_ICON if lparam.0 as u32 & 0xFFFF == WM_RBUTTONUP => menu(hwnd),
            WM_HOTKEY => open(),
            WM_TIMER => {
                show(hwnd, false);
                see_to_the_other();
            }
            WM_CLOSE => drop(DestroyWindow(hwnd)),
            WM_ENDSESSION if wparam.0 != 0 => drop(DestroyWindow(hwnd)),
            WM_DESTROY => {
                let _ = Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
                PostQuitMessage(0);
            }
            // Explorer was started again.
            _ if msg != 0 && msg == TASKBAR.get() => {
                show(hwnd, true);
                // And has taken its own icon back.
                crate::shell::aside("icon", || crate::defaults::settle(std::time::Duration::from_secs(60)));
            }
            _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
        }
        LRESULT(0)
    }
}

/// Starts the one in the background.
pub fn start() {
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    let started = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg(COUNT).creation_flags(DETACHED_PROCESS).spawn());
    if let Err(e) = started {
        crate::log::debug(&format!("counting in the background didn't start: {e}"));
    }
}

/// After a new version was put in place: the one that runs is still the old
/// one. It is ended, when there is one, and started again.
pub fn renew() {
    const WAIT: u32 = 10_000;
    // Nobody else would do it where nothing counts in the background.
    if let Ok(exe) = std::env::current_exe() {
        ready::send_away_old(&exe);
    }
    unsafe {
        let Ok(hwnd) = FindWindowW(CLASS, None) else { return };
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let process = OpenProcess(PROCESS_SYNCHRONIZE, false, pid);
        stop();
        if let Ok(process) = process {
            // It saves what it has counted first.
            WaitForSingleObject(process, WAIT);
            let _ = CloseHandle(process);
        }
    }
    start();
}

/// Tells it to end.
pub fn stop() {
    unsafe {
        if let Ok(hwnd) = FindWindowW(CLASS, None) {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_fills_from_below() {
        let filled = |percent| pixels(16, percent).chunks_exact(4).filter(|p| p[1] == 0xE3).count();
        assert_eq!((filled(0.0), filled(100.0), filled(500.0)), (0, 14 * 14, 14 * 14));
        assert_eq!((filled(50.0), filled(1.0)), (7 * 14, 14), "a little is seen too");
        assert_eq!(pixels(20, 30.0).len(), 20 * 20 * 4);
        let half = pixels(16, 50.0);
        assert!(half[(14 * 16 + 8) * 4 + 1] == 0xE3 && half[(2 * 16 + 8) * 4 + 1] != 0xE3, "the lower part");
    }
}
