// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Turns pictures by a quarter, without losing anything. A JPG and a TIFF only get
//! another note how they are to be held, so all else in them stays what it is. A
//! PNG and a BMP are written anew, pixel by pixel; what a PNG has beside its
//! picture goes along, and one that has something we don't know is left alone.
//! The new one takes the old one's place only when it is whole.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_UNABLE_TO_MOVE_REPLACEMENT, ERROR_UNABLE_TO_MOVE_REPLACEMENT_2, ERROR_UNABLE_TO_REMOVE_REPLACED, GENERIC_READ};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Storage::FileSystem::{REPLACE_FILE_FLAGS, ReplaceFileW};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{GUID, HSTRING, PCWSTR};

use super::archive::Progress;
use super::convert::{self, Format, Into};
use super::ops::{Done, Undo};
use super::{bin, folder};

/// How it is to be held after one more quarter. The numbers are Exif's: 1 is
/// upright, 6 is to be turned to the right, 3 is upside down, 8 to the left;
/// the others are the same as in a mirror.
fn after(held: u16, right: bool) -> u16 {
    const ROUNDS: [[u16; 4]; 2] = [[1, 6, 3, 8], [2, 7, 4, 5]];
    let step = if right { 1 } else { 3 };
    ROUNDS.iter().find_map(|r| r.iter().position(|h| *h == held).map(|i| r[(i + step) % 4])).unwrap_or(if right { 6 } else { 8 })
}

/// Turns all of them, one after the other.
pub fn run(files: &[PathBuf], right: bool, progress: &Progress) -> Done {
    progress.total.store(files.len() as u64, Ordering::Relaxed);
    let (mut turned, mut failed) = (Vec::new(), Vec::new());
    for file in files {
        if progress.stop.load(Ordering::Relaxed) {
            break;
        }
        match one(file, right) {
            Ok(()) => turned.push(file.clone()),
            Err(why) => failed.push((file, why)),
        }
        progress.done.fetch_add(1, Ordering::Relaxed);
    }
    let trouble = failed.first().map(|(file, why)| {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        if failed.len() == 1 { format!("“{name}” wasn't turned: {why}") } else { format!("{} pictures weren't turned. The first is “{name}”: {why}", failed.len()) }
    });
    Done { whole: !progress.stop.load(Ordering::Relaxed), undo: (!turned.is_empty()).then_some(Undo::Turn(turned, right)), trouble }
}

fn one(file: &Path, right: bool) -> Result<(), String> {
    let old = std::fs::read(folder::long(file)).map_err(|e| e.to_string())?;
    // What it is says the file itself, not its name.
    let new = match &old[..] {
        [0xFF, 0xD8, ..] => held_so(&old, |held| after(held, right)),
        // Also one with several pages: this is about the first.
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => noted(&old, |held| after(held, right)),
        [0x89, b'P', b'N', b'G', ..] => png_turned(file, &old, right),
        [b'B', b'M', ..] => bmp_turned(file, &old, right),
        _ => Err("PixelR can't turn this kind of picture.".into()),
    }?;
    put_in_place(file, &new).map_err(|e| e.to_string())
}

/// Beside it first, whole and on the disk; then it takes its place, with the
/// rights and all else that belongs to the file.
fn put_in_place(file: &Path, new: &[u8]) -> std::io::Result<()> {
    /// Virus scanners keep a new file open for a moment.
    const PATIENCE: Duration = Duration::from_secs(5);
    let is_there = |p: &Path| std::fs::symlink_metadata(folder::long(p)).is_ok();
    if std::fs::metadata(folder::long(file))?.permissions().readonly() {
        return Err(std::io::Error::other("It is write-protected."));
    }
    // A short name: with the picture's own in it, it could be too long.
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let long = |p: &Path| HSTRING::from(folder::long(p).as_path());
    let (part, mut out) = loop {
        let part = file.with_file_name(format!(".pixelr-turn-{}-{}.part", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        match std::fs::File::create_new(folder::long(&part)) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            other => break (part, other?),
        }
    };
    let written = out.write_all(new).and_then(|()| out.sync_all());
    drop(out);
    if let Err(e) = written {
        // Half a picture, and ours.
        let _ = std::fs::remove_file(folder::long(&part));
        return Err(e);
    }
    let until = Instant::now() + PATIENCE;
    loop {
        // SAFETY: a plain call on texts that live until its end. Windows may have
        // got only half way before: then the place is free, and only a name is missing.
        let done = if is_there(file) { unsafe { ReplaceFileW(&long(file), &long(&part), PCWSTR::null(), REPLACE_FILE_FLAGS(0), None, None) } } else { bin::move_there(&part, file) };
        let Err(e) = done else { return Ok(()) };
        let is_busy = [ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_UNABLE_TO_REMOVE_REPLACED, ERROR_UNABLE_TO_MOVE_REPLACEMENT, ERROR_UNABLE_TO_MOVE_REPLACEMENT_2].iter().any(|w| e.code() == w.to_hresult());
        if is_busy && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        if is_there(file) {
            let _ = std::fs::remove_file(folder::long(&part));
            return Err(e.into());
        }
        // It is the only one there is: it stays, and it is said what it is called.
        return Err(std::io::Error::other(format!("{} It is called “{}” now.", e.message(), part.file_name().unwrap_or_default().to_string_lossy())));
    }
}

/// The kinds of pixels that come out as they went in: up to 8 bits for each colour.
const PLAIN: [GUID; 20] = [
    GUID_WICPixelFormat1bppIndexed, GUID_WICPixelFormat2bppIndexed, GUID_WICPixelFormat4bppIndexed, GUID_WICPixelFormat8bppIndexed, GUID_WICPixelFormatBlackWhite, GUID_WICPixelFormat2bppGray, GUID_WICPixelFormat4bppGray,
    GUID_WICPixelFormat8bppGray, GUID_WICPixelFormat16bppBGR555, GUID_WICPixelFormat16bppBGR565, GUID_WICPixelFormat16bppBGRA5551, GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat24bppRGB, GUID_WICPixelFormat32bppBGR,
    GUID_WICPixelFormat32bppBGRA, GUID_WICPixelFormat32bppPBGRA, GUID_WICPixelFormat32bppRGB, GUID_WICPixelFormat32bppRGBA, GUID_WICPixelFormat32bppPRGBA, GUID_WICPixelFormat8bppAlpha,
];

/// The picture written anew in `format`, held as is said.
fn pixels_turned(file: &Path, format: Format, held: u16) -> Result<Vec<u8>, String> {
    let look = || -> windows::core::Result<GUID> {
        // SAFETY: plain calls on objects that live until the end.
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            wic.CreateDecoderFromFilename(&HSTRING::from(folder::long(file).as_path()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?.GetPixelFormat()
        }
    };
    if !PLAIN.contains(&look().map_err(|e| e.message())?) {
        return Err("Its colours are finer than PixelR can write.".into());
    }
    convert::written(file, Into { format, size: None }, |_| held).map_err(|e| e.message())
}

const MORE_IN_IT: &str = "There is something in it that would be lost.";

fn bmp_turned(file: &Path, old: &[u8], right: bool) -> Result<Vec<u8>, String> {
    // The newest kind can have a colour profile, which has no place in ours.
    let has_profile = old.get(14..18).is_some_and(|n| u32::from_le_bytes([n[0], n[1], n[2], n[3]]) >= 124) && old.get(70..74).is_some_and(|k| k == b"DEBM" || k == b"KNIL");
    if has_profile { Err(MORE_IN_IT.into()) } else { pixels_turned(file, Format::Bmp, after(1, right)) }
}

const PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// The parts of a PNG: what each is, and what is in it.
fn parts_of(png: &[u8]) -> Option<Vec<([u8; 4], &[u8])>> {
    let mut rest = png.strip_prefix(&PNG)?;
    let mut all = Vec::new();
    while !rest.is_empty() {
        let len = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let kind: [u8; 4] = rest.get(4..8)?.try_into().ok()?;
        all.push((kind, rest.get(8..len.checked_add(8)?)?));
        // Its sum is behind it.
        rest = rest.get(len.checked_add(12)?..)?;
        if &kind == b"IEND" {
            break;
        }
    }
    (all.first()?.0 == *b"IHDR" && all.last()?.0 == *b"IEND").then_some(all)
}

fn part(kind: [u8; 4], bytes: &[u8]) -> Vec<u8> {
    let mut sum = flate2::Crc::new();
    sum.update(&kind);
    sum.update(bytes);
    [&(bytes.len() as u32).to_be_bytes()[..], &kind, bytes, &sum.sum().to_be_bytes()].concat()
}

/// Its pixels turned, and all it says beside them as it was.
fn png_turned(file: &Path, old: &[u8], right: bool) -> Result<Vec<u8>, String> {
    const BAD: &str = "It is damaged.";
    let parts = parts_of(old).ok_or(BAD)?;
    let is_grey = parts[0].1.get(9).is_some_and(|colours| colours & 2 == 0);
    let mut held = 1;
    let mut kept = Vec::new();
    for (kind, bytes) in &parts {
        match kind {
            // The picture itself, and hints for how to store its colours.
            b"IHDR" | b"PLTE" | b"tRNS" | b"IDAT" | b"IEND" | b"sBIT" | b"bKGD" | b"hIST" => {}
            b"acTL" => return Err("It moves, and would stand still then.".into()),
            // Such a profile is for greys, and ours are colours.
            b"iCCP" if is_grey => return Err(MORE_IN_IT.into()),
            // How a camera was held is part of the pixels from now on.
            b"eXIf" => kept.push(part(*kind, &noted(bytes, |h| {
                held = h;
                1
            })?)),
            // So many dots a metre across, and down.
            b"pHYs" if bytes.len() == 9 => kept.push(part(*kind, &[&bytes[4..8], &bytes[..4], &bytes[8..]].concat())),
            b"tEXt" | b"iTXt" | b"zTXt" | b"tIME" | b"iCCP" | b"cHRM" | b"gAMA" | b"sRGB" | b"cICP" => kept.push(part(*kind, bytes)),
            _ => return Err(MORE_IN_IT.into()),
        }
    }
    let new = pixels_turned(file, Format::Png, after(held, right))?;
    let parts = parts_of(&new).ok_or(BAD)?;
    let of = |kinds: &[&[u8; 4]]| parts.iter().filter(|p| kinds.contains(&&p.0)).flat_map(|(kind, bytes)| part(*kind, bytes)).collect::<Vec<u8>>();
    Ok([&PNG[..], &of(&[b"IHDR"]), &kept.concat(), &of(&[b"PLTE", b"tRNS", b"IDAT", b"IEND"])].concat())
}

/// A JPG whose note how it is to be held is another one. All else stays, byte
/// for byte.
fn held_so(jpg: &[u8], how: impl Fn(u16) -> u16) -> Result<Vec<u8>, String> {
    const BAD: &str = "It is damaged.";
    const EXIF: &[u8] = b"Exif\0\0";
    const APP1: u8 = 0xE1;
    let mut at = 2;
    // Where a note of our own would go: behind the one that says it is a JPG.
    let mut room = 2;
    loop {
        let head = jpg.get(at..at + 4).ok_or(BAD)?;
        // Before a mark there may be more of these.
        if head[0] == 0xFF && head[1] == 0xFF {
            at += 1;
            continue;
        }
        let len = usize::from(u16::from_be_bytes([head[2], head[3]]));
        if head[0] != 0xFF || len < 2 {
            return Err(BAD.into());
        }
        // The picture itself begins, or it is no such part at all: no note until here.
        if head[1] == 0xDA || !(0xC0..=0xFE).contains(&head[1]) {
            let note = [&[0xFF, APP1][..], &(2 + EXIF.len() as u16 + 26).to_be_bytes(), EXIF, b"MM\0\x2A\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01", &how(1).to_be_bytes(), &[0; 6]].concat();
            return Ok([&jpg[..room], &note, &jpg[room..]].concat());
        }
        let part = jpg.get(at + 4..at + 2 + len).ok_or(BAD)?;
        if head[1] == APP1 && let Some(tiff) = part.strip_prefix(EXIF) {
            let new = noted(tiff, &how)?;
            let len = u16::try_from(2 + EXIF.len() + new.len()).map_err(|_| "There is no room in it for that note.")?;
            return Ok([&jpg[..at + 2], &len.to_be_bytes(), EXIF, &new, &jpg[at + 2 + usize::from(u16::from_be_bytes([head[2], head[3]]))..]].concat());
        }
        at += 2 + len;
        if head[1] == 0xE0 {
            room = at;
        }
    }
}

/// What a camera has noted, with another number for how it was held.
fn noted(tiff: &[u8], mut how: impl FnMut(u16) -> u16) -> Result<Vec<u8>, String> {
    const BAD: &str = "Its notes are damaged.";
    const HELD: u16 = 0x0112;
    const ONE: usize = 12;
    let small = match tiff.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return Err(BAD.into()),
    };
    let two = |at: usize| tiff.get(at..at + 2).map(|b| if small { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) }).ok_or(BAD);
    let four = |at: usize| tiff.get(at..at + 4).map(|b| if small { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) } as usize).ok_or(BAD);
    let as_two = |v: u16| if small { v.to_le_bytes() } else { v.to_be_bytes() };
    let as_four = |v: u32| if small { v.to_le_bytes() } else { v.to_be_bytes() };
    let list = four(4)?;
    let n = usize::from(two(list)?);
    let end = list + 2 + n * ONE;
    // The list, and where the next one is.
    let all = tiff.get(list + 2..end + 4).ok_or(BAD)?;
    let mut new = tiff.to_vec();
    if let Some(i) = (0..n).find(|i| two(list + 2 + i * ONE) == Ok(HELD)) {
        let at = list + 2 + i * ONE + 8;
        new.get_mut(at..at + 2).ok_or(BAD)?.copy_from_slice(&as_two(how(two(at)?)));
        return Ok(new);
    }
    // It has none: the list goes to the end with one more in it, in order. All
    // else stays where it is, as the numbers in the list say where that is.
    let before = (0..n).take_while(|i| two(list + 2 + i * ONE).is_ok_and(|tag| tag < HELD)).count() * ONE;
    if new.len() % 2 == 1 {
        new.push(0);
    }
    let at = u32::try_from(new.len()).map_err(|_| "It is too large.")?;
    new[4..8].copy_from_slice(&as_four(at));
    new.extend(as_two(n as u16 + 1));
    new.extend(&all[..before]);
    new.extend([&as_two(HELD)[..], &as_two(3), &as_four(1), &as_two(how(1)), &[0, 0]].concat());
    new.extend(&all[before..]);
    Ok(new)
}

#[cfg(test)]
mod tests {
    use super::super::convert::tests::{com, made, seen};
    use super::*;
    use crate::kept::TestDir;

    #[test]
    fn four_quarters_are_a_whole_round() {
        for held in 1..=8 {
            assert_eq!((0..4).fold(held, |h, _| after(h, true)), held);
            assert_eq!(after(after(held, true), false), held);
        }
        assert_eq!(([1, 6, 3, 8].map(|h| after(h, true)), after(2, true), after(0, true), after(99, false)), ([6, 3, 8, 1], 7, 6, 8));
    }

    /// Red at the left and blue at the right, 40 x 20.
    fn two_halves(file: &Path, format: Format) {
        made(file, format, (40, 20), |x, _| if x < 20 { [0, 0, 255, 255] } else { [255, 0, 0, 255] });
    }

    /// How it looks to somebody: with the camera's note followed.
    fn looks(file: &Path) -> ((u32, u32), [bool; 2]) {
        looks_in(file, file.parent().unwrap())
    }

    fn looks_in(file: &Path, dir: &Path) -> ((u32, u32), [bool; 2]) {
        let png = dir.join("as it looks");
        std::fs::write(&png, convert::written(file, Into { format: Format::Png, size: None }, |h| h).unwrap()).unwrap();
        let ((w, h), px) = seen(&png);
        let is_red = |x: u32, y: u32| { let p = &px[((y * w + x) * 4) as usize..][..3]; p[2] > 180 && p[0] < 80 };
        ((w, h), [is_red(3, 3), is_red(w - 4, h - 4)])
    }

    #[test]
    fn a_jpg_keeps_its_pixels_and_is_held_another_way() {
        com();
        let dir = TestDir::new("turn jpg");
        let file = dir.0.join("ছবি.jpg");
        // Written by Windows from a PNG, without notes of a camera.
        two_halves(&dir.0.join("a.png"), Format::Png);
        std::fs::write(&file, convert::written(&dir.0.join("a.png"), Into { format: Format::Jpg, size: None }, |h| h).unwrap()).unwrap();
        let first = std::fs::read(&file).unwrap();
        assert_eq!(looks(&file), ((40, 20), [true, false]));
        let done = run(&[file.clone()], true, &Progress::default());
        assert_eq!((done.trouble, done.undo), (None, Some(Undo::Turn(vec![file.clone()], true))));
        // To the right: what was left is on top now.
        assert_eq!(looks(&file), ((20, 40), [true, false]));
        let once = std::fs::read(&file).unwrap();
        assert!(once.len() < first.len() + 64 && once.ends_with(&first[first.len() - 200..]), "the picture itself is the same");
        run(&[file.clone()], true, &Progress::default());
        assert_eq!(looks(&file), ((40, 20), [false, true]), "upside down");
        run(&[file.clone()], false, &Progress::default());
        assert_eq!(std::fs::read(&file).unwrap(), once, "back to the last byte");
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().contains(".part")).count(), 0);
    }

    #[test]
    fn a_camera_that_says_much_but_not_how_it_was_held_gets_that_too() {
        // Two entries, 0x010F and 0x0132, and a text one of them leads to.
        let tiff = b"II\x2A\0\x08\0\0\0\x02\0\x0F\x01\x02\0\x04\0\0\0abc\0\x32\x01\x02\0\x06\0\0\0\x26\0\0\0\0\0\0\0hello\0".to_vec();
        let new = noted(&tiff, |h| after(h, true)).unwrap();
        assert_eq!(new[8..tiff.len()], tiff[8..], "all else is where it was");
        let at = u32::from_le_bytes(new[4..8].try_into().unwrap()) as usize;
        assert_eq!(at, tiff.len());
        let tags: Vec<u16> = (0..3).map(|i| u16::from_le_bytes(new[at + 2 + i * 12..][..2].try_into().unwrap())).collect();
        assert_eq!((new[at], tags, new[at + 2 + 12 + 8]), (3, vec![0x010F, 0x0112, 0x0132], 6));
        // Once it is there, only that number is another one.
        let again = noted(&new, |h| after(h, true)).unwrap();
        assert_eq!((again.len(), again[at + 2 + 12 + 8]), (new.len(), 3));
        assert!(noted(b"II\x2A\0\xFF\xFF\0\0", |h| h).is_err() && noted(b"", |h| h).is_err());
        assert!(held_so(&[0xFF, 0xD8, 0xFF], |h| h).is_err());
    }

    /// Puts these parts into a PNG, behind its first one.
    fn with_parts(file: &Path, more: &[([u8; 4], &[u8])]) {
        let old = std::fs::read(file).unwrap();
        let first = 8 + 12 + 13;
        std::fs::write(file, [&old[..first], &more.iter().flat_map(|(k, b)| part(*k, b)).collect::<Vec<u8>>(), &old[first..]].concat()).unwrap();
    }

    #[test]
    fn what_a_png_says_beside_its_picture_stays() {
        com();
        let dir = TestDir::new("turn said");
        let file = dir.0.join("a.png");
        two_halves(&file, Format::Png);
        // Without what Windows has written itself.
        let plain: Vec<u8> = parts_of(&std::fs::read(&file).unwrap()).unwrap().into_iter().filter(|p| [*b"IHDR", *b"IDAT", *b"IEND"].contains(&p.0)).flat_map(|(k, b)| part(k, b)).collect();
        std::fs::write(&file, [&PNG[..], &plain].concat()).unwrap();
        let exif = b"MM\0\x2A\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x03\0\0\0\0\0\0";
        with_parts(&file, &[(*b"tEXt", b"Author\0Me"), (*b"pHYs", &[0, 0, 0, 1, 0, 0, 0, 2, 1]), (*b"eXIf", exif)]);
        assert_eq!(run(&[file.clone()], true, &Progress::default()).trouble, None);
        let new = std::fs::read(&file).unwrap();
        let of = |kind: &[u8; 4]| parts_of(&new).unwrap().into_iter().find(|p| p.0 == *kind).map(|p| p.1.to_vec());
        assert_eq!((of(b"tEXt").unwrap(), of(b"pHYs").unwrap()), (b"Author\0Me".to_vec(), vec![0, 0, 0, 2, 0, 0, 0, 1, 1]));
        // It was upside down by its note: that and the quarter are in its pixels now.
        assert_eq!(of(b"eXIf").unwrap()[19], 1);
        assert_eq!(looks(&file), ((20, 40), [false, true]));
    }

    #[test]
    fn a_picture_that_would_lose_something_is_left_alone() {
        com();
        let dir = TestDir::new("turn not");
        for (name, kind, why) in [("moves.png", *b"acTL", "stand still"), ("more.png", *b"prVt", "would be lost")] {
            let file = dir.0.join(name);
            two_halves(&file, Format::Png);
            with_parts(&file, &[(kind, &[0, 0, 0, 2, 0, 0, 0, 0])]);
            let before = std::fs::read(&file).unwrap();
            let done = run(&[file.clone()], true, &Progress::default());
            assert!(done.trouble.as_ref().is_some_and(|t| t.contains(why)) && done.undo.is_none(), "{done:?}");
            assert!(std::fs::read(&file).unwrap() == before);
        }
        // Cut off anywhere it is only damaged.
        let file = dir.0.join("cut.png");
        two_halves(&file, Format::Png);
        let whole = std::fs::read(&file).unwrap();
        assert!((0..whole.len()).all(|n| parts_of(&whole[..n]).is_none()) && parts_of(&whole).is_some());
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 3, "nothing lies beside them");
    }

    #[test]
    fn a_tiff_is_only_told_how_to_be_held_and_a_long_name_is_no_trouble() {
        com();
        let dir = TestDir::new("turn tiff");
        let file = dir.0.join(format!("{}.tiff", "n".repeat(240)));
        two_halves(&file, Format::Tiff);
        let old = std::fs::read(&file).unwrap();
        assert_eq!(run(&[file.clone()], true, &Progress::default()).trouble, None);
        let new = std::fs::read(&file).unwrap();
        assert!(new[8..old.len()] == old[8..], "all it had is where it was");
        assert_eq!(looks_in(&file, &dir.0), ((20, 40), [true, false]));
        run(&[file.clone()], false, &Progress::default());
        assert_eq!(looks_in(&file, &dir.0), ((40, 20), [true, false]));
        let bmp = dir.0.join("a.bmp");
        two_halves(&bmp, Format::Bmp);
        assert_eq!(run(&[bmp.clone()], false, &Progress::default()).trouble, None);
        assert_eq!(looks_in(&bmp, &dir.0), ((20, 40), [false, true]));
    }

    #[test]
    fn a_png_is_the_same_again_when_it_is_turned_back() {
        com();
        let dir = TestDir::new("turn png");
        let (file, other) = (dir.0.join("a.png"), dir.0.join("b.gif"));
        made(&file, Format::Png, (30, 10), |x, y| [x as u8 * 8, y as u8 * 20, 7, if x > 20 { 90 } else { 255 }]);
        std::fs::write(&other, "no picture").unwrap();
        let first = seen(&file);
        let done = run(&[file.clone(), other.clone()], false, &Progress::default());
        let trouble = done.trouble.unwrap();
        assert!(trouble.starts_with("“b.gif” wasn't turned"), "{trouble}");
        assert_eq!((seen(&file).0, done.undo), ((10, 30), Some(Undo::Turn(vec![file.clone()], false))));
        run(&[file.clone()], true, &Progress::default());
        assert_eq!(seen(&file), first);
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "no picture");
        // One that is held is left as it is, and nothing lies beside it.
        let mut locked = std::fs::metadata(&file).unwrap().permissions();
        locked.set_readonly(true);
        std::fs::set_permissions(&file, locked.clone()).unwrap();
        assert!(run(&[file.clone()], true, &Progress::default()).trouble.unwrap().contains("write-protected"));
        #[allow(clippy::permissions_set_readonly_false)]
        locked.set_readonly(false);
        std::fs::set_permissions(&file, locked).unwrap();
        assert_eq!((seen(&file), std::fs::read_dir(&dir.0).unwrap().count()), (first, 2));
    }
}
