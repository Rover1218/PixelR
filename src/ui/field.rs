// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! A box to type one line into. The caret stays at the end.

use super::controls::{faint, ink};
use super::painter::{Painter, TextStyle};
use crate::layout::RectF;

/// The most characters it usually takes.
const MOST: usize = 64;
const CARET_H: f32 = 16.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub text: String,
    /// All of it is chosen (Ctrl+A): what comes next takes its place.
    pub chosen: bool,
    most: usize,
}

impl Default for Field {
    fn default() -> Field {
        Field::with_room(MOST)
    }
}

impl Field {
    /// For longer texts than usual.
    pub fn with_room(most: usize) -> Field {
        Field { text: String::new(), chosen: false, most }
    }

    /// With `text` in it already, all of it chosen.
    pub fn holding(text: &str, most: usize) -> Field {
        Field { text: text.into(), chosen: !text.is_empty(), most }
    }

    /// The same with a dot for every letter.
    pub fn hidden(&self) -> Field {
        Field { text: "•".repeat(self.text.chars().count()), ..self.clone() }
    }

    /// What is typed or pasted: one line, as much as there is room for.
    pub fn insert(&mut self, text: &str) {
        let before = if self.chosen { "" } else { self.text.as_str() };
        let room = self.most.saturating_sub(before.chars().count());
        let line = text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(room);
        self.text = before.chars().chain(line).collect();
        self.chosen = false;
    }

    /// Backspace; with Ctrl the whole last word.
    pub fn delete(&mut self, word: bool) {
        let kept = if self.chosen {
            0
        } else if word {
            // The spaces after it go too.
            self.text.trim_end().rfind(char::is_whitespace).map_or(0, |i| i + self.text[i..].chars().next().map_or(0, char::len_utf8))
        } else {
            self.text.char_indices().next_back().map_or(0, |(i, _)| i)
        };
        self.text.truncate(kept);
        self.chosen = false;
    }

    /// Another text in its place.
    pub fn set(&mut self, text: &str) {
        self.chosen = false;
        self.text = text.chars().take(self.most).collect();
    }

    pub fn choose_all(&mut self) {
        self.chosen = !self.text.is_empty();
    }

    pub fn clear(&mut self) {
        *self = Field::with_room(self.most);
    }

    /// The text in `r`, or `hint` while there is none; `focused` with a caret.
    pub fn draw(&self, p: &mut Painter, r: RectF, hint: &str, focused: bool) {
        let empty = self.text.is_empty();
        let st = TextStyle { size: 13.0, color: if empty { faint(0x8C) } else { ink() }, ..TextStyle::default() };
        if empty && !focused {
            return p.text(hint, r, &st);
        }
        let w = p.name_width(&self.text, &st).ceil();
        // Too long: its end shows, where the typing is.
        let over = (w + 3.0 - r.w).max(0.0);
        p.push_clip(r);
        if self.chosen {
            let mark = p.theme.accent.at(0x60);
            p.round_rect(RectF { x: r.x - over - 1.0, y: r.y + (r.h - CARET_H) / 2.0 - 1.0, w: w + 2.0, h: CARET_H + 2.0 }, 2.0, mark);
        }
        p.name(&self.text, RectF { x: r.x - over, w: w + 2.0, ..r }, &st);
        if focused {
            p.round_rect(RectF { x: r.x - over + w + 1.0, y: r.y + (r.h - CARET_H) / 2.0, w: 1.5, h: CARET_H }, 0.75, p.theme.accent);
        }
        p.pop_clip();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(text: &str) -> Field {
        Field { text: text.into(), ..Field::default() }
    }

    #[test]
    fn what_is_pasted_becomes_one_line_and_fits() {
        let mut f = with("a ");
        f.insert("b\r\nc\t");
        assert_eq!(f.text, "a b  c ");
        f.insert(&"x".repeat(500));
        assert_eq!(f.text.chars().count(), MOST);
    }

    #[test]
    fn a_long_password_is_taken_whole() {
        let mut f = Field::with_room(1024);
        f.insert(&"x".repeat(300));
        assert_eq!(f.text.len(), 300);
    }

    #[test]
    fn deleting_takes_a_letter_or_a_word() {
        let mut f = with("google été  ");
        f.delete(true);
        assert_eq!(f.text, "google ");
        f.delete(false);
        f.delete(false);
        assert_eq!(f.text, "googl");
        f.delete(true);
        f.delete(true);
        assert_eq!(f.text, "");
    }

    #[test]
    fn what_is_chosen_makes_room_for_what_comes() {
        let mut f = with("chrome");
        f.choose_all();
        f.insert("x");
        assert_eq!(f, with("x"));
        f.choose_all();
        f.delete(false);
        assert_eq!(f, with(""));
        f.choose_all();
        assert!(!f.chosen, "nothing to choose");
    }
}
