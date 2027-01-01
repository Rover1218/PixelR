// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! How something springs into its place: quickly, a little beyond it, and back.
//! Pure, apart from whether Windows' own windows move at all.

use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
use windows::core::BOOL;

/// How stiff it is, in turns of a circle's radius for each millisecond, and how
/// much it is held back: below 1 it goes beyond its place once.
const STIFF: f32 = 0.016;
const HELD: f32 = 0.75;
const OPENS_MS: f32 = 420.0;
const CLOSES_MS: f32 = 130.0;

/// How far it still is from its place after so long: 1 at first, 0 when it is
/// there, and below that beyond it. None: it stands still.
pub fn opening(ms: f32) -> Option<f32> {
    if ms >= OPENS_MS {
        return None;
    }
    let free = (1.0 - HELD * HELD).sqrt();
    let (turn, fades) = (STIFF * free * ms, (-HELD * STIFF * ms).exp());
    Some(fades * (turn.cos() + HELD / free * turn.sin()))
}

/// The way out is shorter: whoever closes it is done with it.
pub fn closing(ms: f32) -> Option<f32> {
    (ms < CLOSES_MS).then(|| (ms / CLOSES_MS).powi(2))
}

/// What the user has said here. None: as in Windows.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Kept {
    moves: Option<bool>,
}

fn file() -> std::path::PathBuf {
    crate::kept::data_dir().join("motion.json")
}

/// From now on things move, or they don't, whatever Windows' own windows do.
pub fn want(on: bool) -> std::io::Result<()> {
    crate::kept::save(&file(), &Kept { moves: Some(on) })
}

/// Whether things move: as the user has said here, or else as Windows is set.
pub fn is_wanted() -> bool {
    crate::kept::load::<Kept>(&file()).unwrap_or_default().moves.unwrap_or_else(windows_do)
}

/// Not where the user has told Windows to show no movement.
fn windows_do() -> bool {
    let mut on = BOOL(1);
    // SAFETY: Windows writes one BOOL.
    let asked = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    asked.is_err() || on.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_comes_quickly_goes_a_little_beyond_and_stands_still() {
        let all: Vec<f32> = (0..).map(|ms| opening(ms as f32)).take_while(Option::is_some).flatten().collect();
        assert!((all[0] - 1.0).abs() < 0.001 && all[150] < 0.35, "{} {}", all[0], all[150]);
        let beyond = all.iter().copied().fold(0.0, f32::min);
        // Never so far that it lies on what is beside it.
        assert!((-0.035..-0.005).contains(&beyond), "{beyond}");
        assert!(all.last().unwrap().abs() < 0.01, "no jump at the end: {:?}", all.last());
        assert!(all.windows(2).all(|w| (w[0] - w[1]).abs() < 0.02), "nor on the way");
    }

    #[test]
    fn it_leaves_without_a_detour() {
        let all: Vec<f32> = (0..).map(|ms| closing(ms as f32)).take_while(Option::is_some).flatten().collect();
        assert!(all[0] == 0.0 && all.windows(2).all(|w| w[0] <= w[1]) && *all.last().unwrap() > 0.95);
        assert_eq!(closing(5000.0), None);
    }
}
