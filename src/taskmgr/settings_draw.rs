// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The Settings page: what PixelR does in the place of Windows' own programs.

use super::draw::{Hits, colour, draw_logo};
use super::view::{Hit, Metric, Page, Role, View};
use crate::defaults::What;
use crate::config::Rgba;
use crate::lang::{self, LANGS};
use crate::layout::RectF;
use crate::setup::{Leaving, Stage};
use crate::ui::charts::sheet;
use crate::ui::controls::{self, Look, card, faint, ink};
use crate::ui::motion;
use crate::ui::painter::{Align, Painter, TextStyle};

const TOP: f32 = 96.0;
const CARD_H: f32 = 76.0;
const GAP: f32 = 8.0;
const ICON: f32 = 20.0;

struct Line {
    glyph: char,
    name: &'static str,
    /// What it does, in a few words.
    what: &'static str,
    on: bool,
    /// Windows asks for an administrator when it is switched.
    admin: bool,
    hit: Hit,
}

const GONE: &str = "Its program is gone, so it does nothing. Switch it off, and on again if you want it.";

impl View {
    fn settings(&self) -> Vec<Line> {
        let d = self.defaults;
        let tabs = Line { glyph: '\u{E7C4}', name: "Open with the tabs from last time", what: "Folders and both panes come back as you left them.", on: self.remembers, admin: false, hit: Hit::Remember(!self.remembers) };
        let all = [
            Line { glyph: '\u{E8B7}', name: "Open folders in PixelR", what: "Folders, drives, This PC, Win+E and File Explorer's taskbar icon.", on: d.folders, admin: false, hit: Hit::Default(What::Folders, !d.folders) },
            Line { glyph: '\u{E9D9}', name: "Replace Task Manager", what: if d.gone && d.tasks { GONE } else if d.tasks_astray { "It leads to another PixelR now. Switch it on to have this one." } else { "Ctrl+Shift+Esc too, for all users of this PC." }, on: d.tasks, admin: true, hit: Hit::Default(What::Tasks, !d.tasks) },
            Line { glyph: '\u{E968}', name: "Network speed of each app", what: if d.gone && d.network { GONE } else { "Shows without asking each time. Comes on with Replace Task Manager." }, on: d.network, admin: true, hit: Hit::Default(What::Network, !d.network) },
            Line { glyph: '\u{E945}', name: "Task Manager is always ready", what: "It waits out of sight, so it opens at once even when the PC is stuck.", on: self.waits, admin: false, hit: Hit::Ready(!self.waits) },
            Line { glyph: '\u{E81C}', name: "Keep counting in the background", what: "The 30 days have no gaps, and an icon sits by the clock.", on: self.background, admin: false, hit: Hit::Background(!self.background) },
        ];
        let picks = Line { glyph: '\u{E8E5}', name: "Open and save files in PixelR", what: "Where other programs open or save a file, this window comes up.", on: d.pickers, admin: false, hit: Hit::Default(What::Pickers, !d.pickers) };
        let pin = self.pinned.map(|on| Line { glyph: '\u{E718}', name: "Pin to the taskbar", what: if on { "It is there." } else { "Windows asks you once." }, on, admin: false, hit: Hit::PinBar });
        let smooth = Line { glyph: '\u{E8AB}', name: "Smooth movement", what: "Menus open softly, and tabs and lists glide into place.", on: self.smooth, admin: false, hit: Hit::Smooth(!self.smooth) };
        // Only the explorer has tabs.
        all.into_iter().chain((crate::pickers::is_here() || cfg!(test)).then_some(picks)).chain(pin).chain((self.role == Role::Files).then_some(tabs)).chain([smooth]).collect()
    }

    pub fn draw_settings(&self, p: &mut Painter, hits: &mut Hits) {
        let c = self.content();
        // In a low window they move closer: all of them are to be seen.
        let lines = self.settings();
        let card_h = ((self.size.1 - TOP) / (lines.len() + 1) as f32 - GAP).min(CARD_H);
        // Where two lines have no room in one of them there is only its name.
        let is_low = card_h < 42.0;
        let first = if is_low { (card_h - 22.0) / 2.0 } else { (card_h - 43.0) / 2.0 };
        let r = RectF { y: TOP + lines.len() as f32 * (card_h + GAP), h: card_h, ..c };
        card(p, r);
        p.icon('\u{E774}', RectF { x: r.x + 18.0, w: ICON, ..r }, ICON, faint(0xC8));
        p.round_rect(r, controls::R_CARD, controls::line_fill(false, if self.langs { Look::Hover } else { self.ptr.look(r) }));
        let name = LANGS.iter().find(|t| t.lang == lang::now()).map_or("", |t| t.name);
        let st = TextStyle { size: 13.5, color: ink(), align: Align::Right, ..TextStyle::default() };
        let w = p.name_width(name, &st).ceil() + 4.0;
        p.icon(if self.langs { '\u{E70E}' } else { '\u{E70D}' }, RectF { x: r.right() - 32.0, w: 14.0, ..r }, 10.0, faint(0xC0));
        p.name(name, RectF { x: r.right() - 40.0 - w, w, ..r }, &st);
        let words = RectF { x: r.x + 56.0, w: (r.w - 40.0 - w - 72.0).max(0.0), ..r };
        p.text("Language", RectF { y: r.y + first, h: 22.0, ..words }, &TextStyle { size: 14.5, weight: 600, color: ink(), ..TextStyle::default() });
        p.text_fit(if is_low { "" } else { "Names of files and programs stay as they are." }, RectF { y: r.y + first + 23.0, h: 20.0, ..words }, &TextStyle { size: 12.5, color: faint(0xB0), ..TextStyle::default() });
        hits.push((r, Hit::Langs));
        let langs_at = r;
        let (title, below) = if self.welcome == Some(Stage::Choose) {
            let done = controls::button(p, &self.ptr, c.right(), 41.0, "Done", false);
            p.round_rect_stroke(done, controls::R_CONTROL, 1.5, p.theme.accent);
            hits.push((done, Hit::Welcomed));
            ("Welcome to PixelR", "Choose what it is to do. You can change all of it here later.")
        } else {
            let ready = self.has_news();
            let about = controls::button(p, &self.ptr, c.right(), 41.0, if ready { "There is an update" } else { "About PixelR" }, false);
            if ready {
                p.round_rect_stroke(about, controls::R_CONTROL, 1.5, p.theme.accent);
            }
            hits.push((about, Hit::Page(Page::About)));
            ("Settings", "Each can be turned off again, and Windows is as it was.")
        };
        controls::title(p, c, title, self.pages.trouble.as_deref().unwrap_or(below));
        for (i, line) in lines.into_iter().enumerate() {
            let r = RectF { y: TOP + i as f32 * (card_h + GAP), h: card_h, ..c };
            card(p, r);
            p.round_rect(r, controls::R_CARD, controls::line_fill(false, self.ptr.look(r)));
            p.icon(line.glyph, RectF { x: r.x + 18.0, w: ICON, ..r }, ICON, tint(line.on, p.theme.accent));
            let left = controls::switch(p, r.right() - 18.0, r.y + r.h / 2.0, line.on);
            let words = RectF { x: r.x + 56.0, w: (left - r.x - 72.0).max(0.0), ..r };
            let st = TextStyle { size: 14.5, weight: 600, color: ink(), ..TextStyle::default() };
            p.text(line.name, RectF { y: r.y + first, h: 22.0, ..words }, &st);
            if line.admin {
                shield(p, RectF { x: words.x + p.text_width(line.name, &st) + 8.0, y: r.y + first + 2.0, w: 18.0, h: 18.0 });
            }
            p.text_fit(if is_low { "" } else { line.what }, RectF { y: r.y + first + 23.0, h: 20.0, ..words }, &TextStyle { size: 12.5, color: faint(0xB0), ..TextStyle::default() });
            // The whole card is the switch.
            hits.push((r, line.hit));
        }
        // What the shield means, where there is room to say so.
        let below = r.bottom() + 14.0;
        if below + 22.0 < self.size.1 {
            shield(p, RectF { x: c.x + 18.0, y: below + 1.0, w: 18.0, h: 18.0 });
            p.text_fit("Windows asks for an administrator when you switch this. Everything else here works without one.", RectF { x: c.x + 44.0, y: below, w: c.w - 50.0, h: 20.0 }, &TextStyle { size: 12.5, color: faint(0xA8), ..TextStyle::default() });
        }
        if self.langs {
            self.draw_langs(p, langs_at, hits);
        }
    }

    /// All languages, each in its own letters, over the card they belong to.
    fn draw_langs(&self, p: &mut Painter, card: RectF, hits: &mut Hits) {
        const ONE_W: f32 = 128.0;
        const ONE_H: f32 = 34.0;
        const PAD: f32 = 8.0;
        const EDGE: f32 = 10.0;
        // A click anywhere else only closes it.
        hits.push((RectF { x: 0.0, y: 0.0, w: self.size.0, h: self.size.1 }, Hit::CloseMenu));
        let across = (((card.w - 2.0 * PAD) / ONE_W) as usize).clamp(2, 5);
        let down = LANGS.len().div_ceil(across);
        let (w, h) = (across as f32 * ONE_W + 2.0 * PAD, down as f32 * ONE_H + 2.0 * PAD);
        // Below the card where there is room, or above it.
        let below = card.bottom() + 6.0;
        let y = if below + h <= self.size.1 - EDGE { below } else { (card.y - 6.0 - h).max(EDGE) };
        let r = RectF { x: card.right() - w, y, w, h };
        p.over();
        let about = (r.right() - 40.0, if y > card.y { r.y } else { r.bottom() });
        controls::pops(p, motion::key("languages"), about, |p| {
            sheet(p, r, 8.0);
            for (i, t) in LANGS.iter().enumerate() {
                let one = RectF { x: r.x + PAD + (i % across) as f32 * ONE_W, y: r.y + PAD + (i / across) as f32 * ONE_H, w: ONE_W, h: ONE_H };
                let at = RectF { x: one.x + 2.0, y: one.y + 2.0, w: one.w - 4.0, h: one.h - 4.0 };
                let on = t.lang == lang::now();
                p.round_rect(at, controls::R_CONTROL, controls::line_fill(on, self.ptr.look(at)));
                if on {
                    p.round_rect(RectF { x: at.x, y: at.y + 8.0, w: 3.0, h: at.h - 16.0 }, 1.5, p.theme.accent);
                }
                p.name(t.name, RectF { x: at.x + 12.0, w: at.w - 16.0, ..at }, &TextStyle { size: 13.5, weight: if on { 600 } else { 400 }, color: ink(), ..TextStyle::default() });
                hits.push((at, Hit::Lang(t.lang)));
            }
        });
    }
}

impl View {
    /// The whole window of one that was just downloaded.
    pub fn draw_install(&self, p: &mut Painter, update: bool, hits: &mut Hits) {
        const W: f32 = 420.0;
        let r = RectF { x: (self.size.0 - W) / 2.0, y: ((self.size.1 - 400.0) / 2.0).max(16.0), w: W, h: 400.0 };
        let middle = TextStyle { align: Align::Center, color: ink(), ..TextStyle::default() };
        draw_logo(p, RectF { x: r.x + (W - 64.0) / 2.0, w: 64.0, h: 64.0, ..r });
        p.text("PixelR", RectF { y: r.y + 78.0, h: 40.0, ..r }, &TextStyle { size: 28.0, weight: 600, ..middle });
        p.text("A fast file explorer and task manager", RectF { y: r.y + 118.0, h: 22.0, ..r }, &TextStyle { size: 14.0, color: faint(0xB8), ..middle });
        for (i, (glyph, words)) in [('\u{E8B7}', "Opens a folder of 100,000 files at once"), ('\u{E721}', "Finds any file while you type"), ('\u{E81C}', "Knows what every app used in the last 30 days")].into_iter().enumerate() {
            let y = r.y + 162.0 + i as f32 * 28.0;
            p.icon(glyph, RectF { x: r.x + 52.0, y, w: 24.0, h: 24.0 }, 15.0, p.theme.accent);
            p.text(words, RectF { x: r.x + 86.0, y, w: W - 90.0, h: 24.0 }, &TextStyle { size: 13.5, ..TextStyle { color: faint(0xE0), ..TextStyle::default() } });
        }
        let go = RectF { x: r.x + 90.0, y: r.y + 262.0, w: W - 180.0, h: 40.0 };
        let look = if self.working { Look::Pressed } else { self.ptr.look(go) };
        p.round_rect(go, controls::R_CARD, p.theme.accent.at(match look { Look::Idle => 0xFF, Look::Hover => 0xE6, Look::Pressed => 0xB0 }));
        let words = if self.working { "Installing…" } else if update { "Update PixelR" } else { "Install PixelR" };
        p.text(words, go, &TextStyle { size: 14.5, weight: 600, color: if controls::is_light() { controls::WHITE } else { controls::BLACK }, ..middle });
        hits.push((go, Hit::Install));
        let below = self.pages.trouble.as_deref().unwrap_or("For you only, without an administrator. Windows can uninstall it like any app.");
        p.text(below, RectF { x: 16.0, y: r.y + 310.0, w: self.size.0 - 32.0, h: 20.0 }, &TextStyle { size: 12.0, color: faint(0xA0), ..middle });
        let stay = RectF { x: r.x + 90.0, y: r.y + 346.0, w: W - 180.0, h: 30.0 };
        p.round_rect(stay, controls::R_CONTROL, controls::line_fill(false, self.ptr.look(stay)));
        p.text("Use it from this folder instead", stay, &TextStyle { size: 12.5, color: faint(0xC8), ..middle });
        hits.push((stay, Hit::Stay));
    }
}

impl View {
    /// The whole window of the one that takes PixelR off this PC.
    pub fn draw_leave(&self, p: &mut Painter, l: Leaving, hits: &mut Hits) {
        const W: f32 = 460.0;
        const LINE: f32 = 30.0;
        let says: Vec<(char, &str)> = if l.gone {
            let back = l.leads.then_some(('\u{E73E}', "Folders and Task Manager open with Windows' own programs again."));
            let kept = (!l.all).then_some(('\u{E81C}', "What it has kept is still there, for the next time."));
            back.into_iter().chain(kept).collect()
        } else {
            let goes = [('\u{E74D}', "The program and its entries in the Start menu go.")];
            let back = l.leads.then_some(('\u{E8B7}', "Folders and Task Manager open with Windows' own programs again."));
            goes.into_iter().chain(back).chain([('\u{E73E}', "Your own files stay as they are.")]).collect()
        };
        let asks = l.admin && !l.gone;
        let h = 130.0 + says.len() as f32 * LINE + if l.gone { 60.0 } else { 146.0 } + if asks { 26.0 } else { 0.0 };
        let r = RectF { x: ((self.size.0 - W) / 2.0).max(12.0), y: ((self.size.1 - h) / 2.0).max(10.0), w: W.min(self.size.0 - 24.0), h };
        let middle = TextStyle { align: Align::Center, color: ink(), ..TextStyle::default() };
        draw_logo(p, RectF { x: r.x + (r.w - 56.0) / 2.0, w: 56.0, h: 56.0, ..r });
        p.text(if l.gone { "PixelR is gone" } else { "Remove PixelR?" }, RectF { y: r.y + 66.0, h: 36.0, ..r }, &TextStyle { size: 24.0, weight: 600, ..middle });
        let mut y = r.y + 116.0;
        for (glyph, words) in says {
            p.icon(glyph, RectF { x: r.x + 14.0, y, w: 24.0, h: 24.0 }, 15.0, p.theme.accent);
            p.text_fit(words, RectF { x: r.x + 50.0, y, w: r.w - 58.0, h: 24.0 }, &TextStyle { size: 13.5, color: faint(0xE0), ..TextStyle::default() });
            y += LINE;
        }
        y += 8.0;
        if !l.gone {
            let c = RectF { y, h: 58.0, ..r };
            card(p, c);
            p.round_rect(c, controls::R_CARD, controls::line_fill(false, if self.working { Look::Idle } else { self.ptr.look(c) }));
            let left = controls::switch(p, c.right() - 16.0, c.y + c.h / 2.0, l.all);
            let words = RectF { x: c.x + 16.0, w: (left - c.x - 32.0).max(0.0), ..c };
            p.text_fit("Delete what it has kept too", RectF { y: c.y + 8.0, h: 21.0, ..words }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
            p.text_fit("30 days of history, pinned folders and settings.", RectF { y: c.y + 29.0, h: 19.0, ..words }, &TextStyle { size: 12.5, color: faint(0xB0), ..TextStyle::default() });
            hits.push((c, Hit::LeaveAll(!l.all)));
            y = c.bottom() + 12.0;
            if asks {
                shield(p, RectF { x: r.x + 14.0, y, w: 18.0, h: 18.0 });
                p.text_fit("Windows asks for an administrator once, to give Task Manager back.", RectF { x: r.x + 40.0, y: y - 1.0, w: r.w - 46.0, h: 20.0 }, &TextStyle { size: 12.5, color: faint(0xB0), ..TextStyle::default() });
                y += 26.0;
            }
        }
        if let Some(why) = &self.pages.trouble {
            // In place of nothing else: it may be long.
            p.text_fit(why, RectF { x: 12.0, y, w: self.size.0 - 24.0, h: 20.0 }, &TextStyle { size: 12.5, color: controls::DANGER, align: Align::Center, ..TextStyle::default() });
            y += 10.0;
        }
        y += 24.0;
        let cy = y + 15.0;
        if l.gone {
            let b = controls::button(p, &self.ptr, r.x + r.w / 2.0 + 40.0, cy, "Close", false);
            hits.push((b, Hit::Enough));
            return;
        }
        let no = controls::button(p, &self.ptr, r.right(), cy, "Keep it", false);
        let go = controls::button(p, &self.ptr, no.x - 8.0, cy, if self.working { "Removing…" } else { "Remove PixelR" }, true);
        hits.extend([(no, Hit::Enough), (go, Hit::Leave)]);
    }
}

/// Windows' own sign for what takes an administrator.
fn shield(p: &mut Painter, r: RectF) {
    p.icon('\u{EA18}', r, 14.0, colour(Metric::Network));
}

fn tint(on: bool, accent: Rgba) -> Rgba {
    if on { accent } else { faint(0xC8) }
}

#[cfg(test)]
mod tests {
    use super::super::draw::tests::{made_up, picture};
    use super::*;
    use crate::defaults::Defaults;
    use crate::taskmgr::view::{Key, Want};
    use crate::ui::controls::Pointer;

    #[test]
    fn picture_a_first_start() {
        let mut v = made_up((1000.0, 640.0));
        v.role = Role::Files;
        v.welcome = Some(Stage::Install { update: false });
        let hits = picture("install", &v, false);
        assert_eq!(hits.len(), 2, "nothing else can be pressed yet");
        assert_eq!((v.click(Hit::Install), v.click(Hit::Stay)), (Want::Install, Want::Stay));
        v.working = true;
        assert_eq!((v.click(Hit::Install), v.click(Hit::Stay)), (Want::Nothing, Want::Nothing), "once is enough");
        let before = v.files.tab().place.clone();
        assert_eq!((v.key(Key::Enter), v.insert("a"), v.file_cmd(crate::files::view::Cmd::NewTab)), (Want::Nothing, Want::Nothing, Want::Nothing));
        assert!(v.search.text.is_empty() && v.files.tabs.len() == 1 && v.files.tab().place == before);
        v.size = (640.0, 480.0);
        v.welcome = Some(Stage::Install { update: true });
        v.working = false;
        picture("install-narrow", &v, true);
        v.size = (1000.0, 700.0);
        v.click(Hit::Page(Page::Settings));
        (v.welcome, v.pinned) = (Some(Stage::Choose), Some(false));
        let hits = picture("welcome", &v, false);
        assert!(hits.iter().any(|h| h.1 == Hit::PinBar));
        assert_eq!((v.click(Hit::PinBar), v.click(Hit::Welcomed), v.welcome, v.page), (Want::PinBar, Want::Read(Page::Files), None, Page::Files));
    }

    #[test]
    fn picture_taking_it_off() {
        let mut v = made_up((1000.0, 640.0));
        v.role = Role::Files;
        v.welcome = Some(Stage::Leave(Leaving { leads: true, admin: true, ..Leaving::default() }));
        let hits = picture("leave", &v, false);
        let at = |hits: &Hits, hit: Hit| hits.iter().any(|(_, h)| *h == hit);
        assert!(at(&hits, Hit::Leave) && at(&hits, Hit::LeaveAll(true)) && at(&hits, Hit::Enough) && hits.len() == 3);
        // What it has kept stays unless one says so.
        assert_eq!((v.click(Hit::Leave), v.click(Hit::Enough)), (Want::Leave(false), Want::Enough));
        assert_eq!((v.click(Hit::LeaveAll(true)), v.click(Hit::Leave)), (Want::Nothing, Want::Leave(true)));
        v.pages.trouble = Some("Windows still opens PixelR in the place of its own programs, so it stays. Try again and allow the change.".into());
        let hits = picture("leave-all", &v, true);
        assert!(at(&hits, Hit::LeaveAll(false)));
        v.pages.trouble = None;
        v.working = true;
        picture("leave-working", &v, false);
        assert_eq!((v.click(Hit::Leave), v.click(Hit::Enough), v.click(Hit::LeaveAll(false))), (Want::Nothing, Want::Nothing, Want::Nothing), "once it goes, it goes");
        assert_eq!((v.key(Key::Enter), v.insert("a")), (Want::Nothing, Want::Nothing));
        v.working = false;
        for (name, all) in [("leave-gone", false), ("leave-gone-all", true)] {
            v.welcome = Some(Stage::Leave(Leaving { leads: true, admin: true, all, gone: true }));
            let hits = picture(name, &v, false);
            assert_eq!(hits.iter().map(|h| h.1.clone()).collect::<Vec<_>>(), [Hit::Enough]);
        }
        v.size = (640.0, 440.0);
        v.welcome = Some(Stage::Leave(Leaving { leads: true, admin: true, ..Leaving::default() }));
        let hits = picture("leave-narrow", &v, false);
        assert!(hits.len() == 3 && hits.iter().all(|h| h.0.x >= 0.0 && h.0.y >= 0.0 && h.0.bottom() <= 440.0 && h.0.right() <= 640.0), "{hits:?}");
    }

    #[test]
    fn picture_settings() {
        let mut v = made_up((1000.0, 700.0));
        v.click(Hit::Page(Page::Settings));
        v.defaults = Defaults { folders: true, ..Defaults::default() };
        v.ptr = Pointer { at: Some((600.0, 220.0)), down: false };
        let hits = picture("settings", &v, false);
        let at = |hit: Hit| hits.iter().any(|(_, h)| *h == hit);
        assert!(at(Hit::Default(What::Folders, false)) && at(Hit::Default(What::Tasks, true)) && at(Hit::Default(What::Network, true)) && at(Hit::Default(What::Pickers, true)) && at(Hit::Background(true)));
        v.size = (640.0, 440.0);
        v.background = true;
        // The explorer has one more.
        v.role = Role::Files;
        let hits = picture("settings-files-narrow", &v, false);
        assert!(hits.iter().filter(|(_, h)| matches!(h, Hit::Langs | Hit::Remember(_) | Hit::Smooth(_))).map(|(r, _)| r.bottom()).fold(0.0, f32::max) <= 440.0);
        assert!(hits.iter().any(|(_, h)| *h == Hit::Smooth(true)));
        v.role = Role::Tasks;
        let hits = picture("settings-narrow", &v, true);
        // Nothing in the sidebar lies over another, however low the window is.
        let mut nav: Vec<_> = hits.iter().filter(|(_, h)| matches!(h, Hit::Page(p) if *p != Page::About) || matches!(h, Hit::OtherWindow)).map(|(r, _)| *r).collect();
        nav.sort_by(|a, b| a.y.total_cmp(&b.y));
        assert_eq!(nav.len(), 11);
        assert!(nav.windows(2).all(|w| w[0].bottom() <= w[1].y) && nav[10].bottom() <= 440.0);
    }

    #[test]
    fn a_switch_says_when_its_program_is_gone() {
        let mut v = made_up((1000.0, 700.0));
        v.click(Hit::Page(Page::Settings));
        let says = |v: &View| v.settings().iter().filter(|l| l.what == GONE).map(|l| (l.name, l.on)).collect::<Vec<_>>();
        v.defaults = Defaults { tasks: true, network: true, gone: true, ..Defaults::default() };
        assert_eq!(says(&v), [("Replace Task Manager", true), ("Network speed of each app", true)]);
        picture("settings-gone", &v, false);
        v.defaults = Defaults { network: true, gone: true, ..Defaults::default() };
        assert_eq!(says(&v), [("Network speed of each app", true)]);
        v.defaults = Defaults { tasks: true, network: true, ..Defaults::default() };
        assert!(says(&v).is_empty());
    }

    #[test]
    fn picture_choosing_a_language() {
        for (name, size, light) in [("languages", (1000.0, 700.0), false), ("languages-narrow", (640.0, 440.0), true), ("languages-high", (820.0, 1000.0), false)] {
            let mut v = made_up(size);
            v.click(Hit::Page(Page::Settings));
            assert_eq!((v.click(Hit::Langs), v.langs), (Want::Nothing, true));
            let hits = picture(name, &v, light);
            let all: Vec<_> = hits.iter().filter(|h| matches!(h.1, Hit::Lang(_))).map(|h| h.0).collect();
            assert_eq!(all.len(), LANGS.len());
            for (i, a) in all.iter().enumerate() {
                assert!(a.x >= 0.0 && a.y >= 0.0 && a.right() <= size.0 && a.bottom() <= size.1, "{name}: {a:?}");
                assert!(all[i + 1..].iter().all(|b| a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y), "{name}: {a:?}");
            }
        }
    }

    #[test]
    fn the_languages_close_by_themselves() {
        let mut v = made_up((1000.0, 700.0));
        v.role = Role::Files;
        v.click(Hit::Page(Page::Settings));
        v.click(Hit::Langs);
        // Escape closes them first, and only then the page.
        assert_eq!((v.key(Key::Escape), v.langs, v.page), (Want::Nothing, false, Page::Settings));
        v.click(Hit::Langs);
        assert_eq!((v.click(Hit::Langs), v.langs), (Want::Nothing, false), "once more on the card");
        v.click(Hit::Langs);
        assert_eq!((v.click(Hit::CloseMenu), v.langs), (Want::Nothing, false), "beside them");
        v.click(Hit::Langs);
        assert_eq!((v.click(Hit::Lang(lang::Lang::Tamil)), v.langs), (Want::Lang(lang::Lang::Tamil), false));
    }

    #[test]
    fn standing_in_for_windows_is_the_users_choice() {
        let mut v = made_up((1000.0, 700.0));
        assert_eq!(v.click(Hit::Default(What::Folders, true)), Want::Default(What::Folders, true));
        assert_eq!(v.defaults, Defaults::default(), "only once it really does");
    }
}
