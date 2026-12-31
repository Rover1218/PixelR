// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! PixelR in the place of Windows' own programs: folders open in it (for this
//! user), and it comes where Task Manager would (for the whole PC, so Windows
//! asks for permission). Only ever written when the user asks for it, and taken
//! back without a trace. What another program has set stays as it is.
//!
//! Real folders and drives come here, and of what lies on no drive only what
//! PixelR can show: This PC, the user's own folder and the network. The Recycle
//! Bin, Control Panel and the like stay with Windows.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HANDLE, WAIT_OBJECT_0, WIN32_ERROR};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_NOTIFY, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME, REG_SZ, RRF_RT_ANY, RRF_RT_REG_SZ, RegCloseKey, RegDeleteKeyValueW, RegDeleteKeyW, RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW, RegQueryInfoKeyW,
    RegSetKeyValueW,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{CreateEventW, EVENT_MODIFY_STATE, GetExitCodeProcess, OpenEventW, SetEvent, WaitForMultipleObjects, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::start::{self, FILES};
use crate::taskmgr::wire;
use crate::{own_tasks, stand_in};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    Folders,
    Tasks,
    /// The network speed of each app, without being asked each time.
    Network,
    /// Where other programs open and save their files.
    Pickers,
    /// The last two, when PixelR goes: Windows asks once for both.
    Both,
}

/// Which of them this PixelR stands in for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Defaults {
    pub folders: bool,
    pub tasks: bool,
    pub network: bool,
    /// Task Manager leads to another copy of PixelR, or to one that is gone.
    pub tasks_astray: bool,
    /// The copy that does this with more rights is from another version.
    pub old_copy: bool,
    /// That copy isn't there any more: a virus scanner may have taken it.
    pub gone: bool,
    /// Other programs choose their files in this window.
    pub pickers: bool,
}

/// `pixelr --default folders on` does what the switch in Settings does.
pub const DEFAULT: &str = "--default";

/// How a folder is opened: some programs say "open", some "explore".
const OPENS: [&str; 4] = [r"Directory\shell\open", r"Directory\shell\explore", r"Drive\shell\open", r"Drive\shell\explore"];
const DIRECTORY: &str = r"Directory\shell\open\command";
/// Where Windows looks for what a double click does.
const SHELLS: [&str; 5] = [
    r"Directory\shell",
    r"Drive\shell",
    // Windows says "none" for This PC: then no entry of its own counts.
    r"CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\shell",
    r"CLSID\{59031a47-3f72-44a7-89c5-5595fe6b30ee}\shell",
    r"CLSID\{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}\shell",
];
/// File Explorer itself: Win+E and its icon on the taskbar. Which of the two
/// is used depends on the build of Windows.
const EXPLORER: [&str; 2] = [r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\open", r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow"];
/// The icons on the desktop that PixelR has a place for, by the names Windows
/// has for them: This PC, the user's own folder, the network.
const NAMED: [(&str, &str); 3] = [
    (r"CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\shell\open", start::THIS_PC),
    (r"CLSID\{59031a47-3f72-44a7-89c5-5595fe6b30ee}\shell\open", start::OWN_FILES),
    (r"CLSID\{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}\shell\open", start::NETWORK),
];
/// Where Explorer writes down, at each sign-in, which of its windows a click on
/// its taskbar icon goes to. Since Windows 11 26H2 such a click asks nobody else.
/// (Learned from RustyFiles, MIT.)
const SESSIONS: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\SessionInfo";
const HANDLERS: &str = "DirectLaunchHandlers";
const TASKBAR_ICON: &str = "microsoft.windows.explorer";
/// `pixelr --settle` sees to that icon after a sign-in, and ends.
pub const SETTLE: &str = "--settle";
const TASK_MANAGER: &str = "taskmgr.exe";
/// Windows starts what this names in a program's place.
const INSTEAD: &str = "Debugger";
/// Names a part of Windows that goes before a command.
const HANDLER: &str = "DelegateExecute";
/// Holds, beside a text of ours, that text once more: what another program has
/// written over it since is no longer ours to take away.
const MARK: &str = "PixelR";
/// Says that the icons on the desktop were seen to: whoever takes one away
/// after that wants it so.
const SEEN_TO: &str = "PixelR icons";
const TAKEN: &str = "Another program has set this. Turn it off there first.";
/// How a copy of us with more rights says that.
const TAKEN_CODE: i32 = 2;
const BUT_NETWORK_CODE: i32 = 3;
const NOT_THEIRS: &str = "This works only where your own account is an administrator.";
const NOT_THEIRS_CODE: i32 = 4;

/// A part of the registry; tests have one of their own.
pub struct Keys {
    root: HKEY,
    base: String,
}

pub fn classes() -> Keys {
    Keys { root: HKEY_CURRENT_USER, base: r"Software\Classes".into() }
}

fn stand_ins() -> Keys {
    Keys { root: HKEY_LOCAL_MACHINE, base: r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options".into() }
}

impl Keys {
    fn path(&self, key: &str) -> HSTRING {
        HSTRING::from(format!(r"{}\{key}", self.base))
    }

    /// A text; empty also for what is there but isn't one we can read, so that
    /// it is never taken for free.
    pub fn read(&self, key: &str, name: &str) -> Option<String> {
        let mut buf = [0u16; 2048];
        let mut len = size_of_val(&buf) as u32;
        match unsafe { RegGetValueW(self.root, &self.path(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) } {
            ERROR_SUCCESS => Some(String::from_utf16_lossy(buf.split(|c| *c == 0).next().unwrap_or_default())),
            ERROR_FILE_NOT_FOUND => None,
            _ => Some(String::new()),
        }
    }

    pub fn write(&self, key: &str, name: &str, text: &str) -> Result<()> {
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        unsafe { RegSetKeyValueW(self.root, &self.path(key), &HSTRING::from(name), REG_SZ.0, Some(wide.as_ptr().cast()), (wide.len() * 2) as u32) }.ok()
    }

    /// Whether there is a value of this name, whatever it is.
    pub fn has(&self, key: &str, name: &str) -> bool {
        unsafe { RegGetValueW(self.root, &self.path(key), &HSTRING::from(name), RRF_RT_ANY, None, None, None) == ERROR_SUCCESS }
    }

    /// Takes a value away; it is no trouble if it isn't there.
    pub fn forget(&self, key: &str, name: &str) -> Result<()> {
        gone(unsafe { RegDeleteKeyValueW(self.root, &self.path(key), &HSTRING::from(name)) })
    }

    pub fn put(&self, key: &str, name: &str, text: &str) -> Result<()> {
        self.write(key, MARK, text)?;
        self.write(key, name, text)
    }

    pub fn is_ours(&self, key: &str, name: &str) -> bool {
        self.read(key, name).is_some_and(|text| !text.is_empty() && self.read(key, MARK).as_ref() == Some(&text))
    }

    /// Takes away what `put` wrote, and the keys that are empty then.
    pub fn take_back(&self, key: &str, name: &str) -> Result<()> {
        if self.is_ours(key, name) {
            self.forget(key, name)?;
        }
        self.forget(key, MARK)?;
        self.tidy(key);
        Ok(())
    }

    pub fn is_empty(&self, key: &str) -> bool {
        matches!(self.inside(key), None | Some(0))
    }

    /// How many keys and values are in it; None: it isn't there.
    fn inside(&self, key: &str) -> Option<u32> {
        let (mut open, mut keys, mut values) = (HKEY::default(), 0, 0);
        unsafe {
            RegOpenKeyExW(self.root, &self.path(key), None, KEY_READ, &mut open).ok().ok()?;
            let read = RegQueryInfoKeyW(open, None, None, None, Some(&mut keys), None, None, Some(&mut values), None, None, None, None);
            let _ = RegCloseKey(open);
            // What can't be looked at isn't called empty.
            Some(if read == ERROR_SUCCESS { keys + values } else { u32::MAX })
        }
    }

    #[cfg(test)]
    fn is_there(&self, key: &str) -> bool {
        self.inside(key).is_some()
    }

    /// Takes away the empty keys from `key` upwards.
    fn tidy(&self, key: &str) {
        let mut key = Some(key);
        while let Some(k) = key.filter(|k| self.inside(k) == Some(0)) {
            if unsafe { RegDeleteKeyW(self.root, &self.path(k)) } != ERROR_SUCCESS {
                return;
            }
            key = k.rsplit_once('\\').map(|(up, _)| up);
        }
    }
}

fn gone(done: WIN32_ERROR) -> Result<()> {
    if done == ERROR_FILE_NOT_FOUND { Ok(()) } else { done.ok() }
}

fn opens(exe: &Path) -> String {
    format!("\"{}\" \"%1\"", exe.display())
}

/// Everything that opens a folder.
fn verbs() -> impl Iterator<Item = &'static str> {
    OPENS.into_iter().chain(EXPLORER).chain(NAMED.map(|n| n.0))
}

/// Whether anything of ours is there, whichever copy of PixelR it leads to.
fn folders_ours(at: &Keys) -> bool {
    verbs().any(|v| at.is_ours(&format!(r"{v}\command"), "")) || SHELLS.iter().any(|k| at.is_ours(k, ""))
}

/// The programs that folders open in, as far as those are PixelR.
fn folder_programs(at: &Keys) -> Vec<PathBuf> {
    let of = |v: &str| {
        let key = format!(r"{v}\command");
        at.read(&key, "").filter(|_| at.is_ours(&key, "")).map(|c| program(&c).to_path_buf())
    };
    verbs().filter_map(of).collect()
}

/// Whether folders open in this very program.
fn folders_on(at: &Keys, exe: &Path) -> bool {
    folder_programs(at).iter().any(|p| same(p, exe))
}

pub fn same(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

fn set_folders(at: &Keys, exe: &Path, on: bool) -> std::result::Result<(), String> {
    // What is ours goes first; what is there then belongs to others.
    take_folders_back(at).map_err(|e| e.message())?;
    if !on {
        return Ok(());
    }
    if !verbs().all(|v| at.is_empty(v)) || SHELLS.iter().any(|k| at.read(k, "").is_some()) {
        return Err(TAKEN.into());
    }
    put_folders(at, exe).map_err(|e| {
        // Half of it would be worse than nothing.
        let _ = take_folders_back(at);
        e.message()
    })
}

fn put_folders(at: &Keys, exe: &Path) -> Result<()> {
    for verb in OPENS {
        at.put(&format!(r"{verb}\command"), "", &opens(exe))?;
    }
    for verb in EXPLORER {
        let key = format!(r"{verb}\command");
        at.put(&key, "", &format!("\"{}\" {}", exe.display(), FILES))?;
        // Windows' own handler steps back, now that there is something else.
        at.write(&key, HANDLER, "")?;
    }
    NAMED.iter().try_for_each(|n| put_named(at, exe, *n))?;
    at.write(DIRECTORY, SEEN_TO, "1")?;
    SHELLS.iter().try_for_each(|shell| at.put(shell, "", "open"))
}

fn put_named(at: &Keys, exe: &Path, (verb, place): (&str, &str)) -> Result<()> {
    let key = format!(r"{verb}\command");
    at.put(&key, "", &format!("\"{}\" {} {place}", exe.display(), start::PLACE))?;
    at.write(&key, HANDLER, "")
}

fn take_folders_back(at: &Keys) -> Result<()> {
    for key in EXPLORER.into_iter().chain(NAMED.map(|n| n.0)).map(|verb| format!(r"{verb}\command")) {
        if at.is_ours(&key, "") {
            at.forget(&key, HANDLER)?;
        }
    }
    at.forget(DIRECTORY, SEEN_TO)?;
    SHELLS.iter().try_for_each(|shell| at.take_back(shell, ""))?;
    verbs().try_for_each(|v| at.take_back(&format!(r"{v}\command"), ""))
}

/// The program at the start of a command of ours.
pub fn program(command: &str) -> &Path {
    Path::new(command.split('"').nth(1).unwrap_or_default())
}

/// What belongs to this user alone.
fn own() -> Keys {
    Keys { root: HKEY_CURRENT_USER, base: "Software".into() }
}

const OWN: &str = "PixelR";
const PROGRAM: &str = "Program";

/// Which PixelR is this user's: the one that stands in for Task Manager, for
/// everybody, leads on to it.
pub fn own_program() -> Option<PathBuf> {
    own().read(OWN, PROGRAM).filter(|p| !p.is_empty()).map(PathBuf::from)
}

pub fn note_own_program(exe: &Path) {
    if own_program().is_some_and(|p| same(&p, exe)) || stand_in::is_it(exe) {
        return;
    }
    if let Err(e) = own().write(OWN, PROGRAM, &exe.display().to_string()) {
        crate::log::debug(&format!("Task Manager may lead to another PixelR: {e}"));
    }
}

/// This program goes: nothing is to lead to it.
pub fn forget_own_program(exe: &Path) {
    if own_program().is_some_and(|p| same(&p, exe)) {
        let _ = own().forget(OWN, PROGRAM);
    }
}

/// Something PixelR has to know at its next start.
pub fn noted(name: &str) -> Option<String> {
    own().read(OWN, name).filter(|t| !t.is_empty())
}

pub fn note(name: &str, text: Option<&str>) {
    let done = match text {
        Some(t) => own().write(OWN, name, t),
        None => own().forget(OWN, name),
    };
    if let Err(e) = done {
        crate::log::debug(&format!("{name} isn't noted: {e}"));
    }
}

/// Whether the network may be listened to without asking. Only what was allowed
/// is noted here: the scheduler itself says who may do what.
const NETWORK: &str = "Network";

pub fn listens_freely() -> bool {
    stand_in::guarded().is_some_and(|g| noted(NETWORK).is_some_and(|p| same(Path::new(&p), g)) && g.is_file())
}

/// It isn't so any more: somebody has taken the task away.
pub fn no_longer_free() {
    note(NETWORK, None);
}

/// The PixelR that comes in Task Manager's place, also when it is gone.
fn task_program(at: &Keys) -> Option<PathBuf> {
    at.read(TASK_MANAGER, INSTEAD).filter(|_| at.is_ours(TASK_MANAGER, INSTEAD)).map(|c| program(&c).to_path_buf())
}

#[cfg(test)]
fn tasks_on(at: &Keys, exe: &Path) -> bool {
    task_program(at).is_some_and(|p| same(&p, exe))
}

/// What leads to `exe`, or to a PixelR that is no longer there: nothing would
/// come of that any more when `exe` goes.
fn depends(folders: &Keys, tasks: &Keys, own: Option<&Path>, exe: &Path) -> Defaults {
    let leads = |p: &Path| same(p, exe) || !p.exists();
    // The one in Program Files leads on to the user's own.
    let task_leads = |p: &PathBuf| if stand_in::is_it(p) { own.is_none_or(leads) } else { leads(p) };
    Defaults { folders: folder_programs(folders).iter().any(|p| leads(p)), tasks: task_program(tasks).iter().any(task_leads), ..Defaults::default() }
}

pub fn depends_on(exe: &Path) -> Defaults {
    let own = own_program();
    let network = listens_freely() && own.as_deref().is_none_or(|p| same(p, exe) || !p.exists());
    Defaults { network, pickers: crate::pickers::depends_on(exe), ..depends(&classes(), &stand_ins(), own.as_deref(), exe) }
}

/// Folders that opened in another copy of PixelR open in this one from now on.
pub fn lead_folders(exe: &Path) -> std::result::Result<(), String> {
    if folders_ours(&classes()) { set_folders(&classes(), exe, true) } else { Ok(()) }
}

fn set_tasks(at: &Keys, exe: &Path, on: bool) -> std::result::Result<(), String> {
    at.take_back(TASK_MANAGER, INSTEAD).map_err(|e| e.message())?;
    if !on {
        return Ok(());
    }
    if at.read(TASK_MANAGER, INSTEAD).is_some() {
        return Err(TAKEN.into());
    }
    at.put(TASK_MANAGER, INSTEAD, &format!("\"{}\" {}", exe.display(), stand_in::STAND_IN)).map_err(|e| {
        let _ = at.take_back(TASK_MANAGER, INSTEAD);
        e.message()
    })
}

/// Folders were to open in a PixelR that is no longer there: in this one now.
fn follow(at: &Keys, exe: &Path) {
    let is_lost = |v: &str| {
        let key = format!(r"{v}\command");
        at.is_ours(&key, "") && at.read(&key, "").is_some_and(|c| !program(&c).exists())
    };
    if verbs().any(is_lost)
        && let Err(e) = set_folders(at, exe, true)
    {
        crate::log::debug(&format!("folders weren't led here: {e}"));
    }
    if !folders_on(at, exe) || at.has(DIRECTORY, SEEN_TO) {
        return;
    }
    // Versions before had nothing for the icons on the desktop.
    for named in NAMED.into_iter().filter(|n| at.is_empty(n.0)) {
        if let Err(e) = put_named(at, exe, named) {
            crate::log::debug(&format!("an icon on the desktop stays with Explorer: {e}"));
        }
    }
    for shell in SHELLS.into_iter().filter(|s| at.read(s, "").is_none() && at.is_ours(&format!(r"{s}\open\command"), "")) {
        if let Err(e) = at.put(shell, "", "open") {
            crate::log::debug(&format!("{shell} stays with Explorer: {e}"));
        }
    }
    if let Err(e) = at.write(DIRECTORY, SEEN_TO, "1") {
        crate::log::debug(&format!("the icons will be looked at again: {e}"));
    }
}

/// Has a click on File Explorer's taskbar icon go the usual way, and so come to
/// us. Explorer writes its note again whenever it starts. True: it was there.
fn free_the_icon(at: &Keys) -> bool {
    at.has(HANDLERS, TASKBAR_ICON) && at.forget(HANDLERS, TASKBAR_ICON).is_ok()
}

/// This sign-in's part of what Explorer writes down.
fn session() -> Option<Keys> {
    let mut number = 0;
    unsafe { ProcessIdToSessionId(std::process::id(), &mut number) }.ok()?;
    Some(Keys { root: HKEY_CURRENT_USER, base: format!(r"{SESSIONS}\{number}") })
}

/// Sees to the taskbar's icon, where folders open here. Costs next to nothing.
pub fn see_to_the_icon() -> bool {
    // Nearly always there is no such note, and nothing more to look up.
    session().is_some_and(|s| s.has(HANDLERS, TASKBAR_ICON) && folders_ours(&classes()) && free_the_icon(&s))
}

/// The same while Explorer is starting: it may take a while to write its note.
/// Ends at once when it is told to.
pub fn settle(longest: std::time::Duration) {
    const EVERY: std::time::Duration = std::time::Duration::from_secs(2);
    crate::pickers::look_after();
    settle_with(longest, EVERY, LEAVE, SESSIONS, || {
        see_to_the_icon();
    });
}

/// Tells those that settle to end: they have no window that could be closed.
const LEAVE: PCWSTR = w!("Local\\PixelR.Leave");

/// Says when something in a part of the registry has changed.
struct Watched {
    key: HKEY,
    changed: HANDLE,
}

impl Watched {
    fn new(path: &str) -> Option<Watched> {
        unsafe {
            let mut key = HKEY::default();
            // It may not be there yet: then one looks from time to time.
            RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, KEY_NOTIFY, &mut key).ok().ok()?;
            match CreateEventW(None, false, false, PCWSTR::null()) {
                Ok(changed) => Some(Watched { key, changed }),
                Err(_) => {
                    let _ = RegCloseKey(key);
                    None
                }
            }
        }
    }

    /// From now on, once.
    fn begin(&self) {
        let _ = unsafe { RegNotifyChangeKeyValue(self.key, true, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, Some(self.changed), true) };
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.key);
            let _ = CloseHandle(self.changed);
        }
    }
}

/// Looks again whenever something under `watched` has changed, and once in a while anyway.
fn settle_with(longest: std::time::Duration, every: std::time::Duration, leave: PCWSTR, watched: &str, look: impl Fn()) {
    let end = std::time::Instant::now() + longest;
    let told = unsafe { CreateEventW(None, true, false, leave) }.ok();
    let mut notes = None;
    while std::time::Instant::now() < end {
        notes = notes.or_else(|| Watched::new(watched));
        // Before the look: what is written while one looks counts too.
        if let Some(n) = &notes {
            n.begin();
        }
        look();
        let waits: Vec<HANDLE> = told.into_iter().chain(notes.as_ref().map(|n| n.changed)).collect();
        if waits.is_empty() {
            std::thread::sleep(every);
        } else if unsafe { WaitForMultipleObjects(&waits, false, every.as_millis() as u32) } == WAIT_OBJECT_0 && told.is_some() {
            break;
        }
    }
    if let Some(h) = told {
        let _ = unsafe { CloseHandle(h) };
    }
}

pub fn stop_settling() {
    tell_to_leave(LEAVE);
}

fn tell_to_leave(leave: PCWSTR) {
    unsafe {
        // Only there while somebody waits for it.
        if let Ok(h) = OpenEventW(EVENT_MODIFY_STATE, false, leave) {
            let _ = SetEvent(h);
            let _ = CloseHandle(h);
        }
    }
}

/// How it is now.
pub fn now() -> Defaults {
    let exe = std::env::current_exe().unwrap_or_default();
    let tasks = task_program(&stand_ins());
    // One from before leads to the user's folders directly: it is to be switched
    // on once more, and is safe then.
    let here = tasks.as_ref().is_some_and(|p| stand_in::is_it(p)) && own_program().is_some_and(|p| same(&p, &exe));
    let network = listens_freely();
    Defaults { folders: folders_on(&classes(), &exe), tasks: here, network, tasks_astray: tasks.is_some() && !here, old_copy: (here || network) && stand_in::is_outdated(&exe), gone: (here || network) && stand_in::guarded().is_some_and(|copy| !copy.exists()), pickers: crate::pickers::is_on(&exe) }
}

/// When the program was moved.
pub fn repoint() {
    if let Ok(exe) = std::env::current_exe() {
        // Unless another copy that is still there has that place.
        if own_program().is_none_or(|p| !p.exists()) {
            note_own_program(&exe);
        }
        follow(&classes(), &exe);
        crate::pickers::follow();
        // Also for those who switched it on in a version before.
        let here = folders_on(&classes(), &exe);
        // Where they open in another copy, that one sees to it.
        if here || !folders_ours(&classes()) {
            // The window doesn't wait for that.
            crate::shell::aside("sign-in", move || {
                if let Err(e) = crate::autostart::set_settle(here) {
                    crate::log::debug(&format!("the sign-in entry for folders: {e}"));
                }
            });
        }
        see_to_the_icon();
    }
}

/// Turns one on or off. Windows may ask the user first, so not on the UI thread.
pub fn switch(what: What, on: bool) -> std::result::Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    match what {
        What::Folders => {
            set_folders(&classes(), &exe, on)?;
            see_to_the_icon();
            if let Err(e) = crate::autostart::set_settle(on) {
                crate::log::debug(&format!("the taskbar's icon may be Explorer's again after the next sign-in: {e}"));
            }
            // Explorer reads it again.
            unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
            Ok(())
        }
        What::Pickers => {
            crate::pickers::forget_apps();
            crate::pickers::switch(on)
        }
        _ => {
            // The administrator may be somebody else, so it is said here.
            if on && what != What::Network {
                note_own_program(&exe);
            }
            let done = if crate::shell::is_admin() { change(what, on).map(Some)? } else { as_admin(&exe, what, on)? };
            let Some(done) = done else { return Ok(()) };
            match (on, stand_in::guarded()) {
                (true, Some(copy)) if done == Done::All => note(NETWORK, Some(&copy.display().to_string())),
                (false, _) if what != What::Tasks => note(NETWORK, None),
                _ => {}
            }
            Ok(())
        }
    }
}

/// How far a change went.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Done {
    All,
    /// All but the network: the administrator is somebody else.
    ButNetwork,
}

/// What takes an administrator, as one.
fn change(what: What, on: bool) -> std::result::Result<Done, String> {
    let (tasks, network) = (what != What::Network, what != What::Tasks);
    let words = |e: windows::core::Error| e.message();
    if on {
        if !tasks && !crate::shell::is_the_desktops() {
            return Err(NOT_THEIRS.into());
        }
        // One that listens now runs from the file that comes new.
        wire::stop_listening();
        let copy = stand_in::put().map_err(|e| e.to_string())?;
        // Whose it is was said by who asked: this may be another user's account.
        let led = if tasks { set_tasks(&stand_ins(), &copy, true) } else { Ok(()) };
        // The network comes along with the other, where it can.
        let done = led.and_then(|()| match own_tasks::allow_network(&copy) {
            Ok(true) => Ok(Done::All),
            Ok(false) if tasks => Ok(Done::ButNetwork),
            Ok(false) => Err(NOT_THEIRS.into()),
            Err(e) if tasks => {
                crate::log::debug(&format!("the network still has to be asked for: {e}"));
                Ok(Done::ButNetwork)
            }
            Err(e) => Err(words(e)),
        });
        if done.is_err() {
            leave_no_copy();
        }
        return done;
    }
    if tasks {
        set_tasks(&stand_ins(), Path::new(""), false)?;
    }
    if network {
        wire::stop_listening();
        own_tasks::forbid_network().map_err(words)?;
    }
    leave_no_copy();
    Ok(Done::All)
}

/// The copy in Program Files goes when nothing leads to it any more.
fn leave_no_copy() {
    if !task_program(&stand_ins()).is_some_and(|p| stand_in::is_it(&p)) && !own_tasks::is_network_allowed() {
        stand_in::take_away();
    }
}

/// Has a copy of us with the rights for it do that. None: the user said no.
fn as_admin(exe: &Path, what: What, on: bool) -> std::result::Result<Option<Done>, String> {
    const LONG: u32 = 30_000;
    let (file, args) = (HSTRING::from(exe), HSTRING::from(format!("{DEFAULT} {} {}", what.word(), if on { "on" } else { "off" })));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        ..Default::default()
    };
    match unsafe { ShellExecuteExW(&mut info) } {
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
        done => done.map_err(|e| e.message())?,
    }
    let mut code = 1;
    unsafe {
        WaitForSingleObject(info.hProcess, LONG);
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
    }
    said(code as i32).map(Some)
}

/// What the number means that such a copy ends with.
fn said(code: i32) -> std::result::Result<Done, String> {
    match code {
        0 => Ok(Done::All),
        BUT_NETWORK_CODE => Ok(Done::ButNetwork),
        TAKEN_CODE => Err(TAKEN.into()),
        NOT_THEIRS_CODE => Err(NOT_THEIRS.into()),
        _ => Err("Windows didn't let this change. Try again.".into()),
    }
}

fn number(done: &std::result::Result<Done, String>) -> i32 {
    match done {
        Ok(Done::All) => 0,
        Ok(Done::ButNetwork) => BUT_NETWORK_CODE,
        Err(e) if e == TAKEN => TAKEN_CODE,
        Err(e) if e == NOT_THEIRS => NOT_THEIRS_CODE,
        Err(_) => 1,
    }
}

/// Does what the command line asks for; the number is for whoever started us.
pub fn run((what, on): (What, bool)) -> i32 {
    // The scheduler is asked through COM.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    // What is noted belongs to who asked, and is noted there.
    let done = if !matches!(what, What::Folders | What::Pickers) && crate::shell::is_admin() { change(what, on) } else { switch(what, on).map(|()| Done::All) };
    if let Err(e) = &done {
        crate::log::debug(&format!("{what:?} stays as it was: {e}"));
    }
    number(&done)
}

impl What {
    fn word(self) -> &'static str {
        match self {
            What::Folders => "folders",
            What::Tasks => "tasks",
            What::Network => "network",
            What::Pickers => "pickers",
            What::Both => "both",
        }
    }
}

/// What the command line asks for.
pub fn asked(args: &[String]) -> Option<(What, bool)> {
    let [first, what, on] = args else { return None };
    let what = [What::Folders, What::Tasks, What::Network, What::Pickers, What::Both].into_iter().find(|w| w.word() == what)?;
    let on = match on.as_str() {
        // Each is switched on by itself.
        "on" if what != What::Both => true,
        "off" => false,
        _ => return None,
    };
    (first == DEFAULT).then_some((what, on))
}

/// The folder in an argument. Windows' rules for quotes turn `"C:\"` into `C:"`.
pub fn folder_in(arg: &str) -> PathBuf {
    arg.strip_suffix('"').map_or_else(|| arg.into(), |start| format!("{start}\\").into())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use windows::Win32::System::Registry::RegDeleteTreeW;

    /// A place of the test's own, gone when it ends.
    pub struct Trial(pub Keys);

    impl Trial {
        pub fn new(name: &str) -> Trial {
            Trial(Keys { root: HKEY_CURRENT_USER, base: format!(r"Software\PixelR test {} {name}", std::process::id()) })
        }
    }

    impl Drop for Trial {
        fn drop(&mut self) {
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(self.0.base.as_str())) };
        }
    }

    const EXE: &str = r"C:\My Apps\pixelr.exe";

    #[test]
    fn folders_come_to_us_and_go_back_without_a_trace() {
        let t = Trial::new("folders");
        assert!(!folders_ours(&t.0));
        set_folders(&t.0, Path::new(EXE), true).unwrap();
        assert!(folders_on(&t.0, Path::new(EXE)) && !folders_on(&t.0, Path::new(r"C:\Other\pixelr.exe")));
        for key in OPENS {
            assert_eq!(t.0.read(&format!(r"{key}\command"), "").as_deref(), Some(r#""C:\My Apps\pixelr.exe" "%1""#));
        }
        for shell in SHELLS {
            assert_eq!(t.0.read(shell, "").as_deref(), Some("open"));
        }
        for verb in ["open", "opennewwindow"] {
            let new = format!(r"CLSID\{{52205fd8-5dfb-447d-801a-d0b52f2e83e1}}\shell\{verb}\command");
            assert_eq!(t.0.read(&new, "").as_deref(), Some(r#""C:\My Apps\pixelr.exe" --files"#));
            assert_eq!(t.0.read(&new, "DelegateExecute").as_deref(), Some(""), "or Windows' own would go first");
        }
        set_folders(&t.0, Path::new(EXE), false).unwrap();
        assert!(!folders_ours(&t.0));
        assert!(!t.0.is_there("Directory") && !t.0.is_there("Drive") && !t.0.is_there("CLSID"));
        set_folders(&t.0, Path::new(EXE), false).unwrap();
    }

    #[test]
    fn the_icons_on_the_desktop_come_to_us_also_after_an_update() {
        let (t, exe) = (Trial::new("desktop"), std::env::current_exe().unwrap());
        let exe = exe.as_path();
        let key = r"CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\shell\open\command";
        follow(&t.0, exe);
        assert!(!t.0.is_there("CLSID"), "only where folders were wanted here");
        set_folders(&t.0, exe, true).unwrap();
        assert_eq!(t.0.read(key, ""), Some(format!("\"{}\" --place this-pc", exe.display())));
        // As a version before left it, and with one that is another program's.
        for n in NAMED {
            t.0.forget(&format!(r"{}\command", n.0), HANDLER).unwrap();
            t.0.take_back(&format!(r"{}\command", n.0), "").unwrap();
            t.0.take_back(n.0.trim_end_matches(r"\open"), "").unwrap();
        }
        follow(&t.0, exe);
        assert!(!t.0.is_there(key), "who takes one away wants it so");
        t.0.forget(DIRECTORY, SEEN_TO).unwrap();
        let network = format!(r"{}\command", NAMED[2].0);
        t.0.write(&network, "", "theirs.exe").unwrap();
        assert!(!t.0.is_there(key) && folders_ours(&t.0));
        follow(&t.0, exe);
        assert!(t.0.is_ours(key, "") && t.0.read(key, HANDLER).as_deref() == Some(""));
        assert_eq!(t.0.read(SHELLS[2], "").as_deref(), Some("open"), "or Windows' own entry counts");
        assert_eq!(t.0.read(SHELLS[4], ""), None, "that one is theirs");
        assert_eq!(t.0.read(&network, "").as_deref(), Some("theirs.exe"));
    }

    #[test]
    fn only_explorers_note_about_its_icon_is_taken_away() {
        let t = Trial::new("taskbar icon");
        assert!(!free_the_icon(&t.0));
        t.0.write("DirectLaunchHandlers", TASKBAR_ICON, "65894").unwrap();
        t.0.write("DirectLaunchHandlers", "another.program", "1").unwrap();
        assert!(free_the_icon(&t.0) && !free_the_icon(&t.0));
        assert_eq!(t.0.read("DirectLaunchHandlers", "another.program").as_deref(), Some("1"));
    }

    #[test]
    fn what_others_have_set_is_left_alone() {
        let t = Trial::new("others");
        t.0.write(r"Drive\shell\open\command", "", "other.exe").unwrap();
        t.0.write(r"Directory\shell\tool\command", "", "tool.exe").unwrap();
        assert_eq!(set_folders(&t.0, Path::new(EXE), true), Err(TAKEN.into()));
        assert!(!t.0.is_there(r"Directory\shell\open"), "nothing is half done");
        set_folders(&t.0, Path::new(EXE), false).unwrap();
        assert_eq!(t.0.read(r"Drive\shell\open\command", "").as_deref(), Some("other.exe"));
        t.0.forget(r"Drive\shell\open\command", "").unwrap();
        set_folders(&t.0, Path::new(EXE), true).unwrap();
        set_folders(&t.0, Path::new(EXE), false).unwrap();
        assert_eq!(t.0.read(r"Directory\shell\tool\command", "").as_deref(), Some("tool.exe"));

        t.0.write(r"Directory\shell", "", "tool").unwrap();
        assert_eq!(set_folders(&t.0, Path::new(EXE), true), Err(TAKEN.into()));
        assert_eq!(t.0.read(r"Directory\shell", "").as_deref(), Some("tool"));
    }

    #[test]
    fn more_than_a_command_is_somebody_elses_too() {
        for (name, key, value) in [("icon", r"Directory\shell\open", "Icon"), ("handler", r"Drive\shell\explore\command", "DelegateExecute")] {
            let t = Trial::new(name);
            t.0.write(key, value, "theirs").unwrap();
            assert_eq!(set_folders(&t.0, Path::new(EXE), true), Err(TAKEN.into()));
            set_folders(&t.0, Path::new(EXE), false).unwrap();
            assert_eq!(t.0.read(key, value).as_deref(), Some("theirs"));
        }
    }

    #[test]
    fn what_another_program_takes_over_later_is_theirs() {
        let t = Trial::new("later");
        let (key, exe) = (r"Drive\shell\open\command", Path::new(EXE));
        set_folders(&t.0, exe, true).unwrap();
        t.0.write(key, "", r#"C:\theirs.exe "%1""#).unwrap();
        assert!(folders_ours(&t.0), "the rest is still ours, and can be turned off");
        follow(&t.0, exe);
        set_folders(&t.0, exe, false).unwrap();
        assert!(!folders_ours(&t.0) && !t.0.is_there("Directory") && !t.0.is_there("CLSID"));
        assert_eq!(t.0.read(key, "").as_deref(), Some(r#"C:\theirs.exe "%1""#));
        assert_eq!(t.0.read(key, MARK), None);

        set_tasks(&t.0, exe, true).unwrap();
        t.0.write(TASK_MANAGER, INSTEAD, "theirs.exe").unwrap();
        assert_eq!(set_tasks(&t.0, exe, true), Err(TAKEN.into()));
        set_tasks(&t.0, exe, false).unwrap();
        assert_eq!(t.0.read(TASK_MANAGER, INSTEAD).as_deref(), Some("theirs.exe"));
    }

    #[test]
    fn a_task_manager_that_is_gone_is_not_called_on() {
        let t = Trial::new("gone");
        set_tasks(&t.0, Path::new(r"C:\nothing here\pixelr.exe"), true).unwrap();
        let here = std::env::current_exe().unwrap();
        assert!(!tasks_on(&t.0, &here));
        set_tasks(&t.0, &here, true).unwrap();
        assert!(tasks_on(&t.0, &here), "turning it on again leads it here");
    }

    #[test]
    fn we_come_where_task_manager_would_and_step_back() {
        let t = Trial::new("tasks");
        let here = std::env::current_exe().unwrap();
        let exe = here.clone();
        t.0.write(TASK_MANAGER, "Theirs", "stays").unwrap();
        assert!(!tasks_on(&t.0, &here));
        set_tasks(&t.0, &exe, true).unwrap();
        assert!(tasks_on(&t.0, &here));
        assert_eq!(t.0.read(TASK_MANAGER, INSTEAD), Some(format!("\"{}\" --stand-in", exe.display())));
        set_tasks(&t.0, Path::new(EXE), false).unwrap();
        assert_eq!((tasks_on(&t.0, &here), t.0.read(TASK_MANAGER, INSTEAD), t.0.read(TASK_MANAGER, "Theirs").as_deref()), (false, None, Some("stays")));
        t.0.write(TASK_MANAGER, INSTEAD, "other.exe").unwrap();
        assert_eq!(set_tasks(&t.0, Path::new(EXE), true), Err(TAKEN.into()));
        set_tasks(&t.0, Path::new(EXE), false).unwrap();
        assert_eq!(t.0.read(TASK_MANAGER, INSTEAD).as_deref(), Some("other.exe"));
    }

    #[test]
    fn only_a_program_that_is_gone_is_followed_to_its_new_place() {
        let t = Trial::new("moved");
        let here = std::env::current_exe().unwrap();
        set_folders(&t.0, &here, true).unwrap();
        follow(&t.0, Path::new(EXE));
        assert_eq!(t.0.read(r"Drive\shell\open\command", ""), Some(opens(&here)), "it is still there");
        set_folders(&t.0, Path::new(r"C:\nothing here\pixelr.exe"), true).unwrap();
        follow(&t.0, &here);
        assert_eq!(t.0.read(r"Drive\shell\open\command", ""), Some(opens(&here)));
    }

    #[test]
    fn what_would_lead_nowhere_is_known_before_a_copy_goes() {
        let (f, t) = (Trial::new("depends folders"), Trial::new("depends tasks"));
        let here = std::env::current_exe().unwrap();
        // Any other program that is there.
        let other = PathBuf::from(r"C:\Windows\explorer.exe");
        let of = |exe: &Path| {
            let d = depends(&f.0, &t.0, None, exe);
            (d.folders, d.tasks)
        };
        assert_eq!(of(&here), (false, false));
        set_folders(&f.0, &here, true).unwrap();
        set_tasks(&t.0, &other, true).unwrap();
        assert_eq!((of(&here), of(&other)), ((true, false), (false, true)), "what another copy does stays");
        set_folders(&f.0, Path::new(EXE), true).unwrap();
        set_tasks(&t.0, Path::new(EXE), true).unwrap();
        assert_eq!(of(&here), (true, true), "nobody else could take these away any more");
        t.0.write(TASK_MANAGER, INSTEAD, "theirs.exe").unwrap();
        assert_eq!(of(&here), (true, false));
    }

    #[test]
    fn looking_after_the_icon_ends_when_it_is_told_to() {
        let name = HSTRING::from(format!("Local\\PixelR test {}", std::process::id()));
        let start = std::time::Instant::now();
        let looks = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            let (looks, name) = (&looks, &name);
            let waits = s.spawn(move || settle_with(std::time::Duration::from_secs(60), std::time::Duration::from_secs(2), PCWSTR(name.as_ptr()), SESSIONS, || drop(looks.fetch_add(1, std::sync::atomic::Ordering::Relaxed))));
            while !waits.is_finished() {
                tell_to_leave(PCWSTR(name.as_ptr()));
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            assert!(looks.load(std::sync::atomic::Ordering::Relaxed) > 0);
        });
        assert!(start.elapsed().as_secs() < 30);
    }

    #[test]
    fn what_explorer_writes_down_is_seen_at_once() {
        let t = Trial::new("at once");
        t.0.write("6", "begun", "1").unwrap();
        let name = HSTRING::from(format!("Local\\PixelR test at once {}", std::process::id()));
        let (start, minute) = (std::time::Instant::now(), std::time::Duration::from_secs(60));
        std::thread::scope(|s| {
            let (base, name) = (t.0.base.clone(), &name);
            // It looks by itself only once in a minute.
            s.spawn(move || {
                let keys = Keys { root: HKEY_CURRENT_USER, base };
                settle_with(minute, minute, PCWSTR(name.as_ptr()), &keys.base, || {
                    if keys.has(r"6\DirectLaunchHandlers", TASKBAR_ICON) && keys.forget(r"6\DirectLaunchHandlers", TASKBAR_ICON).is_ok() {
                        tell_to_leave(PCWSTR(name.as_ptr()));
                    }
                });
            });
            std::thread::sleep(std::time::Duration::from_millis(300));
            t.0.write(r"6\DirectLaunchHandlers", TASKBAR_ICON, "65894").unwrap();
        });
        assert!(start.elapsed().as_secs() < 20 && !t.0.has(r"6\DirectLaunchHandlers", TASKBAR_ICON));
    }

    #[test]
    fn a_drive_arrives_whole() {
        // Windows' rules for quotes turn "C:\" into C:"
        assert_eq!(folder_in("C:\""), Path::new(r"C:\"));
        assert_eq!(folder_in(r"C:\Users\A b"), Path::new(r"C:\Users\A b"));
    }

    #[test]
    fn what_a_copy_with_more_rights_did_is_told_by_its_number() {
        for done in [Ok(Done::All), Ok(Done::ButNetwork), Err(TAKEN.to_string()), Err(NOT_THEIRS.to_string())] {
            assert_eq!(said(number(&done)), done);
        }
        assert!(said(number(&Err("anything".into()))).is_err() && said(-7).is_err());
    }

    #[test]
    fn the_command_line_says_what_and_whether() {
        let of = |s: &str| asked(&s.split(' ').map(String::from).collect::<Vec<_>>());
        assert_eq!(of("--default folders on"), Some((What::Folders, true)));
        assert_eq!(of("--default tasks off"), Some((What::Tasks, false)));
        assert_eq!((of("--default network on"), of("--default both off")), (Some((What::Network, true)), Some((What::Both, false))));
        assert_eq!(of("--default both on"), None, "both are only taken away together");
        assert_eq!((of("--default"), of("--default tasks maybe"), of("folders on now")), (None, None, None));
    }
}
