// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Draws the pages for PixelR's film: with the app's own code, larger than in a
//! window, and with made-up programs and files only.
//!
//!     PIXELR_FILM=<folder> cargo test film_ -- --ignored --test-threads 1
//!
//! In that folder `icons` holds made-up icons (`<name>-WxH.raw`, with `icons.txt`
//! saying which key each is for); `wanted.txt` says which are missing.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::draw::Icons;
use super::draw::tests::made_up;
use super::past::tests::month;
use super::view::{Hit, Key, Page, Role, View};
use crate::config::{ACCENT, Rgba, Theme};
use crate::files::archive::Progress;
use crate::files::away::Pace;
use crate::files::draw::{Drive, FileHit, Sending, Shortcut, Step};
use crate::files::folder::Listing;
use crate::files::view::{Cmd, Files, Place};
use crate::lang::{self, LANGS, Lang};
use crate::render::image::{Pixels, upload_to};
use crate::ui::controls::{self, faint, ink};
use crate::ui::painter::shot;

const SIZE: (f32, f32) = (1040.0, 640.0);
const SCALE: f32 = 2.5;
const DAY: i64 = 864_000_000_000;
const NOW: i64 = 134_428_320_000_000_000;

struct Studio {
    out: PathBuf,
    icons: Vec<(String, Pixels)>,
    wanted: std::cell::RefCell<BTreeSet<String>>,
}

impl Studio {
    fn new() -> Studio {
        let out = PathBuf::from(std::env::var_os("PIXELR_FILM").expect("PIXELR_FILM names the folder"));
        let list = std::fs::read_to_string(out.join("icons.txt")).unwrap_or_default();
        let icons = list.lines().filter_map(|l| {
            let (key, file) = l.split_once('\t')?;
            let (w, h) = file.trim_end_matches(".raw").rsplit_once('-')?.1.split_once('x')?;
            Some((key.to_string(), Pixels { w: w.parse().ok()?, h: h.parse().ok()?, bgra: std::fs::read(out.join("icons").join(file)).ok()? }))
        });
        Studio { icons: icons.collect(), out, wanted: Default::default() }
    }

    fn draw(&self, name: &str, v: &View) {
        controls::set_light(false);
        let theme = Theme { text: ink(), subtext: faint(0x9E), accent: controls::window_accent(ACCENT) };
        let ready = |d: &windows::Win32::Graphics::Direct2D::ID2D1Device| {
            let icons = Icons::default();
            self.icons.iter().for_each(|(key, px)| icons.insert(key.clone(), upload_to(d, px).ok()));
            icons
        };
        shot::take_at(&self.out, name, v.size, SCALE, &theme, Rgba(0x20, 0x20, 0x20, 0xFF), ready, |p, icons| {
            v.draw(p, icons, &mut Vec::new());
            self.wanted.borrow_mut().extend(icons.take_wanted());
        });
    }
}

impl Drop for Studio {
    fn drop(&mut self) {
        let all: Vec<String> = self.wanted.borrow().iter().cloned().collect();
        let _ = std::fs::write(self.out.join("wanted.txt"), all.join("\n"));
    }
}

fn tasks() -> View {
    let mut v = made_up(SIZE);
    if let Some(r) = &mut v.reading {
        r.apps[3].name = "Notes".into();
        r.apps[3].path = Some(r"C:\Apps\Notes.exe".into());
        let services = &mut r.apps[6];
        services.procs.iter_mut().for_each(|p| p.mem = 9 * MB);
        services.mem = services.procs.iter().map(|p| p.mem).sum();
        // The desktop is there: the button offers to run something.
        let desktop = &mut r.apps[7];
        desktop.name = "Windows Explorer".into();
        desktop.path = Some(r"C:\Windows\explorer.exe".into());
        desktop.protected = true;
    }
    v
}

fn place(name: &str, glyph: char, drive: Option<(&str, u64, u64)>) -> Shortcut {
    Shortcut { name: name.into(), path: format!(r"C:\{name}").into(), glyph, drive: drive.map(|(label, free, all)| Drive { label: label.into(), system: "NTFS".into(), free: free << 30, all: all << 30 }), pinned: false }
}

fn explorer() -> View {
    let mut v = made_up(SIZE);
    v.role = Role::Files;
    v.click(Hit::Page(Page::Files));
    v.shortcuts = [("Desktop", '\u{E8FC}'), ("Downloads", '\u{E896}'), ("Documents", '\u{E8A5}'), ("Pictures", '\u{E91B}'), ("Videos", '\u{E8B2}'), ("Music", '\u{E8D6}')]
        .map(|(n, g)| place(n, g, None))
        .into_iter()
        .chain([place("C:", '\u{EDA2}', Some(("Windows", 183, 476))), place("D:", '\u{EDA2}', Some(("Films", 402, 930)))])
        .collect();
    v
}

/// (path, bytes, days ago)
fn found(all: &[(&str, u64, i64)]) -> Listing {
    let mut l = Listing::default();
    all.iter().for_each(|(p, size, ago)| l.push_whole(Path::new(p), *size, NOW - ago * DAY, 0, if *size == 0 { FOLDER } else { 0 }));
    l
}

const MB: u64 = 1 << 20;
const FOLDER: u32 = 0x10;

/// What a search for "holiday" comes across, best first.
const HOLIDAY: [(&str, u64, i64); 14] = [
    (r"D:\Films\Holiday.mkv", 4_900 * MB, 20), (r"C:\Pictures\Holiday", 0, 12), (r"C:\Documents\Holiday plan.docx", 2 * MB, 3), (r"C:\Documents\Holiday budget.xlsx", MB, 4),
    (r"D:\Music\Holiday songs", 0, 90), (r"C:\Pictures\Holiday\Beach at sunset.jpg", 6 * MB, 12), (r"C:\Downloads\Holiday tickets.pdf", 3 * MB, 6), (r"D:\Backup\Holiday 2024.zip", 2_100 * MB, 700),
    (r"C:\Downloads\Home insurance.pdf", MB, 40), (r"D:\Films\Homework film.mp4", 640 * MB, 210), (r"C:\Documents\House rent.xlsx", MB, 60), (r"C:\Documents\Hotel list.txt", 9_000, 33),
    (r"C:\Pictures\Hills.jpg", 4 * MB, 80), (r"D:\Music\Harbour lights.flac", 38 * MB, 300),
];

#[test]
#[ignore = "draws the pages of the film"]
fn film_the_task_manager() {
    let s = Studio::new();
    let mut v = tasks();
    s.draw("processes", &v);
    v.click(Hit::Row(super::list::Pick::App(v.apps()[0].key.clone())));
    s.draw("chosen", &v);
    v.click(Hit::Row(super::list::Pick::App(v.apps()[0].key.clone())));
    v.key(Key::Escape);
    v.click(Hit::Page(Page::Performance));
    s.draw("performance", &v);
    v.click(Hit::Page(Page::History));
    v.past = month();
    v.background = true;
    s.draw("history", &v);
    v.click(Hit::Page(Page::InUse));
    let path = PathBuf::from(r"D:\Work\Report.docx");
    v.pages.ask(path.clone());
    let apps = v.apps().to_vec();
    v.pages.set_holders(&path, [(5200, vec![path.clone()]), (7000, vec![path.clone()])].into(), super::holding::Looked::All, &apps);
    v.click(Hit::TableRow("5200".into()));
    s.draw("in-use", &v);
}

#[test]
#[ignore = "draws the pages of the film"]
fn film_the_languages() {
    let s = Studio::new();
    for t in &LANGS {
        let mut v = tasks();
        v.click(Hit::Row(super::list::Pick::App(v.apps()[0].key.clone())));
        lang::set(t.lang);
        s.draw(&format!("lang-{}", t.lang as usize), &v);
    }
    lang::set(Lang::English);
    std::fs::write(s.out.join("langs.txt"), LANGS.iter().map(|t| t.name).collect::<Vec<_>>().join("\n")).unwrap();
}

#[test]
#[ignore = "draws the pages of the film"]
fn film_the_files() {
    let s = Studio::new();
    let mut v = explorer();
    s.draw("home", &v);
    // Typed letter by letter, over all drives.
    v.click(Hit::Shortcut(r"C:\Documents".into()));
    let word = "holiday";
    v.searching = true;
    for n in 0..=word.len() {
        if n > 0 {
            v.insert(&word[n - 1..n]);
            if n == 1 {
                v.click(Hit::File(FileHit::Everywhere(true)));
                v.searching = true;
            }
            let typed = v.search.text.clone();
            let hits: Vec<_> = HOLIDAY.iter().filter(|h| h.0.rsplit('\\').next().is_some_and(|f| f.to_lowercase().contains(&word[..n])) || (n > 4 && h.0.to_lowercase().contains(&word[..n]))).copied().collect();
            v.files.set_found(typed, found(&hits), None);
        } else {
            let (id, at) = (v.files.tab().id, v.files.tab().place.clone());
            let mut l = Listing::default();
            for (name, size, dir) in [("Holiday", 0, true), ("Invoices", 0, true), ("Work", 0, true), ("Holiday budget.xlsx", MB, false), ("Holiday plan.docx", 2 * MB, false), ("Hotel list.txt", 9_000, false), ("House rent.xlsx", MB, false), ("Recipes.pdf", 5 * MB, false)] {
                l.push(name, size, NOW, if dir { 0x10 } else { 0 });
            }
            v.files.read(id, &at, Ok(l));
        }
        s.draw(&format!("search-{n}"), &v);
    }
}

fn map() -> Listing {
    let mut l = Listing::scattered(true);
    let mut add = |path: &str, mb: u64, dir: bool, above: u32| {
        l.push_whole(Path::new(path), mb * MB, 0, 0, if dir { 0x10 } else { 0 });
        l.above.push(above);
        l.entries.len() as u32 - 1
    };
    let root = add(r"D:\", 90_000, true, u32::MAX);
    let films = add(r"D:\Films", 42_000, true, root);
    let photos = add(r"D:\Photos", 18_000, true, root);
    let trip = add(r"D:\Photos\Trip", 9_000, true, photos);
    let games = add(r"D:\Games", 20_000, true, root);
    for (name, mb) in [("Night drive.mkv", 14_000), ("The long way home.mkv", 9_800), ("Harbour.mkv", 7_300), ("Two winters.mkv", 4_100), ("Paper moon.mkv", 2_900), ("Short film.mp4", 1_900)] {
        add(&format!(r"D:\Films\{name}"), mb, false, films);
    }
    (0..60).for_each(|i| drop(add(&format!(r"D:\Photos\Trip\IMG_{i:04}.jpg"), 260 - i * 3, false, trip)));
    (0..12).for_each(|i| drop(add(&format!(r"D:\Photos\Song {i}.flac"), 700 - i * 40, false, photos)));
    for (name, mb) in [("engine.dll", 1_200), ("data.pak", 9_000), ("setup.exe", 4_000), ("extra.zip", 3_000), ("guide.pdf", 1_500)] {
        add(&format!(r"D:\Games\{name}"), mb, false, games);
    }
    add(r"D:\backup.7z", 6_000, false, root);
    add(r"D:\old disk.iso", 2_500, false, root);
    l
}

#[test]
#[ignore = "draws the pages of the film"]
fn film_the_room_and_the_archives() {
    let s = Studio::new();
    let mut v = explorer();
    v.files = Files::new(r"D:\".into());
    v.file_cmd(Cmd::Map);
    let id = v.files.tab().id;
    v.looked(id, &Place::Map(r"D:\".into()), Ok(map()));
    s.draw("map", &v);
    v.files.go(Place::Same(r"D:\".into()));
    let mut same = Listing::scattered(false);
    for (words, mb, all) in [
        ("2 times the same, 6.8 GB each", 7_000, &[r"D:\Films\Harbour.mkv", r"D:\Old\Harbour copy.mkv"][..]),
        ("3 times the same, 240 MB each", 240, &[r"D:\Photos\Trip\Panorama.jpg", r"D:\Photos\Panorama (1).jpg", r"D:\Desktop\best one.jpg"]),
        ("2 times the same, 88 MB each", 88, &[r"D:\Music\Summer.flac", r"D:\Downloads\Summer (2).flac"]),
    ] {
        same.heads.push((same.entries.len() as u32, words.into()));
        all.iter().for_each(|p| same.push_whole(Path::new(p), mb * MB, NOW, 0, 0));
    }
    v.looked(id, &Place::Same(r"D:\".into()), Ok(same));
    s.draw("twice-0", &v);
    v.click(Hit::File(FileHit::Cmd(Cmd::PickDoubles)));
    s.draw("twice-1", &v);
    let mut v = explorer();
    let at = Place::Inside { archive: r"C:\Downloads\Holiday.zip".into(), folder: String::new() };
    v.files.go(at.clone());
    let id = v.files.tab().id;
    let mut l = Listing::default();
    for (name, mb, dir) in [("Pictures", 0, true), ("Songs", 0, true), ("Beach at sunset.jpg", 6, false), ("Holiday.mkv", 4_900, false), ("Map.pdf", 3, false), ("Plan.docx", 2, false), ("Tickets.pdf", 1, false)] {
        l.push(name, mb * MB, NOW, if dir { 0x10 } else { 0 });
    }
    v.files.read(id, &at, Ok(l));
    v.click(Hit::File(FileHit::Row(3)));
    s.draw("archive", &v);
}

#[test]
#[ignore = "draws the pages of the film"]
fn film_the_sending() {
    const CODE: &str = "7K2M-9QXD-4TRB-HW3E";
    let s = Studio::new();
    let mut v = explorer();
    v.click(Hit::Shortcut(r"C:\Videos".into()));
    let (id, at) = (v.files.tab().id, v.files.tab().place.clone());
    let mut l = Listing::default();
    for (name, mb) in [("Birthday.mp4", 2_300), ("Holiday.mkv", 4_900), ("Wedding.mp4", 3_100)] {
        l.push(name, mb * MB, NOW, 0);
    }
    v.files.read(id, &at, Ok(l.clone()));
    v.click(Hit::File(FileHit::Row(1)));
    s.draw("send-list", &v);
    let now = Instant::now();
    let total = 4_900 * MB;
    let sheet = |v: &mut View, step: Step, part: f64| {
        let done = (total as f64 * part) as u64;
        let mut pace = Pace::default();
        pace.see(now, done.saturating_sub(23 * MB));
        pace.see(now + Duration::from_secs(2), done.max(23 * MB));
        v.sending = Some(Sending { code: CODE.into(), files: 1, progress: Arc::new(Progress { done: done.into(), total: total.into(), ..Progress::default() }), step, pace, hidden: false, again: false, since: now });
    };
    sheet(&mut v, Step::Waits, 0.0);
    s.draw("send-waits", &v);
    for i in 0..=20 {
        sheet(&mut v, if i == 20 { Step::Arrived } else { Step::Goes { straight: true } }, f64::from(i) / 20.0);
        s.draw(&format!("send-{i}"), &v);
    }
    // The other laptop, somewhere else.
    let mut v = explorer();
    v.files.downloads = Some(r"C:\Downloads".into());
    v.file_cmd(Cmd::GetAway);
    for i in 0..=CODE.len() {
        if i > 0 {
            v.insert(&CODE[i - 1..i]);
        }
        s.draw(&format!("get-{i}"), &v);
    }
    v.files.ask = None;
    v.click(Hit::Shortcut(r"C:\Downloads".into()));
    let (id, at) = (v.files.tab().id, v.files.tab().place.clone());
    v.files.downloads = None;
    let mut l = Listing::default();
    l.push("Recipes.pdf", 5 * MB, NOW - 3 * DAY, 0);
    v.files.read(id, &at, Ok(l.clone()));
    s.draw("got-0", &v);
    l.push("Holiday.mkv", total, NOW, 0);
    v.files.read(id, &at, Ok(l));
    v.click(Hit::File(FileHit::Row(0)));
    s.draw("got-1", &v);
}
