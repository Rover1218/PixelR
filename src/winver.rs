// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Which Windows this is. Mica, the blur behind a window, is Windows 11's; on
//! Windows 10 the window paints its own background.

use std::sync::OnceLock;

/// The first Windows 11.
const WINDOWS_11: u32 = 22000;

pub fn is_11() -> bool {
    static BUILD: OnceLock<u32> = OnceLock::new();
    *BUILD.get_or_init(read) >= WINDOWS_11
}

fn read() -> u32 {
    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
    let mut v = OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    let _ = unsafe { RtlGetVersion(&mut v) };
    v.dwBuildNumber
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_tells_its_build() {
        assert!(read() >= 10000);
    }
}
