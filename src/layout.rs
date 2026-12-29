// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Rectangles, in DIPs.

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn inset(&self, d: f32) -> RectF {
        RectF { x: self.x + d, y: self.y + d, w: (self.w - 2.0 * d).max(0.0), h: (self.h - 2.0 * d).max(0.0) }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// The part of it inside `other`: empty when they don't touch.
    pub fn clipped(&self, other: RectF) -> RectF {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        RectF { x, y, w: (self.right().min(other.right()) - x).max(0.0), h: (self.bottom().min(other.bottom()) - y).max(0.0) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rect_is_cut_to_what_shows() {
        let list = RectF { x: 0.0, y: 100.0, w: 50.0, h: 100.0 };
        let half_out = RectF { x: 0.0, y: 90.0, w: 50.0, h: 30.0 };
        assert_eq!(half_out.clipped(list), RectF { x: 0.0, y: 100.0, w: 50.0, h: 20.0 });
        let gone = RectF { x: 0.0, y: 10.0, w: 50.0, h: 30.0 };
        assert_eq!(gone.clipped(list).h, 0.0);
    }
}
