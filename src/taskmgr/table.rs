// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! A table that several pages share (pure): rows of texts that can be sorted
//! by any column, searched, and gone through with the keyboard.

use super::view::Key;

/// How tall a row is.
pub const ROW_H: f32 = 34.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Col {
    pub title: &'static str,
    /// 0: takes what the others leave.
    pub w: f32,
    pub right: bool,
}

/// A text, and what it is sorted by when that is a number.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Cell {
    pub text: String,
    pub number: Option<f64>,
}

impl Cell {
    pub fn text(t: impl Into<String>) -> Cell {
        Cell { text: t.into(), number: None }
    }

    pub fn number(t: impl Into<String>, n: f64) -> Cell {
        Cell { text: t.into(), number: Some(n) }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Row<A> {
    /// Tells it from the others, also after they are read again.
    pub key: String,
    /// The program whose icon it wears.
    pub icon: Option<String>,
    pub cells: Vec<Cell>,
    /// More about it, for the bar at the bottom.
    pub about: String,
    /// What can be done with it: the words, what to do, and whether it can't
    /// be undone.
    pub acts: Vec<(&'static str, A, bool)>,
}

/// What is searched for, word by word.
fn words_of(typed: &str) -> Vec<String> {
    typed.split_whitespace().map(str::to_lowercase).collect()
}

impl<A> Row<A> {
    /// Whether every word is somewhere in it.
    fn has(&self, words: &[String]) -> bool {
        words.iter().all(|w| self.cells.iter().any(|c| c.text.to_lowercase().contains(w)) || self.about.to_lowercase().contains(w))
    }
}

#[derive(Clone, Debug)]
pub struct Table<A> {
    pub cols: &'static [Col],
    pub rows: Vec<Row<A>>,
    /// Being read for the first time.
    pub reading: bool,
    pub by: usize,
    pub down: bool,
    pub picked: Option<String>,
    /// Chosen beside it, with Ctrl or Shift.
    pub also: Vec<String>,
    pub scroll: f32,
}

impl<A: Clone> Table<A> {
    pub fn new(cols: &'static [Col], by: usize) -> Table<A> {
        Table { cols, rows: Vec::new(), reading: true, by, down: false, picked: None, also: Vec::new(), scroll: 0.0 }
    }

    pub fn set(&mut self, rows: Vec<Row<A>>) {
        self.reading = false;
        self.rows = rows;
        let there = |k: &String| self.rows.iter().any(|r| r.key == *k);
        self.also.retain(there);
        if self.picked.as_ref().is_some_and(|k| !there(k)) {
            self.picked = self.also.pop();
        }
    }

    /// The rows that have every typed word somewhere, in order.
    pub fn shown(&self, typed: &str) -> Vec<&Row<A>> {
        let words = words_of(typed);
        let mut rows: Vec<&Row<A>> = self.rows.iter().filter(|r| r.has(&words)).collect();
        let compare = |a: &Row<A>, b: &Row<A>, col: usize| match (a.cells.get(col), b.cells.get(col)) {
            (Some(Cell { number: Some(x), .. }), Some(Cell { number: Some(y), .. })) => x.total_cmp(y),
            (Some(x), Some(y)) => x.text.to_lowercase().cmp(&y.text.to_lowercase()),
            _ => std::cmp::Ordering::Equal,
        };
        rows.sort_by(|a, b| {
            let by = compare(a, b, self.by);
            // Alike in this column: by the first one, so they never swap places.
            (if self.down { by.reverse() } else { by }).then_with(|| compare(a, b, 0)).then_with(|| a.key.cmp(&b.key))
        });
        rows
    }

    pub fn sort(&mut self, by: usize) {
        self.down = by == self.by && !self.down;
        self.by = by;
        self.scroll = 0.0;
    }

    /// A click on a row; with Ctrl it is added or taken away, with Shift all from
    /// the one before to this are chosen.
    pub fn choose(&mut self, key: String, (ctrl, shift): (bool, bool), typed: &str) {
        match (ctrl, shift, self.picked.take()) {
            (true, _, Some(was)) if was == key => self.picked = self.also.pop(),
            (true, _, was) if self.also.contains(&key) => {
                self.also.retain(|k| *k != key);
                self.picked = was;
            }
            (true, _, was) => {
                self.also.extend(was);
                self.picked = Some(key);
            }
            (_, true, Some(was)) => {
                let all: Vec<String> = self.shown(typed).iter().map(|r| r.key.clone()).collect();
                let at = |k: &String| all.iter().position(|a| a == k);
                self.also = at(&was).zip(at(&key)).map(|(a, b)| all[a.min(b)..=a.max(b)].iter().filter(|k| **k != was).cloned().collect()).unwrap_or_default();
                // The next one with Shift is counted from the same row.
                self.picked = Some(was);
            }
            // Once more on the only one lets go of it.
            (_, _, Some(was)) if was == key && self.also.is_empty() => {}
            _ => {
                self.also.clear();
                self.picked = Some(key);
            }
        }
    }

    pub fn pick_nothing(&mut self) {
        self.picked = None;
        self.also.clear();
    }

    pub fn is_picked(&self, key: &str) -> bool {
        self.picked.as_deref() == Some(key) || self.also.iter().any(|k| k == key)
    }

    /// All rows that are chosen and can be seen: what a search hides is left alone.
    pub fn chosen(&self, typed: &str) -> Vec<&Row<A>> {
        let words = words_of(typed);
        self.rows.iter().filter(|r| self.is_picked(&r.key) && r.has(&words)).collect()
    }

    pub fn clamp(&mut self, typed: &str, h: f32) {
        self.scroll = self.scroll.clamp(0.0, (self.shown(typed).len() as f32 * ROW_H - h).max(0.0));
    }

    pub fn key(&mut self, key: Key, typed: &str, h: f32) {
        let keys: Vec<String> = self.shown(typed).iter().map(|r| r.key.clone()).collect();
        self.also.clear();
        if key == Key::Escape {
            self.picked = None;
            return;
        }
        let at = self.picked.as_ref().and_then(|p| keys.iter().position(|k| k == p));
        let Some(to) = moved(key, at, keys.len(), ((h / ROW_H) as usize).max(2) - 1) else { return };
        self.picked = keys.into_iter().nth(to);
        let top = to as f32 * ROW_H;
        self.scroll = self.scroll.min(top).max(top + ROW_H - h);
        self.clamp(typed, h);
    }
}

/// Where a key leads in a list of `n`, from `at`; `page` rows fit at once.
pub fn moved(key: Key, at: Option<usize>, n: usize, page: usize) -> Option<usize> {
    let last = n.checked_sub(1)?;
    let to = match (key, at) {
        (Key::Home, _) | (Key::Down | Key::PageDown, None) => 0,
        (Key::End, _) | (Key::Up | Key::PageUp, None) => last,
        (Key::Down, Some(at)) => at + 1,
        (Key::Up, Some(at)) => at.saturating_sub(1),
        (Key::PageDown, Some(at)) => at + page,
        (Key::PageUp, Some(at)) => at.saturating_sub(page),
        _ => return None,
    };
    Some(to.min(last))
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLS: &[Col] = &[Col { title: "Name", w: 0.0, right: false }, Col { title: "Port", w: 60.0, right: true }];

    fn table() -> Table<u32> {
        let row = |name: &str, port: f64| Row { key: name.into(), icon: None, cells: vec![Cell::text(name), Cell::number(format!("{port}"), port)], about: String::new(), acts: Vec::new() };
        let mut t = Table::new(COLS, 0);
        t.set(vec![row("mail", 993.0), row("Browser", 443.0), row("browser helper", 80.0)]);
        t
    }

    fn keys(t: &Table<u32>, typed: &str) -> Vec<String> {
        t.shown(typed).iter().map(|r| r.key.clone()).collect()
    }

    #[test]
    fn several_rows_are_chosen_with_ctrl_and_shift() {
        let row = |k: &str| Row { key: k.into(), icon: None, cells: vec![Cell::text(k)], about: String::new(), acts: Vec::<(&'static str, u8, bool)>::new() };
        let mut t = Table::new(&[], 0);
        t.set(["a", "b", "c", "d", "e"].map(row).into());
        let keys = |t: &Table<u8>| t.chosen("").iter().map(|r| r.key.clone()).collect::<Vec<_>>().concat();
        let click = |t: &mut Table<u8>, k: &str, ctrl, shift| t.choose(k.into(), (ctrl, shift), "");
        click(&mut t, "b", false, false);
        click(&mut t, "d", true, false);
        assert_eq!(keys(&t), "bd");
        click(&mut t, "d", true, false);
        assert_eq!(keys(&t), "b");
        click(&mut t, "d", false, true);
        assert_eq!(keys(&t), "bcd");
        click(&mut t, "a", false, true);
        assert_eq!(keys(&t), "ab", "from where it began");
        assert_eq!(t.chosen("B").len(), 1, "what a search hides is left alone");
        // What is gone isn't chosen, and the others stay.
        t.set(["a", "c"].map(row).into());
        assert_eq!(keys(&t), "a");
        click(&mut t, "c", false, false);
        assert_eq!(keys(&t), "c");
    }

    #[test]
    fn texts_sort_as_words_and_numbers_as_numbers() {
        let mut t = table();
        assert_eq!(keys(&t, ""), ["Browser", "browser helper", "mail"]);
        t.sort(0);
        assert_eq!(keys(&t, ""), ["mail", "browser helper", "Browser"]);
        t.sort(1);
        assert_eq!(keys(&t, ""), ["browser helper", "Browser", "mail"], "80 before 443 before 993");
    }

    #[test]
    fn every_word_has_to_be_somewhere_in_the_row() {
        let t = table();
        assert_eq!(keys(&t, "BROW 80"), ["browser helper"]);
        assert_eq!(keys(&t, "browser"), ["Browser", "browser helper"]);
        assert!(keys(&t, "browser 993").is_empty());
    }

    #[test]
    fn what_is_gone_is_no_longer_chosen() {
        let mut t = table();
        t.picked = Some("mail".into());
        let rows = t.rows[1..].to_vec();
        t.set(rows);
        assert_eq!(t.picked, None);
    }

    #[test]
    fn keys_lead_through_a_list_and_stop_at_its_ends() {
        let m = |key, at| moved(key, at, 10, 4);
        assert_eq!((m(Key::Down, None), m(Key::Up, None)), (Some(0), Some(9)));
        assert_eq!((m(Key::Down, Some(9)), m(Key::Up, Some(0)), m(Key::PageDown, Some(3)), m(Key::PageUp, Some(3))), (Some(9), Some(0), Some(7), Some(0)));
        assert_eq!((m(Key::Home, Some(5)), m(Key::End, None)), (Some(0), Some(9)));
        assert_eq!((moved(Key::Down, None, 0, 4), m(Key::Enter, Some(1))), (None, None));
    }
}
