// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The pictures of a folder one after the other, on the whole screen.

use std::path::{Path, PathBuf};

use crate::config::Rgba;
use crate::layout::RectF;
use crate::taskmgr::draw::Icons;
use crate::taskmgr::view::Hit;
use crate::ui::controls::{BLACK, Look, Pointer, WHITE};
use crate::ui::painter::{Align, Painter, TextStyle};

/// Before the path of one, where its picture is kept.
pub const SLIDE: &str = "slide:";

/// How long each stays when they go on by themselves.
pub const EACH_MS: u32 = 5000;

#[derive(Clone, PartialEq, Debug)]
pub struct Slides {
    all: Vec<PathBuf>,
    at: usize,
    /// They go on by themselves.
    pub plays: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Next,
    Back,
    First,
    Last,
    /// Goes on by itself, or no longer.
    Play,
    End,
}

impl Slides {
    /// None: there is nothing to be shown.
    pub fn new(all: Vec<PathBuf>, at: usize) -> Option<Slides> {
        (!all.is_empty()).then(|| Slides { at: at.min(all.len() - 1), all, plays: true })
    }

    /// False: that was the end of it.
    pub fn step(&mut self, step: Step) -> bool {
        let n = self.all.len();
        match step {
            Step::Next => self.at = (self.at + 1) % n,
            Step::Back => self.at = (self.at + n - 1) % n,
            Step::First => self.at = 0,
            Step::Last => self.at = n - 1,
            Step::Play => self.plays = !self.plays,
            Step::End => return false,
        }
        true
    }

    pub fn now(&self) -> &Path {
        &self.all[self.at]
    }

    /// The ones that are wanted soon: this one, and one to either side.
    pub fn wanted(&self) -> Vec<PathBuf> {
        let n = self.all.len();
        let mut soon = vec![self.at, (self.at + 1) % n, (self.at + n - 1) % n];
        soon.dedup();
        soon.into_iter().map(|i| self.all[i].clone()).collect()
    }
}

/// Fills the whole window. What can be pressed shows when the pointer comes near.
pub fn draw(s: &Slides, p: &mut Painter, icons: &Icons, size: (f32, f32), ptr: &Pointer, hits: &mut Vec<(RectF, Hit)>) {
    const BAR: f32 = 64.0;
    const NEAR: f32 = 130.0;
    let all = RectF { x: 0.0, y: 0.0, w: size.0, h: size.1 };
    p.round_rect(all, 0.0, Rgba(0, 0, 0, 0xFF));
    if let Some(picture) = icons.get_ready(&format!("{SLIDE}{}", s.now().display())) {
        p.picture(&picture, all);
    }
    // A click goes on, at the left edge back.
    hits.push((all, Hit::Slide(Step::Next)));
    hits.push((RectF { w: size.0 * 0.2, ..all }, Hit::Slide(Step::Back)));
    let bar = RectF { y: size.1 - BAR, h: BAR, ..all };
    if !ptr.at.is_some_and(|at| at.1 > size.1 - NEAR) {
        return;
    }
    p.round_rect(bar, 0.0, BLACK.at(0xA8));
    let middle = size.0 / 2.0;
    let buttons = [(middle - 78.0, '\u{E76B}', Step::Back), (middle - 22.0, if s.plays { '\u{E769}' } else { '\u{E768}' }, Step::Play), (middle + 34.0, '\u{E76C}', Step::Next), (size.0 - 60.0, '\u{E711}', Step::End)];
    // Beside the buttons nothing happens.
    hits.push((bar, Hit::Blank));
    for (x, glyph, step) in buttons {
        let b = RectF { x, y: bar.y + 10.0, w: 44.0, h: 44.0 };
        let light = match ptr.look(b) {
            Look::Idle => 0x18,
            Look::Hover => 0x38,
            Look::Pressed => 0x28,
        };
        p.round_rect(b, 22.0, WHITE.at(light));
        p.icon(glyph, b, 16.0, WHITE);
        hits.push((b, Hit::Slide(step)));
    }
    let st = TextStyle { size: 13.0, color: WHITE.at(0xE0), ..TextStyle::default() };
    let name = s.now().file_name().unwrap_or_default().to_string_lossy();
    p.name(&name, RectF { x: 24.0, w: (middle - 120.0).max(0.0), ..bar }, &st);
    p.text(&format!("{} of {}", s.at + 1, s.all.len()), RectF { x: middle + 90.0, w: (middle - 170.0).max(0.0), ..bar }, &TextStyle { align: Align::Right, ..st });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_go_round_and_the_next_ones_are_known() {
        let p = |n: &str| PathBuf::from(format!(r"C:\{n}.jpg"));
        assert_eq!(Slides::new(Vec::new(), 0), None);
        let mut s = Slides::new(vec![p("a"), p("b"), p("c")], 9).unwrap();
        assert_eq!((s.now(), s.wanted()), (p("c").as_path(), vec![p("c"), p("a"), p("b")]));
        assert!(s.step(Step::Next) && s.now() == p("a") && s.step(Step::Back) && s.now() == p("c") && s.step(Step::First) && s.now() == p("a"));
        assert!(s.plays && s.step(Step::Play) && !s.plays && !s.step(Step::End));
        assert_eq!(Slides::new(vec![p("a")], 0).unwrap().wanted(), [p("a")]);
    }
}
