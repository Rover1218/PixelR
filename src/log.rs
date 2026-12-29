// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Debug logging to the debugger output (view with DebugView). Never to disk.

use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use windows::core::HSTRING;

pub fn debug(msg: &str) {
    unsafe { OutputDebugStringW(&HSTRING::from(format!("[pixelr] {msg}\n"))) }
}
