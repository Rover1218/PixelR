// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What takes the room, as a picture: every file and folder is as large as what
//! is in it. All of a folder is read; what would be too small to be seen is
//! only counted. A full drive has half a million folders and takes Windows ten
//! seconds and more, so the picture is there from the start and fills up; the
//! next time it begins with the last one.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT};

use super::archive::Progress;
use super::folder::{self, Listing};
use super::kinds::Genre;
use super::sizes::is_away;
use crate::layout::RectF;

const THREADS: usize = 12;
/// So many folders one thread takes at once, when there are enough.
const AT_ONCE: usize = 16;
/// A part of all that is smaller than one in so many isn't shown.
const PARTS: u64 = 10_000;
/// Smaller files are only counted while it is read: there are millions.
const WORTH_KEEPING: u64 = 256 << 10;
/// How often what is known by now is told.
const TOLD_EVERY: Duration = Duration::from_millis(500);

/// How much there is of each kind. Not to the last byte: only for the colours.
type Kinds = [f32; Genre::ALL.len()];

fn most(kinds: &Kinds) -> Genre {
    let largest = (0..kinds.len()).max_by(|a, b| kinds[*a].total_cmp(&kinds[*b])).filter(|i| kinds[*i] > 0.0);
    largest.map_or(Genre::Other, |i| Genre::ALL[i])
}

/// A folder. Of its path only the name: with half a million of them that counts.
struct Node {
    name: OsString,
    /// Its place among the folders.
    above: u32,
    /// The files right in it.
    size: u64,
    kinds: Kinds,
}

impl Node {
    fn new(name: OsString, above: u32) -> Node {
        Node { name, above, size: 0, kinds: Kinds::default() }
    }
}

struct Big {
    folder: u32,
    name: OsString,
    genre: Genre,
    size: u64,
    modified: i64,
    created: i64,
    attributes: u32,
}

/// What was found in one folder.
struct Seen {
    folder: u32,
    size: u64,
    kinds: Kinds,
    big: Vec<Big>,
    folders: Vec<OsString>,
    /// Some of Windows' own can't be opened by anybody.
    closed: bool,
}

#[derive(Default)]
struct Known {
    folders: Vec<Node>,
    big: Vec<Big>,
    /// The first folder nobody has taken yet, and how many are being read.
    next: usize,
    busy: usize,
    closed: usize,
}

impl Known {
    fn is_all(&self) -> bool {
        self.busy == 0 && self.next == self.folders.len()
    }

    fn take(&mut self) -> Vec<(u32, PathBuf)> {
        let n = ((self.folders.len() - self.next) / THREADS).clamp(1, AT_ONCE);
        let from = self.next;
        (self.next, self.busy) = (from + n, self.busy + n);
        (from..from + n).map(|i| (i as u32, path_of(&self.folders, i))).collect()
    }

    fn put(&mut self, seen: Seen) {
        let node = &mut self.folders[seen.folder as usize];
        (node.size, node.kinds) = (seen.size, seen.kinds);
        self.closed += usize::from(seen.closed);
        self.big.extend(seen.big);
        self.folders.extend(seen.folders.into_iter().map(|name| Node::new(name, seen.folder)));
    }
}

fn path_of(folders: &[Node], i: usize) -> PathBuf {
    let mut names: Vec<&OsStr> = Vec::new();
    let mut at = i;
    while at != 0 {
        names.push(&folders[at].name);
        at = folders[at].above as usize;
    }
    let mut path = PathBuf::from(&folders[0].name);
    path.extend(names.into_iter().rev());
    path
}

fn look_into(folder: u32, path: &Path, room: &mut [u64]) -> Seen {
    let mut seen = Seen { folder, size: 0, kinds: Kinds::default(), big: Vec::new(), folders: Vec::new(), closed: false };
    let read = folder::each(path, room, |e, name| {
        let has = |a: u32| e.FileAttributes & a != 0;
        if has(FILE_ATTRIBUTE_DIRECTORY.0) {
            // What a link leads to lies elsewhere.
            if !has(FILE_ATTRIBUTE_REPARSE_POINT.0) {
                seen.folders.push(OsString::from_wide(name));
            }
            return;
        }
        // Its content is only in the cloud.
        if is_away(e.FileAttributes) {
            return;
        }
        let (size, name) = (e.EndOfFile as u64, OsString::from_wide(name));
        let genre = Genre::of(&name.to_string_lossy(), false);
        seen.size += size;
        seen.kinds[genre as usize] += size as f32;
        if size >= WORTH_KEEPING {
            seen.big.push(Big { folder, name, genre, size, modified: e.LastWriteTime, created: e.CreationTime, attributes: e.FileAttributes });
        }
    });
    seen.closed = read.is_err();
    seen
}

/// Reads all under `root`. `done` counts bytes on the way; `total` is what the
/// drive has in use. The entries are the files and folders that can be seen,
/// each after the folder it is in, with their whole paths; `Listing::above` says
/// which that is. `so_far` is told now and then what is known by then. Stopped:
/// that is what comes back.
pub fn read(root: &Path, progress: &Progress, so_far: impl Fn(Listing)) -> Listing {
    read_telling(root, progress, TOLD_EVERY, so_far)
}

fn read_telling(root: &Path, progress: &Progress, every: Duration, so_far: impl Fn(Listing)) -> Listing {
    let known = Mutex::new(Known { folders: vec![Node::new(root.into(), 0)], ..Known::default() });
    let more = Condvar::new();
    let is_over = |k: &Known| k.is_all() || progress.stop.load(Ordering::Relaxed);
    // What is still to be read keeps its room, where it is known how much that is.
    let whole = if root.parent().is_none() { progress.total.load(Ordering::Relaxed) } else { 0 };
    std::thread::scope(|s| {
        for _ in 0..THREADS {
            s.spawn(|| work(&known, &more, progress));
        }
        loop {
            let Ok(k) = known.lock() else { return };
            let Ok((k, _)) = more.wait_timeout_while(k, every, |k| !is_over(k)) else { return };
            if is_over(&k) {
                more.notify_all();
                return;
            }
            let list = listed(&k, whole);
            drop(k);
            if !list.entries.is_empty() {
                so_far(list);
            }
        }
    });
    let mut known = known.into_inner().unwrap_or_default();
    if known.closed > 0 {
        crate::log::debug(&format!("the map leaves out {} folders that can't be opened", known.closed));
    }
    known.big.sort_by_key(|b| b.folder);
    if known.is_all() { listed(&known, 0) } else { listed(&known, whole).only_a_part(true) }
}

fn work(known: &Mutex<Known>, more: &Condvar, progress: &Progress) {
    let is_stopped = || progress.stop.load(Ordering::Relaxed);
    let next = || -> Option<MutexGuard<Known>> { more.wait_while(known.lock().ok()?, |k| k.next == k.folders.len() && k.busy > 0 && !is_stopped()).ok() };
    let mut room = vec![0u64; 8 * 1024];
    while let Some(mut k) = next().filter(|k| k.next < k.folders.len() && !is_stopped()) {
        let folders = k.take();
        drop(k);
        let mut seen = Vec::with_capacity(folders.len());
        for (i, path) in &folders {
            if is_stopped() {
                break;
            }
            seen.push(look_into(*i, path, &mut room));
        }
        progress.done.fetch_add(seen.iter().map(|s| s.size).sum(), Ordering::Relaxed);
        let Ok(mut k) = known.lock() else { return };
        // One that wasn't looked into stays busy: then it isn't all.
        k.busy -= seen.len();
        seen.into_iter().for_each(|s| k.put(s));
        drop(k);
        more.notify_all();
    }
    more.notify_all();
}

/// `whole`: what all of it will be at least; 0 where nobody knows.
fn listed(known: &Known, whole: u64) -> Listing {
    let folders = &known.folders;
    let (mut sizes, mut kinds): (Vec<u64>, Vec<Kinds>) = folders.iter().map(|f| (f.size, f.kinds)).unzip();
    // A folder comes after the one it is in: from the back, each is complete.
    for i in (1..folders.len()).rev() {
        let (above, size, own) = (folders[i].above as usize, sizes[i], kinds[i]);
        sizes[above] += size;
        kinds[above].iter_mut().zip(own).for_each(|(sum, k)| *sum += k);
    }
    let mut list = Listing::scattered(true);
    let Some(all) = sizes.first().map(|s| (*s).max(whole)).filter(|_| sizes[0] > 0) else { return list };
    let least = (all / PARTS).max(1);
    // Where each folder is among the entries, and what of it isn't.
    let mut places = vec![u32::MAX; folders.len()];
    let mut rest: Vec<Kinds> = Vec::new();
    for (i, f) in folders.iter().enumerate() {
        let above = if i == 0 { u32::MAX } else { places[f.above as usize] };
        if i > 0 && (sizes[i] < least || above == u32::MAX) {
            if let Some(r) = rest.get_mut(above as usize) {
                r.iter_mut().zip(kinds[i]).for_each(|(sum, k)| *sum += k);
            }
            continue;
        }
        places[i] = list.entries.len() as u32;
        rest.push(f.kinds);
        list.push_whole(&path_of(folders, i), if i == 0 { all } else { sizes[i] }, 0, 0, FILE_ATTRIBUTE_DIRECTORY.0);
        if let Some(e) = list.entries.last_mut() {
            e.measured = true;
        }
        list.above.push(above);
    }
    let mut of_files = Vec::new();
    for b in known.big.iter().filter(|b| b.size >= least) {
        let above = places[b.folder as usize];
        let Some(r) = rest.get_mut(above as usize) else { continue };
        r[b.genre as usize] -= b.size as f32;
        list.push_whole(&path_of(folders, b.folder as usize).join(&b.name), b.size, b.modified, b.created, b.attributes);
        list.above.push(above);
        of_files.push(b.genre);
    }
    list.kinds = rest.iter().map(most).chain(of_files).collect();
    if all > sizes[0] {
        // Most of that isn't read yet.
        list.kinds[0] = Genre::Other;
    }
    list
}

/// One entry of a map as it is kept; its place is the one it has in the list.
#[derive(Serialize, Deserialize)]
struct KeptEntry(String, u32, u64, i64, i64, u32, u8);

#[derive(Serialize, Deserialize)]
struct KeptMap {
    root: PathBuf,
    entries: Vec<KeptEntry>,
}

/// So many are kept, the newest first.
const KEPT: usize = 6;

pub fn file() -> PathBuf {
    crate::kept::data_dir().join("maps.json")
}

fn keep(file: &Path, root: &Path, list: &Listing) -> std::io::Result<()> {
    let entry = |i: usize| {
        let e = &list.entries[i];
        KeptEntry(list.name(e).to_string(), list.above[i], e.size, e.modified, e.created(), e.attributes(), list.kinds.get(i).map_or(u8::MAX, |k| *k as u8))
    };
    let new = KeptMap { root: root.into(), entries: (0..list.entries.len()).map(entry).collect() };
    let old: Vec<KeptMap> = crate::kept::load(file).unwrap_or_default();
    crate::kept::save(file, &std::iter::once(new).chain(old.into_iter().filter(|m| m.root != root)).take(KEPT).collect::<Vec<_>>())
}

/// How it was the last time.
fn kept(file: &Path, root: &Path) -> Option<Listing> {
    let all: Vec<KeptMap> = crate::kept::load(file).unwrap_or_default();
    let map = all.into_iter().find(|m| m.root == root)?;
    let mut list = Listing::scattered(true);
    let mut paths: Vec<PathBuf> = Vec::with_capacity(map.entries.len());
    for KeptEntry(name, above, size, modified, created, attributes, kind) in map.entries {
        // Only the first one is in none, and the others come after theirs.
        let (path, above) = if paths.is_empty() { (root.to_path_buf(), u32::MAX) } else { (paths.get(above as usize)?.join(name), above) };
        list.push_whole(&path, size, modified, created, attributes);
        if let Some(e) = list.entries.last_mut() {
            e.measured = true;
        }
        list.above.push(above);
        list.kinds.push(Genre::ALL.get(usize::from(kind)).copied().unwrap_or(Genre::Other));
        paths.push(path);
    }
    list.before = true;
    (!list.entries.is_empty()).then_some(list)
}

/// The map of `root` for the window: the last one at once, where there was one,
/// and otherwise what is known by and by. Stopped, that stays.
pub fn look(file: &Path, root: &Path, progress: &Progress, so_far: impl Fn(Listing)) -> Listing {
    let last = kept(file, root);
    if let Some(last) = &last {
        so_far(last.clone());
    }
    let new = read(root, progress, |l| if last.is_none() { so_far(l) });
    if !new.part {
        if let Err(e) = keep(file, root, &new) {
            crate::log::debug(&format!("the map isn't kept: {e}"));
        }
        return new;
    }
    last.map_or(new, |l| without_gone(&l).only_a_part(true))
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
    let mut left = Listing::scattered(true).only_a_part(list.part);
    left.before = list.before;
    let mut places = vec![u32::MAX; n];
    for i in (0..n).filter(|i| !gone[*i]) {
        places[i] = left.entries.len() as u32;
        left.push_like(list, i);
        if let Some(e) = left.entries.last_mut() {
            (e.size, e.measured) = (sizes[i], true);
        }
        left.above.push(if list.above[i] == u32::MAX { u32::MAX } else { places[list.above[i] as usize] });
        left.kinds.extend(list.kinds.get(i));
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
    /// Not the folder itself, but what is in it and too small to be shown.
    pub rest: bool,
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
    let (places, left) = squares(&sizes, whole, r);
    let rest = RectF { w: left.w - GAP, h: left.h - GAP, ..left };
    if rest.w >= GAP && rest.h >= GAP {
        done.push(Tile { entry: i, r: rest, titled: false, rest: true });
    }
    for (c, at) in inside[i as usize].iter().zip(places) {
        let tile = RectF { w: at.w - GAP, h: at.h - GAP, ..at };
        if tile.w < LEAST || tile.h < LEAST {
            continue;
        }
        let is_dir = list.entries[*c as usize].is_dir();
        let titled = is_dir && tile.w > 56.0 && tile.h > TITLE_H + 14.0;
        done.push(Tile { entry: *c, r: tile, titled, rest: false });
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
/// all of `r` stands for. And what is left of it.
fn squares(sizes: &[f64], whole: f64, mut r: RectF) -> (Vec<RectF>, RectF) {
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
    (places, r)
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
        let list = read(&dir.0, &Progress::default(), |_| ());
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
        assert!(read(&dir.0, &stopped, |_| ()).entries.is_empty());
    }

    /// Half a million folders take a while: nobody waits before an empty page.
    #[test]
    fn it_is_told_what_is_known_while_it_is_read_and_that_stays_when_it_is_stopped() {
        let dir = TestDir::new("map-by-and-by");
        for i in 0..400 {
            let folder = dir.0.join(format!("{i}")).join("in");
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("a.rs"), [0; 100]).unwrap();
        }
        let progress = Progress::default();
        let told = std::cell::RefCell::new(Vec::new());
        let list = read_telling(&dir.0, &progress, Duration::ZERO, |l| {
            told.borrow_mut().push(l);
            progress.stop.store(true, Ordering::Relaxed);
        });
        let told = told.into_inner();
        assert_eq!(told.len(), 1);
        assert!(list.part && !told[0].part && list.entries[0].size >= told[0].entries[0].size, "what was found by then");
        assert!(list.entries[0].size < 40_000);
        let all = read(&dir.0, &Progress::default(), |_| ());
        assert!(!all.part && all.entries[0].size == 40_000);
        let mut known = Known { folders: vec![Node::new("D:\\".into(), 0)], ..Known::default() };
        known.put(Seen { folder: 0, size: 100, kinds: { let mut k = Kinds::default(); k[Genre::Video as usize] = 100.0; k }, big: Vec::new(), folders: Vec::new(), closed: false });
        let (part, whole) = (listed(&known, 1000), listed(&known, 0));
        assert_eq!((part.entries[0].size, part.kinds[0]), (1000, Genre::Other), "what isn't read yet keeps its room, and has no colour");
        assert_eq!((whole.entries[0].size, whole.kinds[0]), (100, Genre::Video));
    }

    #[test]
    fn what_is_too_small_to_be_shown_has_the_colour_of_what_most_of_it_is() {
        let dir = TestDir::new("map-kinds");
        for (name, kb) in [("game/film.mkv", 9000), ("game/a.pak", 300), ("game/b.rs", 1), ("code/src/a.rs", 200), ("code/src/b.rs", 200), ("code/src/c.dll", 100)] {
            let path = dir.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![0; kb << 10]).unwrap();
        }
        let list = read(&dir.0, &Progress::default(), |_| ());
        let kind = |n: &str| list.kinds[list.entries.iter().position(|e| list.name(e) == n).unwrap()];
        assert_eq!(list.kinds.len(), list.entries.len());
        assert_eq!((kind("film.mkv"), kind("a.pak"), kind("src")), (Genre::Video, Genre::Data, Genre::Code));
        assert_eq!(kind("game"), Genre::Code, "the film and the data are there themselves");
        let all = tiles(&list, RectF { x: 0.0, y: 0.0, w: 900.0, h: 600.0 });
        let src = list.entries.iter().position(|e| list.name(e) == "src").unwrap() as u32;
        let (whole, rest) = (all.iter().find(|t| t.entry == src && !t.rest).unwrap(), all.iter().find(|t| t.entry == src && t.rest).unwrap());
        assert!(rest.r.w * rest.r.h > whole.r.w * whole.r.h * 0.3, "{:?} {:?}", whole.r, rest.r);
        assert!(rest.r.x >= whole.r.x && rest.r.right() <= whole.r.right() + 1.5 && rest.r.bottom() <= whole.r.bottom() + 1.5);
    }

    #[test]
    fn the_next_time_it_begins_with_the_last_one() {
        let dir = TestDir::new("map-kept");
        let (file, root) = (dir.0.join("kept").join("maps.json"), dir.0.join("all"));
        std::fs::create_dir_all(root.join("in")).unwrap();
        std::fs::write(root.join("in").join("a.pak"), vec![0; 400 << 10]).unwrap();
        let told = std::cell::RefCell::new(Vec::new());
        let look = |stop: bool| {
            let progress = Progress::default();
            progress.stop.store(stop, Ordering::Relaxed);
            told.borrow_mut().clear();
            look(&file, &root, &progress, |l| told.borrow_mut().push(l))
        };
        assert!(look(true).entries.is_empty() && !file.exists(), "a part isn't kept");
        let first = look(false);
        assert!(told.borrow().is_empty());
        std::fs::write(root.join("b.mkv"), vec![0; 900 << 10]).unwrap();
        let second = look(false);
        assert_eq!((told.borrow().len(), &told.borrow()[0].far, &told.borrow()[0].kinds, &told.borrow()[0].above), (1, &first.far, &first.kinds, &first.above));
        assert_eq!((second.entries.len(), second.entries[0].size), (first.entries.len() + 1, 1300 << 10));
        let stopped = look(true);
        assert!(stopped.part && stopped.before && stopped.far == second.far, "it is still there, and says from when it is");
        assert!(!second.before && told.borrow().iter().all(|l| l.before));
        std::fs::remove_file(root.join("b.mkv")).unwrap();
        let without = look(true);
        assert!(without.part && without.before && without.entries.len() == first.entries.len(), "but not what is gone");
        let again = kept(&file, &root).unwrap();
        assert!(second.entries.iter().zip(&again.entries).all(|(a, b)| (a.size, a.modified, a.created(), a.attributes()) == (b.size, b.modified, b.created(), b.attributes())));
        // Written over by something that doesn't know better.
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains(&u32::MAX.to_string()));
        std::fs::write(&file, text.replace(&u32::MAX.to_string(), "7")).unwrap();
        assert_eq!(kept(&file, &root).unwrap().above[0], u32::MAX);
        std::fs::write(&file, text.replace("\"in\",0,", "\"in\",99,")).unwrap();
        assert!(kept(&file, &root).is_none(), "in a folder that isn't there");
        // Another folder, and a file that is no map.
        assert!(kept(&file, &dir.0).is_none());
        std::fs::write(&file, "no").unwrap();
        assert!(kept(&file, &root).is_none());
    }

    #[test]
    fn each_place_is_as_large_as_what_it_stands_for_and_none_lies_over_another() {
        let sizes = [600.0, 600.0, 400.0, 300.0, 200.0, 200.0, 100.0];
        let r = RectF { x: 10.0, y: 20.0, w: 600.0, h: 400.0 };
        let (all, left) = squares(&sizes, 2400.0, r);
        assert!(left.w * left.h < 30.0, "all of it is shown: {left:?}");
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
        let (places, left) = squares(&[50.0, 50.0], 200.0, r);
        let half: f32 = places.iter().map(|p| p.w * p.h).sum();
        assert!((half - 120_000.0).abs() < 100.0 && (left.w * left.h - 120_000.0).abs() < 100.0);
        assert!(places.iter().all(|p| p.right() <= left.x + 0.1 || p.bottom() <= left.y + 0.1 || p.x >= left.right() - 0.1 || p.y >= left.bottom() - 0.1));
        assert_eq!(squares(&[], 0.0, r).0.len(), 0);
    }

    /// All drives of this PC, or `MAP_OF`; prints only numbers and kinds.
    #[test]
    #[ignore]
    fn live_map() {
        let drives = std::env::var("MAP_OF").map_or_else(|_| super::super::index::drives(), |d| vec![d.into()]);
        for drive in drives {
            let t = std::time::Instant::now();
            let progress = Progress::default();
            progress.total.store(crate::shell::used_on(&drive).unwrap_or(0), Ordering::Relaxed);
            let first = std::cell::Cell::new(None);
            let list = read(&drive, &progress, |_| first.set(first.get().or(Some(t.elapsed()))));
            let took = t.elapsed();
            let t = std::time::Instant::now();
            let all = tiles(&list, RectF { x: 0.0, y: 0.0, w: 1000.0, h: 660.0 });
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            println!("{} GB in {:.1} s, first seen after {:?}, {} kept, {} tiles in {ms:.1} ms", list.entries.first().map_or(0, |e| e.size >> 30), took.as_secs_f32(), first.get(), list.entries.len(), all.len());
            // What is seen: files, and what is too small.
            let is_seen = |t: &&Tile| t.rest || !list.entries[t.entry as usize].is_dir();
            let area = |g: Genre| all.iter().filter(is_seen).filter(|t| list.kinds[t.entry as usize] == g).map(|t| t.r.w * t.r.h).sum::<f32>();
            let whole: f32 = Genre::ALL.into_iter().map(area).sum();
            println!("  {}", Genre::ALL.into_iter().map(|g| format!("{} {:.0}%", g.words(), area(g) * 100.0 / whole)).collect::<Vec<_>>().join(", "));
        }
    }
}
