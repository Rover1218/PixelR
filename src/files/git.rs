// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What has changed in a folder of code since Git last wrote it down: read from
//! Git's own list, `.git/index`. Git itself is never started for it: a folder that
//! came from somebody else may tell Git to run programs, and only looking at a
//! folder must not do that.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use super::folder;
use super::sums;

/// How a file stands to what Git has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Changed,
    New,
}

impl Mark {
    pub fn words(self) -> &'static str {
        match self {
            Mark::Changed => "Changed",
            Mark::New => "New",
        }
    }
}

/// By name in small letters.
pub type Marks = HashMap<String, Mark>;

/// One line of Git's list.
#[derive(Clone, PartialEq, Debug)]
struct Entry {
    /// From the top folder on, with `/`.
    path: String,
    /// When the file was last changed, as Git saw it: seconds, and what is left.
    when: (u32, u32),
    size: u32,
    id: [u8; 20],
    /// A file, and not a link or another project.
    is_file: bool,
    /// The user has told Git not to look at it.
    is_left: bool,
}

/// What is looked at for one folder, at most: a project can be huge, and one
/// from somebody else can be made to take for ever.
struct Left {
    files: usize,
    bytes: u64,
    /// The folders that were looked at on the way to a file.
    ways: HashMap<PathBuf, Way>,
}

impl Left {
    fn new() -> Left {
        Left { files: FILES, bytes: BYTES, ways: HashMap::new() }
    }
}

/// When it has to be over, or whether somebody has stopped it.
struct End<'a> {
    stop: &'a AtomicBool,
    until: Instant,
}

impl End<'_> {
    fn is_now(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || Instant::now() > self.until
    }
}

const PATIENCE: Duration = Duration::from_secs(10);
/// No path on Windows that Git knows is longer; and all of them together.
const PATH: usize = 4096;
const PATHS: usize = 128 << 20;
/// Lines of all `.gitignore` files that count, and the letters in one.
const RULES: usize = 5000;
const RULE: usize = 300;
/// Git's settings, and what leads to them.
const SMALL: u64 = 1 << 20;

const FILES: usize = 20_000;
const DIRS: usize = 20_000;
const BYTES: u64 = 64 << 20;
/// A list larger than this belongs to a project of millions of files.
const LIST: u64 = 64 << 20;
/// Larger files aren't read to be compared.
const LARGE: u64 = 8 << 20;

/// The marks of what is in `dir`, each with whether it is a folder. None: it is
/// in no project of Git's, or was stopped.
pub fn marks(dir: &Path, names: &[(String, bool)], stop: &AtomicBool) -> Option<Marks> {
    // Another computer isn't asked for all that.
    if !is_on_a_drive(dir) {
        return None;
    }
    let end = End { stop, until: Instant::now() + PATIENCE };
    let (top, git) = dir.ancestors().find_map(|a| Some((a.to_path_buf(), project(a)?)))?;
    let inner = dir.strip_prefix(&top).ok()?.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>();
    if inner.first().is_some_and(|f| f.eq_ignore_ascii_case(".git")) {
        return None;
    }
    let list = git.join("index");
    let all = match std::fs::symlink_metadata(folder::long(&list)) {
        Ok(_) => entries(&plain_file(&list, LIST)?)?,
        // Nothing was ever added: all of it is new.
        Err(_) => Vec::new(),
    };
    let rules = Rules::of(&top, &git, &inner);
    let prefix = inner.iter().map(|p| format!("{p}/")).collect::<String>();
    let small = prefix.to_lowercase();
    let mut left = Left::new();
    let (mut known, mut marks) = (HashSet::new(), Marks::new());
    for e in &all {
        if end.is_now() {
            return None;
        }
        let path = e.path.to_lowercase();
        let Some(rest) = path.strip_prefix(&small) else { continue };
        let name = rest.split('/').next().unwrap_or(rest).to_string();
        // One changed file is enough for its folder.
        if !marks.contains_key(&name) && !is_same(e, &top, &mut left) {
            marks.insert(name.clone(), Mark::Changed);
        }
        known.insert(name);
    }
    if rules.is_out(prefix.trim_end_matches('/'), true, &end) {
        return (!end.is_now()).then_some(marks);
    }
    for (name, is_dir) in names {
        if end.is_now() {
            return None;
        }
        let low = name.to_lowercase();
        if known.contains(&low) || low == ".git" || rules.is_out(&format!("{prefix}{name}"), *is_dir, &end) {
            continue;
        }
        // Git knows no empty folders. A link is one thing to it, and isn't gone into.
        let path = dir.join(name);
        if !is_dir || is_link(&path) || std::fs::read_dir(folder::long(&dir.join(name))).is_ok_and(|mut d| d.next().is_some()) {
            marks.insert(low, Mark::New);
        }
    }
    (!end.is_now()).then_some(marks)
}

/// On a drive of this PC, however it is written: a folder from somebody else must
/// not make us ask another computer, which would hear who is asking.
fn is_on_a_drive(path: &Path) -> bool {
    const REMOTE: u32 = 4;
    let Some(Component::Prefix(p)) = path.components().next() else { return false };
    // Of the other ways to write it none is needed, and each has rules of its own.
    let Prefix::Disk(letter) = p.kind() else { return false };
    let root = windows::core::HSTRING::from(format!("{}:\\", char::from(letter)));
    path.is_absolute() && unsafe { windows::Win32::Storage::FileSystem::GetDriveTypeW(&root) } != REMOTE
}

/// A link, or another folder in this one's place. What is only in the cloud is none.
fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(folder::long(path)).is_ok_and(|m| m.file_type().is_symlink())
}

/// What lies on the way to something in a project.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    /// Only folders.
    Straight,
    /// It isn't there.
    Gone,
    /// A link, which may lead anywhere; or nobody wants to look any further.
    Led,
}

/// How one gets from `top`, which is open already, to the folder `to`. Looked at
/// from above, one after the other: what lies behind a link isn't touched, as it
/// may be on another computer. All of it by the long form of the path, in which
/// each name is only itself, and so it has to be read afterwards, too.
fn way(top: &Path, to: &Path, known: &mut HashMap<PathBuf, Way>) -> Way {
    let mut at = PathBuf::new();
    let mut is_ours = true;
    let mut open = top.components();
    for part in to.components() {
        is_ours = is_ours && open.next() == Some(part);
        at.push(part);
        if is_ours || matches!(part, Component::Prefix(_) | Component::RootDir) {
            continue;
        }
        let is = match known.get(&at) {
            Some(is) => *is,
            None if known.len() >= DIRS => Way::Led,
            None => {
                let is = match std::fs::symlink_metadata(folder::long(&at)) {
                    Ok(m) if m.file_type().is_symlink() => Way::Led,
                    Ok(m) if m.is_dir() => Way::Straight,
                    _ => Way::Gone,
                };
                known.insert(at.clone(), is);
                is
            }
        };
        if is != Way::Straight {
            return is;
        }
    }
    Way::Straight
}

/// The same path without going up and down again, as Windows takes it: by the
/// names alone.
fn plain_way(path: &Path) -> PathBuf {
    path.components().fold(PathBuf::new(), |mut at, part| {
        if part == Component::ParentDir {
            at.pop();
        } else {
            at.push(part);
        }
        at
    })
}

/// What is in a file of a project: only of a real one, as a link may lead
/// anywhere, and not of one that is larger than such a file ever is.
fn plain_file(path: &Path, most: u64) -> Option<Vec<u8>> {
    let path = folder::long(path);
    std::fs::symlink_metadata(&path).ok().filter(|m| m.is_file() && m.len() <= most)?;
    std::fs::read(path).ok()
}

/// Where Git keeps its things for the project whose top folder this is.
fn project(top: &Path) -> Option<PathBuf> {
    let git = top.join(".git");
    let m = std::fs::symlink_metadata(folder::long(&git)).ok()?;
    let dir = if m.is_dir() {
        git
    } else {
        // A second place for the same project, or a project in a project.
        let text = String::from_utf8(plain_file(&git, PATH as u64)?).ok()?;
        plain_way(&top.join(text.strip_prefix("gitdir:")?.trim()))
    };
    if !is_on_a_drive(&dir) || way(top, &dir, &mut HashMap::new()) != Way::Straight {
        return None;
    }
    // One with longer sums isn't understood.
    let config = String::from_utf8_lossy(&plain_file(&dir.join("config"), SMALL).unwrap_or_default()).to_lowercase();
    (plain_file(&dir.join("HEAD"), SMALL).is_some() && !config.contains("sha256")).then_some(dir)
}

fn entries(b: &[u8]) -> Option<Vec<Entry>> {
    const HEAD: usize = 12;
    const FIXED: usize = 62;
    let two = |at: usize| b.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
    let four = |at: usize| b.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    let version = four(4)?;
    if !b.starts_with(b"DIRC") || !(2..=4).contains(&version) {
        return None;
    }
    let mut all: Vec<Entry> = Vec::new();
    let (mut at, mut together) = (HEAD, 0usize);
    for _ in 0..four(8)? {
        let flags = two(at + 60)?;
        let is_long = version > 2 && flags & 0x4000 != 0;
        let more = if is_long { two(at + FIXED)? } else { 0 };
        let mut from = at + FIXED + if is_long { 2 } else { 0 };
        // In the newest kind only what is different from the name before.
        let mut kept = String::new();
        if version == 4 {
            let (mut n, mut byte) = (0usize, *b.get(from)?);
            from += 1;
            n |= usize::from(byte & 0x7F);
            while byte & 0x80 != 0 {
                byte = *b.get(from)?;
                from += 1;
                n = (n.checked_add(1)?.checked_mul(128)?) | usize::from(byte & 0x7F);
            }
            let last = all.last().map_or("", |e| e.path.as_str());
            kept = last.get(..last.len().checked_sub(n)?)?.to_string();
        }
        let len = b.get(from..)?.iter().position(|c| *c == 0)?;
        // With a few letters more for each name a small list could fill the memory.
        together += kept.len() + len;
        if kept.len() + len > PATH || together > PATHS {
            return None;
        }
        let path = kept + std::str::from_utf8(&b[from..from + len]).ok()?;
        all.push(Entry {
            when: (four(at + 8)?, four(at + 12)?),
            size: four(at + 36)?,
            id: b.get(at + 40..at + 60)?.try_into().ok()?,
            is_file: four(at + 24)? >> 12 & 0xF == 0b1000,
            // Never looked at, or left out of this place on purpose.
            is_left: flags & 0x8000 != 0 || more & 0x4000 != 0,
            path,
        });
        // The older kinds fill up to eight bytes, with at least one.
        at = if version == 4 { from + len + 1 } else { at + (from - at + len + 8) / 8 * 8 };
    }
    Some(all)
}

/// Whether the file is still what Git has. What can't be found out counts as the same.
fn is_same(e: &Entry, top: &Path, left: &mut Left) -> bool {
    // Never out of the project, whatever the list says.
    if !e.is_file || e.is_left || left.files == 0 || e.path.split('/').any(|p| matches!(p, "" | "." | "..") || p.contains([':', '\\'])) {
        return true;
    }
    left.files -= 1;
    let path = top.join(&e.path);
    match path.parent().map_or(Way::Led, |dir| way(top, dir, &mut left.ways)) {
        Way::Straight => {}
        Way::Gone => return false,
        // Behind a link it isn't the project's file any more, and nobody knows whose.
        Way::Led => return true,
    }
    let path = folder::long(&path);
    let Ok(m) = std::fs::symlink_metadata(&path) else { return false };
    if !m.is_file() {
        return false;
    }
    let when = m.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).unwrap_or_default();
    if e.size == m.len() as u32 && e.when.0 == when.as_secs() as u32 && (e.when.1 == when.subsec_nanos() || e.when.1 == 0) {
        return true;
    }
    if m.len() > LARGE {
        return e.size == m.len() as u32;
    }
    if m.len() > left.bytes {
        return true;
    }
    left.bytes -= m.len();
    let Ok(bytes) = std::fs::read(&path) else { return true };
    if sums::of_git(&bytes) == Some(e.id) {
        return true;
    }
    // On Windows lines may end in another way than in Git.
    let is_text = !bytes.contains(&0) && bytes.windows(2).any(|w| w == b"\r\n");
    is_text && sums::of_git(&with_plain_ends(&bytes)) == Some(e.id)
}

fn with_plain_ends(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().enumerate().filter(|(i, b)| !(**b == b'\r' && bytes.get(i + 1) == Some(&b'\n'))).map(|(_, b)| *b).collect()
}

/// One line of a `.gitignore`.
struct Rule {
    /// The folder it is about, with a `/` at its end.
    of: String,
    like: Vec<char>,
    /// It takes back what one before it has said.
    is_not: bool,
    only_folders: bool,
    /// It is about a path, not about any name below.
    is_path: bool,
}

struct Rules(Vec<Rule>);

impl Rules {
    fn of(top: &Path, git: &Path, inner: &[String]) -> Rules {
        let read = |file: PathBuf, of: &str| -> Vec<Rule> {
            let text = plain_file(&file, SMALL).unwrap_or_default();
            String::from_utf8_lossy(&text).lines().filter_map(|l| rule(l, of)).collect()
        };
        let mut all = read(crate::shell::home().join(r".config\git\ignore"), "");
        if !is_link(&git.join("info")) {
            all.extend(read(git.join("info").join("exclude"), ""));
        }
        all.extend(read(top.join(".gitignore"), ""));
        let (mut dir, mut of) = (top.to_path_buf(), String::new());
        for part in inner {
            dir.push(part);
            of = format!("{of}{part}/").to_lowercase();
            all.extend(read(dir.join(".gitignore"), &of));
        }
        all.truncate(RULES);
        Rules(all)
    }

    /// Whether Git leaves this out, or a folder it is in.
    fn is_out(&self, path: &str, is_dir: bool, end: &End) -> bool {
        let path = path.to_lowercase();
        let ends = path.match_indices('/').map(|(i, _)| (i, true)).chain([(path.len(), is_dir)]);
        ends.into_iter().any(|(to, is_dir)| self.says(&path[..to], is_dir, end))
    }

    /// The last rule that is about it decides.
    fn says(&self, path: &str, is_dir: bool, end: &End) -> bool {
        let is_meant = |r: &&Rule| {
            // Then nobody hears the answer any more.
            if end.is_now() {
                return true;
            }
            let Some(rest) = path.strip_prefix(r.of.as_str()).filter(|p| !p.is_empty()) else { return false };
            let what = if r.is_path { rest } else { rest.rsplit('/').next().unwrap_or(rest) };
            (is_dir || !r.only_folders) && is_like(&r.like, &what.chars().collect::<Vec<_>>())
        };
        self.0.iter().rev().find(is_meant).is_some_and(|r| !r.is_not)
    }
}

fn rule(line: &str, of: &str) -> Option<Rule> {
    let line = line.trim_end_matches(['\r', ' ']);
    if line.is_empty() || line.starts_with('#') || line.len() > RULE {
        return None;
    }
    let (is_not, line) = line.strip_prefix('!').map_or((false, line), |l| (true, l));
    let (only_folders, line) = line.strip_suffix('/').map_or((false, line), |l| (true, l));
    let is_path = line.contains('/');
    let like: Vec<char> = line.strip_prefix('/').unwrap_or(line).to_lowercase().chars().collect();
    (!like.is_empty()).then(|| Rule { of: of.into(), like, is_not, only_folders, is_path })
}

/// Git's patterns: `*` and `?` stay in one folder, `**` goes through any.
fn is_like(p: &[char], s: &[char]) -> bool {
    /// What was tried already isn't tried again: a pattern full of stars would
    /// take for ever.
    fn from(p: &[char], s: &[char], i: usize, j: usize, tried: &mut HashSet<(usize, usize)>) -> bool {
        if !tried.insert((i, j)) {
            return false;
        }
        let one = |s: &[char]| s.get(j).is_some_and(|c| *c != '/');
        match p.get(i) {
            None => j == s.len(),
            Some('*') if p.get(i + 1) == Some(&'*') => match p.get(i + 2) {
                Some('/') => from(p, s, i + 3, j, tried) || (j..s.len()).any(|k| s[k] == '/' && from(p, s, i + 3, k + 1, tried)),
                _ => (j..=s.len()).any(|k| from(p, s, i + 2, k, tried)),
            },
            Some('*') => {
                let end = s[j..].iter().position(|c| *c == '/').map_or(s.len(), |n| j + n);
                (j..=end).any(|k| from(p, s, i + 1, k, tried))
            }
            Some('?') => one(s) && from(p, s, i + 1, j + 1, tried),
            Some('[') if let Some((is_in, next)) = one(s).then(|| class(p, i, s[j])).flatten() => is_in && from(p, s, next, j + 1, tried),
            Some('\\') if i + 1 < p.len() => s.get(j) == p.get(i + 1) && from(p, s, i + 2, j + 1, tried),
            Some(c) => s.get(j) == Some(c) && from(p, s, i + 1, j + 1, tried),
        }
    }
    from(p, s, 0, 0, &mut HashSet::new())
}

/// `[a-z]` at `i`: whether this letter is one of them, and what comes behind.
fn class(p: &[char], i: usize, c: char) -> Option<(bool, usize)> {
    let is_not = matches!(p.get(i + 1), Some('!' | '^'));
    let from = i + 1 + usize::from(is_not);
    // One at the very beginning is meant as itself.
    let end = (from + 1..p.len()).find(|k| p[*k] == ']')?;
    let (mut k, mut found) = (from, false);
    while k < end {
        if k + 2 < end && p[k + 1] == '-' {
            found |= (p[k]..=p[k + 2]).contains(&c);
            k += 3;
        } else {
            found |= p[k] == c;
            k += 1;
        }
    }
    Some((found != is_not, end + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    fn like(p: &str, s: &str) -> bool {
        is_like(&p.chars().collect::<Vec<_>>(), &s.chars().collect::<Vec<_>>())
    }

    #[test]
    fn patterns_mean_what_they_mean_to_git() {
        for (p, s) in [("*.log", "a.log"), ("a?c", "abc"), ("**/target", "x/y/target"), ("**/target", "target"), ("a/**", "a/b/c"), ("a/**/b", "a/b"), ("a/**/b", "a/x/y/b"), ("[a-c]1", "b1"), ("[!a]1", "b1"), ("\\*", "*"), ("a[", "a[")] {
            assert!(like(p, s), "{p} {s}");
        }
        for (p, s) in [("*.log", "a/b.log"), ("a?c", "a/c"), ("a/*", "a/b/c"), ("[a-c]1", "d1"), ("\\*", "x"), ("target", "targets"), ("", "a")] {
            assert!(!like(p, s), "{p} {s}");
        }
        // Full of stars, and soon answered.
        assert!(!like(&"*a".repeat(60), &"a".repeat(59)));
    }

    /// A list of Git's as its version 2 writes it.
    fn index(files: &[(&str, &Path)]) -> Vec<u8> {
        let mut b = [&b"DIRC"[..], &2u32.to_be_bytes(), &(files.len() as u32).to_be_bytes()].concat();
        for (name, file) in files {
            let from = b.len();
            let m = std::fs::metadata(file).unwrap();
            let when = m.modified().unwrap().duration_since(SystemTime::UNIX_EPOCH).unwrap();
            for v in [0, 0, when.as_secs() as u32, when.subsec_nanos(), 0, 0, 0o100_644, 0, 0, m.len() as u32] {
                b.extend(v.to_be_bytes());
            }
            b.extend(sums::of_git(&std::fs::read(file).unwrap()).unwrap());
            b.extend((name.len() as u16).to_be_bytes());
            b.extend(name.as_bytes());
            b.push(0);
            while (b.len() - from) % 8 != 0 {
                b.push(0);
            }
        }
        b
    }

    #[test]
    fn what_has_changed_since_and_what_is_new_is_known() {
        let dir = TestDir::new("git");
        let top = dir.0.as_path();
        let put = |name: &str, text: &str| {
            std::fs::create_dir_all(top.join(name).parent().unwrap()).unwrap();
            std::fs::write(top.join(name), text).unwrap();
        };
        put(".git/HEAD", "ref: refs/heads/main");
        for (name, text) in [("same.rs", "fn a() {}\n"), ("other.rs", "fn b() {}\n"), ("src/deep/x.rs", "x\n"), ("src/deep/y.rs", "y\n"), ("docs/a.md", "a\n"), ("ends.txt", "one\ntwo\n")] {
            put(name, text);
        }
        let tracked = ["docs/a.md", "ends.txt", "other.rs", "same.rs", "src/deep/x.rs", "src/deep/y.rs"];
        let files: Vec<(&str, PathBuf)> = tracked.iter().map(|n| (*n, top.join(n))).collect();
        std::fs::write(top.join(".git/index"), index(&files.iter().map(|(n, p)| (*n, p.as_path())).collect::<Vec<_>>())).unwrap();
        let names = || -> Vec<(String, bool)> { std::fs::read_dir(top).unwrap().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e.path().is_dir())).collect() };
        let now = || marks(top, &names(), &AtomicBool::new(false)).unwrap();
        assert_eq!(now(), Marks::new(), "nothing was done yet");

        put("other.rs", "fn b() { 1 }\n");
        put("src/deep/y.rs", "why\n");
        // Written again as it was, and with other ends of its lines: both are the same to Git.
        put("same.rs", "fn a() {}\n");
        put("ends.txt", "one\r\ntwo\r\n");
        put("Neu ছবি.txt", "new");
        put("target/a.exe", "x");
        put("a.log", "x");
        put("keep.log", "x");
        std::fs::create_dir(top.join("empty")).unwrap();
        put(".gitignore", "/target\n*.log\n!keep.log\n# all\n");
        let expected: Marks = [("other.rs", Mark::Changed), ("src", Mark::Changed), ("neu ছবি.txt", Mark::New), ("keep.log", Mark::New), (".gitignore", Mark::New)].map(|(n, m)| (n.to_string(), m)).into();
        assert_eq!(now(), expected);
        // In a folder below; and in one that is left out nothing is new.
        let below = marks(&top.join(r"src\deep"), &[("x.rs".into(), false), ("y.rs".into(), false), ("z.log".into(), false)], &AtomicBool::new(false)).unwrap();
        assert_eq!(below, [("y.rs".to_string(), Mark::Changed)].into());
        assert_eq!(marks(&top.join("target"), &[("a.exe".into(), false)], &AtomicBool::new(false)), Some(Marks::new()));
        // One that is gone: its folder has changed.
        std::fs::remove_file(top.join("docs/a.md")).unwrap();
        assert_eq!(now().get("docs"), Some(&Mark::Changed));
        assert_eq!(marks(top, &names(), &AtomicBool::new(true)), None);
        assert_eq!(marks(&top.join(".git"), &[], &AtomicBool::new(false)), None);
    }

    /// On a real project: how many marks, and how long that took.
    /// `PIXELR_DIR=<folder> cargo test live_marks -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_marks() {
        let dir = PathBuf::from(std::env::var_os("PIXELR_DIR").unwrap());
        let names: Vec<(String, bool)> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e.path().is_dir())).collect();
        let since = std::time::Instant::now();
        let all = marks(&dir, &names, &AtomicBool::new(false)).unwrap();
        let of = |m: Mark| all.values().filter(|v| **v == m).count();
        println!("{} changed, {} new of {} in {:?}", of(Mark::Changed), of(Mark::New), names.len(), since.elapsed());
    }

    #[test]
    fn a_damaged_list_says_nothing_and_never_leads_out() {
        assert_eq!(entries(b"DIRC\0\0\0\x02\0\0\0\x05short"), None);
        assert_eq!(entries(b"nothing"), None);
        let e = |path: &str| Entry { path: path.into(), when: (0, 0), size: 1, id: [0; 20], is_file: true, is_left: false };
        let mut left = Left { files: 9, ..Left::new() };
        for path in ["../a", "a/../../b", "C:/Windows/win.ini", r"a\..\b"] {
            assert!(is_same(&e(path), Path::new(r"C:\there is no such folder"), &mut left), "{path}");
        }
        assert_eq!(left.files, 9, "nobody looked");
    }

    #[test]
    fn a_folder_from_somebody_else_never_asks_another_computer() {
        let dir = TestDir::new("git away");
        // A name that leads nowhere: should it be asked for, nobody answers.
        for to in ["//nobody.invalid/share", r"\\nobody.invalid\share", r"/\nobody.invalid/share", r"\\?\UNC\nobody.invalid\share", r"\\.\pipe\nothing"] {
            std::fs::write(dir.0.join(".git"), format!("gitdir: {to}")).unwrap();
            let since = Instant::now();
            assert_eq!(project(&dir.0), None, "{to}");
            assert!(since.elapsed() < Duration::from_millis(500), "{to}: somebody was asked");
        }
        assert!(is_on_a_drive(&dir.0) && !is_on_a_drive(Path::new("//a/b")) && !is_on_a_drive(Path::new("src")));
        // A second place on this PC is fine.
        std::fs::create_dir(dir.0.join("real")).unwrap();
        std::fs::write(dir.0.join("real/HEAD"), "ref: x").unwrap();
        std::fs::write(dir.0.join(".git"), "gitdir: real\n").unwrap();
        assert_eq!(project(&dir.0), Some(dir.0.join("real")));
        std::fs::write(dir.0.join("real/config"), vec![b' '; 2 << 20]).unwrap();
        assert!(project(&dir.0).is_some(), "settings that are too large are left out");
    }

    #[test]
    fn a_link_in_a_project_isnt_followed() {
        let dir = TestDir::new("git links");
        let (top, away) = (dir.0.join("project"), dir.0.join("elsewhere"));
        for d in [&top.join(".git"), &away.join("sub")] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(top.join(".git/HEAD"), "ref: x").unwrap();
        std::fs::write(away.join("a.txt"), "a").unwrap();
        std::fs::write(away.join("sub/b.txt"), "b").unwrap();
        crate::kept::link_folder(&top.join("led"), &away);
        // Both are said to have been another file: only looking would tell that they are not that one.
        std::fs::write(top.join(".git/index"), index(&[("led/a.txt", &away.join("a.txt")), ("led/sub/b.txt", &away.join("sub/b.txt"))])).unwrap();
        std::fs::write(away.join("a.txt"), "another one").unwrap();
        std::fs::remove_file(away.join("sub/b.txt")).unwrap();
        assert_eq!(marks(&top, &[("led".into(), true)], &AtomicBool::new(false)), Some(Marks::new()));
        // New to Git it is one thing, whatever is in it.
        std::fs::remove_file(top.join(".git/index")).unwrap();
        assert_eq!(marks(&top, &[("led".into(), true)], &AtomicBool::new(false)), Some([("led".to_string(), Mark::New)].into()));
        assert!(is_link(&top.join("led")) && !is_link(&top) && !is_link(&away.join("none")));
        let to = |p: &str| way(&top, &top.join(p), &mut HashMap::new());
        assert_eq!((to("led/sub"), to(".git"), to("none/sub"), to("led.")), (Way::Led, Way::Straight, Way::Gone, Way::Gone));
        // Nor on the way to where Git keeps its things.
        std::fs::write(away.join("HEAD"), "ref: x").unwrap();
        let other = dir.0.join("other");
        std::fs::create_dir(&other).unwrap();
        // Also when it is written in a way that most of Windows takes for the same.
        for led in ["../project/led", "../project/led.", "../project/led ./", "../project/./led/../led", "../project/led/sub/..", r"..\project\led"] {
            std::fs::write(other.join(".git"), format!("gitdir: {led}")).unwrap();
            assert_eq!(project(&other), None, "{led}");
        }
        std::fs::write(other.join(".git"), "gitdir: ../elsewhere").unwrap();
        assert!(project(&other).is_some());
        // The links go before what they lead to.
        std::fs::remove_dir(top.join("led")).unwrap();
    }

    #[test]
    fn only_so_many_folders_are_remembered() {
        let dir = TestDir::new("git ways");
        let mut known: HashMap<PathBuf, Way> = (0..DIRS).map(|i| (PathBuf::from(i.to_string()), Way::Straight)).collect();
        std::fs::create_dir(dir.0.join("a")).unwrap();
        assert_eq!((way(&dir.0, &dir.0.join("a"), &mut known), known.len()), (Way::Led, DIRS));
    }

    #[test]
    fn a_small_list_cant_fill_the_memory() {
        // Each name is the one before and a letter more.
        let mut b = [&b"DIRC"[..], &4u32.to_be_bytes(), &50_000u32.to_be_bytes()].concat();
        for _ in 0..50_000 {
            b.extend([0u8; 24]);
            b.extend(0o100_644u32.to_be_bytes());
            b.extend([0u8; 12 + 20 + 2]);
            b.extend([0, b'a', 0]);
        }
        assert_eq!(entries(&b), None);
    }

    #[test]
    fn rules_that_take_for_ever_are_given_up() {
        let rules = Rules(vec![rule(&"*a".repeat(140), "").unwrap()]);
        let stop = AtomicBool::new(false);
        let end = End { stop: &stop, until: Instant::now() + PATIENCE };
        assert!(!rules.is_out(&"a".repeat(139), false, &end));
        stop.store(true, Ordering::Relaxed);
        assert!(end.is_now());
        assert!(rule(&"a".repeat(RULE + 1), "").is_none());
    }

    #[test]
    fn the_newest_kind_of_list_leaves_out_what_the_name_before_has() {
        let mut b = [&b"DIRC"[..], &4u32.to_be_bytes(), &2u32.to_be_bytes()].concat();
        for (gone, rest) in [(0u8, "src/one.rs"), (6, "two.rs")] {
            b.extend([0u8; 24]);
            b.extend(0o100_644u32.to_be_bytes());
            b.extend([0u8; 12 + 20 + 2]);
            b.push(gone);
            b.extend(rest.as_bytes());
            b.push(0);
        }
        assert_eq!(entries(&b).unwrap().iter().map(|e| e.path.as_str()).collect::<Vec<_>>(), ["src/one.rs", "src/two.rs"]);
    }
}
