// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The window's controls, in the style of PixelPerch's Settings (Windows 11's
//! own): each lights up under the pointer and dims a little while pressed.

use std::cell::Cell;

use crate::config::Rgba;
use crate::layout::RectF;
use crate::ui::motion::{self, Moved};
use crate::ui::painter::{Align, Painter, TextStyle};

pub const WHITE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);
pub const BLACK: Rgba = Rgba(0, 0, 0, 0xFF);
/// What can't be undone.
pub const DANGER: Rgba = Rgba(0xC4, 0x2B, 0x1C, 0xFF);

thread_local! {
    /// Drawing for a light window: dark words.
    static LIGHT: Cell<bool> = const { Cell::new(false) };
}

/// Chooses the colours of what is drawn from here on.
pub fn set_light(on: bool) {
    LIGHT.set(on);
}

pub fn is_light() -> bool {
    LIGHT.get()
}

/// The colour of words on the window.
pub fn ink() -> Rgba {
    if is_light() { Rgba(0x1C, 0x1C, 0x1E, 0xFF) } else { WHITE }
}

/// The ink at `a`: the higher, the more it stands out.
pub fn faint(a: u8) -> Rgba {
    if is_light() { BLACK.at(a) } else { WHITE.at(a) }
}

/// The accent as this window wears it: darker on a light one, or it fades
/// into the background.
pub fn window_accent(c: Rgba) -> Rgba {
    let darker = |c: u8| (f32::from(c) * 0.6).round() as u8;
    if is_light() { Rgba(darker(c.0), darker(c.1), darker(c.2), 0xFF) } else { c.at(0xFF) }
}

/// How a control looks: as it is, under the pointer, or pressed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Look {
    #[default]
    Idle,
    Hover,
    Pressed,
}

/// Where the mouse is, and whether its button is down.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Pointer {
    pub at: Option<(f32, f32)>,
    pub down: bool,
}

impl Pointer {
    /// How something at `r` looks with the pointer where it is.
    pub fn look(&self, r: RectF) -> Look {
        match self.at {
            Some((x, y)) if r.contains(x, y) => {
                if self.down { Look::Pressed } else { Look::Hover }
            }
            _ => Look::Idle,
        }
    }
}

pub const R_CARD: f32 = 6.0;
pub const R_CONTROL: f32 = 4.0;

/// A card: a lighter layer over the window with a fine darker edge.
pub fn card(p: &mut Painter, r: RectF) {
    let (fill, edge) = if is_light() { (WHITE.at(0xB3), BLACK.at(0x14)) } else { (WHITE.at(0x0D), BLACK.at(0x38)) };
    p.round_rect(r, R_CARD, fill);
    p.round_rect_stroke(r, R_CARD, 1.0, edge);
}

/// A thin line across.
pub fn hairline(p: &mut Painter, x: f32, y: f32, w: f32) {
    p.round_rect(RectF { x, y, w, h: 1.0 }, 0.0, faint(0x14));
}

const NAV_ICON: f32 = 16.0;
const NAV_BAR: (f32, f32) = (3.0, 16.0);

/// The short accent bar at the start of what is chosen.
pub fn chosen_bar(p: &mut Painter, r: RectF) {
    let (w, h) = NAV_BAR;
    p.round_rect(RectF { x: r.x, y: r.y + (r.h - h) / 2.0, w, h }, w / 2.0, p.theme.accent);
}

/// A menu, a panel or a window that opens: from `about`, where what opens it is.
/// `key`: another one opens anew.
pub fn pops<T>(p: &mut Painter, key: u64, about: (f32, f32), draw: impl FnOnce(&mut Painter) -> T) -> T {
    let part = p.motion().appears(key, motion::SOON);
    p.moved(Moved::opening(part, about), draw)
}

/// The mark of the line that is open in the sidebar: it glides from one to the next.
pub fn open_line(p: &mut Painter, r: RectF, look: Look) {
    let at = p.motion().glides_rect(motion::key("the open line"), r, motion::USUAL);
    p.round_rect(at, R_CONTROL, line_fill(true, look));
    chosen_bar(p, at);
}

/// The fill of a line that can be chosen.
pub fn line_fill(on: bool, look: Look) -> Rgba {
    faint(match (on, look) {
        (true, Look::Pressed) | (false, Look::Hover) => 0x0A,
        (true, _) => 0x12,
        (false, Look::Pressed) => 0x06,
        (false, Look::Idle) => 0x00,
    })
}

/// A sidebar line, as Windows' navigation draws it; without `name` where
/// there is only room for its icon.
pub fn nav_item(p: &mut Painter, r: RectF, look: Look, on: bool, glyph: char, name: Option<&str>) {
    if on {
        open_line(p, r, look);
    } else {
        p.round_rect(r, R_CONTROL, line_fill(false, look));
    }
    let colour = if on { p.theme.accent } else { faint(0xC8) };
    p.icon(glyph, RectF { x: r.x + 12.0, w: NAV_ICON, ..r }, NAV_ICON, colour);
    if let Some(name) = name {
        let st = TextStyle { size: 14.0, weight: if on { 600 } else { 400 }, color: ink(), ..TextStyle::default() };
        p.text_fit(name, RectF { x: r.x + 42.0, w: r.w - 48.0, ..r }, &st);
    }
}

pub const BUTTON_H: f32 = 32.0;
/// Room on each side of a button's words.
const BUTTON_ROOM: f32 = 16.0;

/// A button with its right edge at `right`; `danger` for what can't be
/// undone. Returns where it is.
pub fn button(p: &mut Painter, ptr: &Pointer, right: f32, cy: f32, label: &str, danger: bool) -> RectF {
    let st = TextStyle { size: 13.0, weight: if danger { 600 } else { 400 }, color: if danger { WHITE } else { ink() }, align: Align::Center };
    let w = p.text_width(label, &st).ceil() + 2.0 * BUTTON_ROOM;
    let r = RectF { x: right - w, y: cy - BUTTON_H / 2.0, w, h: BUTTON_H };
    let look = ptr.look(r);
    if danger {
        p.round_rect(r, R_CONTROL, DANGER);
        let over = match look {
            Look::Idle => WHITE.at(0x00),
            Look::Hover => WHITE.at(0x18),
            Look::Pressed => BLACK.at(0x28),
        };
        p.round_rect(r, R_CONTROL, over);
    } else {
        p.round_rect(r, R_CONTROL, faint([0x0F, 0x17, 0x08][look as usize]));
        p.round_rect_stroke(r, R_CONTROL, 1.0, faint(0x14));
    }
    p.text(label, r, &st);
    r
}

/// The box that says whether something is chosen.
pub fn tick(p: &mut Painter, r: RectF, on: bool, look: Look) {
    const GLYPH: char = '\u{E73E}';
    if on {
        p.round_rect(r, 3.0, p.theme.accent);
        p.icon(GLYPH, r, 11.0, if is_light() { WHITE } else { BLACK });
    } else {
        p.round_rect(r, 3.0, faint(if look == Look::Idle { 0x08 } else { 0x20 }));
        p.round_rect_stroke(r, 3.0, 1.0, faint(0x80));
    }
}

/// A switch as Windows' Settings draws it, with its word before it; its right
/// edge is at `right`. Returns where its left edge is.
pub fn switch(p: &mut Painter, right: f32, cy: f32, on: bool) -> f32 {
    const SIZE: (f32, f32) = (40.0, 20.0);
    const KNOB: f32 = 12.0;
    let r = RectF { x: right - SIZE.0, y: cy - SIZE.1 / 2.0, w: SIZE.0, h: SIZE.1 };
    let (off_x, on_x) = (r.x + 4.0, r.right() - KNOB - 4.0);
    // The knob slides over, and the colour comes with it.
    let x = p.motion().glides(motion::key(("switch", right.to_bits(), cy.to_bits())), if on { on_x } else { off_x }, motion::USUAL);
    let part = ((x - off_x) / (on_x - off_x)).clamp(0.0, 1.0);
    let knob = RectF { x, y: cy - KNOB / 2.0, w: KNOB, h: KNOB };
    if part < 1.0 {
        p.round_rect(r, SIZE.1 / 2.0, faint(0x0B));
        p.round_rect_stroke(r, SIZE.1 / 2.0, 1.0, faint(0x90));
    }
    if part > 0.0 {
        p.round_rect(r, SIZE.1 / 2.0, p.theme.accent.at((part * 255.0).round() as u8));
    }
    p.round_rect(knob, KNOB / 2.0, if part < 0.5 { faint(0xC0) } else if is_light() { WHITE } else { BLACK });
    let (said, st) = (if on { "On" } else { "Off" }, TextStyle { size: 13.0, color: ink(), align: Align::Right, ..TextStyle::default() });
    let w = (p.text_width(said, &st).ceil() + 2.0).max(34.0);
    let word = RectF { x: r.x - 10.0 - w, w, ..r };
    p.text(said, word, &st);
    word.x
}

const SEGMENTS_PAD: f32 = 3.0;

/// How wide a choice between these is.
pub fn segments_w(p: &Painter, labels: &[&str]) -> f32 {
    let st = TextStyle { size: 12.5, weight: 600, ..TextStyle::default() };
    labels.iter().map(|l| p.text_width(l, &st).ceil() + 24.0).sum::<f32>() + 2.0 * SEGMENTS_PAD
}

/// A choice between a few, with its right edge at `right` and `chosen`
/// raised; returns where each one is.
pub fn segments(p: &mut Painter, ptr: &Pointer, right: f32, cy: f32, labels: &[&str], chosen: usize) -> Vec<RectF> {
    const PAD: f32 = SEGMENTS_PAD;
    let style = |on: bool| TextStyle { size: 12.5, weight: if on { 600 } else { 400 }, color: if on { ink() } else { faint(0xC8) }, align: Align::Center };
    // Measured in bold, so none changes its size when chosen.
    let widths: Vec<f32> = labels.iter().map(|l| p.text_width(l, &style(true)).ceil() + 24.0).collect();
    let w = widths.iter().sum::<f32>() + 2.0 * PAD;
    let all = RectF { x: right - w, y: cy - BUTTON_H / 2.0, w, h: BUTTON_H };
    p.round_rect(all, R_CONTROL, faint(0x0B));
    p.round_rect_stroke(all, R_CONTROL, 1.0, faint(0x12));
    let mut x = all.x + PAD;
    let mut out = Vec::with_capacity(labels.len());
    // Under the words, which stand still.
    let from = all.x + PAD + widths.iter().take(chosen).sum::<f32>();
    let key = motion::key(("segments", all.right().to_bits(), all.y.to_bits(), labels.len()));
    let on = RectF { x: p.motion().glides(key, from, motion::USUAL), y: all.y + PAD, w: p.motion().glides(key ^ 1, widths.get(chosen).copied().unwrap_or(0.0), motion::USUAL), h: all.h - 2.0 * PAD };
    if chosen < labels.len() {
        p.round_rect(on, R_CONTROL - 1.0, line_fill(true, Look::Idle));
        p.round_rect(RectF { x: on.x + (on.w - 16.0) / 2.0, y: on.bottom() - 3.0, w: 16.0, h: 2.5 }, 1.25, p.theme.accent);
    }
    for (i, (label, w)) in labels.iter().zip(widths).enumerate() {
        let r = RectF { x, y: all.y + PAD, w, h: all.h - 2.0 * PAD };
        let on = i == chosen;
        p.round_rect(r, R_CONTROL - 1.0, if on { faint(0) } else { line_fill(false, ptr.look(r)) });
        p.text(label, RectF { y: r.y - 1.0, ..r }, &style(on));
        out.push(r);
        x += w;
    }
    out
}

/// The scroll bar of a list: where the list is, and how high all of it is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bar {
    pub area: RectF,
    pub all: f32,
}

impl Bar {
    /// Where its thumb begins and how high it is.
    pub fn thumb(&self, scroll: f32) -> (f32, f32) {
        const LEAST: f32 = 32.0;
        let h = (self.area.h * self.area.h / self.all).max(LEAST).min(self.area.h);
        (self.area.y + (self.area.h - h) * (scroll / (self.all - self.area.h)).clamp(0.0, 1.0), h)
    }

    /// How far the list is scrolled when the thumb begins at `y`.
    pub fn scroll_at(&self, y: f32) -> f32 {
        let room = (self.area.h - self.thumb(0.0).1).max(1.0);
        ((y - self.area.y) / room).clamp(0.0, 1.0) * (self.all - self.area.h)
    }

    /// Where it can be taken hold of: wider than what is seen of it.
    fn track(&self) -> RectF {
        RectF { x: self.area.right() + 2.0, w: 14.0, ..self.area }
    }
}

/// Draws a list's scroll bar at its right. None where all of it fits.
pub fn scrollbar(p: &mut Painter, ptr: &Pointer, area: RectF, scroll: f32, all: f32) -> Option<(RectF, Bar)> {
    if all <= area.h + 0.5 {
        return None;
    }
    let bar = Bar { area, all };
    let (track, (y, h)) = (bar.track(), bar.thumb(scroll));
    let near = ptr.look(track) != Look::Idle;
    let w = if near { 7.0 } else { 3.0 };
    p.round_rect(RectF { x: track.x + 6.0 + (4.0 - w) / 2.0, y, w, h }, w / 2.0, faint(if near { 0x90 } else { 0x50 }));
    Some((track, bar))
}

/// A page's title, large as Windows' Settings has it, with its line below.
pub fn title(p: &mut Painter, r: RectF, title: &str, below: &str) {
    p.text_fit(title, RectF { y: r.y + 18.0, h: 38.0, ..r }, &TextStyle { size: 28.0, weight: 600, color: ink(), ..TextStyle::default() });
    p.text_fit(below, RectF { y: r.y + 56.0, h: 20.0, ..r }, &TextStyle { size: 13.0, color: faint(0xA8), ..TextStyle::default() });
}

#[cfg(test)]
mod bar_tests {
    use super::*;

    #[test]
    fn the_thumb_goes_with_the_list_and_the_list_with_the_thumb() {
        let bar = Bar { area: RectF { x: 0.0, y: 100.0, w: 50.0, h: 200.0 }, all: 1000.0 };
        assert_eq!((bar.thumb(0.0), bar.thumb(800.0)), ((100.0, 40.0), (260.0, 40.0)));
        for scroll in [0.0, 123.0, 800.0] {
            assert!((bar.scroll_at(bar.thumb(scroll).0) - scroll).abs() < 0.01);
        }
        assert_eq!((bar.scroll_at(-50.0), bar.scroll_at(5000.0)), (0.0, 800.0), "never past the ends");
        let huge = Bar { all: 3_000_000.0, ..bar };
        assert!(huge.thumb(0.0).1 >= 32.0 && (huge.scroll_at(huge.thumb(1_000_000.0).0) - 1_000_000.0).abs() < 200.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_control_answers_to_the_pointer_over_it() {
        let r = RectF { x: 10.0, y: 10.0, w: 40.0, h: 20.0 };
        let at = |x, y, down| Pointer { at: Some((x, y)), down }.look(r);
        assert_eq!((at(20.0, 20.0, false), at(20.0, 20.0, true), at(60.0, 20.0, false)), (Look::Hover, Look::Pressed, Look::Idle));
        assert_eq!(Pointer::default().look(r), Look::Idle);
    }

    #[test]
    fn the_accent_gets_darker_on_a_light_window() {
        let c = Rgba(200, 100, 50, 255);
        assert_eq!(window_accent(c), c);
        set_light(true);
        assert_eq!(window_accent(c), Rgba(120, 60, 30, 255));
        set_light(false);
    }
}
