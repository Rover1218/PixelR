// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The words for what the window shows only as a picture, and what kind of
//! thing each is, for those who hear it.

use super::list::Pick;
use super::view::{Hit, Page, View};
use crate::files::pick_draw::PickHit;
use crate::files::syncing::Act;
use crate::files::draw::{FileHit, PeekHit};
use crate::files::slides::Step as Slide;
use crate::files::query::TAG;
use crate::files::tags::Tag;
use crate::files::view::{Cmd, Files, Panel};
use crate::layout::RectF;
use crate::reader::{self, Element, Kind};

fn cmd(c: Cmd) -> &'static str {
    match c {
        Cmd::Open => "Open",
        Cmd::Back => "Back",
        Cmd::Forward => "Forward",
        Cmd::Up => "Up",
        Cmd::Refresh => "Refresh",
        Cmd::Cut => "Cut",
        Cmd::Copy => "Copy",
        Cmd::Paste => "Paste",
        Cmd::Rename => "Rename",
        Cmd::Recycle | Cmd::Delete => "Delete",
        Cmd::NewFolder => "New folder",
        Cmd::NewFile => "New file",
        Cmd::Pack(_) | Cmd::PackWith => "Pack",
        Cmd::Send => "Send",
        Cmd::Get => "Get files",
        Cmd::Unpack => "Unpack",
        Cmd::NewTab => "New tab",
        Cmd::CloseTab => "Close tab",
        Cmd::Undo => "Undo",
        Cmd::Redo => "Redo",
        Cmd::Grid => "As pictures",
        Cmd::Hidden => "Show hidden files",
        Cmd::Preview => "Preview",
        Cmd::TwoPanes => "Two panes",
        Cmd::Sizes => "Folder sizes",
        Cmd::KeepSearch => "Keep this search",
        Cmd::Tag(None) => "No colour",
        Cmd::Tag(Some(t)) => t.words(),
        _ => "",
    }
}

fn of_file(h: &FileHit) -> Option<(Kind, &'static str)> {
    Some(match h {
        FileHit::Row(_) => (Kind::Row, ""),
        FileHit::Tab(_) => (Kind::Tab, "tab"),
        FileHit::Cmd(c) => (Kind::Button, cmd(*c)),
        FileHit::Search => (Kind::Edit, "Search"),
        FileHit::Address => (Kind::Edit, "Address"),
        FileHit::Box(secret) => (Kind::Edit, if *secret { "Password" } else { "Answer" }),
        FileHit::Sort(_) => (Kind::Button, "sort"),
        FileHit::TickAll => (Kind::Button, "Choose all"),
        FileHit::Sync(_, act) => (Kind::Button, match act {
            Act::Now => "Sync now",
            Act::Pause(true) => "Pause",
            Act::Pause(false) => "Go on",
            Act::Remove => "Stop keeping these in sync",
            Act::Open | Act::Gone(..) => "",
        }),
        FileHit::Panel(Panel::Sieve) => (Kind::Button, "Filter"),
        FileHit::Panel(Panel::Style) => (Kind::Button, "View"),
        FileHit::Panel(Panel::Send) => (Kind::Button, "Send"),
        FileHit::Panel(Panel::Get) => (Kind::Button, "Get files"),
        FileHit::TakeOut(_) => (Kind::Button, "Take it out safely"),
        FileHit::RecentPlace(_) => (Kind::Button, "Show in folder"),
        FileHit::Recent(_) | FileHit::Into(_) => (Kind::Row, ""),
        FileHit::Only(TAG, value) => (Kind::Button, value.and_then(Tag::named).map_or("No colour", Tag::words)),
        // Rows tell themselves whether they are chosen.
        FileHit::Beside(_) | FileHit::Tick(_) | FileHit::Blank | FileHit::Job | FileHit::Scroll(_) | FileHit::CloseMenu | FileHit::PanelRoom | FileHit::ClosePanel => return None,
        _ => (Kind::Button, ""),
    })
}

/// What a thing that can be clicked is. None: nothing one would want to hear of.
fn of(h: &Hit) -> Option<(Kind, &'static str)> {
    Some(match h {
        Hit::File(h) | Hit::Other(h) => return of_file(h),
        Hit::Row(_) | Hit::TableRow(_) | Hit::PastRow(_) | Hit::Sensor(_) => (Kind::Row, ""),
        Hit::Page(_) | Hit::Part(_) => (Kind::Tab, ""),
        Hit::Search => (Kind::Edit, "Search"),
        Hit::Pick(PickHit::Name) => (Kind::Edit, "Name of the file"),
        Hit::Pick(PickHit::Kinds) => (Kind::Button, "Kind"),
        Hit::ClearSearch => (Kind::Button, "Clear the search"),
        Hit::Fold(_) | Hit::FoldNode(_) => (Kind::Button, "Open or close"),
        Hit::Back => (Kind::Button, "Back"),
        Hit::Peek(PeekHit::Close) => (Kind::Button, "Close"),
        Hit::Peek(PeekHit::Play) => (Kind::Button, "Play or pause"),
        Hit::Peek(PeekHit::Mute) => (Kind::Button, "Sound on or off"),
        Hit::Peek(PeekHit::Page { next, .. }) => (Kind::Button, if *next { "Forward" } else { "Back" }),
        Hit::Peek(PeekHit::Seek(_)) => return None,
        Hit::Columns => (Kind::Button, "Columns"),
        Hit::Langs => (Kind::Button, "Language"),
        Hit::CopyCode => (Kind::Button, "Copy the code"),
        Hit::PauseSending(_, on) => (Kind::Button, if *on { "Pause" } else { "Go on" }),
        Hit::TurnAway(_) => (Kind::Button, "Stop"),
        // It is pulled with the mouse.
        Hit::Aim => return None,
        Hit::Slide(step) => (Kind::Button, match step {
            Slide::Next => "Forward",
            Slide::Back => "Back",
            Slide::Play => "Play or pause",
            Slide::End => "Close",
            Slide::First | Slide::Last => "",
        }),
        Hit::Rule(to) => (Kind::Button, if *to { "is off" } else { "is on" }),
        Hit::Sort(_) | Hit::TableSort(_) | Hit::PastSort(_) => (Kind::Button, "sort"),
        Hit::Background(to) | Hit::Updates(to) | Hit::LeaveAll(to) | Hit::Ready(to) | Hit::Remember(to) | Hit::Smooth(to) | Hit::Default(_, to) => (Kind::Button, if *to { "is off" } else { "is on" }),
        Hit::Core(_) => (Kind::Button, "processor"),
        Hit::Blank | Hit::Moment(_) | Hit::PastDay(_) | Hit::Scroll(_) | Hit::CloseMenu => return None,
        _ => (Kind::Button, ""),
    })
}

/// What can be reached: what a menu or a question lies over can't be.
fn reachable(hits: &[(RectF, Hit)]) -> &[(RectF, Hit)] {
    let over = hits.iter().rposition(|(_, h)| matches!(h, Hit::CloseMenu | Hit::File(FileHit::CloseMenu | FileHit::ClosePanel))).map_or(0, |i| i + 1);
    &hits[over..]
}

impl View {
    /// The number the reader knows a thing by. It stands for that very thing: in
    /// the same row there may be another file by the time it is pressed.
    fn id(&self, h: &Hit) -> i32 {
        let file = |f: &Files, h: &FileHit| match h {
            FileHit::Row(r) => format!("{} {:?} {:?}", f.tab().id, f.tab().place, f.key(*r)),
            FileHit::Tab(i) => format!("tab {:?}", f.tabs.get(*i).map(|t| t.id)),
            // What it is the answer to.
            FileHit::Answer => format!("{:?}", f.ask.as_ref().map(|a| &a.what)),
            other => format!("{} {other:?}", f.tab().id >> 32),
        };
        reader::id_of(&match h {
            Hit::File(h) => file(&self.files, h),
            Hit::Other(h) => self.other.as_ref().map_or_else(String::new, |o| file(o, h)),
            // Its value changes with every press, but it is the same switch.
            Hit::Background(_) => "background".into(),
            Hit::Remember(_) => "remember".into(),
            Hit::Smooth(_) => "smooth".into(),
            Hit::Default(what, _) => format!("default {what:?}"),
            // These are about what is chosen.
            Hit::End | Hit::Force | Hit::Menu(_) => format!("{h:?} {:?}", self.picks()),
            other => format!("{other:?}"),
        })
    }

    fn is_chosen(&self, h: &Hit) -> bool {
        match h {
            Hit::File(FileHit::Row(r)) => self.files.is_picked(*r),
            Hit::Other(FileHit::Row(r)) => self.other.as_ref().is_some_and(|o| o.is_picked(*r)),
            Hit::File(FileHit::Tab(i)) => self.files.at == *i,
            Hit::Other(FileHit::Tab(i)) => self.other.as_ref().is_some_and(|o| o.at == *i),
            Hit::Row(p) => self.is_chosen_row(p),
            Hit::TableRow(k) => self.pages.table(self.page).is_some_and(|t| t.is_picked(k)),
            Hit::Page(p) => self.page == *p,
            Hit::Part(p) => self.part == *p,
            _ => false,
        }
    }

    /// Where the keyboard is: a box that is typed into, or the chosen row.
    fn focused(&self) -> Option<Hit> {
        if self.page == Page::Files {
            if let Some(ask) = &self.files.ask {
                let typed = !matches!(ask.what, crate::files::view::Asked::Delete(_) | crate::files::view::Asked::Convert(_) | crate::files::view::Asked::Free(_) | crate::files::view::Asked::Sync { .. } | crate::files::view::Asked::Replace(_) | crate::files::view::Asked::Trust { .. } | crate::files::view::Asked::ServerDelete(..) | crate::files::view::Asked::To { .. } | crate::files::view::Asked::EmptyBin { .. });
                return Some(Hit::File(if typed { FileHit::Box(ask.in_secret) } else { FileHit::Answer }));
            }
            if self.address.is_some() {
                return Some(Hit::File(FileHit::Address));
            }
            return if self.searching { Some(Hit::File(FileHit::Search)) } else { self.files.tab().cursor.map(|r| Hit::File(FileHit::Row(r))) };
        }
        if self.searching {
            return Some(Hit::Search);
        }
        match self.page {
            Page::Processes => self.picked.clone().map(|p: Pick| Hit::Row(p)),
            page => self.pages.table(page)?.picked.clone().map(Hit::TableRow),
        }
    }

    /// All that is on the window now, and where the keyboard is.
    pub fn spoken(&self, texts: &[(RectF, String)], hits: &[(RectF, Hit)]) -> (Vec<Element>, Option<i32>) {
        let pressed = reachable(hits).iter().filter_map(|(r, h)| of(h).map(|(kind, words)| (*r, kind, self.id(h), words, self.is_chosen(h)))).collect();
        (reader::elements(texts, pressed, self.sidebar_w()), self.focused().map(|h| self.id(&h)))
    }

    /// What a press by the reader does, for one of its numbers.
    pub fn pressed(&self, hits: &[(RectF, Hit)], number: i32) -> Option<Hit> {
        reachable(hits).iter().rev().map(|(_, h)| h).find(|h| of(h).is_some() && self.id(h) == number).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::view::tests::listing;
    use crate::taskmgr::sys::Machine;

    #[test]
    fn a_press_is_for_the_very_file_it_was_meant_for() {
        let mut v = View::new(Machine::default());
        v.page = Page::Files;
        v.files = Files::new(r"C:\Work".into());
        let read = |v: &mut View, names: &[&str]| {
            let (id, place) = (v.files.tab().id, v.files.tab().place.clone());
            v.files.read(id, &place, Ok(listing(names)));
        };
        let r = RectF { x: 300.0, y: 10.0, w: 50.0, h: 20.0 };
        let row = |i| (r, Hit::File(FileHit::Row(i)));
        read(&mut v, &["notes.txt"]);
        let (all, _) = v.spoken(&[(r, "notes.txt".into())], &[row(0)]);
        let notes = all[0].id;
        assert_eq!(v.pressed(&[row(0)], notes), Some(Hit::File(FileHit::Row(0))));
        // Another one is in that row now, and it is in the next.
        read(&mut v, &["a new.exe", "notes.txt"]);
        assert_eq!(v.pressed(&[row(0), row(1)], notes), Some(Hit::File(FileHit::Row(1))));
        read(&mut v, &["a new.exe"]);
        assert_eq!(v.pressed(&[row(0)], notes), None, "it is gone");
        // Under a question nothing can be pressed, and its answer is its own.
        v.files.pick(0, false, false);
        v.file_cmd(Cmd::Rename);
        let under = [row(0), (r, Hit::File(FileHit::CloseMenu)), (r, Hit::File(FileHit::Answer))];
        let (all, _) = v.spoken(&[(r, "Rename".into())], &under);
        assert_eq!((all.len(), v.pressed(&under, all[0].id)), (1, Some(Hit::File(FileHit::Answer))));
        assert_eq!(v.pressed(&under, v.id(&row(0).1)), None);
        v.files.ask = None;
        v.file_cmd(Cmd::Delete);
        assert_eq!(v.pressed(&under, all[0].id), None, "that was the other question");
    }
}
