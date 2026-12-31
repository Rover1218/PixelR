// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

pub mod device;
pub mod image;
pub mod film;
pub mod pdf;
pub mod play;
pub mod words_in;

use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::{PCWSTR, w};

/// Windows' "Transparency effects" switch. When it is off there is no Mica.
fn transparency_enabled() -> bool {
    personalize(w!("EnableTransparency")).is_none_or(|v| v != 0)
}

/// Whether Windows shows apps in light colours.
pub fn apps_are_light() -> bool {
    personalize(w!("AppsUseLightTheme")).is_some_and(|v| v != 0)
}

/// Whether Windows draws Mica behind our window. If not, the window paints
/// its own background.
pub fn mica() -> bool {
    crate::winver::is_11() && transparency_enabled()
}

/// One of the switches in Settings, Personalisation, Colours.
fn personalize(name: PCWSTR) -> Option<u32> {
    let mut v = 0u32;
    let mut len = size_of::<u32>() as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&mut v as *mut u32).cast()),
            Some(&mut len),
        )
    };
    r.is_ok().then_some(v)
}
