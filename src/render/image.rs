// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Programs' icons: read from the shell as pixels (on any COM thread), then
//! handed to Direct2D on the UI thread.

use windows::Win32::Foundation::{E_OUTOFMEMORY, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{ID2D1Device, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, ID2D1Bitmap1};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{DeleteObject, HPALETTE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut,
    WICBitmapUsePremultipliedAlpha, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IStream};
use windows::Win32::System::WindowsProgramming::GetPrivateProfileStringW;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW, SIIGBF, SIIGBF_ICONONLY, SIIGBF_RESIZETOFIT};
use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;
use windows::core::{HSTRING, PCWSTR, Result, w};

use super::device::RenderDevice;

/// Premultiplied BGRA pixels.
#[derive(Clone, PartialEq, Debug)]
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

/// The icon Windows shows for the file at `path`, about `px` large.
pub fn file_icon(path: &str, px: i32) -> Result<Pixels> {
    shell_image(path, px, SIIGBF_ICONONLY)
}

/// What is in a file as a small picture, or its icon where Windows has none.
pub fn thumbnail(path: &str, px: i32) -> Result<Pixels> {
    shell_image(path, px, SIIGBF_RESIZETOFIT)
}

fn shell_image(path: &str, px: i32, what: SIIGBF) -> Result<Pixels> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let hbm = factory.GetImage(SIZE { cx: px, cy: px }, what)?;
        let bmp = wic.CreateBitmapFromHBITMAP(hbm, HPALETTE::default(), WICBitmapUsePremultipliedAlpha);
        let _ = DeleteObject(hbm.into());
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&bmp?, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let (mut w, mut h) = (0u32, 0u32);
        conv.GetSize(&mut w, &mut h)?;
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        conv.CopyPixels(std::ptr::null(), w * 4, &mut bgra)?;
        Ok(Pixels { w, h, bgra: premultiplied(bgra) })
    }
}

/// Whether a folder says it has an icon of its own in a file that is gone: what
/// is left of a program that was uninstalled. Windows draws an empty page then.
pub fn has_lost_icon(folder: &std::path::Path) -> bool {
    let (ini, mut buf) = (HSTRING::from(folder.join("desktop.ini").as_path()), [0u16; 1024]);
    // SAFETY: Windows writes no more than fits into `buf`.
    let n = unsafe { GetPrivateProfileStringW(w!(".ShellClassInfo"), w!("IconResource"), PCWSTR::null(), Some(&mut buf), &ini) } as usize;
    let said = crate::taskmgr::startup::unfolded(&String::from_utf16_lossy(&buf[..n]));
    // Behind the last comma is which of the file's icons.
    let file = said.rsplit_once(',').map_or(said.as_str(), |(file, _)| file).trim().trim_matches('"');
    // A name alone is one of Windows' own files; and no other computer is asked,
    // whoever has written this into a folder.
    let file = std::path::Path::new(file);
    let on_a_drive = matches!(file.components().next(), Some(std::path::Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_)));
    on_a_drive && file.is_absolute() && !file.exists()
}

/// More than any screen shows isn't worth its memory.
pub const MOST_BYTES: usize = 256 << 20;

/// How much memory a picture takes. None: too much, or it has no size.
pub fn bytes_of(w: u32, h: u32) -> Option<usize> {
    (w as usize).checked_mul(h as usize)?.checked_mul(4).filter(|n| (1..=MOST_BYTES).contains(n))
}

/// A picture in any format Windows can read.
pub fn decoded(from: &IStream) -> Result<Pixels> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let first = wic.CreateDecoderFromStream(from, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&first, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let (mut w, mut h) = (0u32, 0u32);
        conv.GetSize(&mut w, &mut h)?;
        let mut bgra = vec![0u8; bytes_of(w, h).ok_or(E_OUTOFMEMORY)?];
        conv.CopyPixels(std::ptr::null(), w * 4, &mut bgra)?;
        Ok(Pixels { w, h, bgra })
    }
}

/// The icon all files of a kind share: `*.jpg`, or `*folder`.
pub fn kind_icon(kind: &str) -> Result<Pixels> {
    let folder = kind == "*folder";
    let mut info = SHFILEINFOW::default();
    let attributes = if folder { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
    let name = HSTRING::from(if folder { "folder" } else { &kind[1..] });
    unsafe {
        let ok = SHGetFileInfoW(&name, attributes, Some(&mut info), size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES);
        if ok == 0 || info.hIcon.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let bmp = wic.CreateBitmapFromHICON(info.hIcon);
        let _ = DestroyIcon(info.hIcon);
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&bmp?, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let (mut w, mut h) = (0u32, 0u32);
        conv.GetSize(&mut w, &mut h)?;
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        conv.CopyPixels(std::ptr::null(), w * 4, &mut bgra)?;
        Ok(Pixels { w, h, bgra: premultiplied(bgra) })
    }
}

/// Some icons come with plain alpha: a colour brighter than its alpha allows
/// gives it away. Then all of it is multiplied here.
fn premultiplied(bgra: Vec<u8>) -> Vec<u8> {
    if !bgra.chunks_exact(4).any(|p| p[..3].iter().any(|&c| c > p[3])) {
        return bgra;
    }
    bgra.chunks_exact(4)
        .flat_map(|p| {
            let by_alpha = |c: u8| (u32::from(c) * u32::from(p[3]) / 255) as u8;
            [by_alpha(p[0]), by_alpha(p[1]), by_alpha(p[2]), p[3]]
        })
        .collect()
}

/// Hands pixels to Direct2D: any surface of the device can draw them.
pub fn upload(dev: &RenderDevice, px: &Pixels) -> Result<ID2D1Bitmap1> {
    upload_to(&dev.d2d, px)
}

pub fn upload_to(d2d: &ID2D1Device, px: &Pixels) -> Result<ID2D1Bitmap1> {
    unsafe {
        let ctx = d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            ..Default::default()
        };
        ctx.CreateBitmap(D2D_SIZE_U { width: px.w, height: px.h }, Some(px.bgra.as_ptr().cast()), px.w * 4, &props)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_alpha_is_multiplied_and_the_rest_left_alone() {
        // Half see-through white, plain; then the same as it should be.
        assert_eq!(premultiplied(vec![255, 255, 255, 128]), vec![128, 128, 128, 128]);
        assert_eq!(premultiplied(vec![128, 128, 128, 128]), vec![128, 128, 128, 128]);
        assert_eq!(premultiplied(vec![10, 20, 30, 255]), vec![10, 20, 30, 255]);
    }

    #[test]
    fn a_folder_whose_own_icon_is_gone_is_known() {
        let dir = crate::kept::TestDir::new("lost icon");
        assert!(!has_lost_icon(&dir.0), "it has none of its own");
        let own = |icon: &str| std::fs::write(dir.0.join("desktop.ini"), format!("[.ShellClassInfo]\r\nIconResource={icon}\r\n")).unwrap();
        own(r"%SystemRoot%\System32\shell32.dll,3");
        assert!(!has_lost_icon(&dir.0));
        own(r"\\nobody.invalid\share\x.ico,0");
        assert!(!has_lost_icon(&dir.0), "no other computer is asked for that");
        own(r"C:\nothing here\OneDrive.exe,5");
        assert!(has_lost_icon(&dir.0));
    }

    #[test]
    fn windows_gives_an_icon_for_a_program() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let px = file_icon(r"C:\Windows\explorer.exe", 32).expect("an icon");
        assert_eq!(px.bgra.len(), (px.w * px.h * 4) as usize);
        assert!(px.w > 0 && px.bgra.chunks_exact(4).any(|p| p[3] == 255), "something is drawn");
        assert!(file_icon(r"C:\there is no such program.exe", 32).is_err());
        assert!(kind_icon("*folder").is_ok() && kind_icon("*.txt").is_ok() && kind_icon("*.").is_ok());
    }
}
