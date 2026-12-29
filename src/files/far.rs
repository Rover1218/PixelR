// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Places that aren't on a drive: phones and cameras, the computers of the
//! network, and what those share. Windows shows them through its shell, where
//! each thing has a name only the shell understands; so they are read, and
//! copied from and to, with that name in place of a path.

use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::Arc;

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_LOGON_FAILURE, ERROR_NO_SUCH_LOGON_SESSION, FILETIME, HWND, PROPERTYKEY};
use windows::Win32::NetworkManagement::WNet::{CONNECT_INTERACTIVE, CONNECT_TEMPORARY, NETRESOURCEW, RESOURCETYPE_DISK, WNetAddConnection3W};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::SystemServices::{SFGAO_FILESYSTEM, SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::UI::Shell::{BHID_EnumItems, IEnumShellItems, IShellItem, IShellItem2, SHCreateItemFromParsingName, SIGDN, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY};
use windows::core::{GUID, HSTRING, Interface, PCWSTR, PWSTR, Result};

use super::folder::Listing;

/// The computers of the network.
pub const NETWORK: &str = "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}";
const THIS_PC: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";

/// A place only the shell knows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Far {
    /// What the shell calls it.
    pub name: String,
    /// What people call it.
    pub title: String,
    pub above: Option<Arc<Far>>,
}

/// Whether this is a name of the shell's, and no path of a file.
pub fn is_far(path: &Path) -> bool {
    path.to_string_lossy().starts_with("::{") || server_of(path).is_some()
}

/// Whether this is a phone, a camera or a player, or something on one.
pub fn is_device(name: &str) -> bool {
    name.strip_prefix(THIS_PC).is_some_and(|rest| rest.starts_with(r"\\\?\"))
}

/// The computer, when a path names only that: `\\server`.
fn server_of(path: &Path) -> Option<String> {
    let text = path.to_string_lossy();
    let name = text.strip_prefix(r"\\")?.trim_end_matches('\\');
    (!name.is_empty() && !name.contains(['\\', '/', '?'])).then(|| format!(r"\\{name}"))
}

impl Far {
    pub fn network() -> Far {
        Far { name: NETWORK.into(), title: "Network".into(), above: None }
    }

    /// A computer of the network.
    fn server(name: String) -> Far {
        Far { title: name.trim_start_matches('\\').into(), name, above: Some(Arc::new(Far::network())) }
    }

    /// The computer a shared folder is on.
    pub fn above_share(share: &Path) -> Option<Far> {
        let Component::Prefix(p) = share.components().next()? else { return None };
        match p.kind() {
            Prefix::UNC(server, _) => Some(Far::server(format!(r"\\{}", server.to_string_lossy()))),
            _ => None,
        }
    }

    /// The place with this name; `title` when it isn't said by the name.
    pub fn at(path: &Path, title: &str) -> Option<Far> {
        match server_of(path) {
            Some(server) => Some(Far::server(server)),
            None if path.to_string_lossy() == NETWORK => Some(Far::network()),
            None if is_far(path) => Some(Far { name: path.to_string_lossy().into_owned(), title: title.into(), above: None }),
            None => None,
        }
    }
}

const fn stored(pid: u32) -> PROPERTYKEY {
    PROPERTYKEY { fmtid: GUID::from_u128(0xb725f130_47ef_101a_a5f1_02608c9eebac), pid }
}
const SIZE: PROPERTYKEY = stored(12);
const MODIFIED: PROPERTYKEY = stored(14);
/// With its ending, also where Explorer is told to hide those.
const FILE_NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x41cf5ae0_f75a_4806_bd87_59c7d9248eb9), pid: 100 };

fn text(p: PWSTR) -> Option<String> {
    let s = unsafe { p.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(p.0.cast())) };
    s
}

fn name_of(item: &IShellItem, what: SIGDN) -> Option<String> {
    text(unsafe { item.GetDisplayName(what) }.ok()?)
}

fn inside(name: &str) -> Result<Vec<IShellItem>> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(name), None)?;
        let all: IEnumShellItems = item.BindToHandler(None, &BHID_EnumItems)?;
        let mut found = Vec::new();
        loop {
            let mut some = [const { None }; 64];
            let mut n = 0;
            // Fewer than asked for is no error, only the end; one that was
            // unplugged is.
            all.Next(&mut some, Some(&mut n))?;
            if n == 0 {
                return Ok(found);
            }
            found.extend(some.into_iter().take(n as usize).flatten());
        }
    }
}

/// All that is in a place, each with the name the shell has for it.
pub fn list(place: &Far) -> Result<Listing> {
    const DIR: u32 = 0x10;
    let mut list = Listing::default();
    for item in inside(&place.name)? {
        let Some(far) = name_of(&item, SIGDN_DESKTOPABSOLUTEPARSING) else { continue };
        let more = item.cast::<IShellItem2>().ok();
        let name = more.as_ref().and_then(|m| text(unsafe { m.GetString(&FILE_NAME) }.ok()?)).filter(|n| !n.is_empty()).or_else(|| name_of(&item, SIGDN_NORMALDISPLAY));
        let Some(name) = name else { continue };
        let is = unsafe { item.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM) }.unwrap_or_default();
        // A ZIP is both; here it is a file.
        let is_dir = is.0 & SFGAO_FOLDER.0 != 0 && is.0 & SFGAO_STREAM.0 == 0;
        let size = more.as_ref().and_then(|m| unsafe { m.GetUInt64(&SIZE) }.ok()).unwrap_or(0);
        let when = more.as_ref().and_then(|m| unsafe { m.GetFileTime(&MODIFIED) }.ok()).unwrap_or(FILETIME::default());
        list.push(&name, if is_dir { 0 } else { size }, (i64::from(when.dwHighDateTime) << 32) | i64::from(when.dwLowDateTime), if is_dir { DIR } else { 0 });
        list.far.push(far);
    }
    Ok(list)
}

/// Phones, cameras and players that are plugged in: what is in This PC but is
/// no drive.
pub fn devices() -> Vec<(String, PathBuf)> {
    let all = inside(THIS_PC).unwrap_or_default();
    all.iter()
        .filter(|i| unsafe { i.GetAttributes(SFGAO_FOLDER | SFGAO_FILESYSTEM) }.is_ok_and(|a| a.0 & SFGAO_FOLDER.0 != 0 && a.0 & SFGAO_FILESYSTEM.0 == 0))
        .filter_map(|i| Some((name_of(i, SIGDN_NORMALDISPLAY)?, name_of(i, SIGDN_DESKTOPABSOLUTEPARSING)?.into())))
        // The user's folders are in there too; a device has a name of the system's.
        .filter(|(_, path): &(String, PathBuf)| is_device(&path.to_string_lossy()))
        .collect()
}

/// Has Windows ask for a name and a password, when `error` says that these are
/// what is missing. True: it may work now.
pub fn sign_in(path: &Path, error: &windows::core::Error, owner: HWND) -> bool {
    let missing = [ERROR_ACCESS_DENIED, ERROR_LOGON_FAILURE, ERROR_NO_SUCH_LOGON_SESSION].iter().any(|e| error.code() == e.to_hresult());
    let share = path.components().next().and_then(|c| match c {
        Component::Prefix(p) if matches!(p.kind(), Prefix::UNC(..)) => Some(p.as_os_str().to_string_lossy().into_owned()),
        _ => None,
    });
    let Some(name) = share.or_else(|| server_of(path).map(|s| format!(r"{s}\IPC$"))).filter(|_| missing) else { return false };
    let mut wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let what = NETRESOURCEW { dwType: RESOURCETYPE_DISK, lpRemoteName: PWSTR(wide.as_mut_ptr()), ..Default::default() };
    unsafe { WNetAddConnection3W(Some(owner), &what, PCWSTR::null(), PCWSTR::null(), CONNECT_INTERACTIVE | CONNECT_TEMPORARY) }.is_ok()
}

/// Where what was typed into the address leads.
#[derive(Clone, PartialEq, Debug)]
pub enum Leads {
    Home,
    Folder(PathBuf),
    /// A file: its folder is shown, with it chosen.
    File(PathBuf),
    Far(Far),
    /// A server, and the password if there was one in the address.
    Server(Box<super::server::Spot>, Option<String>),
    /// A page in the web.
    Web(String),
}

/// Understands an address: a path, also from `here` on, with `%NAME%` in it;
/// `\\server`; a name of the shell's; or a web page. Looks at the drives, and
/// waits for the network: not on the window's thread.
pub fn understand(typed: &str, here: Option<&Path>) -> std::result::Result<Leads, String> {
    let typed = crate::taskmgr::startup::unfolded(typed.trim().trim_matches('"').trim());
    let lower = typed.to_lowercase();
    if super::server::is_address(&typed) {
        return super::server::Spot::read(&typed).map(|(s, word)| Leads::Server(Box::new(s), word)).ok_or_else(|| format!("“{typed}” is no address of a server."));
    }
    if typed.is_empty() || lower == "home" {
        return Ok(Leads::Home);
    }
    if lower == "network" || typed == r"\\" {
        return Ok(Leads::Far(Far::network()));
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Ok(Leads::Web(typed));
    }
    if lower.starts_with("shell:") || typed.starts_with("::{") {
        let item: Result<IShellItem> = unsafe { SHCreateItemFromParsingName(&HSTRING::from(typed.as_str()), None) };
        let found = item.ok().and_then(|i| Some((name_of(&i, SIGDN_DESKTOPABSOLUTEPARSING)?, name_of(&i, SIGDN_NORMALDISPLAY)?)));
        let Some((name, title)) = found else { return Err(format!("Windows doesn't know “{typed}”.")) };
        let path = PathBuf::from(&name);
        return Ok(Far::at(&path, &title).map_or(Leads::Folder(path), Leads::Far));
    }
    let path = PathBuf::from(typed.replace('/', r"\"));
    if let Some(far) = Far::at(&path, "") {
        return Ok(Leads::Far(far));
    }
    // `C:` alone is wherever a program was last on that drive.
    let path = if typed.len() == 2 && typed.ends_with(':') { PathBuf::from(format!(r"{typed}\")) } else { path };
    let whole = match here {
        _ if path.is_absolute() => path,
        Some(here) => here.join(&path),
        None => return Err(format!("“{typed}” is no whole path. It begins with a drive, like C:\\.")),
    };
    // Without `..` in it, or going up from there would go nowhere.
    let whole = std::path::absolute(&whole).unwrap_or(whole);
    match std::fs::metadata(super::folder::long(&whole)) {
        Ok(m) if m.is_dir() => Ok(Leads::Folder(whole)),
        Ok(_) => Ok(Leads::File(whole)),
        // It is there, but takes a password: opening it asks for one.
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Ok(Leads::Folder(whole)),
        Err(e) if e.raw_os_error() == Some(ERROR_LOGON_FAILURE.0 as i32) => Ok(Leads::Folder(whole)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(format!("There is no “{}”.", whole.display())),
        Err(e) => Err(format!("“{}” can't be opened: {e}", whole.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    fn com() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
    }

    #[test]
    fn what_the_shell_shows_is_listed_with_its_names() {
        com();
        let pc = list(&Far { name: THIS_PC.into(), title: "This PC".into(), above: None }).unwrap();
        assert_eq!(pc.far.len(), pc.entries.len());
        let system = &crate::taskmgr::sys::windows_dir()[..3];
        assert!(pc.far.iter().any(|f| f.eq_ignore_ascii_case(system)));
        assert!(devices().iter().all(|(name, path)| !name.is_empty() && is_far(path)));
        // A folder of files, seen the same way.
        let dir = TestDir::new("far");
        std::fs::create_dir(dir.0.join("in")).unwrap();
        std::fs::write(dir.0.join("ছবি.txt"), "12345").unwrap();
        let l = list(&Far { name: dir.0.display().to_string(), title: String::new(), above: None }).unwrap();
        let one = |n: &str| l.entries.iter().position(|e| l.name(e) == n).unwrap();
        let (f, d) = (one("ছবি.txt"), one("in"));
        assert_eq!((l.entries[f].size, l.entries[f].is_dir(), l.entries[d].is_dir(), PathBuf::from(&l.far[f])), (5, false, true, dir.0.join("ছবি.txt")));
        assert!(l.entries[f].modified > 130_000_000_000_000_000);
        assert!(list(&Far { name: "::{00000000-0000-0000-0000-000000000001}".into(), title: String::new(), above: None }).is_err());
    }

    #[test]
    fn an_address_leads_where_people_mean() {
        com();
        let dir = TestDir::new("address");
        let file = dir.0.join("a b.txt");
        std::fs::write(&file, "").unwrap();
        std::fs::create_dir_all(dir.0.join("one/two")).unwrap();
        let at = |typed: &str| understand(typed, Some(&dir.0));
        let text = |p: &Path| p.display().to_string();
        assert_eq!(at(&text(&dir.0)), Ok(Leads::Folder(dir.0.clone())));
        assert_eq!(at(&format!("\"{}\" ", text(&file))), Ok(Leads::File(file.clone())));
        assert_eq!((at("one/two"), at(r"one\two\..")), (Ok(Leads::Folder(dir.0.join(r"one\two"))), Ok(Leads::Folder(dir.0.join("one")))));
        assert_eq!(at("%windir%"), Ok(Leads::Folder(crate::taskmgr::sys::windows_dir().into())));
        assert_eq!(at("c:"), Ok(Leads::Folder(r"c:\".into())));
        assert_eq!((at("Home"), at("")), (Ok(Leads::Home), Ok(Leads::Home)));
        assert_eq!(at("https://example.com/a"), Ok(Leads::Web("https://example.com/a".into())));
        assert!(matches!(at("shell:Downloads"), Ok(Leads::Folder(p)) if p.is_absolute()));
        assert!(at("none.txt").unwrap_err().starts_with("There is no “") && understand("none", None).is_err() && at("shell:nonsense").is_err());
        assert!(matches!(at(r"\\server\"), Ok(Leads::Far(f)) if f.name == r"\\server" && f.title == "server" && f.above.as_ref().unwrap().name == NETWORK));
    }

    #[test]
    fn names_of_the_shell_are_told_from_paths() {
        for far in [NETWORK, r"\\server", r"\\server\", r"::{20D04FE0-3AEA-1069-A2D8-08002B30309D}\\\?\usb#x"] {
            assert!(is_far(Path::new(far)), "{far}");
        }
        for near in [r"\\server\share", r"C:\", r"C:\::{x", r"\\?\C:\a", "a"] {
            assert!(!is_far(Path::new(near)), "{near}");
        }
        assert_eq!(Far::above_share(Path::new(r"\\nas\films\new")).unwrap().name, r"\\nas");
        assert_eq!((Far::above_share(Path::new(r"C:\a")), Far::at(Path::new(r"C:\a"), "")), (None, None));
    }
}
