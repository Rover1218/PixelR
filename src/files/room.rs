// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! How full the drives are and what the Recycle Bin holds, as it changes: whoever
//! did it, PixelR or another program. Looks once a second while the window is seen,
//! and at once when something was done here. Told is only what would look different.

use std::collections::HashMap;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
use windows::core::HSTRING;

use super::bin;
use crate::taskmgr::words;

const EVERY: Duration = Duration::from_secs(1);

/// How much room there is on a drive.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Room {
    pub root: PathBuf,
    pub free: u64,
    pub all: u64,
}

impl Room {
    /// None: there is no disk in it.
    pub fn on(root: &Path) -> Option<Room> {
        let (mut free, mut all) = (0u64, 0u64);
        // SAFETY: Windows writes two numbers.
        unsafe { GetDiskFreeSpaceExW(&HSTRING::from(root), Some(&mut free), Some(&mut all), None) }.ok()?;
        Some(Room { root: root.into(), free, all })
    }

    /// What is seen of it: a few bytes more or less are no news.
    fn looks(&self) -> [String; 3] {
        [self.free, self.all.saturating_sub(self.free), self.all].map(words::size)
    }
}

/// What has changed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Told {
    Drives(Vec<Room>),
    /// The bytes and the number of things in the Recycle Bin.
    Bin(Option<(u64, u64)>),
}

/// What was told last.
#[derive(Default)]
struct Known {
    drives: HashMap<PathBuf, [String; 3]>,
    /// When something last came into the bin of each drive, or went out of it.
    bins: HashMap<PathBuf, u64>,
}

impl Known {
    /// Those that look different now.
    fn news(&mut self, now: Vec<Room>) -> Vec<Room> {
        now.into_iter().filter(|r| self.drives.insert(r.root.clone(), r.looks()).as_ref() != Some(&r.looks())).collect()
    }

    /// Whether something happened in one of the bins. Each time is its own: adding
    /// them up would miss two that even out.
    fn is_bin_news(&mut self, now: HashMap<PathBuf, u64>) -> bool {
        std::mem::replace(&mut self.bins, now.clone()) != now
    }
}

/// Looks until it is dropped.
pub struct Watcher(Sender<()>);

impl Watcher {
    /// `is_seen`: whether anybody would see what has changed.
    pub fn start(is_seen: impl Fn() -> bool + Send + 'static, tell: impl Fn(Told) + Send + 'static) -> io::Result<Watcher> {
        let (ask, asked) = channel();
        std::thread::Builder::new().name("room".into()).spawn(move || {
            let (mut known, mut is_old, mut not_before) = (Known::default(), true, Instant::now());
            loop {
                let now = match asked.recv_timeout(EVERY) {
                    Ok(()) => true,
                    Err(RecvTimeoutError::Timeout) => is_seen(),
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                // Once is enough for all that was done meanwhile.
                while asked.try_recv().is_ok() {}
                if !now {
                    continue;
                }
                let drives = known.news(drives());
                if !drives.is_empty() {
                    tell(Told::Drives(drives));
                }
                is_old |= known.is_bin_news(bin::last_changes());
                // A bin with very many things in it takes Windows long to add up.
                if is_old && Instant::now() >= not_before {
                    let begun = Instant::now();
                    tell(Told::Bin(bin::held()));
                    (is_old, not_before) = (false, Instant::now() + begun.elapsed() * 10);
                }
            }
        })?;
        Ok(Watcher(ask))
    }

    /// Something was done: looks now.
    pub fn look(&self) {
        let _ = self.0.send(());
    }
}

/// The drives in this PC and those plugged into it. One in the network may take half
/// a minute to answer, and a disc doesn't change.
fn drives() -> Vec<Room> {
    roots().iter().filter_map(|r| Room::on(r)).collect()
}

pub(super) fn roots() -> Vec<PathBuf> {
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    let all = (0..26u8).filter(|i| mask >> i & 1 == 1).map(|i| format!("{}:\\", (b'A' + i) as char));
    all.filter(|r| matches!(unsafe { GetDriveTypeW(&HSTRING::from(r.as_str())) }, REMOVABLE | FIXED)).map(PathBuf::from).collect()
}

/// When something in this folder last came or went. None: it isn't there.
pub(super) fn last_change(folder: &Path) -> Option<u64> {
    std::fs::metadata(folder).ok().map(|m| m.last_write_time())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    fn room(root: &str, free: u64) -> Room {
        Room { root: root.into(), free, all: 100 << 30 }
    }

    #[test]
    fn only_what_looks_different_is_told() {
        let mut k = Known::default();
        let (c, d) = (room(r"C:\", 50 << 30), room(r"D:\", 20 << 30));
        assert_eq!(k.news(vec![c.clone(), d.clone()]).len(), 2, "at first all of it is new");
        // Windows writes a little all the time.
        assert_eq!(k.news(vec![room(r"C:\", (50 << 30) + 4096), d.clone()]), []);
        let less = room(r"D:\", 19 << 30);
        assert_eq!(k.news(vec![c.clone(), less.clone()]), [less]);
        // One that is away for a while is as it was when it is back.
        assert_eq!(k.news(vec![c.clone()]), []);
        assert_eq!(k.news(vec![c, d.clone()]), [d]);
    }

    #[test]
    fn a_little_at_a_time_adds_up() {
        let mut k = Known::default();
        let mut told = 0;
        for i in 0..1000u64 {
            told += k.news(vec![room(r"C:\", (50 << 30) - (i << 20))]).len();
        }
        // About a gigabyte in steps of a tenth, for what is free and for what is used.
        assert!((10..=21).contains(&told), "{told}");
    }

    #[test]
    fn what_comes_into_a_bin_or_goes_is_noticed() {
        let dir = TestDir::new("room");
        let mut k = Known::default();
        let now = || [(dir.0.clone(), last_change(&dir.0).unwrap())].into();
        assert!(k.is_bin_news(now()) && !k.is_bin_news(now()));
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(dir.0.join("$R1"), "x").unwrap();
        assert!(k.is_bin_news(now()) && !k.is_bin_news(now()));
        std::thread::sleep(Duration::from_millis(20));
        std::fs::remove_file(dir.0.join("$R1")).unwrap();
        assert!(k.is_bin_news(now()));
        assert_eq!(last_change(&dir.0.join("none")), None);
    }

    #[test]
    fn there_is_room_on_the_drive_of_the_test_itself() {
        let dir = TestDir::new("room there");
        let root = dir.0.ancestors().last().unwrap();
        let r = Room::on(root).unwrap();
        assert!(r.free > 0 && r.all > r.free);
        assert_eq!(Room::on(Path::new(r"?:\")), None);
    }

    /// A large file comes and goes: is it told, and how soon?
    #[test]
    #[ignore = "writes 400 MB for a moment"]
    fn live_a_large_file_is_seen() {
        let dir = TestDir::new("room live");
        let root: PathBuf = dir.0.ancestors().last().unwrap().into();
        let (tell, told) = channel();
        let _watch = Watcher::start(|| true, move |t| drop(tell.send(t))).unwrap();
        let free = |what: &str| {
            let t = Instant::now();
            loop {
                if let Told::Drives(all) = told.recv_timeout(Duration::from_secs(10)).expect(what)
                    && let Some(r) = all.iter().find(|r| r.root == root)
                {
                    println!("{what}: told after {:.2} s", t.elapsed().as_secs_f32());
                    return r.free;
                }
            }
        };
        let before = free("at first");
        std::fs::write(dir.0.join("large.bin"), vec![1u8; 400 << 20]).unwrap();
        let with = free("a file of 400 MB is there");
        assert!(with + (200 << 20) < before);
        std::fs::remove_file(dir.0.join("large.bin")).unwrap();
        assert!(free("it is gone") > with + (200 << 20));
    }

    /// How long a look takes here, which is done once a second.
    #[test]
    #[ignore = "measures on this PC"]
    fn live_room() {
        let t = Instant::now();
        (0..1000).for_each(|_| drop((drives(), bin::last_changes())));
        println!("a look: {:.3} ms, at {} drives", t.elapsed().as_secs_f64(), roots().len());
        let t = Instant::now();
        bin::held();
        println!("adding up the bin: {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    }
}
