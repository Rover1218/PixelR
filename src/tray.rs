// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! An icon by the clock for a window that was closed while something was on its
//! way: that goes on, and the icon says how far it is. Pressed, it shows the
//! window again. In tests nothing is put on anybody's taskbar: it is only
//! written down what would be said.

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Shell::{NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_LARGE_ICON, NIIF_USER, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW, Shell_NotifyIconW};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GCLP_HICON, GCLP_HICONSM, GET_CLASS_LONG_INDEX, GetClassLongPtrW, GetCursorPos, HICON, MF_STRING, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_APP,
};
use windows::core::HSTRING;

use crate::lang::tr;

/// What the window hears when something is done with the icon.
pub const WM_ICON: u32 = WM_APP + 7;
/// What it hears when the words beside the icon are pressed.
pub const WORDS_PRESSED: u32 = NIN_BALLOONUSERCLICK;
/// Comes with `window::WM_SHOW` when it was the icon that was pressed.
pub const PRESSED: usize = 1;
/// The counter in the background has the number before.
const NUMBER: u32 = 2;

/// What was chosen in the icon's menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
    Show,
    Stop,
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: NUMBER, ..Default::default() }
}

/// As much of the words as there is room for, never half a letter.
fn put(words: &str, room: &mut [u16]) {
    let mut n = 0;
    for c in words.chars() {
        let mut units = [0u16; 2];
        let units = c.encode_utf16(&mut units);
        // The last one says that it ends.
        if n + units.len() >= room.len() {
            break;
        }
        room[n..n + units.len()].copy_from_slice(units);
        n += units.len();
    }
    room[n..].fill(0);
}

/// The window's own icon: it was loaded in just the sizes Windows wants.
fn icon(hwnd: HWND, which: GET_CLASS_LONG_INDEX) -> HICON {
    HICON(unsafe { GetClassLongPtrW(hwnd, which) } as *mut _)
}

/// False: Windows didn't take it.
fn tell(mut d: NOTIFYICONDATAW) -> bool {
    d.uFlags |= NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
    d.uCallbackMessage = WM_ICON;
    d.hIcon = icon(d.hWnd, GCLP_HICONSM);
    // The first time, and when Explorer was started again, there is none to change.
    let done = unsafe { Shell_NotifyIconW(NIM_MODIFY, &d).as_bool() || Shell_NotifyIconW(NIM_ADD, &d).as_bool() };
    if !done {
        crate::log::debug("there is no icon by the clock");
    }
    done
}

fn tip(hwnd: HWND, words: &str) -> NOTIFYICONDATAW {
    let mut d = data(hwnd);
    put(&format!("PixelR · {}", tr(words)), &mut d.szTip);
    d
}

fn words(hwnd: HWND, about: &str, words: &str) -> NOTIFYICONDATAW {
    let mut d = tip(hwnd, about);
    d.uFlags = NIF_INFO;
    put(&tr(about), &mut d.szInfoTitle);
    put(&tr(words), &mut d.szInfo);
    d.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON;
    d.hBalloonIcon = icon(hwnd, GCLP_HICON);
    d
}

/// Puts the icon there, or changes what it says when the mouse is on it.
pub fn show(hwnd: HWND, words: &str) {
    #[cfg(test)]
    SAID.with_borrow_mut(|s| s.push(words.into()));
    if !cfg!(test) {
        tell(tip(hwnd, words));
    }
}

/// Says something beside the icon for a moment: what it is about, and more of it.
pub fn say(hwnd: HWND, about: &str, more: &str) {
    #[cfg(test)]
    SAID.with_borrow_mut(|s| s.push(format!("{about}: {more}")));
    if !cfg!(test) {
        tell(words(hwnd, about, more));
    }
}

pub fn gone(hwnd: HWND) {
    #[cfg(test)]
    SAID.with_borrow_mut(|s| s.push("gone".into()));
    if !cfg!(test) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
        }
    }
}

/// Asks what is to be done, where the mouse is. It takes messages until something
/// is chosen, so nobody may be in the middle of one.
pub fn menu(hwnd: HWND) -> Option<Choice> {
    const SHOW: usize = 1;
    const STOP: usize = 2;
    unsafe {
        let m = CreatePopupMenu().ok()?;
        for (n, words) in [(SHOW, "Show"), (STOP, "Stop")] {
            let _ = AppendMenuW(m, MF_STRING, n, &HSTRING::from(&*tr(words)));
        }
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // Or the menu stays when one clicks beside it.
        let _ = SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, None, hwnd, None);
        let _ = DestroyMenu(m);
        match chosen.0 as usize {
            SHOW => Some(Choice::Show),
            STOP => Some(Choice::Stop),
            _ => None,
        }
    }
}

#[cfg(test)]
thread_local! {
    static SAID: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Whether Windows really takes the icon, its words, and its end. It is there for a
/// blink only.
#[cfg(test)]
pub fn live(hwnd: HWND) -> [bool; 4] {
    [tell(tip(hwnd, "Sending 1 file")), tell(tip(hwnd, "Sending 2 files")), tell(words(hwnd, "Sending 2 files", "Done")), unsafe { Shell_NotifyIconW(NIM_DELETE, &data(hwnd)) }.as_bool()]
}

/// What was said since the last look.
#[cfg(test)]
pub fn said() -> Vec<String> {
    SAID.take()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_that_are_too_long_end_with_a_whole_letter() {
        let of = |words: &str| {
            let mut room = [7u16; 6];
            put(words, &mut room);
            let n = room.iter().position(|u| *u == 0).unwrap();
            assert!(room[n..].iter().all(|u| *u == 0));
            String::from_utf16(&room[..n]).unwrap()
        };
        assert_eq!((of(""), of("abc"), of("abcdefgh"), of("abcd😀"), of("ছবিগুলি")), (String::new(), "abc".into(), "abcde".into(), "abcd".into(), "ছবিগু".into()));
    }
}
