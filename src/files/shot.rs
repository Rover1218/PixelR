// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! A picture on the clipboard becomes a file: a screenshot that is pasted into a
//! folder. Always a new one, as PNG, so nothing of it is lost.

use std::io::Write;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Gdi::{HBITMAP, HPALETTE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::CF_BITMAP;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::w;

use super::archive::unused;
use super::folder;

const PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Whether there is one. Asked before anything is opened.
pub fn is_there() -> bool {
    // SAFETY: plain calls.
    unsafe { IsClipboardFormatAvailable(CF_BITMAP.0.into()).is_ok() || IsClipboardFormatAvailable(RegisterClipboardFormatW(w!("PNG"))).is_ok() }
}

/// Puts the picture on the clipboard into this folder. Takes COM on this thread.
pub fn paste(dir: &Path) -> Result<PathBuf, String> {
    let png = read().ok_or("There is no picture on the clipboard.")?;
    // SAFETY: a plain call.
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let name = format!("{} {:04}-{:02}-{:02} {:02}.{:02}.{:02}", crate::lang::tr("Screenshot"), t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    keep(&png, dir, &name).map_err(|e| e.to_string())
}

fn keep(png: &[u8], dir: &Path, name: &str) -> std::io::Result<PathBuf> {
    loop {
        let file = unused(dir, name, ".png");
        let mut out = match std::fs::File::create_new(folder::long(&file)) {
            // Somebody else made one of that name just now.
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            other => other?,
        };
        if let Err(e) = out.write_all(png) {
            drop(out);
            // Half a picture, and ours.
            let _ = std::fs::remove_file(folder::long(&file));
            return Err(e);
        }
        return Ok(file);
    }
}

/// Closed again when dropped.
struct Open;

impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// As the bytes of a PNG.
fn read() -> Option<Vec<u8>> {
    // Another program may be at it for a moment.
    let open = (0..10).find_map(|_| {
        // SAFETY: a plain call; `Open` closes it.
        let ok = unsafe { OpenClipboard(None) }.is_ok();
        if !ok {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        ok.then_some(Open)
    })?;
    // SAFETY: what is on the clipboard stays there as long as it is open.
    unsafe {
        // Browsers and Windows' own snipping put it there whole, with its glass.
        if let Ok(h) = GetClipboardData(RegisterClipboardFormatW(w!("PNG"))) {
            let png = bytes_of(h);
            if png.starts_with(&PNG) {
                return Some(png);
            }
        }
        let bitmap = HBITMAP(GetClipboardData(CF_BITMAP.0.into()).ok()?.0);
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let picture = wic.CreateBitmapFromHBITMAP(bitmap, HPALETTE::default(), WICBitmapIgnoreAlpha).ok()?;
        drop(open);
        encoded(&wic, &picture).ok()
    }
}

unsafe fn bytes_of(h: HANDLE) -> Vec<u8> {
    let mem = windows::Win32::Foundation::HGLOBAL(h.0);
    // SAFETY: the clipboard's own memory, as long as Windows says it is.
    unsafe {
        let at = GlobalLock(mem).cast::<u8>();
        if at.is_null() {
            return Vec::new();
        }
        let all = std::slice::from_raw_parts(at, GlobalSize(mem)).to_vec();
        let _ = GlobalUnlock(mem);
        all
    }
}

fn encoded(wic: &IWICImagingFactory, picture: &IWICBitmap) -> windows::core::Result<Vec<u8>> {
    // SAFETY: plain calls on objects that live until the end.
    unsafe {
        let out = SHCreateMemStream(None).ok_or_else(windows::core::Error::from_thread)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&out, WICBitmapEncoderNoCache)?;
        let (mut page, mut options) = (None, None);
        encoder.CreateNewFrame(&mut page, &mut options)?;
        let page = page.ok_or_else(windows::core::Error::from_thread)?;
        page.Initialize(options.as_ref())?;
        let (mut w, mut h) = (0, 0);
        picture.GetSize(&mut w, &mut h)?;
        page.SetSize(w, h)?;
        page.SetPixelFormat(&mut GUID_WICPixelFormat24bppBGR.clone())?;
        page.WriteSource(picture, std::ptr::null())?;
        page.Commit()?;
        encoder.Commit()?;
        super::convert::all_of(&out)
    }
}

#[cfg(test)]
mod tests {
    use super::super::convert::tests::{com, seen};
    use super::*;
    use crate::kept::TestDir;

    #[test]
    fn a_picture_gets_a_name_of_its_own_and_never_anothers() {
        // The clipboard of whoever runs this is left alone.
        com();
        let dir = TestDir::new("shot");
        let png = unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let bgr = [9u8, 8, 7, 255].repeat(6);
            encoded(&wic, &wic.CreateBitmapFromMemory(3, 2, &GUID_WICPixelFormat32bppBGR, 12, &bgr).unwrap()).unwrap()
        };
        let first = keep(&png, &dir.0, "ছবি 2026").unwrap();
        let second = keep(&png, &dir.0, "ছবি 2026").unwrap();
        assert_eq!((first.clone(), second), (dir.0.join("ছবি 2026.png"), dir.0.join("ছবি 2026 (2).png")));
        let (size, px) = seen(&first);
        assert_eq!((size, &px[..4]), ((3, 2), &[9, 8, 7, 255][..]));
        assert!(keep(&png, &dir.0.join("gone"), "a").is_err());
    }
}
