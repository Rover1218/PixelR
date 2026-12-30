// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What stands below the files when another program asks for one: the name, the
//! kinds of files, and the two buttons.

use super::pick::{Mode, Pick};
use crate::layout::RectF;
use crate::ui::charts::sheet;
use crate::ui::controls::{BUTTON_H, Pointer, R_CONTROL, button, faint, hairline, ink, line_fill};
use crate::ui::painter::{Painter, TextStyle};

/// How high all of it is.
pub const H: f32 = 62.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PickHit {
    Name,
    /// Opens or closes the list of kinds.
    Kinds,
    Kind(usize),
    Ok,
    Cancel,
    /// Windows' own window instead, for this program from now on.
    Windows,
}

pub fn draw(pick: &Pick, p: &mut Painter, r: RectF, ptr: &Pointer, hits: &mut Vec<(RectF, PickHit)>) {
    const KINDS_W: f32 = 190.0;
    hairline(p, r.x, r.y, r.w);
    let cy = r.y + r.h / 2.0;
    let no = button(p, ptr, r.right(), cy, "Cancel", false);
    let (verb, is_theirs) = pick.verb();
    // The program's words are as they are, in whatever language.
    let verb = if is_theirs { crate::lang::named(&verb) } else { verb };
    let ok = button(p, ptr, no.x - 8.0, cy, &verb, false);
    p.round_rect_stroke(ok, R_CONTROL, 1.5, p.theme.accent);
    hits.push((no, PickHit::Cancel));
    hits.push((ok, PickHit::Ok));
    let mut right = ok.x - 12.0;
    let kinds = &pick.ask.filters;
    let mut list = None;
    if pick.ask.mode != Mode::Folder && !kinds.is_empty() {
        let w = KINDS_W.min((right - r.x) * 0.42);
        let k = RectF { x: right - w, y: cy - BUTTON_H / 2.0, w, h: BUTTON_H };
        p.round_rect(k, R_CONTROL, line_fill(pick.shows_kinds, ptr.look(k)));
        p.round_rect_stroke(k, R_CONTROL, 1.0, faint(0x20));
        p.name(&kinds[pick.kind].name, RectF { x: k.x + 10.0, w: k.w - 34.0, ..k }, &TextStyle { size: 12.5, color: ink(), ..TextStyle::default() });
        p.icon('\u{E70E}', RectF { x: k.right() - 24.0, w: 14.0, ..k }, 9.0, faint(0xC0));
        hits.push((k, PickHit::Kinds));
        list = pick.shows_kinds.then_some(k);
        right = k.x - 8.0;
    }
    let b = RectF { x: r.x, y: cy - 16.0, w: (right - r.x).max(60.0), h: 32.0 };
    p.round_rect(b, R_CONTROL, faint(0x0B));
    p.round_rect_stroke(b, R_CONTROL, 1.0, faint(0x20));
    if pick.typing {
        p.round_rect(RectF { x: b.x + 1.0, y: b.bottom() - 2.0, w: b.w - 2.0, h: 2.0 }, 1.0, p.theme.accent);
    }
    let hint = if pick.ask.mode == Mode::Folder { "This folder" } else { "Name of the file" };
    pick.name.draw(p, RectF { x: b.x + 10.0, w: b.w - 20.0, ..b }, hint, pick.typing);
    hits.push((b, PickHit::Name));
    if let Some(k) = list {
        draw_kinds(pick, p, k, ptr, hits);
    }
}

/// All kinds, above the one that is chosen.
fn draw_kinds(pick: &Pick, p: &mut Painter, k: RectF, ptr: &Pointer, hits: &mut Vec<(RectF, PickHit)>) {
    const ONE: f32 = 30.0;
    const PAD: f32 = 6.0;
    // As many as there is room for: some programs know fifty.
    let most = ((k.y - 40.0) / ONE) as usize;
    let n = pick.ask.filters.len();
    let from = pick.kind.saturating_sub(most / 2).min(n.saturating_sub(most));
    let shown = n.min(most);
    let h = shown as f32 * ONE + 2.0 * PAD;
    let w = k.w.max(250.0);
    let r = RectF { x: k.right() - w, y: k.y - 6.0 - h, w, h };
    p.over();
    sheet(p, r, 8.0);
    for (row, (i, f)) in pick.ask.filters.iter().enumerate().skip(from).take(shown).enumerate() {
        let one = RectF { x: r.x + PAD, y: r.y + PAD + row as f32 * ONE, w: r.w - 2.0 * PAD, h: ONE - 2.0 };
        p.round_rect(one, R_CONTROL, line_fill(i == pick.kind, ptr.look(one)));
        p.name(&f.name, RectF { x: one.x + 10.0, w: one.w - 20.0, ..one }, &TextStyle { size: 13.0, weight: if i == pick.kind { 600 } else { 400 }, color: ink(), ..TextStyle::default() });
        hits.push((one, PickHit::Kind(i)));
    }
}

/// At the right of the line above it: a way out, should a program not get along
/// with this window.
pub fn draw_way_out(p: &mut Painter, r: RectF, ptr: &Pointer, hits: &mut Vec<(RectF, PickHit)>) {
    let st = TextStyle { size: 12.0, color: faint(0xB0), ..TextStyle::default() };
    let w = p.text_width("Use Windows' window here", &st).ceil() + 16.0;
    let b = RectF { x: r.right() - w, y: r.y + (r.h - 24.0) / 2.0, w, h: 24.0 };
    p.round_rect(b, R_CONTROL, line_fill(false, ptr.look(b)));
    p.text("Use Windows' window here", RectF { x: b.x + 8.0, ..b }, &st);
    hits.push((b, PickHit::Windows));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::pick::{Filter, Request};
    use crate::files::view::{Asked, Place, Want as FileWant};
    use crate::taskmgr::draw::tests::{made_up, picture};
    use crate::taskmgr::view::{Hit, Key, Role, View, Want};
    use std::path::Path;

    fn asked(size: (f32, f32), mode: Mode, change: impl FnOnce(&mut Request)) -> View {
        let kinds = [("Text files (*.txt)", "*.txt"), ("Pictures (*.png, *.jpg)", "*.png;*.jpg"), ("All files (*.*)", "*.*")];
        let mut ask = Request { mode, filters: kinds.map(|(n, s)| Filter { name: n.into(), spec: s.into() }).into(), filter_index: 1, default_ext: "txt".into(), overwrite_prompt: true, app: "notes.exe".into(), ..Request::default() };
        change(&mut ask);
        let mut v = made_up(size);
        v.role = Role::Files;
        v.click(Hit::Home);
        v.files.pick = Some(Pick::new(ask));
        v.files.go(Place::Folder(r"C:\Work".into()));
        let mut l = crate::files::folder::Listing::default();
        for (name, dir) in [("Letters", true), ("Pictures", true), ("draft.txt", false), ("notes.txt", false), ("photo.png", false), ("set up.exe", false)] {
            l.push(name, if dir { 0 } else { 12_000 }, 134_100_000_000_000_000, if dir { 0x10 } else { 0 });
        }
        let id = v.files.tab().id;
        v.files.read(id, &Place::Folder(r"C:\Work".into()), Ok(l));
        v
    }

    fn name(v: &View) -> &str {
        &v.files.pick.as_ref().unwrap().name.text
    }

    #[test]
    fn picture_choosing_for_another_program() {
        for (shot, size, mode, light) in [("pick-open", (1000.0, 640.0), Mode::Open, false), ("pick-save", (1000.0, 640.0), Mode::Save, true), ("pick-folder", (640.0, 460.0), Mode::Folder, false)] {
            let mut v = asked(size, mode, |r| r.file_name = if mode == Mode::Save { "Letter.txt".into() } else { String::new() });
            if mode == Mode::Open {
                v.click(Hit::File(crate::files::draw::FileHit::Row(2)));
                v.click(Hit::Pick(PickHit::Kinds));
            }
            let hits = picture(shot, &v, light);
            let at = |h: PickHit| hits.iter().find(|x| x.1 == Hit::Pick(h)).map(|x| x.0);
            let [ok, no, box_] = [PickHit::Ok, PickHit::Cancel, PickHit::Name].map(|h| at(h).unwrap());
            assert!(box_.right() < ok.x && ok.right() < no.x && no.right() <= size.0 && no.bottom() <= size.1, "{shot}");
            assert_eq!((at(PickHit::Kinds).is_some(), at(PickHit::Kind(2)).is_some()), (mode != Mode::Folder, mode == Mode::Open), "{shot}");
            assert!(!hits.iter().any(|h| matches!(h.1, Hit::OtherWindow | Hit::Page(_))), "nothing else can be begun from here");
            assert_eq!(v.files.rows(), match mode { Mode::Folder => 2, _ => 4 });
        }
        let mut v = asked((820.0, 560.0), Mode::Save, |r| r.file_name = "notes.txt".into());
        v.files.ask = Some(crate::files::view::Ask::of(Asked::Replace(r"C:\Work\notes.txt".into())));
        let hits = picture("pick-replace", &v, false);
        assert!(hits.iter().any(|h| h.1 == Hit::File(crate::files::draw::FileHit::Answer)));
        // Enter that is held a moment too long replaces nothing.
        let ask = v.files.ask.clone();
        assert_eq!((v.key(Key::Enter), v.files.ask.is_none()), (Want::Nothing, true));
        v.files.ask = ask;
        assert_eq!(v.click(Hit::File(crate::files::draw::FileHit::Answer)), Want::File(FileWant::Picked(vec![r"C:\Work\notes.txt".into()])));
    }

    #[test]
    fn the_keys_choose_and_end_it() {
        let mut v = asked((1000.0, 640.0), Mode::Open, |_| ());
        // Down to the first file: the name says which one it is.
        for _ in 0..3 {
            v.key(Key::Down);
        }
        assert_eq!(name(&v), "draft.txt");
        assert_eq!(v.key(Key::Escape), Want::File(FileWant::Picked(Vec::new())));
        // Letters look for a file, as everywhere; in the box they are its name.
        v.insert("no");
        assert_eq!((v.search.text.as_str(), v.files.rows()), ("no", 1));
        v.key(Key::Escape);
        assert_eq!((v.search.text.as_str(), v.files.rows()), ("", 4), "first the search ends");
        v.click(Hit::Pick(PickHit::Name));
        v.choose_all();
        v.insert("x");
        v.insert("y");
        v.delete(false);
        assert_eq!((name(&v), v.search.text.as_str()), ("x", ""));
        assert!(matches!(v.key(Key::Enter), Want::File(FileWant::Say(why)) if why.contains("“x”")), "there is none");
        assert_eq!(v.key(Key::Escape), Want::File(FileWant::Picked(Vec::new())));
        // A search that is typed gives no answer by itself.
        v.files.pick.as_mut().unwrap().name.set("draft.txt");
        v.begin_search();
        v.files.pick_nothing();
        assert!(!v.files.pick.as_ref().unwrap().typing && !matches!(v.key(Key::Enter), Want::File(FileWant::Picked(_))));
        v.key(Key::Escape);
        // Another kind shows other files.
        v.click(Hit::Pick(PickHit::Kinds));
        v.click(Hit::Pick(PickHit::Kind(1)));
        assert_eq!((v.files.rows(), v.files.pick.as_ref().unwrap().shows_kinds), (3, false));
        // A folder that is meant by the button is gone into.
        v.click(Hit::File(crate::files::draw::FileHit::Row(0)));
        v.files.pick.as_mut().unwrap().name.clear();
        assert!(matches!(v.click(Hit::Pick(PickHit::Ok)), Want::File(FileWant::Read(_, Place::Folder(p))) if p == Path::new(r"C:\Work\Letters")));
        assert_eq!(v.file_cmd(crate::files::view::Cmd::TwoPanes), Want::Nothing);
    }

    #[test]
    fn the_name_follows_whatever_way_something_is_chosen() {
        let mut v = asked((1000.0, 640.0), Mode::Open, |r| r.multi = true);
        v.click(Hit::File(crate::files::draw::FileHit::Row(2)));
        assert_eq!(name(&v), "draft.txt");
        v.file_cmd(crate::files::view::Cmd::SelectAll);
        assert_eq!(name(&v), r#""draft.txt" "notes.txt""#, "folders aren't files");
        v.right_click(Some(Hit::File(crate::files::draw::FileHit::Row(3))), (400.0, 300.0));
        v.files.pick(3, false, false);
        v.right_click(Some(Hit::File(crate::files::draw::FileHit::Row(2))), (400.0, 300.0));
        assert_eq!(name(&v), "draft.txt");
        // In another tab the same name is another file.
        v.file_cmd(crate::files::view::Cmd::NewTab);
        assert_eq!(name(&v), "");
    }
}
