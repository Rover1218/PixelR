// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Draws the window: the sidebar, and the page of processes. The other pages
//! are in files of their own.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use super::calc::{AppRow, ProcId};
use super::ending::Step;
use crate::setup::Stage;
use super::leaks::Leak;
use super::list::{Column, Line, Pick, pick_of, Sum};
use super::view::{BAR_H, Hit, LIST_TOP, MenuItem, Metric, Page, Role, View, line_h};
use super::words;
use crate::config::Rgba;
use crate::files::pick_draw;
use crate::files::draw::{Around, SendHit, Shortcut, draw_shortcuts};
use crate::files::view::Place;
use crate::lang::named;
use crate::layout::RectF;
use crate::ui::charts::sheet;
use crate::ui::field::Field;
use crate::ui::controls::{self, Look, Pointer, R_CONTROL, WHITE, button, card, chosen_bar, faint, hairline, ink, is_light, line_fill, nav_item, scrollbar, segments, segments_w};
use crate::ui::motion::{self, Moved};
use crate::ui::painter::{Align, Painter, TextStyle};

pub type Hits = Vec<(RectF, Hit)>;

/// Before the path of a file whose picture is wanted, not its icon.
pub const PICTURE: &str = "picture|";

/// The same for one that is drawn large.
pub const LARGE: &str = "picture|+";
/// The key of the picture in the preview.
pub const PEEK: &str = "peek|";

/// Programs' icons by path. One is only asked for when it is about to show.
#[derive(Default)]
pub struct Icons {
    /// None: asked for, or it has none.
    known: RefCell<HashMap<String, Option<ID2D1Bitmap1>>>,
    wanted: RefCell<Vec<String>>,
    /// The pictures of files, oldest first; and the large ones.
    pictures: RefCell<VecDeque<String>>,
    large: RefCell<VecDeque<String>>,
}

impl Icons {
    pub fn get(&self, path: &str) -> Option<ID2D1Bitmap1> {
        if let Some(icon) = self.known.borrow().get(path) {
            return icon.clone();
        }
        self.insert(path.to_string(), None);
        self.wanted.borrow_mut().push(path.to_string());
        None
    }

    /// One that is there; it isn't asked for.
    pub fn get_ready(&self, key: &str) -> Option<ID2D1Bitmap1> {
        self.known.borrow().get(key).cloned().flatten()
    }

    pub fn insert(&self, path: String, icon: Option<ID2D1Bitmap1>) {
        /// Pictures are large: only so many are kept. What shows is asked for again.
        const PICTURES: usize = 300;
        const LARGE_ONES: usize = 130;
        let mut known = self.known.borrow_mut();
        if path.starts_with(PICTURE) && icon.is_some() {
            let (order, most) = if path.starts_with(LARGE) { (&self.large, LARGE_ONES) } else { (&self.pictures, PICTURES) };
            let mut order = order.borrow_mut();
            order.push_back(path.clone());
            if order.len() > most
                && let Some(old) = order.pop_front()
            {
                known.remove(&old);
            }
        }
        known.insert(path, icon);
    }

    /// Those that were missed since the last call.
    pub fn take_wanted(&self) -> Vec<String> {
        self.wanted.take()
    }

    /// What these files look like may be something else now: it is asked for again.
    pub fn forget_pictures(&self, files: &[std::path::PathBuf]) {
        let mut known = self.known.borrow_mut();
        for f in files {
            [PICTURE, LARGE].iter().for_each(|k| drop(known.remove(&format!("{k}{}", f.display()))));
        }
    }

    /// Only these of that kind stay.
    pub fn keep_only(&self, kind: &str, keys: &[String]) {
        self.known.borrow_mut().retain(|k, _| !k.starts_with(kind) || keys.contains(k));
    }

    /// They belong to a graphics device that is gone.
    pub fn forget(&self) {
        self.known.borrow_mut().clear();
    }
}

const GLYPH_APP: char = '\u{ECAA}';
const GLYPH_FIND: char = '\u{E721}';
const GLYPH_CLOSE: char = '\u{E711}';
const GLYPH_OPEN: char = '\u{E70D}';
const GLYPH_CLOSED: char = '\u{E76C}';
const GLYPH_UP: char = '\u{E70E}';

const NAV: [(Page, char, &str); 9] = [
    (Page::Processes, '\u{E9D9}', "Processes"),
    (Page::Performance, '\u{E9D2}', "Performance"),
    (Page::History, '\u{E81C}', "History"),
    (Page::Connections, '\u{E968}', "Connections"),
    (Page::InUse, '\u{E72E}', "In use"),
    (Page::Startup, '\u{E7E8}', "Startup"),
    (Page::Services, '\u{E912}', "Services"),
    (Page::Tasks, '\u{E787}', "Scheduled"),
    (Page::Disks, '\u{EDA2}', "Disks"),
];
const SETTINGS: (Page, char, &str) = (Page::Settings, '\u{E713}', "Settings");
/// What a page is called in the sidebar.
pub fn name_of(page: Page) -> &'static str {
    NAV.iter().chain([&SETTINGS]).find(|n| n.0 == page).map_or("", |n| n.2)
}

const NAV_H: f32 = 38.0;
const NAV_TOP: f32 = 84.0;
/// Below the sidebar's last line.
const NAV_FOOT: f32 = 8.0;

/// From the icon at the start of a row to its name.
const NAME_X: f32 = 54.0;
/// The switch between programs and the tree.
/// As much a second fills a cell completely.
const MUCH_IO: f64 = 100.0 * 1024.0 * 1024.0;

/// Each reading's own colour: PixelPerch's hues, in steps that people who see
/// colours differently can tell apart, on dark and on light.
pub fn colour(m: Metric) -> Rgba {
    let (dark, light) = match m {
        Metric::Cpu => (Rgba(0x12, 0xA5, 0xAB, 0xFF), Rgba(0x0E, 0x8F, 0x9E, 0xFF)),
        Metric::Memory => (Rgba(0x9A, 0x73, 0xEE, 0xFF), Rgba(0x7A, 0x4F, 0xD6, 0xFF)),
        Metric::Heat => (Rgba(0xE0, 0x3E, 0x52, 0xFF), Rgba(0xC6, 0x23, 0x34, 0xFF)),
        Metric::Disk => (Rgba(0xC9, 0x85, 0x00, 0xFF), Rgba(0xB9, 0x7A, 0x00, 0xFF)),
        Metric::Network => (Rgba(0x39, 0x87, 0xE5, 0xFF), Rgba(0x2A, 0x78, 0xD6, 0xFF)),
        Metric::Gpu => (Rgba(0x1F, 0xA0, 0x55, 0xFF), Rgba(0x11, 0x8A, 0x3E, 0xFF)),
        Metric::Npu => (Rgba(0xD9, 0x4F, 0xA6, 0xFF), Rgba(0xD0, 0x40, 0x7C, 0xFF)),
    };
    if is_light() { light } else { dark }
}

/// How strong a cell's colour is for a part (0..=1) of the whole: small
/// parts already show, as they are the usual ones.
fn heat(part: f64) -> u8 {
    if part < 0.002 { 0 } else { (part.min(1.0).sqrt() * f64::from(0x90)) as u8 }
}

/// Every column there can be, with its words and width.
pub const COLUMNS: [(Column, &str, f32); 7] =
    [(Column::Cpu, "CPU", 78.0), (Column::Memory, "Memory", 96.0), (Column::Io, "Read/write", 104.0), (Column::Gpu, "GPU", 74.0), (Column::Threads, "Threads", 80.0), (Column::Handles, "Handles", 86.0), (Column::Net, "Network", 100.0)];

/// The chosen columns that fit beside the names.
fn columns(w: f32, chosen: &[Column]) -> Vec<(Column, &'static str, f32)> {
    let all = COLUMNS.into_iter().filter(|c| chosen.contains(&c.0));
    let least_name = 250.0;
    let mut left = w - least_name;
    all.take_while(|(.., cw)| {
            left -= cw;
            left >= 0.0
        })
        .collect()
}

/// An app's icon in `r`, or a plain one until it is there.
pub fn app_icon(p: &mut Painter, icons: &Icons, path: Option<&str>, r: RectF) {
    match path.and_then(|k| icons.get(k)) {
        Some(bmp) => p.image(&bmp, r),
        None => p.icon(GLYPH_APP, r, r.h * 0.8, faint(0x90)),
    }
}

impl View {
    pub fn draw(&self, p: &mut Painter, icons: &Icons, hits: &mut Hits) {
        if let Some(slides) = &self.slides {
            return crate::files::slides::draw(slides, p, icons, self.size, &self.ptr, hits);
        }
        if let Some(Stage::Install { update }) = self.welcome {
            return self.draw_install(p, update, hits);
        }
        if let Some(Stage::Leave(leaving)) = self.welcome {
            return self.draw_leave(p, leaving, hits);
        }
        self.draw_sidebar(p, icons, hits);
        // Another page rises a little. In the explorer the folders do so themselves.
        let part = if self.page == Page::Files { 1.0 } else { p.motion().appears(motion::key(("page", self.page as u8)), motion::USUAL) };
        p.moved(Moved::coming(part, (0.0, 12.0)), |p| match self.page {
            Page::Processes => self.draw_processes(p, icons, hits),
            Page::Performance => self.draw_performance(p, hits),
            Page::History => self.draw_past(p, icons, hits),
            Page::Files => self.draw_files(p, icons, hits),
            Page::Settings => self.draw_settings(p, hits),
            Page::About => self.draw_about(p, hits),
            _ => self.draw_table_page(p, icons, hits),
        });
        self.draw_menu(p, hits);
        self.draw_hint(p);
    }

    fn draw_sidebar(&self, p: &mut Painter, icons: &Icons, hits: &mut Hits) {
        let wide = self.is_wide();
        draw_brand(p, wide);
        // At the bottom: the other window, and Settings.
        let last = self.size.1 - NAV_FOOT - NAV_H;
        let end = last - NAV_H - 4.0;
        let row = |y: f32, h: f32| RectF { x: 8.0, y, w: self.sidebar_w() - 16.0, h };
        let mut item = |p: &mut Painter, r: RectF, on: bool, glyph: char, name: &str, hit: Hit| {
            nav_item(p, r, self.ptr.look(r), on, glyph, wide.then_some(name));
            hits.push((r, hit));
        };
        // Where a file is chosen for another program there is nothing else to do.
        let picks = self.files.pick.is_some();
        let end = if picks { self.size.1 - NAV_FOOT } else { end };
        if !picks {
            let (page, glyph, name) = SETTINGS;
            item(p, row(last, NAV_H), matches!(self.page, Page::Settings | Page::About), glyph, name, Hit::Page(page));
        }
        // Somebody should have a look there.
        if self.has_news() && !picks {
            p.circle(self.sidebar_w() - 20.0, last + NAV_H / 2.0, 3.5, p.theme.accent);
        }
        if self.role == Role::Files {
            if !picks {
                item(p, row(end, NAV_H), false, '\u{E9D9}', "Task Manager", Hit::OtherWindow);
            }
            item(p, row(NAV_TOP, NAV_H), self.page == Page::Files && self.files.tab().place == Place::Home, '\u{E80F}', "Home", Hit::Home);
            let top = NAV_TOP + NAV_H + 12.0;
            hairline(p, 16.0, top - 6.0, self.sidebar_w() - 32.0);
            let at = self.files.tab().place.path().filter(|_| self.page == Page::Files);
            let r = RectF { h: (end - top - 8.0).max(0.0), ..row(top, 0.0) };
            // What is searched for again and again stands between the folders and the drives.
            let searches = self.searches.iter().filter(|_| !picks).map(|t| Shortcut { name: t.clone(), path: crate::files::searches::path_of(t), glyph: GLYPH_FIND, drive: None, pinned: false });
            let (drives, folders): (Vec<&Shortcut>, Vec<&Shortcut>) = self.shortcuts.iter().partition(|s| s.drive.is_some());
            let all: Vec<Shortcut> = folders.into_iter().cloned().chain(searches).chain(drives.into_iter().cloned()).collect();
            return hits.extend(draw_shortcuts(&all, at, p, r, (&self.ptr, icons), wide).into_iter().map(|(r, path)| (r, Hit::Shortcut(path))));
        }
        item(p, row(end, NAV_H), false, '\u{E8B7}', "Files", Hit::OtherWindow);
        // In a low window the lines move closer.
        let step = ((end - 2.0 - NAV_TOP) / NAV.len() as f32).min(NAV_H + 2.0);
        for (i, (page, glyph, name)) in NAV.into_iter().enumerate() {
            let on = self.page == page || (page == Page::Processes && self.page == Page::Details);
            item(p, row(NAV_TOP + i as f32 * step, step - 2.0), on, glyph, name, Hit::Page(page));
        }
    }

    fn draw_files(&self, p: &mut Painter, icons: &Icons, hits: &mut Hits) {
        let (here, there, beside) = self.panes();
        let nothing = Field::default();
        let still = Pointer::default();
        if let (Some(other), Some(r)) = (&self.other, there) {
            let around = Around { icons, ptr: if self.files.ask.is_some() || self.file_menu.is_some() { &still } else { &self.ptr }, focused: false, typed: &nothing, address: None, job: None, trouble: None, menu: None, cut: &self.cut, drop: None, two: true, places: &self.shortcuts, syncs: &self.syncs, recent: &self.recent, bin: self.bin, is_kept: self.searches.iter().any(|s| *s == other.typed.trim()) };
            let mut own = Vec::new();
            crate::files::draw::draw(other, p, r, &around, &mut own);
            hits.extend(own.into_iter().map(|(r, h)| (r, Hit::Other(h))));
            // Which of the two the keys are for.
            p.round_rect(RectF { y: 6.0, h: 2.5, ..here }, 1.25, p.theme.accent);
        }
        if let Some(r) = beside {
            let mut own = Vec::new();
            crate::files::draw::draw_peek(p, r, (self.peek.as_ref(), self.peek_from), icons.get_ready(PEEK).as_ref(), self.playing, &self.ptr, &mut own);
            hits.extend(own.into_iter().map(|(r, h)| (r, Hit::Peek(h))));
        }
        // What goes on out of sight is seen below the list.
        let sending = self.sending.as_ref().filter(|s| s.hidden).map(crate::files::draw::Sending::job).or_else(|| self.shared.as_ref().filter(|s| s.hidden).map(crate::files::draw::Shared::job));
        let around = Around { icons, ptr: &self.ptr, focused: self.searching, typed: &self.search, address: self.address.as_ref(), job: self.job.as_ref().or(sending.as_ref()), trouble: self.file_trouble.as_deref(), menu: self.file_menu, cut: &self.cut, drop: self.drop_on, two: self.other.is_some(), places: &self.shortcuts, syncs: &self.syncs, recent: &self.recent, bin: self.bin, is_kept: self.searches.iter().any(|s| *s == self.files.typed.trim()) };
        let mut own = Vec::new();
        crate::files::draw::draw(&self.files, p, here, &around, &mut own);
        hits.extend(own.into_iter().map(|(r, h)| (r, Hit::File(h))));
        if let Some(pick) = &self.files.pick {
            let mut own = Vec::new();
            // Under a question nothing lights up.
            let ptr = if self.files.ask.is_some() || self.file_menu.is_some() { &still } else { &self.ptr };
            if self.files.ask.is_none() {
                let foot = RectF { y: here.h - crate::files::draw::FOOT_H, h: crate::files::draw::FOOT_H, ..here };
                if self.job.is_none() && self.file_trouble.is_none() {
                    pick_draw::draw_way_out(p, foot, ptr, &mut own);
                }
                pick_draw::draw(pick, p, RectF { y: here.h, h: pick_draw::H, w: self.content().w, x: self.content().x }, ptr, &mut own);
            }
            hits.extend(own.into_iter().map(|(r, h)| (r, Hit::Pick(h))));
        }
        let asks = self.files.ask.is_some() || self.file_menu.is_some();
        let from = self.size.1 - self.cut_off_h();
        for (i, n) in self.cut_off_shown().iter().enumerate() {
            use crate::files::draw::{CUT_OFF_GAP, CUT_OFF_H, draw_cut_off};
            let r = RectF { y: from + i as f32 * (CUT_OFF_H + CUT_OFF_GAP), h: CUT_OFF_H, ..self.content() };
            let [go, no] = draw_cut_off(n, p, r, if asks { &still } else { &self.ptr });
            if !asks {
                hits.extend([(go, Hit::GoOn(n.id)), (no, Hit::GiveUp(n.id))]);
            }
        }
        if let Some(s) = self.shared.as_ref().filter(|s| !s.hidden) {
            hits.push((RectF { x: 0.0, y: 0.0, w: self.size.0, h: self.size.1 }, Hit::CloseMenu));
            let middle = (here.x + here.w / 2.0, here.h * 0.4);
            let (came, hide, stop) = controls::pops(p, motion::key("shared"), middle, |p| crate::files::draw::draw_shared(s, p, here, &self.ptr));
            hits.extend(came.map(|r| (r, Hit::ShowCame)));
            hits.extend([(hide, Hit::HideShare), (stop, Hit::StopShare)]);
        }
        if let Some(s) = self.sending.as_ref().filter(|s| !s.hidden) {
            hits.push((RectF { x: 0.0, y: 0.0, w: self.size.0, h: self.size.1 }, Hit::CloseMenu));
            let middle = (here.x + here.w / 2.0, here.h * 0.4);
            let buttons = controls::pops(p, motion::key("sending"), middle, |p| crate::files::draw::draw_sending(s, p, here, &self.ptr));
            hits.extend(buttons.into_iter().map(|(r, hit)| {
                let hit = match hit {
                    SendHit::Copy => Hit::CopyCode,
                    SendHit::Hide => Hit::HideSending,
                    SendHit::Stop => Hit::StopSending,
                    SendHit::Pause(number, on) => Hit::PauseSending(number, on),
                    SendHit::TurnAway(number) => Hit::TurnAway(number),
                };
                (r, hit)
            }));
        }
    }

    /// The box to search in, at the page's upper right; returns its left edge.
    pub fn draw_search(&self, p: &mut Painter, c: RectF, hits: &mut Hits) -> f32 {
        let w = (c.w * 0.42).min(270.0);
        let r = RectF { x: c.right() - w, y: 24.0, w, h: 34.0 };
        let look = self.ptr.look(r);
        p.round_rect(r, R_CONTROL, faint(if self.searching { 0x08 } else if look == Look::Idle { 0x0F } else { 0x16 }));
        p.round_rect_stroke(r, R_CONTROL, 1.0, faint(0x14));
        if self.searching {
            p.round_rect(RectF { x: r.x + 1.0, y: r.bottom() - 2.0, w: r.w - 2.0, h: 2.0 }, 1.0, p.theme.accent);
        }
        p.icon(GLYPH_FIND, RectF { x: r.x + 6.0, w: 24.0, ..r }, 13.0, faint(0xA8));
        self.search.draw(p, RectF { x: r.x + 34.0, w: r.w - 66.0, ..r }, match self.page {
                Page::Processes => "Find an app or a PID",
                Page::History => "Find an app",
                _ => "Find in this list",
            }, self.searching);
        hits.push((r, Hit::Search));
        if !self.search.text.is_empty() {
            let x = RectF { x: r.right() - 30.0, w: 26.0, y: r.y + 4.0, h: 26.0 };
            p.round_rect(x, R_CONTROL, line_fill(false, self.ptr.look(x)));
            p.icon(GLYPH_CLOSE, x, 10.0, faint(0xC8));
            hits.push((x, Hit::ClearSearch));
        }
        r.x
    }

    fn draw_processes(&self, p: &mut Painter, icons: &Icons, hits: &mut Hits) {
        let c = self.content();
        let from = self.draw_search(p, c, hits);
        let Some(r) = &self.reading else {
            controls::title(p, c, "Processes", "Measuring…");
            return;
        };
        let below = format!("{} · on for {}", words::count(r.apps.iter().map(|a| a.procs.len()).sum(), "process", "processes"), words::duration(r.totals.uptime_s));
        // Without the desktop and the taskbar this is the way to get them back.
        let (label, hit) = if self.explorer_runs() { ("Run new task", Hit::RunTask) } else { ("Start Explorer", Hit::StartExplorer) };
        let run = button(p, &self.ptr, from - 12.0, 41.0, label, false);
        hits.push((run, hit));
        // Pulled onto a window it says whose that is.
        let aim = RectF { x: run.x - 42.0, y: 25.0, w: 34.0, h: 32.0 };
        p.round_rect(aim, R_CONTROL, line_fill(self.aim.is_some(), self.ptr.look(aim)));
        p.icon('\u{F272}', aim, 16.0, if self.aim.is_some() { p.theme.accent } else { ink() });
        hits.push((aim, Hit::Aim));
        controls::title(p, RectF { w: aim.x - c.x - 12.0, ..c }, "Processes", "");
        let hint = self.ptr.look(aim) != Look::Idle;
        let below = match &self.aim {
            Some(name) if name.is_empty() => "Let go over a window to find its process".to_string(),
            Some(name) => format!("This window is of {}", named(name)),
            None if hint => "Pull this onto a window to find its process".to_string(),
            None => below,
        };
        controls::title(p, c, "", &below);
        self.draw_heads(p, c, hits);
        self.draw_list(p, icons, hits);
        if let Some(app) = self.picked.as_ref().and_then(|pick| self.app_of(pick)) {
            self.draw_bar(p, icons, app, hits);
        }
    }

    /// The columns' heads: what all of them together come to, and the name.
    fn draw_heads(&self, p: &mut Painter, c: RectF, hits: &mut Hits) {
        let Some(r) = &self.reading else { return };
        let t = &r.totals;
        let total = |col: Column| match col {
            Column::Name => String::new(),
            Column::Cpu => words::percent(t.cpu.round()),
            Column::Memory => words::percent((t.memory.used as f64 * 100.0 / t.memory.total.max(1) as f64).round() as f32),
            Column::Io => words::rate(r.apps.iter().map(|a| a.io).sum()),
            Column::Gpu => t.gpu.map_or("—".into(), |v| words::percent(v.round())),
            Column::Threads => words::many(t.memory.threads as usize),
            Column::Handles => words::many(t.memory.handles as usize),
            Column::Net => match &self.flow {
                Some(f) => words::rate(f.values().sum()),
                None if self.asks_flow => "…".into(),
                // Pressed, Windows asks for an administrator.
                None => "Show".into(),
            },
        };
        let cols = columns(c.w, &self.columns);
        let name = (Column::Name, "Name", c.w - cols.iter().map(|c| c.2).sum::<f32>());
        let mut x = c.x;
        for (col, label, w) in [name].into_iter().chain(cols) {
            let r = RectF { x, y: LIST_TOP - 56.0, w, h: 52.0 };
            if col == Column::Name {
                // Above it is the switch between apps and tree: only its own line is its button.
                let line = RectF { y: LIST_TOP - 30.0, h: 25.0, ..r };
                p.round_rect(RectF { x: line.x + 1.0, w: line.w - 2.0, ..line }, R_CONTROL, line_fill(false, self.ptr.look(line)));
                let sorted = self.sort.by == col;
                let st = TextStyle { size: 12.0, weight: if sorted { 600 } else { 400 }, color: if sorted { p.theme.accent } else { faint(0xA8) }, ..TextStyle::default() };
                let words = RectF { x: line.x + 6.0, w: line.w - 16.0, ..line };
                p.text(label, words, &st);
                if sorted {
                    p.icon(if self.sort.down { GLYPH_OPEN } else { GLYPH_UP }, RectF { x: words.x + p.text_width(label, &st) + 4.0, w: 12.0, ..words }, 8.0, st.color);
                }
                hits.push((line, Hit::Sort(col)));
                x += w;
                continue;
            }
            head(p, r, self.ptr.look(r), label, &total(col), Align::Right, (self.sort.by == col).then_some(self.sort.down));
            hits.push((r, Hit::Sort(col)));
            x += w;
        }
        // Over the names there is no sum.
        let both = ["Apps", "Tree"];
        let right = c.x + 1.0 + segments_w(p, &both);
        let at = segments(p, &self.ptr, right, LIST_TOP - 47.0, &both, usize::from(self.tree));
        let after = at.last().map_or(c.x, |r| r.right()) + 8.0;
        hits.extend(at.into_iter().zip([false, true]).map(|(r, tree)| (r, Hit::Tree(tree))));
        // Which columns there are.
        let more = RectF { x: after, y: LIST_TOP - 62.0, w: 30.0, h: 30.0 };
        p.round_rect(more, R_CONTROL, line_fill(false, self.ptr.look(more)));
        p.icon('\u{E9E9}', more, 14.0, faint(0xC0));
        hits.push((more, Hit::Columns));
        hairline(p, c.x, LIST_TOP - 2.0, c.w);
    }

    fn draw_list(&self, p: &mut Painter, icons: &Icons, hits: &mut Hits) {
        let area = self.list_rect();
        let lines = self.lines();
        if lines.is_empty() {
            let st = TextStyle { size: 14.0, color: faint(0xA8), align: Align::Center, ..TextStyle::default() };
            p.text(&format!("Nothing is called “{}”", self.search.text.trim()), RectF { h: 80.0, ..area }, &st);
            return;
        }
        hits.push((area, Hit::Blank));
        p.push_clip(area);
        let mut y = area.y - self.scroll;
        for &l in &lines {
            let r = RectF { y, h: line_h(&l), ..area };
            y += r.h;
            if r.bottom() <= area.y || r.y >= area.bottom() {
                continue;
            }
            // Half scrolled out, it can be clicked only where it shows.
            let mut own = Vec::new();
            self.draw_line(p, icons, r, l, &mut own);
            hits.extend(own.into_iter().map(|(r, h)| (r.clipped(area), h)));
        }
        p.pop_clip();
        hits.extend(scrollbar(p, &self.ptr, area, self.scroll, y + self.scroll - area.y).map(|(r, bar)| (r, Hit::Scroll(bar))));
    }

    fn draw_line(&self, p: &mut Painter, icons: &Icons, r: RectF, l: Line, hits: &mut Hits) {
        let apps = self.apps();
        let (app, proc) = match l {
            Line::Section { title, count } => {
                let st = TextStyle { size: 13.0, weight: 600, color: ink(), ..TextStyle::default() };
                let words = RectF { x: r.x + 4.0, y: r.y + 10.0, h: r.h - 12.0, ..r };
                p.text(title, words, &st);
                let after = p.text_width(title, &st) + 10.0;
                p.text(&count.to_string(), RectF { x: words.x + after, w: 60.0, ..words }, &TextStyle { weight: 400, color: faint(0x90), ..st });
                return;
            }
            Line::App(a) => (&apps[a], None),
            Line::Proc(a, i) | Line::Node { app: a, proc: i, .. } => (&apps[a], Some(&apps[a].procs[i])),
        };
        let pick = pick_of(apps, l);
        let on = pick.as_ref().is_some_and(|p| self.is_chosen_row(p));
        let row = RectF { y: r.y + 1.0, h: r.h - 2.0, ..r };
        p.round_rect(row, R_CONTROL, line_fill(on, self.ptr.look(row)));
        if on {
            chosen_bar(p, row);
        }
        if let Some(pick) = pick {
            hits.push((row, Hit::Row(pick)));
        }
        let cols = columns(r.w, &self.columns);
        let name_w = r.w - cols.iter().map(|c| c.2).sum::<f32>();
        match proc {
            Some(proc) if let Line::Node { depth, inside, open, .. } = l => self.draw_node(p, icons, RectF { w: name_w, ..row }, (app, proc.id), (depth, inside, open), hits),
            None => self.draw_name(p, icons, RectF { w: name_w, ..row }, app, hits),
            Some(proc) => {
                let st = TextStyle { size: 12.5, color: faint(0xB8), ..TextStyle::default() };
                let state = if proc.paused { "  ·  Paused" } else if self.leaks.of(proc.id).is_some() { "  ·  May be leaking" } else { "" };
                p.text(&format!("PID {}{state}", proc.id.pid), RectF { x: row.x + NAME_X, w: name_w - NAME_X, ..row }, &st);
            }
        }
        let sum = proc.map_or_else(|| Sum::of_app(app), Sum::of);
        let (cpu, mem, io, gpu) = (sum.cpu, sum.mem, sum.io, sum.gpu);
        let all_mem = self.reading.as_ref().map_or(1, |r| r.totals.memory.total.max(1));
        let mut x = r.x + name_w;
        for (col, _, w) in cols {
            let (value, part, m) = match col {
                Column::Cpu => (words::percent(cpu), f64::from(cpu) / 100.0, Metric::Cpu),
                Column::Memory => (words::size(mem), mem as f64 / all_mem as f64, Metric::Memory),
                // Many of these are no sign that much is done.
                Column::Threads => (words::many(sum.threads as usize), 0.0, Metric::Cpu),
                Column::Handles => (words::many(sum.handles as usize), 0.0, Metric::Cpu),
                Column::Net if self.flow.is_none() => ("–".into(), 0.0, Metric::Network),
                Column::Net => (if sum.net == 0 { "0".into() } else { words::rate(sum.net) }, sum.net as f64 / MUCH_IO, Metric::Network),
                Column::Io => (if io == 0 { "0".into() } else { words::rate(io) }, io as f64 / MUCH_IO, Metric::Disk),
                _ => (words::percent(gpu), f64::from(gpu) / 100.0, Metric::Gpu),
            };
            let cell = RectF { x: x + 1.0, w: w - 2.0, ..row };
            p.round_rect(cell, R_CONTROL, colour(m).at(heat(part)));
            let quiet = part < 0.0005 && !matches!(col, Column::Threads | Column::Handles);
            let st = TextStyle { size: if proc.is_some() { 12.5 } else { 13.0 }, color: if quiet { faint(0x70) } else { ink() }, align: Align::Right, ..TextStyle::default() };
            p.text(&value, RectF { w: cell.w - 9.0, ..cell }, &st);
            x += w;
        }
    }

    /// A process in the tree: further in than the one that started it.
    fn draw_node(&self, p: &mut Painter, icons: &Icons, r: RectF, (app, id): (&AppRow, ProcId), (depth, inside, open): (usize, usize, bool), hits: &mut Hits) {
        const STEP: f32 = 16.0;
        // However deep: the name still has room.
        let r = { let by = (depth as f32 * STEP).min(r.w * 0.5); RectF { x: r.x + by, w: r.w - by, ..r } };
        if inside > 0 {
            let fold = RectF { x: r.x + 4.0, y: r.y + (r.h - 22.0) / 2.0, w: 20.0, h: 22.0 };
            p.round_rect(fold, R_CONTROL, line_fill(false, self.ptr.look(fold)));
            p.icon(if open { GLYPH_OPEN } else { GLYPH_CLOSED }, fold, 9.0, faint(0xA8));
            hits.push((fold, Hit::FoldNode(id)));
        }
        app_icon(p, icons, app.path.as_deref(), RectF { x: r.x + 28.0, y: r.y + (r.h - 16.0) / 2.0, w: 16.0, h: 16.0 });
        let small = TextStyle { size: 12.0, color: faint(0x80), ..TextStyle::default() };
        let more = if inside > 0 && !open { format!("{}  and {inside} more", id.pid) } else { id.pid.to_string() };
        let more_w = p.text_width(&more, &small).ceil() + 2.0;
        let st = TextStyle { size: 13.0, color: ink(), ..TextStyle::default() };
        let w = (p.name_width(&app.name, &st).ceil() + 1.0).min((r.w - NAME_X - more_w - 16.0).max(0.0));
        p.name(&app.name, RectF { x: r.x + NAME_X, w, ..r }, &st);
        p.text(&more, RectF { x: r.x + NAME_X + w + 8.0, w: more_w, ..r }, &small);
    }

    /// An app's arrow (when there is something to open), icon, name, and how
    /// many processes it has.
    fn draw_name(&self, p: &mut Painter, icons: &Icons, r: RectF, app: &AppRow, hits: &mut Hits) {
        if app.procs.len() > 1 {
            let fold = RectF { x: r.x + 4.0, y: r.y + (r.h - 22.0) / 2.0, w: 20.0, h: 22.0 };
            let look = self.ptr.look(fold);
            p.round_rect(fold, R_CONTROL, line_fill(false, look));
            p.icon(if self.open.contains(&app.key) { GLYPH_OPEN } else { GLYPH_CLOSED }, fold, 9.0, faint(0xA8));
            hits.push((fold, Hit::Fold(app.key.clone())));
        }
        app_icon(p, icons, app.path.as_deref(), RectF { x: r.x + 28.0, y: r.y + (r.h - 18.0) / 2.0, w: 18.0, h: 18.0 });
        let st = TextStyle { size: 13.5, color: ink(), ..TextStyle::default() };
        let count = if app.procs.len() > 1 { app.procs.len().to_string() } else { String::new() };
        let small = TextStyle { size: 12.0, color: faint(0x80), ..TextStyle::default() };
        let count_w = p.text_width(&count, &small).ceil() + 2.0;
        let room = r.w - NAME_X - count_w - 16.0;
        let w = (p.name_width(&app.name, &st).ceil() + 1.0).min(room);
        p.name(&app.name, RectF { x: r.x + NAME_X, w, ..r }, &st);
        p.text(&count, RectF { x: r.x + NAME_X + w + 8.0, w: count_w, ..r }, &small);
        let after = r.x + NAME_X + w + 8.0 + if count.is_empty() { 0.0 } else { count_w + 6.0 };
        if app.paused() {
            p.text("Paused", RectF { x: after, w: (r.right() - after).max(0.0), ..r }, &small);
        } else if self.leaks.of_app(app).is_some() {
            p.icon('\u{E7BA}', RectF { x: after, w: 16.0, ..r }, 12.0, colour(Metric::Disk));
        }
    }

    /// The bar about the chosen row: what it is, and ending it step by step.
    fn draw_bar(&self, p: &mut Painter, icons: &Icons, app: &AppRow, hits: &mut Hits) {
        let r = self.bar_rect();
        card(p, r);
        let cy = r.y + BAR_H / 2.0;
        app_icon(p, icons, app.path.as_deref(), RectF { x: r.x + 16.0, y: cy - 14.0, w: 28.0, h: 28.0 });
        let Some(pick) = &self.picked else { return };
        let step = self.ending.as_ref().map(|e| (e.step, named(&e.target.name)));
        let several = self.ending.as_ref().is_some_and(|e| !e.target.also.is_empty());
        let (title, below) = match &step {
            Some((Step::Closing { .. }, _)) if several => ("Ending them…".to_string(), "They may be asking you something in their own windows.".to_string()),
            Some((Step::Staying, _)) if several => ("Some are still running".into(), "Forcing ends them at once. What isn't saved is lost.".into()),
            Some((Step::Refused, _)) if several => ("They can't be ended".into(), "Windows didn't allow it.".into()),
            Some((Step::Closing { .. }, name)) => (format!("Ending {name}…"), "It may be asking you something in its own window.".to_string()),
            Some((Step::Staying, name)) => (format!("{name} is still running"), "Forcing it ends it at once. What isn't saved is lost.".into()),
            Some((Step::Refused, name)) => (format!("{name} can't be ended"), "Windows didn't allow it.".into()),
            None if !self.also.is_empty() => {
                let (all, can) = (self.picks(), self.can_end().len());
                let names = all.iter().filter_map(|p| self.app_of(p)).map(|a| named(&a.name)).collect::<Vec<_>>().join(", ");
                (format!("{} chosen", all.len()), if can < all.len() { format!("{can} of them can be ended · {names}") } else { names })
            }
            None => (self.title_of(pick, app), self.why_not(pick).map(str::to_string).or_else(|| self.leaks.of_app(app).map(Leak::words)).unwrap_or_else(|| self.about_app(app))),
        };
        let buttons: &[(&str, bool, Hit)] = match step.as_ref().map(|s| s.0) {
            Some(Step::Closing { .. }) => &[("Force it", true, Hit::Force)],
            Some(Step::Refused) => &[("OK", false, Hit::Cancel)],
            Some(Step::Staying) => &[("Force it", true, Hit::Force), ("Leave it", false, Hit::Cancel)],
            None if !self.also.is_empty() && self.can_end().is_empty() => &[],
            None if !self.also.is_empty() => &[("End all", true, Hit::End), ("Force", false, Hit::Force)],
            None if self.why_not(pick).is_none() && app.windowed => &[("End task", true, Hit::End), ("Force", false, Hit::Force)],
            None if self.why_not(pick).is_none() => &[(if matches!(pick, Pick::App(_)) { "End task" } else { "End process" }, true, Hit::End)],
            None if self.needs_admin(pick) => &[("Restart PixelR as administrator", false, Hit::Elevate)],
            None => &[],
        };
        let mut right = r.right() - 14.0;
        for (label, danger, hit) in buttons {
            let b = button(p, &self.ptr, right, cy, label, *danger);
            hits.push((b, hit.clone()));
            right = b.x - 8.0;
        }
        let words = RectF { x: r.x + 58.0, w: (right - r.x - 66.0).max(0.0), ..r };
        p.text(&title, RectF { y: cy - 19.0, h: 19.0, ..words }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
        p.text(&below, RectF { y: cy + 1.0, h: 17.0, ..words }, &TextStyle { size: 12.0, color: faint(0xA8), ..TextStyle::default() });
    }

    fn title_of(&self, pick: &Pick, app: &AppRow) -> String {
        let name = named(&app.name);
        match pick {
            Pick::App(_) if app.procs.len() > 1 => format!("{name} · {}", words::count(app.procs.len(), "process", "processes")),
            Pick::App(_) => format!("{name} · PID {}", app.procs.first().map_or(0, |p| p.id.pid)),
            Pick::Proc(_, id) => format!("{name} · PID {}", id.pid),
        }
    }

    fn draw_menu(&self, p: &mut Painter, hits: &mut Hits) {
        const ITEM_H: f32 = 34.0;
        let Some(menu) = &self.menu else { return };
        // A click anywhere else only closes it.
        hits.push((RectF { x: 0.0, y: 0.0, w: self.size.0, h: self.size.1 }, Hit::CloseMenu));
        let (w, h) = (210.0, menu.items.len() as f32 * ITEM_H + 8.0);
        let at = |v: f32, size: f32, room: f32| v.min(room - size - 8.0).max(8.0);
        let r = RectF { x: at(menu.at.0, w, self.size.0), y: at(menu.at.1, h, self.size.1), w, h };
        p.over();
        let about = (menu.at.0.clamp(r.x, r.right()), menu.at.1.clamp(r.y, r.bottom()));
        controls::pops(p, motion::key(("menu", menu.at.0.to_bits(), menu.at.1.to_bits())), about, |p| {
            sheet(p, r, 8.0);
            for (i, (item, label, works)) in menu.items.iter().enumerate() {
                let row = RectF { x: r.x + 4.0, y: r.y + 4.0 + i as f32 * ITEM_H, w: r.w - 8.0, h: ITEM_H };
                if *works {
                    p.round_rect(row, R_CONTROL, line_fill(false, self.ptr.look(row)));
                    hits.push((row, Hit::Menu(*item)));
                } else {
                    hits.push((row, Hit::CloseMenu));
                }
                // What can be there or not has its mark before it.
                let lead = if let MenuItem::Column(c) = item {
                    if self.columns.contains(c) {
                        p.icon('\u{E73E}', RectF { x: row.x + 8.0, w: 16.0, ..row }, 12.0, p.theme.accent);
                    }
                    32.0
                } else {
                    12.0
                };
                // Not all that are chosen may offer it: then it says how many do.
                let few = if let MenuItem::Act(i) = item { self.menu_acts.get(*i).map(Vec::len).filter(|n| self.menu_rows > 1 && *n < self.menu_rows) } else { None };
                let label = few.map_or_else(|| label.to_string(), |n| format!("{} · {n}", crate::lang::tr(label)));
                p.text(&label, RectF { x: row.x + lead, w: row.w - lead - 8.0, ..row }, &TextStyle { size: 13.0, color: faint(if *works { 0xF0 } else { 0x60 }), ..TextStyle::default() });
            }
        });
    }
}

/// A column's head: `total` above its name, and an arrow when it is the one
/// the list is sorted by (`down`: the largest first).
pub fn head(p: &mut Painter, r: RectF, look: Look, label: &str, total: &str, align: Align, down: Option<bool>) {
    p.round_rect(RectF { x: r.x + 1.0, w: r.w - 2.0, ..r }, R_CONTROL, line_fill(false, look));
    let inner = RectF { x: r.x + 6.0, w: r.w - 16.0, ..r };
    p.text(total, RectF { y: r.y + 4.0, h: 24.0, ..inner }, &TextStyle { size: 17.0, weight: 600, color: ink(), align });
    let sorted = down.is_some();
    let st = TextStyle { size: 12.0, weight: if sorted { 600 } else { 400 }, color: if sorted { p.theme.accent } else { faint(0xA8) }, align };
    let line = RectF { y: r.y + 29.0, h: 18.0, ..inner };
    let st = p.fitted(label, line.w - if sorted { 16.0 } else { 0.0 }, &st);
    p.text(label, line, &st);
    if let Some(down) = down {
        let w = p.text_width(label, &st);
        let x = if align == Align::Right { line.right() - w - 15.0 } else { line.x + w + 4.0 };
        p.icon(if down { GLYPH_OPEN } else { GLYPH_UP }, RectF { x, w: 12.0, ..line }, 8.0, st.color);
    }
}

/// The app's own sign, a pulse that ends in PixelPerch's light, and its name.
fn draw_brand(p: &mut Painter, wide: bool) {
    let tile = RectF { x: 14.0, y: 24.0, w: 28.0, h: 28.0 };
    draw_logo(p, tile);
    if wide {
        p.text("PixelR", RectF { x: 52.0, y: tile.y, w: 140.0, h: tile.h }, &TextStyle { size: 15.0, weight: 600, color: ink(), ..TextStyle::default() });
    }
}

pub fn draw_logo(p: &mut Painter, tile: RectF) {
    let k = tile.w / 28.0;
    p.round_rect(tile, 7.0 * k, Rgba(0x6E, 0x63, 0xFA, 0xFF));
    let at = |x: f32, y: f32| Vector2 { x: tile.x + x * tile.w, y: tile.y + y * tile.h };
    p.stroke(&[at(0.16, 0.56), at(0.33, 0.56), at(0.44, 0.27), at(0.57, 0.76), at(0.67, 0.50), at(0.80, 0.50)], 2.2 * k, WHITE);
    let end = at(0.80, 0.50);
    p.circle(end.x, end.y, 2.6 * k, Rgba(0x36, 0xE3, 0xF0, 0xFF));
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::config::Theme;
    use crate::taskmgr::about::Fact;
    use crate::taskmgr::parts::{Power, self, Card, CardNow, DiskNow, Lists, NetNow, Part, Sensors};
    use crate::taskmgr::sampler::{Reading, Totals};
    use crate::taskmgr::sys::{Machine, Memory};
    use crate::files::draw::FileHit;
    use crate::taskmgr::view::Key;
    use crate::taskmgr::view::tests::{app, proc};
    use crate::ui::painter::shot;

    /// Made-up apps: never anybody's real ones.
    pub fn made_up(size: (f32, f32)) -> View {
        let card = |luid, name: &str, own, shared| Card { luid: (luid, 0), name: name.into(), own, shared, vendor: if own == 0 { 0x8086 } else { 0x10DE }, ..Card::default() };
        let pc = Machine { cpu: "Example Processor 9 5900X".into(), cores: 8, logical: 16, mhz: 3700, cards: vec![card(7, "Example UHD Graphics", 0, 8 << 30), card(8, "Example Graphics 4070", 12 << 30, 16 << 30)] };
        let mut v = View::new(pc);
        v.size = size;
        let many = |from: u32, n: u32, cpu: f32, mem: u64| (0..n).map(|i| proc(from + i, cpu / n as f32, mem / u64::from(n) + u64::from(i) * 7)).collect::<Vec<_>>();
        let mut apps = vec![
            app("Browser", true, many(4100, 24, 6.2, 1240)),
            app("Photo editor", true, many(5200, 3, 18.4, 2910)),
            app("Music", true, many(6100, 5, 0.9, 310)),
            app("Notes with quite a long name for a program that does so little", true, many(6500, 1, 0.0, 84)),
            app("File sync", false, many(7000, 2, 0.4, 220)),
            app("Printer helper", false, many(7100, 1, 0.0, 12)),
            AppRow { protected: true, ..app("Host Process for Windows Services", false, many(800, 71, 1.1, 640)) },
            app("Search indexer", false, many(7300, 2, 3.2, 150)),
        ];
        apps[1].gpu = 34.0;
        apps[0].io = 340_000;
        apps[4].io = 48_000_000;
        // Load as a PC really has it: quiet, with bursts that come and go.
        let mut seed = 7u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        let mut burst = 0.0f32;
        let mut cores = [0.0f32; 16];
        for i in 0..60 {
            burst = if noise() > 0.86 { 25.0 + 60.0 * noise() } else { burst * 0.62 };
            for (c, load) in cores.iter_mut().enumerate() {
                *load = (*load * 0.45 + burst * if c < 6 { 0.7 } else { 0.25 } + 14.0 * noise()).min(100.0);
            }
            let gib = |v: f64| (v * 1073741824.0) as u64;
            let spike = |much: f64, often: f32, a: f32, b: f32| if a > often { (much * f64::from(b)) as u64 } else { (much * 0.02 * f64::from(b)) as u64 };
            let totals = Totals {
                warmth: Some(48.0 + burst * 0.4),
                zones: vec![(r"\_TZ.THRM".into(), 48.0 + burst * 0.4)],
                slowed: Some(false),
                power: Some(Power { all: 9.0 + burst * 0.5, cores: Some(5.0 + burst * 0.45) }),
                cpu: cores.iter().sum::<f32>() / 16.0,
                cores: cores.to_vec(),
                memory: Memory { used: gib(14.2 + f64::from(i) * 0.012), total: gib(31.8), cached: gib(9.1), committed: gib(19.0), commit_limit: gib(37.0), processes: 253, threads: 4120, handles: 131_000, paged_pool: gib(1.1), fixed_pool: gib(0.9) },
                read_bps: spike(9.0e7, 0.8, noise(), noise()),
                write_bps: spike(3.0e7, 0.7, noise(), noise()),
                down_bps: spike(1.1e7, 0.55, noise(), noise()),
                up_bps: spike(1.5e6, 0.6, noise(), noise()),
                gpu: Some((burst * 0.5 + 9.0 * noise()).min(100.0)),
                uptime_s: 11_520,
                mhz: Some(3700.0 + 9.0 * burst),
                lists: Some(Lists { modified: gib(0.4), standby: gib(8.7), free: gib(7.9) }),
                compressed: gib(0.6),
                page_files: (gib(0.8), gib(4.8)),
                disks: vec![
                    DiskNow { number: 0, letters: "C:".into(), busy: (burst * 0.8 + 4.0 * noise()).min(100.0), read_bps: spike(9.0e7, 0.8, noise(), noise()), write_bps: spike(3.0e7, 0.7, noise(), noise()), reads: 210.0, writes: 64.0, wait_ms: 0.4, queue: 1 },
                    DiskNow { number: 1, letters: "D: E:".into(), busy: 6.0 * noise(), read_bps: spike(1.0e6, 0.8, noise(), noise()), ..DiskNow::default() },
                ],
                nets: vec![NetNow { luid: 55, name: "Wi-Fi".into(), wifi: true, down_bps: spike(1.1e7, 0.55, noise(), noise()), up_bps: spike(1.5e6, 0.6, noise(), noise()), received: gib(12.4), sent: gib(1.3) }],
                cards: vec![
                    CardNow { part: Part { kind: Metric::Gpu, id: 7 }, busy: 8.0 * noise(), engines: [Some(8.0 * noise()), Some(0.0), None, Some(3.0 * noise()), Some(1.0), None], own: 0, shared: gib(0.9), ..CardNow::default() },
                    CardNow { part: Part { kind: Metric::Gpu, id: 8 }, busy: (burst * 0.5 + 9.0 * noise()).min(100.0), engines: [Some((burst * 0.5 + 9.0 * noise()).min(100.0)), Some(2.0 * noise()), Some(0.0), Some(burst * 0.2), None, Some(0.0)], own: gib(3.2 + f64::from(i) * 0.01), shared: gib(0.3), sensors: Sensors { celsius: Some(51), limit: Some(105), fan_rpm: Some(1180), power: Some(38.0), memory_mhz: Some(7001) } },
                ],
            };
            v.read(Reading { totals, apps: apps.clone() }, 0);
        }
        let fact = |name, value: &str| Fact { name, value: value.into(), wide: false };
        let wide = |name, value: &str| Fact { wide: true, ..fact(name, value) };
        v.about = [
            (parts::CPU, vec![fact("Base speed", "3.70 GHz"), fact("Sockets", "1"), fact("Cores", "8"), fact("Logical processors", "16"), fact("Virtualization", "On"), fact("L1 cache", "512 KB"), fact("L2 cache", "4 MB"), fact("L3 cache", "32 MB")]),
            (parts::MEMORY, vec![fact("Speed", "3200 MT/s"), fact("Slots used", "2 of 4"), fact("Kind", "DDR4"), fact("Form factor", "DIMM"), fact("Modules", "16.0 GB + 16.0 GB"), fact("Hardware keeps", "68 MB")]),
            (Part { kind: Metric::Disk, id: 0 }, vec![wide("Model", "Example SSD 980 1TB"), fact("Capacity", "931.5 GB"), fact("Formatted", "930.8 GB"), fact("Free", "183.0 GB"), fact("Kind", "NVMe SSD"), fact("System disk", "Yes"), fact("Page file", "Yes"), fact("Health", "96% left"), fact("Temperature", "43 °C")]),
            (Part { kind: Metric::Network, id: 55 }, vec![wide("Adapter", "Example Wi-Fi 6 AX200"), fact("Network", "Home"), fact("Kind", "Wi-Fi"), fact("Link speed", "390 Mbps"), fact("Signal", "4 of 5"), fact("Physical address", "00-00-5E-00-53-01"), fact("IPv4", "192.0.2.20"), fact("Gateway", "192.0.2.1"), wide("IPv6", "2001:db8::20"), wide("DNS", "192.0.2.1, 2001:db8::1")]),
            (Part { kind: Metric::Gpu, id: 8 }, vec![wide("Name", "Example Graphics 4070"), fact("Driver", "32.0.16.2147"), fact("Driver from", "28 Nov 2026"), fact("DirectX", "12 (level 12.2)"), fact("Own memory", "12.0 GB"), fact("May borrow", "16.0 GB"), fact("Place", "PCI bus 1, device 0")]),
        ]
        .into();
        v
    }

    /// What the pages say that has no words yet in another language:
    /// PIXELR_WORDS=file cargo test picture_ -- --test-threads 1
    fn note_missed() {
        use crate::lang;
        if let Some(file) = std::env::var_os("PIXELR_WORDS") {
            let known = std::fs::read_to_string(&file).unwrap_or_default();
            let all: std::collections::BTreeSet<String> = known.lines().map(str::to_string).chain(lang::take_missed()).collect();
            std::fs::write(file, all.into_iter().collect::<Vec<_>>().join("\n")).unwrap();
        }
    }

    /// Draws the window as it would be, and gives back what can be clicked.
    pub fn picture(name: &str, v: &View, light: bool) -> Hits {
        drawn(name, v, light, &Icons::default())
    }

    fn draw_with(v: &View, icons: &Icons) {
        drawn("inside", v, false, icons);
    }

    fn drawn(name: &str, v: &View, light: bool, icons: &Icons) -> Hits {
        controls::set_light(light);
        let theme = Theme { text: ink(), subtext: faint(0x9E), accent: controls::window_accent(crate::config::ACCENT) };
        let mut hits = Vec::new();
        let back = if light { Rgba(0xF3, 0xF3, 0xF3, 0xFF) } else { Rgba(0x20, 0x20, 0x20, 0xFF) };
        // "tamil", as it is called in the code.
        let asked = std::env::var("PIXELR_LANG").unwrap_or_default();
        let other = crate::lang::LANGS.iter().map(|t| t.lang).find(|l| format!("{l:?}").to_lowercase() == asked).unwrap_or_default();
        crate::lang::set(other);
        shot::take(name, v.size.0, v.size.1, &theme, back, |p| v.draw(p, icons, &mut hits));
        crate::lang::set(crate::lang::Lang::English);
        note_missed();
        controls::set_light(false);
        hits
    }

    /// The window a moment after something was done, and where it ends.
    fn moments(name: &str, v: &mut View, change: impl FnOnce(&mut View)) {
        controls::set_light(false);
        let theme = Theme { text: ink(), subtext: faint(0x9E), accent: controls::window_accent(crate::config::ACCENT) };
        let (icons, mut change, mut all) = (Icons::default(), Some(change), Vec::<Hits>::new());
        shot::take_moments(name, v.size, &theme, Rgba(0x20, 0x20, 0x20, 0xFF), &[35.0, 75.0, 600.0], |p, i| {
            if i == 1 {
                change.take().expect("once")(v);
            }
            let mut hits = Vec::new();
            v.draw(p, &icons, &mut hits);
            all.push(hits);
        });
        assert!(all[1..].iter().all(|h| *h == all[1]), "{name}: what can be clicked is where it will be");
    }

    #[test]
    fn picture_a_long_list_has_its_scroll_bar() {
        use crate::files::view::tests::listing;
        let mut v = made_up((1040.0, 560.0));
        v.role = Role::Files;
        v.click(Hit::Page(Page::Files));
        v.files = crate::files::view::Files::new(r"C:\Work".into());
        let (id, place) = (v.files.tab().id, v.files.tab().place.clone());
        let names: Vec<String> = (0..300).map(|i| format!("{i:03}.txt")).collect();
        v.files.read(id, &place, Ok(listing(&names.iter().map(String::as_str).collect::<Vec<_>>())));
        controls::set_light(false);
        let theme = Theme { text: ink(), subtext: faint(0x9E), accent: controls::window_accent(crate::config::ACCENT) };
        let (icons, mut hits) = (Icons::default(), Hits::new());
        let green = shot::look("files-long", v.size.0, v.size.1, &theme, Rgba(0x20, 0x20, 0x20, 0xFF), |p| v.draw(p, &icons, &mut hits));
        let track = hits.iter().find(|h| matches!(h.1, Hit::File(FileHit::Scroll(_)))).expect("it can be pulled").0;
        let brightest = |y: f32| (0..28).map(|i| green(track.x + i as f32 * 0.5, y)).max().unwrap();
        assert!(brightest(track.y + 8.0) > 0x38, "the thumb is seen at the top: {:x}", brightest(track.y + 8.0));
        assert!(brightest(track.bottom() - 8.0) <= 0x24, "and nothing at the bottom");
    }

    #[test]
    fn picture_what_is_on_its_way() {
        use crate::files::view::{Cmd, tests::listing};
        let row = |n| Hit::File(FileHit::Row(n));
        let mut v = made_up((1040.0, 560.0));
        v.role = Role::Files;
        v.click(Hit::Page(Page::Files));
        v.files = crate::files::view::Files::new(r"C:\Work".into());
        let (id, place) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &place, Ok(listing(&["Holiday/", "Invoices/", "budget.xlsx", "cat.jpg", "letter.docx", "notes.txt", "plan.pdf", "song.mp3"])));
        moments("moving-menu", &mut v, |v| {
            v.right_click(Some(row(3)), (430.0, 260.0));
        });
        v.key(Key::Escape);
        moments("moving-gone", &mut v, |v| {
            v.files.read(id, &place, Ok(listing(&["Holiday/", "Invoices/", "budget.xlsx", "letter.docx", "notes.txt", "plan.pdf", "song.mp3"])));
        });
        moments("moving-tiles", &mut v, |v| {
            v.click(Hit::File(FileHit::Cmd(Cmd::Grid)));
        });
        moments("moving-larger", &mut v, |v| v.zoom(true));
        v.click(Hit::File(FileHit::Cmd(Cmd::Grid)));
        moments("moving-deeper", &mut v, |v| {
            v.open_file_row(0);
            let place = v.files.tab().place.clone();
            v.files.read(id, &place, Ok(listing(&["Beach/", "boat.jpg", "sunset.jpg"])));
        });
        moments("moving-tab", &mut v, |v| {
            v.click(Hit::File(FileHit::Cmd(Cmd::NewTab)));
        });
        moments("moving-page", &mut v, |v| {
            v.click(Hit::Page(Page::Settings));
        });
        moments("moving-switch", &mut v, |v| v.smooth = true);
    }

    #[test]
    fn picture_processes() {
        let mut v = made_up((1000.0, 700.0));
        v.click(Hit::Row(Pick::App(v.apps()[0].key.clone())));
        v.key(Key::Right);
        v.key(Key::Left);
        picture("processes", &v, false);
        v.click(Hit::End);
        v.asked(1, 0);
        picture("processes-light", &v, true);
        let mut v = made_up((640.0, 480.0));
        v.click(Hit::Row(Pick::App(v.apps()[3].key.clone())));
        v.right_click(Some(Hit::Row(Pick::App(v.apps()[3].key.clone()))), (300.0, 260.0));
        picture("processes-narrow", &v, false);
    }

    /// The box behind a heading went under the switch between apps and tree.
    #[test]
    fn picture_no_heading_lies_under_a_button() {
        for (name, size) in [("heads", (1000.0, 700.0)), ("heads-narrow", (640.0, 480.0)), ("heads-wide", (1700.0, 900.0))] {
            let mut v = made_up(size);
            let hits = picture(name, &v, false);
            let above: Vec<_> = hits.iter().filter(|h| matches!(h.1, Hit::Sort(_) | Hit::Tree(_) | Hit::Columns)).collect();
            assert!(above.len() > 5);
            for (i, a) in above.iter().enumerate() {
                for b in &above[i + 1..] {
                    let apart = a.0.right() <= b.0.x + 0.5 || b.0.right() <= a.0.x + 0.5 || a.0.bottom() <= b.0.y + 0.5 || b.0.bottom() <= a.0.y + 0.5;
                    assert!(apart, "{name}: {:?} {:?} and {:?} {:?}", a.1, a.0, b.1, b.0);
                }
            }
            // As it looks with the mouse on it.
            let on = above.iter().find(|h| h.1 == Hit::Sort(Column::Name)).unwrap().0;
            v.ptr.at = Some((on.x + 30.0, on.y + on.h / 2.0));
            picture(&format!("{name}-on"), &v, false);
        }
    }

    #[test]
    fn picture_several_apps() {
        let mut v = made_up((1000.0, 700.0));
        let keys: Vec<String> = v.apps().iter().map(|a| a.key.clone()).collect();
        v.click(Hit::Row(Pick::App(keys[0].clone())));
        v.mods = (true, false);
        for i in [2, 3] {
            v.click(Hit::Row(Pick::App(keys[i].clone())));
        }
        let hits = picture("processes-several", &v, false);
        assert!(hits.iter().any(|h| h.1 == Hit::End));
    }

    #[test]
    fn picture_columns_and_what_stands_out() {
        use super::super::leaks::Leaks;
        let mut v = made_up((1000.0, 700.0));
        v.columns = vec![Column::Cpu, Column::Memory, Column::Threads, Column::Handles, Column::Net];
        v.hear(Some(v.apps().iter().flat_map(|a| &a.procs).enumerate().filter(|(i, _)| i % 3 == 0).map(|(i, p)| (p.id.pid, (i as u64 + 1) * 90_000)).collect()));
        let r = v.reading.as_mut().unwrap();
        for (i, a) in r.apps.iter_mut().enumerate() {
            a.procs.iter_mut().for_each(|p| (p.threads, p.handles, p.paused) = (12 + i as u32 * 7, 400 + i as u32 * 130, i == 2));
        }
        let mut apps = r.apps.clone();
        v.leaks = (0..20).fold(Leaks::default(), |l, i| {
            apps[1].procs[0].handles = 2_000 + 900 * i;
            l.with(&apps, u64::from(i) * 30_000)
        });
        v.click(Hit::Row(Pick::App(v.apps()[1].key.clone())));
        v.aim = Some("Photo editor".into());
        v.right_click(Some(Hit::Columns), (470.0, 110.0));
        picture("processes-columns", &v, false);
    }

    #[test]
    fn picture_tree() {
        let mut v = made_up((1000.0, 700.0));
        // Each hangs on the one before the last, as far as they were made up.
        let mut before = [0u32; 2];
        for app in &mut v.reading.as_mut().unwrap().apps {
            for p in app.procs.iter_mut().take(3) {
                p.parent = before[0];
                before = [before[1].max(1), p.id.pid];
            }
        }
        v.click(Hit::Tree(true));
        picture("processes-tree", &v, false);
    }

    #[test]
    fn picture_choosing_files() {
        use crate::files::draw::{DRAGGED, draw_dragged};
        use crate::files::view::tests::listing;
        let mut v = made_up((1040.0, 560.0));
        v.role = Role::Files;
        v.click(Hit::Page(Page::Files));
        v.files = crate::files::view::Files::new(r"C:\Work".into());
        let (id, place) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &place, Ok(listing(&["Holiday/", "Invoices/", "budget.xlsx", "cat.jpg", "letter to the bank.docx", "notes.txt", "plan.pdf", "song.mp3"])));
        // From the empty room of a row, over four of them.
        assert!(v.begin_band((900.0, 215.0)));
        v.pull((420.0, 300.0));
        assert_eq!(v.files.tab().picked.len(), 4);
        let hits = picture("files-box", &v, false);
        assert!(hits.iter().any(|h| h.1 == Hit::File(FileHit::TickAll)));
        v.let_go();
        v.click(Hit::File(FileHit::Tick(6)));
        v.click(Hit::File(FileHit::Tick(2)));
        assert_eq!(v.files.tab().picked.len(), 4, "one more, and one less");
        v.drop_on = v.drop_mark(&Hit::File(FileHit::Row(5)));
        picture("files-drop-here", &v, false);
        v.drop_on = hits.iter().find(|h| h.1 == Hit::File(FileHit::Row(0))).map(|h| h.0);
        picture("files-drop-folder", &v, true);
        v.drop_on = None;
        v.click(Hit::File(FileHit::Cmd(crate::files::view::Cmd::Grid)));
        picture("files-box-grid", &v, false);
        v.click(Hit::File(FileHit::TickAll));
        assert!(v.files.all_picked());
        v.click(Hit::File(FileHit::TickAll));
        assert!(v.files.tab().picked.is_empty());
        for (name, n, light) in [("dragged-one", 1, false), ("dragged-many", 12, false), ("dragged-light", 2, true)] {
            controls::set_light(light);
            let theme = Theme { text: ink(), subtext: faint(0x9E), accent: controls::window_accent(crate::config::ACCENT) };
            let back = if light { Rgba(0xF3, 0xF3, 0xF3, 0xFF) } else { Rgba(0x20, 0x20, 0x20, 0xFF) };
            shot::take(name, DRAGGED.0, DRAGGED.1, &theme, back, |p| draw_dragged(p, &Icons::default(), std::path::Path::new(r"C:\Work\letter to the bank.docx"), false, n));
        }
        controls::set_light(false);
    }

    #[test]
    fn picture_finding_and_grouping() {
        use crate::files::styles::Group;
        use crate::files::tags::Tags;
        use crate::files::view::Panel;
        let mut v = made_up((1040.0, 640.0));
        v.role = Role::Files;
        v.click(Hit::Page(Page::Files));
        v.files = crate::files::view::Files::new(r"C:\Work".into());
        let hours = |ago: i64| (super::super::counter::now_ms() - ago * 3_600_000) * 10_000 + 116_444_736_000_000_000;
        let mut list = crate::files::folder::Listing::default();
        for (name, size, ago, dir) in [("Holiday", 0, 1, true), ("Ticket.pdf", 240_000, 2, false), ("Setup.exe", 188_000_000, 27, false), ("Song.mp3", 5_100_000, 28, false), ("Website", 0, 90, true), ("Notes.docx", 31_000, 100, false), ("Film.mkv", 1_900_000_000, 400, false), ("Map.png", 420_000, 5000, false), ("cat.jpg", 2_420_000, 5, false)] {
            list.push(name, size, hours(ago), if dir { 0x10 } else { 0 });
        }
        let (id, at) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &at, Ok(list.clone()));
        let tags: Tags = serde_json::from_str(r#"[{"path":"C:\\Work\\Ticket.pdf","tag":"Red"},{"path":"C:\\Work\\Holiday","tag":"Green"},{"path":"C:\\Work\\Map.png","tag":"Blue"}]"#).unwrap();
        v.set_tags(tags);
        v.click(Hit::File(FileHit::Group(Group::Kind)));
        v.click(Hit::File(FileHit::Panel(Panel::Style)));
        let hits = picture("files-style", &v, false);
        assert!(hits.iter().any(|h| h.1 == Hit::File(FileHit::StyleForAll)));
        assert_eq!(v.chosen_styles().len(), 1);
        v.click(Hit::File(FileHit::Panel(Panel::Style)));
        assert!(v.files.panel.is_none(), "it closes again");
        // The menu has the colours, and the one it has is ringed.
        let row = (0..v.files.rows()).find(|r| v.files.entry(*r).is_some_and(|e| e.0 == "Ticket.pdf")).unwrap();
        v.click(Hit::File(FileHit::Row(row)));
        v.file_menu = Some((420.0, 160.0));
        let hits = picture("files-colours", &v, true);
        use crate::files::{tags::Tag, view::Cmd};
        assert!(hits.iter().any(|h| h.1 == Hit::File(FileHit::Cmd(Cmd::Tag(None)))) && hits.iter().any(|h| h.1 == Hit::File(FileHit::Cmd(Cmd::Tag(Some(Tag::Blue))))), "once more takes it away");
        v.file_menu = None;
        v.files.ask_to_free(r"C:\Work\Large game.zip".into(), false);
        picture("files-free", &v, false);
        v.files.ask = None;
        v.right_click(Some(Hit::File(FileHit::Tab(0))), (300.0, 40.0));
        assert_eq!(v.menu.as_ref().map(|m| m.items.iter().filter(|i| i.2).count()), Some(1), "the last tab can't be closed");
        picture("files-tab-menu", &v, false);
        v.menu = None;
        // The buttons write into the search.
        v.click(Hit::File(FileHit::Panel(Panel::Sieve)));
        v.click(Hit::File(FileHit::Only("size", Some(">1mb"))));
        v.click(Hit::File(FileHit::Only("type", Some("pictures"))));
        assert_eq!((v.search.text.as_str(), v.files.count(), v.files.panel), ("size:>1mb type:pictures ", 1, Some(Panel::Sieve)));
        picture("files-sieve", &v, false);
        v.click(Hit::File(FileHit::Only("type", None)));
        v.click(Hit::File(FileHit::Everywhere(true)));
        v.files.panel = None;
        let mut found = crate::files::folder::Listing::default();
        for (path, size, ago) in [(r"D:\Films\Holiday 2026.mkv", 4_900_000_000u64, 20), (r"C:\Work\Film.mkv", 1_900_000_000, 400), (r"C:\Users\Someone\Downloads\Setup.exe", 188_000_000, 27), (r"C:\Users\Someone\Pictures\Trip\cat.jpg", 2_420_000, 5)] {
            found.push_whole(std::path::Path::new(path), size, hours(ago), 0, 0);
        }
        let typed = v.search.text.clone();
        v.files.set_found(typed, found, None);
        picture("files-found", &v, false);
        v.size = (680.0, 460.0);
        v.click(Hit::File(FileHit::Panel(Panel::Sieve)));
        picture("files-sieve-narrow", &v, true);
    }

    #[test]
    fn picture_what_takes_the_room_and_what_is_there_twice() {
        use crate::files::kinds::Genre;
        use crate::files::view::{Cmd, Place};
        let mut v = made_up((1040.0, 660.0));
        v.role = Role::Files;
        v.click(Hit::Page(Page::Files));
        v.files = crate::files::view::Files::new(r"D:\".into());
        v.file_cmd(Cmd::Map);
        picture("files-map-looking", &v, false);
        let mut l = crate::files::folder::Listing::scattered(true);
        let mut add = |path: &str, mb: u64, dir: bool, above: u32| {
            l.push_whole(std::path::Path::new(path), mb << 20, 0, 0, if dir { 0x10 } else { 0 });
            l.above.push(above);
            l.entries.len() as u32 - 1
        };
        let root = add(r"D:\", 90_000, true, u32::MAX);
        let films = add(r"D:\Films", 42_000, true, root);
        let photos = add(r"D:\Photos", 18_000, true, root);
        let trip = add(r"D:\Photos\Trip", 9_000, true, photos);
        let games = add(r"D:\Games", 20_000, true, root);
        for (i, mb) in [14_000, 9_800, 7_300, 4_100, 2_900, 1_900].into_iter().enumerate() {
            add(&format!(r"D:\Films\Film {i}.mkv"), mb, false, films);
        }
        (0..60).for_each(|i| drop(add(&format!(r"D:\Photos\Trip\IMG_{i:04}.jpg"), 260 - i * 3, false, trip)));
        (0..12).for_each(|i| drop(add(&format!(r"D:\Photos\Song {i}.flac"), 700 - i * 40, false, photos)));
        for (name, mb) in [("engine.dll", 1_200), ("data.pak", 9_000), ("setup.exe", 4_000), ("extra.zip", 3_000), ("guide.pdf", 1_500)] {
            add(&format!(r"D:\Games\{name}"), mb, false, games);
        }
        add(r"D:\backup.7z", 6_000, false, root);
        add(r"D:\old disk.iso", 2_500, false, root);
        let work = add(r"D:\Work", 14_000, true, root);
        let kinds = [Genre::Data, Genre::Document, Genre::Code, Genre::Program, Genre::Picture, Genre::Data, Genre::Other, Genre::Code];
        let inside: Vec<u32> = (0..kinds.len()).map(|i| add(&format!(r"D:\Work\Project {i}"), 2_600 - i as u64 * 260, true, work)).collect();
        l.entries[root as usize].size += 14_000 << 20;
        // Of the folders: what most of that is which is too small to be shown.
        l.kinds = l.entries.iter().map(|e| Genre::of(l.name(e), e.is_dir())).collect();
        inside.iter().zip(kinds).for_each(|(i, k)| l.kinds[*i as usize] = k);
        for (i, k) in [(root, Genre::Other), (films, Genre::Video), (photos, Genre::Picture), (trip, Genre::Picture), (games, Genre::Data), (work, Genre::Document)] {
            l.kinds[i as usize] = k;
        }
        let id = v.files.tab().id;
        v.looked(id, &Place::Map(r"D:\".into()), Ok(l.clone()));
        let row = (0..v.files.rows()).find(|r| v.files.entry(*r).unwrap().0 == "Film 1.mkv").unwrap();
        v.click(Hit::File(FileHit::Row(row)));
        let hits = picture("files-map", &v, false);
        let at = hits.iter().filter(|h| matches!(h.1, Hit::File(FileHit::Row(_)))).count();
        assert!(at > 60, "{at}");
        let r = hits.iter().find(|h| h.1 == Hit::File(FileHit::Row(row))).unwrap().0;
        v.ptr = Pointer { at: Some((r.x + r.w / 2.0, r.y + r.h / 2.0)), down: false };
        v.click(Hit::File(FileHit::Row(row)));
        picture("files-map-light", &v, true);
        assert!(v.files.chosen() == [std::path::PathBuf::from(r"D:\Films\Film 1.mkv")]);
        v.ptr = Pointer::default();
        v.files.go(Place::Same(r"D:\".into()));
        let mut same = crate::files::folder::Listing::scattered(false);
        for (words, mb, all) in [("2 times the same, 6.8 GB each", 7_000, &[r"D:\Films\Film 2.mkv", r"D:\Old\Film 2 copy.mkv"][..]), ("3 times the same, 240 MB each", 240, &[r"D:\Photos\Trip\IMG_0007.jpg", r"D:\Photos\IMG_0007 (1).jpg", r"D:\Desktop\best one.jpg"])] {
            same.heads.push((same.entries.len() as u32, words.into()));
            all.iter().for_each(|p| same.push_whole(std::path::Path::new(p), mb << 20, 0, 0, 0));
        }
        v.looked(id, &Place::Same(r"D:\".into()), Ok(same));
        picture("files-twice-before", &v, false);
        v.click(Hit::File(FileHit::Cmd(Cmd::PickDoubles)));
        assert_eq!(v.files.tab().picked.len(), 3);
        picture("files-twice", &v, true);
    }

    #[test]
    fn picture_servers_and_other_devices() {
        use crate::files::draw::Shared;
        use crate::files::view::{Cmd, Place, tests::listing};
        let mut v = made_up((1040.0, 600.0));
        v.role = Role::Files;
        v.click(Hit::Page(Page::Files));
        v.files = crate::files::view::Files::new(r"C:\Work".into());
        v.files.go(Place::of("ftp://someone@files.example.com/public/photos".into(), ""));
        let (id, at) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &at, Ok(listing(&["2025/", "2026/", "readme.txt", "logo.png"])));
        v.click(Hit::File(FileHit::Row(2)));
        v.file_menu = Some((420.0, 200.0));
        picture("files-server", &v, false);
        v.file_menu = None;
        v.file_cmd(Cmd::Delete);
        picture("files-server-delete", &v, false);
        v.files.ask = None;
        let crate::files::view::Place::Server(spot) = at else { panic!() };
        v.files.ask_who(&spot, true);
        picture("files-sign-in", &v, true);
        v.files.ask = None;
        v.file_cmd(Cmd::Connect);
        picture("files-connect", &v, false);
        v.click(Hit::File(FileHit::Cloud(Some(0))));
        assert_eq!(v.files.ask.as_ref().unwrap().field.text, "Google Drive");
        picture("files-connect-cloud", &v, true);
        v.files.ask = None;
        let url = "http://192.0.2.7:51234/0123456789abcdef0123456789abcdef/";
        let begun = std::time::Instant::now() - std::time::Duration::from_secs(5);
        v.shared = Some(Shared { url: url.into(), code: crate::files::share::code(url), files: 3, news: Vec::new(), way: Default::default(), came: None, hidden: false, again: false, since: begun });
        let hits = picture("files-share", &v, false);
        let find = |hits: &Hits, hit: Hit| hits.iter().any(|h| h.1 == hit);
        assert!(find(&hits, Hit::HideShare) && !find(&hits, Hit::ShowCame), "nothing has come");
        v.shared.as_mut().unwrap().news = vec!["Sent: Holiday.zip".into(), "Came: IMG_0042.jpg".into()];
        v.shared.as_mut().unwrap().came = Some(r"C:\Users\Me\Downloads\IMG_0042.jpg".into());
        let hits = picture("files-share-light", &v, true);
        assert!(hits.last().unwrap().1 == Hit::StopShare && find(&hits, Hit::ShowCame));
        // To take something, and while something goes: it can be put out of sight.
        let way = &v.shared.as_ref().unwrap().way;
        let on = way.as_if_on_its_way("IMG_0043.jpg", 100, 40);
        let s = v.shared.as_mut().unwrap();
        (s.files, s.again) = (0, true);
        picture("files-share-gets", &v, false);
        v.click(Hit::HideShare);
        let hits = picture("files-share-hidden", &v, false);
        assert!(find(&hits, Hit::File(FileHit::StopJob)) && !find(&hits, Hit::StopShare));
        v.click(Hit::File(FileHit::Job));
        assert_eq!((v.shared.as_ref().unwrap().hidden, v.shared.as_ref().unwrap().again), (false, false), "a click on it shows it again");
        drop(on);
        // What came is shown where it is, and the rest goes on.
        v.click(Hit::ShowCame);
        assert!(v.shared.as_ref().unwrap().hidden && v.files.tab().place.folder() == Some(std::path::Path::new(r"C:\Users\Me\Downloads")));
        v.click(Hit::File(FileHit::Job));
        assert_eq!((v.key(crate::taskmgr::view::Key::Escape), v.shared.as_ref().unwrap().hidden), (crate::taskmgr::view::Want::Nothing, true), "Escape doesn't end it");
        assert_eq!((v.click(Hit::File(FileHit::StopJob)), v.shared.is_none()), (crate::taskmgr::view::Want::StopShare, true));
    }

    /// In a narrow window the button that turns the second pane off was gone, and
    /// others ran into that pane.
    #[test]
    fn picture_two_panes_in_a_narrow_window() {
        use crate::files::draw::{FileHit, PeekHit};
        use crate::files::view::{Cmd, tests::listing};
        for w in [640.0, 727.0, 800.0, 960.0, 1200.0, 1600.0] {
            let mut v = made_up((w, 650.0));
            v.role = Role::Files;
            v.click(Hit::Page(Page::Files));
            let (id, at) = (v.files.tab().id, v.files.tab().place.clone());
            v.files.read(id, &at, Ok(listing(&["Film.mp4", "Trip.zip"])));
            v.file_cmd(Cmd::TwoPanes);
            v.click(Hit::File(FileHit::Row(1)));
            let hits = picture(&format!("narrow-{w}"), &v, false);
            let (here, there, _) = v.panes();
            let there = there.unwrap_or_else(|| panic!("{w}: there is a second pane"));
            let buttons = |inside: RectF, of: &dyn Fn(&Hit) -> bool| {
                let all: Vec<RectF> = hits.iter().filter(|h| of(&h.1)).map(|h| h.0).filter(|r| r.y > 88.0 && r.y < 125.0 && r.h < 40.0).collect();
                assert!(all.len() > 1, "{w}: {}", all.len());
                for (i, a) in all.iter().enumerate() {
                    assert!(a.x >= inside.x - 0.5 && a.right() <= inside.right() + 0.5, "{w}: {a:?} in {inside:?}");
                    assert!(all[i + 1..].iter().all(|b| a.right() <= b.x + 0.5 || b.right() <= a.x + 0.5), "{w}: {a:?}");
                }
            };
            buttons(here, &|h| matches!(h, Hit::File(FileHit::Cmd(_) | FileHit::Panel(_))));
            buttons(there, &|h| matches!(h, Hit::Other(FileHit::Cmd(_) | FileHit::Panel(_))));
            assert!(hits.iter().any(|h| h.1 == Hit::File(FileHit::Cmd(Cmd::TwoPanes))), "{w}: the way back");
            assert!([Cmd::Send, Cmd::Get].iter().all(|c| hits.iter().any(|h| h.1 == Hit::File(FileHit::Cmd(*c)))), "{w}");
            // The same for the preview, which has a way out of its own as well.
            v.file_cmd(Cmd::TwoPanes);
            v.file_cmd(Cmd::Preview);
            let hits = picture(&format!("narrow-preview-{w}"), &v, true);
            assert!(hits.iter().any(|h| h.1 == Hit::File(FileHit::Cmd(Cmd::TwoPanes))), "{w}");
            if v.files.preview {
                assert!(hits.iter().any(|h| h.1 == Hit::File(FileHit::Cmd(Cmd::Preview))), "{w}: the way out");
                if hits.iter().any(|h| h.1 == Hit::Peek(PeekHit::Close)) {
                    v.click(Hit::Peek(PeekHit::Close));
                    assert!(!v.files.preview, "{w}");
                }
            }
        }
    }

    /// With an archive chosen there was one more button, and undo was gone for it.
    #[test]
    fn every_button_is_there_in_a_window_of_the_usual_size() {
        use crate::files::draw::FileHit;
        use crate::files::view::{Cmd, Panel, tests::listing};
        for w in [900.0, 960.0, 1000.0, 1040.0, 1080.0, 1400.0] {
            let mut v = made_up((w, 780.0));
            v.role = Role::Files;
            v.click(Hit::Page(Page::Files));
            let _ = v.files.go(crate::files::view::Place::Folder(r"C:\Work".into()));
            let (id, at) = (v.files.tab().id, v.files.tab().place.clone());
            v.files.read(id, &at, Ok(listing(&["Film.mp4", "Trip.zip"])));
            let zip = Cmd::Pack(crate::files::archive::Kind::Zip);
            // An archive is unpacked and not packed once more; and the other way round.
            for (row, has, hasnt) in [(1, Cmd::Unpack, zip), (0, zip, Cmd::Unpack)] {
                v.files.pick(row, false, false);
                let hits = picture(&format!("buttons-{w}-{row}"), &v, false);
                let there = |c: Cmd| hits.iter().any(|h| h.1 == Hit::File(FileHit::Cmd(c)));
                for c in [has, Cmd::NewFolder, Cmd::NewFile, Cmd::Cut, Cmd::Copy, Cmd::Paste, Cmd::Rename, Cmd::Recycle, Cmd::Send, Cmd::Get, Cmd::Undo, Cmd::Sizes, Cmd::Grid, Cmd::Preview, Cmd::TwoPanes] {
                    assert!(there(c), "{w}: {c:?}");
                }
                assert!(!there(hasnt) && hits.iter().any(|h| h.1 == Hit::File(FileHit::Panel(Panel::Style))), "{w}");
                let offers: Vec<Cmd> = crate::files::draw::offers(&v.files, false).into_iter().map(|o| o.0).collect();
                assert_eq!((offers.contains(&zip), offers.contains(&Cmd::Unpack), offers.contains(&Cmd::PackWith)), (row == 0, row == 1, true));
            }
        }
    }

    #[test]
    fn picture_what_send_and_get_offer() {
        use crate::files::draw::FileHit;
        use crate::files::view::{Cmd, Panel, Reach, Want as Asks, tests::listing};
        use crate::taskmgr::view::{Key, Want};
        for w in [1000.0, 660.0] {
            let mut v = made_up((w, 700.0));
            v.role = Role::Files;
            v.click(Hit::Page(Page::Files));
            let _ = v.files.go(crate::files::view::Place::Folder(r"C:\Work".into()));
            let (id, at) = (v.files.tab().id, v.files.tab().place.clone());
            v.files.read(id, &at, Ok(listing(&["Film.mp4", "Trip.zip"])));
            let hit = |cmd: Cmd| Hit::File(FileHit::Cmd(cmd));
            for (button, panel, offers, others) in [(Cmd::Send, Panel::Send, [Cmd::Share, Cmd::SendAway], [Cmd::GetNear, Cmd::GetAway]), (Cmd::Get, Panel::Get, [Cmd::GetNear, Cmd::GetAway], [Cmd::Share, Cmd::SendAway])] {
                assert_eq!((v.click(hit(button)), v.files.panel), (Want::Nothing, Some(panel)));
                let hits = picture(&format!("{}-menu-{w}", if button == Cmd::Send { "send" } else { "get" }), &v, w < 1000.0);
                let places = |cmd: Cmd| hits.iter().filter(|h| h.1 == hit(cmd)).map(|h| h.0).collect::<Vec<RectF>>();
                let from = places(button)[0];
                for cmd in offers {
                    assert!(matches!(places(cmd)[..], [r] if r.x >= 0.0 && r.right() <= w && r.y > from.bottom() && r.bottom() <= 700.0), "{cmd:?}: {:?}", places(cmd));
                }
                assert!(others.iter().all(|c| places(*c).is_empty()), "each has only its own");
                // Its button closes it again, and so does Escape.
                v.click(hit(button));
                assert_eq!(v.files.panel, None);
                v.click(hit(button));
                v.key(Key::Escape);
                assert_eq!(v.files.panel, None);
            }
            // With nothing chosen it is asked what to send; to get something needs nothing.
            let press = |v: &mut View, button: Cmd, cmd: Cmd| {
                v.click(hit(button));
                let want = v.click(hit(cmd));
                assert_eq!(v.files.panel, None, "it closes when something is chosen");
                want
            };
            let here = || Some(std::path::PathBuf::from(r"C:\Work"));
            assert_eq!((press(&mut v, Cmd::Send, Cmd::Share), press(&mut v, Cmd::Send, Cmd::SendAway)), (Want::File(Asks::ChooseToSend(here(), Reach::Near)), Want::File(Asks::ChooseToSend(here(), Reach::Far))));
            assert_eq!(press(&mut v, Cmd::Get, Cmd::GetNear), Want::File(Asks::Share(Vec::new())));
            v.files.pick(0, false, false);
            let film = || vec![std::path::PathBuf::from(r"C:\Work\Film.mp4")];
            assert_eq!((press(&mut v, Cmd::Send, Cmd::Share), press(&mut v, Cmd::Send, Cmd::SendAway)), (Want::File(Asks::Share(film())), Want::File(Asks::SendAway(film()))));
            assert_eq!(press(&mut v, Cmd::Get, Cmd::GetNear), Want::File(Asks::Share(Vec::new())), "what is chosen has nothing to do with it");
            assert_eq!(press(&mut v, Cmd::Get, Cmd::GetAway), Want::Nothing);
            assert!(matches!(v.files.ask.as_ref().map(|a| &a.what), Some(crate::files::view::Asked::Code(dir)) if dir == std::path::Path::new(r"C:\Work")));
        }
    }

    #[test]
    fn picture_sending_to_somebody_far_away() {
        use crate::files::archive::Progress;
        use crate::files::away::{Code, Pace};
        use crate::files::draw::{FileHit, Sending, Step};
        use crate::files::view::{Cmd, Reach, tests::listing};
        use crate::taskmgr::view::{Key, Want};
        use std::time::{Duration, Instant};
        let mut v = made_up((1000.0, 700.0));
        v.role = Role::Files;
        v.click(Hit::Page(Page::Files));
        let (id, at) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &at, Ok(listing(&["Film.mp4", "Trip.zip"])));
        let (progress, now) = (std::sync::Arc::new(Progress { done: (1u64 << 30).into(), total: (5u64 << 30).into(), ..Progress::default() }), Instant::now());
        let mut pace = Pace::default();
        pace.see(now, (1 << 30) - (22 << 20));
        pace.see(now + Duration::from_secs(2), 1 << 30);
        let begin = picture("away-home", &v, false);
        assert_eq!(begin.iter().filter(|h| h.1 == Hit::File(FileHit::Cmd(Cmd::Send))).count(), 1, "once is enough");
        assert_eq!(v.click(Hit::File(FileHit::Cmd(Cmd::SendAway))), Want::File(crate::files::view::Want::ChooseToSend(None, Reach::Far)));
        let mut hits = Vec::new();
        for (name, step, light) in [("away-waits", Step::Waits, false), ("away-goes", Step::Goes { straight: true }, false), ("away-relay", Step::Goes { straight: false }, true), ("away-gone", Step::Gone, false), ("away-there", Step::Arrived, true), ("away-trouble", Step::Trouble("This PC isn't online.".into()), false)] {
            v.sending = Some(Sending { step, pace: pace.clone(), again: name == "away-relay", since: now - Duration::from_secs(5), ..Sending::begins("7K2M-9QXD-4TRB-HW3E".into(), 3, progress.clone()) });
            hits = picture(name, &v, light);
        }
        let find = |hits: &Hits, hit: Hit| hits.iter().any(|h| h.1 == hit);
        assert!(find(&hits, Hit::CopyCode) && find(&hits, Hit::HideSending) && find(&hits, Hit::StopSending));
        assert_eq!(v.click(Hit::CopyCode), Want::Copy("7K2M-9QXD-4TRB-HW3E".into()));
        // Escape doesn't end what may take an hour.
        assert_eq!((v.key(Key::Escape), v.sending.as_ref().unwrap().hidden), (Want::Nothing, true));
        v.sending.as_mut().unwrap().step = Step::Goes { straight: true };
        let hits = picture("away-hidden", &v, false);
        assert!(find(&hits, Hit::File(FileHit::StopJob)) && !find(&hits, Hit::StopSending));
        v.click(Hit::File(FileHit::Job));
        assert!(!v.sending.as_ref().unwrap().hidden, "a click on it shows it again");
        v.click(Hit::HideSending);
        assert_eq!((v.click(Hit::File(FileHit::StopJob)), v.sending.is_none()), (Want::StopSending, true));
        // And the other side: from Home they go where downloads go.
        v.files.downloads = Some(r"C:\Users\Me\Downloads".into());
        v.shortcuts = vec![crate::files::draw::Shortcut { name: "D:".into(), path: r"D:\".into(), glyph: '\u{EDA2}', drive: Some(crate::files::draw::Drive { label: "Films".into(), system: "NTFS".into(), free: 402 << 30, all: 500 << 30, goes: false }), pinned: false }];
        let hits = picture("away-home", &v, false);
        let offers = |c: Cmd| hits.iter().filter(|h| h.1 == Hit::File(FileHit::Cmd(c.clone()))).count();
        assert_eq!((offers(Cmd::GetAway), offers(Cmd::SyncWith), offers(Cmd::Send), offers(Cmd::Get)), (0, 1, 1, 1), "getting something has a button of its own");
        assert_eq!((offers(Cmd::Sizes), offers(Cmd::Grid), offers(Cmd::TwoPanes)), (0, 0, 1), "what does nothing here can't be pressed");
        v.file_cmd(Cmd::GetAway);
        // Another folder for what comes, and that one is meant the next time too.
        let hits = picture("away-code", &v, false);
        assert!(find(&hits, Hit::File(FileHit::ReceiveInto)));
        assert_eq!(v.click(Hit::File(FileHit::ReceiveInto)), Want::File(crate::files::view::Want::ChooseInto(r"C:\Users\Me\Downloads".into())));
        v.insert("7K2M");
        v.files.receive_into(r"D:\From friends".into());
        picture("away-code-elsewhere", &v, false);
        v.click(Hit::File(FileHit::CancelAsk));
        v.file_cmd(Cmd::GetAway);
        v.insert("7K2M 9QXD");
        assert_eq!(v.key(Key::Enter), Want::Nothing);
        picture("away-code-wrong", &v, true);
        v.insert(" 4trb hw3e");
        let Want::File(crate::files::view::Want::GetAway(code, dir)) = v.key(Key::Enter) else { panic!("it is asked for") };
        assert_eq!(dir, std::path::Path::new(r"D:\From friends"));
        assert!(code == Code::read("7K2M-9QXD-4TRB-HW3E").unwrap());
        v.size = (640.0, 440.0);
        v.sending = Some(Sending { step: Step::Goes { straight: false }, pace, ..Sending::begins(code.text(), 1, progress) });
        let hits = picture("away-narrow", &v, false);
        assert!(hits.iter().filter(|h| matches!(h.1, Hit::CopyCode | Hit::HideSending | Hit::StopSending)).all(|h| h.0.x >= 0.0 && h.0.bottom() <= 440.0));
    }

    /// The explorer with a few made-up files.
    fn in_a_folder() -> View {
        let mut v = made_up((1000.0, 700.0));
        v.role = Role::Files;
        v.click(Hit::Page(Page::Files));
        v.files = crate::files::view::Files::new(r"C:\Work".into());
        let (id, place) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &place, Ok(crate::files::view::tests::listing(&["Game/", "Holiday/", "Invoices/", "budget.xlsx", "cat.jpg", "letter to the bank.docx", "notes.txt", "plan.pdf", "song.mp3"])));
        v
    }

    /// Several get it at once: a line and a bar for each.
    #[test]
    fn picture_sending_to_several() {
        use crate::files::archive::Progress;
        use crate::files::away::Seen;
        use crate::taskmgr::view::Want;
        use crate::files::draw::{Sending, Step};
        use std::time::{Duration, Instant};
        const GB: u64 = 1 << 30;
        let mut v = in_a_folder();
        let progress = std::sync::Arc::new(Progress { done: (3 * GB).into(), total: (5 * GB).into(), ..Progress::default() });
        let mut s = Sending { step: Step::Goes { straight: true }, ..Sending::begins("7K2M-9QXD-4TRB-HW3E".into(), 3, progress) };
        let seen = |number: usize, tenths: u64, is_there: bool| Seen { number, done: 5 * GB * tenths / 1000, is_there, has_all: tenths == 1000, ..Seen::default() };
        let now = Instant::now();
        let looks = |s: &mut Sending, all: [Seen; 4], n: usize| {
            for (i, back) in [(0u64, 11 << 20), (2, 0u64)] {
                let some = all[..n].iter().map(|g| Seen { done: g.done - if g.is_there { back / g.number as u64 } else { 0 }, ..g.clone() }).collect();
                s.see(now + Duration::from_secs(i), some);
            }
        };
        looks(&mut s, [seen(1, 720, true), seen(2, 360, true), seen(3, 1000, false), seen(4, 110, false)], 4);
        v.sending = Some(s.clone());
        let hits = picture("away-four", &v, false);
        let has = |hits: &Hits, h: Hit| hits.iter().any(|x| x.1 == h);
        assert!([Hit::CopyCode, Hit::HideSending, Hit::StopSending, Hit::PauseSending(None, true)].into_iter().all(|h| has(&hits, h)));
        // Each has its own two; whoever has everything needs none.
        assert!([1, 2, 4].into_iter().all(|n| has(&hits, Hit::PauseSending(Some(n), true)) && has(&hits, Hit::TurnAway(n))) && !has(&hits, Hit::TurnAway(3)));
        assert_eq!((v.click(Hit::PauseSending(Some(2), true)), v.click(Hit::TurnAway(2))), (Want::PauseSending(Some(2), true), Want::TurnAway(2)));
        // One rests as it was wanted here, another one as it was wanted there.
        let mut rests = s.clone();
        (rests.each[0].seen.paused, rests.each[1].seen.rests) = (true, true);
        v.sending = Some(rests.clone());
        assert_eq!(v.sending.as_ref().unwrap().in_short().1, "Paused", "nobody is left who gets anything");
        let hits = picture("away-four-rests", &v, false);
        assert!(has(&hits, Hit::PauseSending(Some(1), false)));
        rests.progress.paused.store(true, std::sync::atomic::Ordering::Relaxed);
        rests.each.truncate(1);
        v.sending = Some(rests.clone());
        let hits = picture("away-paused", &v, true);
        assert!(has(&hits, Hit::PauseSending(None, false)));
        // Out of sight it can be paused below the list, as what comes can.
        v.click(Hit::HideSending);
        v.sending.as_mut().unwrap().since -= Duration::from_secs(9);
        let hits = picture("away-paused-below", &v, false);
        assert!(has(&hits, Hit::File(FileHit::PauseJob)));
        assert_eq!(v.click(Hit::File(FileHit::PauseJob)), Want::PauseSending(None, false));
        s.progress.paused.store(false, std::sync::atomic::Ordering::Relaxed);
        // Whoever gets something has both buttons below the list.
        v.sending = None;
        for (name, title, paused) in [("away-gets", "3 files · 8.2 MB/s · 4 min left", false), ("away-gets-paused", "3 files · Paused", true), ("away-gets-held", "3 files · Paused by them", false)] {
            let progress = Progress { done: (3 * GB).into(), total: (5 * GB).into(), paused: paused.into(), ..Progress::default() };
            v.job = Some(crate::files::draw::Job { title: title.into(), progress: std::sync::Arc::new(progress), copies: false, pauses: true, since: Instant::now() - Duration::from_secs(9) });
            let hits = picture(name, &v, false);
            assert!(has(&hits, Hit::File(FileHit::PauseJob)) && has(&hits, Hit::File(FileHit::StopJob)));
            assert_eq!(v.click(Hit::File(FileHit::PauseJob)), Want::PauseJob);
        }
        v.job = None;
        s.each.clear();
        looks(&mut s, [seen(1, 720, true), seen(2, 360, true), seen(3, 1000, false), seen(4, 110, false)], 3);
        v.sending = Some(s.clone());
        picture("away-three", &v, true);
        // One has it all, and another one has just begun.
        s.each.clear();
        looks(&mut s, [seen(1, 1000, false), seen(2, 10, true), seen(3, 0, false), seen(4, 0, false)], 2);
        v.sending = Some(s.clone());
        picture("away-two", &v, false);
        v.size = (640.0, 440.0);
        (s.each, s.goes_on) = (Vec::new(), true);
        looks(&mut s, [seen(1, 720, true), seen(2, 360, true), seen(3, 1000, false), seen(4, 110, false)], 4);
        v.sending = Some(s);
        let hits = picture("away-four-narrow", &v, false);
        assert!(hits.iter().filter(|h| matches!(h.1, Hit::CopyCode | Hit::HideSending | Hit::StopSending)).all(|h| h.0.x >= 0.0 && h.0.bottom() <= 440.0));
    }

    #[test]
    fn with_several_the_lines_go_to_those_who_are_at_it() {
        use crate::files::away::Seen;
        use crate::files::draw::{Sending, Step};
        let seen = |number: usize, is_there: bool, has_all: bool| Seen { number, done: 1, is_there, has_all, ..Seen::default() };
        let mut s = Sending { step: Step::Goes { straight: true }, ..Sending::begins(String::new(), 1, std::sync::Arc::default()) };
        let lines = |s: &Sending, room: usize| s.lines_of_each(room).iter().map(|e| e.seen.number).collect::<Vec<_>>();
        s.see(std::time::Instant::now(), vec![seen(1, true, false)]);
        assert!(lines(&s, 4).is_empty(), "one alone is shown as ever");
        // It was paused by itself, and then the others went: its button stays.
        let paused = Seen { paused: true, ..seen(1, true, false) };
        s.see(std::time::Instant::now(), vec![paused.clone()]);
        assert_eq!((lines(&s, 4), s.in_short().1.as_str()), (vec![1], "Paused"));
        // When all of them are, the large button is for that.
        s.progress.paused.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(lines(&s, 4).is_empty());
        s.progress.paused.store(false, std::sync::atomic::Ordering::Relaxed);
        s.see(std::time::Instant::now(), vec![Seen { rests: true, ..seen(1, true, false) }]);
        assert_eq!((lines(&s, 4).len(), s.in_short().1.as_str()), (0, "Paused by them"));
        s.see(std::time::Instant::now(), vec![seen(1, false, true), seen(2, true, false), seen(3, false, false), seen(4, true, false), seen(5, false, true), seen(6, true, false)]);
        assert_eq!((lines(&s, 4), lines(&s, 2), lines(&s, 5)), (vec![2, 3, 4, 6], vec![4, 6], vec![2, 3, 4, 5, 6]));
    }

    #[test]
    fn picture_the_small_things() {
        use crate::files::draw::{Drive, Shortcut};
        use crate::files::menu::Part;
        use crate::files::view::{Ask, Asked, Cmd, tests::listing};
        let mut v = made_up((1100.0, 760.0));
        v.role = Role::Files;
        v.click(Hit::Page(Page::Files));
        let place = |name: &str, glyph| Shortcut { name: name.into(), path: format!(r"C:\Users\Me\{name}").into(), glyph, drive: None, pinned: false };
        let drive = |name: &str, label: &str, free: u64, all: u64, goes| Shortcut { name: name.into(), path: format!(r"{name}\").into(), glyph: '\u{EDA2}', drive: Some(Drive { label: label.into(), system: "NTFS".into(), free: free << 30, all: all << 30, goes }), pinned: false };
        v.shortcuts = vec![place("Desktop", '\u{E8FC}'), place("Downloads", '\u{E896}'), place("Documents", '\u{E8A5}'), place("Pictures", '\u{E91B}'), drive("C:", "Windows", 120, 476, false), drive("E:", "Stick", 9, 29, true)];
        v.searches = vec!["*.pdf date:week".into(), "type:videos".into()];
        v.recent = crate::files::recent::Recent { files: ["letter.docx", "Trip.jpg", "budget.xlsx", "song.mp3"].iter().map(|n| format!(r"C:\Users\Me\Documents\{n}").into()).collect(), folders: vec![r"D:\Films".into(), r"E:\Backup".into()] };
        v.bin = Some((1_288_490_188, 214));
        let there = |hits: &Hits, h: &FileHit| hits.iter().any(|x| x.1 == Hit::File(h.clone()));
        let home = picture("small-home", &v, false);
        assert!(there(&home, &FileHit::Bin) && there(&home, &FileHit::Forget) && there(&home, &FileHit::TakeOut(r"E:\".into())) && !there(&home, &FileHit::TakeOut(r"C:\".into())));
        assert_eq!(home.iter().filter(|h| matches!(h.1, Hit::File(FileHit::Recent(_)))).count(), 4);
        assert!(home.iter().any(|h| h.1 == Hit::Shortcut(crate::files::searches::path_of("type:videos"))));
        v.bin = Some((0, 0));
        assert!(!there(&picture("small-home-light", &v, true), &FileHit::Bin), "there is nothing in it");
        v.files.ask = Some(Ask::of(Asked::EmptyBin { bytes: 1_288_490_188, things: 214 }));
        picture("small-bin", &v, false);
        v.files = crate::files::view::Files::new(r"C:\Users\Me\Pictures".into());
        let (id, at) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &at, Ok(listing(&["Best ones/", "a.jpg", "b.jpg", "c.png", "setup.iso", "main.rs", "new.rs"])));
        let row = |v: &View, name: &str| (0..v.files.rows()).find(|r| v.files.entry(*r).is_some_and(|e| e.0 == name)).unwrap();
        // The whole menu fits, however much can be done; each part stands behind one line.
        v.right_click(Some(Hit::File(FileHit::Row(row(&v, "a.jpg")))), (420.0, 200.0));
        let menu = picture("small-menu", &v, false);
        for part in [Part::To, Part::Pack, Part::Pictures, Part::Send, Part::Tools] {
            assert!(there(&menu, &FileHit::Part(Some(part))), "{part:?}");
        }
        assert!(menu.iter().filter(|h| h.0.x >= 420.0 && matches!(h.1, Hit::File(FileHit::Cmd(_) | FileHit::Part(_)))).all(|h| h.0.h > 24.0));
        v.click(Hit::File(FileHit::Part(Some(Part::Pictures))));
        let part = picture("small-menu-pictures", &v, true);
        assert!(there(&part, &FileHit::Part(None)) && [Cmd::Turn(true), Cmd::Slides, Cmd::OnePdf, Cmd::Wallpaper, Cmd::TextOut, Cmd::Convert].iter().all(|c| there(&part, &FileHit::Cmd(*c))) && !there(&part, &FileHit::Cmd(Cmd::Properties)));
        v.click(Hit::File(FileHit::Part(Some(Part::Tools))));
        picture("small-menu-tools", &v, false);
        v.click(Hit::File(FileHit::Part(Some(Part::To))));
        picture("small-menu-to", &v, false);
        v.click(Hit::File(FileHit::CloseMenu));
        v.right_click(Some(Hit::File(FileHit::Blank)), (420.0, 200.0));
        picture("small-menu-folder", &v, false);
        v.click(Hit::File(FileHit::CloseMenu));
        v.files.pick(row(&v, "a.jpg"), false, false);
        v.file_cmd(Cmd::CopyTo);
        let to = picture("small-to", &v, false);
        assert_eq!(to.iter().filter(|h| matches!(h.1, Hit::File(FileHit::Into(_)))).count(), 5, "not the one that is open");
        v.click(Hit::File(FileHit::CancelAsk));
        v.files.pick(row(&v, "setup.iso"), false, false);
        v.file_cmd(Cmd::Checksum);
        picture("small-sum-reads", &v, true);
        let sum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        v.files.set_sum(std::path::Path::new(r"C:\Users\Me\Pictures\setup.iso"), Ok(sum.into()));
        v.insert(sum);
        picture("small-sum", &v, false);
        v.click(Hit::File(FileHit::CancelAsk));
        // What Git doesn't have yet.
        v.files.pick_nothing();
        v.files.set_git(std::path::Path::new(r"C:\Users\Me\Pictures"), Some([("main.rs".to_string(), crate::files::git::Mark::Changed), ("new.rs".to_string(), crate::files::git::Mark::New)].into()));
        picture("small-git", &v, false);
        // Four sizes, and where they are chosen.
        v.click(Hit::File(FileHit::Size(1)));
        v.click(Hit::File(FileHit::Grid(true)));
        v.click(Hit::File(FileHit::Panel(crate::files::view::Panel::Style)));
        let sizes = picture("small-sizes", &v, false);
        assert_eq!(sizes.iter().filter(|h| matches!(h.1, Hit::File(FileHit::Size(_)))).count(), 4);
        v.click(Hit::File(FileHit::ClosePanel));
        v.search.set("type:videos");
        v.files.search("type:videos");
        assert!(there(&picture("small-search", &v, true), &FileHit::Cmd(Cmd::KeepSearch)));
        v.search.clear();
        v.files.search("");
        v.file_cmd(Cmd::Slides);
        v.ptr.at = Some((550.0, 740.0));
        let slides = picture("small-slides", &v, false);
        assert!(slides.iter().all(|h| matches!(h.1, Hit::Slide(_) | Hit::Blank)), "nothing behind them can be pressed");
    }

    #[test]
    fn picture_what_was_cut_off() {
        use crate::files::unfinished::Note;
        use crate::taskmgr::view::Want;
        let mut v = in_a_folder();
        let before = v.panes().0.h;
        v.cut_off = vec![Note::made_up(true, "Game", 0, 60)];
        let hits = picture("cut-off", &v, false);
        assert!(v.panes().0.h < before && hits.iter().any(|h| h.1 == Hit::GoOn(8)) && hits.iter().any(|h| h.1 == Hit::GiveUp(8)));
        v.cut_off = vec![Note::made_up(false, "Game", 0, 60), Note::made_up(true, "Photos of the trip", 2, 7), Note::made_up(false, "Letters", 1, 99)];
        picture("cut-off-three", &v, true);
        v.other = None;
        v.size = (640.0, 440.0);
        let hits = picture("cut-off-narrow", &v, false);
        let own: Vec<_> = hits.iter().filter(|h| matches!(h.1, Hit::GoOn(_) | Hit::GiveUp(_))).collect();
        assert!(own.len() == 2 && own.iter().all(|h| h.0.x > 200.0 && h.0.bottom() <= 440.0), "in a low window only one");
        assert_eq!(v.click(Hit::GoOn(7)), Want::GoOn(7));
        // Under a question nothing else can be pressed.
        v.files.ask_who(&crate::files::server::Spot::read("ftp://pc/").unwrap().0, false);
        assert!(!picture("cut-off-asked", &v, false).iter().any(|h| matches!(h.1, Hit::GoOn(_) | Hit::GiveUp(_))));
        v.files.ask = None;
        assert_eq!((v.click(Hit::GiveUp(7)), v.cut_off.len()), (Want::GiveUp(7), 2));
    }

    #[test]
    fn picture_code_and_a_pdf_in_the_preview() {
        use crate::files::{code, draw::PeekHit, peek::Peek};
        use crate::taskmgr::view::Want;
        use crate::files::view::{Cmd, tests::listing};
        let mut v = made_up((1500.0, 760.0));
        v.role = Role::Files;
        v.click(Hit::Page(Page::Files));
        v.click(Hit::Shortcut(r"C:\Work".into()));
        let (id, at) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &at, Ok(listing(&["Bill.pdf", "main.rs"])));
        v.file_cmd(Cmd::Preview);
        let text = "// Says hello, 3 times.\nuse std::fmt;\n\n/* A person\n   with a name. */\npub struct Person { name: String, age: u8 }\n\nimpl fmt::Display for Person {\n    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {\n        write!(f, \"{} is {}\", self.name, self.age)\n    }\n}\n\nfn main() {\n    let tom = Person { name: \"Tom\".into(), age: 41 };\n    for i in 0..3 {\n        println!(\"{i}: hello {tom} ছবি\"); // here\n    }\n}\n";
        let lines: Vec<String> = text.lines().chain((0..60).flat_map(|_| ["", "fn more() -> u32 { 0xFF }"])).map(String::from).collect();
        let colours = code::paint(&lines, code::language("main.rs").unwrap());
        v.peek = Some(Peek { path: r"C:\Work\main.rs".into(), name: "main.rs".into(), facts: vec!["4.1 KB".into(), "29 Dec 2026 15:30".into()], lines, colours, ..Peek::default() });
        picture("peek-code", &v, false);
        // The wheel moves it only while the pointer is over it.
        assert_eq!((v.wheel_in_preview(-1.0), v.peek_from), (None, 0.0));
        let r = v.panes().2.unwrap();
        v.ptr.at = Some((r.x + 50.0, 300.0));
        assert_eq!(v.wheel_in_preview(-2.0), Some(Want::Nothing));
        let there = v.peek_from;
        picture("peek-code-light", &v, true);
        v.wheel_in_preview(-500.0);
        let end = v.peek_from;
        assert!(there > 0.0 && end > there && end < 139.0 * 15.0, "{there} {end}");
        v.wheel_in_preview(500.0);
        assert_eq!(v.peek_from, 0.0);
        // Pages turn, one with each notch, and stop at the last.
        v.peek = Some(Peek { path: r"C:\Work\Bill.pdf".into(), name: "Bill.pdf".into(), facts: vec!["82 KB".into(), "29 Dec 2026 15:30".into()], pages: Some((0, 3)), ..Peek::default() });
        let hits = picture("peek-pdf", &v, false);
        let turns = |hits: &Hits| hits.iter().filter(|h| matches!(h.1, Hit::Peek(PeekHit::Page { .. }))).count();
        assert_eq!(turns(&hits), 1, "there is none before the first");
        assert_eq!(v.wheel_in_preview(1.0), Some(Want::Nothing));
        assert_eq!(v.click(Hit::Peek(PeekHit::Page { to: 1, next: true })), Want::PeekPage(r"C:\Work\Bill.pdf".into(), 1));
        assert_eq!(turns(&picture("peek-pdf-middle", &v, false)), 2);
        assert_eq!((v.wheel_in_preview(-1.0), v.wheel_in_preview(-1.0)), (Some(Want::PeekPage(r"C:\Work\Bill.pdf".into(), 2)), Some(Want::Nothing)));
    }

    #[test]
    fn picture_a_film_in_the_preview() {
        use crate::files::draw::PeekHit;
        use crate::files::view::{Cmd, tests::listing};
        let mut v = made_up((1040.0, 560.0));
        v.role = Role::Files;
        v.click(Hit::Page(Page::Files));
        v.files = crate::files::view::Files::new(r"D:\Films".into());
        let (id, at) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &at, Ok(listing(&["Holiday.mkv", "Summer.mp3"])));
        v.click(Hit::File(FileHit::Cmd(Cmd::Preview)));
        v.click(Hit::File(FileHit::Row(0)));
        v.peek = Some(crate::files::peek::Peek { path: r"D:\Films\Holiday.mkv".into(), name: "Holiday.mkv".into(), facts: vec!["1.2 GB".into(), "12 Dec 2025 13:30".into()], lines: Vec::new(), plays: true, ..Default::default() });
        assert_eq!(v.click(Hit::Peek(PeekHit::Play)), crate::taskmgr::view::Want::Play);
        picture("files-film", &v, false);
        v.playing = Some(crate::render::play::Playing { at: 187.0, all: 3765.0, on: true, muted: false });
        let hits = picture("files-film-plays", &v, true);
        let line = hits.iter().find_map(|h| match h.1 { Hit::Peek(PeekHit::Seek(r)) => Some(r), _ => None }).unwrap();
        v.ptr = Pointer { at: Some((line.x + line.w / 4.0, line.y + 5.0)), down: true };
        assert!(matches!(v.click(Hit::Peek(PeekHit::Seek(line))), crate::taskmgr::view::Want::Seek(p) if (p - 0.25).abs() < 0.001));
        assert_eq!(v.click(Hit::Peek(PeekHit::Mute)), crate::taskmgr::view::Want::Mute);
    }

    #[test]
    fn picture_files() {
        use crate::files::archive::Progress;
        use crate::files::draw::{Drive, Job, Shortcut};
        use crate::files::view::{Cmd, tests::listing};
        let mut v = made_up((1040.0, 760.0));
        v.role = Role::Files;
        v.click(Hit::Page(Page::Files));
        let place = |name: &str, glyph, drive: Option<(&str, u64, u64)>| Shortcut { name: name.into(), path: format!(r"C:\{name}").into(), glyph, drive: drive.map(|(label, free, all)| Drive { label: label.into(), system: "NTFS".into(), free: free << 30, all: all << 30, goes: false }), pinned: false };
        v.shortcuts = vec![place("Home", '\u{E80F}', None), place("Desktop", '\u{E8FC}', None), place("Downloads", '\u{E896}', None), place("Pictures", '\u{E91B}', None), place("C:", '\u{EDA2}', Some(("Windows", 183, 476))), place("E:", '\u{EDA2}', Some(("Local Disk", 31, 465)))];
        let folders = [("Desktop", '\u{E8FC}'), ("Downloads", '\u{E896}'), ("Documents", '\u{E8A5}'), ("Pictures", '\u{E91B}'), ("Videos", '\u{E8B2}'), ("Music", '\u{E8D6}'), ("Someone", '\u{E77B}')];
        v.shortcuts = folders.map(|(name, glyph)| place(name, glyph, None)).into_iter().chain([place("OneDrive", '\u{E753}', None), place("Phone", '\u{E8EA}', None), place("Network", '\u{E968}', None), place("C:", '\u{EDA2}', Some(("Windows", 183, 476))), place("D:", '\u{EDA2}', Some(("Films", 402, 500))), place("E:", '\u{EDA2}', Some(("Local Disk", 31, 465)))]).collect();
        picture("files-home", &v, false);
        v.size = (640.0, 480.0);
        picture("files-home-narrow", &v, true);
        v.size = (1040.0, 760.0);
        let there = std::path::PathBuf::from(r"C:\Users\Someone\Downloads");
        v.files = crate::files::view::Files::new(there.clone());
        v.files.downloads = Some(there);
        let hours = |ago: i64| (super::super::counter::now_ms() - ago * 3_600_000) * 10_000 + 116_444_736_000_000_000;
        let mut list = crate::files::folder::Listing::default();
        for (name, size, ago, dir) in [("Holiday photos", 0, 1, true), ("Ticket.pdf", 240_000, 2, false), ("Setup.exe", 88_000_000, 27, false), ("Song.mp3", 5_100_000, 28, false), ("Website-main", 0, 90, true), ("Notes.docx", 31_000, 100, false), ("Report 2026.pdf", 1_900_000, 400, false), ("Old project", 0, 3000, true), ("Map.png", 420_000, 5000, false)] {
            list.push(name, size, hours(ago), if dir { 0x10 } else { 0 });
        }
        let (id, at) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &at, Ok(list));
        v.click(Hit::File(FileHit::Row(2)));
        picture("files-downloads", &v, false);
        v.files = crate::files::view::Files::new(r"C:\Users\Someone".into());
        let (id, at) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &at, Ok(listing(&["AppData/", "Desktop/", "Documents/", "Downloads/", "Music/", "Pictures/", "Videos/", "backup.zip"])));
        v.click(Hit::File(FileHit::Cmd(Cmd::Sizes)));
        let gb = |n: &str, tenths: u64| (std::path::Path::new(r"C:\Users\Someone").join(n), crate::files::sizes::Size { bytes: (tenths << 30) / 10, ..Default::default() });
        v.measured(vec![gb("AppData", 412), gb("Desktop", 3), gb("Downloads", 267), gb("Pictures", 88), gb("Videos", 540), gb("Music", 21)], 0);
        picture("files-sizes", &v, false);
        let (id, at) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &at, Ok(listing(&["old notes.txt"])));
        v.click(Hit::File(FileHit::Row(0)));
        v.file_cmd(Cmd::Delete);
        picture("files-delete-light", &v, true);
        v.files = crate::files::view::Files::new(r"C:\Users\Someone\Pictures\Trip".into());
        let (id, at) = (v.files.tab().id, v.files.tab().place.clone());
        v.files.read(id, &at, Ok(listing(&["Best ones/", "Raw/", "IMG_1.jpg", "IMG_2.jpg", "IMG_10.jpg", "Trip.zip", "route.gpx", "notes.txt", "film.mp4", "tickets.pdf"])));
        v.type_address();
        picture("files-address", &v, false);
        v.click(Hit::File(FileHit::Row(7)));
        v.job = Some(Job { since: std::time::Instant::now() - std::time::Duration::from_secs(9), copies: false, pauses: false, title: "Packing Trip.zip".into(), progress: std::sync::Arc::new(Progress { done: 60.into(), total: 100.into(), ..Progress::default() }) });
        picture("files", &v, false);
        v.right_click(Some(Hit::File(FileHit::Row(7))), (420.0, 330.0));
        picture("files-menu-light", &v, true);
        v.job = None;
        v.file_cmd(Cmd::PackWith);
        v.insert("secret");
        picture("files-ask", &v, false);
        v.click(Hit::File(FileHit::CancelAsk));
        v.file_cmd(Cmd::SelectAll);
        v.file_cmd(Cmd::Rename);
        v.choose_all();
        v.insert("Trip ##");
        picture("files-rename", &v, true);
        v.click(Hit::File(FileHit::CancelAsk));
        v.size = (1400.0, 760.0);
        v.file_cmd(Cmd::TwoPanes);
        v.file_cmd(Cmd::Grid);
        v.file_cmd(Cmd::Preview);
        let other = v.other.as_mut().unwrap();
        let (id, at) = (other.tab().id, other.tab().place.clone());
        other.read(id, &at, Ok(listing(&["Backup/", "list.csv", "song.mp3"])));
        v.file_cmd(Cmd::Preview);
        v.file_cmd(Cmd::Grid);
        let mut there = listing(&["Best ones/", "IMG_1.jpg", "IMG_2.jpg", "notes.txt", "old plan.txt", "film.mp4"]);
        there.push("tickets.pdf", 9, 1, 0);
        let other = v.other.as_mut().unwrap();
        other.go(Place::Folder(r"E:\Backup\Trip".into()));
        let (id, at) = (other.tab().id, other.tab().place.clone());
        other.read(id, &at, Ok(there));
        v.file_cmd(Cmd::Compare);
        let (_, pair) = v.compare().unwrap();
        v.compared(&pair, &[("Best ones".into(), false)]);
        v.click(Hit::File(FileHit::Blank));
        picture("files-compare", &v, false);
        v.file_cmd(Cmd::Compare);
        v.compare();
        v.click(Hit::File(FileHit::Row(3)));
        v.file_cmd(Cmd::Convert);
        picture("files-convert", &v, false);
        for (name, file, format) in [("film", "film.mkv", crate::files::convert::Format::Hevc), ("sound", "song.wav", crate::files::convert::Format::Mp3)] {
            v.files.ask = Some(crate::files::view::Ask { into: Some(crate::files::convert::Into { format, size: None }), ..crate::files::view::Ask::new(crate::files::view::Asked::Convert(vec![file.into()]), "") });
            picture(&format!("files-convert-{name}"), &v, false);
        }
        v.click(Hit::File(FileHit::CancelAsk));
        v.file_cmd(Cmd::Preview);
        v.file_cmd(Cmd::Grid);
        v.peek = Some(crate::files::peek::Peek { plays: false, path: "notes.txt".into(), name: "notes.txt".into(), facts: vec!["0.1 MB".into(), "12 Dec 2025 13:30".into()], lines: ["Trip notes", "", "- pack the charger", "- tickets are in tickets.pdf", "    print them"].map(String::from).to_vec(), ..Default::default() });
        picture("files-panes", &v, false);
    }

    #[test]
    fn everything_that_can_be_clicked_is_inside_the_window() {
        for size in [(1000.0, 700.0), (640.0, 480.0), (1900.0, 1000.0)] {
            let mut v = made_up(size);
            for page in NAV.map(|n| n.0) {
                v.click(Hit::Page(page));
                v.wheel(-2.0);
                for (r, h) in picture("inside", &v, false) {
                    assert!(r.x >= 0.0 && r.y >= 0.0 && r.right() <= size.0 + 0.5 && r.bottom() <= size.1 + 0.5, "{h:?} at {r:?} in {size:?}");
                }
            }
        }
    }

    #[test]
    fn a_row_and_its_arrow_can_both_be_clicked() {
        let v = made_up((1000.0, 700.0));
        let hits = picture("inside", &v, false);
        let top = |x: f32, y: f32| hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| h.clone());
        let (fold, key) = hits.iter().find_map(|(r, h)| if let Hit::Fold(k) = h { Some((*r, k.clone())) } else { None }).unwrap();
        assert_eq!(top(fold.x + 5.0, fold.y + 5.0), Some(Hit::Fold(key.clone())));
        assert_eq!(top(fold.right() + 60.0, fold.y + 5.0), Some(Hit::Row(Pick::App(key))));
    }

    #[test]
    fn only_icons_that_show_are_asked_for() {
        let mut v = made_up((1000.0, 400.0));
        let first = v.apps()[0].path.clone().unwrap();
        let icons = Icons::default();
        icons.insert(first.clone(), None);
        draw_with(&v, &icons);
        let asked = icons.take_wanted();
        assert!(!asked.is_empty() && !asked.contains(&first), "never twice: {asked:?}");
        assert!(asked.len() < v.apps().len(), "what is scrolled away can wait");
        draw_with(&v, &icons);
        assert!(icons.take_wanted().is_empty(), "they are on their way");
        v.wheel(-10.0);
        draw_with(&v, &icons);
        assert!(!icons.take_wanted().is_empty(), "the rest, once it shows");
    }

    #[test]
    fn columns_give_way_to_the_names() {
        let n = |w| columns(w, &Column::USUAL).len();
        assert_eq!((n(1000.0), n(560.0), n(440.0), n(200.0)), (4, 3, 2, 0));
    }

    #[test]
    fn a_cell_gets_stronger_with_its_share() {
        assert_eq!((heat(0.0), heat(1.0), heat(5.0)), (0, 0x90, 0x90));
        assert!(heat(0.02) > 0x10 && heat(0.02) < heat(0.2));
    }
}
