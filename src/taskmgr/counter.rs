// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Counts what every app uses, once a minute, for the History page. Only one
//! counts at a time: the window while it is open, or `pixelr --count` in the
//! background. The other one waits for its turn and shows what is written.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
use windows::core::HSTRING;

use super::rules::Keeper;
use super::sampler::{Reading, State};
use super::usage::{Counts, Ledger, Load, Look};
use crate::kept;

/// How often things happen.
#[derive(Clone, Copy)]
pub struct Pace {
    /// Until the first look, so opening the page shows something soon.
    pub first: Duration,
    pub every: Duration,
    /// How often one that waits looks whether it is its turn.
    pub turn: Duration,
}

pub const PACE: Pace = Pace { first: Duration::from_secs(2), every: Duration::from_secs(60), turn: Duration::from_secs(5) };
/// Looks between two saves. The other window shows what was saved, so each is.
const SAVE_EACH: u32 = 1;

/// Who may count.
const TURN: &str = "Local\\PixelR.Counting";

pub fn file() -> PathBuf {
    kept::data_dir().join("usage.json")
}

/// Counts until it is dropped; what it has by then is saved.
pub struct Counter {
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Counter {
    /// `news` gets the figures whenever there are new ones, on the counting
    /// thread.
    pub fn start(news: impl Fn(Ledger) + Send + 'static) -> std::io::Result<Counter> {
        Counter::start_as(TURN, file(), PACE, news)
    }

    fn start_as(turn: &str, file: PathBuf, pace: Pace, news: impl Fn(Ledger) + Send + 'static) -> std::io::Result<Counter> {
        let (stop, stopped) = channel();
        let turn = turn.to_string();
        let thread = std::thread::Builder::new().name("counter".into()).spawn(move || run(&stopped, &turn, &file, pace, &news))?;
        Ok(Counter { stop: Some(stop), thread: Some(thread) })
    }
}

impl Drop for Counter {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The right to count, given back when dropped.
struct Turn {
    mutex: HANDLE,
    mine: bool,
}

impl Turn {
    fn new(name: &str) -> windows::core::Result<Turn> {
        Ok(Turn { mutex: unsafe { CreateMutexW(None, false, &HSTRING::from(name))? }, mine: false })
    }

    fn take(&mut self) -> bool {
        // One that ended without giving it back leaves it to us too.
        self.mine = self.mine || [WAIT_OBJECT_0, WAIT_ABANDONED].contains(&unsafe { WaitForSingleObject(self.mutex, 0) });
        self.mine
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        unsafe {
            if self.mine {
                let _ = ReleaseMutex(self.mutex);
            }
            let _ = CloseHandle(self.mutex);
        }
    }
}

/// Waits; false when it is time to stop.
fn waited(stopped: &Receiver<()>, time: Duration) -> bool {
    stopped.recv_timeout(time) == Err(RecvTimeoutError::Timeout)
}

/// The same, with something to do every two seconds.
fn waited_with(stopped: &Receiver<()>, time: Duration, mut job: impl FnMut()) -> bool {
    const EVERY: Duration = Duration::from_secs(2);
    let end = std::time::Instant::now() + time;
    // Without its library no program could open a file: that is seen to soon.
    crate::pickers::look_after();
    loop {
        job();
        let left = end.saturating_duration_since(std::time::Instant::now());
        if !waited(stopped, left.min(EVERY)) {
            return false;
        }
        if left <= EVERY {
            return true;
        }
    }
}

fn run(stopped: &Receiver<()>, turn: &str, file: &std::path::Path, pace: Pace, news: &impl Fn(Ledger)) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let Ok(mut turn) = Turn::new(turn) else { return crate::log::debug("nobody can count: no mutex") };
    let written = || std::fs::metadata(file).and_then(|m| m.modified()).ok();
    let mut shown = None;
    let mut ledger = loop {
        if turn.take() {
            match kept::load::<Ledger>(file) {
                Ok(l) => break l,
                // Counting on without it would write over it.
                Err(e) => crate::log::debug(&format!("the usage can't be read now: {e}")),
            }
        } else if written() != shown {
            shown = written();
            if let Ok(l) = kept::load(file) {
                news(l);
            }
        }
        if !waited(stopped, pace.turn) {
            return;
        }
    };
    let mut state = State::new();
    let mut keeper = Keeper::new(file.with_file_name("rules.json"));
    let mut wait = pace.first;
    for looks in 0u32.. {
        let go_on = waited_with(stopped, wait, || keeper.look());
        ledger = ledger.looked(&look(state.read()));
        if !go_on || looks % SAVE_EACH == 0 {
            if let Err(e) = kept::save(file, &ledger) {
                crate::log::debug(&format!("the usage wasn't saved: {e}"));
            }
        }
        news(ledger.clone());
        if !go_on {
            return;
        }
        wait = pace.every;
    }
}

/// Milliseconds since 1970.
pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// How far the clock on the wall is ahead of UTC.
pub fn offset_ms() -> i64 {
    const SUMMER: u32 = 2;
    let mut zone = TIME_ZONE_INFORMATION::default();
    let extra = if unsafe { GetTimeZoneInformation(&mut zone) } == SUMMER { zone.DaylightBias } else { zone.StandardBias };
    -i64::from(zone.Bias + extra) * 60_000
}

/// The day it is by the clock on the wall, since 1970.
pub fn today() -> i64 {
    (now_ms() + offset_ms()).div_euclid(86_400_000)
}

fn look(r: Reading) -> Look {
    let t = &r.totals;
    let memory = if t.memory.total > 0 { t.memory.used as f64 * 100.0 / t.memory.total as f64 } else { 0.0 };
    Look {
        now_ms: now_ms(),
        offset_ms: offset_ms(),
        load: Load {
            cpu: t.cpu,
            memory: memory as f32,
            gpu: t.gpu.unwrap_or(0.0),
            read: t.read_bps as f32,
            write: t.write_bps as f32,
            down: t.down_bps as f32,
            up: t.up_bps as f32,
            heat: t.warmth,
            hottest: t.warmth,
        },
        apps: r.apps.into_iter().map(|a| Counts { key: a.key, name: a.name, procs: a.procs.iter().map(|p| (p.id, p.counted)).collect() }).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    const FAST: Pace = Pace { first: Duration::from_millis(50), every: Duration::from_millis(100), turn: Duration::from_millis(50) };
    const LONG: Duration = Duration::from_secs(20);

    #[test]
    fn it_counts_saves_and_hands_over_to_the_one_who_waits() {
        let dir = TestDir::new("counter");
        let (file, turn) = (dir.0.join("usage.json"), format!("Local\\PixelR.Test.{}", std::process::id()));
        let start = || {
            let (tx, rx) = channel();
            (Counter::start_as(&turn, file.clone(), FAST, move |l| drop(tx.send(l))).unwrap(), rx)
        };
        let (first, news) = start();
        let l = news.recv_timeout(LONG).expect("a first look");
        assert!(!l.apps().is_empty() && l.first_ms > 0);
        let (second, shown) = start();
        shown.recv_timeout(LONG).expect("what the first one wrote");
        drop(first);
        let saved: Ledger = kept::load(&file).unwrap();
        assert!(!saved.apps().is_empty(), "saved on the way out");
        // The second goes on where the first one stopped. Before that it may still
        // tell what the first one wrote earlier.
        let looked = |l: &Ledger| serde_json::to_value(l).unwrap()["last_ms"].as_i64().unwrap();
        let went_on = std::iter::from_fn(|| shown.recv_timeout(LONG).ok()).find(|l| looked(l) > looked(&saved) && l.first_ms == saved.first_ms);
        assert!(went_on.is_some());
        let sum = |l: &Ledger| l.apps().iter().map(|a| a.used.cpu_ms).sum::<u64>();
        let now = sum(&went_on.unwrap());
        assert!(now >= sum(&saved) && now < sum(&saved) + 600_000, "nothing counted twice: {} then {now}", sum(&saved));
        drop(second);
    }

    #[test]
    fn the_wall_clock_is_at_most_a_day_away() {
        assert!(offset_ms().abs() <= 14 * 3_600_000 && offset_ms() % 900_000 == 0);
        assert!(now_ms() > 1_700_000_000_000);
    }
}
