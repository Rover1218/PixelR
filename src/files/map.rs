// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What takes the room, as a picture: every file and folder is as large as what
//! is in it. All of a folder is read; what would be too small to be seen is
//! only counted.

use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};

use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT};

use super::archive::Progress;
use super::folder::{self, Listing};
use super::sizes::is_away;
use crate::layout::RectF;

const THREADS: usize = 12;
/// A part of all that is smaller than one in so many isn't shown.
const PARTS: u64 = 4000;
/// Smaller files are only counted while it is read: there are millions.
const WORTH_KEEPING: u64 = 256 << 10;

struct Node {
    path: PathBuf,
    /// Its place among the folders.
    above: usize,
    /// All that is in it, filled in at the end.
    size: u64,
}

struct Big {
    name: std::ffi::OsString,
    size: u64,
    modified: i64,
    created: i64,
    attributes: u32,
}

/// What lies in a folder itself: the larger files, and all small ones together.
struct Inside {
    folder: usize,
    big: Vec<Big>,
    small: u64,
}

struct Todo {
    folders: Vec<Node>,
    next: usize,
    busy: usize,
}

/// Reads all under `root`. `done` counts bytes on the way. The entries are the
/// files and folders that can be seen, each after the folder it is in, with
/// their whole paths; `Listing::above` says which that is.
pub fn read(root: &Path, progress: &Progress) -> Listing {
    let todo = Mutex::new(Todo { folders: vec![Node { path: root.to_path_buf(), above: usize::MAX, size: 0 }], next: 0, busy: 0 });
    let (more, all) = (Condvar::new(), Mutex::new(Vec::<Inside>::new()));
    let closed = AtomicU64::new(0);
    let work = || {
        let mut room = vec![0u64; 8 * 1024];
        loop {
            let (i, path) = {
                let Ok(mut t) = todo.lock() else { return };
                loop {
                    if progress.stop.load(Ordering::Relaxed) || (t.busy == 0 && t.next == t.folders.len()) {
                        more.notify_all();
                        return;
                    }
                    if t.next < t.folders.len() {
                        (t.next, t.busy) = (t.next + 1, t.busy + 1);
                        break (t.next - 1, t.folders[t.next - 1].path.clone());
                    }
                    let Ok(woken) = more.wait(t) else { return };
                    t = woken;
                }
            };
            let (mut inside, mut folders, mut sum) = (Inside { folder: i, big: Vec::new(), small: 0 }, Vec::new(), 0);
            let read = folder::each(&path, &mut room, |e, name| {
                let has = |a: u32| e.FileAttributes & a != 0;
                let size = e.EndOfFile as u64;
                if has(FILE_ATTRIBUTE_DIRECTORY.0) {
                    // What a link leads to lies elsewhere.
                    if !has(FILE_ATTRIBUTE_REPARSE_POINT.0) {
                        folders.push(Node { path: path.join(std::ffi::OsString::from_wide(name)), above: i, size: 0 });
                    }
                } else if is_away(e.FileAttributes) {
                    // Its content is only in the cloud.
                } else {
                    sum += size;
                    if size >= WORTH_KEEPING {
                        inside.big.push(Big { name: std::ffi::OsString::from_wide(name), size, modified: e.LastWriteTime, created: e.CreationTime, attributes: e.FileAttributes });
                    } else {
                        inside.small += size;
                    }
                }
            });
            closed.fetch_add(u64::from(read.is_err()), Ordering::Relaxed);
            progress.done.fetch_add(sum, Ordering::Relaxed);
            if let Ok(mut all) = all.lock() {
                all.push(inside);
            }
            if let Ok(mut t) = todo.lock() {
                t.folders.extend(folders);
                t.busy -= 1;
            }
            more.notify_all();
        }
    };
    std::thread::scope(|s| (0..THREADS).for_each(|_| drop(s.spawn(work))));
    if progress.stop.load(Ordering::Relaxed) {
        return Listing::default();
    }
    listed(todo.into_inner().map(|t| t.folders).unwrap_or_default(), all.into_inner().unwrap_or_default())
}

fn listed(mut folders: Vec<Node>, mut inside: Vec<Inside>) -> Listing {
    inside.sort_by_key(|i| i.folder);
    for i in &inside {
        folders[i.folder].size += i.small + i.big.iter().map(|b| b.size).sum::<u64>();
    }
    // A folder comes after the one it is in: from the back, each is complete.
    for i in (1..folders.len()).rev() {
        let (above, size) = (folders[i].above, folders[i].size);
        folders[above].size += size;
    }
    let mut list = Listing::scattered(true);
    let Some(all) = folders.first().map(|f| f.size) else { return list };
    let least = (all / PARTS).max(1);
    // Where each folder is among the entries.
    let mut places = vec![u32::MAX; folders.len()];
    for (i, f) in folders.iter().enumerate() {
        if i > 0 && (f.size < least || places[f.above] == u32::MAX) {
            continue;
        }
        places[i] = list.entries.len() as u32;
        list.push_whole(&f.path, f.size, 0, 0, FILE_ATTRIBUTE_DIRECTORY.0);
        if let Some(e) = list.entries.last_mut() {
            e.measured = true;
        }
        list.above.push(if i == 0 { u32::MAX } else { places[f.above] });
    }
    for i in &inside {
        let above = places[i.folder];
        for b in i.big.iter().filter(|b| above != u32::MAX && b.size >= least) {
            list.push_whole(&folders[i.folder].path.join(&b.name), b.size, b.modified, b.created, b.attributes);
            list.above.push(above);
        }
    }
    list
}

/// The same without what is gone since: the folders it was in are smaller then.
pub fn without_gone(list: &Listing) -> Listing {
    let n = list.entries.len();
    let mut sizes: Vec<u64> = list.entries.iter().map(|e| e.size).collect();
    let mut gone = vec![false; n];
    for i in 0..n {
        let above = list.above[i];
        // What is in a folder that is gone went with it.
        if above != u32::MAX && gone[above as usize] {
            gone[i] = true;
        } else if std::fs::symlink_metadata(folder::long(Path::new(&list.far[i]))).is_err() {
            gone[i] = true;
            let mut at = above;
            while at != u32::MAX {
                sizes[at as usize] -= list.entries[i].size.min(sizes[at as usize]);
                at = list.above[at as usize];
            }
        }
    }
    let mut left = Listing::scattered(true);
    let mut places = vec![u32::MAX; n];
    for i in (0..n).filter(|i| !gone[*i]) {
        places[i] = left.entries.len() as u32;
        left.push_like(list, i);
        if let Some(e) = left.entries.last_mut() {
            (e.size, e.measured) = (sizes[i], true);
        }
        left.above.push(if list.above[i] == u32::MAX { u32::MAX } else { places[list.above[i] as usize] });
    }
    left
}

/// Where each entry is drawn, in the order they are drawn in: a folder before
/// what is in it.
pub struct Tile {
    pub entry: u32,
    pub r: RectF,
    /// There is room for a folder's name above what is in it.
    pub titled: bool,
}

const GAP: f32 = 2.0;
const TITLE_H: f32 = 18.0;
/// Smaller ones can't be seen or hit.
const LEAST: f32 = 5.0;

/// Gives everything its place in `area`.
pub fn tiles(list: &Listing, area: RectF) -> Vec<Tile> {
    let mut inside: Vec<Vec<u32>> = vec![Vec::new(); list.entries.len()];
    for (i, a) in list.above.iter().enumerate().filter(|(_, a)| **a != u32::MAX) {
        inside[*a as usize].push(i as u32);
    }
    for all in &mut inside {
        all.sort_by_key(|i| std::cmp::Reverse(list.entries[*i as usize].size));
    }
    let mut done = Vec::new();
    if list.entries.first().is_some_and(|e| e.size > 0) {
        lay(list, &inside, 0, area, &mut done);
    }
    done
}

/// Lays out what is in folder `i` in `r`.
fn lay(list: &Listing, inside: &[Vec<u32>], i: u32, r: RectF, done: &mut Vec<Tile>) {
    // What is too small to be shown keeps its room, at the end.
    let whole = list.entries[i as usize].size as f64;
    let sizes: Vec<f64> = inside[i as usize].iter().map(|c| list.entries[*c as usize].size as f64).collect();
    for (c, at) in inside[i as usize].iter().zip(squares(&sizes, whole, r)) {
        let tile = RectF { w: at.w - GAP, h: at.h - GAP, ..at };
        if tile.w < LEAST || tile.h < LEAST {
            continue;
        }
        let is_dir = list.entries[*c as usize].is_dir();
        let titled = is_dir && tile.w > 56.0 && tile.h > TITLE_H + 14.0;
        done.push(Tile { entry: *c, r: tile, titled });
        if is_dir {
            let top = if titled { TITLE_H } else { GAP };
            let room = RectF { x: tile.x + GAP + 1.0, y: tile.y + top, w: tile.w - 2.0 * GAP, h: tile.h - top - GAP + 1.0 };
            if room.w > LEAST && room.h > LEAST {
                lay(list, inside, *c, room, done);
            }
        }
    }
}

/// Places for these sizes in `r`, the largest first, each as near to a square
/// as can be (Bruls, Huizing and van Wijk, "Squarified treemaps"). `whole`: what
/// all of `r` stands for.
fn squares(sizes: &[f64], whole: f64, mut r: RectF) -> Vec<RectF> {
    let mut places = Vec::with_capacity(sizes.len());
    let mut left = whole.max(sizes.iter().sum()).max(1.0);
    let mut at = 0;
    while at < sizes.len() && r.w > 0.5 && r.h > 0.5 {
        let (short, area) = (f64::from(r.w.min(r.h)), f64::from(r.w) * f64::from(r.h));
        let of = |size: f64| size / left * area;
        let worst = |sum: f64, max: f64, min: f64| {
            let side = sum / short;
            (max / side / side).max(side * side / min.max(1e-9))
        };
        let (mut n, mut sum) = (1, of(sizes[at]));
        let max = sum;
        while at + n < sizes.len() {
            let next = of(sizes[at + n]);
            if worst(sum + next, max, next) > worst(sum, max, of(sizes[at + n - 1])) {
                break;
            }
            (n, sum) = (n + 1, sum + next);
        }
        let side = (sum / short) as f32;
        let mut along = 0.0f32;
        for s in &sizes[at..at + n] {
            let len = (of(*s) / f64::from(side.max(1e-6))) as f32;
            places.push(if r.w >= r.h { RectF { x: r.x, y: r.y + along, w: side, h: len } } else { RectF { x: r.x + along, y: r.y, w: len, h: side } });
            along += len;
        }
        left -= sizes[at..at + n].iter().sum::<f64>();
        r = if r.w >= r.h { RectF { x: r.x + side, w: r.w - side, ..r } } else { RectF { y: r.y + side, h: r.h - side, ..r } };
        at += n;
    }
    places.resize(sizes.len(), RectF { w: 0.0, h: 0.0, ..r });
    places
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    #[test]
    fn everything_large_is_there_under_its_folder_and_the_rest_is_counted() {
        let dir = TestDir::new("map");
        for (name, kb) in [("a/film.mkv", 3000), ("a/deep/song.mp3", 1000), ("b.zip", 2000), ("a/deep/tiny.txt", 1)] {
            let path = dir.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![0; kb << 10]).unwrap();
        }
        std::fs::create_dir(dir.0.join("empty")).unwrap();
        let list = read(&dir.0, &Progress::default());
        let of = |l: &Listing, n: &str| l.entries.iter().position(|e| l.name(e) == n);
        let up = |l: &Listing, n: &str| l.name(&l.entries[l.above[of(l, n).unwrap()] as usize]).to_string();
        assert_eq!((list.entries[0].size, list.entries.len()), (6001 << 10, 6));
        assert_eq!((up(&list, "film.mkv"), up(&list, "song.mp3"), up(&list, "deep"), list.above[0]), ("a".into(), "deep".into(), "a".into(), u32::MAX));
        assert_eq!((list.entries[of(&list, "deep").unwrap()].size, of(&list, "tiny.txt"), of(&list, "empty")), (1001 << 10, None, None));
        assert_eq!(list.key(of(&list, "song.mp3").unwrap()), Some(dir.0.join("a").join("deep").join("song.mp3").to_str().unwrap()));
        std::fs::remove_dir_all(dir.0.join("a/deep")).unwrap();
        let left = without_gone(&list);
        assert_eq!((left.entries.len(), left.entries[0].size, left.entries[of(&left, "a").unwrap()].size), (4, 5000 << 10, 3000 << 10));
        assert_eq!(up(&left, "film.mkv"), "a");
        let stopped = Progress::default();
        stopped.stop.store(true, Ordering::Relaxed);
        assert!(read(&dir.0, &stopped).entries.is_empty());
    }

    #[test]
    fn each_place_is_as_large_as_what_it_stands_for_and_none_lies_over_another() {
        let sizes = [600.0, 600.0, 400.0, 300.0, 200.0, 200.0, 100.0];
        let r = RectF { x: 10.0, y: 20.0, w: 600.0, h: 400.0 };
        let all = squares(&sizes, 2400.0, r);
        for (s, p) in sizes.iter().zip(&all) {
            assert!((f64::from(p.w * p.h) - s * 100.0).abs() < 30.0, "{s}: {p:?}");
            assert!(p.x >= r.x - 0.1 && p.y >= r.y - 0.1 && p.right() <= r.right() + 0.1 && p.bottom() <= r.bottom() + 0.1);
            assert!(p.w.max(p.h) / p.w.min(p.h) < 3.5, "near a square: {p:?}");
        }
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                let over = (a.right().min(b.right()) - a.x.max(b.x)).max(0.0) * (a.bottom().min(b.bottom()) - a.y.max(b.y)).max(0.0);
                assert!(over < 1.0, "{a:?} {b:?}");
            }
        }
        // Half of it isn't shown: its room stays free.
        let half: f32 = squares(&[50.0, 50.0], 200.0, r).iter().map(|p| p.w * p.h).sum();
        assert!((half - 120_000.0).abs() < 100.0);
        assert_eq!(squares(&[], 0.0, r).len(), 0);
    }

    /// The largest drive of this PC; prints only numbers.
    #[test]
    #[ignore]
    fn live_map() {
        for drive in super::super::index::drives() {
            let t = std::time::Instant::now();
            let list = read(&drive, &Progress::default());
            let took = t.elapsed();
            let t = std::time::Instant::now();
            let n = tiles(&list, RectF { x: 0.0, y: 0.0, w: 900.0, h: 600.0 }).len();
            println!("{} GB in {:.1} s, {} kept, {n} tiles in {:.1} ms", list.entries.first().map_or(0, |e| e.size >> 30), took.as_secs_f32(), list.entries.len(), t.elapsed().as_secs_f64() * 1000.0);
        }
    }
}
