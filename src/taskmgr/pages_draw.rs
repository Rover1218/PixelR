// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Draws the pages that are tables.

use super::details::PRIORITIES;
use super::draw::{Hits, Icons, app_icon};
use super::table::{Col, ROW_H, Row, Table};
use super::pages::{Act, Inside};
use super::services::{STARTS, is_needed};
use super::view::{BAR_H, Hit, Page, View};
use crate::lang::tr;
use crate::layout::RectF;
use crate::ui::controls::{self, R_CONTROL, button, card, chosen_bar, faint, hairline, ink, line_fill, scrollbar, segments};
use crate::ui::painter::{Align, Painter, TextStyle};

const HEAD_H: f32 = 28.0;
/// A processor in the details, and where their first line begins.
const CORE: f32 = 26.0;
const CORES_Y: f32 = 116.0;

fn cores_in_line(w: f32) -> usize {
    (((w - 170.0) / (CORE + 4.0)) as usize).max(1)
}

/// How high the lines of `n` processors are, in a card this wide.
pub fn cores_h(w: f32, n: usize) -> f32 {
    if n > 1 { n.div_ceil(cores_in_line(w)) as f32 * (CORE + 4.0) + 6.0 } else { 0.0 }
}
const GLYPH_BACK: char = '\u{E72B}';

/// Where each column goes in `w`: those that don't fit are left out from the
/// end, so the one that takes what is left always has room.
fn places(cols: &[Col], w: f32) -> Vec<(usize, f32, f32)> {
    const LEAST: f32 = 200.0;
    let filler = cols.iter().position(|c| c.w == 0.0).unwrap_or(0);
    let mut left = w - LEAST;
    let mut kept: Vec<(usize, f32)> = cols
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != filler)
        .map(|(i, c)| (i, c.w))
        .take_while(|(_, cw)| {
            left -= cw;
            left >= 0.0
        })
        .collect();
    kept.push((filler, w - kept.iter().map(|k| k.1).sum::<f32>()));
    kept.sort_by_key(|k| k.0);
    let mut x = 0.0;
    kept.into_iter()
        .map(|(i, cw)| {
            x += cw;
            (i, x - cw, cw)
        })
        .collect()
}

impl View {
    pub fn draw_table_page(&self, p: &mut Painter, icons: &Icons, hits: &mut Hits) {
        let Some(table) = self.pages.table(self.page) else { return };
        let c = self.content();
        let from = self.draw_search(p, c, hits);
        let (title, below) = self.pages.title(self.page);
        let mut head = RectF { w: from - c.x - 12.0, ..c };
        if self.page == Page::Details || (self.page == Page::InUse && self.pages.asked.is_some()) {
            let back = RectF { x: c.x - 4.0, y: 24.0, w: 32.0, h: 32.0 };
            p.round_rect(back, R_CONTROL, line_fill(false, self.ptr.look(back)));
            p.icon(GLYPH_BACK, back, 14.0, ink());
            hits.push((back, if self.page == Page::Details { Hit::Back } else { Hit::Page(Page::InUse) }));
            head = RectF { x: head.x + 36.0, w: head.w - 36.0, ..head };
        }
        let every = match self.page {
            Page::InUse if self.pages.asked.is_none() => Some(self.pages.every_held),
            Page::Tasks => Some(self.pages.every_task),
            _ => None,
        };
        if let Some(every) = every {
            let at = segments(p, &self.ptr, from - 12.0, 41.0, &["Yours", "Everything"], usize::from(every));
            head.w = at.first().map_or(head.w, |r| r.x - head.x - 12.0);
            hits.extend(at.into_iter().zip([false, true]).map(|(r, every)| (r, Hit::Every(every))));
        }
        if self.page == Page::Details {
            const LISTS: [(Inside, &str); 3] = [(Inside::Open, "Open"), (Inside::Threads, "Threads"), (Inside::Modules, "Modules")];
            let at = segments(p, &self.ptr, from - 12.0, 41.0, &LISTS.map(|l| l.1), LISTS.iter().position(|l| l.0 == self.pages.inside).unwrap_or(0));
            head.w = at.first().map_or(head.w, |r| r.x - head.x - 12.0);
            hits.extend(at.into_iter().zip(LISTS).map(|(r, (l, _))| (r, Hit::Inside(l))));
        }
        // Of one process it is the name of that.
        controls::title(p, head, &if self.page == Page::Details { crate::lang::named(&title) } else { title }, "");
        // The search box ends above this line, so it has the whole width.
        controls::title(p, RectF { w: c.right() - head.x, ..head }, "", self.pages.trouble.as_ref().unwrap_or(&below));
        if self.page == Page::Details {
            self.draw_facts(p, hits);
        }
        self.draw_table(p, icons, table, hits);
        match &table.chosen(&self.search.text)[..] {
            [] => {}
            [row] => self.draw_row_bar(p, icons, row, hits),
            all => self.draw_rows_bar(p, all, hits),
        }
    }

    /// The command a process was started with, and how much it may take.
    fn draw_facts(&self, p: &mut Painter, hits: &mut Hits) {
        let Some((_, _, d)) = &self.pages.process else { return };
        let r = self.facts_rect();
        card(p, r);
        let line = RectF { x: r.x + 14.0, y: r.y + 8.0, w: r.w - 28.0, h: 18.0 };
        p.text(d.command.as_deref().unwrap_or("Windows doesn't tell how it was started."), line, &TextStyle { size: 12.5, color: faint(0xC0), ..TextStyle::default() });
        let cy = r.y + 60.0;
        self.draw_cores(p, hits);
        let mut right = r.right() - 12.0;
        if let Some(now) = d.priority {
            let chosen = PRIORITIES.iter().position(|(p, _)| *p == now).unwrap_or(2);
            let at = segments(p, &self.ptr, right, cy, &PRIORITIES.map(|p| p.1), chosen);
            right = at.first().map_or(right, |r| r.x - 12.0);
            hits.extend(at.into_iter().zip(PRIORITIES).map(|(r, (p, _))| (r, Hit::Priority(p))));
            let slow = button(p, &self.ptr, right, cy, if d.efficient { "Efficiency mode is on" } else { "Efficiency mode" }, false);
            if d.efficient {
                p.round_rect_stroke(slow, R_CONTROL, 1.5, p.theme.accent);
            }
            hits.push((slow, Hit::Efficient(!d.efficient)));
            right = slow.x;
        }
        // What is set here is gone with the process, unless it is to stay.
        let program = self.pages.process.as_ref().and_then(|p| self.ruled(p.0));
        if let Some(program) = program.filter(|_| d.priority.is_some()) {
            let on = self.rules.of(&program).is_some();
            let row = RectF { x: line.x - 6.0, y: cy + 21.0, w: r.w - 16.0, h: 26.0 };
            p.round_rect(row, R_CONTROL, line_fill(false, self.ptr.look(row)));
            controls::tick(p, RectF { x: row.x + 6.0, y: row.y + 5.0, w: 16.0, h: 16.0 }, on, self.ptr.look(row));
            let words = if self.background { "Always for this app: whenever it starts it gets what is set here" } else { "Always for this app, while PixelR is open. With counting in the background (Settings) at any time" };
            p.text(words, RectF { x: row.x + 30.0, w: row.w - 36.0, ..row }, &TextStyle { size: 12.5, color: faint(0xD0), ..TextStyle::default() });
            hits.push((row, Hit::Rule(!on)));
        }
        p.text("Priority", RectF { x: line.x, y: cy - 10.0, w: (right - line.x - 8.0).max(0.0), h: 20.0 }, &TextStyle { size: 13.0, color: ink(), ..TextStyle::default() });
    }

    /// The processors it may run on: each one a button.
    fn draw_cores(&self, p: &mut Painter, hits: &mut Hits) {
        let Some((own, all)) = self.pages.process.as_ref().and_then(|(_, _, d)| d.cores).filter(|c| c.1.count_ones() > 1) else { return };
        let r = self.facts_rect();
        let line = RectF { x: r.x + 14.0, y: r.y + CORES_Y, w: 86.0, h: CORE };
        p.text("Processors", line, &TextStyle { size: 13.0, color: ink(), ..TextStyle::default() });
        let st = TextStyle { size: 11.5, align: Align::Center, ..TextStyle::default() };
        for (n, i) in (0..usize::BITS).filter(|i| all >> i & 1 == 1).enumerate() {
            let per_line = cores_in_line(r.w);
            let b = RectF { x: line.right() + (n % per_line) as f32 * (CORE + 4.0), y: line.y + (n / per_line) as f32 * (CORE + 4.0), w: CORE, h: CORE };
            let on = own >> i & 1 == 1;
            p.round_rect(b, R_CONTROL, if on { p.theme.accent.at(0x48) } else { faint(0x0C) });
            p.round_rect(b, R_CONTROL, line_fill(false, self.ptr.look(b)));
            p.text(&i.to_string(), b, &TextStyle { color: if on { ink() } else { faint(0x70) }, ..st });
            hits.push((b, Hit::Core(i)));
        }
        if own != all {
            let b = button(p, &self.ptr, r.right() - 12.0, line.y + CORE / 2.0, "All", false);
            hits.push((b, Hit::AllCores));
        }
    }

    fn draw_table(&self, p: &mut Painter, icons: &Icons, t: &Table<Act>, hits: &mut Hits) {
        let area = self.table_list();
        let at = places(t.cols, area.w);
        for &(i, x, w) in &at {
            let r = RectF { x: area.x + x, y: area.y - HEAD_H - 2.0, w, h: HEAD_H };
            let on = t.by == i;
            p.round_rect(r, R_CONTROL, line_fill(false, self.ptr.look(r)));
            let st = TextStyle { size: 12.0, weight: if on { 600 } else { 400 }, color: if on { p.theme.accent } else { faint(0xA8) }, align: if t.cols[i].right { Align::Right } else { Align::Left } };
            let words = if on { format!("{} {}", t.cols[i].title, if t.down { "↓" } else { "↑" }) } else { t.cols[i].title.to_string() };
            p.text(&words, RectF { x: r.x + 8.0, w: r.w - 16.0, ..r }, &st);
            hits.push((r, Hit::TableSort(i)));
        }
        hairline(p, area.x, area.y - 2.0, area.w);
        let rows = t.shown(&self.search.text);
        if rows.is_empty() {
            let typed = self.search.text.trim();
            let words = match (t.reading, typed.is_empty(), self.page) {
                (true, ..) => "Reading…".to_string(),
                (_, false, _) => format!("Nothing here has “{typed}” in it"),
                (.., Page::InUse) if self.pages.asked.is_none() => "No app holds anything of yours".into(),
                (.., Page::InUse) => "Nobody has it open. Drop another file here.".into(),
                _ => "Nothing here".into(),
            };
            return p.text(&words, RectF { h: 80.0f32.min(area.h), ..area }, &TextStyle { size: 14.0, color: faint(0xA8), align: Align::Center, ..TextStyle::default() });
        }
        hits.push((area, Hit::Blank));
        p.push_clip(area);
        let first = (t.scroll / ROW_H) as usize;
        for (n, row) in rows.iter().enumerate().skip(first).take((area.h / ROW_H) as usize + 2) {
            let r = RectF { y: area.y + n as f32 * ROW_H - t.scroll + 1.0, h: ROW_H - 2.0, ..area };
            let on = t.is_picked(&row.key);
            p.round_rect(r, R_CONTROL, line_fill(on, self.ptr.look(r)));
            if on {
                chosen_bar(p, r);
            }
            hits.push((r.clipped(area), Hit::TableRow(row.key.clone())));
            for &(i, x, w) in &at {
                let Some(cell) = row.cells.get(i) else { continue };
                let mut words = RectF { x: r.x + x + 8.0, w: w - 16.0, ..r };
                if i == 0 && (row.icon.is_some() || self.page == Page::Connections || self.page == Page::InUse) {
                    app_icon(p, icons, row.icon.as_deref(), RectF { x: r.x + 10.0, y: r.y + (r.h - 18.0) / 2.0, w: 18.0, h: 18.0 });
                    words = RectF { x: words.x + 30.0, w: words.w - 30.0, ..words };
                }
                let st = TextStyle { size: 13.0, color: if i == 0 { ink() } else { faint(0xC8) }, align: if t.cols[i].right { Align::Right } else { Align::Left }, ..TextStyle::default() };
                if i == 0 { p.name(&cell.text, words, &st) } else { p.text(&cell.text, words, &st) }
            }
        }
        p.pop_clip();
        hits.extend(scrollbar(p, &self.ptr, area, t.scroll, rows.len() as f32 * ROW_H).map(|(r, bar)| (r, Hit::Scroll(bar))));
    }

    /// The bar about several rows: what can be done with all of them at once.
    fn draw_rows_bar(&self, p: &mut Painter, rows: &[&Row<Act>], hits: &mut Hits) {
        let r = self.bar_rect();
        card(p, r);
        let cy = r.y + BAR_H / 2.0;
        let mut right = r.right() - 14.0;
        for (label, acts, danger, of) in shared(rows).into_iter().rev() {
            let label = if of < rows.len() { format!("{} · {of}", tr(label)) } else { label.to_string() };
            let b = button(p, &self.ptr, right, cy, &label, danger);
            hits.push((b, Hit::Acts(acts)));
            right = b.x - 8.0;
        }
        let words = RectF { x: r.x + 16.0, w: (right - r.x - 24.0).max(0.0), ..r };
        p.text(&format!("{} chosen", rows.len()), RectF { y: cy - 19.0, h: 19.0, ..words }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
        let mut names: Vec<&str> = rows.iter().filter_map(|r| r.cells.first()).map(|c| c.text.as_str()).collect();
        names.dedup();
        p.name(&names.join(", "), RectF { y: cy + 1.0, h: 17.0, ..words }, &TextStyle { size: 12.0, color: faint(0xA8), ..TextStyle::default() });
    }

    fn draw_row_bar(&self, p: &mut Painter, icons: &Icons, row: &Row<Act>, hits: &mut Hits) {
        let r = self.bar_rect();
        card(p, r);
        let cy = r.y + BAR_H / 2.0;
        let mut left = r.x + 16.0;
        if row.icon.is_some() {
            app_icon(p, icons, row.icon.as_deref(), RectF { x: left, y: cy - 14.0, w: 28.0, h: 28.0 });
            left += 42.0;
        }
        let mut right = r.right() - 14.0;
        let mut own = Vec::new();
        for (label, act, danger) in row.acts.iter().rev() {
            let b = button(p, &self.ptr, right, cy, label, *danger);
            hits.push((b, Hit::Act(act.clone())));
            right = b.x - 8.0;
        }
        // How a service starts, where it can be changed and there is room.
        const NAME_W: f32 = 40.0;
        let starts = STARTS.map(|s| s.1);
        if self.page == Page::Services && self.pages.admin && !is_needed(&row.key) && right - left > controls::segments_w(p, &starts) + NAME_W {
            let now = row.cells.get(2).map_or("", |c| c.text.as_str());
            let at = segments(p, &self.ptr, right, cy, &starts, STARTS.iter().position(|s| s.1 == now).unwrap_or(STARTS.len()));
            right = at.first().map_or(right, |r| r.x - 8.0);
            own.extend(at.into_iter().zip(STARTS).map(|(r, (start, _))| (r, Hit::Act(Act::ServiceStart { name: row.key.clone(), start }))));
        }
        hits.extend(own);
        let words = RectF { x: left, w: (right - left - 8.0).max(0.0), ..r };
        p.name(row.cells.first().map_or("", |c| &c.text), RectF { y: cy - 19.0, h: 19.0, ..words }, &TextStyle { size: 14.0, weight: 600, color: ink(), ..TextStyle::default() });
        p.text(&row.about, RectF { y: cy + 1.0, h: 17.0, ..words }, &TextStyle { size: 12.0, color: faint(0xA8), ..TextStyle::default() });
    }
}

/// What can be done with several rows at once: the words, what to do, whether it
/// can't be undone, and how many of the rows offer it.
pub fn shared(rows: &[&Row<Act>]) -> Vec<(&'static str, Vec<Act>, bool, usize)> {
    let mut all: Vec<(&'static str, Vec<Act>, bool, usize)> = Vec::new();
    for (label, act, danger) in rows.iter().flat_map(|r| &r.acts) {
        // A row that stands for several ends each of them.
        let (label, acts) = match act {
            Act::EndAll(ids) => ("End process", ids.iter().map(|id| Act::End(*id)).collect()),
            _ => (*label, vec![act.clone()]),
        };
        // The others show something, and that only one at a time.
        if !matches!(acts.first(), Some(Act::End(_) | Act::Startup { .. } | Act::Service { .. } | Act::TaskOn { .. } | Act::Cut { .. })) {
            continue;
        }
        let at = all.iter().position(|a| a.0 == label).unwrap_or_else(|| {
            all.push((label, Vec::new(), *danger, 0));
            all.len() - 1
        });
        all[at].3 += 1;
        for act in acts {
            // Several rows may be of one process.
            if !all[at].1.contains(&act) {
                all[at].1.push(act);
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::super::calc::ProcId;
    use super::super::details::{Details, Priority};
    use super::super::holding::{Held, What};
    use super::super::draw::tests::{made_up, picture};
    use super::super::sockets::{Socket, State};
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn columns_that_dont_fit_are_left_out_from_the_end() {
        let col = |w| Col { title: "", w, right: false };
        let cols = [col(0.0), col(100.0), col(80.0)];
        assert_eq!(places(&cols, 500.0), [(0, 0.0, 320.0), (1, 320.0, 100.0), (2, 420.0, 80.0)]);
        assert_eq!(places(&cols, 350.0), [(0, 0.0, 250.0), (1, 250.0, 100.0)]);
        assert_eq!(places(&cols, 120.0), [(0, 0.0, 120.0)]);
        assert_eq!(places(&[col(200.0), col(0.0), col(80.0)], 700.0), [(0, 0.0, 200.0), (1, 200.0, 420.0), (2, 620.0, 80.0)], "any may take the rest");
    }

    #[test]
    fn picture_inside_a_process() {
        use super::super::details::{Details, Priority};
        use super::super::threads::{Module, Thread};
        let mut v = made_up((1000.0, 640.0));
        let app = v.apps()[1].clone();
        let id = app.procs[0].id;
        v.click(Hit::Row(super::super::list::Pick::App(app.key.clone())));
        v.key(super::super::view::Key::Enter);
        v.pages.set_details(id, Details { command: Some(r"C:\Apps\Photo editor.exe".into()), user: Some("Someone".into()), priority: Some(Priority::Normal), efficient: false, cores: Some((0xFFF, 0xFFFF)) }, Some(vec![]), &[]);
        let thread = |id, cpu, state, from: &str| Thread { id, cpu, priority: 8, state, from: Some(from.into()) };
        v.pages.set_inside(id, vec![thread(5204, 912_000_000, "Runs", "Photo editor.exe"), thread(5208, 31_000_000, "Waits", "ntdll.dll"), thread(5300, 0, "Paused", "d3d11.dll")], Some(vec![Module { path: r"C:\Windows\System32\ntdll.dll".into(), ..Module::default() }]));
        v.click(Hit::Inside(Inside::Threads));
        v.rules = v.rules.with(super::super::rules::Rule::of(app.path.as_deref().unwrap(), &Details::default()));
        let hits = picture("details-threads", &v, false);
        assert!(hits.iter().any(|h| h.1 == Hit::Rule(false)), "it is on, and can be switched off");
        v.click(Hit::Inside(Inside::Modules));
        picture("details-modules-light", &v, true);
        v.click(Hit::Page(Page::Services));
        v.pages.admin = true;
        let service = |name: &str, state, start| super::super::services::Service { name: name.into(), title: format!("{name} service"), state, pid: 0, start };
        v.pages.set_services(&[service("Spooler", super::super::services::State::Running, "Automatic"), service("RpcSs", super::super::services::State::Running, "Automatic")]);
        v.click(Hit::TableRow("Spooler".into()));
        let hits = picture("services-start", &v, false);
        assert_eq!(hits.iter().filter(|h| matches!(h.1, Hit::Act(Act::ServiceStart { .. }))).count(), 4);
        v.click(Hit::TableRow("RpcSs".into()));
        assert!(!picture("inside", &v, false).iter().any(|h| matches!(h.1, Hit::Act(Act::ServiceStart { .. }))), "Windows needs it");
    }

    #[test]
    fn several_rows_offer_what_can_be_done_with_all() {
        let end = |pid| ("End process", Act::End(super::super::calc::ProcId { pid, create_time: 1 }), true);
        let row = |acts| Row { key: String::new(), icon: None, cells: Vec::new(), about: String::new(), acts };
        let rows = [row(vec![("Show process", Act::Goto(1), false), end(1)]), row(vec![end(1)]), row(vec![end(2)]), row(vec![("Restart PixelR as administrator", Act::Elevate, false)])];
        let all = shared(&rows.iter().collect::<Vec<_>>());
        assert_eq!(all, [("End process", vec![end(1).1, end(2).1], true, 3)]);
        // One row that stands for two, and one of them once more.
        let id = |pid| super::super::calc::ProcId { pid, create_time: 1 };
        let rows = [row(vec![("End all of them", Act::EndAll(vec![id(1), id(3)]), true)]), row(vec![end(1)])];
        assert_eq!(shared(&rows.iter().collect::<Vec<_>>()), [("End process", vec![end(1).1, end(3).1], true, 2)]);
    }

    #[test]
    fn picture_tables() {
        let mut v = made_up((1000.0, 700.0));
        v.click(Hit::Page(Page::InUse));
        let held = |pid, path: &str, what| Held { id: ProcId { pid, create_time: 1 }, path: path.into(), what };
        let all = vec![held(4100, r"D:\Work\Website", What::Folder), held(4101, r"D:\Work\Website", What::Folder), held(5200, r"D:\Pictures\Trip.psd", What::File), held(6100, r"D:\Music\Summer.flac", What::File), held(7000, r"E:\Tools\sync\sync.exe", What::Program), held(7000, r"D:\Backup", What::Folder)];
        v.pages.set_all_held(all, 12);
        v.show_all_held();
        v.click(Hit::TableRow(v.pages.holders.shown("")[0].key.clone()));
        picture("in-use-all", &v, false);
        let path = PathBuf::from(r"D:\Work\Report.docx");
        v.pages.ask(path.clone());
        let apps = v.apps().to_vec();
        v.pages.set_holders(&path, [(5200, vec![path.clone()]), (7000, vec![path.clone()])].into(), super::super::holding::Looked::All, &apps);
        v.click(Hit::TableRow("5200".into()));
        v.mods = (true, false);
        v.click(Hit::TableRow("7000".into()));
        picture("in-use-several", &v, false);
        v.mods = (false, false);
        v.click(Hit::TableRow("5200".into()));
        picture("in-use", &v, false);

        v.click(Hit::Page(Page::Connections));
        let socket = |pid, port: u16, remote: Option<&str>| Socket { tcp: remote.is_some() || port < 9000, local: format!("192.168.1.20:{port}").parse().unwrap(), remote: remote.map(|r| r.parse().unwrap()), state: if remote.is_some() { State::Connected } else { State::Listening }, pid };
        v.pages.set_sockets(&[socket(4100, 52011, Some("203.0.113.7:443")), socket(4100, 52012, Some("198.51.100.4:443")), socket(6100, 52290, Some("203.0.113.90:4070")), socket(800, 135, None), socket(7000, 9443, None)], &apps);
        picture("connections-light", &v, true);

        let id = ProcId { pid: 5200, create_time: 1 };
        v.pages.open_details(id, "Photo editor".into());
        v.click(Hit::Page(Page::Details));
        let details = Details { cores: Some((0xF3F, 0xFFF)), command: Some(r#""C:\Apps\Photo editor.exe" --open "D:\Pictures\Trip.psd""#.into()), user: Some("Someone".into()), priority: Some(Priority::Normal), efficient: false };
        v.pages.set_details(id, details, Some(vec![r"D:\Pictures\Trip.psd".into(), r"C:\Apps\Brushes\soft.abr".into()]), &[socket(5200, 52400, Some("203.0.113.8:443"))]);
        picture("details", &v, false);
        v.size = (640.0, 480.0);
        picture("details-narrow", &v, false);
        v.size = (1000.0, 700.0);
        v.click(Hit::Page(Page::Tasks));
        let task = |path: &str, on, result, next| super::super::tasks::Task { path: path.into(), on, result, runs: false, last: Some(29_712_030), next, program: Some(r"C:\Apps\Updater.exe".into()) };
        v.pages.set_tasks(vec![task(r"\Browser updater", true, 0, Some(29_714_000)), task(r"\Backup", true, 1, Some(29_715_440)), task(r"\Printer check", false, 0, None)]);
        v.click(Hit::TableRow(r"\Backup".into()));
        picture("scheduled", &v, false);
    }

    #[test]
    fn picture_disks() {
        use crate::taskmgr::disks::{Disk, Health};
        let mut v = made_up((1000.0, 640.0));
        v.click(Hit::Page(Page::Disks));
        let drive = |number, name: &str, kind, letters: &str, health| Disk { number, name: name.into(), kind, size: 1 << 40, letters: letters.into(), health, failing: false };
        let worn = Health { left: Some(89), celsius: Some(35), hours: Some(6999), written: Some(88 << 40), cut_off: Some(18), errors: 2, bad: 0 };
        let old = Health { celsius: Some(38), hours: Some(12_345), bad: 16, ..Health::default() };
        v.pages.set_disks(&[
            drive(0, "Example SSD 980 1TB", "NVMe SSD", "C: D:", Some(worn)),
            drive(1, "Example Disk 4TB", "Hard disk", "E:", Some(old)),
            drive(2, "Example SSD 870", "SSD", "F:", Some(Health { bad: 0, ..old })),
            drive(3, "Example Pendrive", "USB", "G:", None),
            Disk { failing: true, ..drive(4, "Example Disk 500GB", "Hard disk", "H:", None) },
        ]);
        for (n, about) in ["On for 6999 h, that is 291 days · 88.0 TB written · power lost 18 times · 2 errors", "On for 12345 h, that is 514 days"].into_iter().enumerate() {
            assert_eq!(v.pages.table(Page::Disks).unwrap().rows.iter().find(|r| r.key == n.to_string()).unwrap().about, about);
        }
        let hits = picture("disks", &v, false);
        let row = hits.iter().find(|h| matches!(&h.1, Hit::TableRow(..))).map(|h| h.1.clone());
        row.into_iter().for_each(|r| drop(v.click(r)));
        picture("disks-chosen", &v, true);
    }
}
