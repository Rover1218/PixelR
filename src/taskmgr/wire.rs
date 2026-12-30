// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! How much each process sends and receives right now. Windows tells that only
//! to an administrator, as a stream of events. So a second PixelR with those
//! rights listens, and tells the window's one, through a pipe, only how many
//! bytes each process had in the last second. It ends with the window.
//!
//! Windows asks each time, unless the user has allowed it once and for all: then
//! its scheduler starts that second one (`own_tasks.rs`).

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::FromRawHandle;
use std::sync::atomic::{AtomicBool, Ordering};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, E_ACCESSDENIED, ERROR_ALREADY_EXISTS, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_NO_DATA, ERROR_PIPE_CONNECTED, HANDLE};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, SECURITY_IDENTIFICATION};
use windows::Win32::System::Diagnostics::Etw::*;
use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{GetProcessId, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::core::{GUID, HSTRING, PCWSTR, PWSTR, Result, w};

use crate::own_tasks;

/// Bytes in the last second, by the process's number.
pub type Flow = HashMap<u32, u64>;

/// How the one that listens is started; the pipe's name follows.
pub const LISTEN: &str = "--listen";
const PIPE: &str = r"\\.\pipe\PixelR wire ";
const SESSION: &str = "PixelR network";
/// Microsoft-Windows-Kernel-Network.
const NETWORK: GUID = GUID::from_u128(0x7dd42a49_5329_4832_8dfd_43d979153a88);
/// Sent and received, by TCP and UDP, over IPv4 and IPv6.
const MOVED: [u16; 8] = [10, 11, 26, 27, 42, 43, 58, 59];

static COUNTED: Mutex<Option<Flow>> = Mutex::new(None);

/// What an event says: whose it was, and how much.
fn told(id: u16, data: &[u8]) -> Option<(u32, u64)> {
    let four = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
    MOVED.contains(&id).then(|| Some((four(0)?, u64::from(four(4)?))))?
}

unsafe extern "system" fn on_event(e: *mut EVENT_RECORD) {
    // SAFETY: Windows calls this with an event that is there until it returns.
    let (id, data) = unsafe {
        let e = &*e;
        (e.EventHeader.EventDescriptor.Id, if e.UserData.is_null() { &[][..] } else { std::slice::from_raw_parts(e.UserData.cast::<u8>(), e.UserDataLength.into()) })
    };
    if let (Some((pid, bytes)), Ok(mut all)) = (told(id, data), COUNTED.lock()) {
        *all.get_or_insert_default().entry(pid).or_default() += bytes;
    }
}

/// What Windows wants to know about a listening, with room for its name.
#[repr(C)]
struct Wanted {
    p: EVENT_TRACE_PROPERTIES,
    name: [u16; 64],
}

fn wanted() -> Wanted {
    let mut w = Wanted { p: EVENT_TRACE_PROPERTIES::default(), name: [0; 64] };
    w.p.Wnode.BufferSize = size_of::<Wanted>() as u32;
    w.p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    // The clock that costs the least; the times aren't used.
    w.p.Wnode.ClientContext = 2;
    w.p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    w.p.FlushTimer = 1;
    w.p.LoggerNameOffset = std::mem::offset_of!(Wanted, name) as u32;
    w
}

/// Everybody who is signed in at this PC has one of their own.
fn session() -> HSTRING {
    let mut number = 0;
    let _ = unsafe { ProcessIdToSessionId(std::process::id(), &mut number) };
    HSTRING::from(format!("{SESSION} {number}"))
}

/// Has whoever listens here end. Takes an administrator.
pub fn stop_listening() {
    let mut w = wanted();
    let _ = unsafe { ControlTraceW(CONTROLTRACE_HANDLE::default(), &session(), &mut w.p, EVENT_TRACE_CONTROL_STOP) };
}

/// Listens, and says once a second what there was, until `tell` answers false.
/// Takes an administrator.
fn listen(mut tell: impl FnMut(Flow) -> bool) -> Result<()> {
    unsafe {
        let (mut begun, named) = (CONTROLTRACE_HANDLE::default(), session());
        let mut w = wanted();
        let mut done = StartTraceW(&mut begun, &named, &mut w.p);
        if done == ERROR_ALREADY_EXISTS {
            // One was cut off before it could end, or is just about to.
            stop_listening();
            w = wanted();
            done = StartTraceW(&mut begun, &named, &mut w.p);
        }
        done.ok()?;
        let on = EnableTraceEx2(begun, &NETWORK, EVENT_CONTROL_CODE_ENABLE_PROVIDER.0, TRACE_LEVEL_INFORMATION as u8, 0, 0, 0, None);
        if let Err(e) = on.ok() {
            stop_listening();
            return Err(e);
        }
        let mut name: Vec<u16> = named.iter().copied().chain([0]).collect();
        let mut log = EVENT_TRACE_LOGFILEW { LoggerName: PWSTR(name.as_mut_ptr()), ..Default::default() };
        log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        log.Anonymous2.EventRecordCallback = Some(on_event);
        let trace = OpenTraceW(&mut log);
        // It comes back when the listening is stopped.
        let hears = std::thread::spawn(move || ProcessTrace(&[trace], None, None));
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let now = COUNTED.lock().ok().and_then(|mut c| c.take()).unwrap_or_default();
            if hears.is_finished() || !tell(now) {
                break;
            }
        }
        // Another one has taken over: what goes by this name is that one's now.
        if !hears.is_finished() {
            stop_listening();
        }
        let _ = CloseTrace(trace);
        let _ = hears.join();
    }
    Ok(())
}

/// The process with more rights: tells the pipe until nobody reads it.
pub fn run(args: &[String]) -> i32 {
    // Only one of ours, and it can't act in our name.
    // Behind the name there may be nothing but a number: `..` leads elsewhere.
    let is_ours = |n: &&String| n.strip_prefix(PIPE).is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_hexdigit() || c == ' '));
    let Some(name) = args.first().filter(is_ours) else { return 1 };
    let Ok(mut pipe) = File::options().write(true).security_qos_flags(SECURITY_IDENTIFICATION.0).open(name) else { return 1 };
    let done = listen(|flow| writeln!(pipe, "{}", line(&flow)).is_ok());
    i32::from(done.inspect_err(|e| crate::log::debug(&format!("the network can't be listened to: {e}"))).is_err())
}

fn line(flow: &Flow) -> String {
    flow.iter().map(|(pid, bytes)| format!("{pid}:{bytes}")).collect::<Vec<_>>().join(" ")
}

fn read_line(text: &str) -> Flow {
    text.split_whitespace().filter_map(|p| p.split_once(':')).filter_map(|(pid, n)| Some((pid.parse().ok()?, n.parse().ok()?))).collect()
}

/// Listening goes on as long as this is here.
pub struct Watch(Arc<AtomicBool>);

impl Drop for Watch {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Whether a window of the task manager listens without being told to.
pub fn listens_by_itself(shows_it: bool, rests: bool, free: bool) -> bool {
    shows_it && !rests && free
}

/// Begins to listen. Where it isn't allowed for good, Windows asks the user
/// first; `quietly`: rather not at all then. `tell` gets what each second had,
/// and None when it is over.
pub fn watch(quietly: bool, tell: impl Fn(Option<Flow>) + Send + 'static) -> Watch {
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    crate::shell::aside("wire", move || {
        let done = if crate::shell::is_admin() {
            listen(|f| {
                let more = !stopped.load(Ordering::Relaxed);
                if more {
                    tell(Some(f));
                }
                more
            })
        } else {
            match by_the_task(&tell, &stopped) {
                Ok(true) => Ok(()),
                // Not allowed, or taken away meanwhile.
                done => {
                    if let Err(e) = done {
                        crate::log::debug(&format!("the task didn't listen: {e}"));
                    }
                    if quietly || stopped.load(Ordering::Relaxed) { Ok(()) } else { by_another(&tell, &stopped) }
                }
            }
        };
        if let Err(e) = done {
            crate::log::debug(&format!("the network isn't listened to: {e}"));
        }
        // Whoever has let go of it doesn't want to hear any more.
        if !stopped.load(Ordering::Relaxed) {
            tell(None);
        }
    });
    Watch(stop)
}

/// A pipe for one that listens: its name, and the end that is read.
fn pipe() -> Result<(String, HANDLE, File)> {
    // Nobody can know the name before, and nobody else can be the other end.
    let name = format!("{PIPE}{} {:x}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos()));
    let pipe = unsafe { CreateNamedPipeW(&HSTRING::from(name.as_str()), PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 0, 1 << 16, 0, None) };
    if pipe.is_invalid() {
        return Err(windows::core::Error::from_thread());
    }
    // SAFETY: the handle was just made, and is only this file's from now on.
    let file = unsafe { File::from_raw_handle(pipe.0) };
    Ok((name, pipe, file))
}

/// Passes on what is said, until it is over.
fn hear(file: &File, tell: &impl Fn(Option<Flow>), stopped: &AtomicBool) {
    for line in BufReader::new(file).lines().map_while(std::result::Result::ok) {
        if stopped.load(Ordering::Relaxed) {
            break;
        }
        tell(Some(read_line(&line)));
    }
}

/// The number of the process at the other end.
fn who(pipe: HANDLE) -> Option<u32> {
    let mut pid = 0;
    unsafe { GetNamedPipeClientProcessId(pipe, &mut pid) }.ok().map(|()| pid)
}

/// By the one Windows' scheduler starts, without asking. False: that isn't
/// allowed, or it didn't come.
fn by_the_task(tell: &impl Fn(Option<Flow>), stopped: &AtomicBool) -> Result<bool> {
    /// On a PC that is stuck it may take a while.
    const LONG: Duration = Duration::from_secs(20);
    let Some(copy) = crate::stand_in::guarded().filter(|_| crate::defaults::listens_freely()) else { return Ok(false) };
    through(&|name| own_tasks::listen(name).inspect_err(|e| {
        // It is gone, or isn't ours.
        if [ERROR_FILE_NOT_FOUND.to_hresult(), E_ACCESSDENIED].contains(&e.code()) {
            crate::defaults::no_longer_free();
        }
    }), copy, LONG, tell, stopped)
}

/// Starts one that listens with `start`, and hears it if it is this program.
fn through(start: &dyn Fn(&str) -> Result<()>, program: &Path, longest: Duration, tell: &impl Fn(Option<Flow>), stopped: &AtomicBool) -> Result<bool> {
    let (name, pipe, file) = pipe()?;
    start(&name)?;
    let end = Instant::now() + longest;
    let came = connect(pipe, || Instant::now() < end && !stopped.load(Ordering::Relaxed));
    let is_ours = came && who(pipe).and_then(super::sys::exe_path).is_some_and(|p| crate::defaults::same(Path::new(&p), program));
    if is_ours {
        hear(&file, tell, stopped);
    }
    // It ends when nobody reads any more.
    drop(file);
    Ok(is_ours)
}

fn by_another(tell: &impl Fn(Option<Flow>), stopped: &AtomicBool) -> Result<()> {
    const LONG: u32 = 10_000;
    let (name, pipe, file) = pipe()?;
    let exe = std::env::current_exe().unwrap_or_default();
    let (exe, args) = (HSTRING::from(exe.as_path()), HSTRING::from(format!("{LISTEN} \"{name}\"")));
    let mut info = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC, lpVerb: w!("runas"), lpFile: PCWSTR(exe.as_ptr()), lpParameters: PCWSTR(args.as_ptr()), ..Default::default() };
    match unsafe { ShellExecuteExW(&mut info) } {
        // The user said no.
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(()),
        other => other?,
    }
    let other = info.hProcess;
    let running = || unsafe { WaitForSingleObject(other, 0) }.0 != 0;
    if connect(pipe, running) && who(pipe) == Some(unsafe { GetProcessId(other) }) {
        hear(&file, tell, stopped);
    }
    // It ends when nobody reads any more.
    drop(file);
    unsafe {
        WaitForSingleObject(other, LONG);
        let _ = CloseHandle(other);
    }
    Ok(())
}

/// Waits for the other end, as long as `goes_on`: it may end before it comes.
fn connect(pipe: HANDLE, goes_on: impl Fn() -> bool) -> bool {
    let at = pipe.0 as usize;
    let waits = std::thread::spawn(move || match unsafe { ConnectNamedPipe(HANDLE(at as *mut _), None) } {
        // It was there before, or has said all it had to and is gone again.
        Err(e) => [ERROR_PIPE_CONNECTED, ERROR_NO_DATA].iter().any(|c| e.code() == c.to_hresult()),
        Ok(()) => true,
    });
    while !waits.is_finished() && goes_on() {
        std::thread::sleep(Duration::from_millis(50));
    }
    // It is gone: whoever waits is let go of. Again, as it may be only just
    // about to begin with that.
    while !waits.is_finished() {
        let _ = unsafe { windows::Win32::System::IO::CancelIoEx(pipe, None) };
        std::thread::sleep(Duration::from_millis(5));
    }
    waits.join().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_says_whose_it_was_and_how_much() {
        let data = [7u32.to_le_bytes(), 1500u32.to_le_bytes(), [9; 4]].concat();
        assert_eq!((told(10, &data), told(59, &data)), (Some((7, 1500)), Some((7, 1500))));
        assert_eq!((told(12, &data), told(10, &data[..7]), told(10, &[])), (None, None, None), "another event, or cut off");
    }

    #[test]
    fn what_is_told_through_the_pipe_arrives() {
        let flow = Flow::from([(4, 100), (77, u64::from(u32::MAX) * 9)]);
        assert_eq!((read_line(&line(&flow)), read_line(""), read_line("x:1 5: 6:7")), (flow, Flow::new(), Flow::from([(6, 7)])));
        assert_eq!((run(&[]), run(&[r"\\.\pipe\something else".into()])), (1, 1));
        // A path that leads out of the pipes isn't opened, let alone written to.
        let dir = crate::kept::TestDir::new("wire");
        let file = dir.0.join("mine.txt");
        std::fs::write(&file, "mine").unwrap();
        assert_eq!(run(&[format!(r"{PIPE}\..\..\{}", file.display())]), 1);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine");
    }

    #[test]
    fn it_listens_by_itself_only_where_that_was_allowed_and_is_seen() {
        assert!(listens_by_itself(true, false, true));
        assert!(!listens_by_itself(false, false, true) && !listens_by_itself(true, true, true) && !listens_by_itself(true, false, false));
    }

    /// Something that writes into the pipe it is told, as the one that listens does.
    fn writes(name: &str, what: &'static str) {
        let name = name.to_string();
        std::thread::spawn(move || {
            let mut pipe = File::options().write(true).open(name).unwrap();
            let _ = pipe.write_all(what.as_bytes());
        });
    }

    #[test]
    fn nobody_waits_for_ever_for_the_other_end() {
        let began = Instant::now();
        for _ in 0..40 {
            let (_, pipe, _file) = pipe().unwrap();
            // Over before it has really begun.
            assert!(!connect(pipe, || false));
        }
        assert!(began.elapsed().as_secs() < 20);
    }

    #[test]
    fn only_the_right_program_is_heard() {
        let heard = Mutex::new(Vec::new());
        let tell = |f: Option<Flow>| heard.lock().unwrap().extend(f);
        let (go, soon) = (AtomicBool::new(false), Duration::from_secs(20));
        let start = |name: &str| {
            writes(name, "4:100\n7:5 8:6\n");
            Ok(())
        };
        let me = std::env::current_exe().unwrap();
        assert!(through(&start, &me, soon, &tell, &go).unwrap());
        assert_eq!(*heard.lock().unwrap(), [Flow::from([(4, 100)]), Flow::from([(7, 5), (8, 6)])]);
        assert!(!through(&start, Path::new(r"C:\Windows\explorer.exe"), soon, &tell, &go).unwrap());
        assert_eq!(heard.lock().unwrap().len(), 2, "another program says what it likes");
        // Nobody comes: one doesn't wait for ever.
        assert!(!through(&|_| Ok(()), &me, Duration::from_millis(200), &tell, &go).unwrap());
    }

    /// Through Windows' scheduler, as the user: all but the rights. Without
    /// them it comes, can't listen, and ends. Takes a built program:
    /// PIXELR_EXE=...\pixelr.exe
    #[test]
    #[ignore = "makes a task in Windows' scheduler for a moment"]
    fn live_the_scheduler_starts_it() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let exe = std::path::PathBuf::from(std::env::var_os("PIXELR_EXE").unwrap());
        let trial = own_tasks::Trial::new(&exe);
        let began = Instant::now();
        // It ends at once without the rights: only that it came through can be seen.
        let (name, pipe, _file) = pipe().unwrap();
        trial.start(&name).unwrap();
        let came = connect(pipe, || began.elapsed().as_secs() < 20);
        println!("it came: {came}, as process {:?}, after {:.2} s", who(pipe).is_some(), began.elapsed().as_secs_f32());
        assert!(came && who(pipe).is_some());
    }

    /// Needs an administrator; prints only numbers:
    #[test]
    #[ignore]
    fn live_wire() {
        let mut n = 0;
        listen(|f| {
            n += 1;
            println!("{} processes, {} KB", f.len(), f.values().sum::<u64>() >> 10);
            n < 5
        })
        .unwrap();
    }
}
