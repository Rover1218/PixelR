// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The words in a picture, read by Windows on this PC: nothing is sent anywhere.
//! It knows the languages the user has added to Windows.

use std::path::Path;

use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::{FileAccessMode, StorageFile};
use windows::core::{HSTRING, Result};

/// Reads them. Takes a moment, and a thread that may wait for Windows. An empty
/// text: there are none.
pub fn words_in(picture: &Path) -> std::result::Result<String, String> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| "Windows can't read text in any of your languages. Add one with text recognition in Windows' settings.".to_string())?;
    read(&engine, picture).map_err(|e| e.message())
}

fn read(engine: &OcrEngine, picture: &Path) -> Result<String> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(picture))?.join()?;
    let decoder = BitmapDecoder::CreateAsync(&file.OpenAsync(FileAccessMode::Read)?.join()?)?.join()?;
    let (w, h) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    let how = BitmapTransform::new()?;
    // It takes no larger ones.
    let most = OcrEngine::MaxImageDimension()?;
    if w.max(h) > most {
        let part = f64::from(most) / f64::from(w.max(h));
        let small = |side: u32| ((f64::from(side) * part) as u32).clamp(1, most);
        how.SetScaledWidth(small(w))?;
        how.SetScaledHeight(small(h))?;
    }
    let pixels = decoder.GetSoftwareBitmapTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &how, ExifOrientationMode::RespectExifOrientation, ColorManagementMode::DoNotColorManage)?.join()?;
    let lines = engine.RecognizeAsync(&pixels)?.join()?.Lines()?;
    let mut text = Vec::new();
    for line in lines {
        text.push(line.Text()?.to_string_lossy());
    }
    Ok(text.join("\r\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::convert::{Format, tests::made};
    use crate::kept::TestDir;
    use windows::Win32::Graphics::Gdi::*;
    use windows::core::w;

    /// Black on white, as large as a headline.
    fn written(file: &Path, words: &str) {
        const SIZE: (i32, i32) = (640, 120);
        let mut bits = std::ptr::null_mut();
        // SAFETY: the picture is as large as is said, and read before it is given back.
        let pixels = unsafe {
            let dc = CreateCompatibleDC(None);
            let about = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: SIZE.0, biHeight: -SIZE.1, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let bmp = CreateDIBSection(Some(dc), &about, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let old = SelectObject(dc, bmp.into());
            let font = CreateFontW(48, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Arial"));
            let before = SelectObject(dc, font.into());
            let n = (SIZE.0 * SIZE.1 * 4) as usize;
            std::ptr::write_bytes(bits.cast::<u8>(), 255, n);
            let _ = TextOutW(dc, 40, 34, &words.encode_utf16().collect::<Vec<_>>());
            let _ = GdiFlush();
            let pixels = std::slice::from_raw_parts(bits.cast::<u8>(), n).to_vec();
            SelectObject(dc, before);
            SelectObject(dc, old);
            let _ = (DeleteObject(font.into()), DeleteObject(bmp.into()), DeleteDC(dc));
            pixels
        };
        made(file, Format::Png, (SIZE.0 as u32, SIZE.1 as u32), |x, y| {
            let p = &pixels[((y * SIZE.0 as u32 + x) * 4) as usize..][..3];
            [p[0], p[1], p[2], 255]
        });
    }

    #[test]
    fn words_in_a_picture_are_read() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        // A Windows without any such language has nothing to try it with.
        if OcrEngine::TryCreateFromUserProfileLanguages().is_err() {
            return;
        }
        let dir = TestDir::new("words in a picture");
        let file = dir.0.join("a.png");
        written(&file, "Hello PixelR 2026");
        let words = words_in(&file).unwrap();
        assert!(words.contains("Hello") && words.contains("2026"), "{words}");
        std::fs::write(&file, "no picture").unwrap();
        assert!(words_in(&file).is_err());
    }
}
