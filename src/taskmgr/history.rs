// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The last minute of a reading, for the graphs.

use std::collections::VecDeque;

/// Readings a graph shows: one a second.
pub const LENGTH: usize = 60;

#[derive(Clone, Debug, Default)]
pub struct History(VecDeque<f32>);

impl History {
    /// The same with `v` as its newest reading.
    pub fn with(&self, v: f32) -> History {
        if self.0.is_empty() {
            return History(VecDeque::from(vec![v; LENGTH]));
        }
        let gone = (self.0.len() + 1).saturating_sub(LENGTH);
        History(self.0.iter().copied().skip(gone).chain([v]).collect())
    }

    /// Oldest first, each as a part (0..=1) of the largest, or of `floor`
    /// while all are smaller.
    pub fn parts(&self, floor: f32) -> Vec<f32> {
        let top = self.top(floor);
        self.0.iter().map(|v| (v / top).clamp(0.0, 1.0)).collect()
    }

    /// The newest; 0 before there is one.
    pub fn last(&self) -> f32 {
        self.0.back().copied().unwrap_or(0.0)
    }

    /// The largest there is, at least `floor`.
    pub fn top(&self, floor: f32) -> f32 {
        self.0.iter().copied().fold(floor, f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(v: &[f32]) -> History {
        v.iter().fold(History::default(), |h, &v| h.with(v))
    }

    #[test]
    fn it_keeps_a_minute() {
        let all: Vec<f32> = (0..70).map(|v| v as f32).collect();
        let h = of(&all);
        assert_eq!(h.parts(1.0).len(), LENGTH);
        assert_eq!(h.parts(1.0).first(), Some(&(10.0 / 69.0)), "the oldest are gone");
    }

    #[test]
    fn the_first_reading_is_a_line_not_a_dot() {
        assert_eq!(of(&[50.0]).parts(100.0), vec![0.5; LENGTH]);
    }

    #[test]
    fn it_is_drawn_against_its_peak_but_never_blows_up_noise() {
        assert_eq!(of(&[0.0, 50.0, 200.0]).parts(100.0)[LENGTH - 2..], [0.25, 1.0]);
        assert_eq!(of(&[0.0, 50.0]).parts(100.0)[LENGTH - 1], 0.5);
        assert_eq!((of(&[0.0, 50.0]).top(100.0), of(&[300.0]).top(100.0)), (100.0, 300.0));
        assert!(History::default().parts(100.0).is_empty());
    }
}
