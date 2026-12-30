// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The folders that are kept the same, as Home shows them, and the question
//! before two of them begin.

use std::path::Path;

use super::draw::{Around, FileHit, Hits, SECTION_H, TILE_GAP, WRONG};
use super::sync::Sum;
use super::syncing::{Act, Shown, State};
use crate::lang::named;
use crate::layout::RectF;
use crate::taskmgr::words;
use crate::ui::controls::{self, R_CARD, R_CONTROL, button, card, faint, ink, line_fill};
use crate::ui::painter::{Align, Painter, TextStyle};

const TILE: f32 = 84.0;
/// Two buttons more, where the user has to decide.
const DECIDE: f32 = 36.0;

fn tile_h(s: &Shown) -> f32 {
    TILE + if matches!(s.state, State::Asks { .. }) { DECIDE } else { 0.0 }
}

/// How high all of them are together, with their title.
pub fn height(all: &[Shown]) -> f32 {
    if all.is_empty() { 0.0 } else { SECTION_H + all.iter().map(|s| tile_h(s) + TILE_GAP).sum::<f32>() + 6.0 }
}

fn name_of(p: &Path) -> String {
    p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned()
}

/// How it is doing, and whether something is wrong.
fn status(s: &Shown) -> (String, bool) {
    const TO_1970: i64 = 11_644_473_600;
    let when = |secs: u64| words::when((secs as i64 + TO_1970) * 10_000_000);
    let shown = |p: &Path| named(&p.display().to_string());
    match &s.state {
        State::Rests if s.last == 0 => ("Not looked at yet".into(), false),
        State::Rests => (format!("Both are the same · {}", when(s.last)), false),
        State::Looks => ("Looking what is new…".into(), false),
        State::Works(_) => ("Copying what is new…".into(), false),
        State::Paused => ("Paused".into(), false),
        State::Elsewhere => ("Another window of PixelR sees to this".into(), false),
        State::Missing(i) => (format!("{} isn't there. It goes on when it is back.", shown(&s.paths[*i])), false),
        State::Asks { on, files } => (format!("{} are gone from {}. Delete them in the other folder too?", words::count(*files, "file", "files"), shown(&s.paths[1 - on])), true),
        State::Trouble { name, why, .. } if name.is_empty() => (why.clone(), true),
        State::Trouble { name, why, more: 0 } => (format!("1 file wasn't copied, “{}”: {why}", named(name)), true),
        State::Trouble { name, why, more } => (format!("{} files weren't copied. The first is “{}”: {why}", more + 1, named(name)), true),
    }
}

/// All of them, from `top` on.
pub fn draw(p: &mut Painter, a: &Around, area: RectF, top: f32, hits: &mut Hits) {
    if a.syncs.is_empty() {
        return;
    }
    p.text("Kept in sync", RectF { y: top, h: SECTION_H - 6.0, ..area }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
    let mut y = top + SECTION_H;
    for s in a.syncs {
        let r = RectF { y, h: tile_h(s), ..area };
        y = r.bottom() + TILE_GAP;
        if r.bottom() >= area.y && r.y <= area.bottom() {
            tile(p, a, area, r, s, hits);
        }
    }
}

fn tile(p: &mut Painter, a: &Around, area: RectF, r: RectF, s: &Shown, hits: &mut Hits) {
    let hit = |act: Act| FileHit::Sync(s.id.clone(), act);
    card(p, r);
    p.round_rect(r, R_CARD, line_fill(false, a.ptr.look(r)));
    hits.push((r.clipped(area), hit(Act::Open)));
    let paused = matches!(s.state, State::Paused);
    p.icon('\u{E895}', RectF { x: r.x + 14.0, y: r.y + 12.0, w: 32.0, h: 32.0 }, 22.0, if paused { faint(0x70) } else { p.theme.accent });
    let mut right = r.right() - 10.0;
    let works = !matches!(s.state, State::Elsewhere);
    let acts = [(Act::Remove, '\u{E711}', works), (Act::Pause(!paused), if paused { '\u{E768}' } else { '\u{E769}' }, works), (Act::Now, '\u{E72C}', works && !paused && !s.is_at_work())];
    for (act, glyph, _) in acts.into_iter().filter(|x| x.2) {
        let b = RectF { x: right - 30.0, y: r.y + 10.0, w: 30.0, h: 30.0 };
        p.round_rect(b, R_CONTROL, line_fill(false, a.ptr.look(b)));
        p.icon(glyph, b, 13.0, ink());
        hits.push((b.clipped(area), hit(act)));
        right = b.x - 2.0;
    }
    let words = RectF { x: r.x + 58.0, w: (right - r.x - 66.0).max(0.0), ..r };
    let names = s.paths.each_ref().map(|q| name_of(q));
    let name = if names[0].eq_ignore_ascii_case(&names[1]) { names[0].clone() } else { format!("{}  ⇄  {}", names[0], names[1]) };
    p.name(&name, RectF { y: r.y + 9.0, h: 20.0, ..words }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
    let small = TextStyle { size: 12.0, color: faint(0xB0), ..TextStyle::default() };
    p.name(&format!("{}  ⇄  {}", s.paths[0].display(), s.paths[1].display()), RectF { y: r.y + 29.0, h: 17.0, ..words }, &small);
    let (text, is_wrong) = status(s);
    let below = RectF { y: r.y + 52.0, h: 18.0, w: r.right() - words.x - 14.0, ..words };
    p.text_fit(&text, below, &TextStyle { color: if is_wrong { WRONG } else { ink() }, size: 12.5, ..small });
    if let State::Works(progress) = &s.state {
        let bar = RectF { y: r.bottom() - 11.0, h: 4.0, ..below };
        p.round_rect(bar, 2.0, faint(0x20));
        p.round_rect(RectF { w: (bar.w * progress.part()).max(4.0), ..bar }, 2.0, p.theme.accent);
    }
    if let State::Asks { files, .. } = s.state {
        let back = button(p, a.ptr, r.right() - 14.0, r.bottom() - 24.0, "Bring them back", false);
        let too = button(p, a.ptr, back.x - 8.0, r.bottom() - 24.0, "Delete them there too", true);
        hits.push((back.clipped(area), hit(Act::Gone(false, files))));
        hits.push((too.clipped(area), hit(Act::Gone(true, files))));
    }
}

/// The question's own room, below its title.
pub const ASK: (f32, f32) = (520.0, 128.0);

/// What each of the two would get.
pub fn draw_ask(p: &mut Painter, b: RectF, folders: [&Path; 2], sum: &Sum) {
    let small = TextStyle { size: 12.5, color: faint(0xB0), ..TextStyle::default() };
    let same = *sum == Sum::default();
    p.text_fit(if same { "They are the same already." } else { "This comes to each of them:" }, RectF { y: b.y - 6.0, h: 18.0, ..b }, &small);
    let mut y = b.y + 16.0;
    for (i, folder) in folders.into_iter().enumerate() {
        let row = RectF { y, h: 34.0, ..b };
        p.round_rect(row, controls::R_CONTROL, faint(0x0B));
        let right = TextStyle { size: 13.0, weight: 600, color: ink(), align: Align::Right, ..TextStyle::default() };
        let n = sum.come[i];
        let comes = if n == 0 { "nothing".to_string() } else { format!("{} · {}", words::count(n, "file", "files"), words::size(sum.bytes[i])) };
        let w = p.text_width(&comes, &right).ceil() + 6.0;
        p.name(&folder.display().to_string(), RectF { x: row.x + 12.0, w: (row.w - w - 32.0).max(0.0), ..row }, &TextStyle { size: 13.0, color: ink(), ..TextStyle::default() });
        p.text(&comes, RectF { x: row.right() - w - 12.0, w, ..row }, &right);
        y = row.bottom() + 6.0;
    }
    if sum.both > 0 {
        p.text_fit(&format!("{} are in both and not the same: both versions stay.", words::count(sum.both, "file", "files")), RectF { y, h: 18.0, ..b }, &small);
        y += 19.0;
    }
    p.text_fit("From then on a change in one comes to the other, as long as PixelR is open.", RectF { y, h: 18.0, ..b }, &small);
    p.text_fit("What is deleted in one goes to the Recycle Bin in the other.", RectF { y: y + 19.0, h: 18.0, ..b }, &small);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::archive::Progress;
    use crate::files::view::{Asked, Cmd, Place, Want as FileWant};
    use crate::taskmgr::draw::tests::{made_up, picture};
    use crate::taskmgr::view::{Hit, Role, View, Want};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    fn pair(id: &str, paths: [&str; 2], state: State) -> Shown {
        Shown { id: id.into(), paths: paths.map(PathBuf::from), state, last: 1_798_600_000 }
    }

    fn home(size: (f32, f32), syncs: Vec<Shown>) -> View {
        let mut v = made_up(size);
        v.role = Role::Files;
        v.click(Hit::Home);
        v.syncs = syncs;
        v
    }

    #[test]
    fn picture_pairs() {
        let progress = Arc::new(Progress::default());
        progress.total.store(10, Ordering::Relaxed);
        progress.done.store(6, Ordering::Relaxed);
        let all = vec![
            pair("a", [r"C:\Work\Projects", r"E:\Projects"], State::Rests),
            pair("b", [r"C:\Work\ছবি", r"D:\Backup\Pictures"], State::Works(progress)),
            pair("c", [r"C:\Work\Letters", r"G:\Letters"], State::Asks { on: 1, files: 412 }),
            pair("d", [r"C:\Work\Notes", r"G:\Notes"], State::Missing(1)),
            pair("e", [r"C:\Work\Old", r"G:\Old"], State::Paused),
            pair("f", [r"C:\Work\New", r"G:\New"], State::Trouble { name: "in\\film.mp4".into(), why: "There is not enough space on the disk.".into(), more: 2 }),
        ];
        for (name, size, light) in [("home-sync", (1000.0, 1350.0), false), ("home-sync-narrow", (640.0, 1400.0), true)] {
            let v = home(size, all.clone());
            let hits = picture(name, &v, light);
            let has = |id: &str, act: Act| hits.iter().any(|(_, h)| *h == Hit::File(FileHit::Sync(id.into(), act)));
            assert!(has("a", Act::Open) && has("a", Act::Now) && has("a", Act::Pause(true)) && has("a", Act::Remove));
            assert!(!has("b", Act::Now) && has("b", Act::Pause(true)), "it is at it");
            assert!(has("c", Act::Gone(true, 412)) && has("c", Act::Gone(false, 412)) && !hits.iter().any(|(_, h)| matches!(h, Hit::File(FileHit::Sync(id, Act::Gone(..))) if id != "c")));
            assert!(has("e", Act::Pause(false)) && !has("e", Act::Now));
            let area = v.size;
            assert!(hits.iter().filter(|h| matches!(h.1, Hit::File(FileHit::Sync(..)))).all(|(r, _)| r.x >= 0.0 && r.right() <= area.0), "{name}");
        }
    }

    #[test]
    fn a_pair_is_opened_side_by_side_and_told_what_to_do() {
        let mut v = home((1000.0, 700.0), vec![pair("a", [r"C:\Work\Projects", r"E:\Projects"], State::Rests)]);
        assert!(matches!(v.click(Hit::File(FileHit::Sync("a".into(), Act::Open))), Want::Many(w) if w.len() == 2));
        assert_eq!(v.files.tab().place, Place::Folder(r"C:\Work\Projects".into()));
        assert_eq!(v.other.as_ref().unwrap().tab().place, Place::Folder(r"E:\Projects".into()));
        assert_eq!(v.click(Hit::File(FileHit::Sync("a".into(), Act::Now))), Want::File(FileWant::Sync("a".into(), Act::Now)));
        // Both panes are meant.
        assert_eq!(v.file_cmd(Cmd::SyncPanes), Want::File(FileWant::SyncWith(Some(r"C:\Work\Projects".into()), Some(r"E:\Projects".into()))));
        v.file_cmd(Cmd::TwoPanes);
        assert_eq!(v.file_cmd(Cmd::SyncWith), Want::File(FileWant::SyncWith(Some(r"C:\Work\Projects".into()), None)));
    }

    #[test]
    fn picture_question_before_it_begins() {
        for (name, sum) in [("ask-sync", Sum { come: [3, 120], bytes: [5_000_000, 3_600_000_000], both: 2, ..Sum::default() }), ("ask-sync-same", Sum::default())] {
            let mut v = home((820.0, 560.0), Vec::new());
            v.files.ask_sync(r"C:\Work\Projects".into(), r"G:\Projects".into(), sum);
            let hits = picture(name, &v, name.ends_with("same"));
            assert!(hits.iter().any(|h| h.1 == Hit::File(FileHit::Answer)));
            assert!(matches!(&v.files.ask.as_ref().unwrap().what, Asked::Sync { .. }));
            assert_eq!(v.click(Hit::File(FileHit::Answer)), Want::File(FileWant::KeepSame(r"C:\Work\Projects".into(), r"G:\Projects".into())));
        }
    }

    #[test]
    fn what_it_says_names_the_right_side() {
        let said = |state: State| crate::lang::tr(&status(&pair("a", [r"C:\one", r"D:\two"], state)).0).into_owned();
        assert_eq!(said(State::Asks { on: 1, files: 12 }), r"12 files are gone from C:\one. Delete them in the other folder too?");
        assert_eq!(said(State::Missing(1)), r"D:\two isn't there. It goes on when it is back.");
        assert!(said(State::Trouble { name: "a.txt".into(), why: "No.".into(), more: 2 }).starts_with("3 files weren't copied. The first is “a.txt”"));
        assert!(status(&Shown { last: 0, ..pair("a", ["a", "b"], State::Rests) }).0.starts_with("Not looked"));
    }
}
