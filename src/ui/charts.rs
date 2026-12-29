// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Graphs: a line for what goes on now, bars for hours and days, and a small
//! tip that says what is under the pointer. Words are always in the window's
//! ink; the colour only marks what they are about.

use windows::Foundation::Numerics::Vector2;

use super::controls::{faint, ink, is_light};
use super::painter::{Align, Painter, TextStyle};
use crate::config::Rgba;
use crate::layout::RectF;

const LABEL_H: f32 = 18.0;
/// The widest a bar gets, and the least room between two.
const BAR_MAX: f32 = 22.0;
const BAR_GAP: f32 = 2.0;

fn label() -> TextStyle {
    TextStyle { size: 11.0, color: faint(0x90), ..TextStyle::default() }
}

/// The words around a graph: what it shows and how far up it goes above it,
/// where it begins and ends below.
pub struct Words<'a> {
    pub what: &'a str,
    pub top: &'a str,
    pub from: &'a str,
    pub to: &'a str,
}

/// The box of a graph as Windows' Task Manager has it: a frame in the graph's
/// colour, with a faint grid. `moved` (0..1) shifts the grid to the left by a
/// part of a column, so it goes along with what is drawn. Returns where the
/// graph itself goes.
pub fn frame(p: &mut Painter, r: RectF, words: &Words, c: Rgba, moved: f32) -> RectF {
    let above = RectF { h: LABEL_H - 2.0, ..r };
    p.text(words.what, above, &label());
    p.text(words.top, above, &TextStyle { align: Align::Right, ..label() });
    let plot = RectF { y: r.y + LABEL_H, h: (r.h - 2.0 * LABEL_H).max(1.0), ..r };
    grid(p, plot, c, moved, (10, 5));
    let below = RectF { y: plot.bottom() + 2.0, h: LABEL_H - 2.0, ..r };
    p.text(words.from, below, &label());
    p.text(words.to, below, &TextStyle { align: Align::Right, ..label() });
    plot
}

/// The frame and its grid alone.
pub fn grid(p: &mut Painter, plot: RectF, c: Rgba, moved: f32, (columns, rows): (usize, usize)) {
    let faint = c.at(0x2A);
    for i in 1..rows {
        p.round_rect(RectF { y: plot.y + plot.h * i as f32 / rows as f32, h: 1.0, ..plot }, 0.0, faint);
    }
    for i in 0..=columns {
        let x = plot.x + plot.w * (i as f32 - moved) / columns as f32;
        if x > plot.x + 0.5 && x < plot.right() - 0.5 {
            p.round_rect(RectF { x, w: 1.0, ..plot }, 0.0, faint);
        }
    }
    p.round_rect_stroke(plot, 0.0, 1.0, c.at(0xB0));
}

/// A graph of parts (0..=1), oldest first; `other` is a second one, thin
/// and in ink, for what goes the other way.
pub fn line(p: &mut Painter, plot: RectF, parts: &[f32], other: Option<&[f32]>, c: Rgba) {
    p.push_clip(plot);
    p.area_chart(parts, plot, c);
    if let Some(other) = other.filter(|o| o.len() > 1) {
        let step = plot.w / (other.len() - 1) as f32;
        let pts: Vec<Vector2> = other.iter().enumerate().map(|(i, v)| Vector2 { x: plot.x + i as f32 * step, y: plot.bottom() - v * plot.h }).collect();
        p.stroke(&pts, 1.2, faint(0xB0));
    }
    p.pop_clip();
}

/// How `n` small graphs fill `r` best: columns and rows.
pub fn tiles(r: RectF, n: usize) -> (usize, usize) {
    // Each about twice as wide as high.
    let columns = ((n as f32 * r.w / (r.h * 2.0).max(1.0)).sqrt().round() as usize).clamp(1, n.max(1));
    (columns, n.div_ceil(columns))
}

/// Where the bar number `i` of `n` stands, as tall as its part.
fn bar(plot: RectF, i: usize, n: usize, part: f32) -> RectF {
    let slot = plot.w / n.max(1) as f32;
    let w = (slot * 0.7).min(BAR_MAX).min(slot - BAR_GAP).max(1.0);
    let h = plot.h * part.clamp(0.0, 1.0);
    RectF { x: plot.x + slot * i as f32 + (slot - w) / 2.0, y: plot.bottom() - h, w, h }
}

/// Bars of parts (0..=1), oldest first; None is a gap: nobody knows. `lit` is
/// the one under the pointer.
pub fn bars(p: &mut Painter, plot: RectF, parts: &[Option<f32>], c: Rgba, lit: Option<usize>) {
    p.push_clip(plot);
    for (i, part) in parts.iter().enumerate() {
        let Some(part) = part.filter(|v| *v > 0.0) else { continue };
        // A little is not nothing: two pixels at least.
        let b = bar(plot, i, parts.len(), part.max(2.0 / plot.h));
        let radius = 3.0f32.min(b.h).min(b.w / 2.0);
        let colour = if lit.is_none_or(|l| l == i) { c } else { c.at(0x90) };
        // Round at its end only: the rest is below the line and cut off.
        p.round_rect(RectF { h: b.h + radius, ..b }, radius, colour);
    }
    p.pop_clip();
}

/// Which of `n` bars the pointer is over.
pub fn bar_at(plot: RectF, at: Option<(f32, f32)>, n: usize) -> Option<usize> {
    let (x, _) = at.filter(|(x, y)| plot.contains(*x, *y))?;
    Some((((x - plot.x) / plot.w * n as f32) as usize).min(n.checked_sub(1)?))
}

/// Which of `n` points of a line is the nearest to the pointer.
pub fn point_at(plot: RectF, at: Option<(f32, f32)>, n: usize) -> Option<usize> {
    let (x, _) = at.filter(|(x, y)| plot.contains(*x, *y))?;
    Some((((x - plot.x) / plot.w * n.checked_sub(1)? as f32).round() as usize).min(n - 1))
}

/// A line through a graph at point `i` of `n`, with a dot at each part.
pub fn cross(p: &mut Painter, plot: RectF, i: usize, n: usize, dots: &[(f32, Rgba)]) -> f32 {
    let x = plot.x + plot.w * i as f32 / (n.max(2) - 1) as f32;
    p.round_rect(RectF { x: x - 0.5, w: 1.0, ..plot }, 0.0, faint(0x50));
    for (part, c) in dots {
        let y = plot.bottom() - part * plot.h;
        p.circle(x, y, 5.0, surface());
        p.circle(x, y, 3.5, *c);
    }
    x
}

/// What lies on top of the window: opaque.
pub fn surface() -> Rgba {
    if is_light() { Rgba(0xFC, 0xFC, 0xFC, 0xFF) } else { Rgba(0x2C, 0x2C, 0x2E, 0xFF) }
}

/// A sheet above the window, with a soft shadow.
pub fn sheet(p: &mut Painter, r: RectF, radius: f32) {
    for (grow, a) in [(4.0, 0x0C), (2.5, 0x12), (1.0, 0x1C)] {
        p.round_rect(RectF { x: r.x - grow, y: r.y - grow + 2.0, w: r.w + 2.0 * grow, h: r.h + 2.0 * grow }, radius + grow, Rgba(0, 0, 0, a));
    }
    p.round_rect(r, radius, surface());
    p.round_rect_stroke(r, radius, 1.0, faint(0x1C));
}

/// The tip beside `x`: what it is worth, then what it is; `when` at the end.
pub fn tip(p: &mut Painter, plot: RectF, x: f32, values: &[(Rgba, String, &str)], when: &str) {
    let strong = TextStyle { size: 13.0, weight: 600, color: ink(), ..TextStyle::default() };
    let small = TextStyle { size: 11.5, color: faint(0xB0), ..TextStyle::default() };
    let width = |p: &Painter, (_, v, l): &(Rgba, String, &str)| p.text_width(v, &strong) + if l.is_empty() { 0.0 } else { p.text_width(l, &small) + 6.0 };
    let w = values.iter().map(|v| width(p, v)).fold(p.text_width(when, &small), f32::max).ceil() + 16.0 + 24.0;
    let h = 20.0 * values.len() as f32 + 18.0 + 12.0;
    // On the side with more room, and never past the graph's ends.
    let left = if x > plot.x + plot.w / 2.0 { x - 12.0 - w } else { x + 12.0 };
    let r = RectF { x: left.max(plot.x).min((plot.right() - w).max(plot.x)), y: plot.y + 4.0, w, h };
    sheet(p, r, 6.0);
    for (i, (c, value, name)) in values.iter().enumerate() {
        let row = RectF { x: r.x + 12.0, y: r.y + 6.0 + 20.0 * i as f32, w: r.w - 24.0, h: 20.0 };
        p.round_rect(RectF { x: row.x, y: row.y + 9.0, w: 10.0, h: 2.5 }, 1.25, *c);
        let text = RectF { x: row.x + 16.0, w: row.w - 16.0, ..row };
        p.text(value, text, &strong);
        let after = p.text_width(value, &strong) + 6.0;
        p.text(name, RectF { x: text.x + after, w: (text.w - after).max(0.0), ..text }, &small);
    }
    p.text(when, RectF { x: r.x + 12.0, y: r.bottom() - 24.0, w: r.w - 24.0, h: 18.0 }, &small);
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLOT: RectF = RectF { x: 100.0, y: 0.0, w: 300.0, h: 100.0 };

    #[test]
    fn bars_never_touch_and_stand_on_the_line() {
        for n in [24, 30, 200] {
            let (a, b) = (bar(PLOT, 0, n, 0.5), bar(PLOT, 1, n, 1.0));
            assert!(b.x - a.right() >= 0.5 && a.w <= BAR_MAX, "{n}: {a:?} {b:?}");
            assert_eq!((a.bottom(), a.h, b.y), (100.0, 50.0, 0.0));
            assert!(bar(PLOT, n - 1, n, 1.0).right() <= PLOT.right());
        }
    }

    #[test]
    fn small_graphs_fill_the_room() {
        let r = RectF { x: 0.0, y: 0.0, w: 800.0, h: 300.0 };
        for n in [1, 2, 4, 8, 12, 16, 24, 32, 64] {
            let (c, rows) = tiles(r, n);
            assert!(c * rows >= n && c * (rows - 1) < n, "{n}: {c} by {rows}");
        }
        assert_eq!(tiles(r, 12), (4, 3));
    }

    #[test]
    fn the_pointer_finds_the_bar_and_the_nearest_point() {
        let at = |x| Some((x, 50.0));
        assert_eq!((bar_at(PLOT, at(100.0), 30), bar_at(PLOT, at(399.0), 30), bar_at(PLOT, at(115.0), 30)), (Some(0), Some(29), Some(1)));
        assert_eq!((bar_at(PLOT, at(99.0), 30), bar_at(PLOT, None, 30), bar_at(PLOT, at(150.0), 0)), (None, None, None));
        assert_eq!((point_at(PLOT, at(100.0), 61), point_at(PLOT, at(103.0), 61), point_at(PLOT, at(399.9), 61)), (Some(0), Some(1), Some(60)));
        assert_eq!(point_at(PLOT, at(150.0), 0), None);
    }
}
