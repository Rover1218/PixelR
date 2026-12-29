// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Files that are there more than once. Those of the same size are read side by
//! side and compared to the last byte: what is called the same is the same.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM};

use super::archive::Progress;
use super::folder::{self, Listing};
use super::sizes::is_away;

/// Smaller ones take hardly any room, and there are very many.
const LEAST: u64 = 100 << 10;
const THREADS: usize = 4;
/// So much of each is read at a time.
const PIECE: usize = 1 << 20;
/// What Windows and programs need twice, they need twice.
const LEFT_OUT: [&str; 9] = ["windows", "windows.old", "program files", "program files (x86)", "programdata", "$recycle.bin", "system volume information", "$windows.~bt", "recovery"];
const LEFT_OUT_BELOW: [&str; 3] = ["appdata", "node_modules", ".git"];

#[derive(Clone, Debug, PartialEq)]
struct One {
    path: PathBuf,
    size: u64,
    modified: i64,
    created: i64,
    attributes: u32,
    id: u64,
}

/// Whether it isn't looked into this folder: what lies there isn't the user's.
fn is_left_out(name: &str, at_top: bool) -> bool {
    let is = |all: &[&str]| all.iter().any(|l| l.eq_ignore_ascii_case(name));
    is(&LEFT_OUT_BELOW) || (at_top && is(&LEFT_OUT))
}

/// Whether duplicates can be looked for in here: Windows' own folders and those
/// of programs are left alone.
pub fn may_look(folder: &Path) -> bool {
    let mut names = folder.components().filter_map(|c| match c {
        std::path::Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
        _ => None,
    });
    !names.next().is_some_and(|n| is_left_out(&n, true)) && !names.any(|n| is_left_out(&n, false))
}

/// All files under `root` that may have a twin, by their size.
fn collect(root: &Path, progress: &Progress) -> Vec<Vec<One>> {
    let mut by_size: HashMap<u64, Vec<One>> = HashMap::new();
    let mut todo = vec![root.to_path_buf()];
    let mut room = folder::room();
    while let Some(dir) = todo.pop() {
        if progress.stop.load(Ordering::Relaxed) {
            return Vec::new();
        }
        let at_top = dir.parent().is_none();
        // One that can't be read has nothing to compare.
        let _ = folder::each(&dir, &mut room, |e, name| {
            let has = |a: u32| e.FileAttributes & a != 0;
            if has(FILE_ATTRIBUTE_REPARSE_POINT.0) && has(FILE_ATTRIBUTE_DIRECTORY.0) || is_away(e.FileAttributes) {
                return;
            }
            let path = dir.join(std::ffi::OsString::from_wide(name));
            if has(FILE_ATTRIBUTE_DIRECTORY.0) {
                if !is_left_out(&String::from_utf16_lossy(name), at_top) {
                    todo.push(path);
                }
            } else if e.EndOfFile as u64 >= LEAST && !(has(FILE_ATTRIBUTE_HIDDEN.0) && has(FILE_ATTRIBUTE_SYSTEM.0)) {
                by_size.entry(e.EndOfFile as u64).or_default().push(One { path, size: e.EndOfFile as u64, modified: e.LastWriteTime, created: e.CreationTime, attributes: e.FileAttributes, id: e.FileId as u64 });
            }
        });
    }
    let mut all: Vec<Vec<One>> = by_size.into_values().map(apart).filter(|g| g.len() > 1).collect();
    // The large ones first: they are what matters, should it be stopped.
    all.sort_by_key(|g| std::cmp::Reverse(g[0].size));
    all
}

/// Without second names of the same file: those take no room of their own.
fn apart(mut group: Vec<One>) -> Vec<One> {
    let mut seen = std::collections::HashSet::new();
    group.retain(|f| f.id == 0 || seen.insert(f.id));
    group
}

/// Splits files of one size into those that are the same to the last byte.
fn alike(group: Vec<One>, progress: &Progress) -> Vec<Vec<One>> {
    // As many are open at a time as that takes little memory.
    const AT_ONCE: usize = 32;
    let mut done = Vec::new();
    let mut classes = vec![group];
    while let Some(mut class) = classes.pop() {
        // Of very many only the first ones are read at once; each of the others
        // is compared with those later.
        let later = if class.len() > AT_ONCE { class.split_off(AT_ONCE) } else { Vec::new() };
        let mut found = read_apart(class, progress);
        if progress.stop.load(Ordering::Relaxed) {
            return Vec::new();
        }
        for part in later.chunks(AT_ONCE - 1) {
            let mut rest = part.to_vec();
            for class in &mut found {
                if rest.is_empty() {
                    break;
                }
                let first = class[0].clone();
                let mut with = vec![first.clone()];
                with.append(&mut rest);
                for c in read_apart(with, progress) {
                    if c.iter().any(|f| f.path == first.path) { class.extend(c.into_iter().filter(|f| f.path != first.path)) } else { rest.extend(c) }
                }
            }
            if !rest.is_empty() {
                found.extend(read_apart(rest, progress));
            }
        }
        done.extend(found);
    }
    done.into_iter().filter(|c| c.len() > 1).collect()
}

/// Reads these side by side, and puts those that are the same together. One
/// that can't be read is left out.
fn read_apart(group: Vec<One>, progress: &Progress) -> Vec<Vec<One>> {
    let open = |f: One| Some((File::open(folder::long(&f.path)).ok()?, f));
    let mut classes: Vec<Vec<(File, One)>> = vec![group.into_iter().filter_map(open).collect()];
    let mut bufs: Vec<Vec<u8>> = Vec::new();
    let mut whole = Vec::new();
    while let Some(mut class) = classes.pop() {
        loop {
            if progress.stop.load(Ordering::Relaxed) {
                return Vec::new();
            }
            if class.len() < 2 {
                // Alone it needn't be read any further.
                whole.push(class.into_iter().map(|c| c.1).collect());
                break;
            }
            bufs.resize_with(bufs.len().max(class.len()), Vec::new);
            let mut kept = Vec::new();
            for (i, (mut file, one)) in class.into_iter().enumerate() {
                let buf = &mut bufs[kept.len()];
                buf.clear();
                let _ = i;
                if (&mut file).take(PIECE as u64).read_to_end(buf).is_ok() {
                    progress.done.fetch_add(buf.len() as u64, Ordering::Relaxed);
                    kept.push((file, one));
                }
            }
            if kept.is_empty() {
                break;
            }
            let over = bufs[0].is_empty();
            // Those that begin with the same go on together.
            let mut parts: Vec<(usize, Vec<(File, One)>)> = Vec::new();
            for (i, f) in kept.into_iter().enumerate() {
                match parts.iter_mut().find(|(first, _)| bufs[*first] == bufs[i]) {
                    Some((_, part)) => part.push(f),
                    None => parts.push((i, vec![f])),
                }
            }
            if parts.len() == 1 && over {
                whole.push(parts.remove(0).1.into_iter().map(|c| c.1).collect());
                break;
            }
            let mut parts = parts.into_iter().map(|p| p.1);
            class = parts.next().unwrap_or_default();
            classes.extend(parts);
        }
    }
    whole
}

/// Looks through `root`. What is there more than once stands together, what
/// takes the most room first, and in each group the oldest first.
pub fn find(root: &Path, progress: &Progress) -> Listing {
    let groups = collect(root, progress);
    progress.total.store(groups.iter().flatten().map(|f| f.size).sum(), Ordering::Relaxed);
    let next = AtomicUsize::new(0);
    let groups: Vec<Mutex<Option<Vec<One>>>> = groups.into_iter().map(|g| Mutex::new(Some(g))).collect();
    let found = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..THREADS {
            s.spawn(|| {
                while let Some(group) = groups.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let Some(group) = group.lock().ok().and_then(|mut g| g.take()) else { continue };
                    let same = alike(group, progress);
                    if let Ok(mut found) = found.lock() {
                        found.extend(same);
                    }
                }
            });
        }
    });
    listed(found.into_inner().unwrap_or_default())
}

/// The groups as rows, each under a heading.
fn listed(mut groups: Vec<Vec<One>>) -> Listing {
    for g in &mut groups {
        g.sort_by(|a, b| a.modified.min(a.created).cmp(&b.modified.min(b.created)).then_with(|| a.path.cmp(&b.path)));
    }
    let waste = |g: &Vec<One>| g[0].size * (g.len() as u64 - 1);
    groups.sort_by(|a, b| waste(b).cmp(&waste(a)).then_with(|| a[0].path.cmp(&b[0].path)));
    let mut list = Listing::scattered(false);
    for g in groups {
        list.heads.push((list.entries.len() as u32, head(g.len(), g[0].size)));
        g.iter().for_each(|f| list.push_whole(&f.path, f.size, f.modified, f.created, f.attributes));
    }
    list
}

fn head(n: usize, size: u64) -> String {
    format!("{n} times the same, {} each", crate::taskmgr::words::size(size))
}

fn is_as_it_was(m: &std::fs::Metadata, size: u64, modified: i64) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.len() == size && m.last_write_time() as i64 == modified
}

/// A file as it was when it was compared.
#[derive(Clone, PartialEq, Debug)]
pub struct Fact {
    pub path: PathBuf,
    pub size: u64,
    pub modified: i64,
}

/// What has to be true still before these are deleted: that they are as they
/// were, and so are the ones that stay.
pub fn facts(list: &Listing, going: &[PathBuf]) -> Vec<Fact> {
    let going: std::collections::HashSet<&Path> = going.iter().map(PathBuf::as_path).collect();
    let fact = |i: usize| Fact { path: PathBuf::from(&list.far[i]), size: list.entries[i].size, modified: list.entries[i].modified };
    let ends = list.heads.iter().skip(1).map(|h| h.0 as usize).chain([list.entries.len()]);
    let groups = list.heads.iter().map(|h| h.0 as usize).zip(ends);
    groups.filter(|(from, to)| (*from..*to).any(|i| going.contains(Path::new(&list.far[i])))).flat_map(|(from, to)| from..to).map(fact).collect()
}

/// Which of these is another one by now. None: all is as it was.
pub fn changed(facts: &[Fact]) -> Option<&Path> {
    facts.iter().find(|f| !std::fs::symlink_metadata(folder::long(&f.path)).is_ok_and(|m| is_as_it_was(&m, f.size, f.modified))).map(|f| f.path.as_path())
}

/// The same without what is gone or was written since; and without what is
/// alone then.
pub fn without_gone(list: &Listing) -> Listing {
    let mut left = Listing::scattered(false);
    let ends = list.heads.iter().skip(1).map(|h| h.0 as usize).chain([list.entries.len()]);
    for (from, to) in list.heads.iter().map(|h| h.0 as usize).zip(ends) {
        let there: Vec<usize> = (from..to).filter(|i| std::fs::symlink_metadata(folder::long(Path::new(&list.far[*i]))).is_ok_and(|m| is_as_it_was(&m, list.entries[*i].size, list.entries[*i].modified))).collect();
        if there.len() > 1 {
            left.heads.push((left.entries.len() as u32, head(there.len(), list.entries[from].size)));
            there.iter().for_each(|i| left.push_like(list, *i));
        }
    }
    left
}

/// How much room is won when only one of each stays.
pub fn waste(list: &Listing) -> u64 {
    let all: u64 = list.entries.iter().map(|e| e.size).sum();
    all - list.heads.iter().map(|h| list.entries[h.0 as usize].size).sum::<u64>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    fn told(l: &Listing) -> Vec<Vec<String>> {
        let ends = l.heads.iter().skip(1).map(|h| h.0 as usize).chain([l.entries.len()]);
        l.heads.iter().zip(ends).map(|(h, end)| (h.0 as usize..end).map(|i| l.name(&l.entries[i]).to_string()).collect()).collect()
    }

    #[test]
    fn only_what_is_the_same_to_the_last_byte_is_called_the_same() {
        let dir = TestDir::new("same");
        let write = |name: &str, len: usize, change: Option<usize>| {
            let mut all: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
            if let Some(at) = change {
                all[at] ^= 1;
            }
            let path = dir.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, all).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(15));
        };
        let big = (2 << 20) + 77;
        write("film.bin", big, None);
        write("deep/er/ছবি film.bin", big, None);
        write("other film.bin", big, Some(big - 1));
        write("third.bin", big, Some(5));
        write("third again.bin", big, Some(5));
        write("a.bin", 200_000, None);
        write("b.bin", 200_000, None);
        write("c.bin", 200_000, None);
        write("small.txt", 500, None);
        write("small 2.txt", 500, None);
        write("AppData/a.bin", 200_000, None);
        // A second name for the same file takes no room.
        std::fs::hard_link(dir.0.join("film.bin"), dir.0.join("same file.bin")).unwrap();
        let progress = Progress::default();
        let list = find(&dir.0, &progress);
        let mut groups = told(&list);
        let first: Vec<&str> = groups.iter().map(|g| g[0].as_str()).collect();
        assert!(first[2] == "a.bin" && groups[2] == ["a.bin", "b.bin", "c.bin"], "what wins least comes last: {groups:?}");
        groups.truncate(2);
        // Either name of the first film may stand for it.
        assert!(groups.iter().any(|g| g[1] == "ছবি film.bin" && g.len() == 2) && groups.contains(&vec!["third.bin".into(), "third again.bin".into()]), "{groups:?}");
        assert_eq!(waste(&list), 2 * big as u64 + 400_000);
        assert!(list.heads[2].1.starts_with("3 times the same"));
        // One is written to, with the same size: it isn't the same any more.
        let all = facts(&list, &[dir.0.join("b.bin")]);
        assert_eq!((all.len(), changed(&all)), (3, None), "its whole group");
        std::fs::write(dir.0.join("c.bin"), vec![1; 200_000]).unwrap();
        assert_eq!(changed(&all), Some(dir.0.join("c.bin").as_path()));
        assert_eq!(told(&without_gone(&list)).last().unwrap(), &["a.bin", "b.bin"]);
        std::fs::remove_file(dir.0.join("c.bin")).unwrap();
        write("c.bin", 200_000, None);
        let list = find(&dir.0, &Progress::default());
        // One of two is deleted, and one of three.
        std::fs::remove_file(dir.0.join("third.bin")).unwrap();
        std::fs::remove_file(dir.0.join("b.bin")).unwrap();
        let left = without_gone(&list);
        assert_eq!((told(&left).len(), told(&left)[1].clone(), left.heads[1].1.starts_with("2 times")), (2, vec!["a.bin".to_string(), "c.bin".into()], true));
        let stopped = Progress::default();
        stopped.stop.store(true, Ordering::Relaxed);
        assert!(find(&dir.0, &stopped).entries.is_empty());
    }

    #[test]
    fn very_many_of_one_size_are_told_apart_too() {
        let dir = TestDir::new("same many");
        // Three kinds, forty of each.
        for i in 0..120usize {
            std::fs::write(dir.0.join(format!("{i:03}.bin")), vec![(i % 3) as u8; LEAST as usize]).unwrap();
        }
        let list = find(&dir.0, &Progress::default());
        let groups = told(&list);
        assert_eq!(groups.iter().map(Vec::len).collect::<Vec<_>>(), [40, 40, 40]);
        assert!(groups.iter().all(|g| g.iter().map(|n| n[..3].parse::<usize>().unwrap() % 3).collect::<std::collections::HashSet<_>>().len() == 1));
    }

    #[test]
    fn what_windows_and_programs_need_twice_is_left_alone() {
        let may = |p: &str| may_look(Path::new(p));
        assert!(may(r"C:\") && may(r"C:\Users\Me\Pictures") && may(r"D:\Films\Windows"));
        assert!(!may(r"C:\Windows\System32") && !may(r"C:\Program Files\App") && !may(r"C:\Users\Me\AppData\Local"));
    }
}
