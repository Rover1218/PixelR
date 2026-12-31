// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What Windows does for us: showing a file in its folder, the clipboard, and
//! starting programs. What may take a while runs on a thread of its own.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, GlobalFree, HANDLE, HLOCAL, HWND, LocalFree};
use windows::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSidToSidW};
use windows::Win32::Security::{GetTokenInformation, LookupAccountSidW, PSID, SID_NAME_USE, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject};
use windows::Win32::System::Com::{CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{
    CFSTR_PREFERREDDROPEFFECT, DROPFILES, DragQueryFileW, FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_Videos, HDROP,
    DesktopWallpaper, IDesktopWallpaper, KF_FLAG_DEFAULT, OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OPENASINFO, SEE_MASK_FLAG_NO_UI, SEE_MASK_INVOKEIDLIST, SEE_MASK_NOASYNC, SHOpenWithDialog, SHELLEXECUTEINFOW, SHGetKnownFolderPath, ShellExecuteExW, SHOpenFolderAndSelectItems, SHParseDisplayName, ShellExecuteW,
    FILEOPENDIALOGOPTIONS, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetShellWindow, GetWindowThreadProcessId, HICON, SW_SHOWNORMAL};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetLogicalDrives, GetVolumeInformationW};
use windows::Win32::System::Registry::{HKEY, HKEY_CLASSES_ROOT, HKEY_LOCAL_MACHINE, KEY_READ, REG_SAM_FLAGS, RegCloseKey, RegOpenKeyExW};
use windows::core::{GUID, HSTRING, PCSTR, PCWSTR, PWSTR, Result, w};

use crate::files::draw::{Drive, Shortcut};

/// Runs `job` on a thread that may talk to the shell.
pub fn aside(name: &str, job: impl FnOnce() + Send + 'static) {
    let spawned = std::thread::Builder::new().name(name.into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        job();
    });
    if let Err(e) = spawned {
        crate::log::debug(&format!("no thread for {name}: {e}"));
    }
}

/// The same for what asks the internet: that waits better this way.
pub fn aside_waiting(name: &str, job: impl FnOnce() + Send + 'static) {
    let spawned = std::thread::Builder::new().name(name.into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        job();
    });
    if let Err(e) = spawned {
        crate::log::debug(&format!("no thread for {name}: {e}"));
    }
}

/// Opens one of our own addresses in the browser: never as administrator, also
/// when we are.
pub fn browse(address: &'static str) {
    aside("browse", move || open_address(address));
}

/// Whether Windows knows files that end like this.
pub fn knows_ending(end: &str) -> bool {
    let mut key = HKEY::default();
    // SAFETY: the key is closed again.
    unsafe {
        let known = !end.is_empty() && !end.contains('\\') && RegOpenKeyExW(HKEY_CLASSES_ROOT, &HSTRING::from(format!(".{end}")), None, KEY_READ, &mut key).is_ok();
        if known {
            let _ = RegCloseKey(key);
        }
        known
    }
}

/// Opens the folder `path` is in, with it chosen.
pub fn show_in_folder(path: String) {
    aside("show", move || unsafe {
        let mut item = std::ptr::null_mut();
        let shown = SHParseDisplayName(&HSTRING::from(&path), None, &mut item, 0, None).and_then(|()| SHOpenFolderAndSelectItems(item, None, 0));
        CoTaskMemFree(Some(item.cast()));
        if let Err(e) = shown {
            crate::log::debug(&format!("showing a file failed: {e}"));
        }
    });
}

/// How much is in use on the drive this folder is the whole of. None: it is
/// only a part of it, and nobody knows how much.
pub fn used_on(root: &std::path::Path) -> Option<u64> {
    root.parent().is_none().then_some(())?;
    let (mut free, mut all) = (0, 0);
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(root), None, Some(&mut all), Some(&mut free)) }.ok()?;
    Some(all.saturating_sub(free))
}

/// Servers and cloud drives that were added.
fn servers() -> Vec<Shortcut> {
    use crate::files::server::{self, Kind};
    server::all().into_iter().map(|s| Shortcut { name: s.title(), path: s.address().into(), glyph: if s.server.kind == Kind::Cloud { '\u{E753}' } else { '\u{E839}' }, drive: None, pinned: false }).collect()
}

/// Lets the user choose files, in Windows' own window. Empty: none after all.
pub fn choose_files(hwnd: isize, begin: Option<&Path>, title: &str) -> Vec<PathBuf> {
    choose(hwnd, begin, title, FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST)
}

/// The same for one folder.
pub fn choose_folder(hwnd: isize, begin: &Path, title: &str) -> Option<PathBuf> {
    choose(hwnd, Some(begin), title, FOS_PICKFOLDERS | FOS_PATHMUSTEXIST).pop()
}

fn choose(hwnd: isize, begin: Option<&Path>, title: &str, how: FILEOPENDIALOGOPTIONS) -> Vec<PathBuf> {
    let ask = || -> Result<Vec<PathBuf>> {
        // SAFETY: plain calls on objects that live until the end; the texts are given back.
        unsafe {
            let window: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            window.SetOptions(window.GetOptions()? | FOS_FORCEFILESYSTEM | how)?;
            window.SetTitle(&HSTRING::from(title))?;
            if let Some(folder) = begin.and_then(|b| SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(b.as_os_str()), None).ok()) {
                window.SetFolder(&folder)?;
            }
            window.Show(Some(HWND(hwnd as *mut _)))?;
            let all = window.GetResults()?;
            (0..all.GetCount()?)
                .map(|i| {
                    let text = all.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                    let path = PathBuf::from(text.to_string().unwrap_or_default());
                    CoTaskMemFree(Some(text.0.cast()));
                    Ok(path)
                })
                .collect()
        }
    };
    // Closed without a choice is an error too, for Windows.
    ask().unwrap_or_default()
}

/// The user's own folder.
pub fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").map_or_else(|| PathBuf::from("C:\\"), PathBuf::from)
}

/// Where downloads go, wherever the user has put that.
pub fn downloads() -> Option<PathBuf> {
    known(&FOLDERID_Downloads)
}

/// The same for what lies on the desktop.
pub fn desktop() -> Option<PathBuf> {
    known(&FOLDERID_Desktop)
}

fn known(folder: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None).ok()?;
        let path = p.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(p.0.cast()));
        path
    }
}

/// Whether PixelR runs as administrator.
pub fn is_admin() -> bool {
    unsafe { windows::Win32::UI::Shell::IsUserAnAdmin() }.as_bool()
}

/// What Windows calls somebody, as text.
pub fn sid_text(sid: PSID) -> Option<String> {
    unsafe {
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(sid, &mut text).ok()?;
        let s = text.to_string().ok();
        LocalFree(Some(HLOCAL(text.0.cast())));
        s
    }
}

/// Whose this program is.
pub fn user_sid() -> Option<String> {
    sid_of(unsafe { GetCurrentProcess() })
}

/// Whose a process is.
fn sid_of(process: HANDLE) -> Option<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        // u64 keeps the pointer in it where it belongs.
        let mut buf = [0u64; 32];
        let mut len = 0;
        let read = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), size_of_val(&buf) as u32, &mut len);
        let _ = CloseHandle(token);
        read.ok()?;
        // SAFETY: a TOKEN_USER, and the SID it points to lies in `buf` too.
        sid_text((*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

/// Who sits before the screen.
pub fn desktop_sid() -> Option<String> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid));
        let desktop = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let theirs = sid_of(desktop);
        let _ = CloseHandle(desktop);
        theirs
    }
}

/// Whether this program is theirs. An administrator somebody else has called
/// for isn't.
pub fn is_the_desktops() -> bool {
    desktop_sid().is_some_and(|theirs| user_sid() == Some(theirs))
}

/// The name of somebody Windows knows by this number.
pub fn name_of(sid: &str) -> Option<String> {
    unsafe {
        let mut psid = PSID::default();
        ConvertStringSidToSidW(&HSTRING::from(sid), &mut psid).ok()?;
        let (mut name, mut domain) = ([0u16; 256], [0u16; 256]);
        let (mut n, mut d) = (name.len() as u32, domain.len() as u32);
        let found = LookupAccountSidW(None, psid, Some(PWSTR(name.as_mut_ptr())), &mut n, Some(PWSTR(domain.as_mut_ptr())), &mut d, &mut SID_NAME_USE::default());
        LocalFree(Some(HLOCAL(psid.0)));
        found.ok().map(|()| String::from_utf16_lossy(&name[..n as usize]))
    }
}

/// Starts this program again as administrator; false when the user said no.
pub fn restart_as_admin(args: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    // Above 32 is Windows' way of saying yes.
    let r = unsafe { ShellExecuteW(None, w!("runas"), &HSTRING::from(exe.as_os_str()), &HSTRING::from(args), None, SW_SHOWNORMAL) };
    r.0 as usize > 32
}

/// The clipboard, open until dropped.
struct Clipboard;

impl Clipboard {
    fn open(hwnd: HWND) -> Result<Clipboard> {
        // Another program may be at it for a moment.
        for _ in 0..5 {
            if unsafe { OpenClipboard(Some(hwnd)) }.is_ok() {
                return Ok(Clipboard);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        Err(windows::core::Error::from_thread())
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

pub fn copy_text(hwnd: HWND, text: &str) -> Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)?;
        let at = GlobalLock(mem);
        if at.is_null() {
            let _ = GlobalFree(Some(mem));
            return Err(windows::core::Error::from_thread());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), at.cast(), wide.len());
        let _ = GlobalUnlock(mem);
        // From here on it is the clipboard's, unless it isn't taken.
        let put = Clipboard::open(hwnd).and_then(|_open| {
            EmptyClipboard()?;
            SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(mem.0))).map(drop)
        });
        if put.is_err() {
            let _ = GlobalFree(Some(mem));
        }
        put
    }
}

/// The first file in what was dropped or copied.
fn first_file(drop: HDROP) -> Option<PathBuf> {
    let mut buf = [0u16; 4096];
    let n = unsafe { DragQueryFileW(drop, 0, Some(&mut buf)) } as usize;
    (n > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

/// A file copied in Explorer, or one whose path was copied as text.
pub fn file_on_clipboard(hwnd: HWND) -> Option<PathBuf> {
    let copied = Clipboard::open(hwnd).ok().and_then(|_open| first_file(HDROP(unsafe { GetClipboardData(CF_HDROP.0.into()) }.ok()?.0)));
    copied.or_else(|| {
        let text = text_on_clipboard(hwnd)?;
        let path = PathBuf::from(text.trim().trim_matches('"'));
        path.is_absolute().then_some(path)
    })
}

/// Puts files on the clipboard as Explorer does; `cut`: they are to be moved.
pub fn copy_files(hwnd: HWND, files: &[PathBuf], cut: bool) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let head = DROPFILES { pFiles: size_of::<DROPFILES>() as u32, fWide: true.into(), ..Default::default() };
    let names: Vec<u16> = files.iter().flat_map(|f| f.as_os_str().encode_wide().chain([0])).chain([0]).collect();
    let mut bytes = vec![0u8; size_of::<DROPFILES>() + names.len() * 2];
    // SAFETY: both parts fit: `bytes` was made for them; neither needs an alignment here.
    unsafe {
        bytes.as_mut_ptr().cast::<DROPFILES>().write_unaligned(head);
        std::ptr::copy_nonoverlapping(names.as_ptr().cast::<u8>(), bytes.as_mut_ptr().add(size_of::<DROPFILES>()), names.len() * 2);
    }
    let effect: u32 = if cut { MOVE } else { COPY };
    let _open = Clipboard::open(hwnd)?;
    unsafe {
        EmptyClipboard()?;
        put(CF_HDROP.0.into(), &bytes)?;
        put(RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT), &effect.to_le_bytes())
    }
}

const COPY: u32 = 1;
const MOVE: u32 = 2;

/// Hands bytes to the open clipboard.
fn put(format: u32, bytes: &[u8]) -> Result<()> {
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let at = GlobalLock(mem);
        if !at.is_null() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), at.cast(), bytes.len());
            let _ = GlobalUnlock(mem);
        }
        SetClipboardData(format, Some(HANDLE(mem.0))).map(drop).inspect_err(|_| {
            let _ = GlobalFree(Some(mem));
        })
    }
}

/// The files on the clipboard, and whether they are to be moved.
pub fn files_on_clipboard(hwnd: HWND) -> Option<(Vec<PathBuf>, bool)> {
    let _open = Clipboard::open(hwnd).ok()?;
    unsafe {
        let drop = HDROP(GetClipboardData(CF_HDROP.0.into()).ok()?.0);
        let n = DragQueryFileW(drop, u32::MAX, None);
        let file = |i| {
            let mut buf = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
            let len = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
            PathBuf::from(String::from_utf16_lossy(&buf[..len]))
        };
        let files: Vec<PathBuf> = (0..n).map(file).collect();
        let effect = GetClipboardData(RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT)).ok().and_then(|h| {
            let mem = windows::Win32::Foundation::HGLOBAL(h.0);
            let at = GlobalLock(mem).cast::<u32>();
            let effect = (!at.is_null() && GlobalSize(mem) >= 4).then(|| at.read_unaligned());
            let _ = GlobalUnlock(mem);
            effect
        });
        (!files.is_empty()).then_some((files, effect.is_some_and(|e| e & MOVE != 0)))
    }
}

pub fn clear_clipboard(hwnd: HWND) {
    if let Ok(_open) = Clipboard::open(hwnd) {
        unsafe {
            let _ = EmptyClipboard();
        }
    }
}

/// Windows' own box to start something by its name: it knows programs, folders
/// and addresses, and what was started before. Waits until it is closed, so
/// not on the window's thread.
pub fn run_box(owner: HWND) {
    /// RunFileDlg, which has no name of its own; Windows' Task Manager uses it.
    type RunFileDlg = unsafe extern "system" fn(HWND, HICON, PCWSTR, PCWSTR, PCWSTR, u32);
    const NUMBER: usize = 61;
    unsafe {
        let Some(open) = GetModuleHandleW(w!("shell32.dll")).ok().and_then(|m| GetProcAddress(m, PCSTR(NUMBER as *const u8))) else { return };
        // SAFETY: what this number has been in every Windows since 95.
        let open: RunFileDlg = std::mem::transmute(open);
        open(owner, HICON::default(), PCWSTR::null(), w!("Run new task"), w!("Type the name of a program, folder or website. Ctrl+Shift+Enter starts it as administrator."), 0);
    }
}

/// Ends Explorer and lets Windows start it again: the desktop and the taskbar
/// come new. When it wasn't there it is started.
pub fn restart_explorer() {
    const TRIES: u32 = 40;
    let explorer = PathBuf::from(crate::taskmgr::sys::windows_dir()).join("explorer.exe");
    let taskbar = || unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.is_ok();
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid));
        // Somebody may have another shell in its place: that one isn't ours to end.
        let explorer = crate::taskmgr::sys::exe_path(pid).is_some_and(|p| p.eq_ignore_ascii_case(&explorer.to_string_lossy()));
        if explorer
            && let Ok(process) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid)
        {
            // Any number but 0 says that it didn't mean to end: Windows starts it again.
            let _ = TerminateProcess(process, 1);
            WaitForSingleObject(process, 5000);
            let _ = CloseHandle(process);
        }
    }
    for _ in 0..TRIES {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if taskbar() {
            return;
        }
    }
    // Started by an administrator it starts itself anew as the plain user.
    if let Err(e) = std::process::Command::new(explorer).spawn() {
        crate::log::debug(&format!("Explorer didn't start: {e}"));
    }
}

/// Windows' own window that asks which program is to open a file.
pub fn open_with(hwnd: isize, path: &Path) -> std::result::Result<(), String> {
    /// What Windows says when the window is closed without a choice.
    const CANCELLED: windows::core::HRESULT = windows::core::HRESULT(0x8007_04C7_u32 as i32);
    let file = HSTRING::from(path);
    let about = OPENASINFO { pcszFile: PCWSTR(file.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC };
    // SAFETY: `file` lives until the call is over.
    match unsafe { SHOpenWithDialog(Some(HWND(hwnd as *mut _)), &about) } {
        Err(e) if e.code() != CANCELLED => Err(e.message()),
        _ => Ok(()),
    }
}

/// Starts a program as administrator, after Windows has asked. Said no: nothing happens.
pub fn run_as_admin(path: &Path) -> std::result::Result<(), String> {
    const SAID_NO: u32 = 1223;
    let (file, dir) = (HSTRING::from(path), path.parent().map(|d| HSTRING::from(d)).unwrap_or_default());
    let mut info = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI, lpVerb: w!("runas"), lpFile: PCWSTR(file.as_ptr()), lpDirectory: PCWSTR(dir.as_ptr()), nShow: SW_SHOWNORMAL.0, ..Default::default() };
    // SAFETY: the texts live until the call is over.
    match unsafe { ShellExecuteExW(&mut info) } {
        Err(e) if e.code() != windows::Win32::Foundation::WIN32_ERROR(SAID_NO).to_hresult() => Err(e.message()),
        _ => Ok(()),
    }
}

/// The address that looks for a program by its name. Nothing else goes there.
fn search_address(name: &str) -> String {
    let words: String = name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect();
    format!("https://www.google.com/search?q={words}")
}

/// Asks a search engine, in the browser, what a program is.
pub fn search_online(name: &str) {
    let address = search_address(name);
    aside("online", move || open_address(&address));
}

/// Opens an address of ours in the browser: never as administrator, also when we are.
fn open_address(address: &str) {
    if crate::ready::is_raised().unwrap_or(true) {
        let opened = crate::stand_in::as_the_desktop(&PathBuf::from(crate::taskmgr::sys::windows_dir()).join(r"System32\rundll32.exe"), &format!("url.dll,FileProtocolHandler {address}"));
        if let Err(e) = opened {
            crate::log::debug(&format!("the browser didn't open: {e}"));
        }
        return;
    }
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(address), None, None, SW_SHOWNORMAL) };
    if r.0 as usize <= 32 {
        crate::log::debug("the browser didn't open");
    }
}

/// This picture is behind everything from now on. Takes COM on this thread.
pub fn wallpaper(picture: &Path) -> std::result::Result<(), String> {
    // Nobody's desktop is another one after a test.
    if cfg!(test) {
        return Ok(());
    }
    let set = || -> Result<()> {
        // SAFETY: plain calls; no screen named means all of them.
        unsafe {
            let desktop: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
            desktop.SetWallpaper(PCWSTR::null(), &HSTRING::from(picture))
        }
    };
    set().map_err(|e| e.message())
}

/// Opens a file with its program, or a web page.
pub fn open_file(path: PathBuf) {
    aside("open", move || {
        if crate::files::folder::is_mistaken(&path) {
            return crate::log::debug("Windows would open the file beside this one");
        }
        if crate::files::far::is_far(&path) {
            return open_far(&path);
        }
        let dir = path.parent().map(|d| HSTRING::from(d)).unwrap_or_default();
        let r = unsafe { ShellExecuteW(None, None, &HSTRING::from(path.as_path()), None, &dir, SW_SHOWNORMAL) };
        if r.0 as usize <= 32 {
            crate::log::debug("a file wasn't opened");
        }
    });
}

/// A file on a phone: only the shell can find it.
fn open_far(name: &std::path::Path) {
    unsafe {
        let mut item = std::ptr::null_mut();
        let opened = SHParseDisplayName(&HSTRING::from(name), None, &mut item, 0, None).and_then(|()| {
            let mut info = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_INVOKEIDLIST | SEE_MASK_NOASYNC, lpIDList: item.cast(), nShow: SW_SHOWNORMAL.0, ..Default::default() };
            ShellExecuteExW(&mut info)
        });
        CoTaskMemFree(Some(item.cast()));
        if let Err(e) = opened {
            crate::log::debug(&format!("a file on a device wasn't opened: {e}"));
        }
    }
}

/// How often something was put on the clipboard: another number, other things.
pub fn clipboard_number() -> u32 {
    unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}

/// What is left of such a program that was uninstalled: a folder with nothing of
/// the user's in it. With anything in it, it is shown.
fn is_left_over(folder: &Path) -> bool {
    let is_empty = || std::fs::read_dir(folder).is_ok_and(|all| all.flatten().all(|e| e.file_name().eq_ignore_ascii_case("desktop.ini")));
    crate::render::image::has_lost_icon(folder) && is_empty()
}

/// The folders that are kept in a cloud, by the programs that do that.
fn clouds() -> Vec<(String, PathBuf)> {
    const ROOTS: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager";
    let told = crate::taskmgr::about::keys(ROOTS).into_iter().flat_map(|id| {
        // `OneDrive!S-1-5-…!Personal`: the program, and whose it is.
        let name = id.split('!').next().unwrap_or_default().to_string();
        crate::taskmgr::startup::values(HKEY_LOCAL_MACHINE, &format!(r"{ROOTS}\{id}\UserSyncRoots"), REG_SAM_FLAGS(0)).into_iter().map(move |(_, path)| (name.clone(), PathBuf::from(path)))
    });
    // OneDrive says so in another way too.
    let one = ["OneDrive", "OneDriveCommercial"].iter().filter_map(|n| Some(("OneDrive".to_string(), PathBuf::from(std::env::var_os(n)?))));
    let mut all: Vec<(String, PathBuf)> = Vec::new();
    for (name, path) in told.chain(one) {
        // Another user's can't be looked into.
        if !all.iter().any(|a| a.1 == path) && std::fs::read_dir(&path).is_ok() && !is_left_over(&path) {
            all.push((path.file_name().map_or(name, |n| n.to_string_lossy().into_owned()), path));
        }
    }
    all
}

/// Windows' own way of asking for a place on the taskbar. None: this Windows has
/// none for programs like this one. (Learned from RustyFiles, MIT.)
fn taskbar() -> Option<windows::UI::Shell::TaskbarManager> {
    use windows::UI::Shell::{ITaskbarManagerDesktopAppSupportStatics, TaskbarManager};
    // Only there where a program needs no leave from Microsoft to ask.
    windows::core::factory::<TaskbarManager, ITaskbarManagerDesktopAppSupportStatics>().ok()?;
    TaskbarManager::GetDefault().ok().filter(|t| t.IsSupported().unwrap_or(false))
}

/// Whether this program is pinned to the taskbar, under the name it goes by.
pub fn pinned() -> Option<bool> {
    taskbar()?.IsCurrentAppPinnedAsync().ok()?.join().ok()
}

/// Has Windows ask the user whether to pin it. None: it can't be asked now.
pub fn pin() -> Option<bool> {
    let taskbar = taskbar()?;
    taskbar.IsPinningAllowed().ok().filter(|a| *a)?;
    taskbar.RequestPinCurrentAppAsync().ok()?.join().ok()
}

/// Opens a command line in a folder: Windows Terminal where it is there, else
/// PowerShell in a window of its own.
pub fn terminal(dir: &std::path::Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x10;
    if crate::files::folder::is_mistaken(dir) {
        return Err(std::io::Error::other("Windows would take the folder for the one beside it. Rename it first."));
    }
    // A link the Store makes for each user; whether it is there says the folder.
    let wt = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join(r"Microsoft\WindowsApps\wt.exe")).filter(|p| std::fs::symlink_metadata(p).is_ok());
    // The folder goes along as the one it starts in: as an argument, Terminal
    // would take a ";" in it for the next command.
    let started = wt.map(|wt| std::process::Command::new(wt).args(["-d", "."]).current_dir(dir).spawn());
    match started {
        Some(Ok(_)) => Ok(()),
        // By its whole path: a file of that name beside us is somebody else's.
        _ => std::process::Command::new(PathBuf::from(crate::taskmgr::sys::windows_dir()).join(r"System32\WindowsPowerShell\v1.0\powershell.exe")).current_dir(dir).creation_flags(CREATE_NEW_CONSOLE).spawn().map(drop),
    }
}

/// The user's folders and the drives, for the sidebar.
pub fn shortcuts() -> Vec<Shortcut> {
    let folder = |id: &GUID, name: &str, glyph| unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = p.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(p.0.cast()));
        Some(Shortcut { name: name.into(), path: path?, glyph, drive: None, pinned: false })
    };
    let folders = [
        folder(&FOLDERID_Desktop, "Desktop", '\u{E8FC}'),
        folder(&FOLDERID_Downloads, "Downloads", '\u{E896}'),
        folder(&FOLDERID_Documents, "Documents", '\u{E8A5}'),
        folder(&FOLDERID_Pictures, "Pictures", '\u{E91B}'),
        folder(&FOLDERID_Videos, "Videos", '\u{E8B2}'),
        folder(&FOLDERID_Music, "Music", '\u{E8D6}'),
        // The folder they are all in goes by the user's own name.
        folder(&FOLDERID_Profile, &home().file_name().unwrap_or_default().to_string_lossy(), '\u{E77B}'),
    ];
    let mask = unsafe { GetLogicalDrives() };
    let drives = (0..26u8).filter(|i| mask >> i & 1 == 1).filter_map(|i| {
        let root = format!("{}:\\", (b'A' + i) as char);
        let (mut free, mut all) = (0u64, 0u64);
        // A drive without a disk in it has no room to tell of.
        unsafe { GetDiskFreeSpaceExW(&HSTRING::from(root.as_str()), Some(&mut free), Some(&mut all), None) }.ok()?;
        let (mut label, mut system) = ([0u16; 64], [0u16; 32]);
        // What it is called is no reason to leave it out.
        let _ = unsafe { GetVolumeInformationW(&HSTRING::from(root.as_str()), Some(&mut label), None, None, None, Some(&mut system)) };
        let text = |t: &[u16]| String::from_utf16_lossy(t.split(|c| *c == 0).next().unwrap_or_default()).trim().to_string();
        let label = Some(text(&label)).filter(|l| !l.is_empty()).unwrap_or_else(|| "Local Disk".into());
        let goes = crate::files::disc::may_go(Path::new(&root));
        Some(Shortcut { name: root[..2].into(), path: root.into(), glyph: '\u{EDA2}', drive: Some(Drive { label, system: text(&system), free, all, goes }), pinned: false })
    });
    let place = |glyph| move |(name, path)| Shortcut { name, path, glyph, drive: None, pinned: false };
    let network = Shortcut { name: "Network".into(), path: crate::files::far::NETWORK.into(), glyph: '\u{E968}', drive: None, pinned: false };
    let pins = crate::files::pins::load().all().iter().map(|p| Shortcut { name: p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned()), path: p.clone(), glyph: '\u{E718}', drive: None, pinned: true }).collect::<Vec<_>>();
    folders.into_iter().flatten().chain(pins).chain(clouds().into_iter().map(place('\u{E753}'))).chain(servers()).chain(crate::files::far::devices().into_iter().map(place('\u{E8EA}'))).chain([network]).chain(drives).collect()
}

pub fn text_on_clipboard(hwnd: HWND) -> Option<String> {
    unsafe {
        let _open = Clipboard::open(hwnd).ok()?;
        let mem = windows::Win32::Foundation::HGLOBAL(GetClipboardData(CF_UNICODETEXT.0.into()).ok()?.0);
        let at: *const u16 = GlobalLock(mem).cast();
        if at.is_null() {
            return None;
        }
        let all = std::slice::from_raw_parts(at, GlobalSize(mem) / 2);
        let text = String::from_utf16_lossy(all.split(|c| *c == 0).next().unwrap_or_default());
        let _ = GlobalUnlock(mem);
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cloud_that_is_gone_isnt_shown_unless_something_is_in_it() {
        let dir = crate::kept::TestDir::new("left over");
        assert!(!is_left_over(&dir.0), "an empty folder may be a new one");
        std::fs::write(dir.0.join("desktop.ini"), "[.ShellClassInfo]\r\nIconResource=C:\\nothing here\\OneDrive.exe,5\r\n").unwrap();
        assert!(is_left_over(&dir.0));
        std::fs::write(dir.0.join("letter.txt"), "mine").unwrap();
        assert!(!is_left_over(&dir.0), "nothing of the user's is hidden");
    }

    #[test]
    fn only_the_name_of_a_program_goes_to_a_search_engine() {
        assert_eq!(search_address("Setup 1.exe"), "https://www.google.com/search?q=Setup%201.exe");
        assert_eq!(search_address("a&b=ছ\"|.exe"), "https://www.google.com/search?q=a%26b%3D%E0%A6%9B%22%7C.exe");
    }

    #[test]
    fn windows_still_has_its_run_box() {
        // Only looked up: it would take the keyboard.
        assert!(unsafe { GetProcAddress(GetModuleHandleW(w!("shell32.dll")).unwrap(), PCSTR(61 as *const u8)) }.is_some());
    }

    #[test]
    fn the_users_folders_and_the_drive_windows_is_on_are_there() {
        let all = shortcuts();
        assert!(all.iter().any(|s| s.name == "Downloads" && s.drive.is_none()) && downloads().is_some());
        let letter = crate::taskmgr::sys::windows_dir()[..2].to_uppercase();
        let d = all.iter().find(|s| s.name == letter).and_then(|s| s.drive.clone()).unwrap();
        assert!(d.used() > 0 && d.free < d.all && !d.label.is_empty() && !d.system.is_empty());
    }
}
