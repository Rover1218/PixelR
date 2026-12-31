// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Pictures, films and sound into another format, and smaller if that is wanted:
//! with what Windows itself can read and write (films: `render/film.rs`). Always
//! as new files, whole or not at all.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatBmp, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng, GUID_ContainerFormatTiff, GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGRA, GUID_WICPixelFormat32bppPBGRA, IWICBitmapDecoder, IWICBitmapFrameDecode,
    IWICBitmapSource, IWICImagingFactory, WICBitmapCacheOnLoad, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICBitmapTransformOptions,
    WICColorContextExifColorSpace, WICColorContextProfile, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::{PROPBAG2, PROPVARIANT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, IStream, STREAM_SEEK_END, STREAM_SEEK_SET};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{GUID, HSTRING, Interface, PWSTR, Result, w};

use super::archive::{Progress, renamed, unused};
use super::folder::{self, ending};
use super::ops::{Done, Undo};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Jpg,
    Png,
    Tiff,
    Bmp,
    Mp4,
    /// An MP4 of about half the size, which older players can't show.
    Hevc,
    Mp3,
    M4a,
    Flac,
    Wav,
}

/// What something is that can become something else.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Subject {
    Picture,
    Film,
    Sound,
}

impl Subject {
    fn of_one(path: &Path) -> Option<Subject> {
        const PICTURES: [&str; 14] = ["jpg", "jpeg", "jfif", "png", "bmp", "gif", "tif", "tiff", "webp", "heic", "heif", "avif", "ico", "jxr"];
        const FILMS: [&str; 13] = ["mp4", "m4v", "mkv", "mov", "avi", "wmv", "webm", "mpg", "mpeg", "m2ts", "mts", "3gp", "flv"];
        const SOUNDS: [&str; 11] = ["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus", "wma", "amr", "aiff", "aif"];
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        let end = ending(&name);
        [(Subject::Picture, &PICTURES[..]), (Subject::Film, &FILMS), (Subject::Sound, &SOUNDS)].into_iter().find(|(_, all)| all.contains(&end)).map(|s| s.0)
    }

    /// None: these aren't all of one kind, or nothing Windows can usually read.
    pub fn of(files: &[PathBuf]) -> Option<Subject> {
        let first = Subject::of_one(files.first()?)?;
        files.iter().all(|f| Subject::of_one(f) == Some(first)).then_some(first)
    }

    pub fn formats(self) -> &'static [(Format, &'static str)] {
        match self {
            Subject::Picture => &[(Format::Jpg, "JPG"), (Format::Png, "PNG"), (Format::Tiff, "TIFF"), (Format::Bmp, "BMP")],
            Subject::Film => &[(Format::Mp4, "MP4"), (Format::Hevc, "MP4, smaller"), (Format::Mp3, "Only the sound")],
            Subject::Sound => &[(Format::Mp3, "MP3"), (Format::M4a, "M4A"), (Format::Flac, "FLAC"), (Format::Wav, "WAV")],
        }
    }

    /// So many of them, in words.
    pub fn count(self, n: usize) -> String {
        let (one, many) = match self {
            Subject::Picture => ("picture", "pictures"),
            Subject::Film => ("film", "films"),
            Subject::Sound => ("sound file", "sound files"),
        };
        crate::taskmgr::words::count(n, one, many)
    }
}

/// What they are to become.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Into {
    pub format: Format,
    /// The longest side a picture or film may have then, or how many thousand
    /// bits a second a sound may take. None: as it is, or as good as can be.
    pub size: Option<u32>,
}

const HEIF: GUID = GUID::from_u128(0xe1e62521_6787_405b_a339_500715b5763f);

impl Format {
    fn end(self) -> &'static str {
        match self {
            Format::Jpg => ".jpg",
            Format::Png => ".png",
            Format::Tiff => ".tif",
            Format::Bmp => ".bmp",
            Format::Mp4 | Format::Hevc => ".mp4",
            Format::Mp3 => ".mp3",
            Format::M4a => ".m4a",
            Format::Flac => ".flac",
            Format::Wav => ".wav",
        }
    }

    /// How it is called between our own processes.
    pub fn word(self) -> &'static str {
        if self == Format::Hevc { "hevc" } else { &self.end()[1..] }
    }

    pub fn of_word(word: &str) -> Option<Format> {
        [Format::Mp4, Format::Hevc, Format::Mp3, Format::M4a, Format::Flac, Format::Wav].into_iter().find(|f| f.word() == word)
    }

    /// What can be chosen besides the format, and what that is called.
    pub fn sizes(self) -> (&'static str, &'static [(Option<u32>, &'static str)]) {
        match self {
            Format::Jpg | Format::Png | Format::Tiff | Format::Bmp => ("Longest side", &[(None, "As it is"), (Some(3840), "3840"), (Some(1920), "1920"), (Some(1280), "1280"), (Some(800), "800")]),
            Format::Mp4 | Format::Hevc => ("Size", &[(None, "As it is"), (Some(3840), "4K"), (Some(1920), "1080p"), (Some(1280), "720p"), (Some(854), "480p")]),
            Format::Mp3 => ("Quality", &[(None, "Best"), (Some(192), "Good"), (Some(128), "Small")]),
            Format::M4a => ("Quality", &[(None, "Best"), (Some(128), "Small")]),
            // Nothing is lost in these.
            Format::Flac | Format::Wav => ("", &[]),
        }
    }

    fn container(self) -> GUID {
        match self {
            Format::Jpg => GUID_ContainerFormatJpeg,
            Format::Png => GUID_ContainerFormatPng,
            Format::Tiff => GUID_ContainerFormatTiff,
            _ => GUID_ContainerFormatBmp,
        }
    }

    /// Whether parts of a picture can be see-through.
    fn has_glass(self) -> bool {
        matches!(self, Format::Png | Format::Tiff)
    }
}

impl Into {
    /// The same in another format, for which not every size may be there.
    pub fn with(self, format: Format) -> Into {
        Into { format, size: self.size.filter(|_| format.sizes().1.iter().any(|s| s.0 == self.size)) }
    }
}

/// Each picture takes much memory while it is worked on.
const THREADS: usize = 4;
/// Larger ones, in pixels, take more than there may be.
const MOST: u64 = 250_000_000;
/// Of those larger than this only one at a time is worked on.
const LARGE: u64 = 40_000_000;
static ONE_LARGE: Mutex<()> = Mutex::new(());

/// Makes new ones beside the old ones.
pub fn run(files: &[PathBuf], into: Into, progress: &Progress) -> Done {
    if matches!(into.format, Format::Jpg | Format::Png | Format::Tiff | Format::Bmp) { pictures(files, into, progress) } else { films(files, into, progress) }
}

/// One after the other: each takes all there is.
fn films(files: &[PathBuf], into: Into, progress: &Progress) -> Done {
    const WHOLE: u64 = 1000;
    progress.total.store(files.len() as u64 * WHOLE, Ordering::Relaxed);
    let (mut made, mut failed) = (Vec::new(), Vec::new());
    for (n, file) in (0u64..).zip(files) {
        if progress.stop.load(Ordering::Relaxed) {
            break;
        }
        match film(file, into, |part| {
            progress.done.store(n * WHOLE + (part * WHOLE as f32) as u64, Ordering::Relaxed);
            !progress.stop.load(Ordering::Relaxed)
        }) {
            Ok(new) => made.push(new),
            Err(_) if progress.stop.load(Ordering::Relaxed) => break,
            Err(why) => failed.push((file.clone(), why)),
        }
        progress.done.store((n + 1) * WHOLE, Ordering::Relaxed);
    }
    ended(made, &failed, progress)
}

fn film(file: &Path, into: Into, far: impl FnMut(f32) -> bool) -> std::result::Result<PathBuf, String> {
    const PATIENCE: std::time::Duration = std::time::Duration::from_secs(5);
    let (dir, stem) = (file.parent().unwrap_or(Path::new("")), file.file_stem().unwrap_or_default().to_string_lossy());
    let part = unused(dir, &format!("{stem}{}", into.format.end()), ".part");
    // It has no other way to say which file is meant.
    const LONGEST: usize = 259;
    if folder::is_mistaken(file) || file.as_os_str().len().max(part.as_os_str().len()) > LONGEST {
        return Err("Windows can't convert files with such a long path, or one with a name that ends in a dot.".into());
    }
    std::fs::File::create_new(folder::long(&part)).map_err(|e| e.to_string())?;
    let made = crate::render::film::make(file, &part, into, far).and_then(|()| {
        let out = std::fs::File::options().write(true).open(folder::long(&part)).map_err(|e| e.to_string())?;
        // From when it is stays what it was.
        let _ = std::fs::metadata(folder::long(file)).and_then(|m| m.modified()).and_then(|when| out.set_modified(when));
        out.sync_all().map_err(|e| e.to_string())?;
        Ok(())
    });
    if let Err(why) = made {
        // Half a film, and ours.
        let _ = std::fs::remove_file(folder::long(&part));
        return Err(why);
    }
    // Somebody else may take the name just now: then the next one.
    let name = (0..3).map(|_| unused(dir, &stem, into.format.end())).find(|new| renamed(&part, new, PATIENCE));
    // What took so long isn't thrown away for that.
    name.ok_or_else(|| format!("It is ready, but another program holds it, so it is called “{}”.", part.file_name().unwrap_or_default().to_string_lossy()))
}

fn pictures(files: &[PathBuf], into: Into, progress: &Progress) -> Done {
    progress.total.store(files.len() as u64, Ordering::Relaxed);
    let next = AtomicUsize::new(0);
    let all = Mutex::new((Vec::new(), Vec::new()));
    let work = || {
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)).filter(|_| !progress.stop.load(Ordering::Relaxed)) {
            let made = one(file, into);
            progress.done.fetch_add(1, Ordering::Relaxed);
            if let Ok(mut all) = all.lock() {
                match made {
                    Ok(new) => all.0.push(new),
                    Err(why) => all.1.push((file.clone(), why)),
                }
            }
        }
        if com.is_ok() {
            unsafe { CoUninitialize() };
        }
    };
    std::thread::scope(|s| (0..THREADS.min(files.len())).for_each(|_| drop(s.spawn(work))));
    let (made, failed) = all.into_inner().unwrap_or_default();
    ended(made, &failed, progress)
}

fn ended(made: Vec<PathBuf>, failed: &[(PathBuf, String)], progress: &Progress) -> Done {
    let trouble = failed.first().map(|(file, why)| {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        if failed.len() == 1 { format!("“{name}” wasn't converted: {why}") } else { format!("{} files weren't converted. The first is “{name}”: {why}", failed.len()) }
    });
    Done { whole: !progress.stop.load(Ordering::Relaxed), undo: (!made.is_empty()).then_some(Undo::Remove(made)), trouble }
}

fn one(file: &Path, into: Into) -> std::result::Result<PathBuf, String> {
    let bytes = converted(file, into).map_err(|e| e.message())?;
    let (dir, stem) = (file.parent().unwrap_or(Path::new("")), file.file_stem().unwrap_or_default().to_string_lossy());
    let write = || -> std::io::Result<PathBuf> {
        loop {
            let new = unused(dir, &stem, into.format.end());
            // Somebody else may have made one of that name just now.
            let mut out = match std::fs::File::create_new(folder::long(&new)) {
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                other => other?,
            };
            let written = out.write_all(&bytes).and_then(|()| {
                // From when it is stays what it was.
                let when = std::fs::metadata(folder::long(file)).and_then(|m| m.modified());
                when.map_or(Ok(()), |when| out.set_modified(when))
            });
            drop(out);
            if let Err(e) = written {
                // Half a picture, and ours.
                let _ = std::fs::remove_file(folder::long(&new));
                return Err(e);
            }
            return Ok(new);
        }
    };
    write().map_err(|e| e.to_string())
}

/// How a camera was held, as WIC turns and mirrors: first it turns.
fn turned(orientation: u16) -> i32 {
    const RIGHT: i32 = 1;
    const OVER: i32 = 2;
    const LEFT: i32 = 3;
    const MIRROR: i32 = 8;
    const UPSIDE_DOWN: i32 = 16;
    match orientation {
        2 => MIRROR,
        3 => OVER,
        4 => UPSIDE_DOWN,
        5 => RIGHT | MIRROR,
        6 => RIGHT,
        7 => LEFT | MIRROR,
        8 => LEFT,
        _ => 0,
    }
}

/// How WIC has to turn a picture so that it is seen as the camera was held.
pub fn turn_of(decoder: &IWICBitmapDecoder, frame: &IWICBitmapFrameDecode) -> i32 {
    // In a HEIC the turn is part of the picture, and is done by whoever reads it.
    let is_heif = unsafe { decoder.GetContainerFormat() }.is_ok_and(|c| c == HEIF);
    if is_heif { 0 } else { turned(orientation(frame)) }
}

fn orientation(frame: &IWICBitmapFrameDecode) -> u16 {
    unsafe {
        let mut v = PROPVARIANT::default();
        let read = frame.GetMetadataQueryReader().and_then(|r| r.GetMetadataByName(w!("System.Photo.Orientation"), &mut v));
        read.ok().and_then(|()| u16::try_from(&v).ok()).unwrap_or(1)
    }
}

/// How large it becomes when its longest side is to be `side`.
pub fn fitted((w, h): (u32, u32), side: Option<u32>) -> (u32, u32) {
    match side.filter(|s| *s < w.max(h)) {
        Some(s) => {
            let part = f64::from(s) / f64::from(w.max(h));
            ((f64::from(w) * part).round().max(1.0) as u32, (f64::from(h) * part).round().max(1.0) as u32)
        }
        None => (w, h),
    }
}

fn converted(file: &Path, into: Into) -> Result<Vec<u8>> {
    written(file, into, |held| held)
}

/// The picture in `file` in another format, as bytes. `turn` says how it is to
/// be held, from how the camera was.
pub fn written(file: &Path, into: Into, turn: impl Fn(u16) -> u16) -> Result<Vec<u8>> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = wic.CreateDecoderFromFilename(&HSTRING::from(folder::long(file).as_path()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        if u64::from(w) * u64::from(h) > MOST {
            return Err(too_large());
        }
        let _one = (u64::from(w) * u64::from(h) > LARGE).then(|| ONE_LARGE.lock());
        let in_colours = |of: &IWICBitmapSource, format: &GUID| -> Result<IWICBitmapSource> {
            let c = wic.CreateFormatConverter()?;
            c.Initialize(of, format, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            c.cast()
        };
        let mut picture: IWICBitmapSource = frame.cast()?;
        let small = fitted((w, h), into.size);
        if small != (w, h) {
            // Multiplied, or the colour of what is see-through would bleed into
            // its edges; and not by a palette, which can't be mixed.
            let scaler = wic.CreateBitmapScaler()?;
            scaler.Initialize(&in_colours(&picture, &GUID_WICPixelFormat32bppPBGRA)?, small.0, small.1, WICBitmapInterpolationModeFant)?;
            picture = scaler.cast()?;
        }
        picture = in_colours(&picture, &GUID_WICPixelFormat32bppBGRA)?;
        // In a HEIC the turn is part of the picture, and is done by whoever reads it.
        let turn = if decoder.GetContainerFormat()? == HEIF { 0 } else { turned(turn(orientation(&frame))) };
        if turn != 0 {
            // It is read from all sides then: once from the file is enough.
            let whole = wic.CreateBitmapFromSource(&picture, WICBitmapCacheOnLoad)?;
            let turner = wic.CreateBitmapFlipRotator()?;
            turner.Initialize(&whole, WICBitmapTransformOptions(turn))?;
            picture = turner.cast()?;
        }
        picture.GetSize(&mut w, &mut h)?;
        let bytes = w as usize * h as usize * 4;
        let mut bgra = Vec::new();
        bgra.try_reserve_exact(bytes).map_err(|_| too_large())?;
        bgra.resize(bytes, 0u8);
        picture.CopyPixels(std::ptr::null(), w * 4, &mut bgra)?;
        if !into.format.has_glass() {
            on_white(&mut bgra);
        }
        let see_through = into.format.has_glass() && bgra.chunks_exact(4).any(|p| p[3] != 255);
        drop(picture);
        let ready = wic.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGRA, w * 4, &bgra)?;
        drop(bgra);
        let out = SHCreateMemStream(None).ok_or_else(windows::core::Error::from_thread)?;
        let encoder = wic.CreateEncoder(&into.format.container(), std::ptr::null())?;
        encoder.Initialize(&out, WICBitmapEncoderNoCache)?;
        let (mut page, mut options) = (None, None);
        encoder.CreateNewFrame(&mut page, &mut options)?;
        let page = page.ok_or_else(windows::core::Error::from_thread)?;
        if let (Format::Jpg, Some(options)) = (into.format, &options) {
            const QUALITY: f32 = 0.92;
            let mut name = w!("ImageQuality").as_wide().iter().copied().chain([0]).collect::<Vec<u16>>();
            let what = PROPBAG2 { pstrName: PWSTR(name.as_mut_ptr()), ..Default::default() };
            let _ = options.Write(1, &what, &VARIANT::from(QUALITY));
        }
        page.Initialize(options.as_ref())?;
        page.SetSize(w, h)?;
        let (mut across, mut down) = (96.0, 96.0);
        let _ = frame.GetResolution(&mut across, &mut down);
        let _ = page.SetResolution(across, down);
        let mut format = if see_through { GUID_WICPixelFormat32bppBGRA } else { GUID_WICPixelFormat24bppBGR };
        page.SetPixelFormat(&mut format)?;
        keep_colours(&wic, &frame, &page);
        page.WriteSource(&ready, std::ptr::null())?;
        page.Commit()?;
        encoder.Commit()?;
        all_of(&out)
    }
}

/// What the numbers of its colours mean goes along: without it a photo of a
/// phone looks pale.
fn keep_colours(wic: &IWICImagingFactory, from: &IWICBitmapFrameDecode, to: &windows::Win32::Graphics::Imaging::IWICBitmapFrameEncode) {
    unsafe {
        let mut n = 0;
        let mut one = [wic.CreateColorContext().ok()];
        if one[0].is_none() || from.GetColorContexts(&mut one, &mut n).is_err() || n == 0 {
            return;
        }
        // What was in inks, or in greys, is in light now: theirs says nothing of it.
        let is_light = one[0].as_ref().is_some_and(|c| {
            let (mut len, mut profile) = (0, vec![0u8; 256 * 1024]);
            match c.GetType() {
                Ok(t) if t == WICColorContextExifColorSpace => true,
                Ok(t) if t == WICColorContextProfile => c.GetProfileBytes(&mut profile, &mut len).is_ok() && profile.get(16..20) == Some(b"RGB "),
                _ => false,
            }
        });
        if is_light {
            let _ = to.SetColorContexts(&one);
        }
    }
}

fn too_large() -> windows::core::Error {
    windows::core::Error::new(windows::Win32::Foundation::E_OUTOFMEMORY, "It is too large.")
}

pub fn all_of(s: &IStream) -> Result<Vec<u8>> {
    unsafe {
        let mut size = 0u64;
        s.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
        s.Seek(0, STREAM_SEEK_SET, None)?;
        let mut all = vec![0u8; size as usize];
        let mut at = 0;
        while at < all.len() {
            let mut got = 0;
            s.Read(all[at..].as_mut_ptr().cast(), (all.len() - at).min(1 << 30) as u32, Some(&mut got)).ok()?;
            if got == 0 {
                return Err(windows::core::Error::from_thread());
            }
            at += got as usize;
        }
        Ok(all)
    }
}

/// What is see-through becomes white: black is what it would be otherwise.
fn on_white(bgra: &mut [u8]) {
    for p in bgra.chunks_exact_mut(4).filter(|p| p[3] != 255) {
        let a = u32::from(p[3]);
        for c in &mut p[..3] {
            *c = ((u32::from(*c) * a + 255 * (255 - a) + 127) / 255) as u8;
        }
        p[3] = 255;
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::kept::TestDir;

    /// A picture of these pixels, written with Windows' own means.
    pub fn made(file: &Path, format: Format, (w, h): (u32, u32), pixel: impl Fn(u32, u32) -> [u8; 4]) {
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let bgra: Vec<u8> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).flat_map(|(x, y)| pixel(x, y)).collect();
            let bmp = wic.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGRA, w * 4, &bgra).unwrap();
            let out = SHCreateMemStream(None).unwrap();
            let encoder = wic.CreateEncoder(&format.container(), std::ptr::null()).unwrap();
            encoder.Initialize(&out, WICBitmapEncoderNoCache).unwrap();
            let (mut page, mut options) = (None, None);
            encoder.CreateNewFrame(&mut page, &mut options).unwrap();
            let page = page.unwrap();
            page.Initialize(options.as_ref()).unwrap();
            page.SetSize(w, h).unwrap();
            page.SetPixelFormat(&mut GUID_WICPixelFormat32bppBGRA.clone()).unwrap();
            page.WriteSource(&bmp, std::ptr::null()).unwrap();
            page.Commit().unwrap();
            encoder.Commit().unwrap();
            std::fs::write(file, all_of(&out).unwrap()).unwrap();
        }
    }

    pub fn seen(file: &Path) -> ((u32, u32), Vec<u8>) {
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let frame = wic.CreateDecoderFromFilename(&HSTRING::from(file), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).unwrap().GetFrame(0).unwrap();
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h).unwrap();
            let conv = wic.CreateFormatConverter().unwrap();
            conv.Initialize(&frame, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).unwrap();
            let mut all = vec![0; (w * h * 4) as usize];
            conv.CopyPixels(std::ptr::null(), w * 4, &mut all).unwrap();
            ((w, h), all)
        }
    }

    /// The pixels of a picture that Windows hands over.
    pub fn pixels(picture: &windows::Graphics::Imaging::ImageStream) -> (u32, u32, Vec<u8>) {
        unsafe {
            let from: IStream = windows::Win32::System::WinRT::CreateStreamOverRandomAccessStream(picture).unwrap();
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let frame = wic.CreateDecoderFromStream(&from, std::ptr::null(), WICDecodeMetadataCacheOnDemand).unwrap().GetFrame(0).unwrap();
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h).unwrap();
            let conv = wic.CreateFormatConverter().unwrap();
            conv.Initialize(&frame, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).unwrap();
            let mut all = vec![0; (w * h * 4) as usize];
            conv.CopyPixels(std::ptr::null(), w * 4, &mut all).unwrap();
            (w, h, all)
        }
    }

    pub fn com() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
    }

    #[test]
    fn films_become_others_and_the_old_ones_stay() {
        com();
        let dir = TestDir::new("convert films");
        let Some(a) = crate::render::film::tests::film(&dir.0) else { return };
        let (bad, there) = (dir.0.join("bad.mkv"), a.with_extension("mp3"));
        std::fs::write(&bad, "no film").unwrap();
        std::fs::write(&there, "mine").unwrap();
        let old = std::fs::read(&a).unwrap();
        let progress = Progress::default();
        let done = run(&[a.clone(), bad.clone()], Into { format: Format::Mp4, size: Some(320) }, &progress);
        let new = dir.0.join("ছবি film (2).mp4");
        assert_eq!((done.whole, done.undo, progress.part()), (true, Some(Undo::Remove(vec![new.clone()])), 1.0));
        assert!(done.trouble.unwrap().contains("bad.mkv"));
        assert_eq!((std::fs::read(&a).unwrap(), std::fs::read_to_string(&there).unwrap()), (old, "mine".into()));
        assert_eq!(std::fs::metadata(&new).unwrap().modified().unwrap(), std::fs::metadata(&a).unwrap().modified().unwrap());
        // Stopped, nothing is left of it.
        let stopped = Progress::default();
        stopped.stop.store(true, Ordering::Relaxed);
        assert_eq!(run(&[a.clone()], Into { format: Format::Hevc, size: None }, &stopped).undo, None);
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 4);
    }

    #[test]
    fn what_can_become_what() {
        let of = |names: &[&str]| Subject::of(&names.iter().map(PathBuf::from).collect::<Vec<_>>());
        assert_eq!([of(&["a.JPG", "b.png"]), of(&["a.mkv", "b.mp4"]), of(&["a.wav"]), of(&["a.wav", "b.mp4"]), of(&["a.txt"]), of(&[])], [Some(Subject::Picture), Some(Subject::Film), Some(Subject::Sound), None, None, None]);
        for sort in [Subject::Film, Subject::Sound] {
            assert!(sort.formats().iter().all(|(f, _)| Format::of_word(f.word()) == Some(*f)));
        }
        let small = Into { format: Format::Mp4, size: Some(1280) };
        assert_eq!((small.with(Format::Hevc).size, small.with(Format::Mp3).size), (Some(1280), None));
    }

    #[test]
    fn pictures_become_others_and_the_old_ones_stay() {
        com();
        let dir = TestDir::new("convert");
        let (a, bad, there) = (dir.0.join("ছবি.png"), dir.0.join("bad.png"), dir.0.join("ছবি.jpg"));
        // Its left half is see-through, the right one blue.
        made(&a, Format::Png, (400, 200), |x, _| if x < 200 { [0, 0, 0, 0] } else { [255, 0, 0, 255] });
        std::fs::write(&bad, "no picture").unwrap();
        std::fs::write(&there, "mine").unwrap();
        let old = std::fs::read(&a).unwrap();
        let done = run(&[a.clone(), bad.clone()], Into { format: Format::Jpg, size: Some(100) }, &Progress::default());
        let new = dir.0.join("ছবি (2).jpg");
        assert_eq!((done.whole, done.undo), (true, Some(Undo::Remove(vec![new.clone()]))));
        assert!(done.trouble.unwrap().contains("bad.png"));
        assert_eq!((std::fs::read(&a).unwrap(), std::fs::read_to_string(&there).unwrap()), (old, "mine".into()));
        assert_eq!(std::fs::metadata(&new).unwrap().modified().unwrap(), std::fs::metadata(&a).unwrap().modified().unwrap());
        let (size, px) = seen(&new);
        let at = |x: usize, y: usize| &px[(y * 100 + x) * 4..][..3];
        assert_eq!(size, (100, 50));
        assert!(at(20, 25).iter().all(|c| *c > 245) && at(80, 25)[0] > 235 && at(80, 25)[2] < 20, "{:?} {:?}", at(20, 25), at(80, 25));
        for format in [Format::Png, Format::Tiff, Format::Bmp] {
            assert_eq!(run(&[a.clone()], Into { format, size: None }, &Progress::default()).trouble, None, "{format:?}");
        }
        // Smaller, and in a folder most of Windows takes for another one.
        let odd = dir.0.join("odd.");
        std::fs::create_dir(folder::long(&odd)).unwrap();
        std::fs::copy(&a, folder::long(&odd.join("a.png"))).unwrap();
        for _ in 0..2 {
            let made = run(&[odd.join("a.png")], Into { format: Format::Png, size: Some(40) }, &Progress::default());
            assert!(made.trouble.is_none() && made.undo.is_some());
        }
        assert_eq!(std::fs::read_dir(folder::long(&odd)).unwrap().count(), 3);
        std::fs::remove_dir_all(folder::long(&odd)).unwrap();
        let (size, px) = seen(&dir.0.join("ছবি (2).png"));
        assert_eq!((size, px[3], px[399 * 4 + 3]), ((400, 200), 0, 255), "still see-through");
        assert_eq!(seen(&dir.0.join("ছবি.bmp")).1[..4], [255, 255, 255, 255]);
    }

    #[test]
    fn a_picture_is_turned_as_the_camera_was_held() {
        assert_eq!([1, 2, 3, 4, 5, 6, 7, 8, 9].map(turned), [0, 8, 2, 16, 9, 1, 11, 3, 0]);
        assert_eq!((fitted((4000, 3000), Some(1920)), fitted((800, 600), Some(1920)), fitted((3000, 1), Some(100)), fitted((9, 9), None)), ((1920, 1440), (800, 600), (100, 1), (9, 9)));
        assert_eq!([r"C:\a.HEIC", r"C:\a.txt", r"C:\jpg"].map(|p| Subject::of_one(Path::new(p))), [Some(Subject::Picture), None, None]);
    }
}
