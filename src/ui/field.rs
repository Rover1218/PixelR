// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! A box to type one line into: with a caret that goes where the keys or the mouse
//! put it, and a part that is chosen. Where the letters stand is known only once
//! it was drawn (`Drawn`), so the mouse asks that.

use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

use super::controls::{faint, ink};
use super::painter::{Painter, TextStyle};
use crate::layout::RectF;

/// The most characters it usually takes.
const MOST: usize = 64;
const CARET_H: f32 = 16.0;
/// So much is seen beside the caret where the text goes on.
const AROUND: f32 = 24.0;

/// Where a key takes the caret.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Go {
    Left,
    Right,
    WordLeft,
    WordRight,
    Start,
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub text: String,
    /// The caret, and where what is chosen begins or ends: in bytes of the text.
    at: usize,
    from: usize,
    /// The caret was put somewhere: keys like Delete are about the text then, and
    /// not about what is in a list below.
    entered: bool,
    /// Nobody is to see where its words end: it is one.
    is_secret: bool,
    most: usize,
}

impl Default for Field {
    fn default() -> Field {
        Field::with_room(MOST)
    }
}

/// What belongs together for Ctrl and the arrows: words, signs, or spaces.
fn kind(c: char) -> u8 {
    match c {
        c if c.is_whitespace() => 0,
        // Also the signs that are written onto a letter.
        c if c.is_alphanumeric() || c == '_' || !c.is_ascii() => 1,
        _ => 2,
    }
}

impl Field {
    /// For longer texts than usual.
    pub fn with_room(most: usize) -> Field {
        Field { text: String::new(), at: 0, from: 0, entered: false, is_secret: false, most }
    }

    /// With `text` in it already, all of it chosen.
    pub fn holding(text: &str, most: usize) -> Field {
        Field { text: text.into(), at: text.len(), ..Field::with_room(most) }
    }

    /// A file's name, chosen up to its ending: that mostly stays as it is.
    pub fn holding_name(text: &str, most: usize) -> Field {
        let all = Field::holding(text, most);
        match text.rfind('.') {
            Some(dot) if dot > 0 => Field { at: dot, ..all },
            _ => all,
        }
    }

    /// The same with a dot for every letter.
    pub fn hidden(&self) -> Field {
        const DOT: &str = "•";
        let dots = |to: usize| self.text[..to].chars().count() * DOT.len();
        Field { text: DOT.repeat(self.text.chars().count()), at: dots(self.within(self.at)), from: dots(self.within(self.from)), ..self.clone() }
    }

    /// What is in it is a password, or not.
    pub fn keep_secret(&mut self, on: bool) {
        self.is_secret = on;
    }

    /// The text may have been changed from outside: never in the middle of a letter.
    fn within(&self, to: usize) -> usize {
        self.text.floor_char_boundary(to.min(self.text.len()))
    }

    /// Where what is chosen begins and ends; both the caret when nothing is.
    fn ends(&self) -> (usize, usize) {
        let (a, b) = (self.within(self.at), self.within(self.from));
        (a.min(b), a.max(b))
    }

    /// The part that is chosen.
    pub fn chosen(&self) -> &str {
        let (a, b) = self.ends();
        &self.text[a..b]
    }

    /// Delete would be about what is in the list, as nobody has gone into the text.
    pub fn is_only_typed(&self) -> bool {
        !self.entered && self.chosen().is_empty() && self.within(self.at) == self.text.len()
    }

    /// `new` in the place of what is between `a` and `b`, with the caret after it.
    fn put_in(&mut self, a: usize, b: usize, new: &str) {
        self.text.replace_range(a..b, new);
        self.at = a + new.len();
        self.from = self.at;
    }

    /// What is typed or pasted: one line, as much as there is room for.
    pub fn insert(&mut self, text: &str) {
        let (a, b) = self.ends();
        let room = self.most.saturating_sub(self.text.chars().count() - self.text[a..b].chars().count());
        let line: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(room).collect();
        self.put_in(a, b, &line);
    }

    /// Backspace: what is chosen, or the letter before; with Ctrl the word before.
    pub fn delete(&mut self, word: bool) {
        let (a, b) = self.ends();
        let from = if a < b {
            a
        } else if word {
            self.leads(Go::WordLeft)
        } else {
            // One sign only: what was put onto a letter can be taken off it again.
            self.text[..a].char_indices().next_back().map_or(0, |(i, _)| i)
        };
        self.put_in(from, b, "");
    }

    /// Delete: what is chosen, or the letter after; with Ctrl the word after.
    pub fn erase(&mut self, word: bool) {
        let (a, b) = self.ends();
        let to = if a < b { b } else { self.leads(if word { Go::WordRight } else { Go::Right }) };
        self.put_in(a, to, "");
        self.entered = true;
    }

    /// Where that would lead from the caret.
    fn leads(&self, to: Go) -> usize {
        let (at, len) = (self.within(self.at), self.text.len());
        let step = |on: bool| {
            let mut c = GraphemeCursor::new(at, len, true);
            let to = if on { c.next_boundary(&self.text, 0) } else { c.prev_boundary(&self.text, 0) };
            to.ok().flatten().unwrap_or(if on { len } else { 0 })
        };
        match to {
            Go::Left => step(false),
            Go::Right => step(true),
            Go::Start => 0,
            Go::End => len,
            Go::WordLeft if self.is_secret => 0,
            Go::WordRight if self.is_secret => len,
            Go::WordLeft => {
                let before = self.text[..at].trim_end();
                let Some(last) = before.chars().next_back().map(kind) else { return 0 };
                before.trim_end_matches(|c| kind(c) == last).len()
            }
            Go::WordRight => {
                let after = &self.text[at..];
                let Some(first) = after.chars().next().map(kind) else { return len };
                len - after.trim_start_matches(|c| kind(c) == first).trim_start().len()
            }
        }
    }

    /// Moves the caret. `chooses`, with Shift: what it goes over is chosen.
    pub fn go(&mut self, to: Go, chooses: bool) {
        let (a, b) = self.ends();
        self.entered = true;
        self.at = match to {
            // Out of what is chosen it goes to its end, and no further.
            Go::Left if !chooses && a < b => a,
            Go::Right if !chooses && a < b => b,
            to => self.leads(to),
        };
        if !chooses {
            self.from = self.at;
        }
    }

    /// The byte where the letter with this number begins.
    fn byte_of(&self, letter: usize) -> usize {
        self.text.char_indices().nth(letter).map_or(self.text.len(), |(i, _)| i)
    }

    /// Puts the caret before the letter with this number, as the mouse does.
    pub fn point(&mut self, letter: usize, chooses: bool) {
        self.at = self.byte_of(letter);
        self.entered = true;
        if !chooses {
            self.from = self.at;
        }
    }

    /// Whether the letter with this number is among what is chosen.
    pub fn is_chosen_at(&self, letter: usize) -> bool {
        let ((a, b), at) = (self.ends(), self.byte_of(letter));
        a < b && (a..=b).contains(&at)
    }

    /// Chooses the word at this letter, as a double click does.
    pub fn choose_word(&mut self, letter: usize) {
        if self.is_secret {
            return self.choose_all();
        }
        let at = self.byte_of(letter);
        let (before, after) = self.text.split_at(at);
        // At the end of a word that one is meant.
        let Some(of) = after.chars().next().map(kind).filter(|k| *k > 0).or(before.chars().next_back().map(kind)) else { return };
        self.from = before.trim_end_matches(|c| kind(c) == of).len();
        self.at = self.text.len() - after.trim_start_matches(|c| kind(c) == of).len();
        self.entered = true;
    }

    /// Another text in its place.
    pub fn set(&mut self, text: &str) {
        let text: String = text.chars().take(self.most).collect();
        *self = Field { at: text.len(), from: text.len(), text, ..Field::with_room(self.most) };
    }

    pub fn choose_all(&mut self) {
        (self.from, self.at) = (0, self.text.len());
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
        let letters: Vec<usize> = self.text.grapheme_indices(true).map(|(i, _)| i).chain([self.text.len()]).collect();
        let drawn = Drawn::new(p, r, &self.text, &letters, &st);
        let x_of = |byte: usize| drawn.x_of(self.text[..byte].chars().count());
        let ((a, b), caret) = (self.ends(), x_of(self.within(self.at)));
        // It stays where it was, as long as the caret is seen.
        let most = (w + 3.0 - r.w).max(0.0);
        let was = p.boxes().over(r);
        let over = if caret < was { caret - AROUND } else if caret + 3.0 > was + r.w { caret + 3.0 - r.w } else { was }.clamp(0.0, most);
        p.push_clip(r);
        if a < b && focused {
            let (from, to) = (x_of(a).min(x_of(b)), x_of(a).max(x_of(b)));
            let mark = p.theme.accent.at(0x60);
            p.round_rect(RectF { x: r.x - over + from - 1.0, y: r.y + (r.h - CARET_H) / 2.0 - 1.0, w: to - from + 2.0, h: CARET_H + 2.0 }, 2.0, mark);
        }
        p.name(&self.text, RectF { x: r.x - over, w: w + 2.0, ..r }, &st);
        if focused {
            p.round_rect(RectF { x: r.x - over + caret + if a < b { 0.0 } else { 0.5 }, y: r.y + (r.h - CARET_H) / 2.0, w: 1.5, h: CARET_H }, 0.75, p.theme.accent);
        }
        p.pop_clip();
        p.boxes().keep(Drawn { over, ..drawn });
    }
}

/// A box as it was drawn: what the mouse points at in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub room: RectF,
    /// So much of its text is out of sight at the left.
    over: f32,
    /// Where the caret can be: the number of the letter after it, and how far right.
    stops: Vec<(usize, f32)>,
}

impl Drawn {
    fn new(p: &Painter, room: RectF, text: &str, bytes: &[usize], st: &TextStyle) -> Drawn {
        let mut letters = 0;
        let mut last = 0;
        let stops = bytes.iter().zip(p.name_stops(text, bytes, st)).map(|(b, x)| {
            letters += text[last..*b].chars().count();
            last = *b;
            (letters, x)
        });
        Drawn { room, over: 0.0, stops: stops.collect() }
    }

    /// Where the letter with this number begins. One in the middle of what stands
    /// together is as far as what it belongs to.
    fn x_of(&self, letter: usize) -> f32 {
        self.stops.iter().rev().find(|s| s.0 <= letter).map_or(0.0, |s| s.1)
    }

    /// The number of the letter the caret goes before, for a click at `x`.
    pub fn letter_at(&self, x: f32) -> usize {
        let x = x - self.room.x + self.over;
        self.stops.iter().min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs())).map_or(0, |s| s.0)
    }
}

/// The boxes of the picture that is drawn now, and of the one before.
#[derive(Default)]
pub struct Boxes {
    now: std::cell::RefCell<Vec<Drawn>>,
    before: std::cell::RefCell<Vec<Drawn>>,
}

impl Boxes {
    /// Another picture begins.
    pub fn begin(&self) {
        self.before.replace(self.now.take());
    }

    fn over(&self, room: RectF) -> f32 {
        self.before.borrow().iter().rev().find(|d| d.room == room).map_or(0.0, |d| d.over)
    }

    fn keep(&self, drawn: Drawn) {
        self.now.borrow_mut().push(drawn);
    }

    /// The box that was drawn in this part of the window.
    pub fn in_part(&self, part: RectF) -> Option<Drawn> {
        let inside = |r: &RectF| r.x >= part.x && r.right() <= part.right() && r.y >= part.y - 0.5 && r.bottom() <= part.bottom() + 0.5;
        self.now.borrow().iter().rev().find(|d| inside(&d.room)).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(text: &str) -> Field {
        let mut f = Field::default();
        f.insert(text);
        f
    }

    /// The text with `|` where the caret is, and `[` where what is chosen begins or ends.
    fn seen(f: &Field) -> String {
        let (a, b) = (f.within(f.at), f.within(f.from));
        let mut s = f.text.clone();
        if a == b {
            s.insert(a, '|');
        } else {
            s.insert(a.max(b), if a > b { '|' } else { '[' });
            s.insert(a.min(b), if a > b { '[' } else { '|' });
        }
        s
    }

    fn after(f: &Field, keys: &[(Go, bool)]) -> String {
        let mut f = f.clone();
        keys.iter().for_each(|k| f.go(k.0, k.1));
        seen(&f)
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
        assert_eq!(seen(&f), "x|");
        f.choose_all();
        f.delete(false);
        assert_eq!(seen(&f), "|");
        f.choose_all();
        assert_eq!(f.chosen(), "", "nothing to choose");
    }

    #[test]
    fn a_letter_goes_in_where_the_caret_is() {
        let mut f = with("hoday.txt");
        (0..7).for_each(|_| f.go(Go::Left, false));
        f.insert("li");
        assert_eq!(seen(&f), "holi|day.txt");
        f.delete(false);
        f.erase(false);
        assert_eq!(seen(&f), "hol|ay.txt");
        f.erase(true);
        assert_eq!(seen(&f), "hol|.txt");
        // There is no more room, wherever the caret is.
        let mut f = Field::holding("abc", 3);
        f.go(Go::Start, false);
        f.insert("x");
        assert_eq!(f.text, "abc");
    }

    #[test]
    fn the_caret_goes_by_letters_words_and_to_the_ends() {
        let f = with(r"D:\Old films\a b.txt");
        assert_eq!(after(&f, &[(Go::WordLeft, false)]), r"D:\Old films\a b.|txt");
        assert_eq!(after(&f, &[(Go::WordLeft, false); 4]), r"D:\Old films\|a b.txt");
        assert_eq!(after(&f, &[(Go::Start, false), (Go::WordRight, false), (Go::WordRight, false), (Go::WordRight, false)]), r"D:\Old |films\a b.txt");
        assert_eq!(after(&f, &[(Go::Start, false), (Go::Left, false), (Go::Right, false)]), r"D|:\Old films\a b.txt");
        assert_eq!(after(&f, &[(Go::End, false), (Go::Right, false)]), r"D:\Old films\a b.txt|");
        // What is seen as one letter is gone over as one: ছ with its sign, and a family.
        let f = with("ছবি👨‍👩‍👧x");
        assert_eq!(after(&f, &[(Go::Left, false), (Go::Left, false)]), "ছবি|👨‍👩‍👧x");
        assert_eq!(after(&f, &[(Go::Start, false), (Go::Right, false), (Go::Right, false)]), "ছবি|👨‍👩‍👧x");
    }

    #[test]
    fn with_shift_it_chooses_and_without_it_lets_go() {
        let f = with("one two");
        assert_eq!(after(&f, &[(Go::WordLeft, true)]), "one |two[");
        assert_eq!(after(&f, &[(Go::WordLeft, true), (Go::Left, false)]), "one |two", "to its end, and no further");
        assert_eq!(after(&f, &[(Go::WordLeft, true), (Go::Right, false)]), "one two|");
        assert_eq!(after(&f, &[(Go::Start, false), (Go::End, true)]), "[one two|");
        let mut f = f.clone();
        f.go(Go::WordLeft, true);
        assert_eq!(f.chosen(), "two");
        f.insert("2");
        assert_eq!(seen(&f), "one 2|");
    }

    #[test]
    fn a_file_is_renamed_without_its_ending() {
        for (name, is) in [("a.b.txt", "[a.b|.txt"), ("Makefile", "[Makefile|"), (".gitignore", "[.gitignore|")] {
            assert_eq!(seen(&Field::holding_name(name, 99)), is);
        }
    }

    #[test]
    fn the_mouse_puts_the_caret_and_chooses() {
        let mut f = with("Mein Bild.jpg");
        f.point(2, false);
        assert_eq!(seen(&f), "Me|in Bild.jpg");
        f.point(6, true);
        assert_eq!((seen(&f).as_str(), f.is_chosen_at(4), f.is_chosen_at(9)), ("Me[in B|ild.jpg", true, false));
        for (at, is) in [(6, "Mein [Bild|.jpg"), (9, "Mein Bild[.|jpg"), (4, "[Mein| Bild.jpg"), (99, "Mein Bild.[jpg|")] {
            f.choose_word(at);
            assert_eq!(seen(&f), is);
        }
        let mut none = Field::default();
        none.choose_word(0);
        none.point(5, true);
        assert_eq!(seen(&none), "|");
    }

    #[test]
    fn a_password_doesnt_show_where_its_words_end() {
        let mut f = with("my dog 7");
        f.keep_secret(true);
        f.go(Go::WordLeft, false);
        assert_eq!(seen(&f), "|my dog 7");
        f.go(Go::WordRight, false);
        assert_eq!(seen(&f), "my dog 7|");
        f.choose_word(1);
        assert_eq!(seen(&f), "[my dog 7|");
        f.go(Go::End, false);
        f.delete(true);
        assert_eq!(seen(&f), "|");
    }

    #[test]
    fn a_password_has_its_caret_at_the_same_letter() {
        let mut f = with("gäß1");
        f.point(1, false);
        f.point(3, true);
        assert_eq!(seen(&f.hidden()), "•[••|•");
    }

    #[test]
    fn a_text_that_was_changed_from_outside_is_no_trouble() {
        let mut f = with("längere");
        f.text = "ä".into();
        f.go(Go::Left, false);
        f.insert("b");
        assert_eq!(f.text, "bä");
    }

    #[test]
    fn whoever_only_typed_hasnt_gone_into_the_text() {
        let mut f = with("chrome");
        assert!(f.is_only_typed());
        f.go(Go::End, false);
        assert!(!f.is_only_typed(), "Delete isn't about the list any more");
        f.clear();
        assert!(f.is_only_typed());
    }

    #[test]
    fn a_click_finds_the_nearest_gap_also_when_the_beginning_is_out_of_sight() {
        let d = Drawn { room: RectF { x: 100.0, y: 0.0, w: 50.0, h: 20.0 }, over: 0.0, stops: vec![(0, 0.0), (1, 10.0), (3, 20.0), (4, 30.0)] };
        assert_eq!([90.0, 104.0, 106.0, 121.0, 400.0].map(|x| d.letter_at(x)), [0, 0, 1, 3, 4]);
        assert_eq!(Drawn { over: 20.0, ..d.clone() }.letter_at(101.0), 3);
        assert_eq!((d.x_of(2), d.x_of(4)), (10.0, 30.0));
    }
}
