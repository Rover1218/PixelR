// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

#![windows_subsystem = "windows"]

mod autostart;
mod background;
mod config;
mod defaults;
mod files;
mod kept;
mod lang;
mod layout;
mod links;
mod log;
mod net;
mod own_tasks;
mod reader;
mod pickers;
mod ready;
mod render;
mod setup;
mod shell;
mod signed;
mod stand_in;
mod start;
mod taskmgr;
mod tray;
mod ui;
mod update;
mod window;
mod winver;

use std::path::Path;
use std::time::{Duration, Instant};

use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::{CloseHandle, E_FAIL, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::{CreateMutexW, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, DispatchMessageW, FindWindowW, GetMessageW, GetWindowThreadProcessId, IsHungAppWindow, MSG, PostMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, TranslateMessage, WM_COPYDATA};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::core::{Error, Result, w};

use files::pick::PICK;
use start::Begin;
use taskmgr::view::Role;

/// Started to take over from the process whose number follows.
pub const AFTER: &str = "--after";
/// The one that counts in the background is to go on with this version.
pub const RENEW: &str = "--renew";
/// How long that one gets to end.
const AFTER_MS: u32 = 10_000;
/// How long the taskbar's icon is looked after when somebody has signed in.
const SETTLE_TIME: Duration = Duration::from_secs(300);
/// How long a second start looks for the first one's window. On a PC that is
/// stuck that one may take long, and nobody's key press is to be lost.
const FIRST_WAIT: Duration = Duration::from_secs(60);

fn main() {
    if let Err(e) = run() {
        log::debug(&format!("fatal: {e}"));
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == stand_in::STAND_IN) {
        if stand_in::leads_on() {
            return Ok(());
        }
        args = vec![start::TASKS.into()];
    }
    if render::pdf::asked(&args).is_some() || render::film::asked(&args).is_some() {
        return Ok(());
    }
    if args.first().is_some_and(|a| a == autostart::COUNT) {
        return background::run();
    }
    if args.first().is_some_and(|a| a == defaults::SETTLE) {
        defaults::settle(SETTLE_TIME);
        return Ok(());
    }
    if args.first().is_some_and(|a| a == taskmgr::wire::LISTEN) {
        std::process::exit(taskmgr::wire::run(&args[1..]));
    }
    if args.first().is_some_and(|a| a == setup::UNINSTALL) {
        std::process::exit(setup::uninstall());
    }
    if let [what, library, ..] = &args[..]
        && what == pickers::CHECK
    {
        std::process::exit(pickers::check(library));
    }
    if let Some(wanted) = defaults::asked(&args) {
        std::process::exit(defaults::run(wanted));
    }
    if let Some(done) = files::more::asked(&args) {
        std::process::exit(done);
    }
    let takes_over = args.first().is_some_and(|a| a == AFTER);
    if let [after, pid, ..] = &args[..]
        && after == AFTER
        && let Ok(pid) = pid.parse()
    {
        wait_for(pid);
        // One that waits hasn't the rights that this one was given.
        ready::send_away_waiting();
        // What it is to open may follow.
        if args.len() > 2 {
            args.drain(..2);
        }
    }
    if let [what, folder, ..] = &args[..]
        && what == links::LINKS
    {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        return links::make(&std::env::current_exe().map_err(|_| Error::from_thread())?, Path::new(folder));
    }
    if args.first().is_some_and(|a| a == RENEW) {
        background::renew();
        return Ok(());
    }
    // One that was just downloaded asks first, and touches nothing before.
    let fresh = if args.is_empty() { setup::stage() } else { None };
    // Before anything is read: it goes by what the installed one keeps.
    let leaving = args.first().is_some_and(|a| a == setup::LEAVE);
    let left = if leaving { setup::leaving() } else { None };
    if leaving && left.is_none() {
        return Ok(());
    }
    let mut asker = None;
    let asked = if let [what, pipe, ..] = &args[..] && what == PICK {
        // Whoever has asked hears of it when this ends, and Windows' window comes.
        let (ask, who) = files::asker::hear(pipe).inspect_err(|e| log::debug(&format!("another program asked, and wasn't heard: {e}"))).map_err(|_| Error::from(E_FAIL))?;
        asker = Some(who);
        Some(ask)
    } else {
        None
    };
    let (role, begin) = match fresh {
        _ if let Some(ask) = asked => (Role::Files, Begin::Pick(Box::new(ask))),
        _ if let Some(left) = left => (Role::Files, Begin::Leave(left)),
        Some(setup::Stage::Install { update }) => (Role::Files, Begin::Install(update)),
        _ => start::wanted(&args, Path::is_dir),
    };
    if role == Role::Tasks {
        // It is opened when others take all there is.
        ready::go_first();
        // The one that is there is shown before anything else is looked at.
        if begin == Begin::Usual && !takes_over && ready::show() {
            return Ok(());
        }
    }
    links::go_by(role);
    lang::begin();
    let alone = matches!(begin, Begin::Alone(_) | Begin::Pick(_));
    let _one = if fresh.is_none() && !alone && !leaving {
        let Some(one) = first(role, &begin)? else { return Ok(()) };
        // The copy that stands in for Task Manager isn't the user's own one.
        if !std::env::current_exe().is_ok_and(|exe| stand_in::is_it(&exe)) {
            autostart::repoint();
            defaults::repoint();
        }
        Some(one)
    } else {
        None
    };
    let _queue = ui_thread()?;
    window::open(render::device::RenderDevice::new()?, window::Start { role, shown: begin != Begin::Ready, begin, asker })?;
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn wait_for(pid: u32) {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, AFTER_MS);
            let _ = CloseHandle(h);
        }
    }
}

/// One window of each kind: a second start brings the first one forward, and gets None. The
/// first one may be just opening, or just ending: then it is asked again. One
/// that hangs is left where it is: the new one can end it.
fn first(role: Role, begin: &Begin) -> Result<Option<HANDLE>> {
    let until = Instant::now() + FIRST_WAIT;
    let name = match role {
        Role::Tasks => w!("Local\\PixelR.Window"),
        Role::Files => w!("Local\\PixelR.Files"),
    };
    loop {
        // SAFETY: plain calls; a handle that isn't kept is closed, or it would
        // keep the name taken after the first one has ended.
        unsafe {
            let (held, why) = match CreateMutexW(None, false, name) {
                Ok(h) if GetLastError() == ERROR_ALREADY_EXISTS => (h, Error::from(ERROR_ALREADY_EXISTS)),
                // The first one runs as administrator.
                Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => (HANDLE::default(), e),
                other => return other.map(Some),
            };
            if FindWindowW(window::class(role), None).is_ok_and(|w| IsHungAppWindow(w).as_bool()) {
                return Ok(Some(held));
            }
            if !held.is_invalid() {
                let _ = CloseHandle(held);
            }
            // One that only wants to wait has nothing to do then.
            if *begin == Begin::Ready || bring_forward(role, begin).is_ok() {
                return Ok(None);
            }
            if Instant::now() > until {
                return Err(why);
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn bring_forward(role: Role, begin: &Begin) -> Result<()> {
    unsafe {
        let hwnd = FindWindowW(window::class(role), None)?;
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        // Windows lets a program come forward only if the one in front says so.
        let _ = AllowSetForegroundWindow(pid);
        if let Some((number, text)) = begin.sent() {
            let data = COPYDATASTRUCT { dwData: number, cbData: text.len() as u32, lpData: text.as_ptr().cast_mut().cast() };
            // Not for ever, should the other one hang.
            SendMessageTimeoutW(hwnd, WM_COPYDATA, WPARAM(0), LPARAM(&raw const data as isize), SMTO_ABORTIFHUNG, 3000, None);
        }
        PostMessageW(Some(hwnd), window::WM_SHOW, WPARAM(0), LPARAM(0))
    }
}

/// What the compositor and the shell need on the window's thread.
fn ui_thread() -> Result<DispatcherQueueController> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        windows::Win32::System::Ole::OleInitialize(None)?;
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })
    }
}
