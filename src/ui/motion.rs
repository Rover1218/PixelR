// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What moves, and how far it is. Every frame draws the whole window anyway, so
//! nobody has to say that something begins to move: whoever draws a thing asks
//! here where it is by now, by a key it goes by from one frame to the next. What
//! wasn't there a frame ago appears; what has another place glides to it.
//! Pure: the time comes from outside. Switched off, all stands where it belongs.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use crate::layout::RectF;

/// How long the usual things take, in milliseconds.
pub const SOON: f32 = 130.0;
pub const USUAL: f32 = 200.0;

/// More keys than are ever on the screen: then the old ones go.
const MOST: usize = 4000;

const LONG_AGO: f64 = -1e12;

/// What a thing goes by from one frame to the next.
pub fn key(of: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    h.finish()
}

/// Quickly away from where it was, and slowly into its place.
pub fn eased(part: f32) -> f32 {
    1.0 - (1.0 - part.clamp(0.0, 1.0)).powi(3)
}

#[derive(Clone, Copy)]
struct One {
    /// The frame it was drawn in last.
    seen: u64,
    since: f64,
    from: f32,
    to: f32,
}

/// Something that isn't there any more and fades where it was.
#[derive(Clone, PartialEq, Debug)]
pub struct Ghost {
    pub at: f32,
    pub name: String,
    /// The key of its icon.
    pub icon: String,
    since: f64,
}

/// The rows of a list as they were drawn last.
#[derive(Default)]
struct Rows {
    seen: u64,
    /// How far the list was scrolled.
    scroll: f32,
    all: Vec<(u64, f32, String, String)>,
    ghosts: Vec<Ghost>,
}

#[derive(Default)]
pub struct Motion {
    is_on: Cell<bool>,
    now: Cell<f64>,
    frame: Cell<u64>,
    /// The first frame since it was switched on.
    first: Cell<u64>,
    is_busy: Cell<bool>,
    ones: RefCell<HashMap<u64, One>>,
    lists: RefCell<HashMap<u64, Rows>>,
}

impl Motion {
    /// A new frame begins, at this time in milliseconds.
    pub fn begin(&self, now: f64, is_on: bool) {
        let is_new = !is_on || !self.is_on.get();
        if is_new {
            // What was there when it was switched on doesn't come flying in.
            self.ones.borrow_mut().clear();
            self.lists.borrow_mut().clear();
        }
        self.is_on.set(is_on);
        self.now.set(now);
        let frame = self.frame.get() + 1;
        self.frame.set(frame);
        if is_new {
            self.first.set(frame);
        }
        self.is_busy.set(false);
        let mut ones = self.ones.borrow_mut();
        if ones.len() > MOST {
            ones.retain(|_, o| o.seen + 1 >= frame);
        }
        self.lists.borrow_mut().retain(|_, l| l.seen + 1 >= frame);
    }

    /// How many frames there were.
    #[cfg(test)]
    pub fn frames(&self) -> u64 {
        self.frame.get()
    }

    /// Whether the next frame will look different by itself.
    pub fn is_busy(&self) -> bool {
        self.is_busy.get()
    }

    fn part(&self, since: f64, takes: f32) -> f32 {
        let part = ((self.now.get() - since) / f64::from(takes)).clamp(0.0, 1.0) as f32;
        if part < 1.0 {
            self.is_busy.set(true);
        }
        part
    }

    /// How far something has come since it is there, 0 to 1. What is there from
    /// the first frame on is there at once.
    pub fn appears(&self, key: u64, takes: f32) -> f32 {
        if !self.is_on.get() {
            return 1.0;
        }
        let (frame, now) = (self.frame.get(), self.now.get());
        let mut ones = self.ones.borrow_mut();
        let one = ones.entry(key).or_insert(One { seen: 0, since: LONG_AGO, from: 0.0, to: 1.0 });
        if one.seen + 1 < frame {
            one.since = if frame == self.first.get() { LONG_AGO } else { now };
        }
        one.seen = frame;
        let since = one.since;
        drop(ones);
        eased(self.part(since, takes))
    }

    /// Where something is that belongs to `to`: what has just come is there.
    pub fn glides(&self, key: u64, to: f32, takes: f32) -> f32 {
        if !self.is_on.get() {
            return to;
        }
        let (frame, now) = (self.frame.get(), self.now.get());
        let mut ones = self.ones.borrow_mut();
        let one = ones.entry(key).or_insert(One { seen: 0, since: LONG_AGO, from: to, to });
        // Two that go by the same name: the first has it, and the other just stands there.
        if one.seen == frame {
            return to;
        }
        let at = |o: &One| o.to + (o.from - o.to) * (1.0 - eased(((now - o.since) / f64::from(takes)) as f32));
        if one.seen + 1 < frame {
            *one = One { seen: frame, since: LONG_AGO, from: to, to };
        } else if (one.to - to).abs() > 0.01 {
            // From where it is now, also in the middle of another way.
            *one = One { seen: frame, since: now, from: at(one), to };
        }
        one.seen = frame;
        let one = *one;
        drop(ones);
        self.part(one.since, takes);
        at(&one)
    }

    /// The same for all four sides.
    pub fn glides_rect(&self, key_: u64, to: RectF, takes: f32) -> RectF {
        if !self.is_on.get() {
            return to;
        }
        let side = |n: u8, v: f32| self.glides(key((key_, n)), v, takes);
        RectF { x: side(0, to.x), y: side(1, to.y), w: side(2, to.w), h: side(3, to.h) }
    }

    /// The rows of a list as they are drawn now: each with its key, where it
    /// belongs in the list, its name and its icon. Answers with those that were
    /// there a moment ago. `is_gone`: whether one isn't in the list at all any more.
    pub fn rows(&self, list: u64, scroll: f32, rows: Vec<(u64, f32, String, String)>, is_gone: impl Fn(&str) -> bool) -> Vec<(Ghost, f32)> {
        const FADES: f64 = 160.0;
        /// When a whole folder is emptied they don't all have to be seen going.
        const AT_ONCE: usize = 40;
        if !self.is_on.get() {
            return Vec::new();
        }
        let (frame, now) = (self.frame.get(), self.now.get());
        let mut lists = self.lists.borrow_mut();
        let l = lists.entry(list).or_default();
        // Scrolled, others are seen: none of them is gone.
        if l.seen + 1 == frame && l.scroll == scroll {
            let gone = l.all.iter().filter(|o| !rows.iter().any(|r| r.0 == o.0) && is_gone(&o.2)).take(AT_ONCE);
            l.ghosts.extend(gone.map(|(_, at, name, icon)| Ghost { at: *at, name: name.clone(), icon: icon.clone(), since: now }));
        } else if l.scroll != scroll {
            l.ghosts.clear();
        }
        l.ghosts.retain(|g| now - g.since < FADES);
        (l.seen, l.scroll, l.all) = (frame, scroll, rows);
        let ghosts = l.ghosts.clone();
        drop(lists);
        ghosts.into_iter().map(|g| { let left = 1.0 - self.part(g.since, FADES as f32); (g, left) }).collect()
    }
}

/// How something is drawn that is on its way: moved, smaller, and seen through.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Moved {
    pub by: (f32, f32),
    pub scale: f32,
    /// What stays where it is while it gets larger.
    pub about: (f32, f32),
    pub seen: f32,
}

impl Moved {
    pub const STILL: Moved = Moved { by: (0.0, 0.0), scale: 1.0, about: (0.0, 0.0), seen: 1.0 };

    pub fn is_still(&self) -> bool {
        self.by == (0.0, 0.0) && self.scale == 1.0 && self.seen >= 1.0
    }

    /// A menu or a window that opens from `about`: `part` of it has come.
    pub fn opening(part: f32, about: (f32, f32)) -> Moved {
        if part >= 1.0 { Moved::STILL } else { Moved { by: (0.0, -6.0 * (1.0 - part)), scale: 0.94 + 0.06 * part, about, seen: part } }
    }

    /// Something that comes from the side, or from below.
    pub fn coming(part: f32, from: (f32, f32)) -> Moved {
        if part >= 1.0 { Moved::STILL } else { Moved { by: (from.0 * (1.0 - part), from.1 * (1.0 - part)), seen: part, ..Moved::STILL } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame every 10 ms, with what is drawn in it.
    fn frames<T>(m: &Motion, from: u32, n: u32, draw: impl Fn(&Motion) -> T) -> Vec<T> {
        (0..n).map(|i| { m.begin(f64::from(from + i) * 10.0, true); draw(m) }).collect()
    }

    #[test]
    fn switched_off_all_is_where_it_belongs() {
        let m = Motion::default();
        m.begin(0.0, false);
        assert_eq!((m.appears(1, 100.0), m.glides(2, 7.0, 100.0), m.is_busy()), (1.0, 7.0, false));
        m.begin(10.0, false);
        assert_eq!((m.appears(3, 100.0), m.glides(2, 90.0, 100.0), m.is_busy()), (1.0, 90.0, false));
        assert!(m.rows(1, 0.0, vec![], |_| true).is_empty());
    }

    #[test]
    fn what_is_new_appears_and_what_was_there_at_first_doesnt() {
        let m = Motion::default();
        assert_eq!(frames(&m, 0, 3, |m| m.appears(1, 100.0)), [1.0; 3]);
        // A menu opens.
        let all = frames(&m, 3, 12, |m| (m.appears(1, 100.0), m.appears(2, 100.0), m.is_busy()));
        assert!(all.iter().all(|a| a.0 == 1.0) && all[0].1 == 0.0 && all[11].1 == 1.0);
        assert!(all.windows(2).all(|w| w[0].1 <= w[1].1) && all[5].2 && !all[11].2, "and then nothing is drawn any more");
        // Closed and opened again it comes again.
        frames(&m, 15, 2, |m| m.appears(1, 100.0));
        assert_eq!(frames(&m, 17, 1, |m| (m.appears(1, 100.0), m.appears(2, 100.0)).1), [0.0]);
    }

    #[test]
    fn a_new_place_is_glided_to_from_wherever_it_is() {
        let m = Motion::default();
        assert_eq!(frames(&m, 0, 2, |m| m.glides(1, 10.0, 100.0)), [10.0; 2]);
        let there = frames(&m, 2, 5, |m| m.glides(1, 110.0, 100.0));
        assert!(there[0] == 10.0 && there.windows(2).all(|w| w[0] < w[1]) && there[4] < 110.0, "{there:?}");
        // Called back in the middle it turns without a jump.
        let back = frames(&m, 7, 12, |m| m.glides(1, 10.0, 100.0));
        assert!((back[0] - there[4]).abs() < 12.0 && back[0] >= back[1] && back[11] == 10.0 && !m.is_busy(), "{back:?}");
        // Out of sight for a while, it is where it belongs.
        frames(&m, 19, 2, |m| m.glides(2, 0.0, 100.0));
        assert_eq!(frames(&m, 21, 1, |m| m.glides(1, 500.0, 100.0)), [500.0]);
    }

    /// Two groups of duplicates are called the same, and a folder can be in the sidebar twice.
    #[test]
    fn two_that_go_by_the_same_name_dont_chase_each_other() {
        let m = Motion::default();
        let both = frames(&m, 1, 40, |m| ((m.glides(7, 30.0, USUAL), m.glides(7, 90.0, USUAL)), m.is_busy()));
        assert!(both.iter().all(|b| *b == ((30.0, 90.0), false)), "{both:?}");
        // The first of them moves, and the other one is where it belongs.
        let both = frames(&m, 41, 40, |m| ((m.glides(7, 60.0, USUAL), m.glides(7, 120.0, USUAL)), m.is_busy()));
        assert!(both[1].0.0 > 30.0 && both[1].0.0 < 60.0 && both.iter().all(|b| b.0.1 == 120.0), "{both:?}");
        assert_eq!(both[39], ((60.0, 120.0), false));
    }

    #[test]
    fn a_row_that_is_gone_fades_where_it_was_but_not_one_that_is_scrolled_away() {
        let m = Motion::default();
        let rows = |names: &[&str]| names.iter().enumerate().map(|(i, n)| (key(*n), i as f32 * 30.0, n.to_string(), "*.txt".to_string())).collect::<Vec<_>>();
        let seen = |at: u32, scroll: f32, names: &[&str], gone: &str| { m.begin(f64::from(at), true); m.rows(7, scroll, rows(names), |n| n == gone) };
        assert!(seen(0, 0.0, &["a", "b", "c"], "").is_empty());
        let g = seen(10, 0.0, &["a", "c"], "b");
        assert_eq!((g.len(), g[0].0.name.as_str(), g[0].0.at, g[0].1, m.is_busy()), (1, "b", 30.0, 1.0, true));
        assert!((0.3..0.7).contains(&seen(90, 0.0, &["a", "c"], "b")[0].1));
        assert!(seen(200, 0.0, &["a", "c"], "b").is_empty() && !m.is_busy());
        // Filtered or scrolled: it is still there.
        assert!(seen(210, 0.0, &["a"], "").is_empty() && seen(220, 30.0, &["d"], "a").is_empty());
    }

    #[test]
    fn what_is_on_its_way_ends_exactly_in_its_place() {
        assert!(Moved::opening(1.0, (5.0, 5.0)).is_still() && Moved::coming(1.0, (24.0, 0.0)).is_still());
        let half = Moved::coming(0.5, (24.0, 0.0));
        assert_eq!((half.by, half.seen), ((12.0, 0.0), 0.5));
        assert!(!Moved::opening(0.0, (0.0, 0.0)).is_still());
    }
}
