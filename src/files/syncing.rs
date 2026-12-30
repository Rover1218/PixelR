// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Sees to the folders that are kept the same (`sync`), as long as the window is
//! open: soon after something has changed in one of them, and each minute on
//! drives that may be taken out. Those aren't watched, as Windows doesn't let go
//! of a drive that somebody watches. One thread does one pair after the other,
//! and only one window at a time does it at all.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::core::HSTRING;

use super::archive::Progress;
use super::sync::{self, Found, Going, Pair, Sum};
use super::watch::Watch;
use crate::taskmgr::disks::is_built_in;

/// After the last change: whoever saves a file is done with it by then.
const QUIET: Duration = Duration::from_secs(4);
/// Something that changes all the time is looked at now and then all the same.
const LONGEST: Duration = Duration::from_secs(30);
/// How often drives are looked at that can't be watched, or aren't there.
const EVERY: Duration = Duration::from_secs(60);
/// How often something that goes wrong is tried again soon.
const SOON: u32 = 4;

/// How a pair is doing.
#[derive(Clone)]
pub enum State {
    Rests,
    Looks,
    Works(Arc<Progress>),
    Paused,
    /// Another window sees to it.
    Elsewhere,
    /// This one of the two isn't there.
    Missing(usize),
    /// So many files are gone from one side: would they go on `on` as well?
    Asks { on: usize, files: usize },
    /// Something wasn't done: the first, why, and how many more.
    Trouble { name: String, why: String, more: usize },
}

/// A pair as it is shown.
#[derive(Clone)]
pub struct Shown {
    pub id: String,
    pub paths: [PathBuf; 2],
    pub state: State,
    /// In seconds since 1970; 0: never yet.
    pub last: u64,
}

impl Shown {
    pub fn is_at_work(&self) -> bool {
        matches!(self.state, State::Looks | State::Works(_))
    }
}

/// What the user wants of a pair.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Now,
    Pause(bool),
    /// They are no longer kept the same; both keep their files.
    Remove,
    /// So many files are gone on one side: are they to go on the other too, or to
    /// come back?
    Gone(bool, usize),
    /// Shows both, side by side.
    Open,
}

enum Order {
    Add(Box<Pair>),
    Act(String, Act),
    Changed(String),
    /// A drive came or went.
    Drives,
    End,
}

/// What is being done now, so that it can be stopped.
type Current = Arc<Mutex<Now>>;

#[derive(Default)]
struct Now {
    at: Option<(String, Arc<Progress>)>,
    /// These are to be paused or removed, and haven't heard of it yet.
    off: HashSet<String>,
}

pub struct Syncs {
    tell: Sender<Order>,
    current: Current,
    ends: Arc<AtomicBool>,
    is_ours: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Syncs {
    /// `show` is told how all of them are doing, whenever that changes.
    pub fn start(show: impl Fn(Vec<Shown>) + Send + 'static) -> Option<Syncs> {
        let (tell, told) = channel();
        let (current, ends): (Current, _) = (Arc::default(), Arc::new(AtomicBool::new(false)));
        let is_ours = Arc::new(AtomicBool::new(false));
        let ours = is_ours.clone();
        let mut keeper = Keeper { runs: Vec::new(), show: Box::new(show), tell: tell.clone(), current: current.clone(), ends: ends.clone() };
        let thread = std::thread::Builder::new().name("sync".into()).spawn(move || keeper.keep(&told, &ours)).ok()?;
        Some(Syncs { tell, current, ends, is_ours, thread: Some(thread) })
    }

    /// False: another window sees to all of them.
    pub fn is_ours(&self) -> bool {
        self.is_ours.load(Ordering::Relaxed)
    }

    pub fn add(&self, pair: Pair) {
        let _ = self.tell.send(Order::Add(Box::new(pair)));
    }

    pub fn act(&self, id: &str, act: Act) {
        // What it is at stops first: then it hears of this.
        if matches!(act, Act::Pause(true) | Act::Remove)
            && let Ok(mut now) = self.current.lock()
        {
            now.off.insert(id.into());
            if let Some((_, p)) = now.at.as_ref().filter(|a| a.0 == id) {
                p.stop.store(true, Ordering::Relaxed);
            }
        }
        let _ = self.tell.send(Order::Act(id.into(), act));
    }

    pub fn drives_changed(&self) {
        let _ = self.tell.send(Order::Drives);
    }

}

impl Drop for Syncs {
    /// The file it is at is taken away again if it isn't whole, and it is written
    /// down how far it came.
    fn drop(&mut self) {
        self.ends.store(true, Ordering::Relaxed);
        if let Ok(now) = self.current.lock()
            && let Some((_, p)) = &now.at
        {
            p.stop.store(true, Ordering::Relaxed);
        }
        let _ = self.tell.send(Order::End);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Run {
    pair: Pair,
    state: State,
    watches: Vec<Watch>,
    /// When it is looked at next, and since when that waits.
    due: Option<Instant>,
    since: Option<Instant>,
    /// How often in a row it has to be looked at again soon.
    tries: u32,
    /// What the user is asked about, and what they have agreed to.
    asked: Going,
    sure: Going,
}

struct Keeper {
    runs: Vec<Run>,
    show: Box<dyn Fn(Vec<Shown>) + Send>,
    tell: Sender<Order>,
    current: Current,
    ends: Arc<AtomicBool>,
}

/// Only one window at a time sees to the pairs.
struct Only(HANDLE);

impl Only {
    fn take(name: &str) -> Option<Only> {
        // SAFETY: the handle is closed when it isn't ours, or when this is dropped.
        unsafe {
            let h = CreateMutexW(None, false, &HSTRING::from(name)).ok()?;
            let got = WaitForSingleObject(h, 0);
            if got == WAIT_OBJECT_0 || got == WAIT_ABANDONED {
                return Some(Only(h));
            }
            let _ = CloseHandle(h);
        }
        None
    }
}

impl Drop for Only {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

impl Keeper {
    fn keep(&mut self, told: &Receiver<Order>, is_ours: &AtomicBool) {
        let name = if cfg!(test) { format!(r"Local\PixelR sync test {} {:?}", std::process::id(), std::thread::current().id()) } else { r"Local\PixelR sync".into() };
        let mut shown = None;
        let _only = loop {
            if let Some(only) = Only::take(&name) {
                break only;
            }
            // What that window keeps can be seen here too.
            if let Some(all) = sync::pairs().ok().filter(|all| shown.as_ref() != Some(all)) {
                self.runs = all.iter().map(|p| Run { state: State::Elsewhere, due: None, ..Run::new(p.clone()) }).collect();
                self.tell_all();
                shown = Some(all);
            }
            // Another window does it. When that is closed this one goes on.
            match told.recv_timeout(Duration::from_secs(5)) {
                Ok(Order::End) | Err(RecvTimeoutError::Disconnected) => return,
                _ => {}
            }
        };
        // One that can't be read now isn't written over: then nothing is kept the same.
        let Ok(all) = sync::pairs() else { return };
        is_ours.store(true, Ordering::Relaxed);
        self.runs = all.into_iter().map(Run::new).collect();
        self.tell_all();
        loop {
            let next = self.runs.iter().filter_map(|r| r.due).min();
            const NOTHING_TO_DO: Duration = Duration::from_secs(60 * 60);
            let wait = next.map_or(NOTHING_TO_DO, |d| d.saturating_duration_since(Instant::now()));
            match told.recv_timeout(wait) {
                Ok(Order::End) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(order) => self.hear(order),
                Err(RecvTimeoutError::Timeout) => {}
            }
            while let Ok(order) = told.try_recv() {
                if matches!(order, Order::End) {
                    return;
                }
                self.hear(order);
            }
            let now = Instant::now();
            if let Some(i) = self.runs.iter().position(|r| r.due.is_some_and(|d| d <= now)) {
                self.go(i);
            }
            if self.ends.load(Ordering::Relaxed) {
                // What was wanted just before the window was closed still counts.
                told.try_iter().for_each(|order| self.hear(order));
                return;
            }
        }
    }

    fn hear(&mut self, order: Order) {
        let find = |runs: &mut Vec<Run>, id: &str| runs.iter().position(|r| r.pair.id == id);
        match order {
            Order::Add(pair) => {
                self.runs.push(Run::new(*pair));
                self.save();
            }
            Order::Changed(id) => {
                if let Some(i) = find(&mut self.runs, &id) {
                    self.runs[i].changed();
                }
                return;
            }
            Order::Drives => {
                // Those that wait for a drive.
                for r in self.runs.iter_mut().filter(|r| matches!(r.state, State::Missing(_) | State::Rests) && r.watches.len() < 2) {
                    r.due = Some(Instant::now() + QUIET);
                }
                return;
            }
            Order::Act(id, act) => {
                if matches!(act, Act::Pause(true) | Act::Remove)
                    && let Ok(mut now) = self.current.lock()
                {
                    now.off.remove(&id);
                }
                let Some(i) = find(&mut self.runs, &id) else { return };
                let r = &mut self.runs[i];
                match act {
                    Act::Now => r.at_once(),
                    Act::Pause(on) => {
                        r.pair.paused = on;
                        r.watches.clear();
                        if on { (r.state, r.due) = (State::Paused, None) } else { r.at_once() }
                        self.save();
                    }
                    Act::Remove => {
                        let gone = self.runs.remove(i);
                        sync::forget_base(&gone.pair.id);
                        self.save();
                    }
                    // Another number by now is another question.
                    Act::Gone(too, shown) => {
                        if matches!(r.state, State::Asks { files, .. } if files == shown) {
                            let asked = std::mem::take(&mut r.asked);
                            if too { r.sure.extend(asked) } else { r.bring_back(&asked) }
                            r.at_once();
                        }
                    }
                    Act::Open => {}
                }
            }
            Order::End => {}
        }
        self.tell_all();
    }

    fn save(&self) {
        let all: Vec<Pair> = self.runs.iter().map(|r| r.pair.clone()).collect();
        if let Err(e) = sync::keep_pairs(&all) {
            crate::log::debug(&format!("the folders in sync weren't kept: {e}"));
        }
    }

    fn tell_all(&self) {
        (self.show)(self.runs.iter().map(|r| Shown { id: r.pair.id.clone(), paths: r.pair.sides.clone().map(|s| s.now().unwrap_or(s.path)), state: r.state.clone(), last: r.pair.last }).collect());
    }

    /// Makes the two the same, now.
    fn go(&mut self, i: usize) {
        let progress = Arc::new(Progress::default());
        let id = self.runs[i].pair.id.clone();
        if let Ok(mut now) = self.current.lock() {
            // Whoever has said so just before that found nothing to stop.
            if self.ends.load(Ordering::Relaxed) || now.off.contains(&id) {
                progress.stop.store(true, Ordering::Relaxed);
            }
            now.at = Some((id, progress.clone()));
        }
        (self.runs[i].due, self.runs[i].since, self.runs[i].state) = (None, None, State::Looks);
        self.tell_all();
        let began = Instant::now();
        let done = self.make_same(i, &progress);
        if let Ok(mut now) = self.current.lock() {
            now.at = None;
        }
        let tell = self.tell.clone();
        let r = &mut self.runs[i];
        // What was agreed to holds until it is done.
        if !matches!(done, Done::Asks { .. } | Done::Stopped) {
            r.sure.clear();
        }
        r.after(done, began.elapsed(), &tell);
        self.save();
        self.tell_all();
    }

    fn make_same(&mut self, i: usize, progress: &Arc<Progress>) -> Done {
        let pair = self.runs[i].pair.clone();
        let mut roots = Vec::new();
        for (n, side) in pair.sides.iter().enumerate() {
            match side.now() {
                Some(p) => roots.push(p),
                None => return Done::Missing(n),
            }
        }
        let roots = [&*roots[0], &*roots[1]];
        let found = match look_at(roots, &progress.stop) {
            Ok(f) => f,
            Err(_) if progress.stop.load(Ordering::Relaxed) => return Done::Stopped,
            Err(why) => return Done::Trouble { name: String::new(), why, more: 0 },
        };
        // One that was taken out meanwhile has told half of what it has.
        if let Some(n) = (0..2).find(|n| pair.sides[*n].now().as_deref() != Some(roots[*n])) {
            return Done::Missing(n);
        }
        let mut base = match sync::base_of(&pair.id) {
            Ok(b) => b,
            Err(e) => return Done::Trouble { name: String::new(), why: e.to_string(), more: 0 },
        };
        let plan = sync::plan(&base, [&found[0], &found[1]]);
        if let Some((on, files, going)) = sync::is_much(&plan, &base, &self.runs[i].sure) {
            self.runs[i].asked = going;
            return Done::Asks { on, files };
        }
        if !plan.is_empty() {
            self.runs[i].state = State::Works(progress.clone());
            self.tell_all();
        }
        let mut unsaved = None;
        let out = sync::carry_out(roots, plan, &found, &mut base, progress, |b| unsaved = sync::keep_base(&pair.id, b).err().or(unsaved.take()));
        match (unsaved, out.troubles.first()) {
            _ if out.stopped => Done::Stopped,
            (Some(e), _) => Done::Trouble { name: String::new(), why: e.to_string(), more: 0 },
            (None, Some((name, why))) => Done::Trouble { name: name.clone(), why: why.clone(), more: out.troubles.len() - 1 },
            _ if out.again => Done::Again,
            _ => Done::Same,
        }
    }
}

/// How one go has ended.
enum Done {
    Same,
    Again,
    Stopped,
    Missing(usize),
    Asks { on: usize, files: usize },
    Trouble { name: String, why: String, more: usize },
}

impl Run {
    fn new(pair: Pair) -> Run {
        let paused = pair.paused;
        // Not at the very moment the window opens.
        Run { pair, state: if paused { State::Paused } else { State::Rests }, watches: Vec::new(), due: (!paused).then(|| Instant::now() + if cfg!(test) { Duration::ZERO } else { Duration::from_secs(2) }), since: None, tries: 0, asked: Going::new(), sure: Going::new() }
    }

    fn at_once(&mut self) {
        if !self.pair.paused {
            (self.due, self.tries) = (Some(Instant::now()), 0);
        }
    }

    fn changed(&mut self) {
        if self.pair.paused {
            return;
        }
        let now = Instant::now();
        let since = *self.since.get_or_insert(now);
        self.due = Some((now + QUIET).min(since + LONGEST));
        self.tries = 0;
    }

    /// The files that are gone on one side come back from the other.
    fn bring_back(&self, asked: &Going) {
        let Ok(mut base) = sync::base_of(&self.pair.id) else { return };
        sync::bring_back(asked, &mut base);
        if let Err(e) = sync::keep_base(&self.pair.id, &base) {
            crate::log::debug(&format!("what is to come back wasn't noted: {e}"));
        }
    }

    fn after(&mut self, done: Done, took: Duration, tell: &Sender<Order>) {
        // Drives that can't be watched are looked at, but never most of the time.
        let later = Some(Instant::now() + EVERY.max(took * 20));
        let is_missing = matches!(done, Done::Missing(_));
        if is_missing {
            self.watches.clear();
        } else if self.watches.is_empty() {
            self.watch(tell);
        }
        let is_watched = self.watches.len() == 2;
        let soon = self.tries < SOON;
        self.tries = if matches!(done, Done::Again) { self.tries + 1 } else { 0 };
        (self.state, self.due) = match done {
            Done::Same => {
                self.pair.last = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                (State::Rests, later.filter(|_| !is_watched))
            }
            Done::Again => (State::Rests, if soon { Some(Instant::now() + QUIET) } else { later }),
            // Whoever has stopped it says how it goes on.
            Done::Stopped => (State::Rests, later),
            Done::Missing(n) => (State::Missing(n), later),
            Done::Asks { on, files } => (State::Asks { on, files }, later.filter(|_| !is_watched)),
            Done::Trouble { name, why, more } => (State::Trouble { name, why, more }, later),
        };
    }

    fn watch(&mut self, tell: &Sender<Order>) {
        for side in &self.pair.sides {
            let Some(path) = side.now().filter(|p| is_built_in(p)) else { continue };
            let (tell, id) = (tell.clone(), self.pair.id.clone());
            self.watches.extend(Watch::start_deep(path, move |_| drop(tell.send(Order::Changed(id.clone())))));
        }
    }
}

/// Looks through both at the same time.
fn look_at(roots: [&Path; 2], stop: &AtomicBool) -> Result<[Found; 2], String> {
    let now = sync::now();
    std::thread::scope(|s| {
        let other = s.spawn(|| sync::scan(roots[1], now, stop));
        let one = sync::scan(roots[0], now, stop);
        Ok([one?, other.join().map_err(|_| "It went wrong.".to_string())??])
    })
}

/// What it would come to if these two were kept the same from now on. The second
/// may not be there yet: then it will be made. `others`: the pairs there are.
pub fn sum_of(a: &Path, b: &Path, others: &[[PathBuf; 2]], stop: &AtomicBool) -> Result<Sum, String> {
    if let Some(why) = sync::why_not_beside(a, b, others) {
        return Err(why.into());
    }
    if b.exists() {
        if let Some(why) = sync::why_not(a, b) {
            return Err(why.into());
        }
        let found = look_at([a, b], stop)?;
        return Ok(sync::plan(&sync::Base::new(), [&found[0], &found[1]]).sum());
    }
    let above = b.parent().filter(|p| p.is_dir()).ok_or("One of the folders isn't there.")?;
    if above.starts_with(a) {
        return Err("One of them is in the other.".into());
    }
    if a.parent().is_none() {
        return Err("That is a whole drive. Choose a folder on it.".into());
    }
    if ![a, b].iter().all(|p| super::same::may_look(p)) {
        return Err("Folders of Windows and of programs are left alone.".into());
    }
    Ok(sync::plan(&sync::Base::new(), [&sync::scan(a, sync::now(), stop)?, &Found::default()]).sum())
}

/// The folder that is meant when a whole drive is chosen: one on it, called like
/// the first.
pub fn meant(a: &Path, chosen: PathBuf) -> PathBuf {
    match a.file_name().filter(|_| chosen.parent().is_none()) {
        Some(name) => chosen.join(name),
        None => chosen,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    fn until(told: &Receiver<Vec<Shown>>, what: &str, is: impl Fn(&Shown) -> bool) -> Vec<Shown> {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let all = told.recv_timeout(end.saturating_duration_since(Instant::now())).unwrap_or_else(|_| panic!("never: {what}"));
            if all.iter().any(&is) {
                return all;
            }
        }
    }

    #[test]
    fn a_pair_is_kept_the_same_until_it_is_paused_or_removed() {
        let dir = TestDir::new("syncing");
        let [a, b] = ["a", "b"].map(|n| dir.0.join(n));
        for d in [&a, &b] {
            std::fs::create_dir(d).unwrap();
        }
        let old = |p: &Path, text: &str| {
            std::fs::write(p, text).unwrap();
            std::fs::File::options().write(true).open(p).unwrap().set_modified(SystemTime::now() - Duration::from_secs(60)).unwrap();
        };
        old(&a.join("one.txt"), "1");
        let (tell, told) = channel();
        let syncs = Syncs::start(move |s| drop(tell.send(s))).unwrap();
        let pair = Pair::new(&a, &b).unwrap();
        let id = pair.id.clone();
        syncs.add(pair);
        let done = |s: &Shown| s.id == id && matches!(s.state, State::Rests) && s.last > 0;
        let all = until(&told, "both have it", done);
        assert_eq!((std::fs::read_to_string(b.join("one.txt")).unwrap().as_str(), &all.iter().find(|s| s.id == id).unwrap().paths), ("1", &[a.clone(), b.clone()]));
        // It notices by itself when something changes, also deep down.
        std::fs::create_dir(b.join("in")).unwrap();
        until(&told, "it looks again", |s| s.id == id && s.is_at_work());
        until(&told, "the new folder is there", |s| done(s) && a.join("in").is_dir());
        syncs.act(&id, Act::Pause(true));
        until(&told, "it rests", |s| s.id == id && matches!(s.state, State::Paused));
        old(&b.join("in/two.txt"), "2");
        syncs.act(&id, Act::Now);
        syncs.act(&id, Act::Pause(false));
        until(&told, "it goes on", |s| done(s) && a.join("in/two.txt").is_file());
        // All of it is gone from one side: first it is asked.
        std::fs::remove_file(a.join("one.txt")).unwrap();
        std::fs::remove_dir_all(a.join("in")).unwrap();
        syncs.act(&id, Act::Now);
        until(&told, "it asks", |s| s.id == id && matches!(s.state, State::Asks { on: 1, files: 2 }));
        assert!(b.join("one.txt").is_file());
        syncs.act(&id, Act::Gone(true, 1));
        syncs.act(&id, Act::Gone(false, 2));
        until(&told, "they are back", |s| done(s) && a.join("in/two.txt").is_file() && a.join("one.txt").is_file());
        // The other folder isn't there: nothing goes.
        std::fs::rename(&b, dir.0.join("elsewhere")).unwrap_or_else(|_| std::fs::remove_dir_all(&b).unwrap());
        syncs.act(&id, Act::Now);
        until(&told, "it is missed", |s| s.id == id && matches!(s.state, State::Missing(1)));
        assert!(a.join("one.txt").is_file());
        syncs.act(&id, Act::Remove);
        drop(syncs);
        assert!(a.join("one.txt").is_file() && !sync::pairs().unwrap().iter().any(|p| p.id == id));
    }

    #[test]
    fn what_it_comes_to_is_said_before_anything_is_done() {
        let dir = TestDir::new("syncing sum");
        let [a, b] = ["a", "b"].map(|n| dir.0.join(n));
        std::fs::create_dir(&a).unwrap();
        std::fs::write(a.join("x"), "12345").unwrap();
        std::fs::File::options().write(true).open(a.join("x")).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(1_700_000_000)).unwrap();
        let stop = AtomicBool::new(false);
        assert_eq!(sum_of(&a, &b, &[], &stop), Ok(Sum { come: [0, 1], bytes: [0, 5], ..Sum::default() }), "not there yet");
        assert!(!b.exists());
        std::fs::create_dir(&b).unwrap();
        std::fs::write(b.join("y"), "1").unwrap();
        assert!(sum_of(&a, &b, &[], &stop).is_ok_and(|s| s.come[1] == 1));
        assert!(sum_of(&a, &a.join("new"), &[], &stop).is_err() && sum_of(&a, &a, &[], &stop).is_err() && sum_of(&a, &dir.0.join("no/where"), &[], &stop).is_err());
        assert_eq!(meant(&a, PathBuf::from(r"G:\")), PathBuf::from(r"G:\a"));
        assert_eq!(meant(&a, b.clone()), b);
    }
}
