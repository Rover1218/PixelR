// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Draws the thermals on the Performance page: a graph of one sensor, and the
//! list of all of them.

use super::draw::Hits;
use super::heat::{self, Level, Sensor};
use super::performance::{Graph, busiest_h, draw_busiest, draw_figures, figures_h};
use super::sampler::Totals;
use super::view::{Hit, Metric, Range, View};
use crate::config::Rgba;
use crate::layout::RectF;
use crate::ui::charts;
use crate::ui::controls::{R_CONTROL, chosen_bar, faint, hairline, ink, is_light, line_fill};
use crate::ui::painter::{Align, Painter, TextStyle};

const HEAD_H: f32 = 24.0;
/// A row with its second line, and without.
const ROW_H: f32 = 40.0;
const LOW_ROW_H: f32 = 27.0;
const LEAST_GRAPH: f32 = 110.0;
/// How near it is to its limit, as a bar with a word.
const BAR_W: f32 = 122.0;
const BAR: f32 = 48.0;
const NUMBER_W: f32 = 62.0;

/// "61 °C"
pub(super) fn degrees(v: f32) -> String {
    format!("{v:.0} °C")
}

fn word(level: Level) -> &'static str {
    match level {
        Level::Fine => "Fine",
        Level::Warm => "Quite warm",
        Level::Hot => "Too hot",
    }
}

/// Green, yellow and red, as people expect it. The word beside it says the same
/// for who can't tell them apart.
pub(super) fn level_colour(level: Level) -> Rgba {
    let (dark, light) = match level {
        Level::Fine => (Rgba(0x0A, 0xAC, 0x23, 0xFF), Rgba(0x00, 0x8A, 0x17, 0xFF)),
        Level::Warm => (Rgba(0xFB, 0xB3, 0x15, 0xFF), Rgba(0xD4, 0x91, 0x00, 0xFF)),
        Level::Hot => (Rgba(0xE0, 0x3E, 0x3E, 0xFF), Rgba(0xC6, 0x23, 0x2C, 0xFF)),
    };
    if is_light() { light } else { dark }
}

/// How high a row can be, and how many there is room for.
fn rows_in(h: f32, n: usize) -> (f32, usize) {
    let row = if n as f32 * ROW_H <= h { ROW_H } else { LOW_ROW_H };
    (row, n.min((h / row).max(0.0) as usize))
}

impl View {
    /// All sensors, with the names their parts have.
    pub(super) fn sensors(&self, t: &Totals) -> Vec<Sensor> {
        heat::sensors(t, &self.machine.cpu, &self.machine.cards, &self.heat)
            .into_iter()
            .map(|s| {
                let Some(part) = s.part else { return s };
                let name = self.part_name(part, t);
                let model = self.about.get(&part).and_then(|f| f.iter().find(|f| f.name == "Model")).map(|f| f.value.clone()).unwrap_or_default();
                // Short: which drive it is stands right above.
                let short = name.split(" (").next().unwrap_or(&name).to_string();
                Sensor { name: if s.name.is_empty() { name } else { format!("{short}, {}", s.name) }, what: if s.what.is_empty() { model } else { s.what }, ..s }
            })
            .collect()
    }

    pub(super) fn draw_heat(&self, p: &mut Painter, r: RectF, t: &Totals, hits: &mut Hits) {
        let all = self.sensors(t);
        let warmest = all.iter().filter_map(|s| s.celsius).reduce(f32::max);
        let watts = |w: f32| format!("{w:.1} W");
        let figures: Vec<(&'static str, String)> = [
            warmest.map(|c| ("Warmest now", degrees(c))),
            t.power.map(|w| ("Processor uses", watts(w.all))),
            t.power.and_then(|w| w.cores).map(|w| ("Its cores use", watts(w))),
            t.slowed.map(|s| ("Slowed down by heat", if s { "Yes" } else { "No" }.to_string())),
        ]
        .into_iter()
        .flatten()
        .collect();
        let busy = self.busiest_then();
        // The list has its rows first, then come the figures; the graph gets what is left.
        let room = |above: f32| rows_in(r.h - LEAST_GRAPH - above - 8.0 - HEAD_H, all.len());
        let above = Some(figures_h(r.w, figures.len())).filter(|h| busy.is_some() || room(*h).1 == all.len()).unwrap_or(0.0);
        let (row_h, n) = room(above);
        let foot = busy.as_ref().map_or(HEAD_H + row_h * n.max(1) as f32, |(_, apps)| busiest_h(apps.len()));
        let graph = RectF { h: (r.h - foot - above - 8.0).max(40.0), ..r };
        match self.range {
            Range::Live => self.draw_sensor(p, graph, &all),
            Range::Day | Range::Month => self.draw_kept(p, graph, Metric::Heat, hits),
        }
        if above > 0.0 {
            draw_figures(p, RectF { y: graph.bottom() + 8.0, h: above, ..r }, &figures);
        }
        let list = RectF { y: r.bottom() - foot, h: foot, ..r };
        match busy {
            Some((when, apps)) => draw_busiest(p, list, &when, &apps, |ms| self.past.time(ms)),
            None => self.draw_sensors(p, list, &all, row_h, n, hits),
        }
    }

    /// The sensor whose graph is shown.
    fn sensor<'a>(&self, all: &'a [Sensor]) -> Option<&'a Sensor> {
        all.iter().find(|s| Some(&s.key) == self.heat.chosen.as_ref()).or(all.first())
    }

    /// The last minute of the chosen one.
    fn draw_sensor(&self, p: &mut Painter, r: RectF, all: &[Sensor]) {
        let middle = TextStyle { size: 13.0, color: faint(0xA8), align: Align::Center, ..TextStyle::default() };
        let Some(s) = self.sensor(all) else {
            return p.text("This PC doesn't tell how warm it is.", r, &middle);
        };
        match self.heat.track(&s.key).filter(|_| s.celsius.is_some()) {
            Some(track) => {
                let c = level_colour(s.level().unwrap_or(Level::Fine));
                self.draw_graph_in(p, r, c, &Graph { what: &s.name, lines: vec![(&track.line, "")], floor: 100.0, words: degrees });
            }
            None => {
                let words = charts::Words { what: &s.name, top: &degrees(100.0), from: "60 seconds", to: "now" };
                let plot = charts::frame(p, r, &words, level_colour(Level::Fine), 0.0);
                let why = if s.inside { "It is a part of the processor: as warm as that, with no sensor of its own to read." } else { "It rests. PixelR doesn't wake it only to ask how warm it is." };
                p.text(why, plot, &middle);
            }
        }
    }

    fn draw_sensors(&self, p: &mut Painter, r: RectF, all: &[Sensor], row_h: f32, n: usize, hits: &mut Hits) {
        let bar_w = if r.w >= 520.0 { BAR_W } else { 0.0 };
        let columns: &[&str] = if r.w >= 400.0 { &["Now", "Lowest", "Highest", "Limit"] } else { &["Now", "Highest"] };
        let number_x = |i: usize| r.right() - 8.0 - (columns.len() - i) as f32 * NUMBER_W;
        let name_w = number_x(0) - r.x - bar_w;
        let head = TextStyle { size: 11.5, color: faint(0xA0), ..TextStyle::default() };
        p.text("Sensor", RectF { x: r.x + 10.0, h: HEAD_H - 4.0, w: name_w, ..r }, &head);
        for (i, title) in columns.iter().enumerate() {
            p.text(title, RectF { x: number_x(i), w: NUMBER_W, h: HEAD_H - 4.0, ..r }, &TextStyle { align: Align::Right, ..head });
        }
        hairline(p, r.x, r.y + HEAD_H - 3.0, r.w);
        let shown = self.sensor(all).map(|s| &s.key);
        for (i, s) in all.iter().take(n).enumerate() {
            let row = RectF { y: r.y + HEAD_H + i as f32 * row_h, h: row_h - 2.0, ..r };
            let on = Some(&s.key) == shown && self.range == Range::Live;
            p.round_rect(row, R_CONTROL, line_fill(on, self.ptr.look(row)));
            if on {
                chosen_bar(p, row);
            }
            hits.push((row, Hit::Sensor(s.key.clone())));
            let name = RectF { x: row.x + 10.0, w: name_w - 18.0, ..row };
            let st = TextStyle { size: 13.0, color: ink(), ..TextStyle::default() };
            if row_h >= ROW_H && !s.what.is_empty() {
                p.text(&s.name, RectF { y: row.y + 3.0, h: 17.0, ..name }, &st);
                p.text(&s.what, RectF { y: row.y + 20.0, h: 15.0, ..name }, &TextStyle { size: 11.0, color: faint(0x90), ..st });
            } else {
                p.text(&s.name, name, &st);
            }
            if let (Some(c), Some(level)) = (s.celsius, s.level())
                && bar_w > 0.0
            {
                let bar = RectF { x: number_x(0) - bar_w, y: row.y + row.h / 2.0 - 2.5, w: BAR, h: 5.0 };
                p.round_rect(bar, 2.5, faint(0x1C));
                p.round_rect(RectF { w: (bar.w * s.share(c)).max(5.0), ..bar }, 2.5, level_colour(level));
                let loud = level != Level::Fine;
                p.text(word(level), RectF { x: bar.right() + 8.0, w: bar_w - BAR - 10.0, ..row }, &TextStyle { size: 11.5, weight: if loud { 600 } else { 400 }, color: if loud { ink() } else { faint(0x90) }, ..TextStyle::default() });
            }
            if s.inside && bar_w > 0.0 {
                p.text("As the processor", RectF { x: number_x(0) - bar_w, w: bar_w, ..row }, &TextStyle { size: 11.5, color: faint(0x90), ..TextStyle::default() });
            }
            let track = self.heat.track(&s.key);
            for (i, title) in columns.iter().enumerate() {
                let value = match *title {
                    "Now" => Some(s.celsius.map_or_else(|| if s.inside { "–" } else { "Rests" }.into(), degrees)),
                    "Lowest" => track.map(|t| degrees(t.low)),
                    "Highest" => track.map(|t| degrees(t.high)),
                    _ => s.limit.map(degrees),
                };
                let st = TextStyle { size: 13.0, weight: if i == 0 { 600 } else { 400 }, color: if i == 0 { ink() } else { faint(0xB8) }, align: Align::Right };
                p.text(value.as_deref().unwrap_or("–"), RectF { x: number_x(i), w: NUMBER_W, ..row }, &st);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::draw::tests::{made_up, picture};
    use super::super::heat::DriveHeat;
    use super::*;
    use crate::taskmgr::parts::HEAT;
    use crate::taskmgr::view::Page;

    pub fn warm(size: (f32, f32)) -> View {
        let mut v = made_up(size);
        v.click(Hit::Page(Page::Performance));
        v.click(Hit::Part(HEAT));
        v.heat.drives = vec![DriveHeat { number: 0, celsius: Some(47.0), spot: Some(68.0), limit: Some(81.0) }, DriveHeat { number: 1, celsius: None, ..DriveHeat::default() }];
        for _ in 0..3 {
            let r = v.reading.clone().unwrap();
            v.read(r, 0);
        }
        v
    }

    #[test]
    fn picture_thermals() {
        let mut v = warm((1080.0, 740.0));
        let hits = picture("thermals", &v, false);
        let rows: Vec<&Hit> = hits.iter().map(|h| &h.1).filter(|h| matches!(h, Hit::Sensor(_))).collect();
        assert_eq!(rows.len(), 6, "each has a row, the graphics in the processor too");
        v.click(Hit::Sensor("disk 1".into()));
        picture("thermals-light", &v, true);
        picture("thermals-narrow", &warm((640.0, 480.0)), false);
        v.click(Hit::Range(Range::Day));
        picture("thermals-day", &v, false);
    }

    #[test]
    fn rows_get_lower_before_one_is_left_out() {
        assert_eq!((rows_in(200.0, 5), rows_in(140.0, 5), rows_in(60.0, 5), rows_in(-9.0, 5)), ((ROW_H, 5), (LOW_ROW_H, 5), (LOW_ROW_H, 2), (LOW_ROW_H, 0)));
    }
}
