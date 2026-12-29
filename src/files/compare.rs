// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Two folders side by side: what only one of them has, and what is newer or
//! otherwise different in one. Nothing is opened: size and time tell enough.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::folder::{self, Entry, Listing};

/// How a file or folder stands to the one of the same name on the other side.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Only,
    Newer,
    Older,
    Differs,
    Same,
    /// A folder both have: what is in it is being looked at.
    Looking,
}

impl Mark {
    pub fn words(self) -> &'static str {
        match self {
            Mark::Only => "only here",
            Mark::Newer => "newer",
            Mark::Older => "older",
            Mark::Differs => "different",
            Mark::Same => "",
            Mark::Looking => "…",
        }
    }

    /// The other side lacks it as it is here.
    pub fn is_news(self) -> bool {
        matches!(self, Mark::Only | Mark::Newer | Mark::Differs)
    }
}

/// By name in small letters, as Windows takes names.
pub type Marks = HashMap<String, Mark>;

/// Some drives keep only every other second.
const NEAR: i64 = 2 * 10_000_000;

fn of(here: &Entry, there: Option<&Entry>) -> Mark {
    let Some(there) = there.filter(|t| t.is_dir() == here.is_dir()) else { return if there.is_some() { Mark::Differs } else { Mark::Only } };
    let later = here.modified - there.modified;
    match () {
        // A link is not what it leads to: that isn't looked into.
        () if here.is_link() != there.is_link() => Mark::Differs,
        () if here.is_dir() => if here.is_link() { Mark::Same } else { Mark::Looking },
        () if later.abs() <= NEAR => if here.size == there.size { Mark::Same } else { Mark::Differs },
        () if later > 0 => Mark::Newer,
        () => Mark::Older,
    }
}

fn by_name(list: &Listing) -> HashMap<String, &Entry> {
    list.entries.iter().map(|e| (list.name(e).to_lowercase(), e)).collect()
}

/// How the things in `here` stand to those in `there`.
pub fn marks(here: &Listing, there: &Listing) -> Marks {
    let others = by_name(there);
    by_name(here).into_iter().map(|(name, e)| { let mark = of(e, others.get(&name).copied()); (name, mark) }).collect()
}

/// Whether two folders have the same in them, all the way down.
fn alike(a: &Path, b: &Path, room: &mut [u64], stop: &AtomicBool) -> bool {
    let mut todo = vec![(a.to_path_buf(), b.to_path_buf())];
    while let Some((a, b)) = todo.pop() {
        // One that can't be read isn't known to be the same.
        let (Ok(x), Ok(y)) = (folder::read_with(&a, room), folder::read_with(&b, room)) else { return false };
        if stop.load(Ordering::Relaxed) || x.entries.len() != y.entries.len() {
            return false;
        }
        let others = by_name(&y);
        for e in &x.entries {
            match of(e, others.get(&x.name(e).to_lowercase()).copied()) {
                Mark::Same => {}
                Mark::Looking => todo.push((a.join(x.name(e)), b.join(x.name(e)))),
                _ => return false,
            }
        }
    }
    true
}

/// Looks into the folders both have, several at a time, and tells of each
/// whether they are the same.
pub fn look(names: &[String], a: &Path, b: &Path, stop: &AtomicBool, tell: impl Fn(&str, bool) + Sync) {
    const THREADS: usize = 8;
    let next = AtomicUsize::new(0);
    let work = || {
        let mut room = folder::room();
        while let Some(name) = names.get(next.fetch_add(1, Ordering::Relaxed)).filter(|_| !stop.load(Ordering::Relaxed)) {
            let same = alike(&a.join(name), &b.join(name), &mut room, stop);
            if !stop.load(Ordering::Relaxed) {
                tell(name, same);
            }
        }
    };
    std::thread::scope(|s| (0..THREADS.min(names.len())).for_each(|_| drop(s.spawn(work))));
}

/// The same, all at once.
pub fn all(names: &[String], a: &Path, b: &Path, stop: &AtomicBool) -> Vec<(String, bool)> {
    let found = Mutex::new(Vec::new());
    look(names, a, b, stop, |name, same| {
        if let Ok(mut f) = found.lock() {
            f.push((name.to_string(), same));
        }
    });
    found.into_inner().unwrap_or_default()
}

/// The two folders something was found out about.
pub type Pair = (PathBuf, PathBuf);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    #[test]
    fn each_side_says_what_the_other_lacks() {
        let list = |all: &[(&str, u64, i64, bool)]| {
            let mut l = Listing::default();
            all.iter().for_each(|(n, size, s, dir)| l.push(n, *size, s * 10_000_000, if *dir { 0x10 } else { 0 }));
            l
        };
        let a = list(&[("Same.txt", 5, 100, false), ("new", 5, 200, false), ("size", 6, 100, false), ("mine", 1, 1, false), ("both", 0, 1, true), ("odd", 1, 1, false)]);
        let b = list(&[("same.TXT", 5, 102, false), ("new", 9, 100, false), ("size", 5, 100, false), ("theirs", 1, 1, false), ("both", 0, 9, true), ("odd", 1, 1, true)]);
        let (x, y) = (marks(&a, &b), marks(&b, &a));
        let get = |m: &Marks, n: &str| m.get(n).copied();
        assert_eq!(["same.txt", "new", "size", "mine", "both", "odd", "theirs"].map(|n| get(&x, n)), [Some(Mark::Same), Some(Mark::Newer), Some(Mark::Differs), Some(Mark::Only), Some(Mark::Looking), Some(Mark::Differs), None]);
        let one = |attributes| { let mut l = Listing::default(); l.push("d", 0, 1, attributes); l };
        assert_eq!((marks(&one(0x10), &one(0x410))["d"], marks(&one(0x410), &one(0x410))["d"]), (Mark::Differs, Mark::Same), "a link is no folder");
        assert_eq!((get(&y, "new"), get(&y, "theirs"), y.len()), (Some(Mark::Older), Some(Mark::Only), 6));
    }

    #[test]
    fn folders_are_the_same_only_all_the_way_down() {
        let dir = TestDir::new("compare");
        for side in ["a", "b"] {
            for d in ["same/deep", "less/deep", "other/deep"] {
                std::fs::create_dir_all(dir.0.join(side).join(d)).unwrap();
                std::fs::write(dir.0.join(side).join(d).join("f"), "x").unwrap();
            }
        }
        std::fs::remove_file(dir.0.join("b/less/deep/f")).unwrap();
        std::fs::write(dir.0.join("a/other/deep/f"), "xyz").unwrap();
        let names = ["same", "less", "other", "none"].map(String::from);
        let mut found = all(&names, &dir.0.join("a"), &dir.0.join("b"), &AtomicBool::new(false));
        found.sort();
        assert_eq!(found, [("less".to_string(), false), ("none".into(), false), ("other".into(), false), ("same".into(), true)]);
        assert!(all(&names, &dir.0.join("a"), &dir.0.join("b"), &AtomicBool::new(true)).is_empty());
    }
}
