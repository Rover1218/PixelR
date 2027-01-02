// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What a button without words is for: said beside it when the pointer rests
//! on it, with its keys.

use super::draw::{Hits, name_of};
use super::view::{Hit, Role, View};
use crate::files::draw::{FileHit, PeekHit};
use crate::files::syncing::Act;
use crate::files::view::{Cmd, Panel};
use crate::layout::RectF;
use crate::ui::charts::sheet;
use crate::ui::controls::{faint, ink};
use crate::ui::motion::{self, Moved};
use crate::ui::painter::{Align, Painter, TextStyle};

/// How long the pointer has to rest.
pub const RESTS_MS: u32 = 450;

#[derive(Clone, PartialEq, Debug)]
pub struct Hint {
    /// What it is about.
    pub at: RectF,
    pub name: String,
    /// The name is a folder's: it isn't translated.
    is_name: bool,
    pub keys: &'static str,
    /// What it does, where the name doesn't say it.
    pub about: &'static str,
}

/// Name, keys and what it does.
type Words = (&'static str, &'static str, &'static str);

fn of_command(c: Cmd, can_undo: bool) -> Option<Words> {
    Some(match c {
        Cmd::Back => ("Back", "Alt+←", ""),
        Cmd::Forward => ("Forward", "Alt+→", ""),
        Cmd::Up => ("Up", "Alt+↑", ""),
        Cmd::Refresh => ("Refresh", "F5", ""),
        Cmd::NewTab => ("New tab", "Ctrl+T", ""),
        Cmd::NewFolder => ("New folder", "Ctrl+Shift+N", ""),
        Cmd::NewFile => ("New file", "", ""),
        Cmd::Cut => ("Cut", "Ctrl+X", ""),
        Cmd::Copy => ("Copy", "Ctrl+C", ""),
        Cmd::Paste => ("Paste", "Ctrl+V", ""),
        Cmd::Rename => ("Rename", "F2", ""),
        Cmd::Recycle => ("Delete", "Del", ""),
        Cmd::Pack(_) => ("Pack", "", ""),
        Cmd::Unpack => ("Unpack", "", ""),
        Cmd::Send => ("Send", "", "To a phone, or to someone far away"),
        Cmd::Get => ("Get files", "", "From a phone, or from someone far away"),
        Cmd::Undo if can_undo => ("Undo", "Ctrl+Z", ""),
        Cmd::Undo => ("Undo", "Ctrl+Z", "There is nothing to undo"),
        Cmd::Sizes => ("Folder sizes", "", "How much room each folder takes"),
        Cmd::Grid => ("As pictures", "Ctrl+G", "Large pictures instead of a list"),
        Cmd::Hidden => ("Show hidden files", "Ctrl+H", ""),
        Cmd::Preview => ("Preview", "Ctrl+P", "See what is in a file without opening it"),
        Cmd::TwoPanes => ("Two panes", "F7", "Two folders side by side"),
        Cmd::KeepSearch => ("Keep this search", "", "It stands in the sidebar then"),
        _ => return None,
    })
}

fn of(h: &Hit, can_undo: bool) -> Option<Words> {
    Some(match h {
        Hit::File(FileHit::Cmd(c)) | Hit::Other(FileHit::Cmd(c)) => return of_command(*c, can_undo),
        Hit::File(FileHit::Panel(Panel::Sieve)) | Hit::Other(FileHit::Panel(Panel::Sieve)) => ("Filter", "", "By kind, size, day or colour"),
        Hit::File(FileHit::Panel(Panel::Style)) | Hit::Other(FileHit::Panel(Panel::Style)) => ("View", "", "How this folder looks, and in which groups"),
        Hit::File(FileHit::Sync(_, act)) | Hit::Other(FileHit::Sync(_, act)) => match act {
            Act::Now => ("Sync now", "", ""),
            Act::Pause(true) => ("Pause", "", ""),
            Act::Pause(false) => ("Go on", "", ""),
            Act::Remove => ("Stop keeping these in sync", "", "Both folders keep their files"),
            Act::Open | Act::Gone(..) => return None,
        },
        Hit::File(FileHit::TakeOut(_)) | Hit::Other(FileHit::TakeOut(_)) => ("Take it out safely", "", ""),
        Hit::File(FileHit::RecentPlace(_)) | Hit::Other(FileHit::RecentPlace(_)) => ("Show in folder", "", ""),
        Hit::File(FileHit::TickAll) | Hit::Other(FileHit::TickAll) => ("Choose all", "Ctrl+A", ""),
        Hit::Peek(PeekHit::Close) => ("Close", "Ctrl+P", ""),
        Hit::Aim => ("Find by its window", "", "Pull this onto a window to see its process"),
        Hit::Columns => ("Columns", "", "Choose what the list shows"),
        Hit::ClearSearch => ("Clear the search", "", ""),
        Hit::PauseSending(Some(_), true) => ("Pause", "", ""),
        Hit::PauseSending(Some(_), false) => ("Go on", "", ""),
        Hit::TurnAway(_) => ("Stop", "", "Only this PC gets nothing more"),
        _ => return None,
    })
}

impl View {
    /// What the pointer rests on, if there is something to say about it.
    pub fn hint_at(&self, hits: &Hits, (x, y): (f32, f32)) -> Option<Hint> {
        let (at, hit) = hits.iter().rev().find(|(r, _)| r.contains(x, y))?;
        let says = |name: &str, is_name, keys, about| Some(Hint { at: *at, name: name.into(), is_name, keys, about });
        // In a narrow window the sidebar has only symbols.
        match hit {
            Hit::Page(page) if !self.is_wide() => return says(name_of(*page), false, "", ""),
            Hit::OtherWindow if !self.is_wide() => return says(if self.role == Role::Files { "Task Manager" } else { "Files" }, false, "", ""),
            Hit::Home if !self.is_wide() => return says("Home", false, "", ""),
            Hit::Shortcut(path) if !self.is_wide() => return says(&self.shortcuts.iter().find(|s| s.path == *path)?.name, true, "", ""),
            _ => {}
        }
        let (name, keys, about) = of(hit, self.files.can_undo())?;
        says(name, false, keys, about)
    }

    /// Over everything else. It isn't there for those who hear the window: they
    /// are told the same by the button itself.
    pub fn draw_hint(&self, p: &mut Painter) {
        let Some(h) = &self.hint else { return };
        const PAD: f32 = 12.0;
        const GAP: f32 = 14.0;
        let name = TextStyle { size: 13.0, weight: 600, color: ink(), ..TextStyle::default() };
        let small = TextStyle { size: 12.0, color: faint(0xB4), ..TextStyle::default() };
        p.unheard(|p| {
            let named = if h.is_name { p.name_width(&h.name, &name) } else { p.text_width(&h.name, &name) }.ceil() + 1.0;
            let keyed = if h.keys.is_empty() { 0.0 } else { GAP + p.name_width(h.keys, &small).ceil() + 1.0 };
            let told = if h.about.is_empty() { 0.0 } else { p.text_width(h.about, &small).ceil() + 1.0 };
            let size = ((named + keyed).max(told) + 2.0 * PAD, if h.about.is_empty() { 32.0 } else { 50.0 });
            let r = place(h.at, size, self.size);
            let part = p.motion().appears(motion::key(("hint", h.at.x.to_bits(), h.at.y.to_bits())), motion::SOON);
            p.moved(Moved::coming(part, (0.0, if r.y > h.at.y { -4.0 } else { 4.0 })), |p| {
                sheet(p, r, 6.0);
                let line = RectF { x: r.x + PAD, y: r.y + 6.0, w: r.w - 2.0 * PAD, h: 20.0 };
                if h.is_name { p.name(&h.name, line, &name) } else { p.text(&h.name, line, &name) }
                p.name(h.keys, line, &TextStyle { align: Align::Right, ..small });
                p.text(h.about, RectF { y: line.y + 19.0, h: 18.0, ..line }, &small);
            });
        });
    }
}

/// Below what it is about, or above it where there is no room; always whole.
fn place(about: RectF, (w, h): (f32, f32), window: (f32, f32)) -> RectF {
    const EDGE: f32 = 8.0;
    const AWAY: f32 = 6.0;
    let w = w.min(window.0 - 2.0 * EDGE);
    let below = about.bottom() + AWAY;
    let y = if below + h <= window.1 - EDGE { below } else { about.y - AWAY - h };
    RectF { x: (about.x + (about.w - w) / 2.0).clamp(EDGE, window.0 - EDGE - w), y, w, h }
}

#[cfg(test)]
mod tests {
    use super::super::draw::tests::{made_up, picture};
    use super::*;
    use crate::taskmgr::view::Page;

    fn files() -> View {
        let mut v = made_up((1000.0, 700.0));
        v.role = Role::Files;
        v.click(Hit::Page(Page::Files));
        v
    }

    #[test]
    fn every_button_without_words_says_what_it_is_for() {
        let mut v = files();
        v.click(Hit::Shortcut(r"C:\Work".into()));
        let hits = picture("hints-none", &v, false);
        // All that stand in the row of symbols, and above it.
        for c in [Cmd::Back, Cmd::Forward, Cmd::Up, Cmd::Refresh, Cmd::NewFile, Cmd::Paste, Cmd::Undo, Cmd::Sizes, Cmd::Grid, Cmd::Hidden, Cmd::Preview, Cmd::TwoPanes] {
            let Some((r, _)) = hits.iter().find(|h| h.1 == Hit::File(FileHit::Cmd(c))) else { continue };
            let hint = v.hint_at(&hits, (r.x + 3.0, r.y + 3.0)).unwrap_or_else(|| panic!("{c:?} says nothing"));
            assert!(!hint.name.is_empty() && hint.at == *r, "{c:?}");
        }
        assert_eq!(of(&Hit::File(FileHit::Cmd(Cmd::TwoPanes)), false).unwrap().1, "F7");
        assert_eq!(of(&Hit::File(FileHit::Cmd(Cmd::Preview)), false).unwrap().1, "Ctrl+P");
        assert_ne!(of(&Hit::File(FileHit::Cmd(Cmd::Undo)), false), of(&Hit::File(FileHit::Cmd(Cmd::Undo)), true), "whether there is something to undo");
        for h in [Hit::File(FileHit::Panel(Panel::Sieve)), Hit::File(FileHit::Panel(Panel::Style)), Hit::Peek(PeekHit::Close), Hit::Aim, Hit::Columns] {
            assert!(of(&h, false).is_some(), "{h:?}");
        }
        assert_eq!(of(&Hit::File(FileHit::Row(0)), false), None, "a file says its name itself");
        assert_eq!(v.hint_at(&hits, (-5.0, -5.0)), None);
    }

    #[test]
    fn a_hint_never_leaves_the_window_nor_covers_its_button() {
        let window = (640.0, 440.0);
        for about in [RectF { x: 600.0, y: 96.0, w: 32.0, h: 32.0 }, RectF { x: 2.0, y: 400.0, w: 34.0, h: 34.0 }, RectF { x: 300.0, y: 10.0, w: 32.0, h: 32.0 }] {
            let r = place(about, (260.0, 52.0), window);
            assert!(r.x >= 0.0 && r.y >= 0.0 && r.right() <= window.0 && r.bottom() <= window.1 && r.w == 260.0, "{r:?}");
            assert!(r.y >= about.bottom() || r.bottom() <= about.y, "{r:?} over {about:?}");
        }
    }

    #[test]
    fn picture_a_hint() {
        let mut v = files();
        v.click(Hit::Shortcut(r"C:\Work".into()));
        let hits = picture("hints-none", &v, false);
        for (name, c, light) in [("hint-sizes", Cmd::Sizes, false), ("hint-undo", Cmd::Undo, true), ("hint-panes", Cmd::TwoPanes, false)] {
            let r = hits.iter().find(|h| h.1 == Hit::File(FileHit::Cmd(c))).unwrap().0;
            v.ptr.at = Some((r.x + 5.0, r.y + 5.0));
            v.hint = v.hint_at(&hits, (r.x + 5.0, r.y + 5.0));
            assert!(v.hint.is_some());
            let with = picture(name, &v, light);
            assert_eq!(with.len(), hits.len(), "it can't be clicked, and takes nothing away");
        }
    }
}
