// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Draws the History page: a bar for each of the last 30 days, and what every
//! app used in them.

use super::draw::{Hits, Icons, app_icon, colour, head};
use super::past::{By, ROW_H};
use super::usage::{DAYS, Used};
use super::view::{FOOT, Hit, Metric, PAST_FOOT, PAST_TOP, View};
use super::words;
use crate::layout::RectF;
use crate::ui::charts;
use crate::ui::controls::{self, R_CONTROL, button, card, chosen_bar, faint, hairline, ink, line_fill, scrollbar};
use crate::ui::painter::{Align, Painter, TextStyle};

const TOP: f32 = 88.0;

fn columns(w: f32) -> Vec<(By, &'static str, f32)> {
    let all = [(By::Cpu, "Processor time", 124.0), (By::Io, "Read and written", 128.0), (By::Net, "Network", 104.0)];
    if w < 560.0 { all.into_iter().map(|(b, l, w)| (b, l, w - 18.0)).collect() } else { all.to_vec() }
}

fn hue(by: By) -> Metric {
    match by {
        By::Name | By::Cpu => Metric::Cpu,
        By::Io => Metric::Disk,
        By::Net => Metric::Network,
    }
}

impl View {
    pub fn draw_past(&self, p: &mut Painter, icons: &Icons, hits: &mut Hits) {
        let c = self.content();
        let from = self.draw_search(p, c, hits);
        let since = match &self.past.ledger {
            Some(l) if let Some(day) = self.past.day => format!("{} only. Click the bar again for all 30 days", words::date(l.today() - DAYS + 1 + day as i64)),
            Some(l) if l.first_ms > 0 => format!("The last 30 days, counted since {}", words::date(l.first_day())),
            _ => "The last 30 days".into(),
        };
        controls::title(p, RectF { w: from - c.x - 12.0, ..c }, "History", &since);
        self.draw_days(p, RectF { y: TOP, h: PAST_TOP - 62.0 - TOP, ..c }, hits);
        self.draw_past_heads(p, c, hits);
        self.draw_past_rows(p, icons, hits);
        self.draw_background(p, RectF { y: self.size.1 - FOOT - PAST_FOOT, h: PAST_FOOT, ..c }, hits);
    }

    fn draw_days(&self, p: &mut Painter, r: RectF, hits: &mut Hits) {
        card(p, r);
        let inner = RectF { x: r.x + 16.0, y: r.y + 8.0, w: r.w - 32.0, h: r.h - 14.0 };
        let what = match self.past.by {
            By::Name | By::Cpu => "Processor time a day",
            By::Io => "Read and written a day",
            By::Net => "Network a day",
        };
        let who = match self.past.picked.as_ref().and_then(|k| self.past.row(k)) {
            Some(row) if self.past.by != By::Net => crate::lang::named(&row.name),
            _ => "all apps".into(),
        };
        let who = if matches!(self.past.by, By::Name | By::Cpu) { format!("{who}  ·  1 h: the whole processor was busy for an hour") } else { who };
        let st = TextStyle { size: 13.0, weight: 600, color: ink(), ..TextStyle::default() };
        p.text(what, RectF { h: 20.0, ..inner }, &st);
        let after = p.text_width(what, &st) + 8.0;
        p.text(&who, RectF { x: inner.x + after, w: inner.w - after, h: 20.0, ..inner }, &TextStyle { weight: 400, color: faint(0xA8), ..st });

        let days = self.past.days();
        let (top, at_top) = self.past.top();
        let at_top = if days.is_empty() { "" } else { &at_top };
        let today = super::counter::today();
        let date = |i: usize| words::date(today - DAYS + 1 + i as i64);
        let words = charts::Words { what: "", top: at_top, from: &date(0), to: "today" };
        let plot = charts::frame(p, RectF { y: inner.y + 16.0, h: inner.h - 16.0, ..inner }, &words, colour(hue(self.past.by)), 0.0);
        if days.is_empty() {
            let words = if self.past.by == By::Net { "Asking Windows…" } else { "Counting…" };
            return p.text(words, plot, &TextStyle { size: 13.0, color: faint(0xA8), align: Align::Center, ..TextStyle::default() });
        }
        let c = colour(hue(self.past.by));
        let at = charts::bar_at(plot, self.ptr.at, days.len());
        // The whole column can be clicked, however low its bar.
        let slot = plot.w / days.len() as f32;
        hits.extend((0..days.len()).map(|i| (RectF { x: plot.x + slot * i as f32, w: slot, ..plot }, Hit::PastDay(i))));
        if let Some(i) = at.or(self.past.day) {
            p.round_rect(RectF { x: plot.x + slot * i as f32, w: slot, ..plot }, 0.0, faint(0x12));
        }
        charts::bars(p, plot, &days.iter().map(|d| Some(d.0 / top)).collect::<Vec<_>>(), c, self.past.day.or(at));
        if let Some(i) = at {
            let x = plot.x + plot.w * (i as f32 + 0.5) / days.len() as f32;
            // Before the counting began only what still ran is known.
            let guess = self.past.by != By::Net && self.past.ledger.as_ref().is_some_and(|l| today - DAYS + 1 + (i as i64) < l.first_day());
            charts::tip(p, plot, x, &[(c, days[i].1.clone(), "")], &format!("{}{}", date(i), if guess { ", in part" } else { "" }));
        }
    }

    fn draw_past_heads(&self, p: &mut Painter, c: RectF, hits: &mut Hits) {
        let rows = self.past.all();
        let sum = rows.iter().fold(Used::default(), |mut s, r| {
            s += r.used;
            s
        });
        let cols = columns(c.w);
        let name = (By::Name, "Name", c.w - cols.iter().map(|c| c.2).sum::<f32>());
        let mut x = c.x;
        for (by, label, w) in [name].into_iter().chain(cols) {
            let total = match by {
                By::Name => String::new(),
                By::Cpu => self.past.time(sum.cpu_ms),
                By::Io => words::size(sum.io),
                By::Net if self.past.waits_for_net() => "…".into(),
                By::Net => words::size(rows.iter().map(|r| r.net).sum()),
            };
            let r = RectF { x, y: PAST_TOP - 56.0, w, h: 52.0 };
            let down = if by == By::Name { self.past.turned } else { !self.past.turned };
            head(p, r, self.ptr.look(r), label, &total, if by == By::Name { Align::Left } else { Align::Right }, (self.past.by == by).then_some(down));
            hits.push((r, Hit::PastSort(by)));
            x += w;
        }
        hairline(p, c.x, PAST_TOP - 2.0, c.w);
    }

    fn draw_past_rows(&self, p: &mut Painter, icons: &Icons, hits: &mut Hits) {
        let area = self.past_list();
        let rows = self.past.shown(&self.search.text);
        if rows.is_empty() {
            let words = if self.search.text.trim().is_empty() { if self.past.day.is_some() { "Nothing was counted on this day" } else { "Counting…" }.to_string() } else { format!("Nothing is called “{}”", self.search.text.trim()) };
            return p.text(&words, RectF { h: 60.0f32.min(area.h), ..area }, &TextStyle { size: 13.5, color: faint(0xA8), align: Align::Center, ..TextStyle::default() });
        }
        let cols = columns(area.w);
        let name_w = area.w - cols.iter().map(|c| c.2).sum::<f32>();
        p.push_clip(area);
        let first = (self.past.scroll / ROW_H) as usize;
        for (i, row) in rows.iter().enumerate().skip(first).take((area.h / ROW_H) as usize + 2) {
            let r = RectF { y: area.y + i as f32 * ROW_H - self.past.scroll + 1.0, h: ROW_H - 2.0, ..area };
            let on = self.past.picked.as_ref() == Some(&row.key);
            p.round_rect(r, R_CONTROL, line_fill(on, self.ptr.look(r)));
            if on {
                chosen_bar(p, r);
            }
            hits.push((r.clipped(area), Hit::PastRow(row.key.clone())));
            app_icon(p, icons, row.path.as_deref(), RectF { x: r.x + 12.0, y: r.y + (r.h - 18.0) / 2.0, w: 18.0, h: 18.0 });
            p.name(&row.name, RectF { x: r.x + 40.0, w: name_w - 48.0, ..r }, &TextStyle { size: 13.5, color: ink(), ..TextStyle::default() });
            let mut x = r.x + name_w;
            for (by, _, w) in &cols {
                let (n, text) = match by {
                    By::Io => (row.used.io, words::size(row.used.io)),
                    By::Net => (row.net, words::size(row.net)),
                    _ => (row.used.cpu_ms, self.past.time(row.used.cpu_ms)),
                };
                let st = TextStyle { size: 13.0, color: if n == 0 { faint(0x60) } else { ink() }, align: Align::Right, ..TextStyle::default() };
                p.text(if n == 0 { "–" } else { &text }, RectF { x, w: w - 10.0, ..r }, &st);
                x += w;
            }
        }
        p.pop_clip();
        hits.extend(scrollbar(p, &self.ptr, area, self.past.scroll, rows.len() as f32 * ROW_H).map(|(r, bar)| (r, Hit::Scroll(bar))));
    }

    /// Whether it goes on counting while the window is closed, and the switch.
    fn draw_background(&self, p: &mut Painter, r: RectF, hits: &mut Hits) {
        card(p, r);
        let (words, label) = if self.background {
            ("PixelR keeps counting in the background, from sign-in on.", "Stop")
        } else {
            ("PixelR only counts while it is open, so days without it stay thin.", "Keep counting in the background")
        };
        let b = button(p, &self.ptr, r.right() - 6.0, r.y + r.h / 2.0, label, false);
        hits.push((b, Hit::Background(!self.background)));
        p.text(words, RectF { x: r.x + 14.0, w: (b.x - r.x - 24.0).max(0.0), ..r }, &TextStyle { size: 12.5, color: faint(0xB8), ..TextStyle::default() });
    }
}

#[cfg(test)]
mod tests {
    use super::super::draw::tests::{made_up, picture};
    use super::super::past::tests::{month, some};
    use super::*;
    use crate::taskmgr::view::Page;
    use crate::ui::controls::Pointer;

    #[test]
    fn picture_history() {
        let gib = 1u64 << 30;
        let mut v = made_up((1000.0, 700.0));
        v.click(Hit::Page(Page::History));
        v.past = some(
            &[("Browser", 9_000_000, 60 * gib), ("Game", 14_000_000, 210 * gib), ("Music", 3_000_000, gib), ("Mail", 900_000, gib / 5), ("Notes", 40_000, 0)],
            &[("Browser", 88 * gib), ("Game", 130 * gib), ("Music", 9 * gib), ("Backup", 40 * gib)],
            290 * gib,
        );
        picture("history", &v, false);
        v.click(Hit::PastDay(29));
        picture("history-day", &v, false);
        v.click(Hit::PastDay(29));
        v.click(Hit::PastSort(By::Net));
        v.past.net = v.past.net.take().map(|n| super::super::network::Past { days: (0..30).map(|d| (9.0 + 8.0 * (d as f32 * 1.3).sin()) as u64 * gib).collect(), ..n });
        v.ptr = Pointer { at: Some((560.0, 170.0)), down: false };
        v.background = true;
        picture("history-light", &v, true);
        v.size = (640.0, 480.0);
        v.ptr = Pointer::default();
        picture("history-narrow", &v, false);
        // As it is after a month: this one is in the README and the wiki.
        let mut v = made_up((1000.0, 700.0));
        v.click(Hit::Page(Page::History));
        (v.past, v.background) = (month(), true);
        picture("history-month", &v, false);
    }
}
