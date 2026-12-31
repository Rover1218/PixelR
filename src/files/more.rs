// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Windows' own right-click menu, with all that other programs have put in it.
//! Those programs' code runs in whoever shows the menu, and some of it crashes
//! or hangs: so a process of its own shows it, and ends when it is done with.

use std::cell::RefCell;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Ole::{OleFlushClipboard, OleInitialize, OleUninitialize};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_SFObject, BHID_SFUIObject, GCS_VERBW, CMF_EXTENDEDVERBS, CMF_NORMAL, CMIC_MASK_CONTROL_DOWN, CMIC_MASK_PTINVOKE, CMIC_MASK_SHIFT_DOWN, CMINVOKECOMMANDINFOEX, IContextMenu, IContextMenu2, IContextMenu3,
    IShellFolder, SHCreateItemFromIDList, SHCreateShellItemArrayFromIDLists, SHCreateThreadRef, SHParseDisplayName, SHSetInstanceExplorer, SHSetThreadRef, IShellItem,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Error, HSTRING, IUnknown, Interface, PCSTR, PCWSTR, PSTR, Result, w};

/// The argument that makes a process show the menu; where, and for which
/// window, follows. What it is about comes in through its standard input.
const MENU: &str = "--menu";
/// Behind the others: no menu, but at once what this line in it does.
const PROPERTIES: &str = "properties";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Our numbers for what is in the menu.
const FIRST: u32 = 1;
const LAST: u32 = 0x7FFF;
/// A program that was chosen may need this long to put up a window of its own.
const LINGER: Duration = Duration::from_secs(3);
/// Some never let go again: without a window for this long, nobody is at work.
const FORGOTTEN: Duration = Duration::from_secs(600);
/// The window about files has nothing left to do when it is closed: what it
/// changes in many files it shows with a window, too.
const CLOSED: Duration = Duration::from_secs(5);

/// What the menu is about.
#[derive(Clone, PartialEq, Debug)]
pub enum About {
    /// These files, folders or drives.
    These(Vec<PathBuf>),
    /// The empty space in this folder.
    Space(PathBuf),
}

impl About {
    fn text(&self) -> String {
        let (kind, paths) = match self {
            About::These(all) => ("these", &all[..]),
            About::Space(dir) => ("space", std::slice::from_ref(dir)),
        };
        // No name of a file can have a line's end in it.
        [kind.to_string()].into_iter().chain(paths.iter().map(|p| p.display().to_string())).collect::<Vec<_>>().join("\n")
    }

    fn of_text(text: &str) -> Option<About> {
        let mut lines = text.lines();
        let kind = lines.next()?;
        let paths: Vec<PathBuf> = lines.map(PathBuf::from).collect();
        if paths.is_empty() || !paths.iter().all(|p| p.is_absolute() || super::far::is_far(p)) {
            return None;
        }
        match kind {
            "these" => Some(About::These(paths)),
            "space" => paths.into_iter().next().map(About::Space),
            _ => None,
        }
    }

    /// Where a program that is chosen begins.
    fn folder(&self) -> Option<&Path> {
        match self {
            About::These(all) => all.first()?.parent(),
            About::Space(dir) => Some(dir),
        }
    }
}

/// Has the menu shown at a point of the screen. Waits until it is done with:
/// not on the window's thread.
pub fn show(about: &About, at: POINT, owner: HWND) -> std::result::Result<(), String> {
    ask(about, at, owner, None)
}

/// The same for Windows' window about these files, which other programs have
/// their pages in. Waits until it is closed.
pub fn properties(about: &About, at: POINT, owner: HWND) -> std::result::Result<(), String> {
    ask(about, at, owner, Some(PROPERTIES))
}

fn ask(about: &About, at: POINT, owner: HWND, verb: Option<&str>) -> std::result::Result<(), String> {
    let run = || -> std::io::Result<bool> {
        let args = [at.x.to_string(), at.y.to_string(), (owner.0 as isize).to_string()];
        let mut child = Command::new(std::env::current_exe()?).arg(MENU).args(args).args(verb).stdin(Stdio::piped()).creation_flags(CREATE_NO_WINDOW).spawn()?;
        // It has to come forward, or a click beside the menu wouldn't close it.
        let _ = unsafe { AllowSetForegroundWindow(child.id()) };
        if let Some(mut to) = child.stdin.take() {
            to.write_all(about.text().as_bytes())?;
        }
        Ok(child.wait()?.code() != Some(NO_MENU))
    };
    match run() {
        Ok(true) => Ok(()),
        Ok(false) => Err("Windows has no menu for this.".into()),
        Err(e) => Err(e.to_string()),
    }
}

/// What the process says when there was nothing to show.
const NO_MENU: i32 = 3;

/// Does what `show` asked this process for. None: it is here for something else.
pub fn asked(args: &[String]) -> Option<i32> {
    let [menu, x, y, owner, verb @ ..] = args else { return None };
    if menu != MENU {
        return None;
    }
    // Nothing else is done unasked: a name from outside could be any deed.
    let verb = match verb {
        [] => None,
        [one] if one == PROPERTIES => Some(PROPERTIES),
        _ => return Some(NO_MENU),
    };
    let at = POINT { x: x.parse().ok()?, y: y.parse().ok()? };
    let owner = HWND(owner.parse::<isize>().ok()? as *mut _);
    let mut text = String::new();
    let about = std::io::stdin().read_to_string(&mut text).ok().and_then(|_| About::of_text(&text));
    Some(match about.ok_or_else(Error::empty).and_then(|about| run(&about, at, owner, verb)) {
        Ok(()) => 0,
        Err(e) => {
            crate::log::debug(&format!("Windows' menu wasn't shown: {e}"));
            NO_MENU
        }
    })
}

thread_local! {
    /// Draws the parts of the menu that other programs draw themselves.
    static OPEN: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if matches!(msg, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR | WM_MENUSELECT)
        && let Some(menu) = OPEN.with_borrow(Clone::clone)
    {
        unsafe {
            if let Ok(three) = menu.cast::<IContextMenu3>() {
                let mut answer = LRESULT(0);
                if three.HandleMenuMsg2(msg, wparam, lparam, Some(&mut answer)).is_ok() {
                    return answer;
                }
            } else if let Ok(two) = menu.cast::<IContextMenu2>()
                && two.HandleMenuMsg(msg, wparam, lparam).is_ok()
            {
                return LRESULT(if matches!(msg, WM_DRAWITEM | WM_MEASUREITEM) { 1 } else { 0 });
            }
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Shows the menu, does what is chosen, and stays as long as that needs it. With
/// `verb` that is what is chosen.
fn run(about: &About, at: POINT, owner: HWND, verb: Option<&str>) -> Result<()> {
    unsafe {
        OleInitialize(None)?;
        dark_menus();
        // Programs in the menu hold on to this while they still work here.
        let mut held = 0;
        let mut hold: Option<IUnknown> = None;
        if SHCreateThreadRef(&mut held, &mut hold).is_ok() {
            let _ = SHSetThreadRef(hold.as_ref());
            SHSetInstanceExplorer(hold.as_ref());
        }
        let ours = held;
        let window = window()?;
        let menu = menu_of(about, window)?;
        let popup = Popup::of(&menu, GetKeyState(VK_SHIFT.0.into()) < 0)?;
        OPEN.set(Some(menu.clone()));
        let _ = SetForegroundWindow(window);
        let picked = match verb {
            Some(verb) => verbs(&menu, &popup).into_iter().find(|v| v.1 == verb).ok_or_else(Error::empty)?.0,
            None => TrackPopupMenuEx(popup.0, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, at.x, at.y, window, None).0 as u32,
        };
        OPEN.set(None);
        if picked < FIRST {
            let _ = SetForegroundWindow(owner);
        } else {
            // Also an error when the user only changed their mind.
            if let Err(e) = choose(&menu, picked - FIRST, about, at, window) {
                crate::log::debug(&format!("what was chosen in the menu failed: {e}"));
            }
            // The menu holds on to this process too.
            drop((popup, menu));
            stay(&raw const held, ours, if verb.is_some() { CLOSED } else { FORGOTTEN });
        }
        // What was copied there is still to be had when this process is gone.
        let _ = OleFlushClipboard();
        OleUninitialize();
        Ok(())
    }
}

/// The numbers of the lines that programs know by a name, and those names.
fn verbs(menu: &IContextMenu, popup: &Popup) -> Vec<(u32, String)> {
    // SAFETY: the menu is asked for each of its own lines, with the room it is told.
    unsafe {
        (0..GetMenuItemCount(Some(popup.0)))
            .filter_map(|i| {
                let number = GetMenuItemID(popup.0, i);
                let mut name = [0u16; 100];
                (FIRST..=LAST).contains(&number).then_some(())?;
                menu.GetCommandString((number - FIRST) as usize, GCS_VERBW, None, PSTR(name.as_mut_ptr().cast()), name.len() as u32).ok()?;
                Some((number, String::from_utf16_lossy(name.split(|c| *c == 0).next()?).to_lowercase()))
            })
            .collect()
    }
}

fn choose(menu: &IContextMenu, number: u32, about: &About, at: POINT, window: HWND) -> Result<()> {
    const UNICODE: u32 = 0x4000;
    let down = |vk: u16| unsafe { GetKeyState(vk.into()) } < 0;
    let dir = about.folder().map(HSTRING::from).unwrap_or_default();
    let mut mask = UNICODE | CMIC_MASK_PTINVOKE;
    if down(VK_SHIFT.0) {
        mask |= CMIC_MASK_SHIFT_DOWN;
    }
    if down(VK_CONTROL.0) {
        mask |= CMIC_MASK_CONTROL_DOWN;
    }
    let info = CMINVOKECOMMANDINFOEX {
        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        fMask: mask,
        hwnd: window,
        // A number where a name could be: that is how this one is asked.
        lpVerb: PCSTR(number as usize as *const u8),
        lpVerbW: PCWSTR(number as usize as *const u16),
        lpDirectoryW: if dir.is_empty() { PCWSTR::null() } else { PCWSTR(dir.as_ptr()) },
        nShow: SW_SHOWNORMAL.0,
        ptInvoke: at,
        ..Default::default()
    };
    unsafe { menu.InvokeCommand((&raw const info).cast()) }
}

/// Handles messages until nobody needs this process: no window of it is open,
/// and nobody holds on to it.
///
/// # Safety
/// `held` is counted by Windows, and lives as long as the process does.
unsafe fn stay(held: *const i32, ours: i32, forgotten: Duration) {
    let since = Instant::now();
    let mut seen = since;
    let mut msg = MSG::default();
    loop {
        unsafe {
            MsgWaitForMultipleObjectsEx(None, 100, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if has_windows() {
                seen = Instant::now();
            } else if since.elapsed() > LINGER && (held.read_volatile() <= ours || seen.elapsed() > forgotten) {
                return;
            }
        }
    }
}

/// Whether a window of this process can be seen.
fn has_windows() -> bool {
    unsafe extern "system" fn look(hwnd: HWND, found: LPARAM) -> BOOL {
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == GetCurrentProcessId() && IsWindowVisible(hwnd).as_bool() {
                *(found.0 as *mut bool) = true;
                return false.into();
            }
        }
        true.into()
    }
    let mut found = false;
    let _ = unsafe { EnumWindows(Some(look), LPARAM(&raw mut found as isize)) };
    found
}

/// The menu's owner, which is never seen.
fn window() -> Result<HWND> {
    unsafe {
        let class = w!("PixelRMenu");
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), lpszClassName: class, ..Default::default() };
        RegisterClassW(&wc);
        CreateWindowExW(WS_EX_TOOLWINDOW, class, w!("PixelR"), WS_POPUP, 0, 0, 0, 0, None, None, None, None)
    }
}

/// Menus as dark as Windows' own are, when its apps are. It has no public way
/// to ask for that; without it they are light.
fn dark_menus() {
    type SetPreferredAppMode = unsafe extern "system" fn(i32) -> i32;
    const NUMBER: usize = 135;
    const ALLOW_DARK: i32 = 1;
    // What this number does was something else before Windows 11.
    if !crate::winver::is_11() {
        return;
    }
    unsafe {
        let Ok(themes) = LoadLibraryW(w!("uxtheme.dll")) else { return };
        if let Some(set) = GetProcAddress(themes, PCSTR(NUMBER as *const u8)) {
            // SAFETY: so it is in every Windows 11, and taken by many programs.
            let set: SetPreferredAppMode = std::mem::transmute(set);
            set(ALLOW_DARK);
        }
    }
}

/// A name in the shell's own form, given back when dropped.
struct Pidl(*mut ITEMIDLIST);

impl Pidl {
    fn of(path: &Path) -> Result<Pidl> {
        if super::folder::is_mistaken(path) {
            return Err(Error::empty());
        }
        let mut item = std::ptr::null_mut();
        unsafe { SHParseDisplayName(&HSTRING::from(path), None, &mut item, 0, None)? };
        Ok(Pidl(item))
    }
}

impl Drop for Pidl {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast())) };
    }
}

fn menu_of(about: &About, window: HWND) -> Result<IContextMenu> {
    unsafe {
        match about {
            About::These(paths) => {
                let items = paths.iter().map(|p| Pidl::of(p)).collect::<Result<Vec<_>>>()?;
                let items: Vec<*const ITEMIDLIST> = items.iter().map(|i| i.0.cast_const()).collect();
                SHCreateShellItemArrayFromIDLists(&items)?.BindToHandler(None, &BHID_SFUIObject)
            }
            About::Space(dir) => {
                let item: IShellItem = SHCreateItemFromIDList(Pidl::of(dir)?.0)?;
                let folder: IShellFolder = item.BindToHandler(None, &BHID_SFObject)?;
                folder.CreateViewObject(window)
            }
        }
    }
}

struct Popup(HMENU);

impl Popup {
    fn of(menu: &IContextMenu, more: bool) -> Result<Popup> {
        unsafe {
            let popup = Popup(CreatePopupMenu()?);
            menu.QueryContextMenu(popup.0, 0, FIRST, LAST, CMF_NORMAL | if more { CMF_EXTENDEDVERBS } else { 0 }).ok()?;
            Ok(popup)
        }
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        let _ = unsafe { DestroyMenu(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_it_is_about_arrives_as_it_was() {
        for about in [About::These(vec![r"C:\Work\ছবি 1.txt".into(), r"C:\Work\b".into()]), About::Space(r"C:\Work".into()), About::These(vec![r"E:\".into()])] {
            assert_eq!(About::of_text(&about.text()), Some(about));
        }
        for bad in ["", "these", "space", "these\nWork", "other\nC:\\Work"] {
            assert_eq!(About::of_text(bad), None, "{bad}");
        }
        assert_eq!(asked(&["--tasks".into()]), None);
        // No other deed can be asked for from outside, and nothing is read for it.
        let with = |more: &[&str]| asked(&[&["--menu", "1", "2", "0"], more].concat().iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!((with(&["delete"]), with(&["properties", "delete"])), (Some(NO_MENU), Some(NO_MENU)));
    }

    fn verbs(about: &About) -> Vec<String> {
        unsafe { OleInitialize(None) }.unwrap();
        let menu = menu_of(about, HWND::default()).unwrap();
        let popup = Popup::of(&menu, false).unwrap();
        super::verbs(&menu, &popup).into_iter().map(|v| v.1).collect()
    }

    #[test]
    fn windows_has_a_menu_for_files_and_for_the_space_beside_them() {
        let dir = std::env::temp_dir().join(format!("pixelr-more-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files = [dir.join("a.txt"), dir.join("b.txt")];
        files.iter().for_each(|f| std::fs::write(f, "x").unwrap());
        let of_files = verbs(&About::These(files.to_vec()));
        let of_space = verbs(&About::Space(dir.clone()));
        let nothing = menu_of(&About::These(vec![dir.join("none.txt")]), HWND::default());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(["copy", "delete", "properties"].iter().all(|v| of_files.iter().any(|o| o == v)), "{of_files:?}");
        assert!(of_space.iter().any(|v| v == "properties"), "{of_space:?}");
        assert!(nothing.is_err(), "it isn't there");
    }
}
