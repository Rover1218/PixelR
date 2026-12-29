// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! How much each process sends and receives right now. Windows tells that only
//! to an administrator, as a stream of events. So a second PixelR with those
//! rights listens, and tells the window's one, through a pipe, only how many
//! bytes each process had in the last second. It ends with the window.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::FromRawHandle;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, ERROR_CANCELLED, ERROR_PIPE_CONNECTED, HANDLE};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, SECURITY_IDENTIFICATION};
use windows::Win32::System::Diagnostics::Etw::*;
use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT};
use windows::Win32::System::Threading::{GetProcessId, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::core::{GUID, HSTRING, PCWSTR, PWSTR, Result, w};

/// Bytes in the last second, by the process's number.
pub type Flow = HashMap<u32, u64>;

/// How the one that listens is started; the pipe's name follows.
pub const LISTEN: &str = "--listen";
const PIPE: &str = r"\\.\pipe\PixelR wire ";
const SESSION: PCWSTR = w!("PixelR network");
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

fn stop_listening() {
    let mut w = wanted();
    let _ = unsafe { ControlTraceW(CONTROLTRACE_HANDLE::default(), SESSION, &mut w.p, EVENT_TRACE_CONTROL_STOP) };
}

/// Listens, and says once a second what there was, until `tell` answers false.
/// Takes an administrator.
fn listen(mut tell: impl FnMut(Flow) -> bool) -> Result<()> {
    unsafe {
        let mut session = CONTROLTRACE_HANDLE::default();
        let mut w = wanted();
        let mut done = StartTraceW(&mut session, SESSION, &mut w.p);
        if done == ERROR_ALREADY_EXISTS {
            // One was cut off before it could end.
            stop_listening();
            w = wanted();
            done = StartTraceW(&mut session, SESSION, &mut w.p);
        }
        done.ok()?;
        let on = EnableTraceEx2(session, &NETWORK, EVENT_CONTROL_CODE_ENABLE_PROVIDER.0, TRACE_LEVEL_INFORMATION as u8, 0, 0, 0, None);
        if let Err(e) = on.ok() {
            stop_listening();
            return Err(e);
        }
        let mut name: Vec<u16> = SESSION.as_wide().iter().copied().chain([0]).collect();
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
        stop_listening();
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

/// Begins to listen; Windows asks the user first, unless we have the rights
/// already. `tell` gets what each second had, and None when it is over.
pub fn watch(tell: impl Fn(Option<Flow>) + Send + 'static) -> Watch {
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
            by_another(&tell, &stopped)
        };
        if let Err(e) = done {
            crate::log::debug(&format!("the network isn't listened to: {e}"));
        }
        tell(None);
    });
    Watch(stop)
}

fn by_another(tell: &impl Fn(Option<Flow>), stopped: &AtomicBool) -> Result<()> {
    const LONG: u32 = 10_000;
    // Nobody can know the name before, and nobody else can be the other end.
    let name = format!("{PIPE}{} {:x}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos()));
    let pipe = unsafe { CreateNamedPipeW(&HSTRING::from(name.as_str()), PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 0, 1 << 16, 0, None) };
    if pipe.is_invalid() {
        return Err(windows::core::Error::from_thread());
    }
    // SAFETY: the handle was just made, and is only this file's from now on.
    let file = unsafe { File::from_raw_handle(pipe.0) };
    let exe = std::env::current_exe().unwrap_or_default();
    let (exe, args) = (HSTRING::from(exe.as_path()), HSTRING::from(format!("{LISTEN} \"{name}\"")));
    let mut info = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC, lpVerb: w!("runas"), lpFile: PCWSTR(exe.as_ptr()), lpParameters: PCWSTR(args.as_ptr()), ..Default::default() };
    match unsafe { ShellExecuteExW(&mut info) } {
        // The user said no.
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(()),
        other => other?,
    }
    let other = info.hProcess;
    let connected = connect(pipe, other);
    let is_ours = connected && unsafe {
        let mut pid = 0;
        GetNamedPipeClientProcessId(pipe, &mut pid).is_ok() && pid == GetProcessId(other)
    };
    if is_ours {
        for line in BufReader::new(&file).lines().map_while(std::result::Result::ok) {
            if stopped.load(Ordering::Relaxed) {
                break;
            }
            tell(Some(read_line(&line)));
        }
    }
    // It ends when nobody reads any more.
    drop(file);
    unsafe {
        WaitForSingleObject(other, LONG);
        let _ = CloseHandle(other);
    }
    Ok(())
}

/// Waits for the other end; not for ever, should it end before.
fn connect(pipe: HANDLE, other: HANDLE) -> bool {
    let at = pipe.0 as usize;
    let waits = std::thread::spawn(move || match unsafe { ConnectNamedPipe(HANDLE(at as *mut _), None) } {
        Err(e) => e.code() == ERROR_PIPE_CONNECTED.to_hresult(),
        Ok(()) => true,
    });
    let running = || unsafe { WaitForSingleObject(other, 100) }.0 != 0;
    while !waits.is_finished() && running() {}
    if !waits.is_finished() {
        // It is gone: whoever waits is let go of.
        let _ = unsafe { windows::Win32::System::IO::CancelIoEx(pipe, None) };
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
