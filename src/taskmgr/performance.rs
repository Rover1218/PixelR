// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The Performance page: every part of the PC in a list, and the chosen one
//! large with all that is known about it, over the last minute, day or month.

use super::about::Fact;
use super::draw::{Hits, colour};
use super::heat::Level;
use super::heat_draw::{degrees, level_colour};
use super::history::{History, LENGTH};
use super::parts::{self, CardNow, DiskNow, ENGINES, Line, NetNow, Part};
use super::sampler::Totals;
use super::usage::{AppUse, DAYS, Load};
use super::view::{FOOT, Hit, Metric, PART_H, PARTS_TOP, Range, View};
use super::words;
use crate::config::Rgba;
use crate::layout::RectF;
use crate::ui::charts;
use crate::ui::controls::{self, card, chosen_bar, faint, ink, line_fill, scrollbar, segments};
use crate::ui::painter::{Align, Painter, TextStyle};

const GAP: f32 = 10.0;
/// A figure that changes, and a line of what doesn't.
const FIGURE: (f32, f32) = (132.0, 43.0);
const LINE_H: f32 = 19.0;
/// The graphs get at least this; what then doesn't fit below is left out.
const LEAST_GRAPH: f32 = 96.0;
/// What the memory is used for: a bar with its words.
const USES_H: f32 = 58.0;
/// The list of who was busy.
const BUSY_TITLE_H: f32 = 26.0;
const BUSY_H: f32 = 26.0;
const BUSY_ROWS: usize = 5;
/// The least a rate's graph reaches up to, or an idle line would look busy.
const RATE_FLOOR: f32 = 256.0 * 1024.0;

fn name(m: Metric) -> &'static str {
    match m {
        Metric::Cpu => "CPU",
        Metric::Memory => "Memory",
        Metric::Heat => "Thermals",
        Metric::Disk => "Disk",
        Metric::Network => "Network",
        Metric::Gpu => "GPU",
        Metric::Npu => "NPU",
    }
}

fn is_rate(m: Metric) -> bool {
    matches!(m, Metric::Disk | Metric::Network)
}

/// What a value of this reading reads like.
fn value(m: Metric, v: f32) -> String {
    match m {
        Metric::Heat => degrees(v),
        _ if is_rate(m) => words::rate(v as u64),
        _ => words::percent(v.round()),
    }
}

/// What the graph of this reading shows.
fn what(m: Metric) -> &'static str {
    match m {
        Metric::Disk => "A second, all disks together",
        Metric::Network => "A second, all networks together",
        Metric::Heat => "The PC's own sensor, on average",
        Metric::Gpu => "% in use, the busiest card",
        _ => "% in use",
    }
}

/// The names of the two ways a rate goes.
fn ways(m: Metric) -> (&'static str, &'static str) {
    if m == Metric::Disk { ("read", "written") } else { ("received", "sent") }
}

/// The two figures of a reading in what was kept; the second only for rates.
fn of(m: Metric, l: &Load) -> (f32, f32) {
    match m {
        Metric::Cpu => (l.cpu, 0.0),
        Metric::Memory => (l.memory, 0.0),
        Metric::Heat => (l.heat.unwrap_or(0.0), 0.0),
        Metric::Disk => (l.read, l.write),
        Metric::Network => (l.down, l.up),
        Metric::Gpu | Metric::Npu => (l.gpu, 0.0),
    }
}

/// One graph of the last minute.
pub(super) struct Graph<'a> {
    pub what: &'a str,
    /// One line, or two that go opposite ways, each with its name.
    pub lines: Vec<(&'a History, &'static str)>,
    /// The least it reaches up to.
    pub floor: f32,
    pub words: fn(f32) -> String,
}

fn percent(v: f32) -> String {
    words::percent(v.round())
}

fn rate(v: f32) -> String {
    words::rate(v as u64)
}

fn bytes(v: f32) -> String {
    words::size(v as u64)
}

/// "9.1 of 15.7 GB"
fn part_of(part: u64, all: u64) -> String {
    let (part, all) = (words::size(part), words::size(all));
    match (part.split_once(' '), all.split_once(' ')) {
        (Some((n, a)), Some((_, b))) if a == b => format!("{n} of {all}"),
        _ => format!("{part} of {all}"),
    }
}

impl View {
    pub fn draw_performance(&self, p: &mut Painter, hits: &mut Hits) {
        let c = self.content();
        let Some(r) = &self.reading else {
            return controls::title(p, c, "Performance", "Measuring…");
        };
        let ranges = [(Range::Live, "Live"), (Range::Day, "24 hours"), (Range::Month, "30 days")];
        let labels = ranges.map(|(_, l)| l);
        let at = segments(p, &self.ptr, c.right(), 41.0, &labels, ranges.iter().position(|(r, _)| *r == self.range).unwrap_or(0));
        let left = at.first().map_or(c.right(), |r| r.x);
        hits.extend(at.into_iter().zip(ranges).map(|(rect, (r, _))| (rect, Hit::Range(r))));
        controls::title(p, RectF { w: left - c.x - 16.0, ..c }, "Performance", &format!("On for {}", words::duration(r.totals.uptime_s)));

        let list = self.parts_list();
        let parts = self.parts();
        p.push_clip(list);
        for (i, part) in parts.iter().enumerate() {
            let row = RectF { y: list.y + i as f32 * PART_H - self.parts_scroll, h: PART_H - 2.0, ..list };
            self.draw_part(p, row, *part, &r.totals);
            hits.push((row.clipped(list), Hit::Part(*part)));
        }
        p.pop_clip();
        let bar = scrollbar(p, &self.ptr, list, self.parts_scroll, parts.len() as f32 * PART_H);
        let x = list.right() + GAP;
        self.draw_large(p, RectF { x, y: PARTS_TOP, w: c.right() - x, h: (self.size.1 - PARTS_TOP - FOOT).max(0.0) }, &r.totals, hits);
        // Last, so it can be taken hold of beside the card.
        hits.extend(bar.map(|(r, bar)| (r, Hit::Scroll(bar))));
    }

    fn line(&self, part: Part, line: Line) -> Option<&History> {
        self.graphs.get(&(part, line))
    }

    /// What a part is called: "Disk 0 (C:)", "Wi-Fi", "GPU 1".
    pub(super) fn part_name(&self, part: Part, t: &Totals) -> String {
        match part.kind {
            Metric::Disk => t.disks.iter().find(|d| u64::from(d.number) == part.id).map_or_else(|| "Disk".into(), |d| if d.letters.is_empty() { format!("Disk {}", d.number) } else { format!("Disk {} ({})", d.number, d.letters) }),
            Metric::Network => t.nets.iter().find(|n| n.luid == part.id).map_or_else(|| "Network".into(), |n| n.name.clone()),
            Metric::Gpu | Metric::Npu => {
                let alike: Vec<&CardNow> = t.cards.iter().filter(|c| c.part.kind == part.kind).collect();
                let at = alike.iter().position(|c| c.part == part).unwrap_or(0);
                format!("{} {at}", name(part.kind))
            }
            kind => name(kind).into(),
        }
    }

    /// Its newest figures, in a few words.
    fn part_now(&self, part: Part, t: &Totals) -> String {
        match part.kind {
            Metric::Cpu => [Some(percent(t.cpu)), t.mhz.map(words::ghz)].into_iter().flatten().collect::<Vec<_>>().join("  "),
            Metric::Heat => [t.warmth.map(degrees), t.power.map(|w| format!("{:.0} W", w.all))].into_iter().flatten().collect::<Vec<_>>().join("  "),
            Metric::Memory => format!("{}  {}", part_of(t.memory.used, t.memory.total), percent(share(t.memory.used, t.memory.total))),
            Metric::Disk => t.disks.iter().find(|d| u64::from(d.number) == part.id).map(|d| [Some(percent(d.busy)), Some(words::rate(d.read_bps + d.write_bps)), self.drive_heat(part).map(degrees)].into_iter().flatten().collect::<Vec<_>>().join("  ")).unwrap_or_default(),
            Metric::Network => t.nets.iter().find(|n| n.luid == part.id).map(|n| format!("↓ {}  ↑ {}", words::rate(n.down_bps), words::rate(n.up_bps))).unwrap_or_default(),
            Metric::Gpu | Metric::Npu => t.cards.iter().find(|c| c.part == part).map(|c| [Some(percent(c.busy)), c.sensors.celsius.map(|d| format!("{d} °C"))].into_iter().flatten().collect::<Vec<_>>().join("  ")).unwrap_or_default(),
        }
    }

    fn draw_part(&self, p: &mut Painter, r: RectF, part: Part, t: &Totals) {
        let on = self.part == part;
        let c = if part.kind == Metric::Heat { level_colour(Level::of(t.warmth.unwrap_or(0.0), None)) } else { colour(part.kind) };
        p.round_rect(r, controls::R_CONTROL, line_fill(on, self.ptr.look(r)));
        if on {
            chosen_bar(p, r);
        }
        let mut words = RectF { x: r.x + 12.0, w: r.w - 18.0, ..r };
        if r.w > 190.0 {
            let small = RectF { x: r.x + 12.0, y: r.y + 11.0, w: 58.0, h: r.h - 22.0 };
            let pair = match part.kind {
                Metric::Network => (self.line(part, Line::Received), self.line(part, Line::Sent), RATE_FLOOR),
                _ => (self.line(part, Line::Busy), None, 100.0),
            };
            if let Some(a) = pair.0 {
                let top = pair.1.map_or(0.0, |b| b.top(0.0)).max(a.top(pair.2));
                charts::line(p, small, &a.parts(top), pair.1.map(|b| b.parts(top)).as_deref(), c);
            }
            p.round_rect_stroke(small, 0.0, 1.0, c.at(0x90));
            words = RectF { x: small.right() + 10.0, w: r.right() - small.right() - 16.0, ..r };
        }
        p.text(&self.part_name(part, t), RectF { y: r.y + 11.0, h: 19.0, ..words }, &TextStyle { size: 13.5, weight: 600, color: ink(), ..TextStyle::default() });
        p.text(&self.part_now(part, t), RectF { y: r.y + 30.0, h: 17.0, ..words }, &TextStyle { size: 11.5, color: faint(0xB4), ..TextStyle::default() });
    }

    fn draw_large(&self, p: &mut Painter, r: RectF, t: &Totals, hits: &mut Hits) {
        card(p, r);
        let part = self.part;
        let inner = RectF { x: r.x + 18.0, y: r.y + 12.0, w: r.w - 36.0, h: r.h - 24.0 };
        let title = TextStyle { size: 16.0, weight: 600, color: ink(), ..TextStyle::default() };
        let named = self.part_name(part, t);
        p.text(&named, RectF { h: 24.0, ..inner }, &title);
        let after = p.text_width(&named, &title) + 12.0;
        let mut words_w = 0.0;
        if part.kind == Metric::Cpu && self.range == Range::Live && self.cores.len() > 1 {
            let at = segments(p, &self.ptr, inner.right() + 4.0, inner.y + 12.0, &["Together", "Each"], usize::from(self.each_core));
            words_w = inner.right() - at.first().map_or(inner.right(), |r| r.x);
            hits.extend(at.into_iter().zip([false, true]).map(|(r, each)| (r, Hit::EachCore(each))));
        }
        let hardware = self.hardware(part, t);
        p.text(&hardware, RectF { x: inner.x + after, w: (inner.w - after - words_w - 12.0).max(0.0), y: inner.y + 1.0, h: 24.0 }, &TextStyle { size: 12.5, color: faint(0xA0), ..TextStyle::default() });

        if part.kind == Metric::Heat {
            return self.draw_heat(p, RectF { y: inner.y + 30.0, h: inner.h - 30.0, ..inner }, t, hits);
        }
        let busy = self.busiest_then();
        let below = inner.h - 30.0;
        let figures = self.figures(part, t);
        // What stands beside the title isn't said again.
        let known: Vec<Fact> = self.about.get(&part).into_iter().flatten().filter(|f| f.value != hardware && !(f.name == "Temperature" && self.drive_heat(part).is_some())).cloned().collect();
        let foot = match &busy {
            Some((_, apps)) => busiest_h(apps.len()),
            None => figures_h(inner.w, figures.len()) + lines_that_fit(inner.w, &known, below - LEAST_GRAPH - figures_h(inner.w, figures.len())) as f32 * LINE_H,
        };
        let graphs = RectF { y: inner.y + 30.0, h: (below - foot - 8.0).max(40.0), ..inner };
        match self.range {
            Range::Live => self.draw_now(p, graphs, part, t),
            Range::Day | Range::Month => self.draw_kept(p, graphs, part.kind, hits),
        }
        let foot = RectF { y: inner.bottom() - foot, h: foot, ..inner };
        if let Some((when, apps)) = busy {
            return draw_busiest(p, foot, &when, &apps, |ms| self.past.time(ms));
        }
        draw_figures(p, foot, &figures);
        let h = figures_h(inner.w, figures.len());
        draw_known(p, RectF { y: foot.y + h, h: foot.h - h, ..foot }, &known);
    }

    /// How warm the drive is that this part is, while it tells.
    fn drive_heat(&self, part: Part) -> Option<f32> {
        self.heat.drives.iter().find(|d| part.kind == Metric::Disk && u64::from(d.number) == part.id)?.celsius
    }

    fn hardware(&self, part: Part, t: &Totals) -> String {
        let known = |name: &str| self.about.get(&part).and_then(|f| f.iter().find(|f| f.name == name)).map(|f| f.value.clone()).unwrap_or_default();
        match part.kind {
            Metric::Cpu => self.machine.cpu.clone(),
            Metric::Heat => "Lowest and highest since this window opened".into(),
            Metric::Memory => format!("{} {}", words::size(t.memory.total), known("Kind")),
            Metric::Disk => known("Model"),
            Metric::Network => known("Adapter"),
            Metric::Gpu | Metric::Npu => self.machine.cards.iter().find(|c| c.part() == part).map(|c| c.name.clone()).unwrap_or_default(),
        }
    }

    /// The graphs of the last minute.
    fn draw_now(&self, p: &mut Painter, r: RectF, part: Part, t: &Totals) {
        let of = |line: Line| self.line(part, line);
        let one = |what: &'static str, line: Line| of(line).map(|h| Graph { what, lines: vec![(h, "")], floor: 100.0, words: percent });
        let memory = |what: &'static str, line: Line, all: u64| of(line).map(|h| Graph { what, lines: vec![(h, "")], floor: all.max(1) as f32, words: bytes });
        let upper = |part: f32| RectF { h: (r.h - GAP) * part, ..r };
        let lower = |part: f32| RectF { y: r.y + (r.h - GAP) * part + GAP, h: (r.h - GAP) * (1.0 - part), ..r };
        // Two rows only where both can still be read.
        let is_high = r.h > 190.0;
        match part.kind {
            Metric::Cpu if self.each_core && self.cores.len() > 1 => self.draw_each(p, r),
            Metric::Cpu => self.draw_graph(p, r, part, one("% in use", Line::Busy)),
            Metric::Heat => {}
            Metric::Memory => {
                let bar = t.lists.filter(|_| r.h > USES_H + LEAST_GRAPH);
                let graph = RectF { h: r.h - if bar.is_some() { USES_H } else { 0.0 }, ..r };
                self.draw_graph(p, graph, part, one("% in use", Line::Busy));
                if let Some(lists) = bar {
                    let used = t.memory.used.saturating_sub(lists.modified);
                    draw_uses(p, RectF { y: graph.bottom(), h: USES_H, ..r }, &[("Programs", used), ("Modified", lists.modified), ("Standby", lists.standby), ("Free", lists.free)]);
                }
            }
            Metric::Disk => {
                let rates = of(Line::Read).zip(of(Line::Written)).map(|(a, b)| Graph { what: "Read and written a second", lines: vec![(a, "read"), (b, "written")], floor: RATE_FLOOR, words: rate });
                if !is_high {
                    return self.draw_graph(p, r, part, one("% of the time busy", Line::Busy));
                }
                self.draw_graph(p, upper(0.55), part, one("% of the time busy", Line::Busy));
                self.draw_graph(p, lower(0.55), part, rates);
            }
            Metric::Network => {
                let rates = of(Line::Received).zip(of(Line::Sent)).map(|(a, b)| Graph { what: "Received and sent a second", lines: vec![(a, "received"), (b, "sent")], floor: RATE_FLOOR, words: rate });
                self.draw_graph(p, r, part, rates);
            }
            Metric::Gpu | Metric::Npu => {
                let card = self.machine.cards.iter().find(|c| c.part() == part);
                let engines: Vec<(usize, &History)> = (0..ENGINES.len()).filter_map(|i| Some((i, of(Line::Engine(i))?))).take(4).collect();
                let area = if is_high { upper(0.6) } else { r };
                if engines.is_empty() {
                    self.draw_graph(p, area, part, one("% in use", Line::Busy));
                } else {
                    let columns = if engines.len() > 2 && area.h < 170.0 { engines.len() } else { engines.len().min(2) };
                    let rows = engines.len().div_ceil(columns);
                    let (w, h) = ((area.w + GAP) / columns as f32, (area.h + 4.0) / rows as f32);
                    for (n, (i, engine)) in engines.iter().enumerate() {
                        let cell = RectF { x: area.x + (n % columns) as f32 * w, y: area.y + (n / columns) as f32 * h, w: w - GAP, h: h - 4.0 };
                        self.draw_small(p, cell, part, ENGINES[*i].1, engine);
                    }
                }
                if is_high {
                    let (own, shared) = card.map_or((0, 0), |c| (c.own, c.shared));
                    let half = (r.w - GAP) / 2.0;
                    let below = lower(0.6);
                    let both = own > 0 && of(Line::Own).is_some_and(|h| h.top(0.0) > 0.0);
                    if both {
                        self.draw_graph(p, RectF { w: half, ..below }, part, memory("Own memory in use", Line::Own, own));
                    }
                    self.draw_graph(p, if both { RectF { x: below.x + half + GAP, w: half, ..below } } else { below }, part, memory("Memory borrowed from the PC", Line::Shared, shared));
                }
            }
        }
    }

    pub(super) fn draw_graph(&self, p: &mut Painter, r: RectF, part: Part, graph: Option<Graph>) {
        if let Some(g) = graph {
            self.draw_graph_in(p, r, colour(part.kind), &g);
        }
    }

    pub(super) fn draw_graph_in(&self, p: &mut Painter, r: RectF, c: Rgba, g: &Graph) {
        let top = g.lines.iter().map(|(h, _)| h.top(g.floor)).fold(g.floor, f32::max);
        let words = charts::Words { what: g.what, top: &(g.words)(top), from: "60 seconds", to: "now" };
        // A column is six seconds: the grid moves by a sixth with each.
        let plot = charts::frame(p, r, &words, c, (self.readings % 6) as f32 / 6.0);
        let lines: Vec<Vec<f32>> = g.lines.iter().map(|(h, _)| h.parts(top)).collect();
        if g.lines.len() > 1 {
            // Between what it shows and how far up it goes.
            legend(p, RectF { y: r.y - 4.0, w: r.w - 76.0, ..r }, &[(c, g.lines[0].1), (faint(0xB0), g.lines[1].1)]);
        }
        charts::line(p, plot, &lines[0], lines.get(1).map(Vec::as_slice), c);
        let Some(i) = charts::point_at(plot, self.ptr.at, lines[0].len()) else { return };
        let hue = |n: usize| if n == 0 { c } else { faint(0xB0) };
        let dots: Vec<(f32, Rgba)> = lines.iter().enumerate().map(|(n, l)| (l[i], hue(n))).collect();
        let values: Vec<(Rgba, String, &str)> = lines.iter().enumerate().map(|(n, l)| (hue(n), (g.words)(l[i] * top), g.lines[n].1)).collect();
        let x = charts::cross(p, plot, i, lines[0].len(), &dots);
        let ago = LENGTH.min(lines[0].len()) - 1 - i;
        charts::tip(p, plot, x, &values, &if ago == 0 { "now".into() } else { format!("{ago} s ago") });
    }

    /// A small graph of one engine, with its name and its newest value.
    fn draw_small(&self, p: &mut Painter, r: RectF, part: Part, name: &str, h: &History) {
        let c = colour(part.kind);
        let st = TextStyle { size: 11.5, color: faint(0xB0), ..TextStyle::default() };
        p.text(name, RectF { h: 16.0, w: (r.w - 34.0).max(0.0), ..r }, &st);
        p.text(&percent(h.last()), RectF { h: 16.0, ..r }, &TextStyle { align: Align::Right, color: ink(), ..st });
        let plot = RectF { y: r.y + 18.0, h: (r.h - 18.0).max(1.0), ..r };
        charts::grid(p, plot, c, (self.readings % 6) as f32 / 6.0, (10, 4));
        charts::line(p, plot, &h.parts(100.0), None, c);
    }

    /// What changes from second to second.
    fn figures(&self, part: Part, t: &Totals) -> Vec<(&'static str, String)> {
        let m = &t.memory;
        match part.kind {
            Metric::Cpu => vec![
                ("In use", percent(t.cpu)),
                ("Speed", t.mhz.map_or_else(|| "–".into(), words::ghz)),
                ("Processes", words::many(m.processes as usize)),
                ("Threads", words::many(m.threads as usize)),
                ("Handles", words::many(m.handles as usize)),
                ("On for", words::duration(t.uptime_s)),
            ]
            .into_iter()
            .chain(t.warmth.map(|c| ("Temperature", degrees(c))))
            .chain(t.power.map(|w| ("Power", format!("{:.1} W", w.all))))
            .collect(),
            Metric::Heat => Vec::new(),
            Metric::Memory => vec![
                ("In use", words::size(m.used)),
                ("Available", words::size(m.total.saturating_sub(m.used))),
                ("Committed", part_of(m.committed, m.commit_limit)),
                ("Cached", words::size(t.lists.map_or(m.cached, |l| l.modified + l.standby))),
                ("Compressed", words::size(t.compressed)),
                ("Paged pool", words::size(m.paged_pool)),
                ("Non-paged pool", words::size(m.fixed_pool)),
                ("Page file", part_of(t.page_files.0, t.page_files.1)),
            ],
            Metric::Disk => t.disks.iter().find(|d| u64::from(d.number) == part.id).map(|d| disk_figures(d, self.drive_heat(part))).unwrap_or_default(),
            Metric::Network => t.nets.iter().find(|n| n.luid == part.id).map(net_figures).unwrap_or_default(),
            Metric::Gpu | Metric::Npu => {
                let own = self.machine.cards.iter().find(|c| c.part() == part).map_or((0, 0), |c| (c.own, c.shared));
                t.cards.iter().find(|c| c.part == part).map(|c| card_figures(c, own)).unwrap_or_default()
            }
        }
    }

    /// Bars of what was counted: by the hour for a day, by the day for a month.
    /// When the chosen bar was, and who was busy then.
    pub(super) fn busiest_then(&self) -> Option<(String, Vec<AppUse>)> {
        let (i, l) = (self.moment? as i64, self.past.ledger.as_ref()?);
        match self.range {
            Range::Live => None,
            Range::Day => {
                let hour = l.hour() - 23 + i;
                Some((format!("{}, {:02}:00 to {:02}:59", words::date(hour.div_euclid(24)), hour.rem_euclid(24), hour.rem_euclid(24)), l.busiest(hour)))
            }
            Range::Month => {
                let day = l.today() - DAYS + 1 + i;
                Some((words::date(day), l.busiest_on(day)))
            }
        }
    }

    pub(super) fn draw_kept(&self, p: &mut Painter, r: RectF, m: Metric, hits: &mut Hits) {
        let day = self.range == Range::Day;
        let ledger = self.past.ledger.as_ref().filter(|_| m != Metric::Npu);
        let loads = ledger.map(|l| if day { l.last_day() } else { l.last_month() }).unwrap_or_default();
        let sums: Vec<Option<f32>> = loads.iter().map(|l| l.as_ref().filter(|l| m != Metric::Heat || l.heat.is_some()).map(|l| of(m, l).0 + of(m, l).1)).collect();
        let most = sums.iter().flatten().copied().fold(if is_rate(m) { RATE_FLOOR } else { 100.0 }, f32::max);
        // The busiest one doesn't touch the top.
        let top = if is_rate(m) { words::ceiling(most as u64) as f32 } else { most };
        // Each hour or day is as warm as it was.
        let hue = |v: f32| if m == Metric::Heat { level_colour(Level::of(v, None)) } else { colour(m) };
        let warmest = sums.iter().flatten().copied().fold(0.0, f32::max);
        let when = |i: usize| {
            ledger.map_or(String::new(), |l| if day { format!("{:02}:00", (l.hour() - 23 + i as i64).rem_euclid(24)) } else { words::date(l.today() + 1 + i as i64 - loads.len() as i64) })
        };
        let (from, to) = (when(0), if day { "now" } else { "today" });
        let words = charts::Words { what: what(m), top: &value(m, top), from: &from, to };
        let plot = charts::frame(p, r, &words, hue(warmest), 0.0);
        if sums.iter().all(Option::is_none) {
            let words = if m == Metric::Npu { "The NPU is only shown live." } else { "Nothing counted yet. PixelR counts once a minute while it is open; the History page can keep it counting." };
            p.text(words, plot, &TextStyle { size: 13.0, color: faint(0xA8), align: Align::Center, ..TextStyle::default() });
            return;
        }
        let slot = plot.w / sums.len() as f32;
        hits.extend((0..sums.len()).map(|i| (RectF { x: plot.x + slot * i as f32, w: slot, ..plot }, Hit::Moment(i))));
        let over = charts::bar_at(plot, self.ptr.at, sums.len());
        let at = over.or(self.moment);
        if m == Metric::Heat {
            for level in [Level::Fine, Level::Warm, Level::Hot] {
                charts::bars(p, plot, &sums.iter().map(|s| s.filter(|v| Level::of(*v, None) == level).map(|v| v / top)).collect::<Vec<_>>(), level_colour(level), at);
            }
        } else {
            charts::bars(p, plot, &sums.iter().map(|s| s.map(|v| v / top)).collect::<Vec<_>>(), colour(m), at);
        }
        if over.is_none() && self.moment.is_none() {
            return;
        }
        let Some((i, load)) = over.and_then(|i| Some((i, loads[i].as_ref().filter(|_| sums[i].is_some())?))) else { return };
        let (a, b) = of(m, load);
        let (first, second) = ways(m);
        let values = if let Some(most) = load.hottest.filter(|_| m == Metric::Heat) {
            vec![(hue(a), value(m, a), "on average"), (hue(most), value(m, most), "at most")]
        } else if is_rate(m) { vec![(colour(m), value(m, a), first), (colour(m), value(m, b), second)] } else { vec![(colour(m), value(m, a), "on average")] };
        let x = plot.x + plot.w * (i as f32 + 0.5) / sums.len() as f32;
        charts::tip(p, plot, x, &values, &when(i));
    }

    /// A small graph for each processor, as many beside each other as fit.
    fn draw_each(&self, p: &mut Painter, r: RectF) {
        let c = colour(parts::CPU.kind);
        p.text(&format!("% in use, each of {} processors, 60 seconds", self.cores.len()), RectF { h: 16.0, ..r }, &TextStyle { size: 11.0, color: faint(0x90), ..TextStyle::default() });
        let area = RectF { y: r.y + 18.0, h: (r.h - 18.0).max(1.0), ..r };
        let (columns, rows) = charts::tiles(area, self.cores.len());
        let (w, h) = (area.w / columns as f32, area.h / rows as f32);
        for (i, core) in self.cores.iter().enumerate() {
            let cell = RectF { x: area.x + (i % columns) as f32 * w, y: area.y + (i / columns) as f32 * h, w: w - 6.0, h: h - 6.0 };
            charts::grid(p, cell, c, 0.0, (1, 2));
            charts::line(p, cell, &core.parts(100.0), None, c);
            p.text(&words::percent(core.last().round()), RectF { x: cell.x + 5.0, y: cell.y + 2.0, w: 50.0, h: 14.0 }, &TextStyle { size: 10.5, color: faint(0xA0), ..TextStyle::default() });
        }
    }

}

fn share(part: u64, all: u64) -> f32 {
    if all > 0 { (part as f64 * 100.0 / all as f64) as f32 } else { 0.0 }
}

fn disk_figures(d: &DiskNow, celsius: Option<f32>) -> Vec<(&'static str, String)> {
    let mut all = vec![
        ("Active time", percent(d.busy)),
        ("Response time", format!("{:.1} ms", d.wait_ms)),
        ("Read speed", words::rate(d.read_bps)),
        ("Write speed", words::rate(d.write_bps)),
        ("Reads a second", format!("{:.0}", d.reads)),
        ("Writes a second", format!("{:.0}", d.writes)),
        ("Waiting", d.queue.to_string()),
    ];
    all.extend(celsius.map(|c| ("Temperature", degrees(c))));
    all
}

fn net_figures(n: &NetNow) -> Vec<(&'static str, String)> {
    vec![("Receive", words::rate(n.down_bps)), ("Send", words::rate(n.up_bps)), ("Received so far", words::size(n.received)), ("Sent so far", words::size(n.sent))]
}

fn card_figures(c: &CardNow, (own, shared): (u64, u64)) -> Vec<(&'static str, String)> {
    [
        Some(("In use", percent(c.busy))),
        (own > 0).then(|| ("Own memory", part_of(c.own, own))),
        Some(("Borrowed memory", if shared > 0 { part_of(c.shared, shared) } else { words::size(c.shared) })),
        c.sensors.celsius.map(|d| ("Temperature", format!("{d} °C"))),
        c.sensors.power.map(|v| ("Power", percent(v))),
        c.sensors.memory_mhz.map(|v| ("Memory speed", words::ghz(v as f32))),
        c.sensors.fan_rpm.map(|v| ("Fan", format!("{v} rpm"))),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// How high the list of who was busy is.
pub(super) fn busiest_h(apps: usize) -> f32 {
    BUSY_TITLE_H + BUSY_H * apps.clamp(1, BUSY_ROWS) as f32
}

fn figure_columns(w: f32) -> usize {
    ((w / FIGURE.0) as usize).max(2)
}

pub(super) fn figures_h(w: f32, n: usize) -> f32 {
    n.div_ceil(figure_columns(w)) as f32 * FIGURE.1 + 6.0
}

pub(super) fn draw_figures(p: &mut Painter, r: RectF, figures: &[(&str, String)]) {
    let columns = figure_columns(r.w);
    let w = r.w / columns as f32;
    for (i, (label, value)) in figures.iter().enumerate() {
        let f = RectF { x: r.x + (i % columns) as f32 * w, y: r.y + (i / columns) as f32 * FIGURE.1, w: w - 8.0, h: FIGURE.1 };
        p.text(label, RectF { y: f.y + 4.0, h: 16.0, ..f }, &TextStyle { size: 11.5, color: faint(0xA0), ..TextStyle::default() });
        p.text(value, RectF { y: f.y + 19.0, h: 22.0, ..f }, &TextStyle { size: 15.0, weight: 600, color: ink(), ..TextStyle::default() });
    }
}

/// Where each fact goes: its line, and its column of so many.
fn places(w: f32, known: &[Fact]) -> Vec<(usize, usize)> {
    let columns = if w >= 430.0 { 2 } else { 1 };
    let (mut line, mut column) = (0, 0);
    known
        .iter()
        .map(|f| {
            if f.wide && column > 0 {
                (line, column) = (line + 1, 0);
            }
            let at = (line, column);
            column += if f.wide { columns } else { 1 };
            if column >= columns {
                (line, column) = (line + 1, 0);
            }
            at
        })
        .collect()
}

/// How many lines of facts there is room for.
fn lines_that_fit(w: f32, known: &[Fact], h: f32) -> usize {
    let all = places(w, known).last().map_or(0, |(line, _)| line + 1);
    all.min((h / LINE_H).max(0.0) as usize)
}

fn draw_known(p: &mut Painter, r: RectF, known: &[Fact]) {
    const LABEL_W: f32 = 118.0;
    let half = if r.w >= 430.0 { r.w / 2.0 } else { r.w };
    let lines = (r.h / LINE_H).round() as usize;
    for (f, (line, column)) in known.iter().zip(places(r.w, known)).filter(|(_, at)| at.0 < lines) {
        let at = RectF { x: r.x + column as f32 * half, y: r.y + line as f32 * LINE_H, w: if f.wide { r.w } else { half - 10.0 }, h: LINE_H };
        p.text(f.name, RectF { w: LABEL_W, ..at }, &TextStyle { size: 12.0, color: faint(0xA0), ..TextStyle::default() });
        p.text(&f.value, RectF { x: at.x + LABEL_W, w: (at.w - LABEL_W).max(0.0), ..at }, &TextStyle { size: 12.0, color: ink(), ..TextStyle::default() });
    }
}

/// What the memory is used for: one bar in the memory's colour, the fuller the
/// less it can be used for something else.
fn draw_uses(p: &mut Painter, r: RectF, uses: &[(&str, u64); 4]) {
    const SHADES: [u8; 4] = [0xFF, 0xA0, 0x58, 0x1C];
    let c = colour(Metric::Memory);
    let all = uses.iter().map(|u| u.1).sum::<u64>().max(1) as f32;
    let bar = RectF { y: r.y + 6.0, h: 20.0, ..r };
    let mut x = bar.x;
    for ((_, bytes), shade) in uses.iter().zip(SHADES) {
        let w = bar.w * *bytes as f32 / all;
        // A thin gap keeps them apart.
        p.round_rect(RectF { x, w: (w - 2.0).max(1.0), ..bar }, 1.5, c.at(shade));
        x += w;
    }
    let w = r.w / uses.len() as f32;
    for (i, ((name, bytes), shade)) in uses.iter().zip(SHADES).enumerate() {
        let at = RectF { x: r.x + i as f32 * w, y: bar.bottom() + 6.0, w, h: 16.0 };
        p.round_rect(RectF { y: at.y + 4.0, w: 8.0, h: 8.0, ..at }, 2.0, c.at(shade));
        p.text(&format!("{name}  {}", words::size(*bytes)), RectF { x: at.x + 13.0, w: at.w - 15.0, ..at }, &TextStyle { size: 11.0, color: faint(0xC0), ..TextStyle::default() });
    }
}

/// Who was busy at the chosen moment, the busiest first.
pub(super) fn draw_busiest(p: &mut Painter, r: RectF, when: &str, apps: &[AppUse], time: impl Fn(u64) -> String) {
    let title = TextStyle { size: 13.0, weight: 600, color: ink(), ..TextStyle::default() };
    p.text(&format!("Busiest on {when}"), RectF { h: BUSY_TITLE_H, ..r }, &title);
    if apps.is_empty() {
        return p.text("Nobody counted then.", RectF { y: r.y + BUSY_TITLE_H, h: BUSY_H, ..r }, &TextStyle { size: 13.0, color: faint(0xA0), ..TextStyle::default() });
    }
    let most = apps.first().map_or(1, |a| a.used.cpu_ms.max(1));
    for (i, a) in apps.iter().take(BUSY_ROWS).enumerate() {
        let row = RectF { y: r.y + BUSY_TITLE_H + i as f32 * BUSY_H, h: BUSY_H, ..r };
        let bar = RectF { x: row.x, y: row.y + 1.0, w: (row.w * a.used.cpu_ms as f32 / most as f32).max(4.0), h: row.h - 3.0 };
        p.round_rect(bar, 3.0, colour(Metric::Cpu).at(0x30));
        let st = TextStyle { size: 13.0, color: ink(), ..TextStyle::default() };
        p.name(&a.name, RectF { x: row.x + 8.0, w: row.w - 230.0, ..row }, &st);
        let right = TextStyle { align: Align::Right, ..st };
        p.text(&time(a.used.cpu_ms), RectF { x: row.right() - 216.0, w: 100.0, ..row }, &right);
        p.text(&words::size(a.used.io), RectF { x: row.right() - 108.0, w: 100.0, ..row }, &TextStyle { color: faint(0xB0), ..right });
    }
}

/// Which line is which, at the upper right of `r`.
fn legend(p: &mut Painter, r: RectF, keys: &[(Rgba, &str)]) {
    let st = TextStyle { size: 12.0, color: faint(0xC0), ..TextStyle::default() };
    let mut x = r.right();
    for (c, label) in keys.iter().rev() {
        let w = p.text_width(label, &st).ceil() + 1.0;
        x -= w;
        p.text(label, RectF { x, y: r.y, w, h: 24.0 }, &st);
        x -= 20.0;
        p.round_rect(RectF { x, y: r.y + 11.0, w: 14.0, h: 2.5 }, 1.25, *c);
        x -= 14.0;
    }
}

#[cfg(test)]
mod tests {
    use super::super::draw::tests::{made_up, picture};
    use super::super::calc::{Counted, ProcId};
    use super::super::usage::{Counts, Ledger, Look};
    use super::*;
    use crate::taskmgr::view::Page;
    use crate::ui::controls::Pointer;

    fn at(size: (f32, f32), m: Metric, range: Range) -> View {
        let mut v = made_up(size);
        v.click(Hit::Page(Page::Performance));
        v.click(Hit::Part(v.parts().into_iter().find(|p| p.kind == m).unwrap()));
        v.click(Hit::Range(range));
        v
    }

    #[test]
    fn picture_performance() {
        let mut v = at((1000.0, 700.0), Metric::Cpu, Range::Live);
        picture("performance", &v, false);
        v.click(Hit::EachCore(true));
        picture("performance-each", &v, false);
        v.click(Hit::Part(Part { kind: Metric::Disk, id: 0 }));
        v.ptr = Pointer { at: Some((620.0, 380.0)), down: false };
        picture("performance-disk-light", &v, true);
        picture("performance-narrow", &at((640.0, 480.0), Metric::Memory, Range::Live), false);
        picture("performance-memory", &at((1080.0, 740.0), Metric::Memory, Range::Live), false);
        picture("performance-network", &at((1080.0, 740.0), Metric::Network, Range::Live), false);
        let mut v = at((1080.0, 740.0), Metric::Gpu, Range::Live);
        v.click(Hit::Part(Part { kind: Metric::Gpu, id: 8 }));
        picture("performance-gpu", &v, false);
        v.size = (640.0, 480.0);
        picture("performance-gpu-narrow", &v, true);
        picture("performance-nothing-yet", &at((1000.0, 700.0), Metric::Cpu, Range::Month), false);
    }

    #[test]
    fn picture_performance_month() {
        let mut v = at((1000.0, 700.0), Metric::Cpu, Range::Month);
        let day = |d: i64| 20_800 * 86_400_000 + d * 86_400_000 + 36_000_000;
        let ledger = (0..30).filter(|d| !(11..14).contains(d)).fold(Ledger::default(), |l, d| {
            let look = |later: i64| Look { now_ms: day(d) + later, load: Load { cpu: 22.0 + 16.0 * (d as f32 * 0.8).sin(), ..Load::default() }, ..Look::default() };
            l.looked(&look(0)).looked(&look(60_000))
        });
        let run = |cpu: u64| ["Game", "Browser", "Photo editor", "Music", "Mail", "Notes"].iter().enumerate().map(|(i, n)| Counts { key: n.to_lowercase(), name: n.to_string(), procs: vec![(ProcId { pid: i as u32 + 1, create_time: 0 }, Counted { cpu_100ns: cpu * 40_000_000 / (i as u64 + 1), io_bytes: cpu << (20 - i) })] }).collect();
        let ledger = ledger.looked(&Look { now_ms: day(29) + 120_000, apps: run(5), ..Look::default() }).looked(&Look { now_ms: day(29) + 180_000, apps: run(900), ..Look::default() });
        v.past.set_ledger(ledger);
        v.click(Hit::Moment(29));
        picture("performance-moment", &v, false);
        v.click(Hit::Moment(29));
        v.ptr = Pointer { at: Some((700.0, 400.0)), down: false };
        picture("performance-month", &v, false);
    }

    #[test]
    fn long_facts_get_a_line_of_their_own() {
        let f = |wide| Fact { name: "", value: String::new(), wide };
        let all = [f(true), f(false), f(false), f(false), f(true), f(false)];
        assert_eq!(places(500.0, &all), [(0, 0), (1, 0), (1, 1), (2, 0), (3, 0), (4, 0)]);
        assert_eq!(places(300.0, &all).last(), Some(&(5, 0)), "one beside the other needs room");
        assert_eq!((lines_that_fit(500.0, &all, 1000.0), lines_that_fit(500.0, &all, 2.5 * LINE_H), lines_that_fit(500.0, &all, -5.0), lines_that_fit(500.0, &[], 99.0)), (5, 2, 0, 0));
    }

    #[test]
    fn amounts_of_one_kind_share_their_unit() {
        assert_eq!((part_of(9 << 30, 16 << 30), part_of(200 << 20, 6 << 30)), ("9.0 of 16.0 GB".into(), "200 MB of 6.0 GB".into()));
    }

    #[test]
    fn a_rate_is_read_as_one_and_a_share_as_the_other() {
        assert_eq!((value(Metric::Cpu, 41.6), value(Metric::Network, 3_145_728.0)), ("42%".into(), "3.0 MB/s".into()));
        assert_eq!(of(Metric::Disk, &Load { read: 1.0, write: 2.0, down: 9.0, ..Load::default() }), (1.0, 2.0));
    }
}
