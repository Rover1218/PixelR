// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Colours. The names and places of the types are PixelPerch's, so files can
//! move between the two programs.

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    /// The same colour, as see-through as `a` says.
    pub fn at(self, a: u8) -> Rgba {
        Rgba(self.0, self.1, self.2, a)
    }
}

/// PixelPerch's own cyan.
pub const ACCENT: Rgba = Rgba(0x2B, 0xE4, 0xEA, 0xFF);

/// What the painter needs to know of the colours in use.
#[derive(Clone, PartialEq, Debug)]
pub struct Theme {
    pub text: Rgba,
    pub subtext: Rgba,
    pub accent: Rgba,
}

impl Default for Theme {
    fn default() -> Self {
        Self { text: Rgba(0xFF, 0xFF, 0xFF, 0xFF), subtext: Rgba(0xFF, 0xFF, 0xFF, 0x99), accent: ACCENT }
    }
}
