// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Draws the explorer: tabs, the way to the folder, what can be done, and
//! the files.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use super::away::{Pace, Seen};
use super::archive::{self, KINDS, Kind, LEVELS, Level, Plan, Progress};
use super::compare::Mark;
use super::eat;
use super::convert::{Format, Into, Subject};
use super::folder::{By, ending};
use super::kinds::Genre;
use super::map;
use super::menu::{self, Line, Part};
use super::ops;
use super::pick::is_out_of_place;
use super::query;
use super::recent::Recent;
use super::share::Way;
use super::styles::Group;
use super::sums;
use super::sync_draw;
use super::unfinished::Note;
use super::syncing::{Act, Shown};
use super::tags::Tag;
use super::peek::Peek;
use super::code::Shade;
use super::view::{Asked, Cmd, Files, Panel, Place, ROW_H, TILE_H};
use crate::layout::RectF;
use crate::render::play::Playing;
use crate::taskmgr::draw::{Icons, LARGE, PICTURE, app_icon};
use crate::taskmgr::words;
use crate::ui::charts::sheet;
use crate::ui::controls::{self, BLACK, BUTTON_H, Bar, Look, Pointer, R_CARD, R_CONTROL, button, card, chosen_bar, faint, hairline, ink, line_fill, is_light, scrollbar, segments, WHITE};
use crate::ui::motion::{self, Moved};
use crate::ui::painter::{Align, Painter, TextStyle};

/// Something in the explorer that can be clicked.
#[derive(Clone, PartialEq, Debug)]
pub enum FileHit {
    Row(usize),
    /// The empty room in a row, from where a box can be drawn. It lies over the
    /// row, and for all else that is what is meant.
    Beside(usize),
    /// The box before a file: chooses it as well, or no longer.
    Tick(usize),
    TickAll,
    /// Beside the rows.
    Blank,
    Crumb(Place),
    Tab(usize),
    Cmd(Cmd),
    Sort(By),
    Everywhere(bool),
    Search,
    /// The way here, beside the names in it.
    Address,
    Answer,
    CancelAsk,
    /// Another folder for what somebody sends.
    ReceiveInto,
    StopJob,
    /// It rests, or goes on.
    PauseJob,
    /// What goes on below the list: shows more of it, where there is more.
    Job,
    CloseMenu,
    Scroll(Bar),
    Kind(Kind),
    Level(Level),
    Split(Option<u64>),
    Format(Format),
    Side(Option<u32>),
    /// What takes the room on this drive.
    Fills(PathBuf),
    /// Something with two folders that are kept the same.
    Sync(String, Act),
    /// The box for the password, or the one for the name.
    Box(bool),
    /// Opens or closes what lies below the search or the buttons.
    Panel(Panel),
    /// Beside what is in it, and beside the panel.
    PanelRoom,
    ClosePanel,
    /// Writes this part into the search, or takes it out.
    Only(&'static str, Option<&'static str>),
    /// Which kind of cloud drive is to be added; none: a server.
    Cloud(Option<usize>),
    Group(Group),
    Grid(bool),
    /// How large the pictures are.
    Size(i8),
    StyleForAll,
    /// Opens a part of the right-click menu; none: back to all of it.
    Part(Option<Part>),
    /// The folder that is asked for: this one.
    Into(PathBuf),
    /// A file that was opened lately, and the folder it is in.
    Recent(PathBuf),
    RecentPlace(PathBuf),
    /// None of them is to be seen any more.
    Forget,
    /// Asks whether the Recycle Bin is to be emptied.
    Bin,
    /// This drive is to be taken out.
    TakeOut(PathBuf),
}

pub type Hits = Vec<(RectF, FileHit)>;

/// Packing, unpacking or copying that goes on.
#[derive(Clone)]
pub struct Job {
    pub title: String,
    pub progress: Arc<Progress>,
    /// Files are copied: closing the window waits for them.
    pub copies: bool,
    /// It can rest for a while, and go on.
    pub pauses: bool,
    pub since: std::time::Instant,
}

impl Job {
    /// It takes long enough to be shown: most are done before one could read it.
    fn is_slow(&self) -> bool {
        self.since.elapsed() > std::time::Duration::from_millis(250)
    }
}

/// What the window knows beside the explorer itself.
pub struct Around<'a> {
    pub icons: &'a Icons,
    pub ptr: &'a Pointer,
    pub focused: bool,
    pub typed: &'a crate::ui::field::Field,
    /// The address, while it is typed into.
    pub address: Option<&'a crate::ui::field::Field>,
    pub job: Option<&'a Job>,
    pub trouble: Option<&'a str>,
    pub menu: Option<(f32, f32)>,
    /// These are waiting to be moved.
    pub cut: &'a [PathBuf],
    /// What a dragged file would be dropped on.
    pub drop: Option<RectF>,
    /// There is another pane beside this one.
    pub two: bool,
    /// The user's folders and the drives.
    pub places: &'a [Shortcut],
    /// The folders that are kept the same.
    pub syncs: &'a [Shown],
    /// What was opened last, and where something was put.
    pub recent: &'a Recent,
    /// How much is in the Recycle Bin, and how many things.
    pub bin: Option<(u64, u64)>,
    /// What is searched for now is kept in the sidebar.
    pub is_kept: bool,
}

const TAB_H: f32 = 32.0;
const BAR_Y: f32 = 54.0;
const CMD_Y: f32 = 96.0;
const HEAD_Y: f32 = 136.0;
pub const LIST_Y: f32 = 164.0;
pub const FOOT_H: f32 = 34.0;
/// The room for the boxes before the files.
const TICK_W: f32 = 26.0;
const TICK: f32 = 16.0;

/// The box before a file.
fn tick(p: &mut Painter, ptr: &Pointer, r: RectF, on: bool) {
    controls::tick(p, r, on, ptr.look(around(r)));
}

/// Where a box can be hit: a little beside it too.
fn around(r: RectF) -> RectF {
    RectF { x: r.x - 6.0, y: r.y - 6.0, w: r.w + 12.0, h: r.h + 12.0 }
}

/// Whether a row shows its box: under the pointer, and on all once there are
/// several, so it can be seen how to add one more.
fn shows_tick(f: &Files, on: bool, look: Look) -> bool {
    on || look != Look::Idle || f.tab().picked.len() > 1
}

/// How many pictures go beside each other.
pub fn in_line(r: RectF, f: &Files) -> usize {
    ((r.w / f.style().tile().0) as usize).max(1)
}

/// Where the rows go.
pub fn list_rect(c: RectF) -> RectF {
    RectF { y: LIST_Y, h: (c.h - LIST_Y - FOOT_H).max(0.0), ..c }
}

/// A place's name: ours for those we named, and a folder's as it is.
fn place_name(p: &mut Painter, place: &Place, title: &str, r: RectF, st: &TextStyle) {
    let ours = *place == Place::Home || place.takes_long() || place.path().is_some_and(|p| p == std::path::Path::new(super::far::NETWORK));
    if ours { p.text(title, r, st) } else { p.name(title, r, st) }
}

/// The same for a line of the sidebar, or a tile of Home.
fn shortcut_name(p: &mut Painter, s: &Shortcut, r: RectF, st: &TextStyle) {
    const OURS: [char; 7] = ['\u{E8FC}', '\u{E896}', '\u{E8A5}', '\u{E91B}', '\u{E8B2}', '\u{E8D6}', '\u{E968}'];
    if OURS.contains(&s.glyph) { p.text(&s.name, r, st) } else { p.name(&s.name, r, st) }
}

fn glyph_button(p: &mut Painter, ptr: &Pointer, r: RectF, glyph: char, works: bool) {
    p.round_rect(r, R_CONTROL, line_fill(false, if works { ptr.look(r) } else { Look::Idle }));
    p.icon(glyph, r, 14.0, if works { ink() } else { faint(0x50) });
}

/// Not a whole drive, and nothing of Windows or of programs.
fn may_sync(dir: &std::path::Path) -> bool {
    dir.parent().is_some() && super::same::may_look(dir)
}

/// The menu for what is chosen.
pub fn offers(f: &Files, two: bool) -> Vec<(Cmd, &'static str)> {
    let mut all = all_offers(f, two);
    all.retain(|o| f.pick.is_none() || !is_out_of_place(o.0));
    all
}

fn all_offers(f: &Files, two: bool) -> Vec<(Cmd, &'static str)> {
    if f.on_server().is_some() {
        let n = f.tab().picked.len();
        let mut all = vec![];
        if n == 0 {
            return vec![(Cmd::NewFolder, "New folder"), (Cmd::Paste, "Paste"), (Cmd::Refresh, "Refresh"), (Cmd::SelectAll, "Select all"), (Cmd::CopyPath, "Copy path")];
        }
        all.push((Cmd::Open, "Open"));
        all.push((Cmd::Copy, "Copy"));
        all.extend(two.then_some((Cmd::CopyOver, "Copy to the other pane")));
        all.extend((n == 1).then_some((Cmd::Rename, "Rename")));
        all.extend([(Cmd::CopyPath, "Copy path"), (Cmd::CopyName, "Copy name"), (Cmd::Delete, "Delete")]);
        return all;
    }
    let chosen = f.chosen();
    let archive = matches!(&chosen[..], [one] if archive::has_files_inside(one));
    let mut all = Vec::new();
    if let Place::Far(_) = f.tab().place {
        let put = f.tab().place.target().is_some();
        if f.tab().picked.is_empty() {
            all.extend(put.then_some([(Cmd::NewFolder, "New folder"), (Cmd::Paste, "Paste")]).into_iter().flatten());
            all.extend([(Cmd::Refresh, "Refresh"), (Cmd::SelectAll, "Select all"), (Cmd::TwoPanes, "Two panes")]);
        } else {
            all.push((Cmd::Open, "Open"));
            if put {
                all.push((Cmd::Copy, "Copy"));
                all.extend(two.then_some((Cmd::CopyOver, "Copy to the other pane")));
                all.push((Cmd::Delete, "Delete"));
            }
            all.extend([(Cmd::Properties, "Properties"), (Cmd::More, "More options…")]);
        }
        return all;
    }
    if let Place::Inside { .. } = f.tab().place {
        let none = f.tab().picked.is_empty();
        all.push((Cmd::Unpack, if none { "Unpack all of it" } else { "Unpack this" }));
        if f.open_zip().is_some() {
            all.push(if none { (Cmd::Paste, "Paste") } else { (Cmd::Recycle, "Delete from the archive") });
            all.push((Cmd::Undo, "Undo"));
        }
    } else if f.tab().place.takes_long() && chosen.is_empty() {
        all.extend([(Cmd::Refresh, "Look again"), (Cmd::Up, "Show the folder")]);
    } else if chosen.is_empty() {
        all.extend((!f.typed.trim().is_empty()).then_some((Cmd::KeepSearch, "Keep this search")));
        all.extend([(Cmd::NewFolder, "New folder"), (Cmd::NewFile, "New file"), (Cmd::Paste, "Paste"), (Cmd::Undo, "Undo")]);
        all.extend(f.can_redo().then_some((Cmd::Redo, "Redo")));
        all.extend([(Cmd::SelectAll, "Select all"), (Cmd::Grid, if f.is_grid() { "As a list" } else { "As pictures" }), (Cmd::Preview, "Preview"), (Cmd::Sizes, if f.sized { "Without folder sizes" } else { "Folder sizes" }), (Cmd::TwoPanes, "Two panes"), (Cmd::Compare, if f.marks.is_some() { "Stop comparing" } else { "Compare two folders" })]);
        all.extend(two.then_some((Cmd::SyncPanes, "Keep these two in sync…")));
        all.push((Cmd::Hidden, if f.hidden { "Hide hidden files" } else { "Show hidden files" }));
        all.extend(f.slides().map(|_| (Cmd::Slides, "Slideshow")));
        if let Some(dir) = f.tab().place.folder() {
            all.extend([(Cmd::Terminal, "Open in Terminal"), (Cmd::Pin, if f.pins.has(dir) { "Take out of the sidebar" } else { "Pin to the sidebar" }), (Cmd::Map, "What takes the room?")]);
            all.extend(super::same::may_look(dir).then_some((Cmd::Doubles, "Find duplicates")));
            all.extend(may_sync(dir).then_some((Cmd::SyncWith, "Keep in sync with…")));
            all.extend([(Cmd::GetNear, "Get files from a phone or PC nearby…"), (Cmd::GetAway, "Get files with a code…")]);
            all.extend([(Cmd::Properties, "Properties"), (Cmd::More, "More options…")]);
        }
    } else {
        all.push((Cmd::Open, "Open"));
        let one = if let [one] = &chosen[..] { Some(one) } else { None };
        // Whatever isn't a folder can go to another program.
        let is_file = one.is_some() && !f.has_folder();
        all.extend(is_file.then_some((Cmd::OpenWith, "Open with…")));
        all.extend(one.filter(|o| is_file && menu::is_program(o)).map(|_| (Cmd::RunAs, "Run as administrator")));
        all.extend(one.filter(|o| is_file && menu::is_disc(o)).map(|_| (Cmd::Mount, "Open as a drive")));
        if archive {
            all.push((Cmd::Unpack, "Unpack here"));
            all.extend(chosen.first().is_some_and(|c| eat::may_try(c)).then_some((Cmd::UnpackFree, "Unpack and free its room…")));
        }
        all.extend([(Cmd::Cut, "Cut"), (Cmd::Copy, "Copy"), (Cmd::CopyTo, "Copy to…"), (Cmd::MoveTo, "Move to…")]);
        if two {
            all.extend([(Cmd::CopyOver, "Copy to the other pane"), (Cmd::MoveOver, "Move to the other pane")]);
        }
        if !f.is_scattered() {
            all.extend([(Cmd::Duplicate, "Make a copy"), (Cmd::Gather, "New folder with these")]);
        }
        all.push((Cmd::Rename, if chosen.len() > 1 { "Rename all…" } else { "Rename" }));
        // A ZIP in a ZIP helps nobody; with a password, or in parts, it may.
        if !matches!(&chosen[..], [one] if archive::is_archive(one)) {
            all.extend([(Cmd::Pack(Kind::Zip), "Pack as ZIP"), (Cmd::Pack(Kind::SevenZ), "Pack as 7z")]);
        }
        all.push((Cmd::PackWith, "Pack…"));
        if !f.has_folder() && chosen.iter().all(|c| menu::is_picture(c)) {
            all.push((Cmd::Slides, "Slideshow"));
            if chosen.iter().all(|c| menu::can_turn(c)) {
                all.extend([(Cmd::Turn(true), "Turn right"), (Cmd::Turn(false), "Turn left")]);
            }
            all.push((Cmd::OnePdf, if chosen.len() > 1 { "Make one PDF of these" } else { "Make a PDF of it" }));
            if one.is_some() {
                all.extend([(Cmd::TextOut, "Copy the text in it"), (Cmd::Wallpaper, "Use as desktop background")]);
            }
        }
        if Subject::of(&chosen).is_some() {
            all.push((Cmd::Convert, "Convert…"));
        }
        if let Some(dir) = f.meant_folder() {
            all.extend([(Cmd::Terminal, "Open in Terminal"), (Cmd::Pin, if f.pins.has(&dir) { "Take out of the sidebar" } else { "Pin to the sidebar" }), (Cmd::Map, "What takes the room?")]);
            all.extend(super::same::may_look(&dir).then_some((Cmd::Doubles, "Find duplicates")));
            all.extend(may_sync(&dir).then_some((Cmd::SyncWith, "Keep in sync with…")));
        }
        all.extend([(Cmd::Share, "Send to a phone or PC nearby…"), (Cmd::SendAway, "Send to someone far away…")]);
        all.extend(one.map(|_| (Cmd::WhoHolds, "What is using it?")));
        all.extend([(Cmd::CopyPath, "Copy path"), (Cmd::CopyName, "Copy name"), (Cmd::MakeLink, "Make a link to it…"), (Cmd::OnDesktop, "Shortcut on the desktop")]);
        all.extend(is_file.then_some((Cmd::Checksum, "Checksum…")));
        all.extend([(Cmd::Invert, "Choose the others"), (Cmd::Recycle, "Delete"), (Cmd::Properties, "Properties"), (Cmd::More, "More options…")]);
    }
    all
}

/// The key under which a file's icon is kept: programs have one of their own,
/// the rest shares one for each kind.
pub fn icon_key(path: Option<PathBuf>, name: &str, is_dir: bool) -> String {
    let end = ending(name).to_lowercase();
    match (is_dir, end.as_str(), path) {
        (true, ..) => "*folder".into(),
        (_, "exe" | "lnk" | "ico" | "url", Some(path)) => path.display().to_string(),
        _ => format!("*.{end}"),
    }
}

/// The columns: name first, then as many as fit. `scattered`: the rows lie in
/// many folders.
fn columns(w: f32, scattered: bool, downloads: bool) -> Vec<(Option<By>, &'static str, f32)> {
    if scattered {
        let rest: &[(Option<By>, &str, f32)] = if w > 640.0 { &[(Some(By::Recent), "Changed", 140.0), (Some(By::Size), "Size", 90.0)] } else if w > 440.0 { &[(Some(By::Size), "Size", 90.0)] } else { &[] };
        let left = w - rest.iter().map(|c| c.2).sum::<f32>();
        return [(Some(By::Best), "Name", left * 0.46), (None, "In", left * 0.54)].into_iter().chain(rest.iter().copied()).collect();
    }
    let mut left = w - 220.0;
    let rest: Vec<_> = [if downloads { (Some(By::Recent), "Added", 140.0) } else { (Some(By::Modified), "Modified", 140.0) }, (Some(By::Size), "Size", 90.0), (Some(By::Kind), "Kind", 100.0)]
        .into_iter()
        .take_while(|c| {
            left -= c.2;
            left >= 0.0
        })
        .collect();
    let name = w - rest.iter().map(|c| c.2).sum::<f32>();
    [(Some(By::Name), "Name", name)].into_iter().chain(rest).collect()
}

pub fn draw(f: &Files, p: &mut Painter, c: RectF, a: &Around, hits: &mut Hits) {
    draw_tabs(f, p, c, a, hits);
    draw_way(f, p, c, a, hits);
    draw_commands(f, p, c, a, hits);
    let area = list_rect(c);
    hits.push((area, FileHit::Blank));
    // Another folder comes from the side it lies on: a deeper one from the right.
    let (place, side) = f.shown();
    let part = p.motion().appears(motion::key(("place", f.tab().id, place)), motion::USUAL);
    let from = if side == 0.0 { (0.0, 10.0) } else { (side * 28.0, 0.0) };
    // Not over what lies beside it while it comes in. The scroll bar is right of it.
    const BAR_W: f32 = 16.0;
    if part < 1.0 {
        p.push_clip(RectF { y: HEAD_Y - 2.0, w: c.w + BAR_W, h: (c.h - HEAD_Y).max(0.0), ..c });
    }
    p.moved(Moved::coming(part, from), |p| {
        if f.is_home() {
            draw_home(f, p, home_rect(c), a, hits);
        } else {
            draw_rows(f, p, area, a, hits, place);
        }
    });
    if part < 1.0 {
        p.pop_clip();
    }
    if let Some(b) = f.band() {
        p.push_clip(area);
        let b = RectF { x: area.x + b.x, y: area.y + b.y - f.tab().scroll, ..b };
        p.round_rect(b, 2.0, p.theme.accent.at(0x24));
        p.round_rect_stroke(b, 2.0, 1.0, p.theme.accent.at(0xC0));
        p.pop_clip();
    }
    draw_foot(f, p, RectF { y: c.h - FOOT_H, h: FOOT_H, ..c }, a, hits);
    if let Some(r) = a.drop {
        // Here they would go.
        p.round_rect(r, R_CARD, p.theme.accent.at(if r.h > TILE_H { 0x12 } else { 0x38 }));
        p.round_rect_stroke(r.inset(1.0), R_CARD, 2.0, p.theme.accent);
    }
    if let Some(panel) = f.panel {
        draw_panel(f, panel, p, c, a, hits);
    }
    if let Some(at) = a.menu {
        draw_menu(f, p, c, at, a, hits);
    }
    if f.ask.is_some() {
        draw_ask(f, p, c, a, hits);
    }
}

fn draw_tabs(f: &Files, p: &mut Painter, c: RectF, a: &Around, hits: &mut Hits) {
    let w = ((c.w - 44.0) / f.tabs.len() as f32).min(190.0);
    let place = |i: usize| RectF { x: c.x + i as f32 * w, y: 14.0, w: w - 4.0, h: TAB_H };
    // What marks the open one slides to the next. Another pane has a mark of its own,
    // and one of another width is laid out anew at once: nothing lags behind.
    let pane = (f.tab().id >> 32, c.x.to_bits(), c.w.to_bits());
    let mark = p.motion().glides_rect(motion::key(("tab mark", pane)), place(f.at), motion::USUAL);
    p.round_rect(mark, R_CONTROL, line_fill(true, a.ptr.look(place(f.at))));
    let is_new_here = p.motion().appears(motion::key(("tabs", pane.0)), motion::USUAL) < 1.0;
    for (i, t) in f.tabs.iter().enumerate() {
        let (to, on) = (place(i), i == f.at);
        hits.push((to, FileHit::Tab(i)));
        // Each goes along when one comes or goes before it, and a new one grows into its place.
        let part = p.motion().appears(motion::key(("tab", t.id)), motion::USUAL);
        let part = if is_new_here { 1.0 } else { part };
        let r = RectF { x: p.motion().glides(motion::key(("tab x", t.id, pane)), to.x, motion::USUAL), w: p.motion().glides(motion::key(("tab w", t.id, pane)), to.w, motion::USUAL), ..to };
        if !on {
            p.round_rect(r, R_CONTROL, line_fill(false, a.ptr.look(to)));
        }
        p.moved(Moved { by: (-14.0 * (1.0 - part), 0.0), seen: part, ..Moved::STILL }, |p| {
            let st = TextStyle { size: 12.5, weight: if on { 600 } else { 400 }, color: if on { ink() } else { faint(0xC0) }, ..TextStyle::default() };
            app_icon(p, a.icons, Some("*folder"), RectF { x: r.x + 9.0, y: r.y + 8.0, w: 16.0, h: 16.0 });
            place_name(p, &t.place, &t.place.title(), RectF { x: r.x + 31.0, w: r.w - 58.0, ..r }, &st);
        });
        if on && f.tabs.len() > 1 {
            let x = RectF { x: to.right() - 26.0, y: r.y + 5.0, w: 22.0, h: 22.0 };
            p.moved(Moved { by: (mark.right() - to.right(), 0.0), seen: part, ..Moved::STILL }, |p| glyph_button(p, a.ptr, x, '\u{E711}', true));
            hits.push((x, FileHit::Cmd(Cmd::CloseTab)));
        }
    }
    let add = RectF { x: c.x + f.tabs.len() as f32 * w + 2.0, y: 14.0, w: 32.0, h: TAB_H };
    let on_its_way = p.motion().glides(motion::key(("tab add", pane)), add.x, motion::USUAL) - add.x;
    p.moved(Moved { by: (on_its_way, 0.0), ..Moved::STILL }, |p| glyph_button(p, a.ptr, add, '\u{E710}', true));
    hits.push((add, FileHit::Cmd(Cmd::NewTab)));
}

/// Back, forward, up, the way here, and the search.
fn draw_way(f: &Files, p: &mut Painter, c: RectF, a: &Around, hits: &mut Hits) {
    let mut x = c.x;
    for (glyph, cmd) in [('\u{E72B}', Cmd::Back), ('\u{E72A}', Cmd::Forward), ('\u{E74A}', Cmd::Up), ('\u{E72C}', Cmd::Refresh)] {
        let r = RectF { x, y: BAR_Y, w: 32.0, h: 34.0 };
        let leads = f.leads(cmd);
        glyph_button(p, a.ptr, r, glyph, leads);
        if leads {
            hits.push((r, FileHit::Cmd(cmd)));
        }
        x += 34.0;
    }
    let search_w = (c.w * 0.34).min(260.0);
    let way = RectF { x: x + 4.0, y: BAR_Y, w: (c.right() - search_w - 8.0 - x - 4.0).max(60.0), h: 34.0 };
    p.round_rect(way, R_CONTROL, faint(0x0B));
    p.round_rect_stroke(way, R_CONTROL, 1.0, faint(0x12));
    if let Some(typed) = a.address {
        p.round_rect(RectF { x: way.x + 1.0, y: way.bottom() - 2.0, w: way.w - 2.0, h: 2.0 }, 1.0, p.theme.accent);
        typed.draw(p, RectF { x: way.x + 10.0, w: way.w - 20.0, ..way }, "", true);
        hits.push((way, FileHit::Address));
        return draw_search(p, c, search_w, f, a, hits);
    }
    // Beside the names it can be typed into.
    hits.push((way, FileHit::Address));
    // The end of the way matters most: the beginning is left out first.
    let crumbs = f.tab().place.crumbs();
    let st = |last: bool| TextStyle { size: 13.0, weight: if last { 600 } else { 400 }, color: if last { ink() } else { faint(0xC0) }, ..TextStyle::default() };
    let widths: Vec<f32> = crumbs.iter().enumerate().map(|(i, (t, _))| p.text_width(t, &st(i + 1 == crumbs.len())).max(p.name_width(t, &st(i + 1 == crumbs.len()))).ceil() + 26.0).collect();
    let mut first = crumbs.len() - 1;
    let mut used = widths[first].min(way.w - 12.0);
    while first > 0 && used + widths[first - 1] <= way.w - 12.0 {
        first -= 1;
        used += widths[first];
    }
    let mut x = way.x + 4.0;
    for i in first..crumbs.len() {
        let r = RectF { x, y: way.y + 3.0, w: widths[i].min(way.right() - x - 4.0), h: way.h - 6.0 };
        p.round_rect(RectF { w: r.w - 12.0, ..r }, R_CONTROL, line_fill(false, a.ptr.look(RectF { w: r.w - 12.0, ..r })));
        place_name(p, &crumbs[i].1, &crumbs[i].0, RectF { x: r.x + 6.0, w: r.w - 20.0, ..r }, &st(i + 1 == crumbs.len()));
        if i + 1 < crumbs.len() {
            p.icon('\u{E76C}', RectF { x: r.right() - 13.0, w: 10.0, ..r }, 8.0, faint(0x90));
        }
        hits.push((RectF { w: r.w - 12.0, ..r }, FileHit::Crumb(crumbs[i].1.clone())));
        x += r.w;
    }
    draw_search(p, c, search_w, f, a, hits);
}

fn draw_search(p: &mut Painter, c: RectF, search_w: f32, f: &Files, a: &Around, hits: &mut Hits) {
    let s = RectF { x: c.right() - search_w, y: BAR_Y, w: search_w, h: 34.0 };
    p.round_rect(s, R_CONTROL, faint(if a.focused { 0x08 } else { 0x0F }));
    p.round_rect_stroke(s, R_CONTROL, 1.0, faint(0x14));
    if a.focused && f.ask.is_none() {
        p.round_rect(RectF { x: s.x + 1.0, y: s.bottom() - 2.0, w: s.w - 2.0, h: 2.0 }, 1.0, p.theme.accent);
    }
    p.icon('\u{E721}', RectF { x: s.x + 6.0, w: 24.0, ..s }, 13.0, faint(0xA8));
    a.typed.draw(p, RectF { x: s.x + 34.0, w: s.w - 74.0, ..s }, "Search", a.focused && f.ask.is_none());
    hits.push((s, FileHit::Search));
    // What a file has to be, beside its name.
    let more = RectF { x: s.right() - 34.0, y: s.y + 3.0, w: 31.0, h: s.h - 6.0 };
    let asks = [query::TYPE, query::SIZE, query::DATE, query::TAG].iter().any(|k| query::value(&f.typed, k).is_some());
    p.round_rect(more, R_CONTROL, line_fill(f.panel == Some(Panel::Sieve), a.ptr.look(more)));
    p.icon('\u{E71C}', more, 13.0, if asks { p.theme.accent } else { faint(0xC0) });
    hits.push((more, FileHit::Panel(Panel::Sieve)));
}

/// The colour a file was given.
pub fn tag_colour(t: Tag) -> crate::config::Rgba {
    use crate::config::Rgba;
    match t {
        Tag::Red => Rgba(0xE5, 0x48, 0x4D, 0xFF),
        Tag::Orange => Rgba(0xF0, 0x8C, 0x2E, 0xFF),
        Tag::Yellow => Rgba(0xE3, 0xB9, 0x1F, 0xFF),
        Tag::Green => Rgba(0x3F, 0xA9, 0x5C, 0xFF),
        Tag::Blue => Rgba(0x3B, 0x82, 0xE0, 0xFF),
        Tag::Purple => Rgba(0x95, 0x5F, 0xD6, 0xFF),
    }
}

/// What the panel below the search offers: a part of the search, and its
/// values as they are typed, with their words.
const SIEVE: [(&str, &str, &[(&str, &str)]); 3] = [
    ("Kind", query::TYPE, &[("folders", "Folders"), ("pictures", "Pictures"), ("videos", "Videos"), ("music", "Music"), ("documents", "Documents"), ("archives", "Archives"), ("programs", "Programs")]),
    ("Size", query::SIZE, &[("empty", "Empty"), ("<1mb", "Under 1 MB"), (">10mb", "Over 10 MB"), (">100mb", "Over 100 MB"), (">1gb", "Over 1 GB")]),
    ("Changed", query::DATE, &[("today", "Today"), ("yesterday", "Yesterday"), ("week", "Last 7 days"), ("month", "Last 30 days"), ("year", "This year"), ("old", "Over a year ago")]),
];

/// What a button offers: a sign, where to or from, what it takes, and what it does.
type Offer = (char, &'static str, &'static str, Cmd);

/// The button this hangs from, and what is in it. None: it is another kind of panel.
fn offers_of(panel: Option<Panel>) -> Option<(Cmd, [Offer; 2])> {
    const NEAR: &str = "On the same Wi-Fi. They need no app.";
    match panel? {
        Panel::Send => Some((Cmd::Send, [('\u{E8EA}', "To a phone or PC nearby", NEAR, Cmd::Share), ('\u{E774}', "To someone far away", "With a code. They need PixelR too.", Cmd::SendAway)])),
        Panel::Get => Some((Cmd::Get, [('\u{E8EA}', "From a phone or PC nearby", NEAR, Cmd::GetNear), ('\u{E774}', "From someone far away", "With the code they gave you.", Cmd::GetAway)])),
        Panel::Sieve | Panel::Style => None,
    }
}

const OFFER_H: f32 = 52.0;

const PANEL_W: f32 = 420.0;
const CHIP_H: f32 = 28.0;

/// Small buttons in lines, each with whether it is on. Answers with where the
/// next thing below them goes.
fn chips(p: &mut Painter, a: &Around, at: RectF, all: &[(&str, bool, FileHit)], hits: &mut Hits) -> f32 {
    let st = TextStyle { size: 12.5, align: Align::Center, ..TextStyle::default() };
    let (mut x, mut y) = (at.x, at.y);
    for (words, on, hit) in all {
        let w = p.text_width(words, &st).ceil() + 22.0;
        if x + w > at.right() && x > at.x {
            (x, y) = (at.x, y + CHIP_H + 6.0);
        }
        let r = RectF { x, y, w, h: CHIP_H };
        p.round_rect(r, CHIP_H / 2.0, if *on { p.theme.accent.at(0x38) } else { line_fill(false, a.ptr.look(r)) });
        p.round_rect_stroke(r, CHIP_H / 2.0, 1.0, if *on { p.theme.accent } else { faint(0x28) });
        p.text(words, r, &TextStyle { color: if *on { ink() } else { faint(0xD0) }, ..st });
        hits.push((r, hit.clone()));
        x += w + 6.0;
    }
    y + CHIP_H
}

/// What lies open below the search or the buttons, over everything else.
fn draw_panel(f: &Files, panel: Panel, p: &mut Painter, c: RectF, a: &Around, hits: &mut Hits) {
    let (h, top): (f32, f32) = match panel {
        Panel::Sieve => (386.0, BAR_Y + 38.0),
        Panel::Style => (if f.style().grid { 250.0 } else { 190.0 }, CMD_Y + BUTTON_H + 6.0),
        Panel::Send | Panel::Get => (2.0 * OFFER_H + 14.0, CMD_Y + BUTTON_H + 6.0),
    };
    let offers = offers_of(Some(panel));
    let w = if offers.is_some() { 336.0 } else { PANEL_W }.min(c.w - 8.0);
    // These hang from their button, the others from the right edge.
    let below = offers.and_then(|o| hits.iter().find(|h| h.1 == FileHit::Cmd(o.0))).map(|h| h.0.x);
    let x = below.map_or(c.right() - w, |x| x.min(c.right() - w).max(c.x));
    let r = RectF { x, y: top, w, h: h.min(c.h - top - 8.0) };
    // A click beside it closes it, and does nothing else.
    hits.push((RectF { x: 0.0, y: 0.0, w: c.right() + 2000.0, h: c.h }, FileHit::ClosePanel));
    hits.push((r, FileHit::PanelRoom));
    p.over();
    // It hangs from what has opened it.
    let about = (if below.is_some() { r.x + 30.0 } else { r.right() - 30.0 }, r.y);
    controls::pops(p, motion::key(("panel", panel as u8)), about, |p| {
        sheet(p, r, R_CARD);
        let inner = r.inset(16.0);
        let title = |p: &mut Painter, words: &str, y: f32| p.text(words, RectF { y, h: 20.0, ..inner }, &TextStyle { size: 12.0, weight: 600, color: faint(0xA8), ..TextStyle::default() });
        let mut y = inner.y - 4.0;
        p.push_clip(r);
        match panel {
            Panel::Sieve => {
                for (words, key, all) in SIEVE {
                    title(p, words, y);
                    let now = query::value(&f.typed, key);
                    let line: Vec<_> = all.iter().map(|(value, words)| (*words, now == Some(value), FileHit::Only(key, (now != Some(value)).then_some(*value)))).collect();
                    y = chips(p, a, RectF { y: y + 22.0, ..inner }, &line, hits) + 10.0;
                }
                title(p, "Colour", y);
                let now = query::value(&f.typed, query::TAG);
                dots(p, a, inner.x, y + 22.0, now.and_then(Tag::named), |t| FileHit::Only(query::TAG, (now != Some(t.key())).then_some(t.key())), hits);
                y += 60.0;
                p.text("It can be typed too: size:>50mb, date:2026-12, type:pdf", RectF { y, h: 18.0, ..inner }, &TextStyle { size: 12.0, color: faint(0x98), ..TextStyle::default() });
            }
            Panel::Style => {
                let style = f.style();
                title(p, "Show as", y);
                y = chips(p, a, RectF { y: y + 22.0, ..inner }, &[("List", !style.grid, FileHit::Grid(false)), ("Pictures", style.grid, FileHit::Grid(true))], hits) + 10.0;
                if style.grid {
                    title(p, "Size", y);
                    let line = [(-1, "Small"), (0, "Medium"), (1, "Large"), (2, "Very large")].map(|(n, words)| (words, style.size == n, FileHit::Size(n)));
                    y = chips(p, a, RectF { y: y + 22.0, ..inner }, &line, hits) + 10.0;
                }
                title(p, "In groups by", y);
                let line: Vec<_> = Group::ALL.iter().map(|(g, words)| (*words, style.group == *g, FileHit::Group(*g))).collect();
                y = chips(p, a, RectF { y: y + 22.0, ..inner }, &line, hits) + 12.0;
                let b = button(p, a.ptr, inner.right(), y + BUTTON_H / 2.0, "Use for all folders", false);
                hits.push((b, FileHit::StyleForAll));
                p.text("Each folder keeps its own.", RectF { y, h: BUTTON_H, w: (b.x - inner.x - 8.0).max(0.0), ..inner }, &TextStyle { size: 12.0, color: faint(0x98), ..TextStyle::default() });
            }
            Panel::Send | Panel::Get => {
                for (n, (glyph, name, what, cmd)) in offers.into_iter().flat_map(|o| o.1).enumerate() {
                    let line = RectF { x: r.x + 7.0, y: r.y + 7.0 + n as f32 * OFFER_H, w: r.w - 14.0, h: OFFER_H };
                    p.round_rect(line, R_CONTROL, line_fill(false, a.ptr.look(line)));
                    p.icon(glyph, RectF { w: 42.0, ..line }, 17.0, p.theme.accent);
                    let text = RectF { x: line.x + 44.0, w: (line.w - 52.0).max(0.0), ..line };
                    p.text_fit(name, RectF { y: line.y + 7.0, h: 20.0, ..text }, &TextStyle { size: 13.5, weight: 600, color: ink(), ..TextStyle::default() });
                    p.text_fit(what, RectF { y: line.y + 27.0, h: 17.0, ..text }, &TextStyle { size: 12.0, color: faint(0xA8), ..TextStyle::default() });
                    hits.push((line, FileHit::Cmd(cmd)));
                }
            }
        }
        p.pop_clip();
    });
}

const DOT: f32 = 16.0;
const DOT_ROOM: f32 = 30.0;

/// The colours in a line, with a ring around the one that is on.
fn dots(p: &mut Painter, a: &Around, x: f32, y: f32, on: Option<Tag>, hit: impl Fn(Tag) -> FileHit, hits: &mut Hits) {
    for (i, t) in Tag::ALL.into_iter().enumerate() {
        let r = RectF { x: x + i as f32 * DOT_ROOM, y, w: DOT_ROOM, h: DOT_ROOM };
        let dot = RectF { x: r.x + (DOT_ROOM - DOT) / 2.0, y: r.y + (DOT_ROOM - DOT) / 2.0, w: DOT, h: DOT };
        if on == Some(t) || a.ptr.look(r) != Look::Idle {
            p.round_rect_stroke(dot.inset(-3.5), DOT, 1.5, if on == Some(t) { ink() } else { faint(0x60) });
        }
        p.round_rect(dot, DOT / 2.0, tag_colour(t));
        hits.push((r, hit(t)));
    }
}

/// A button without words, and the room beside it.
const COMMAND_W: f32 = 34.0;
/// How the folder is shown, two panes, and undo.
const AT_THE_RIGHT: f32 = 7.0;

fn draw_commands(f: &Files, p: &mut Painter, c: RectF, a: &Around, hits: &mut Hits) {
    let chosen = f.chosen();
    let any = !chosen.is_empty();
    let here = f.tab().place.target().is_some();
    let far = !f.chosen_far().is_empty() && here;
    let in_zip = f.open_zip().is_some();
    let there = f.on_server().is_some();
    let some = there && !f.tab().picked.is_empty();
    let archive = matches!(f.tab().place, Place::Inside { .. }) || matches!(&chosen[..], [one] if archive::is_archive(one));
    let mut all = vec![
        ('\u{E8F4}', "New", Cmd::NewFolder, here || there),
        ('\u{E7C3}', "", Cmd::NewFile, here && f.tab().place.folder().is_some()),
        ('\u{E8C6}', "", Cmd::Cut, any),
        ('\u{E8C8}', "", Cmd::Copy, any || far || some),
        ('\u{E77F}', "", Cmd::Paste, here || in_zip || there),
        ('\u{E8AC}', "", Cmd::Rename, any || (there && f.tab().picked.len() == 1)),
        ('\u{E74D}', "", Cmd::Recycle, any || far || some || (in_zip && !f.tab().picked.is_empty())),
        ('\u{E7B8}', "Zip", Cmd::Pack(Kind::Zip), any),
        // What isn't chosen yet is asked for.
        ('\u{E724}', "Send", Cmd::Send, any || (!there && !in_zip && !far)),
        ('\u{E896}', "Get", Cmd::Get, !there),
    ];
    if archive {
        // In place of packing: a ZIP in a ZIP helps nobody.
        all.iter_mut().filter(|x| x.2 == Cmd::Pack(Kind::Zip)).for_each(|x| *x = ('\u{E8B7}', "Unzip", Cmd::Unpack, true));
    }
    all.retain(|x| f.pick.is_none() || !is_out_of_place(x.2));
    let st = TextStyle { size: 13.0, ..TextStyle::default() };
    // In a narrow pane the words go first, then what the right-click menu has too.
    let wide = |p: &Painter, label: &str, words: bool| if label.is_empty() || !words { 34.0 } else { 34.0 + p.text_width(label, &st).ceil() + 10.0 };
    let needs = |p: &Painter, all: &[(char, &str, Cmd, bool)], words: bool| all.iter().map(|a| wide(p, a.1, words) + 2.0).sum::<f32>();
    // What is on can be turned off again: the second pane, and the preview.
    let room = c.w - COMMAND_W * if f.preview { 2.0 } else { 1.0 } - 4.0;
    // The words go before any button does, also of those at the right.
    let words = needs(p, &all, true) <= c.w - COMMAND_W * AT_THE_RIGHT - 4.0;
    for spare in [Cmd::NewFile, Cmd::Rename, Cmd::Cut, Cmd::Pack(Kind::Zip), Cmd::Paste, Cmd::Copy, Cmd::Recycle, Cmd::Unpack, Cmd::NewFolder] {
        if needs(p, &all, words) > room {
            all.retain(|a| a.2 != spare);
        }
    }
    let mut x = c.x;
    for (glyph, label, cmd, works) in all {
        let label = if words { label } else { "" };
        let w = wide(p, label, words);
        let r = RectF { x, y: CMD_Y, w, h: BUTTON_H };
        p.round_rect(r, R_CONTROL, line_fill(offers_of(f.panel).is_some_and(|o| o.0 == cmd), if works { a.ptr.look(r) } else { Look::Idle }));
        let colour = if works { ink() } else { faint(0x50) };
        p.icon(glyph, RectF { w: 34.0, ..r }, 15.0, if works && matches!(cmd, Cmd::Unpack | Cmd::Pack(_) | Cmd::Send | Cmd::Get) { p.theme.accent } else { colour });
        p.text(label, RectF { x: r.x + 32.0, w: (w - 34.0).max(0.0), ..r }, &TextStyle { color: colour, ..st });
        if works {
            hits.push((r, FileHit::Cmd(cmd)));
        }
        x += w + 2.0;
    }
    // At the right: how it is shown, or where is searched.
    if f.typed.trim().is_empty() {
        let mut right = c.right();
        let shows = FileHit::Panel(Panel::Style);
        // Home has tiles of its own: none of these would change them.
        let rows = f.tab().place != Place::Home;
        let all = [
            ('\u{E89F}', FileHit::Cmd(Cmd::TwoPanes), a.two, f.pick.is_none()),
            ('\u{E8FF}', FileHit::Cmd(Cmd::Preview), f.preview, true),
            ('\u{F168}', shows, f.panel == Some(Panel::Style), rows),
            ('\u{E80A}', FileHit::Cmd(Cmd::Grid), f.is_grid() && rows, rows),
            // An eye, and one that is crossed out.
            (if f.hidden { '\u{E7B3}' } else { '\u{ED1A}' }, FileHit::Cmd(Cmd::Hidden), f.hidden && rows, rows),
            ('\u{EB05}', FileHit::Cmd(Cmd::Sizes), f.sized && rows, rows),
            ('\u{E7A7}', FileHit::Cmd(Cmd::Undo), false, f.can_undo()),
        ];
        for (glyph, hit, on, works) in all {
            let r = RectF { x: right - 32.0, y: CMD_Y, w: 32.0, h: BUTTON_H };
            if r.x < x + 1.0 {
                break;
            }
            p.round_rect(r, R_CONTROL, line_fill(on, if works { a.ptr.look(r) } else { Look::Idle }));
            p.icon(glyph, r, 15.0, if on { p.theme.accent } else if works { ink() } else { faint(0x50) });
            // Undo says also why it can't.
            if works || hit == FileHit::Cmd(Cmd::Undo) {
                hits.push((r, hit));
            }
            right -= COMMAND_W;
        }
    } else {
        let at = segments(p, a.ptr, c.right(), CMD_Y + BUTTON_H / 2.0, &["This folder", "All drives"], usize::from(f.everywhere));
        let left = at.first().map_or(c.right(), |r| r.x);
        hits.extend(at.into_iter().zip([false, true]).map(|(r, all)| (r, FileHit::Everywhere(all))));
        let pin = RectF { x: left - 42.0, y: CMD_Y, w: 32.0, h: BUTTON_H };
        if f.pick.is_none() && pin.x > x {
            p.round_rect(pin, R_CONTROL, line_fill(a.is_kept, a.ptr.look(pin)));
            p.icon(if a.is_kept { '\u{E77A}' } else { '\u{E718}' }, pin, 14.0, if a.is_kept { p.theme.accent } else { ink() });
            hits.push((pin, FileHit::Cmd(Cmd::KeepSearch)));
        }
    }
}

/// A tile of the Home page, and the room between two.
const FOLDER_TILE: (f32, f32) = (176.0, 60.0);
const DRIVE_TILE: (f32, f32) = (250.0, 100.0);
pub const TILE_GAP: f32 = 10.0;
pub const SECTION_H: f32 = 34.0;

/// Where Home's tiles go in `w`, and how high they are together.
fn home_places(w: f32, all: &[Shortcut]) -> (Vec<RectF>, f32) {
    let mut places = vec![RectF::default(); all.len()];
    let mut y = 0.0;
    for (drives, (least, h)) in [(false, FOLDER_TILE), (true, DRIVE_TILE)] {
        let these: Vec<usize> = (0..all.len()).filter(|i| all[*i].drive.is_some() == drives).collect();
        if these.is_empty() {
            continue;
        }
        y += SECTION_H;
        let columns = (((w + TILE_GAP) / (least + TILE_GAP)) as usize).max(1);
        let tile = (w + TILE_GAP) / columns as f32 - TILE_GAP;
        for (n, i) in these.iter().enumerate() {
            places[*i] = RectF { x: (n % columns) as f32 * (tile + TILE_GAP), y: y + (n / columns) as f32 * (h + TILE_GAP), w: tile, h };
        }
        y += these.len().div_ceil(columns) as f32 * (h + TILE_GAP) + 6.0;
    }
    (places, y)
}

/// A line about a file that was opened lately, and as many of them as are shown.
const LATELY: (f32, f32) = (250.0, 46.0);
const LATELY_ROWS: usize = 3;
const LATELY_GAP: f32 = 6.0;

/// How many lie beside each other, how many are shown, and how high that is.
fn lately(w: f32, n: usize) -> (usize, usize, f32) {
    let columns = (((w + LATELY_GAP) / (LATELY.0 + LATELY_GAP)) as usize).clamp(1, 4);
    let n = n.min(columns * LATELY_ROWS);
    (columns, n, if n == 0 { 0.0 } else { SECTION_H + n.div_ceil(columns) as f32 * (LATELY.1 + LATELY_GAP) + 10.0 })
}

/// `recent`: how many files were opened lately.
pub fn home_h(w: f32, all: &[Shortcut], recent: usize, syncs: &[Shown]) -> f32 {
    home_places(w, all).1 + lately(w, recent).2 + sync_draw::height(syncs)
}

/// A link right of a title on Home.
fn beside_title(p: &mut Painter, a: &Around, area: RectF, y: f32, words: &str, hit: FileHit, hits: &mut Hits) {
    let st = TextStyle { size: 12.5, color: p.theme.accent, align: Align::Center, ..TextStyle::default() };
    let w = p.text_width(words, &st).ceil() + 18.0;
    let b = RectF { x: area.right() - w - 8.0, y, w, h: 26.0 };
    p.round_rect(b, R_CONTROL, line_fill(false, a.ptr.look(b)));
    p.text(words, b, &st);
    hits.push((b.clipped(area), hit));
}

/// What was opened lately, each with the folder it is in.
fn draw_lately(p: &mut Painter, a: &Around, area: RectF, top: f32, hits: &mut Hits) {
    let (columns, n, _) = lately(area.w, a.recent.files.len());
    if n == 0 {
        return;
    }
    p.text("Opened lately", RectF { y: top, h: SECTION_H - 6.0, ..area }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
    beside_title(p, a, area, top, "Forget these", FileHit::Forget, hits);
    let w = (area.w + LATELY_GAP) / columns as f32 - LATELY_GAP;
    for (i, file) in a.recent.files.iter().take(n).enumerate() {
        let r = RectF { x: area.x + (i % columns) as f32 * (w + LATELY_GAP), y: top + SECTION_H + (i / columns) as f32 * (LATELY.1 + LATELY_GAP), w, h: LATELY.1 };
        if r.bottom() < area.y || r.y > area.bottom() {
            continue;
        }
        let look = a.ptr.look(r);
        p.round_rect(r, R_CONTROL, if look == Look::Idle { faint(0x08) } else { line_fill(false, look) });
        hits.push((r.clipped(area), FileHit::Recent(file.clone())));
        let name = file.file_name().unwrap_or(file.as_os_str()).to_string_lossy();
        app_icon(p, a.icons, Some(&icon_key(Some(file.clone()), &name, false)), RectF { x: r.x + 10.0, y: r.y + 11.0, w: 24.0, h: 24.0 });
        let place = RectF { x: r.right() - 34.0, y: r.y + 8.0, w: 30.0, h: 30.0 };
        let words = RectF { x: r.x + 44.0, w: (r.w - 52.0 - if look == Look::Idle { 0.0 } else { 34.0 }).max(0.0), ..r };
        p.name(&name, RectF { y: r.y + 5.0, h: 19.0, ..words }, &TextStyle { size: 13.0, color: ink(), ..TextStyle::default() });
        let dir = file.parent().map(|d| d.display().to_string()).unwrap_or_default();
        p.name(&dir, RectF { y: r.y + 23.0, h: 17.0, ..words }, &TextStyle { size: 11.5, color: faint(0x98), ..TextStyle::default() });
        // Its folder, while the pointer is over it.
        if look != Look::Idle {
            p.round_rect(place, R_CONTROL, line_fill(false, a.ptr.look(place)));
            p.icon('\u{E838}', place, 14.0, faint(0xC8));
            hits.push((place.clipped(area), FileHit::RecentPlace(file.clone())));
        }
    }
}

/// Where Home's tiles are seen: there are no columns above them.
pub fn home_rect(c: RectF) -> RectF {
    RectF { y: HEAD_Y, h: (c.h - HEAD_Y - FOOT_H).max(0.0), ..list_rect(c) }
}

/// What can be begun from Home, right of the first title.
fn draw_beginnings(p: &mut Painter, area: RectF, a: &Around, scroll: f32, hits: &mut Hits) {
    let add = TextStyle { size: 12.5, color: p.theme.accent, align: Align::Center, ..TextStyle::default() };
    let w = p.text_width("Add a server or a cloud drive", &add).ceil() + 18.0;
    let b = RectF { x: area.right() - w - 8.0, y: area.y - scroll, w, h: 26.0 };
    p.round_rect(b, R_CONTROL, line_fill(false, a.ptr.look(b)));
    p.text("Add a server or a cloud drive", b, &add);
    hits.push((b.clipped(area), FileHit::Cmd(Cmd::Connect)));
    // Beside it, where there is room.
    let w = p.text_width("Keep folders in sync…", &add).ceil() + 18.0;
    let sync = RectF { x: b.x - w - 6.0, w, ..b };
    if sync.x >= area.x + 100.0 {
        p.round_rect(sync, R_CONTROL, line_fill(false, a.ptr.look(sync)));
        p.text("Keep folders in sync…", sync, &add);
        hits.push((sync.clipped(area), FileHit::Cmd(Cmd::SyncWith)));
    }
}

/// The user's folders and all drives, one click away.
fn draw_home(f: &Files, p: &mut Painter, area: RectF, a: &Around, hits: &mut Hits) {
    let (places, all) = home_places(area.w, a.places);
    let scroll = f.tab().scroll;
    p.push_clip(area);
    for (drives, title) in [(false, "Folders"), (true, "Drives")] {
        if let Some(first) = a.places.iter().zip(&places).find(|(s, _)| s.drive.is_some() == drives).map(|(_, r)| r.y) {
            p.text(title, RectF { y: area.y + first - SECTION_H - scroll, h: SECTION_H - 6.0, ..area }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
        }
    }
    // Where a file is chosen for another program nothing else is begun.
    if f.pick.is_none() {
        draw_beginnings(p, area, a, scroll, hits);
        let drives = a.places.iter().zip(&places).find(|(s, _)| s.drive.is_some()).map(|(_, r)| area.y + r.y - SECTION_H - scroll);
        // There is nothing to empty in an empty one.
        if let (Some(y), Some((bytes, _))) = (drives, a.bin.filter(|b| b.1 > 0)) {
            beside_title(p, a, area, y, &format!("Empty the Recycle Bin · {}", words::size(bytes)), FileHit::Bin, hits);
        }
    }
    let mut fills = Vec::new();
    for (s, at) in a.places.iter().zip(&places) {
        let r = RectF { x: area.x + at.x, y: area.y + at.y - scroll, ..*at };
        if r.bottom() < area.y || r.y > area.bottom() {
            continue;
        }
        card(p, r);
        p.round_rect(r, R_CARD, line_fill(false, a.ptr.look(r)));
        let icon = RectF { x: r.x + 14.0, w: 32.0, h: 32.0, y: r.y + if s.drive.is_some() { 11.0 } else { (r.h - 32.0) / 2.0 } };
        place_icon(p, a.icons, s, icon, p.theme.accent);
        let words = RectF { x: r.x + 58.0, w: r.w - 72.0, ..r };
        let name = TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() };
        match &s.drive {
            None => shortcut_name(p, s, words, &name),
            Some(d) => {
                let small = TextStyle { size: 12.0, color: faint(0xB0), ..TextStyle::default() };
                let right = TextStyle { align: Align::Right, ..small };
                // One that can be taken out has a button for that.
                let out = if d.goes && f.pick.is_none() { 28.0 } else { 0.0 };
                p.name(&format!("{} ({})", d.label, s.name), RectF { y: r.y + 9.0, h: 19.0, w: words.w - 42.0 - out, ..words }, &name);
                if out > 0.0 {
                    let b = RectF { x: words.right() - 42.0 - 26.0, y: r.y + 7.0, w: 26.0, h: 22.0 };
                    p.round_rect(b, R_CONTROL, line_fill(false, a.ptr.look(b)));
                    p.icon('\u{E898}', b, 12.0, ink());
                    fills.push((b.clipped(area), FileHit::TakeOut(s.path.clone())));
                }
                p.text(&words::percent((d.full() * 100.0).round()), RectF { y: r.y + 9.0, h: 19.0, ..words }, &TextStyle { size: 13.0, weight: 600, ..right });
                p.text(&format!("{}{}", words::size(d.all), if d.system.is_empty() { String::new() } else { format!("  ·  {}", d.system) }), RectF { y: r.y + 27.0, h: 17.0, ..words }, &small);
                let ask = TextStyle { size: 12.0, color: p.theme.accent, align: Align::Center, ..TextStyle::default() };
                let w = p.text_width("What fills it?", &ask).ceil() + 14.0;
                let b = RectF { x: words.right() + 7.0 - w, y: r.y + 26.0, w, h: 20.0 };
                p.round_rect(b, R_CONTROL, line_fill(false, a.ptr.look(b)));
                p.text("What fills it?", b, &ask);
                fills.push((b.clipped(area), FileHit::Fills(s.path.clone())));
                let whole = RectF { x: r.x + 14.0, w: r.w - 28.0, ..r };
                draw_full(p, RectF { y: r.y + 54.0, h: 8.0, ..whole }, d.full());
                p.text(&format!("{} used", words::size(d.used())), RectF { y: r.y + 69.0, h: 18.0, ..whole }, &small);
                p.text(&format!("{} free", words::size(d.free)), RectF { y: r.y + 69.0, h: 18.0, ..whole }, &TextStyle { weight: 600, color: ink(), ..right });
            }
        }
        hits.push((r.clipped(area), FileHit::Crumb(Place::of(s.path.clone(), &s.name))));
        // Over the tile it is on.
        hits.append(&mut fills);
    }
    let recent = if f.pick.is_none() { lately(area.w, a.recent.files.len()).2 } else { 0.0 };
    if recent > 0.0 {
        draw_lately(p, a, area, area.y + all - scroll, hits);
    }
    let all = all + recent;
    sync_draw::draw(p, a, area, area.y + all - scroll, hits);
    p.pop_clip();
    let all = all + sync_draw::height(a.syncs);
    hits.extend(scrollbar(p, a.ptr, area, scroll, all).map(|(r, bar)| (r, FileHit::Scroll(bar))));
}

/// The icon Windows itself has for a folder or drive; ours until it is there.
fn place_icon(p: &mut Painter, icons: &Icons, s: &Shortcut, r: RectF, colour: crate::config::Rgba) {
    match icons.get(&s.path.display().to_string()) {
        Some(bmp) => p.image(&bmp, r),
        None => p.icon(s.glyph, r, r.h * 0.75, colour),
    }
}

/// How full a drive is; red when there is hardly any room.
fn draw_full(p: &mut Painter, bar: RectF, full: f32) {
    p.round_rect(bar, bar.h / 2.0, faint(0x20));
    // It slides to what is there now.
    let key = motion::key(("full", bar.x.to_bits(), bar.y.to_bits(), bar.w.to_bits()));
    let w = p.motion().glides(key, bar.w * full.clamp(0.02, 1.0), motion::USUAL * 2.0);
    p.round_rect(RectF { w, ..bar }, bar.h / 2.0, if full > 0.9 { crate::config::Rgba(0xE0, 0x5A, 0x4E, 0xFF) } else { p.theme.accent });
}

/// The colour of a kind of file in the map: hues that also those tell apart who
/// see red and green alike, as far as that goes with nine; names, the tip and
/// pointing at a kind say the rest.
fn genre_colour(g: Genre) -> crate::config::Rgba {
    use crate::config::Rgba;
    let (dark, light) = match g {
        Genre::Picture => (Rgba(0x33, 0x8C, 0xED, 0xFF), Rgba(0x25, 0x7D, 0xE0, 0xFF)),
        Genre::Video => (Rgba(0xE7, 0x66, 0x24, 0xFF), Rgba(0xF4, 0x72, 0x30, 0xFF)),
        Genre::Music => (Rgba(0x00, 0xA8, 0x88, 0xFF), Rgba(0x00, 0xB8, 0x94, 0xFF)),
        Genre::Document => (Rgba(0xD2, 0x8E, 0x05, 0xFF), Rgba(0xF2, 0xA6, 0x00, 0xFF)),
        Genre::Archive => (Rgba(0xE2, 0x4D, 0x8B, 0xFF), Rgba(0xEE, 0x7F, 0xAC, 0xFF)),
        Genre::Program => (Rgba(0x98, 0x87, 0xEF, 0xFF), Rgba(0x6A, 0x4C, 0xE2, 0xFF)),
        Genre::Code => (Rgba(0xEB, 0x62, 0x63, 0xFF), Rgba(0xEC, 0x46, 0x47, 0xFF)),
        Genre::Data => (Rgba(0x0A, 0xAC, 0x23, 0xFF), Rgba(0x00, 0x8A, 0x17, 0xFF)),
        Genre::Folder | Genre::Other => (Rgba(0x8C, 0x8C, 0x8C, 0xFF), Rgba(0x8C, 0x8C, 0x8C, 0xFF)),
    };
    if is_light() { light } else { dark }
}

/// The map: each file and folder as large as what is in it.
fn draw_map(f: &Files, p: &mut Painter, area: RectF, a: &Around, hits: &mut Hits) {
    let list = &f.tab().list;
    // What the colours mean, above it: pointed at, only that kind is lit.
    let st = TextStyle { size: 12.0, color: faint(0xD0), ..TextStyle::default() };
    let (mut x, mut lit) = (area.x, None);
    for g in Genre::ALL.into_iter().filter(|g| *g != Genre::Folder) {
        let w = p.text_width(g.words(), &st).ceil() + 26.0;
        let r = RectF { x, y: HEAD_Y, w, h: 24.0 };
        if r.right() > area.right() {
            break;
        }
        if a.ptr.look(r) != Look::Idle {
            lit = Some(g);
            p.round_rect(r, R_CONTROL, line_fill(false, Look::Hover));
        }
        p.round_rect(RectF { x: x + 6.0, y: r.y + 7.0, w: 10.0, h: 10.0 }, 3.0, genre_colour(g));
        p.text(g.words(), RectF { x: x + 21.0, w: w - 22.0, ..r }, &st);
        x += w + 4.0;
    }
    let rows: std::collections::HashMap<u32, usize> = f.tab().shown.iter().enumerate().map(|(row, i)| (*i, row)).collect();
    let mut over = None;
    // Then what isn't among the rows wasn't searched for; else Windows hides it.
    let is_searched = !f.typed.trim().is_empty();
    for t in map::tiles(list, RectF { w: area.w + 2.0, h: area.h + 2.0, ..area }) {
        let e = &list.entries[t.entry as usize];
        let (name, genre) = (list.name(e), list.kinds.get(t.entry as usize).copied().unwrap_or_else(|| Genre::of(list.name(e), e.is_dir())));
        let row = rows.get(&t.entry).copied();
        let on = row.is_some_and(|r| f.is_picked(r));
        let look = a.ptr.look(t.r);
        // What isn't searched for, or isn't of the kind pointed at, steps back.
        let other = lit.is_some_and(|l| l != genre);
        let round = 3.0f32.min(t.r.w / 4.0).min(t.r.h / 4.0);
        if t.rest {
            p.round_rect(t.r, round, genre_colour(genre).at(if other { 0x1C } else { 0x74 }));
            continue;
        }
        let dim = row.is_none() || (other && !e.is_dir());
        if e.is_dir() {
            p.round_rect(t.r, round, faint(if on { 0x30 } else { 0x12 }));
        } else {
            p.round_rect(t.r, round, genre_colour(genre).at(if other || (row.is_none() && is_searched) { 0x28 } else if dim { 0x74 } else if is_light() { 0xA8 } else { 0xC4 }));
        }
        if t.titled || (!e.is_dir() && t.r.w > 44.0 && t.r.h > 20.0) {
            let st = TextStyle { size: 11.5, weight: if e.is_dir() { 600 } else { 400 }, color: if dim { faint(0x70) } else { ink() }, ..TextStyle::default() };
            p.name(name, RectF { x: t.r.x + 5.0, y: t.r.y + 1.0, w: t.r.w - 8.0, h: 17.0 }, &st);
            if !e.is_dir() && t.r.h > 38.0 {
                p.text(&words::size(e.size), RectF { x: t.r.x + 5.0, y: t.r.y + 17.0, w: t.r.w - 8.0, h: 16.0 }, &TextStyle { size: 11.0, color: faint(if dim { 0x60 } else { 0xD8 }), ..st });
            }
        }
        if on {
            p.round_rect_stroke(t.r, round, 2.0, p.theme.accent);
        }
        if let Some(row) = row {
            hits.push((t.r, FileHit::Row(row)));
            if look != Look::Idle {
                over = Some((t.r, name.to_string(), e.size, Some(genre).filter(|_| !e.is_dir())));
            }
        }
    }
    // The innermost one under the pointer says what it is.
    let (Some((r, name, size, genre)), Some(at)) = (over, a.ptr.at) else { return };
    p.round_rect_stroke(r, 3.0, 1.5, ink());
    let all = list.entries.first().map_or(1, |e| e.size.max(1));
    let share = [words::size(size), words::percent((size as f64 * 100.0 / all as f64) as f32)].into_iter().chain(genre.map(|g| g.words().to_string())).collect::<Vec<_>>().join(" · ");
    let (big, small) = (TextStyle { size: 13.0, weight: 600, color: ink(), ..TextStyle::default() }, TextStyle { size: 12.0, color: faint(0xC0), ..TextStyle::default() });
    let w = (p.name_width(&name, &big).max(p.text_width(&share, &small)).ceil() + 24.0).min(360.0);
    let tip = RectF { x: (at.0 + 14.0).min(area.right() - w), y: if at.1 + 66.0 > area.bottom() { at.1 - 58.0 } else { at.1 + 18.0 }, w, h: 46.0 };
    p.over();
    sheet(p, tip, 6.0);
    p.name(&name, RectF { x: tip.x + 12.0, y: tip.y + 4.0, w: w - 22.0, h: 20.0 }, &big);
    p.text(&share, RectF { x: tip.x + 12.0, y: tip.y + 23.0, w: w - 22.0, h: 18.0 }, &small);
}

fn draw_rows(f: &Files, p: &mut Painter, area: RectF, a: &Around, hits: &mut Hits, place: u64) {
    let everywhere = f.shows_found();
    let is_map = matches!(f.tab().place, Place::Map(_)) && !everywhere;
    if is_map && f.tab().list.entries.len() > 1 && !f.tab().list.above.is_empty() {
        return draw_map(f, p, area, a, hits);
    }
    let scattered = f.is_scattered() || f.tab().place.takes_long();
    let sort = f.sort();
    let downloads = sort.by == By::Recent;
    let cols = columns(area.w, scattered, downloads || f.is_downloads(&f.tab().place));
    let mut x = area.x;
    // A map that isn't there yet has no columns either.
    for &(by, title, w) in cols.iter().filter(|_| !is_map) {
        let r = RectF { x, y: HEAD_Y, w, h: 26.0 };
        let on = by == Some(sort.by) && sort.by != By::Best;
        p.round_rect(r, R_CONTROL, line_fill(false, if by.is_some() { a.ptr.look(r) } else { Look::Idle }));
        let words = if on { format!("{title} {}", if sort.down { "↓" } else { "↑" }) } else { title.to_string() };
        let st = TextStyle { size: 12.0, weight: if on { 600 } else { 400 }, color: if on { p.theme.accent } else { faint(0xA8) }, align: if by == Some(By::Size) { Align::Right } else { Align::Left } };
        let lead = if x > area.x { 8.0 } else { 8.0 + TICK_W };
        p.text(&words, RectF { x: r.x + lead, w: r.w - lead - 8.0, ..r }, &st);
        // What stands in groups of its own has one order only.
        if let Some(by) = by.filter(|_| everywhere || !f.tab().place.takes_long()) {
            hits.push((r, FileHit::Sort(by)));
        }
        x += w;
    }
    if f.count() > 0 {
        let all = RectF { x: area.x + 10.0, y: HEAD_Y + (26.0 - TICK) / 2.0, w: TICK, h: TICK };
        tick(p, a.ptr, all, f.all_ticked());
        hits.push((around(all), FileHit::TickAll));
    }
    hairline(p, area.x, area.y - 2.0, area.w);
    let n = f.rows();
    if n == 0 {
        let t = f.tab();
        let words = match (&t.trouble, t.reading, everywhere, f.typed.trim().is_empty()) {
            (Some(why), ..) => why.clone(),
            (_, true, false, _) if is_map => "Looking what takes the room here…".into(),
            (_, true, false, _) if f.tab().place.takes_long() => "Looking for files that are here more than once…".into(),
            (_, false, false, true) if is_map => "There is nothing in here".into(),
            (_, false, false, true) if f.tab().place.takes_long() => "Nothing larger than 0.1 MB is here twice".into(),
            (_, true, false, _) => String::new(),
            (.., true, _) if f.found.is_none() => "Searching all drives…".into(),
            (.., true, false) if let Some(n) = f.reading => format!("Not found yet. {}", still_reading(n)),
            (.., false) if [query::TYPE, query::SIZE, query::DATE, query::TAG].iter().any(|k| query::value(&f.typed, k).is_some()) => "Nothing here is like that".into(),
            (.., false) => format!("Nothing is called “{}”", f.typed.trim()),
            _ => "This folder is empty".into(),
        };
        return p.text(&words, RectF { h: 90.0f32.min(area.h), ..area }, &TextStyle { size: 14.0, color: faint(0xA8), align: Align::Center, ..TextStyle::default() });
    }
    let scroll = f.tab().scroll;
    if f.is_grid() {
        return draw_grid(f, p, area, a, hits, place);
    }
    let measured = f.measured();
    p.push_clip(area);
    let first = (scroll / ROW_H) as usize;
    let visible = first..(first + (area.h / ROW_H) as usize + 2).min(n);
    // What is searched for comes and goes with each letter: that stands still.
    let moves = f.typed.trim().is_empty();
    draw_gone(f, p, area, a, visible.clone().filter(|_| moves), place);
    for row in visible {
        let r = RectF { y: area.y + row as f32 * ROW_H - scroll, h: ROW_H, ..area };
        // When one before it goes or comes, or the order is another one, it glides.
        let to = row as f32 * ROW_H;
        let by = if moves { p.motion().glides(row_key(f, row, place), to, motion::USUAL) - to } else { 0.0 };
        p.moved(Moved { by: (0.0, by), ..Moved::STILL }, |p| {
            if let Some(words) = f.heading(row) {
                p.text(words, RectF { x: r.x + 10.0, y: r.y + 3.0, ..r }, &TextStyle { size: 12.5, weight: 600, color: p.theme.accent, ..TextStyle::default() });
                return;
            }
            let inner = RectF { y: r.y + 1.0, h: r.h - 2.0, ..r };
            let on = f.is_picked(row);
            p.round_rect(inner, R_CONTROL, line_fill(on, a.ptr.look(inner)));
            if on {
                chosen_bar(p, inner);
            }
            hits.push((inner.clipped(area), FileHit::Row(row)));
            let (name, path, is_dir, more): (String, Option<PathBuf>, bool, Vec<String>) = {
                let (Some((name, e)), path) = (f.drawn(row), f.path_of(row)) else { return };
                let size = match (e.is_dir(), measured) {
                    (true, None) => String::new(),
                    (true, Some(_)) if !e.measured => if e.is_link() { String::new() } else { "…".into() },
                    _ => words::size(e.size),
                };
                if let Some((_, most, _)) = measured.filter(|m| m.1 > 0 && e.measured)
                    && let Some(at) = cols.iter().position(|c| c.0 == Some(By::Size))
                {
                    // How much of the largest it is.
                    let x = r.x + cols[..at].iter().map(|c| c.2).sum::<f32>();
                    let room = RectF { x: x + 4.0, y: r.y + 4.0, w: cols[at].2 - 8.0, h: r.h - 8.0 };
                    let w = room.w * (e.size as f64 / most as f64) as f32;
                    p.round_rect(RectF { x: room.right() - w, w, ..room }, 2.0, p.theme.accent.at(0x38));
                }
                let kind = if e.is_dir() { "Folder".into() } else { let end = ending(name).to_uppercase(); if end.is_empty() { "File".into() } else { format!("{end} file") } };
                let when = |by| words::when(if by == By::Recent { e.recent() } else { e.modified });
                let more = cols[1..].iter().map(|c| match c.0 {
                    Some(By::Size) => size.clone(),
                    Some(By::Kind) => kind.clone(),
                    Some(by) => when(by),
                    None => path.as_ref().and_then(|p| p.parent()).map(|p| p.display().to_string()).unwrap_or_default(),
                });
                (name.to_string(), path.clone(), e.is_dir(), more.collect())
            };
            // What is the same on both sides steps back.
            let mark = f.mark(&name);
            // What was cut looks as if it were half gone.
            let dim = path.as_ref().is_some_and(|p| a.cut.contains(p)) || mark == Some(Mark::Same);
            app_icon(p, a.icons, Some(&icon_key(path, &name, is_dir)), RectF { x: r.x + 10.0 + TICK_W, y: r.y + 6.0, w: 18.0, h: 18.0 });
            let name_x = r.x + 36.0 + TICK_W;
            let mut name_w = cols[0].2 - 42.0 - TICK_W;
            if let Some(m) = mark.filter(|m| *m != Mark::Same) {
                let st = TextStyle { size: 11.5, weight: 600, color: mark_colour(m, p.theme.accent), align: Align::Right };
                let w = p.text_width(m.words(), &st).ceil() + 6.0;
                p.text(m.words(), RectF { x: name_x + name_w - w - 6.0, w, ..r }, &st);
                name_w -= w + 14.0;
            }
            // Where the folder isn't compared with another one: what Git doesn't have yet.
            if let Some(m) = f.git_of(&name).filter(|_| mark.is_none()) {
                use crate::taskmgr::{draw::colour, view::Metric};
                let st = TextStyle { size: 11.5, weight: 600, color: colour(if m == super::git::Mark::New { Metric::Gpu } else { Metric::Disk }), align: Align::Right };
                let w = p.text_width(m.words(), &st).ceil() + 6.0;
                p.text(m.words(), RectF { x: name_x + name_w - w - 6.0, w, ..r }, &st);
                name_w -= w + 14.0;
            }
            let st = TextStyle { size: 13.0, color: if dim { faint(0x70) } else { ink() }, ..TextStyle::default() };
            if let Some(t) = f.tag_of(row) {
                // Right behind the name, as far as there is room.
                name_w -= 18.0;
                let x = name_x + p.name_width(&name, &st).min(name_w) + 7.0;
                p.round_rect(RectF { x, y: r.y + (r.h - 9.0) / 2.0, w: 9.0, h: 9.0 }, 4.5, tag_colour(t));
            }
            p.name(&name, RectF { x: name_x, w: name_w, ..r }, &st);
            // From its icon to the end of its name it is the file; the rest is room.
            let end = name_x + p.name_width(&name, &st).min(name_w) + 8.0;
            hits.push((RectF { x: end, w: (inner.right() - end).max(0.0), ..inner }.clipped(area), FileHit::Beside(row)));
            if shows_tick(f, f.is_ticked(row), a.ptr.look(inner)) {
                tick(p, a.ptr, RectF { x: r.x + 10.0, y: r.y + (r.h - TICK) / 2.0, w: TICK, h: TICK }, f.is_ticked(row));
            }
            hits.push((RectF { w: TICK_W + 6.0, ..inner }.clipped(area), FileHit::Tick(row)));
            let mut x = r.x + cols[0].2;
            for ((by, _, w), text) in cols[1..].iter().zip(&more) {
                let align = if *by == Some(By::Size) { Align::Right } else { Align::Left };
                p.text(text, RectF { x: x + 8.0, w: w - 16.0, ..r }, &TextStyle { size: 12.5, color: faint(if dim { 0x60 } else { 0xB0 }), align, ..TextStyle::default() });
                x += w;
            }
        });
    }
    p.pop_clip();
    hits.extend(scrollbar(p, a.ptr, area, scroll, n as f32 * ROW_H).map(|(r, bar)| (r, FileHit::Scroll(bar))));
}

fn mark_colour(m: Mark, accent: crate::config::Rgba) -> crate::config::Rgba {
    use crate::taskmgr::{draw::colour, view::Metric};
    match m {
        Mark::Only => colour(Metric::Gpu),
        Mark::Newer => accent,
        Mark::Older => colour(Metric::Disk),
        Mark::Differs => colour(Metric::Memory),
        Mark::Same | Mark::Looking => faint(0x90),
    }
}

/// What a row goes by while it moves: the same file in the same folder.
fn row_key(f: &Files, row: usize, place: u64) -> u64 {
    match f.heading(row) {
        Some(words) => motion::key((place, f.tab().id, "heading", words)),
        None => motion::key((place, f.tab().id, f.drawn(row).map(|d| d.0), f.path_of(row))),
    }
}

/// Files that were here a moment ago fade where they were.
fn draw_gone(f: &Files, p: &mut Painter, area: RectF, a: &Around, visible: impl Iterator<Item = usize>, place: u64) {
    let rows = visible.filter_map(|row| f.drawn(row).map(|(name, e)| (row_key(f, row, place), row as f32 * ROW_H, name.to_string(), icon_key(f.path_of(row), name, e.is_dir())))).collect();
    let list = motion::key(("rows", place, f.tab().id));
    for (g, left) in p.motion().rows(list, f.tab().scroll, rows, |name| !f.has_name(name)) {
        let r = RectF { y: area.y + g.at - f.tab().scroll, h: ROW_H, ..area };
        p.moved(Moved { by: (-18.0 * (1.0 - left), 0.0), seen: left * left * 0.8, ..Moved::STILL }, |p| {
            app_icon(p, a.icons, Some(&g.icon), RectF { x: r.x + 10.0 + TICK_W, y: r.y + 6.0, w: 18.0, h: 18.0 });
            p.name(&g.name, RectF { x: r.x + 36.0 + TICK_W, w: r.w * 0.5, ..r }, &TextStyle { size: 13.0, color: ink(), ..TextStyle::default() });
        });
    }
}

/// The files as pictures with their names.
fn draw_grid(f: &Files, p: &mut Painter, area: RectF, a: &Around, hits: &mut Hits, place: u64) {
    let per_line = in_line(area, f);
    let w = area.w / per_line as f32;
    let tile_h = f.style().tile().1;
    // Larger ones need more to look like something.
    let kind = if f.style().size > 0 { LARGE } else { PICTURE };
    let (n, scroll) = (f.rows(), f.tab().scroll);
    p.push_clip(area);
    let first = (scroll / tile_h) as usize * per_line;
    let last = first + ((area.h / tile_h) as usize + 2) * per_line;
    for row in first..last.min(n) {
        let Some((name, e)) = f.drawn(row) else { continue };
        let to = RectF { x: (row % per_line) as f32 * w, y: (row / per_line) as f32 * tile_h, w, h: tile_h };
        let at = p.motion().glides_rect(motion::key((row_key(f, row, place), area.w.to_bits())), to, motion::USUAL);
        let r = RectF { x: area.x + to.x, y: area.y + to.y - scroll, ..to };
        let tile = r.inset(3.0);
        // To another place, and as large as it is to be: from its middle.
        let middle = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let m = Moved { by: (at.x + at.w / 2.0 - to.x - to.w / 2.0, at.y + at.h / 2.0 - to.y - to.h / 2.0), scale: at.h / to.h, about: middle, seen: 1.0 };
        p.moved(m, |p| {
            let on = f.is_picked(row);
            p.round_rect(tile, 6.0, line_fill(on, a.ptr.look(tile)));
            if on {
                p.round_rect_stroke(tile, 6.0, 1.5, p.theme.accent);
            }
            hits.push((tile.clipped(area), FileHit::Row(row)));
            let path = f.path_of(row);
            let at = RectF { x: tile.x + 8.0, y: tile.y + 8.0, w: tile.w - 16.0, h: tile.h - 42.0 };
            match path.as_ref().and_then(|path| a.icons.get(&format!("{kind}{}", path.display()))) {
                Some(bmp) => p.picture(&bmp, at),
                None => app_icon(p, a.icons, Some(&icon_key(path, name, e.is_dir())), RectF { x: at.x + (at.w - 40.0) / 2.0, y: at.y + (at.h - 40.0) / 2.0, w: 40.0, h: 40.0 }),
            }
            p.name(name, RectF { x: tile.x + 6.0, y: tile.bottom() - 28.0, w: tile.w - 12.0, h: 20.0 }, &TextStyle { size: 12.0, color: ink(), align: Align::Center, ..TextStyle::default() });
            if let Some(t) = f.tag_of(row) {
                let dot = RectF { x: tile.right() - 19.0, y: tile.y + 9.0, w: 11.0, h: 11.0 };
                p.round_rect(dot, 5.5, tag_colour(t));
                p.round_rect_stroke(dot, 5.5, 1.5, WHITE.at(0xD0));
            }
            // Left and right of the picture there is room to begin a box.
            for x in [tile.x, tile.right() - TICK_W] {
                hits.push((RectF { x, w: TICK_W, ..tile }.clipped(area), FileHit::Beside(row)));
            }
            let corner = RectF { x: tile.x + 6.0, y: tile.y + 6.0, w: TICK, h: TICK };
            if shows_tick(f, f.is_ticked(row), a.ptr.look(tile)) {
                tick(p, a.ptr, corner, f.is_ticked(row));
            }
            hits.push((around(corner).clipped(area), FileHit::Tick(row)));
        });
    }
    p.pop_clip();
    hits.extend(scrollbar(p, a.ptr, area, scroll, n.div_ceil(per_line) as f32 * tile_h).map(|(r, bar)| (r, FileHit::Scroll(bar))));
}

/// How large the picture of what is dragged is at most, and where in it the
/// pointer is: just below it.
pub const DRAGGED: (f32, f32) = (300.0, 72.0);
pub const DRAGGED_AT: (f32, f32) = (22.0, 66.0);

/// What is dragged: the first file with its icon, and how many there are.
pub fn draw_dragged(p: &mut Painter, icons: &Icons, first: &std::path::Path, is_dir: bool, n: usize) {
    const CARD: RectF = RectF { x: 6.0, y: 10.0, w: 0.0, h: 44.0 };
    let name = first.file_name().map_or_else(|| first.display().to_string(), |n| n.to_string_lossy().into_owned());
    let st = TextStyle { size: 13.0, weight: 600, color: ink(), ..TextStyle::default() };
    let small = TextStyle { size: 11.5, weight: 400, color: faint(0xB0), ..st };
    let more = if n > 1 { format!("and {} more", words::many(n - 1)) } else { String::new() };
    let w = (p.name_width(&name, &st).max(p.text_width(&more, &small)).ceil() + 1.0).min(DRAGGED.0 - 84.0);
    let card = RectF { w: w + 64.0, ..CARD };
    let (fill, edge) = if is_light() { (WHITE, BLACK.at(0x24)) } else { (crate::config::Rgba(0x2E, 0x2E, 0x2E, 0xFF), WHITE.at(0x2C)) };
    // Several lie on each other, two of them seen from behind.
    for back in (1..n.min(3)).rev() {
        let by = back as f32 * 4.0;
        let r = RectF { x: card.x + by, y: card.y + by, ..card };
        p.round_rect(r, 8.0, fill.at(0xE6));
        p.round_rect_stroke(r, 8.0, 1.0, edge);
    }
    p.round_rect(card, 8.0, fill.at(0xF4));
    p.round_rect_stroke(card, 8.0, 1.0, edge);
    let icon = RectF { x: card.x + 10.0, y: card.y + 7.0, w: 30.0, h: 30.0 };
    match icons.get_ready(&format!("{PICTURE}{}", first.display())) {
        Some(picture) => p.picture(&picture, icon),
        None => app_icon(p, icons, Some(&icon_key(Some(first.to_path_buf()), &name, is_dir)), icon),
    }
    let line = RectF { x: icon.right() + 10.0, w, ..card };
    if more.is_empty() {
        return p.name(&name, line, &st);
    }
    p.name(&name, RectF { y: card.y + 5.0, h: 18.0, ..line }, &st);
    p.text(&more, RectF { y: card.y + 22.0, h: 16.0, ..line }, &small);
    // How many, at the corner.
    let count = if n > 999 { "999+".into() } else { n.to_string() };
    let bold = TextStyle { size: 11.5, weight: 700, color: if is_light() { WHITE } else { BLACK }, align: Align::Center };
    let badge_w = (p.text_width(&count, &bold).ceil() + 12.0).max(20.0);
    let badge = RectF { x: card.right() - badge_w * 0.6, y: card.y - 9.0, w: badge_w, h: 20.0 };
    p.round_rect(badge, 10.0, p.theme.accent);
    p.text(&count, badge, &bold);
}

/// What is offered to another device on this network, or taken from it.
#[derive(Clone)]
pub struct Shared {
    pub url: String,
    /// The same as a code for a camera: which squares are dark.
    pub code: Vec<Vec<bool>>,
    pub files: usize,
    /// What has happened, the latest last.
    pub news: Vec<String>,
    /// What is on its way now.
    pub way: Arc<Way>,
    /// The last file that came from there.
    pub came: Option<PathBuf>,
    /// It goes on while one does something else: then it is seen below the list.
    pub hidden: bool,
    /// Something else was to be sent meanwhile.
    pub again: bool,
    pub since: std::time::Instant,
}

impl Shared {
    pub fn job(&self) -> Job {
        Job { title: self.way.words().unwrap_or_else(|| "Waiting for the other device".into()), progress: self.way.progress.clone(), copies: false, pauses: false, since: self.since }
    }
}

/// Said when one thing still goes on, and another was to be sent.
const GOES_ON: &str = "This still goes on. Stop it to send something else.";

/// The window for another device, over everything. Answers with its buttons: to
/// what has come, to go on out of sight, and to end it.
pub fn draw_shared(s: &Shared, p: &mut Painter, c: RectF, ptr: &Pointer) -> (Option<RectF>, RectF, RectF) {
    const QR: f32 = 232.0;
    let w = 560.0f32.min(c.w - 16.0);
    let r = RectF { x: c.x + (c.w - w) / 2.0, y: ((c.h - 340.0) * 0.4).max(12.0), w, h: 340.0 };
    p.over();
    sheet(p, r, R_CARD);
    p.text(if s.files > 0 { "Send to a phone or PC nearby" } else { "Get files from a phone or PC nearby" }, RectF { x: r.x + 24.0, y: r.y + 16.0, w: r.w - 48.0, h: 26.0 }, &TextStyle { size: 17.0, weight: 600, color: ink(), ..TextStyle::default() });
    // Dark on white in both themes, with the room around it that cameras need.
    let back = RectF { x: r.x + 24.0, y: r.y + 54.0, w: QR, h: QR };
    p.round_rect(back, 8.0, WHITE);
    let n = s.code.len().max(1) as f32;
    let one = ((QR - 24.0) / n).floor().max(1.0);
    let from = (back.x + (QR - one * n) / 2.0, back.y + (QR - one * n) / 2.0);
    for (y, row) in s.code.iter().enumerate() {
        // Squares beside each other are one: no lines show between them.
        let mut x = 0;
        while x < row.len() {
            let run = row[x..].iter().take_while(|d| **d == row[x]).count();
            if row[x] {
                p.round_rect(RectF { x: from.0 + x as f32 * one, y: from.1 + y as f32 * one, w: run as f32 * one, h: one }, 0.0, BLACK);
            }
            x += run;
        }
    }
    let t = RectF { x: back.right() + 22.0, w: r.right() - back.right() - 46.0, ..back };
    let small = TextStyle { size: 12.5, color: faint(0xB8), ..TextStyle::default() };
    let lines = ["Read this with the other device's camera,", "or type the address in its browser.", "Both have to be on the same network."];
    for (i, line) in lines.iter().enumerate() {
        p.text(line, RectF { y: t.y + i as f32 * 19.0, h: 18.0, ..t }, &small);
    }
    // In two lines: the key is long.
    let (host, key) = s.url.trim_end_matches('/').rsplit_once('/').unwrap_or((&s.url, ""));
    let st = TextStyle { size: 12.5, weight: 600, color: ink(), ..TextStyle::default() };
    p.name(&format!("{host}/"), RectF { y: t.y + 66.0, h: 18.0, ..t }, &st);
    p.name(key, RectF { y: t.y + 84.0, h: 18.0, ..t }, &TextStyle { size: 11.0, ..st });
    let mut y = t.y + 112.0;
    let now = s.way.words();
    if let Some(now) = &now {
        p.text(now, RectF { y, h: 18.0, ..t }, &TextStyle { color: ink(), ..small });
        let bar = RectF { y: y + 22.0, h: 4.0, ..t };
        p.round_rect(bar, 2.0, faint(0x20));
        p.round_rect(RectF { w: (bar.w * s.way.progress.part()).max(4.0), ..bar }, 2.0, p.theme.accent);
        y += 32.0;
    }
    let last: Vec<&String> = s.news.iter().rev().take(if now.is_some() { 2 } else { 3 }).collect();
    if last.is_empty() && now.is_none() {
        p.text("Nobody was here yet.", RectF { y, h: 18.0, ..t }, &small);
        // The first time Windows' firewall asks.
        p.text("If Windows asks, let PixelR through.", RectF { y: y + 19.0, h: 18.0, ..t }, &small);
        if s.files == 0 {
            p.text("What comes goes into Downloads.", RectF { y: y + 38.0, h: 18.0, ..t }, &small);
        }
    }
    for line in last.iter().rev() {
        p.text(line, RectF { y, h: 18.0, ..t }, &TextStyle { color: ink(), ..small });
        y += 19.0;
    }
    let faintly = TextStyle { size: 11.5, color: faint(0x90), ..small };
    if s.again {
        p.text_fit(GOES_ON, RectF { y: back.bottom() - 21.0, h: 17.0, ..t }, &TextStyle { color: ink(), ..faintly });
    } else {
        p.text_fit(if s.files > 0 { "Whoever has this address can take these files" } else { "Whoever has this address can send files here" }, RectF { y: back.bottom() - 38.0, h: 17.0, ..t }, &faintly);
        p.text("until you press Stop.", RectF { y: back.bottom() - 21.0, h: 17.0, ..t }, &faintly);
    }
    let at = r.bottom() - 28.0;
    let stop = button(p, ptr, r.right() - 24.0, at, "Stop", false);
    let hide = button(p, ptr, stop.x - 8.0, at, "Hide", false);
    let came = s.came.is_some().then(|| button(p, ptr, hide.x - 8.0, at, "Show what came", false));
    (came, hide, stop)
}

/// How far the sending to somebody far away is.
#[derive(Clone, PartialEq, Debug)]
pub enum Step {
    Begins,
    Waits,
    Goes { straight: bool },
    Gone,
    Arrived,
    Trouble(String),
}

/// What is offered to somebody far away.
#[derive(Clone)]
pub struct Sending {
    pub code: String,
    pub files: usize,
    pub progress: Arc<Progress>,
    pub step: Step,
    pub pace: Pace,
    /// It goes on while one does something else: then it is seen below the list.
    pub hidden: bool,
    /// Something else was to be sent meanwhile.
    pub again: bool,
    pub since: std::time::Instant,
    /// Everybody who has come for it.
    pub each: Vec<Each>,
    /// It was cut off, and goes on with the same code.
    pub goes_on: bool,
}

/// One of those who get it.
#[derive(Clone)]
pub struct Each {
    pub seen: Seen,
    pub pace: Pace,
}

impl Each {
    fn is_at_it(&self) -> bool {
        self.seen.is_there && !self.seen.has_all && !self.seen.paused && !self.seen.rests
    }

    fn says(&self, total: u64) -> String {
        let far = format!("{} of {}", words::size(self.seen.done.min(total)), words::size(total));
        match self.pace.left(total) {
            _ if self.seen.has_all => "Has everything".into(),
            _ if self.seen.paused => format!("{far} · Paused"),
            _ if self.seen.rests => format!("{far} · Paused by them"),
            _ if !self.seen.is_there => format!("{far} · the line is gone, it is tried again"),
            Some(left) => format!("{far} · {} left", words::duration(left.max(60))),
            None => far,
        }
    }
}

impl Sending {
    pub fn begins(code: String, files: usize, progress: Arc<Progress>) -> Sending {
        Sending { code, files, progress, step: Step::Begins, pace: Pace::default(), hidden: false, again: false, since: std::time::Instant::now(), each: Vec::new(), goes_on: false }
    }

    /// How far everybody is now: from that comes how fast it goes.
    pub fn see(&mut self, now: std::time::Instant, all: Vec<Seen>) {
        let before = std::mem::take(&mut self.each);
        let pace_of = |s: &Seen| before.iter().find(|e| e.seen.number == s.number).map(|e| e.pace.clone()).unwrap_or_default();
        let next = |seen: Seen| {
            let mut pace = pace_of(&seen);
            pace.see(now, seen.done);
            Each { seen, pace }
        };
        self.each = all.into_iter().map(next).collect();
        match &self.each[..] {
            [one] => self.pace = one.pace.clone(),
            _ => self.pace.see(now, self.progress.done.load(Ordering::Relaxed)),
        }
    }

    /// Bytes in a second, to all of them together.
    fn speed(&self) -> Option<u64> {
        if self.each.len() < 2 {
            return self.pace.speed();
        }
        let all: u64 = self.each.iter().filter(|e| e.is_at_it()).filter_map(|e| e.pace.speed()).sum();
        (all > 0).then_some(all)
    }

    /// Those who have a line of their own: nobody, as long as only one has come, and
    /// that one wasn't paused by itself: then its button is there.
    /// Those who are at it go before those who may come back, and before those
    /// who have it all.
    pub fn lines_of_each(&self, room: usize) -> Vec<&Each> {
        let alone = self.each.len() == 1 && (self.is_paused() || !self.each[0].seen.paused);
        let mut all: Vec<&Each> = self.each.iter().filter(|_| !alone).collect();
        all.sort_by_key(|e| (e.seen.has_all, !e.seen.is_there, std::cmp::Reverse(e.seen.number)));
        all.truncate(room);
        all.sort_by_key(|e| e.seen.number);
        all
    }

    /// What it is, and how far, for where there is no window.
    pub fn in_short(&self) -> (String, String) {
        (format!("Sending {}", words::count(self.files, "file", "files")), self.lines().0)
    }

    pub fn job(&self) -> Job {
        let what = words::count(self.files, "file", "files");
        let title = match (&self.step, self.speed()) {
            _ if self.is_paused() => format!("Sending {what} · Paused"),
            (Step::Goes { .. }, Some(speed)) => format!("Sending {what} · {}", words::rate(speed)),
            (Step::Arrived, _) => "They have everything.".into(),
            _ => format!("Sending {what}"),
        };
        Job { title, progress: self.progress.clone(), copies: false, pauses: self.can_pause(), since: self.since }
    }

    /// Not once it is over, and not before it can begin.
    fn can_pause(&self) -> bool {
        matches!(self.step, Step::Waits | Step::Goes { .. } | Step::Gone)
    }

    /// Everybody who is there rests, whoever wanted that.
    fn all_rest(&self) -> bool {
        let mut there = self.each.iter().filter(|e| e.seen.is_there && !e.seen.has_all).peekable();
        there.peek().is_some() && there.all(|e| !e.is_at_it())
    }

    /// Nothing goes to anybody now, as that is wanted here.
    pub fn is_paused(&self) -> bool {
        self.can_pause() && self.progress.paused.load(Ordering::Relaxed)
    }

    /// What goes on, and what there is to know about it.
    fn lines(&self) -> (String, String) {
        let total = self.progress.total.load(Ordering::Relaxed);
        let done = self.progress.done.load(Ordering::Relaxed).min(total);
        let first = match &self.step {
            Step::Begins => "Getting ready…".into(),
            _ if self.is_paused() => "Paused".into(),
            Step::Goes { .. } if matches!(&self.each[..], [one] if one.seen.rests && !one.seen.paused) => "Paused by them".into(),
            _ if self.can_pause() && self.all_rest() => "Paused".into(),
            Step::Waits => "Waiting for them".into(),
            Step::Goes { .. } => match (self.speed(), self.left(total)) {
                (Some(speed), Some(left)) => format!("{} · {} left", words::rate(speed), words::duration(left.max(60))),
                _ => "It begins".into(),
            },
            Step::Gone => "The line is gone. It goes on by itself.".into(),
            Step::Arrived => "They have everything.".into(),
            Step::Trouble(why) => why.clone(),
        };
        let second = match &self.step {
            Step::Goes { straight: true } => format!("{} of {} · straight to their PC", words::size(done), words::size(total)),
            Step::Goes { straight: false } => format!("{} of {} · through a relay, so it is slower", words::size(done), words::size(total)),
            Step::Gone => format!("{} of {}", words::size(done), words::size(total)),
            // It goes on from there.
            Step::Begins | Step::Waits if done > 0 => format!("{} of {}", words::size(done), words::size(total)),
            _ => format!("{} · {}", words::count(self.files, "file", "files"), words::size(total)),
        };
        (first, second)
    }

    /// In seconds, until the last of them has it.
    fn left(&self, total: u64) -> Option<u64> {
        if self.each.len() > 1 { self.each.iter().filter(|e| e.is_at_it()).filter_map(|e| e.pace.left(total)).max() } else { self.pace.left(total) }
    }

    /// The first line, when each has one of its own below.
    fn to_how_many(&self) -> String {
        let n = self.each.iter().filter(|e| e.is_at_it()).count();
        match (&self.step, self.speed()) {
            _ if self.is_paused() || self.all_rest() => self.lines().0,
            (Step::Goes { .. }, Some(speed)) if n > 0 => format!("{} to {}", words::rate(speed), words::count(n, "PC", "PCs")),
            _ => self.lines().0,
        }
    }
}

/// What can be pressed in the window for somebody far away.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SendHit {
    /// The code, onto the clipboard.
    Copy,
    /// It goes on out of sight.
    Hide,
    Stop,
    /// For the PC with this number, or for all: it rests, or goes on.
    Pause(Option<usize>, bool),
    /// The PC with this number gets nothing more.
    TurnAway(usize),
}

/// The window for somebody far away. Answers with its buttons.
pub fn draw_sending(s: &Sending, p: &mut Painter, c: RectF, ptr: &Pointer) -> Vec<(RectF, SendHit)> {
    let mut hits = Vec::new();
    const H: f32 = 316.0;
    /// The bar and the line below it, where there is one PC; and a line of its own for each.
    const ONE_H: f32 = 28.0;
    const EACH_H: f32 = 36.0;
    let each = s.lines_of_each((((c.h - 24.0 - H + ONE_H) / EACH_H) as usize).clamp(1, 4));
    let h = H + if each.is_empty() { 0.0 } else { each.len() as f32 * EACH_H - ONE_H };
    let w = 500.0f32.min(c.w - 16.0);
    let r = RectF { x: c.x + (c.w - w) / 2.0, y: ((c.h - h) * 0.4).max(12.0), w, h };
    p.over();
    sheet(p, r, R_CARD);
    let t = RectF { x: r.x + 24.0, w: r.w - 48.0, ..r };
    let small = TextStyle { size: 12.5, color: faint(0xB8), ..TextStyle::default() };
    p.text("Send to someone far away", RectF { y: r.y + 16.0, h: 26.0, ..t }, &TextStyle { size: 17.0, weight: 600, color: ink(), ..TextStyle::default() });
    let how = if s.goes_on { "Their PixelR goes on by itself. If it was closed, they press Go on there." } else { "They press Get in their PixelR, then From someone far away, and type this." };
    p.text_fit(how, RectF { y: r.y + 44.0, h: 18.0, ..t }, &small);
    let b = RectF { y: r.y + 72.0, h: 54.0, ..t };
    p.round_rect(b, R_CARD, faint(0x0E));
    p.name(&s.code, b, &TextStyle { size: 25.0, weight: 600, color: ink(), align: Align::Center });
    let copy = button(p, ptr, t.right(), b.bottom() + 24.0, "Copy the code", false);
    let y = b.bottom() + 48.0;
    let bad = matches!(s.step, Step::Trouble(_));
    let bold = TextStyle { size: 14.5, weight: 600, color: if bad { WRONG } else { ink() }, ..TextStyle::default() };
    let bar = |p: &mut Painter, w: f32, y: f32, part: Option<f32>| {
        let bar = RectF { y, h: 5.0, w, ..t };
        p.round_rect(bar, 2.5, faint(0x20));
        if let Some(part) = part {
            p.round_rect(RectF { w: (bar.w * part).max(5.0), ..bar }, 2.5, p.theme.accent);
        }
    };
    if each.is_empty() {
        let (first, second) = s.lines();
        p.text(&first, RectF { y, h: 22.0, ..t }, &bold);
        let shows = matches!(s.step, Step::Goes { .. } | Step::Gone | Step::Arrived) || s.progress.done.load(Ordering::Relaxed) > 0;
        bar(p, t.w, y + 27.0, shows.then(|| s.progress.part()));
        p.text_fit(&second, RectF { y: y + 36.0, h: 18.0, ..t }, &small);
    } else {
        p.text(&s.to_how_many(), RectF { y, h: 22.0, ..t }, &bold);
        let total = s.progress.total.load(Ordering::Relaxed);
        /// Two small buttons at the end of each line.
        const BOTH: f32 = 62.0;
        for (i, e) in each.into_iter().enumerate() {
            let line = RectF { y: y + 26.0 + i as f32 * EACH_H, h: 18.0, w: t.w - BOTH, ..t };
            // Whoever has everything needs neither.
            if !e.seen.has_all && s.can_pause() {
                let (number, paused) = (e.seen.number, e.seen.paused);
                let one = RectF { x: t.right() - 54.0, y: line.y - 1.0, w: 26.0, h: 26.0 };
                for (r, glyph, hit) in [(one, if paused { '\u{E768}' } else { '\u{E769}' }, SendHit::Pause(Some(number), !paused)), (RectF { x: one.x + 28.0, ..one }, '\u{E711}', SendHit::TurnAway(number))] {
                    p.round_rect(r, R_CONTROL, line_fill(false, ptr.look(r)));
                    p.icon(glyph, r, 12.0, if paused && r.x == one.x { p.theme.accent } else { ink() });
                    hits.push((r, hit));
                }
            }
            let label = format!("PC {}", e.seen.number);
            let own = TextStyle { weight: 600, color: ink(), ..small };
            let w = p.text_width(&label, &own).ceil() + 8.0;
            p.text(&label, RectF { w, ..line }, &own);
            p.text_fit(&e.says(total), RectF { x: line.x + w, w: line.w - w, ..line }, &TextStyle { align: Align::Right, ..small });
            bar(p, line.w, line.bottom() + 3.0, Some(if total == 0 { 1.0 } else { (e.seen.done as f64 / total as f64).min(1.0) as f32 }));
        }
    }
    let faintly = TextStyle { size: 11.5, color: faint(0x90), ..small };
    let end = button(p, ptr, t.right(), r.bottom() - 28.0, if s.step == Step::Arrived { "Close" } else { "Stop" }, false);
    let mut left = end.x;
    if s.can_pause() {
        let on = !s.is_paused();
        let rest = button(p, ptr, left - 8.0, r.bottom() - 28.0, if on { "Pause" } else { "Go on" }, false);
        hits.push((rest, SendHit::Pause(None, on)));
        left = rest.x;
    }
    let hide = button(p, ptr, left - 8.0, r.bottom() - 28.0, "Hide", false);
    if s.again {
        p.text_fit(GOES_ON, RectF { y: r.bottom() - 84.0, h: 17.0, ..t }, &TextStyle { color: ink(), ..faintly });
    } else {
        p.text_fit("You can close PixelR: this goes on, with an icon by the clock.", RectF { y: r.bottom() - 84.0, h: 17.0, ..t }, &faintly);
    }
    p.text_fit("Whoever has the code can take these files.", RectF { y: r.bottom() - 67.0, h: 17.0, ..t }, &faintly);
    hits.extend([(copy, SendHit::Copy), (hide, SendHit::Hide), (end, SendHit::Stop)]);
    hits
}

/// How high the line about something that was cut off is, and the room below it.
pub const CUT_OFF_H: f32 = 54.0;
pub const CUT_OFF_GAP: f32 = 8.0;

/// Something that was on its way when PixelR ended. Answers with its buttons: to
/// go on, and to give it up.
pub fn draw_cut_off(n: &Note, p: &mut Painter, r: RectF, ptr: &Pointer) -> [RectF; 2] {
    card(p, r);
    p.icon(if n.sends { '\u{E898}' } else { '\u{E896}' }, RectF { x: r.x + 14.0, w: 24.0, ..r }, 18.0, p.theme.accent);
    let cy = r.y + r.h / 2.0;
    let no = button(p, ptr, r.right() - 12.0, cy, if n.sends { "Forget it" } else { "Delete it" }, false);
    let go = button(p, ptr, no.x - 8.0, cy, "Go on", false);
    p.round_rect_stroke(go, R_CONTROL, 1.5, p.theme.accent);
    let words = RectF { x: r.x + 52.0, w: (go.x - r.x - 64.0).max(0.0), ..r };
    let name = crate::lang::named(&n.name);
    let what = match (n.sends, n.more) {
        (true, 0) => format!("{name} was being sent"),
        (true, more) => format!("{name} and {more} more were being sent"),
        (false, 0) => format!("{name} was on its way here"),
        (false, more) => format!("{name} and {more} more were on their way here"),
    };
    p.text_fit(&what, RectF { y: r.y + 8.0, h: 20.0, ..words }, &TextStyle { size: 13.5, weight: 600, color: ink(), ..TextStyle::default() });
    let far = if n.sends { format!("{}% has arrived · the code stays the same", n.percent()) } else { format!("{}% is here · no code is needed", n.percent()) };
    p.text_fit(&far, RectF { y: r.y + 28.0, h: 18.0, ..words }, &TextStyle { size: 12.5, color: faint(0xB8), ..TextStyle::default() });
    [go, no]
}

/// What can be pressed in the preview.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PeekHit {
    /// No preview any more.
    Close,
    Play,
    Mute,
    /// The line of its length.
    Seek(RectF),
    /// Another page, before or behind this one.
    Page { to: usize, next: bool },
}

/// The room in the preview's card.
fn peek_room(r: RectF) -> RectF {
    RectF { y: 14.0, h: r.h - 28.0, ..r }.inset(14.0)
}

/// Where the lines or the picture are, below what is said about the file.
pub fn peek_rest(r: RectF, peek: &Peek) -> RectF {
    let inner = peek_room(r);
    let y = inner.y + 34.0 + 17.0 * peek.facts.len() as f32;
    let foot = if peek.pages.is_some_and(|p| p.1 > 1) { 36.0 } else { 0.0 };
    RectF { y, h: (inner.bottom() - y - foot).max(0.0), ..inner }
}

/// How far the lines can be scrolled.
pub fn peek_most(r: RectF, peek: &Peek) -> f32 {
    (peek.lines.len() as f32 * CODE_H - peek_rest(r, peek).h).max(0.0)
}

const CODE_H: f32 = 15.0;

fn shade_colour(s: Shade) -> crate::config::Rgba {
    use crate::config::Rgba;
    let (dark, light) = match s {
        Shade::Word => (Rgba(0x82, 0xB4, 0xFF, 0xFF), Rgba(0x1D, 0x5B, 0xBF, 0xFF)),
        Shade::Text => (Rgba(0x9A, 0xD9, 0x9A, 0xFF), Rgba(0x2A, 0x76, 0x2E, 0xFF)),
        Shade::Number => (Rgba(0xF2, 0xB4, 0x7C, 0xFF), Rgba(0xA9, 0x4A, 0x16, 0xFF)),
        Shade::Note => (Rgba(0x8E, 0x93, 0x9C, 0xFF), Rgba(0x6B, 0x70, 0x78, 0xFF)),
        Shade::Name => (Rgba(0xD6, 0xB3, 0xFF, 0xFF), Rgba(0x74, 0x3A, 0xAE, 0xFF)),
    };
    if crate::ui::controls::is_light() { light } else { dark }
}

/// Where a film is shown in the preview, and what it is played with below.
pub fn screen(r: RectF, peek: &Peek) -> (RectF, RectF) {
    const BELOW: f32 = 58.0;
    let inner = peek_room(r);
    let y = inner.y + 34.0 + 17.0 * peek.facts.len() as f32;
    let h = (inner.bottom() - y - BELOW).clamp(0.0, inner.w * 0.75);
    (RectF { y, h, ..inner }, RectF { y: y + h + 8.0, h: BELOW - 8.0, ..inner })
}

/// "3:07", "1:02:45".
fn clock(seconds: f32) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

fn draw_player(p: &mut Painter, r: RectF, peek: &Peek, playing: Option<Playing>, picture: Option<&ID2D1Bitmap1>, ptr: &Pointer, hits: &mut Vec<(RectF, PeekHit)>) {
    let (screen, below) = screen(r, peek);
    // While it plays, the film lies over this.
    if let Some(bmp) = picture {
        p.picture(bmp, screen);
    } else {
        p.round_rect(screen, R_CONTROL, faint(0x0C));
        p.icon(if Genre::of(&peek.name, false) == Genre::Video { '\u{E8B2}' } else { '\u{E8D6}' }, screen, 44.0, faint(0x70));
    }
    let now = playing.unwrap_or_default();
    let play = RectF { w: 36.0, h: 36.0, ..below };
    p.round_rect(play, 18.0, p.theme.accent.at(match ptr.look(play) { Look::Idle => 0xFF, Look::Hover => 0xE0, Look::Pressed => 0xA8 }));
    p.icon(if now.on { '\u{E769}' } else { '\u{E768}' }, play, 15.0, if is_light() { WHITE } else { BLACK });
    hits.push((play, PeekHit::Play));
    let mute = RectF { x: below.right() - 32.0, y: below.y + 2.0, w: 32.0, h: 32.0 };
    p.round_rect(mute, R_CONTROL, line_fill(false, ptr.look(mute)));
    p.icon(if now.muted { '\u{E74F}' } else { '\u{E767}' }, mute, 14.0, if playing.is_some() { ink() } else { faint(0x60) });
    if playing.is_some() {
        hits.push((mute, PeekHit::Mute));
    }
    let line = RectF { x: play.right() + 12.0, y: below.y, w: mute.x - play.right() - 20.0, h: 26.0 };
    let bar = RectF { y: line.y + 11.0, h: 4.0, ..line };
    let part = if now.all > 0.0 { (now.at / now.all).clamp(0.0, 1.0) } else { 0.0 };
    p.round_rect(bar, 2.0, faint(0x28));
    p.round_rect(RectF { w: bar.w * part, ..bar }, 2.0, p.theme.accent);
    if now.all > 0.0 {
        let x = bar.x + bar.w * part;
        p.round_rect(RectF { x: x - 5.0, y: bar.y - 3.0, w: 10.0, h: 10.0 }, 5.0, p.theme.accent);
        hits.push((line, PeekHit::Seek(line)));
        let st = TextStyle { size: 11.5, color: faint(0xA8), ..TextStyle::default() };
        let times = RectF { y: line.y + 22.0, h: 16.0, ..line };
        p.text(&clock(now.at), times, &st);
        p.text(&clock(now.all), times, &TextStyle { align: Align::Right, ..st });
    }
}

/// What is chosen, seen from inside.
pub fn draw_peek(p: &mut Painter, r: RectF, (peek, from): (Option<&Peek>, f32), picture: Option<&ID2D1Bitmap1>, playing: Option<Playing>, ptr: &Pointer, hits: &mut Vec<(RectF, PeekHit)>) {
    let whole = r;
    card(p, RectF { y: 14.0, h: r.h - 28.0, ..r });
    let inner = peek_room(r);
    let small = TextStyle { size: 12.0, color: faint(0xA8), ..TextStyle::default() };
    let x = RectF { x: r.right() - 34.0, y: 20.0, w: 28.0, h: 28.0 };
    p.round_rect(x, R_CONTROL, line_fill(false, ptr.look(x)));
    p.icon('\u{E711}', x, 10.0, faint(0xC8));
    hits.push((x, PeekHit::Close));
    let Some(peek) = peek else {
        return p.text("Choose a file to see it here", RectF { y: inner.y + 24.0, h: 60.0, ..inner }, &TextStyle { align: Align::Center, ..small });
    };
    p.name(&peek.name, RectF { h: 22.0, w: inner.w - 24.0, ..inner }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
    let mut y = inner.y + 24.0;
    for fact in &peek.facts {
        p.text(fact, RectF { y, h: 17.0, ..inner }, &small);
        y += 17.0;
    }
    if peek.plays {
        return draw_player(p, whole, peek, playing, picture, ptr, hits);
    }
    let rest = peek_rest(r, peek);
    if let Some((at, of)) = peek.pages.filter(|p| p.1 > 1) {
        draw_pages(p, RectF { y: inner.bottom() - 30.0, h: 30.0, ..inner }, (at, of), ptr, hits);
    }
    if let Some(bmp) = picture {
        return p.picture(bmp, RectF { h: rest.h.min(rest.w * 1.45), ..rest });
    }
    let st = TextStyle { size: 11.5, color: faint(0xD0), ..TextStyle::default() };
    // Code has numbers before its lines.
    let numbers = if peek.colours.is_empty() { 0.0 } else { 14.0 + 6.5 * peek.lines.len().max(10).ilog10() as f32 + 6.5 };
    p.push_clip(rest);
    let first = (from / CODE_H) as usize;
    for (i, line) in peek.lines.iter().enumerate().skip(first).take((rest.h / CODE_H) as usize + 2) {
        let at = RectF { y: rest.y + i as f32 * CODE_H - from, h: CODE_H, ..rest };
        if numbers == 0.0 {
            p.code(line, at, &st);
            continue;
        }
        p.code(&(i + 1).to_string(), RectF { w: numbers - 12.0, ..at }, &TextStyle { color: faint(0x58), align: Align::Right, ..st });
        let pieces = peek.colours.get(i).into_iter().flatten().map(|(at, n, shade)| (*at, *n, shade_colour(*shade)));
        p.coloured(line, RectF { x: at.x + numbers, w: (at.w - numbers).max(0.0), ..at }, &st, pieces);
    }
    p.pop_clip();
    let most = peek_most(r, peek);
    if most > 0.0 {
        let h = (rest.h * rest.h / (rest.h + most)).max(24.0);
        p.round_rect(RectF { x: rest.right() + 5.0, y: rest.y + (rest.h - h) * (from / most).clamp(0.0, 1.0), w: 3.0, h }, 1.5, faint(0x40));
    }
}

/// Which page it is, between two buttons that turn it.
fn draw_pages(p: &mut Painter, r: RectF, (at, of): (usize, usize), ptr: &Pointer, hits: &mut Vec<(RectF, PeekHit)>) {
    const SIDE: f32 = 32.0;
    let middle = r.x + r.w / 2.0;
    for (x, glyph, to) in [(middle - 74.0, '\u{E76B}', at.checked_sub(1)), (middle + 74.0 - SIDE, '\u{E76C}', Some(at + 1).filter(|n| *n < of))] {
        let b = RectF { x, y: r.y, w: SIDE, h: r.h };
        glyph_button(p, ptr, b, glyph, to.is_some());
        hits.extend(to.map(|to| (b, PeekHit::Page { to, next: to > at })));
    }
    p.text(&format!("{} of {of}", at + 1), RectF { x: middle - 42.0, w: 84.0, ..r }, &TextStyle { size: 12.5, color: faint(0xC8), align: Align::Center, ..TextStyle::default() });
}

/// How many there are and how many are chosen, or how far a job is.
fn draw_foot(f: &Files, p: &mut Painter, r: RectF, a: &Around, hits: &mut Hits) {
    let small = TextStyle { size: 12.0, color: faint(0xA8), ..TextStyle::default() };
    let mut right = r.right();
    if let Some(job) = a.job.filter(|j| j.is_slow()) {
        let b = button(p, a.ptr, r.right(), r.y + r.h / 2.0 - 1.0, "Stop", false);
        hits.push((b, FileHit::StopJob));
        let b = if job.pauses {
            let rest = button(p, a.ptr, b.x - 6.0, r.y + r.h / 2.0 - 1.0, if job.progress.paused.load(Ordering::Relaxed) { "Go on" } else { "Pause" }, false);
            hits.push((rest, FileHit::PauseJob));
            rest
        } else {
            b
        };
        let bar = RectF { x: b.x - 172.0, y: r.y + r.h / 2.0 - 3.0, w: 160.0, h: 4.0 };
        p.round_rect(bar, 2.0, faint(0x20));
        let part = p.motion().glides(motion::key(("job", job.title.len())), job.progress.part(), motion::USUAL);
        p.round_rect(RectF { w: (bar.w * part).max(4.0), ..bar }, 2.0, p.theme.accent);
        p.text(&job.title, RectF { x: bar.x - 260.0, w: 250.0, ..r }, &TextStyle { align: Align::Right, ..small });
        hits.push((RectF { x: bar.x - 260.0, w: 250.0 + bar.w + 10.0, ..r }, FileHit::Job));
        right = bar.x - 260.0;
    }
    let (n, chosen) = (f.count(), f.tab().picked.len());
    let size: u64 = if chosen == 0 { 0 } else { (0..f.rows()).filter(|r| f.is_picked(*r)).filter_map(|r| f.entry(r)).map(|(_, e)| e.size).sum() };
    if matches!(f.tab().place, Place::Same(_)) && !f.shows_found() && !f.tab().list.heads.is_empty() && chosen == 0 {
        let b = button(p, a.ptr, right, r.y + r.h / 2.0 - 1.0, "Choose all but one of each", false);
        hits.push((b, FileHit::Cmd(Cmd::PickDoubles)));
        right = b.x;
    }
    let mut words = if f.is_home() { String::new() } else { words::count(n, "item", "items") };
    if chosen > 0 {
        words = format!("{words} · {chosen} chosen{}", if size > 0 { format!(", {}", words::size(size)) } else { String::new() });
    }
    if let Some((all, _, more)) = f.measured().filter(|_| chosen == 0) {
        words = format!("{words} · {}{}", words::size(all), if more { " so far" } else { "" });
    }
    if matches!(f.tab().place, Place::Same(_)) && !f.shows_found() && chosen == 0 && !f.tab().list.heads.is_empty() {
        words = format!("{words} · {} can be won back", words::size(super::same::waste(&f.tab().list)));
        if f.tab().finding {
            words.push_str(" · Comparing…");
        } else if f.tab().list.part {
            words.push_str(" · It was stopped.");
        }
    }
    if matches!(f.tab().place, Place::Map(_)) && !f.shows_found() && chosen == 0 {
        if f.tab().list.before {
            words.push_str(" · As it was the last time");
        } else if f.tab().list.part {
            words.push_str(" · It was stopped.");
        }
    }
    if let Some(n) = f.reading.filter(|_| f.shows_found()) {
        words = format!("{words} · {}", still_reading(n));
    }
    if let Some(marks) = f.marks.as_ref().filter(|_| chosen == 0) {
        let n = |m: Mark| marks.values().filter(|v| **v == m).count();
        let all = [Mark::Only, Mark::Newer, Mark::Older, Mark::Differs].map(|m| (n(m), m.words())).into_iter().filter(|(n, _)| *n > 0).map(|(n, w)| format!("{n} {w}")).collect::<Vec<_>>();
        words = if n(Mark::Looking) > 0 { "Comparing…".into() } else if all.is_empty() { "Both have the same".into() } else { all.join(" · ") };
        if marks.values().any(|m| m.is_news()) {
            let b = button(p, a.ptr, right, r.y + r.h / 2.0 - 1.0, "Choose what is new here", false);
            hits.push((b, FileHit::Cmd(Cmd::PickNews)));
            right = b.x;
        }
    }
    let words = a.trouble.map_or(words, str::to_string);
    p.text(&words, RectF { x: r.x + 6.0, w: (right - r.x - 12.0).max(0.0), ..r }, &small);
}

/// Said while the drives are read for the first time.
fn still_reading(names: usize) -> String {
    format!("Still reading your drives, only this once: {} names so far", words::many(names))
}

fn draw_menu(f: &Files, p: &mut Painter, c: RectF, at: (f32, f32), a: &Around, hits: &mut Hits) {
    const DOTS_H: f32 = 36.0;
    hits.push((RectF { x: 0.0, y: 0.0, w: c.right() + 100.0, h: c.h }, FileHit::CloseMenu));
    let all = menu::lines(&offers(f, a.two), f.part);
    let is_part = matches!(all.first(), Some(Line::Back(_)));
    // Files on a drive can have a colour.
    let chosen = f.chosen();
    let colours = if is_part || chosen.is_empty() || matches!(f.tab().place, Place::Inside { .. }) && !f.is_scattered() { 0.0 } else { DOTS_H };
    // In a low window the lines move closer: all of them are to be seen.
    let item_h = ((c.h - 24.0 - colours) / all.len().max(1) as f32).min(31.0);
    let (w, h) = (226.0, all.len() as f32 * item_h + 8.0 + colours);
    let r = RectF { x: at.0.min(c.right() - w).max(8.0), y: at.1.min(c.h - h - 8.0).max(8.0), w, h };
    p.over();
    let about = (at.0.clamp(r.x, r.right()), at.1.clamp(r.y, r.bottom()));
    let key = motion::key(("menu", at.0.to_bits(), at.1.to_bits()));
    controls::pops(p, key, about, |p| {
        sheet(p, r, 8.0);
        if colours > 0.0 {
            let on = (0..f.rows()).find(|r| f.is_picked(*r)).and_then(|r| f.tag_of(r));
            dots(p, a, r.x + 10.0, r.y + h - DOTS_H + 1.0, on, |t| FileHit::Cmd(Cmd::Tag((on != Some(t)).then_some(t))), hits);
            hairline(p, r.x + 8.0, r.y + h - colours - 2.0, r.w - 16.0);
        }
        let st = TextStyle { size: 13.0, color: ink(), ..TextStyle::default() };
        // What stands one step behind comes from the right, and the whole menu back from the left.
        let part = p.motion().appears(motion::key(("part", key, f.part.map(|p| p as u8))), motion::SOON);
        let from = if p.motion().appears(key, motion::SOON) < 1.0 { 0.0 } else if is_part { 22.0 } else { -22.0 };
        p.push_clip(r);
        p.moved(Moved::coming(part, (from, 0.0)), |p| {
            for (i, line) in all.into_iter().enumerate() {
                let row = RectF { x: r.x + 4.0, y: r.y + 4.0 + i as f32 * item_h, w: r.w - 8.0, h: item_h };
                p.round_rect(row, R_CONTROL, line_fill(false, a.ptr.look(row)));
                let words = RectF { x: row.x + 12.0, w: row.w - 20.0, ..row };
                let hit = match line {
                    Line::Do(cmd, label) => {
                        p.text_fit(label, words, &st);
                        FileHit::Cmd(cmd)
                    }
                    Line::Open(part) => {
                        p.text_fit(part.words(), RectF { w: words.w - 18.0, ..words }, &st);
                        p.icon('\u{E76C}', RectF { x: row.right() - 24.0, w: 16.0, ..row }, 9.0, faint(0x98));
                        FileHit::Part(Some(part))
                    }
                    Line::Back(part) => {
                        p.icon('\u{E76B}', RectF { x: row.x + 8.0, w: 16.0, ..row }, 9.0, faint(0xB0));
                        p.text_fit(part.words(), RectF { x: words.x + 18.0, w: words.w - 18.0, ..words }, &TextStyle { weight: 600, ..st });
                        FileHit::Part(None)
                    }
                };
                hits.push((row, hit));
            }
        });
        p.pop_clip();
    });
}

/// A question in the middle, over everything else.
fn draw_ask(f: &Files, p: &mut Painter, c: RectF, a: &Around, hits: &mut Hits) {
    let Some(ask) = &f.ask else { return };
    let key = motion::key(("ask", std::mem::discriminant(&ask.what)));
    controls::pops(p, key, (c.x + c.w / 2.0, c.h * 0.4), |p| draw_question(f, ask, p, c, a, hits));
}

fn draw_question(f: &Files, ask: &super::view::Ask, p: &mut Painter, c: RectF, a: &Around, hits: &mut Hits) {
    hits.push((RectF { x: 0.0, y: 0.0, w: c.right() + 100.0, h: c.h }, FileHit::CloseMenu));
    let (title, yes) = match &ask.what {
        Asked::Rename(_) => ("Rename", "Rename"),
        Asked::NewFolder(_) => ("New folder", "Make it"),
        Asked::NewFile(_) => ("New file", "Make it"),
        Asked::Password { .. } => ("This archive needs a password", "Unpack"),
        Asked::Pack { .. } => ("Pack", "Pack"),
        Asked::RenameMany(_) => ("New names", "Rename"),
        Asked::Delete(_) => ("Delete for good?", "Delete"),
        Asked::Convert(_) => ("Convert", "Convert"),
        Asked::Free(_) => ("Unpack and use the archive up?", "Unpack"),
        Asked::SignIn(_) => ("Who are you on this server?", "Sign in"),
        Asked::ServerFolder(_) => ("New folder", "Make it"),
        Asked::ServerRename(..) => ("Rename", "Rename"),
        Asked::ServerDelete(..) => ("Delete for good?", "Delete"),
        Asked::Connect(_) => ("Add a server or a cloud drive", "Add"),
        Asked::Code(_) => ("Get files with a code", "Get them"),
        Asked::Sync { .. } => ("Keep these two in sync?", "Start"),
        Asked::Replace(_) => ("Replace it?", "Replace"),
        Asked::Trust { .. } => ("Is this the right server?", "Connect"),
        Asked::Gather { .. } => ("New folder with these", "Make it"),
        Asked::To { way: ops::Way::Copy, .. } => ("Copy to", "Another folder…"),
        Asked::To { way: ops::Way::Move, .. } => ("Move to", "Another folder…"),
        Asked::To { way: ops::Way::Link, .. } => ("Where is the link to be?", "Another folder…"),
        Asked::Sum { .. } => ("Checksum", "Copy it"),
        Asked::EmptyBin { .. } => ("Empty the Recycle Bin?", "Empty it"),
    };
    let folders = if let Asked::To { .. } = ask.what { to_choose(f, a) } else { Vec::new() };
    let (w, more) = match (&ask.what, &ask.plan) {
        (_, Some(_)) => (520.0, 208.0),
        (Asked::RenameMany(_), _) => (460.0, 124.0),
        (Asked::Convert(_), _) => (500.0, 62.0),
        (Asked::Free(_), _) => (470.0, 34.0),
        (Asked::SignIn(_), _) => (420.0, 86.0),
        (Asked::Connect(_), _) => (500.0, 126.0),
        (Asked::Code(_), _) => (460.0, 78.0),
        (Asked::Sync { .. }, _) => sync_draw::ASK,
        (Asked::Trust { .. }, _) => (540.0, 62.0),
        (Asked::To { .. }, _) => (460.0, folders.len() as f32 * INTO_H - 22.0),
        (Asked::Sum { .. }, _) => (560.0, 96.0),
        _ => (400.0, 0.0),
    };
    let w = f32::min(w, c.w - 16.0);
    let r = RectF { x: c.x + (c.w - w) / 2.0, y: ((c.h - 168.0 - more) * 0.4).max(20.0), w, h: 168.0 + more };
    p.over();
    sheet(p, r, 8.0);
    p.text(title, RectF { x: r.x + 20.0, y: r.y + 16.0, w: r.w - 40.0, h: 24.0 }, &TextStyle { size: 16.0, weight: 600, color: ink(), ..TextStyle::default() });
    let b = RectF { x: r.x + 20.0, y: r.y + 52.0, w: r.w - 40.0, h: 34.0 };
    let cy = r.bottom() - 32.0;
    let no = button(p, a.ptr, r.right() - 20.0, cy, "Cancel", false);
    let ok = button(p, a.ptr, no.x - 8.0, cy, yes, matches!(ask.what, Asked::Delete(_) | Asked::ServerDelete(..) | Asked::EmptyBin { .. }));
    hits.push((no, FileHit::CancelAsk));
    hits.push((ok, FileHit::Answer));
    if let Asked::Delete(files) = &ask.what {
        let what = match &files[..] {
            [one] => format!("“{}”", one.file_name().unwrap_or(one.as_os_str()).to_string_lossy()),
            all => words::count(all.len(), "item", "items"),
        };
        p.text(&what, RectF { h: 20.0, ..b }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
        return p.text("It won't be in the Recycle Bin. This can't be undone.", RectF { y: b.y + 22.0, h: 20.0, ..b }, &TextStyle { size: 13.0, color: faint(0xB0), ..TextStyle::default() });
    }
    if let Asked::EmptyBin { bytes, things } = ask.what {
        p.text(&format!("{} · {}", words::count(things as usize, "thing", "things"), words::size(bytes)), RectF { h: 20.0, ..b }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
        return p.text("Then they are gone from all drives. This can't be undone.", RectF { y: b.y + 22.0, h: 20.0, ..b }, &TextStyle { size: 13.0, color: faint(0xB0), ..TextStyle::default() });
    }
    if let Asked::ServerDelete(_, names) = &ask.what {
        let what = if let [(one, _)] = &names[..] { format!("“{one}”") } else { words::count(names.len(), "item", "items") };
        p.text(&what, RectF { h: 20.0, ..b }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
        return p.text("A server has no Recycle Bin. This can't be undone.", RectF { y: b.y + 22.0, h: 20.0, ..b }, &TextStyle { size: 13.0, color: faint(0xB0), ..TextStyle::default() });
    }
    if let Asked::To { files, .. } = &ask.what {
        return draw_to(p, b, files, &folders, a, hits);
    }
    p.round_rect_stroke(ok, R_CONTROL, 1.5, p.theme.accent);
    if let Asked::Sum { file, sum } = &ask.what {
        return draw_sum(p, b, ask, file, sum.as_ref(), hits);
    }
    if let Asked::Trust { spot, key } = &ask.what {
        let st = TextStyle { size: 12.5, color: faint(0xB8), ..TextStyle::default() };
        p.name(&spot.server.host, RectF { h: 20.0, y: b.y - 6.0, ..b }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
        p.text_fit("You haven't been on this server before. It shows this key:", RectF { y: b.y + 16.0, h: 18.0, ..b }, &st);
        let row = RectF { y: b.y + 40.0, h: 34.0, ..b };
        p.round_rect(row, R_CONTROL, faint(0x0B));
        p.name(key, RectF { x: row.x + 12.0, w: row.w - 24.0, ..row }, &TextStyle { size: 12.5, color: ink(), ..TextStyle::default() });
        p.text_fit("If somebody gave you its key, compare them.", RectF { y: b.y + 82.0, h: 18.0, ..b }, &st);
        return p.text_fit("PixelR remembers it, and says so when it is another one later.", RectF { y: b.y + 100.0, h: 18.0, ..b }, &st);
    }
    if let Asked::Replace(file) = &ask.what {
        p.name(&file.file_name().unwrap_or(file.as_os_str()).to_string_lossy(), RectF { h: 20.0, ..b }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
        return p.text_fit("There is a file with this name already.", RectF { y: b.y + 22.0, h: 20.0, ..b }, &TextStyle { size: 13.0, color: faint(0xB0), ..TextStyle::default() });
    }
    if let Asked::Sync { a, b: other, sum } = &ask.what {
        return sync_draw::draw_ask(p, b, [a, other], sum);
    }
    if let Asked::SignIn(spot) = &ask.what {
        return draw_sign_in(p, b, ask, spot, hits);
    }
    if let Asked::Connect(kind) = &ask.what {
        return draw_connect(p, b, ask, *kind, a, hits);
    }
    if let Asked::Free(archive) = &ask.what {
        let line = |p: &mut Painter, n: f32, words: &str| p.text(words, RectF { y: b.y + n * 21.0, h: 20.0, ..b }, &TextStyle { size: 13.0, color: faint(0xB8), ..TextStyle::default() });
        p.name(&archive.file_name().unwrap_or(archive.as_os_str()).to_string_lossy(), RectF { h: 20.0, ..b }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
        line(p, 1.0, ask.trouble.as_deref().unwrap_or("For when there is no room for the archive and its files."));
        line(p, 2.0, "Each part of the archive is deleted as soon as its files are out.");
        return line(p, 3.0, "In the end only the files are left. This can't be undone.");
    }
    if let (Asked::Convert(files), Some(into)) = (&ask.what, ask.into) {
        return draw_into(p, b, files, into, a, hits);
    }
    p.round_rect(b, R_CONTROL, faint(0x0B));
    p.round_rect_stroke(b, R_CONTROL, 1.0, faint(0x20));
    if !ask.in_secret {
        p.round_rect(RectF { x: b.x + 1.0, y: b.bottom() - 2.0, w: b.w - 2.0, h: 2.0 }, 1.0, p.theme.accent);
    }
    hits.push((b, FileHit::Box(false)));
    let secret = matches!(ask.what, Asked::Password { .. });
    let shown = if secret { ask.field.hidden() } else { ask.field.clone() };
    let hint = if matches!(ask.what, Asked::Code(_)) { "XXXX-XXXX-XXXX-XXXX" } else { "" };
    shown.draw(p, RectF { x: b.x + 10.0, w: b.w - 20.0, ..b }, hint, !ask.in_secret);
    if let Asked::Code(dir) = &ask.what {
        let st = TextStyle { size: 12.5, color: faint(0xB0), ..TextStyle::default() };
        if ask.trouble.is_none() {
            p.text_fit("Whoever sends them has this code. They come into this folder:", RectF { y: b.bottom() + 8.0, h: 18.0, ..b }, &st);
        }
        let row = RectF { y: b.bottom() + 32.0, h: 44.0, ..b };
        p.round_rect(row, R_CONTROL, faint(0x08));
        let other = button(p, a.ptr, row.right() - 8.0, row.y + row.h / 2.0, "Change…", false);
        hits.push((other, FileHit::ReceiveInto));
        let words = RectF { x: row.x + 12.0, w: (other.x - row.x - 20.0).max(0.0), ..row };
        let free = free_on(a.places, dir);
        let (y, h) = if free.is_some() { (row.y + 4.0, 19.0) } else { (row.y, row.h) };
        p.name(&dir.display().to_string(), RectF { y, h, ..words }, &TextStyle { size: 13.0, color: ink(), ..st });
        if let Some(free) = free {
            // Enough for all of it, or it doesn't begin.
            p.text(&format!("{} free", words::size(free)), RectF { y: row.y + 22.0, h: 17.0, ..words }, &TextStyle { size: 12.0, ..st });
        }
    }
    if let Some(plan) = &ask.plan {
        draw_plan(p, RectF { x: b.x, y: b.bottom() + 22.0, w: b.w, h: more }, ask, plan, a, hits);
    }
    if let Asked::RenameMany(files) = &ask.what {
        draw_new_names(f, p, RectF { x: b.x, y: b.bottom() + 24.0, w: b.w, h: more }, files, &ask.field.text);
    }
    if let Some(why) = &ask.trouble {
        p.text(why, RectF { x: b.x, y: b.bottom() + 4.0, w: b.w, h: 18.0 }, &TextStyle { size: 12.0, color: crate::config::Rgba(0xE0, 0x5A, 0x4E, 0xFF), ..TextStyle::default() });
    }
}

/// One of the folders something can go to.
const INTO_H: f32 = 44.0;

/// The folders one most likely means: where something was put before, then the
/// user's own. Never the one that is open.
fn to_choose(f: &Files, a: &Around) -> Vec<PathBuf> {
    const MOST: usize = 6;
    let own = a.places.iter().filter(|s| s.drive.is_none() && s.path.components().next().is_some_and(|c| matches!(c, std::path::Component::Prefix(_)))).map(|s| &s.path);
    let here = f.tab().place.folder().filter(|_| !f.is_scattered());
    let mut all: Vec<PathBuf> = Vec::new();
    for p in a.recent.folders.iter().chain(own).filter(|p| Some(p.as_path()) != here) {
        if all.len() < MOST && !all.contains(p) {
            all.push(p.clone());
        }
    }
    all
}

fn draw_to(p: &mut Painter, b: RectF, files: &[PathBuf], folders: &[PathBuf], a: &Around, hits: &mut Hits) {
    let small = TextStyle { size: 12.5, color: faint(0xB0), ..TextStyle::default() };
    let what = match files {
        [one] => crate::lang::named(&one.file_name().unwrap_or(one.as_os_str()).to_string_lossy()),
        all => words::count(all.len(), "item", "items"),
    };
    p.text(&what, RectF { y: b.y - 10.0, h: 20.0, ..b }, &small);
    for (i, dir) in folders.iter().enumerate() {
        let r = RectF { x: b.x - 6.0, y: b.y + 16.0 + i as f32 * INTO_H, w: b.w + 12.0, h: INTO_H - 2.0 };
        p.round_rect(r, R_CONTROL, line_fill(false, a.ptr.look(r)));
        app_icon(p, a.icons, Some("*folder"), RectF { x: r.x + 10.0, y: r.y + 10.0, w: 22.0, h: 22.0 });
        let words = RectF { x: r.x + 42.0, w: r.w - 54.0, ..r };
        let ours = a.places.iter().find(|s| s.path == *dir);
        let st = TextStyle { size: 13.5, color: ink(), ..TextStyle::default() };
        match ours {
            Some(s) => shortcut_name(p, s, RectF { y: r.y + 3.0, h: 20.0, ..words }, &st),
            None => p.name(&dir.file_name().unwrap_or(dir.as_os_str()).to_string_lossy(), RectF { y: r.y + 3.0, h: 20.0, ..words }, &st),
        }
        p.name(&dir.display().to_string(), RectF { y: r.y + 22.0, h: 17.0, ..words }, &TextStyle { size: 11.5, color: faint(0x98), ..small });
        hits.push((r, FileHit::Into(dir.clone())));
    }
}

/// The sum of a file, and whether the one that is pasted below is the same.
fn draw_sum(p: &mut Painter, b: RectF, ask: &super::view::Ask, file: &std::path::Path, sum: Option<&Result<String, String>>, hits: &mut Hits) {
    let small = TextStyle { size: 12.5, color: faint(0xB0), ..TextStyle::default() };
    p.name(&file.file_name().unwrap_or(file.as_os_str()).to_string_lossy(), RectF { y: b.y - 8.0, h: 20.0, ..b }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
    let row = RectF { y: b.y + 18.0, h: 34.0, ..b };
    p.round_rect(row, R_CONTROL, faint(0x0B));
    let inner = RectF { x: row.x + 12.0, w: row.w - 24.0, ..row };
    match sum {
        None => p.text("Reading all of it…", inner, &small),
        Some(Err(why)) => p.text(why, inner, &TextStyle { color: WRONG, ..small }),
        Some(Ok(sum)) => p.name(sum, inner, &TextStyle { size: 12.0, color: ink(), ..small }),
    }
    p.text("This is its SHA-256. Paste the one from the download page:", RectF { y: b.y + 60.0, h: 18.0, ..b }, &small);
    let typed = RectF { y: b.y + 84.0, h: 34.0, ..b };
    p.round_rect(typed, R_CONTROL, faint(0x0B));
    p.round_rect_stroke(typed, R_CONTROL, 1.0, faint(0x20));
    p.round_rect(RectF { x: typed.x + 1.0, y: typed.bottom() - 2.0, w: typed.w - 2.0, h: 2.0 }, 1.0, p.theme.accent);
    ask.field.draw(p, RectF { x: typed.x + 10.0, w: typed.w - 20.0, ..typed }, "", true);
    hits.push((typed, FileHit::Box(false)));
    let Some(Ok(sum)) = sum else { return };
    let (words, color) = match sums::compared(sum, &ask.field.text) {
        None => return,
        Some(sums::Same::Yes) => ("They are the same: the file is the right one.", tag_colour(Tag::Green)),
        Some(sums::Same::No) => ("They are different: this is another file, or it is damaged.", WRONG),
        Some(sums::Same::Other) => ("That is no SHA-256. It has 64 letters and numbers.", faint(0xB0)),
    };
    p.text(words, RectF { y: typed.bottom() + 6.0, h: 18.0, ..b }, &TextStyle { weight: 600, color, ..small });
}

/// How much room there is on the drive a folder lies on.
fn free_on(places: &[Shortcut], dir: &std::path::Path) -> Option<u64> {
    let top = dir.components().next()?.as_os_str().to_ascii_lowercase();
    places.iter().find(|s| s.drive.is_some() && s.path.components().next().is_some_and(|c| c.as_os_str().to_ascii_lowercase() == top)).and_then(|s| s.drive.as_ref()).map(|d| d.free)
}

/// A box to type into, with what goes in it before it.
fn typed_box(p: &mut Painter, r: RectF, label: &str, typed: &crate::ui::field::Field, hint: &str, focused: bool) -> RectF {
    p.text(label, RectF { w: 84.0, ..r }, &TextStyle { size: 12.5, color: faint(0xB0), ..TextStyle::default() });
    let b = RectF { x: r.x + 90.0, w: r.w - 90.0, ..r };
    p.round_rect(b, R_CONTROL, faint(0x0B));
    p.round_rect_stroke(b, R_CONTROL, 1.0, faint(0x20));
    if focused {
        p.round_rect(RectF { x: b.x + 1.0, y: b.bottom() - 2.0, w: b.w - 2.0, h: 2.0 }, 1.0, p.theme.accent);
    }
    typed.draw(p, RectF { x: b.x + 10.0, w: b.w - 20.0, ..b }, hint, focused);
    b
}

pub const WRONG: crate::config::Rgba = crate::config::Rgba(0xE0, 0x5A, 0x4E, 0xFF);

fn draw_sign_in(p: &mut Painter, b: RectF, ask: &super::view::Ask, spot: &super::server::Spot, hits: &mut Hits) {
    p.name(&spot.server.host, RectF { y: b.y - 6.0, h: 20.0, ..b }, &TextStyle { size: 13.0, color: faint(0xC0), ..TextStyle::default() });
    let name = RectF { y: b.y + 22.0, ..b };
    hits.push((typed_box(p, name, "Name", &ask.field, "", !ask.in_secret), FileHit::Box(false)));
    let word = RectF { y: name.bottom() + 8.0, ..b };
    hits.push((typed_box(p, word, "Password", &ask.secret.hidden(), "", ask.in_secret), FileHit::Box(true)));
    let plain = spot.server.kind == super::server::Kind::Ftp;
    let (words, color) = match &ask.trouble {
        Some(why) => (why.as_str(), WRONG),
        None if plain => ("FTP sends the password unprotected. With ftps:// it is safe.", faint(0x98)),
        None => ("Windows keeps the password for you.", faint(0x98)),
    };
    p.text(words, RectF { y: word.bottom() + 6.0, h: 18.0, ..b }, &TextStyle { size: 12.0, color, ..TextStyle::default() });
}

fn draw_connect(p: &mut Painter, b: RectF, ask: &super::view::Ask, kind: Option<usize>, a: &Around, hits: &mut Hits) {
    let all: Vec<_> = std::iter::once(("FTP, SFTP", kind.is_none(), FileHit::Cloud(None))).chain(super::server::CLOUDS.iter().enumerate().map(|(i, c)| (c.1, kind == Some(i), FileHit::Cloud(Some(i))))).collect();
    let y = chips(p, a, RectF { y: b.y - 2.0, ..b }, &all, hits) + 12.0;
    let typed = RectF { y, ..b };
    let (label, hint) = if kind.is_none() { ("Address", "sftp://example.com") } else { ("Call it", "") };
    hits.push((typed_box(p, typed, label, &ask.field, hint, true), FileHit::Box(false)));
    let lines: [&str; 2] = match (&ask.trouble, kind) {
        (Some(why), _) => [why, ""],
        (_, None) => ["ftp:// or sftp:// and its address. You are asked for a name if it wants one.", ""],
        (_, Some(_)) => ["Your browser opens to sign in. The drive comes through rclone, a free program:", "if it isn't on this PC, Windows' own installer (winget) gets it, about 25 MB."],
    };
    for (i, line) in lines.iter().enumerate() {
        p.text(line, RectF { y: typed.bottom() + 8.0 + i as f32 * 18.0, h: 18.0, ..b }, &TextStyle { size: 12.0, color: if ask.trouble.is_some() { WRONG } else { faint(0x98) }, ..TextStyle::default() });
    }
}

/// What pictures are to become, and how large at most.
fn draw_into(p: &mut Painter, b: RectF, files: &[PathBuf], into: Into, a: &Around, hits: &mut Hits) {
    const LINE: f32 = 46.0;
    let label = |p: &mut Painter, y: f32, words: &str| p.text(words, RectF { y, w: 110.0, h: 34.0, ..b }, &TextStyle { size: 12.5, color: faint(0xB0), ..TextStyle::default() });
    label(p, b.y, "Format");
    let subject = Subject::of(files).unwrap_or(Subject::Picture);
    let formats = subject.formats();
    let at = segments(p, a.ptr, b.right(), b.y + 17.0, &formats.iter().map(|f| f.1).collect::<Vec<_>>(), formats.iter().position(|f| f.0 == into.format).unwrap_or(0));
    hits.extend(at.into_iter().zip(formats).map(|(r, (f, _))| (r, FileHit::Format(*f))));
    let (what, sizes) = into.format.sizes();
    if !sizes.is_empty() {
        label(p, b.y + LINE, what);
        let at = segments(p, a.ptr, b.right(), b.y + LINE + 17.0, &sizes.iter().map(|s| s.1).collect::<Vec<_>>(), sizes.iter().position(|s| s.0 == into.size).unwrap_or(0));
        hits.extend(at.into_iter().zip(sizes).map(|(r, (s, _))| (r, FileHit::Side(*s))));
    }
    let n = files.len();
    let new = match subject {
        Subject::Picture => words::count(n, "new picture", "new pictures"),
        _ => words::count(n, "new file", "new files"),
    };
    let words = format!("{new} beside the old {}", if n == 1 { "one" } else { "ones" });
    p.text(&words, RectF { y: b.y + 2.0 * LINE + 2.0, h: 20.0, ..b }, &TextStyle { size: 12.0, color: faint(0x98), ..TextStyle::default() });
}

/// How to pack: the format, how hard, a password, and parts.
fn draw_plan(p: &mut Painter, r: RectF, ask: &super::view::Ask, plan: &Plan, a: &Around, hits: &mut Hits) {
    const LINE: f32 = 46.0;
    let label = |p: &mut Painter, y: f32, words: &str| p.text(words, RectF { y: y + 8.0, w: 80.0, h: 18.0, ..r }, &TextStyle { size: 12.5, color: faint(0xB0), ..TextStyle::default() });
    label(p, r.y, "Format");
    let chosen = KINDS.iter().position(|(k, _)| *k == plan.kind).unwrap_or(0);
    let at = segments(p, a.ptr, r.right(), r.y + 17.0, &KINDS.map(|k| k.1), chosen);
    hits.extend(at.into_iter().zip(KINDS).map(|(r, (k, _))| (r, FileHit::Kind(k))));
    label(p, r.y + LINE, "Squeeze");
    let chosen = LEVELS.iter().position(|(l, _)| *l == plan.level).unwrap_or(0);
    let at = segments(p, a.ptr, r.right(), r.y + LINE + 17.0, &LEVELS.map(|l| l.1), chosen);
    hits.extend(at.into_iter().zip(LEVELS).map(|(r, (l, _))| (r, FileHit::Level(l))));
    if !plan.kind.is_full() {
        return p.text("Passwords and parts go with ZIP and 7z.", RectF { y: r.y + 2.0 * LINE + 8.0, h: 18.0, ..r }, &TextStyle { size: 12.5, color: faint(0x90), ..TextStyle::default() });
    }
    label(p, r.y + 2.0 * LINE, "Password");
    let b = RectF { x: r.x + 90.0, y: r.y + 2.0 * LINE, w: r.w - 90.0, h: 34.0 };
    p.round_rect(b, R_CONTROL, faint(0x0B));
    p.round_rect_stroke(b, R_CONTROL, 1.0, faint(0x20));
    if ask.in_secret {
        p.round_rect(RectF { x: b.x + 1.0, y: b.bottom() - 2.0, w: b.w - 2.0, h: 2.0 }, 1.0, p.theme.accent);
    }
    ask.secret.hidden().draw(p, RectF { x: b.x + 10.0, w: b.w - 20.0, ..b }, "None", ask.in_secret);
    hits.push((b, FileHit::Box(true)));
    label(p, r.y + 3.0 * LINE, "Parts of");
    const MB: u64 = 1 << 20;
    let sizes = [(None, "One piece"), (Some(25 * MB), "25 MB"), (Some(100 * MB), "100 MB"), (Some(700 * MB), "700 MB"), (Some(4000 * MB), "4 GB")];
    let chosen = sizes.iter().position(|(s, _)| *s == plan.split).unwrap_or(0);
    let at = segments(p, a.ptr, r.right(), r.y + 3.0 * LINE + 17.0, &sizes.map(|s| s.1), chosen);
    hits.extend(at.into_iter().zip(sizes).map(|(r, (s, _))| (r, FileHit::Split(s))));
}

/// The first few new names, so one sees what the pattern does.
fn draw_new_names(f: &Files, p: &mut Painter, r: RectF, files: &[PathBuf], pattern: &str) {
    let small = TextStyle { size: 12.0, color: faint(0xA8), ..TextStyle::default() };
    p.text("# counts, ### with zeros, * is the old name, old > new replaces", RectF { h: 17.0, ..r }, &small);
    let Ok(names) = f.names_for(files, pattern) else { return };
    for (i, (old, new)) in files.iter().zip(&names).take(4).enumerate() {
        let row = RectF { y: r.y + 24.0 + i as f32 * 19.0, h: 18.0, ..r };
        p.name(&old.file_name().unwrap_or_default().to_string_lossy(), RectF { w: r.w * 0.46, ..row }, &small);
        p.icon('\u{E72A}', RectF { x: r.x + r.w * 0.46, w: 20.0, ..row }, 10.0, faint(0x80));
        p.name(new, RectF { x: r.x + r.w * 0.46 + 24.0, w: r.w * 0.54 - 24.0, ..row }, &TextStyle { color: ink(), ..small });
    }
}

/// A place in the sidebar.
#[derive(Clone, PartialEq, Debug)]
pub struct Shortcut {
    pub name: String,
    pub path: PathBuf,
    pub glyph: char,
    pub drive: Option<Drive>,
    /// The user put it there.
    pub pinned: bool,
}

/// What Windows tells about a drive.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Drive {
    /// The name the user gave it.
    pub label: String,
    /// "NTFS"
    pub system: String,
    pub free: u64,
    pub all: u64,
    /// It can be taken out: a stick, a card, a disc.
    pub goes: bool,
}

impl Drive {
    pub fn used(&self) -> u64 {
        self.all.saturating_sub(self.free)
    }

    /// 0..=1
    pub fn full(&self) -> f32 {
        if self.all > 0 { (self.used() as f64 / self.all as f64) as f32 } else { 0.0 }
    }
}

fn height_of(s: &Shortcut) -> f32 {
    if s.drive.is_some() { 44.0 } else { 34.0 }
}

/// Those that fit into `h`: folders are left out from the end first, as the
/// drives lead everywhere.
fn fitting(all: &[Shortcut], h: f32) -> Vec<&Shortcut> {
    let mut kept: Vec<&Shortcut> = all.iter().collect();
    while kept.iter().map(|s| height_of(s)).sum::<f32>() > h {
        let folder = kept.iter().rposition(|s| s.drive.is_none());
        match folder.or_else(|| kept.len().checked_sub(1)) {
            Some(i) => drop(kept.remove(i)),
            None => break,
        }
    }
    kept
}

/// The folders and drives in the sidebar, from `top` down as far as they fit;
/// without their names where there is only room for icons.
pub fn draw_shortcuts(all: &[Shortcut], at: Option<&std::path::Path>, p: &mut Painter, r: RectF, (ptr, icons): (&Pointer, &Icons), wide: bool) -> Vec<(RectF, PathBuf)> {
    let mut y = r.y;
    let mut hits = Vec::new();
    for s in fitting(all, r.h) {
        let h = height_of(s);
        let row = RectF { y, h: h - 2.0, ..r };
        let on = at == Some(s.path.as_path());
        if on {
            controls::open_line(p, row, ptr.look(row));
        } else {
            p.round_rect(row, R_CONTROL, line_fill(false, ptr.look(row)));
        }
        let words = RectF { h: h.min(34.0) - 2.0, ..row };
        let colour = if on { p.theme.accent } else { faint(0xB8) };
        hits.push((row, s.path.clone()));
        y += h;
        if !wide && s.drive.is_some() {
            p.name(&s.name, words, &TextStyle { size: 13.0, weight: 600, color: colour, align: Align::Center });
            continue;
        }
        place_icon(p, icons, s, RectF { x: row.x + 11.0, y: words.y + (words.h - 18.0) / 2.0, w: 18.0, h: 18.0 }, colour);
        if !wide {
            continue;
        }
        shortcut_name(p, s, RectF { x: row.x + 42.0, w: row.w - 48.0, ..words }, &TextStyle { size: 13.5, weight: if on { 600 } else { 400 }, color: ink(), ..TextStyle::default() });
        if let Some(d) = &s.drive {
            p.text(&format!("{} free", words::size(d.free)), RectF { x: row.x + 80.0, w: row.w - 88.0, ..words }, &TextStyle { size: 11.0, color: faint(0x90), align: Align::Right, ..TextStyle::default() });
            draw_full(p, RectF { x: row.x + 42.0, y: row.y + 33.0, w: row.w - 50.0, h: 3.0 }, d.full());
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drives_stay_when_there_is_little_room() {
        let s = |name: &str, drive: bool| Shortcut { name: name.into(), path: name.into(), glyph: ' ', drive: drive.then(Drive::default), pinned: false };
        let all = [s("Home", false), s("Desktop", false), s("Music", false), s("C:", true), s("E:", true)];
        let names = |h| fitting(&all, h).iter().map(|s| s.name.as_str()).collect::<Vec<_>>();
        assert_eq!(names(500.0).len(), 5);
        assert_eq!(names(160.0), ["Home", "Desktop", "C:", "E:"]);
        assert_eq!(names(130.0), ["Home", "C:", "E:"]);
        assert_eq!((names(50.0), names(0.0).len()), (vec!["C:"], 0));
    }

    #[test]
    fn a_drive_says_how_much_of_it_is_used() {
        let d = Drive { free: 25 << 30, all: 100 << 30, ..Drive::default() };
        assert_eq!((d.used(), d.full()), (75 << 30, 0.75));
        assert_eq!(Drive::default().full(), 0.0, "one without a disk in it");
        assert_eq!(Drive { free: 9, all: 5, ..Drive::default() }.used(), 0);
    }

    #[test]
    fn homes_tiles_fill_the_width_and_never_lie_over_each_other() {
        let s = |drive: bool| Shortcut { name: String::new(), path: "x".into(), glyph: ' ', drive: drive.then(Drive::default), pinned: false };
        let all: Vec<Shortcut> = (0..7).map(|_| s(false)).chain((0..4).map(|_| s(true))).collect();
        for w in [150.0, 555.0, 824.0, 1700.0] {
            let (places, h) = home_places(w, &all);
            assert!(places.iter().all(|r| r.x >= 0.0 && r.right() <= w + 0.5 && r.bottom() <= h && r.w > 100.0), "{w}");
            for (i, a) in places.iter().enumerate() {
                assert!(places[i + 1..].iter().all(|b| { let c = a.clipped(*b); c.w * c.h < 0.5 }), "{w}");
            }
        }
        assert_eq!(home_h(500.0, &[], 0, &[]), 0.0);
        // Three rows of what was opened lately, and never more.
        assert_eq!((lately(520.0, 40).0, lately(520.0, 40).1, lately(520.0, 3).1), (2, 6, 3));
        assert_eq!(home_h(520.0, &[], 40, &[]), home_h(520.0, &[], 6, &[]));
    }

    #[test]
    fn the_menu_offers_what_fits() {
        let mut f = Files::new(r"C:\Work".into());
        let (id, place) = (f.tab().id, f.tab().place.clone());
        f.read(id, &place, Ok(super::super::view::tests::listing(&["a.txt", "b.zip"])));
        let has = |f: &Files, two, cmd| offers(f, two).iter().any(|o| o.0 == cmd);
        assert!(has(&f, false, Cmd::Paste) && !has(&f, false, Cmd::Recycle));
        f.pick(0, false, false);
        assert!(has(&f, true, Cmd::MoveOver) && !has(&f, false, Cmd::MoveOver) && !has(&f, false, Cmd::Unpack));
        f.pick(1, false, false);
        assert!(has(&f, false, Cmd::Unpack));
    }
}
