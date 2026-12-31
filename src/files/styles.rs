// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! How a folder is shown: in what order, in which groups, as a list or as
//! pictures. Each folder keeps what was chosen for it (`data/views.json`).

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::folder::{By, Entry, Listing, Sort};
use super::kinds::Genre;
use super::query::{Facts, Query};
use super::tags::Tag;
use super::view::{TILE_H, TILE_W};
use crate::taskmgr::words;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Group {
    #[default]
    None,
    Day,
    Kind,
    Size,
    Letter,
    Tag,
}

impl Group {
    pub const ALL: [(Group, &'static str); 6] = [(Group::None, "None"), (Group::Day, "Day"), (Group::Kind, "Kind"), (Group::Size, "Size"), (Group::Letter, "Letter"), (Group::Tag, "Colour")];
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub sort: Sort,
    pub group: Group,
    /// Pictures in rows instead of a list.
    pub grid: bool,
    /// How large those are: 0 as usual, one step smaller is -1.
    pub size: i8,
}

/// The smallest and the largest pictures.
const SIZES: std::ops::RangeInclusive<i8> = -1..=2;

impl Style {
    /// One step larger or smaller; what is smaller than the smallest is a list.
    pub fn zoomed(self, larger: bool) -> Style {
        match (self.grid, larger) {
            (false, true) => Style { grid: true, size: *SIZES.start(), ..self },
            (false, false) => self,
            (true, false) if self.size <= *SIZES.start() => Style { grid: false, size: 0, ..self },
            (true, _) => Style { size: (self.size + if larger { 1 } else { -1 }).clamp(*SIZES.start(), *SIZES.end()), ..self },
        }
    }

    /// The room one picture has with its name.
    pub fn tile(self) -> (f32, f32) {
        match self.size {
            i8::MIN..=-1 => (92.0, 106.0),
            0 => (TILE_W, TILE_H),
            1 => (170.0, 184.0),
            2.. => (250.0, 264.0),
        }
    }

    /// Where downloads go, what came last comes first.
    pub const NEWEST: Style = Style { sort: Sort { by: By::Recent, down: true }, group: Group::Day, grid: false, size: 0 };
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Styles {
    /// For those that have none of their own.
    all: Style,
    /// The latest last.
    own: Vec<(String, Style)>,
}

/// Something that was chosen, to be kept.
#[derive(Clone, PartialEq, Debug)]
pub enum Chosen {
    For(String, Style),
    /// For all folders: what was chosen for single ones is over.
    All(Style),
}

/// More than these aren't kept: the oldest goes.
const MOST: usize = 1000;

/// What a folder's own is kept under.
pub fn key(folder: &Path) -> String {
    folder.to_string_lossy().to_lowercase()
}

impl Styles {
    pub fn of(&self, key: &str) -> Option<Style> {
        self.own.iter().find(|o| o.0 == key).map(|o| o.1)
    }

    pub fn usual(&self) -> Style {
        self.all
    }

    pub fn take(&mut self, chosen: &Chosen) {
        match chosen {
            Chosen::For(key, style) => {
                self.own.retain(|o| o.0 != *key);
                self.own.push((key.clone(), *style));
                let gone = self.own.len().saturating_sub(MOST);
                self.own.drain(..gone);
            }
            Chosen::All(style) => *self = Styles { all: *style, own: Vec::new() },
        }
    }
}

fn file() -> std::path::PathBuf {
    crate::kept::data_dir().join("views.json")
}

pub fn load() -> Styles {
    crate::kept::load(&file()).unwrap_or_default()
}

/// Keeps what was chosen; what another window has kept meanwhile stays.
pub fn keep(chosen: &[Chosen]) -> std::io::Result<()> {
    keep_in(&file(), chosen)
}

fn keep_in(file: &Path, chosen: &[Chosen]) -> std::io::Result<()> {
    // One that can't be read now isn't written over.
    let mut all: Styles = crate::kept::load(file)?;
    chosen.iter().for_each(|c| all.take(c));
    crate::kept::save(file, &all)
}

/// Rows from this number on are headings, not files.
pub const HEADINGS: u32 = u32::MAX - 4096;

/// What decides on the rows of a list.
pub struct Wish<'a> {
    pub style: Style,
    pub query: &'a Query,
    pub hidden: bool,
    pub today: i64,
    /// How far the clock on the wall is ahead.
    pub offset_ms: i64,
    /// The colour the user has given it.
    pub tag: &'a dyn Fn(usize, &Entry) -> Option<Tag>,
}

/// The rows of a list: places in it, and headings with their words.
pub fn rows(list: &Listing, w: &Wish) -> (Vec<u32>, Vec<String>) {
    let q = w.query;
    let picky = q.is_picky();
    let day = |e: &Entry| words::day_with(e.recent(), w.offset_ms);
    let fits = |i: usize, e: &Entry, name: &str| !picky || (q.takes(name, Facts { is_dir: e.is_dir(), size: e.size, day: if q.days.is_some() { day(e) } else { 0 } }) && q.tag.is_none_or(|t| (w.tag)(i, e) == Some(t)));
    if !list.heads.is_empty() {
        return with_own_heads(list, list.shown(Sort { by: By::Best, down: false }, &q.words, true, fits));
    }
    let shown = list.shown(w.style.sort, &q.words, w.hidden, fits);
    // Not where pictures stand beside each other.
    if w.style.group == Group::None || w.style.grid {
        return (shown, Vec::new());
    }
    grouped(list, shown, w)
}

/// A list that has headings of its own: only those with something under them.
fn with_own_heads(list: &Listing, shown: Vec<u32>) -> (Vec<u32>, Vec<String>) {
    let (mut rows, mut heads) = (Vec::with_capacity(shown.len() + list.heads.len()), Vec::new());
    let mut next = 0;
    for i in shown {
        let mut head = None;
        while let Some((_, words)) = list.heads.get(next).filter(|h| h.0 <= i) {
            (head, next) = (Some(words), next + 1);
        }
        if let Some(words) = head.filter(|_| heads.len() < (u32::MAX - HEADINGS) as usize) {
            rows.push(HEADINGS + heads.len() as u32);
            heads.push(words.clone());
        }
        rows.push(i);
    }
    (rows, heads)
}

fn grouped(list: &Listing, mut shown: Vec<u32>, w: &Wish) -> (Vec<u32>, Vec<String>) {
    let Style { sort, group, .. } = w.style;
    // The groups go the same way as the order they come from.
    let turned = match (group, sort.by) {
        (Group::Day, By::Recent | By::Modified) | (Group::Size, By::Size) => !sort.down,
        (Group::Letter, By::Name) | (Group::Kind, By::Kind) => sort.down,
        _ => false,
    };
    let of = |i: u32| {
        let e = &list.entries[i as usize];
        let (n, words) = group_of(list, i as usize, e, w);
        (if turned { u32::MAX - n } else { n }, words)
    };
    let mut keyed: Vec<(u32, String, u32)> = shown.drain(..).map(|i| { let (n, words) = of(i); (n, words, i) }).collect();
    // One that keeps the order within a group.
    keyed.sort_by_key(|k| k.0);
    let (mut rows, mut heads) = (Vec::with_capacity(keyed.len() + 16), Vec::<String>::new());
    let mut last = None;
    for (n, words, i) in keyed {
        if last != Some(n) && heads.len() < (u32::MAX - HEADINGS) as usize {
            rows.push(HEADINGS + heads.len() as u32);
            heads.push(words);
        }
        last = Some(n);
        rows.push(i);
    }
    (rows, heads)
}

/// The group's place among the others, and what it is called.
fn group_of(list: &Listing, i: usize, e: &Entry, w: &Wish) -> (u32, String) {
    const MB: u64 = 1 << 20;
    let named = |all: &[&str], n: usize| (n as u32, all[n].to_string());
    match w.style.group {
        Group::None => (0, String::new()),
        Group::Day => {
            let time = if w.style.sort.by == By::Recent { e.recent() } else { e.modified };
            named(&["Today", "Yesterday", "Last 7 days", "Last 30 days", "Older"], match w.today - words::day_with(time, w.offset_ms) {
                i64::MIN..=0 => 0,
                1 => 1,
                2..=6 => 2,
                7..=29 => 3,
                _ => 4,
            })
        }
        Group::Kind => {
            let g = Genre::of(list.name(e), e.is_dir());
            (g as u32, g.words().into())
        }
        Group::Size => named(&["Folders", "Over 1 GB", "100 MB to 1 GB", "10 to 100 MB", "1 to 10 MB", "Under 1 MB", "Empty"], match e.size {
            _ if !e.measured => 0,
            0 => 6,
            s if s >= 1024 * MB => 1,
            s if s >= 100 * MB => 2,
            s if s >= 10 * MB => 3,
            s if s >= MB => 4,
            _ => 5,
        }),
        Group::Letter => match list.name(e).chars().next() {
            Some(c) if c.is_ascii_digit() => (1, "0 to 9".into()),
            Some(c) if c.is_alphabetic() => {
                let c = c.to_uppercase().next().unwrap_or(c);
                (c as u32 + 1, c.to_string())
            }
            _ => (0, "Signs".into()),
        },
        Group::Tag => (w.tag)(i, e).map_or((Tag::ALL.len() as u32, "No colour".into()), |t| (t as u32, t.words().into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    const DAY: i64 = 864_000_000_000;
    const TO_1970: i64 = 116_444_736_000_000_000;

    fn some() -> Listing {
        let mut l = Listing::default();
        // Name, size, days ago, folder.
        for (name, size, ago, dir) in [("Work", 0, 3, true), ("b.jpg", 200 << 20, 0, false), ("a.pdf", 5 << 20, 1, false), ("Ärger.txt", 0, 40, false), ("2 b.png", 2 << 30, 0, false), ("_x", 10, 10, false)] {
            l.push(name, size, (100 - ago) * DAY + TO_1970, if dir { 0x10 } else { 0 });
        }
        l
    }

    fn told(group: Group, sort: Sort) -> Vec<String> {
        let list = some();
        let style = Style { sort, group, grid: false, size: 0 };
        let tag = |i: usize, _: &Entry| (i == 2).then_some(Tag::Blue);
        let (rows, heads) = rows(&list, &Wish { style, query: &Query::default(), hidden: false, today: 100, offset_ms: 0, tag: &tag });
        rows.iter().map(|r| if *r >= HEADINGS { format!("# {}", heads[(r - HEADINGS) as usize]) } else { list.name(&list.entries[*r as usize]).to_string() }).collect()
    }

    #[test]
    fn files_stand_under_what_they_have_in_common() {
        let by = |by, down| Sort { by, down };
        assert_eq!(told(Group::Day, by(By::Name, false)), ["# Today", "2 b.png", "b.jpg", "# Yesterday", "a.pdf", "# Last 7 days", "Work", "# Last 30 days", "_x", "# Older", "Ärger.txt"]);
        assert_eq!(told(Group::Day, by(By::Modified, false))[..2], ["# Older", "Ärger.txt"], "the oldest first, groups too");
        assert_eq!(told(Group::Kind, by(By::Size, true)), ["# Folders", "Work", "# Pictures", "2 b.png", "b.jpg", "# Documents", "a.pdf", "Ärger.txt", "# Other files", "_x"]);
        assert_eq!(told(Group::Size, by(By::Name, false)), ["# Folders", "Work", "# Over 1 GB", "2 b.png", "# 100 MB to 1 GB", "b.jpg", "# 1 to 10 MB", "a.pdf", "# Under 1 MB", "_x", "# Empty", "Ärger.txt"]);
        assert_eq!(told(Group::Letter, by(By::Name, false)), ["# Signs", "_x", "# 0 to 9", "2 b.png", "# A", "a.pdf", "# B", "b.jpg", "# W", "Work", "# Ä", "Ärger.txt"]);
        assert_eq!(told(Group::Tag, by(By::Name, false))[..3], ["# Blue", "a.pdf", "# No colour"]);
        assert_eq!(told(Group::None, by(By::Name, false)).len(), 6);
    }

    #[test]
    fn a_list_with_headings_of_its_own_keeps_them() {
        let mut list = some();
        list.heads = vec![(0, "one".into()), (2, "two".into()), (4, "three".into())];
        let of = |text: &str| {
            let (rows, heads) = rows(&list, &Wish { style: Style { group: Group::Kind, ..Style::default() }, query: &Query::read(text, 100), hidden: false, today: 100, offset_ms: 0, tag: &|_, _| None });
            rows.iter().map(|r| if *r >= HEADINGS { heads[(r - HEADINGS) as usize].clone() } else { r.to_string() }).collect::<Vec<_>>()
        };
        assert_eq!((of(""), of("type:pictures")), (["one", "0", "1", "two", "2", "3", "three", "4", "5"].map(String::from).to_vec(), ["one", "1", "three", "4"].map(String::from).to_vec()));
    }

    #[test]
    fn a_folder_is_searched_by_more_than_names() {
        let list = some();
        let of = |text: &str| {
            let tag = |i: usize, _: &Entry| (i == 2).then_some(Tag::Blue);
            let (rows, _) = rows(&list, &Wish { style: Style::default(), query: &Query::read(text, 100), hidden: false, today: 100, offset_ms: 0, tag: &tag });
            rows.iter().map(|r| list.name(&list.entries[*r as usize])).collect::<Vec<_>>()
        };
        assert_eq!((of("size:>100mb"), of("type:pictures b"), of("tag:blue"), of("date:yesterday")), (vec!["2 b.png", "b.jpg"], vec!["2 b.png", "b.jpg"], vec!["a.pdf"], vec!["a.pdf"]));
        assert_eq!((of("ärger"), of("tag:red").len(), of("type:folders")), (vec!["Ärger.txt"], 0, vec!["Work"]));
    }

    #[test]
    fn each_folder_keeps_its_own_until_all_are_to_be_alike() {
        let dir = TestDir::new("views");
        let file = dir.0.join("views.json");
        let (grid, size) = (Style { grid: true, ..Style::default() }, Style { sort: Sort { by: By::Size, down: true }, ..Style::default() });
        let photos = key(Path::new(r"D:\Photos"));
        keep_in(&file, &[Chosen::For(photos.clone(), grid)]).unwrap();
        // Another window knows nothing of that.
        keep_in(&file, &[Chosen::For(key(Path::new(r"C:\ছবি")), size)]).unwrap();
        let all: Styles = crate::kept::load(&file).unwrap();
        assert_eq!((all.of(&key(Path::new(r"d:\PHOTOS"))), all.of(r"c:\ছবি"), all.of("c:\\"), all.usual()), (Some(grid), Some(size), None, Style::default()));
        keep_in(&file, &[Chosen::All(size)]).unwrap();
        let all: Styles = crate::kept::load(&file).unwrap();
        assert_eq!((all.of(&photos), all.usual()), (None, size));
        let mut many = Styles::default();
        (0..MOST + 5).for_each(|i| many.take(&Chosen::For(i.to_string(), grid)));
        assert!(many.of("4").is_none() && many.of("5").is_some());
    }

    #[test]
    fn pictures_get_larger_and_smaller_and_become_a_list_in_the_end() {
        let list = Style::default();
        assert_eq!(list.zoomed(false), list);
        let mut all = vec![list];
        for _ in 0..6 {
            all.push(all[all.len() - 1].zoomed(true));
        }
        assert_eq!(all.iter().map(|s| (s.grid, s.size)).collect::<Vec<_>>(), [(false, 0), (true, -1), (true, 0), (true, 1), (true, 2), (true, 2), (true, 2)]);
        assert!(all[1..5].windows(2).all(|w| w[0].tile().0 < w[1].tile().0 && w[0].tile().1 < w[1].tile().1));
        let back = (0..4).fold(all[4], |s, _| s.zoomed(false));
        assert_eq!(back, list);
        // One kept by a version that knew no sizes.
        let old: Style = serde_json::from_str(r#"{"grid":true}"#).unwrap();
        assert_eq!((old.size, old.tile()), (0, (TILE_W, TILE_H)));
    }
}
