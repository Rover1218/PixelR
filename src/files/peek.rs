// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What a file looks like inside, for the preview beside the list: a picture,
//! its first lines, or what is in an archive.

use std::io::Read;
use std::path::{Path, PathBuf};

use super::archive;
use super::code::{self, Piece};
use super::folder::ending;
use super::kinds::Genre;
use crate::render::image::{Pixels, thumbnail};
use crate::render::pdf;
use crate::signed;
use crate::taskmgr::words;

/// Lines and letters that are shown at most.
const LINES: usize = 4000;
const LETTERS: usize = 400;
/// Only so much of a file is read.
const BYTES: u64 = 512 * 1024;
const PICTURE_PX: i32 = 720;
/// Letters on a page are small: it is drawn larger than it shows.
const PAGE_PX: u32 = 1000;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Peek {
    pub path: PathBuf,
    pub name: String,
    /// A line about it: what it is, how large, from when.
    pub facts: Vec<String>,
    pub lines: Vec<String>,
    /// What of the lines has a colour, where it is code.
    pub colours: Vec<Vec<Piece>>,
    /// Which page of how many the picture shows, counted from 0.
    pub pages: Option<(usize, usize)>,
    /// It can be played.
    pub plays: bool,
}

/// Looks into a file, away from the window.
pub fn look(path: &Path) -> (Peek, Option<Pixels>) {
    let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    let plays = matches!(Genre::of(&name, path.is_dir()), Genre::Video | Genre::Music);
    let mut peek = Peek { path: path.into(), name, plays, ..Peek::default() };
    let Ok(m) = std::fs::metadata(path) else { return (peek, None) };
    if m.is_dir() {
        let n = std::fs::read_dir(path).map_or(0, Iterator::count);
        peek.facts.push(words::count(n, "item", "items"));
        return (peek, thumbnail(&path.display().to_string(), PICTURE_PX / 4).ok());
    }
    use std::os::windows::fs::MetadataExt;
    peek.facts.extend([words::size(m.len()), words::when(m.last_write_time() as i64)]);
    if archive::is_archive(path) {
        match archive::list(path, None) {
            Ok(items) => {
                peek.facts.push(words::count(items.len(), "thing in it", "things in it"));
                peek.lines = items.iter().take(LINES).map(|i| i.name.clone()).collect();
            }
            Err(why) => peek.facts.push(why.words()),
        }
        return (peek, None);
    }
    let picture = || thumbnail(&path.display().to_string(), PICTURE_PX).ok();
    if signed::is_program(&peek.name) {
        peek.facts.extend(Some(signed::of(path).words()).filter(|w| !w.is_empty()));
    }
    // What is surely no text isn't read for it.
    if peek.plays {
        return (peek, picture());
    }
    if ending(&peek.name).eq_ignore_ascii_case("pdf") {
        return match pdf::page(path, 0, PAGE_PX) {
            Ok((n, first)) => (Peek { pages: Some((0, n)), ..peek }, Some(first)),
            // With a password, or damaged: what other programs make of it.
            Err(_) => (peek, picture()),
        };
    }
    let never = ["jpg", "jpeg", "png", "gif", "webp", "bmp", "heic", "avif", "mp4", "mkv", "mov", "avi", "mp3", "flac", "wav", "pdf", "exe", "dll", "docx", "xlsx", "pptx", "psd", "ttf", "otf"];
    if never.contains(&ending(&peek.name).to_lowercase().as_str()) {
        return (peek, picture());
    }
    let mut start = Vec::new();
    if std::fs::File::open(path).and_then(|f| f.take(BYTES).read_to_end(&mut start)).is_ok()
        && let Some(text) = as_text(&start, m.len() <= BYTES)
    {
        peek.lines = text.lines().take(LINES).map(|l| l.replace('\t', "    ").chars().filter(|c| !c.is_control()).take(LETTERS).collect()).collect();
        if let Some(l) = code::language(&peek.name) {
            peek.colours = code::paint(&peek.lines, l);
        }
        return (peek, None);
    }
    (peek, picture())
}

/// Another page of a PDF that is looked at.
pub fn page(path: &Path, at: usize) -> Option<Pixels> {
    pdf::page(path, at, PAGE_PX).ok().map(|p| p.1)
}

/// The bytes as text, if they are some: UTF-8, or UTF-16 with its mark. When
/// they aren't the `whole` file, the last letter may be cut.
fn as_text(bytes: &[u8], whole: bool) -> Option<String> {
    let wide = |big: bool| {
        let all: Vec<u16> = bytes[2..].chunks_exact(2).map(|b| if big { u16::from_be_bytes([b[0], b[1]]) } else { u16::from_le_bytes([b[0], b[1]]) }).collect();
        Some(String::from_utf16_lossy(&all))
    };
    match bytes {
        [] => None,
        [0xFF, 0xFE, ..] => wide(false),
        [0xFE, 0xFF, ..] => wide(true),
        _ if bytes.contains(&0) => None,
        _ => match std::str::from_utf8(bytes) {
            Ok(t) => Some(t.trim_start_matches('\u{feff}').to_string()),
            // Cut in the middle of a letter at the end is all right.
            Err(e) if !whole && e.error_len().is_none() => Some(String::from_utf8_lossy(&bytes[..e.valid_up_to()]).into_owned()),
            // An older encoding: its plain letters can still be read.
            Err(_) if bytes.iter().filter(|b| **b < 9 || (14..32).contains(*b)).count() == 0 => Some(bytes.iter().map(|b| *b as char).collect()),
            Err(_) => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    #[test]
    fn text_is_known_by_what_is_in_it() {
        assert_eq!(as_text("চিঠি\nb".as_bytes(), true).as_deref(), Some("চিঠি\nb"));
        let cut = "aaচ".as_bytes();
        assert_eq!(as_text(&cut[..cut.len() - 1], false).as_deref(), Some("aa"));
        assert_eq!(as_text(&[0xFF, 0xFE, b'h', 0, b'i', 0], true).as_deref(), Some("hi"));
        assert_eq!(as_text(b"caf\xE9", true).as_deref(), Some("café"));
        assert_eq!((as_text(&[1, 2, 0, 4], true), as_text(&[0x89, 0x01, 0x02], true), as_text(&[], true)), (None, None, None));
    }

    #[test]
    fn a_program_says_who_has_signed_it() {
        let notepad = Path::new(&crate::taskmgr::sys::windows_dir()).join(r"System32\notepad.exe");
        assert!(look(&notepad).0.facts.iter().any(|f| f.starts_with("Signed by") && f.contains("Microsoft")));
        assert!(look(&std::env::current_exe().unwrap()).0.facts.contains(&"Not signed".to_string()));
    }

    #[test]
    fn a_pdf_shows_its_pages() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let dir = TestDir::new("peek pdf");
        let file = dir.0.join("Bill.PDF");
        std::fs::write(&file, crate::render::pdf::made_up(&["One", "Two"])).unwrap();
        let (peek, first) = look(&file);
        assert_eq!(peek.pages, Some((0, 2)));
        assert!(first.is_some() && page(&file, 1).is_some_and(|two| Some(two) != first) && page(&file, 2).is_none());
        std::fs::write(&file, "no page").unwrap();
        assert_eq!(look(&file).0.pages, None);
    }

    #[test]
    fn a_file_shows_its_lines_and_an_archive_its_names() {
        let dir = TestDir::new("peek");
        let text = dir.0.join("a.rs");
        std::fs::write(&text, "fn main() {\n\tone();\n}\n").unwrap();
        let (peek, picture) = look(&text);
        assert_eq!((peek.lines, picture), (vec!["fn main() {".to_string(), "    one();".into(), "}".into()], None));
        assert!(peek.colours.len() == 3 && !peek.colours[0].is_empty(), "it is code");
        std::fs::write(dir.0.join("b.txt"), "fn main").unwrap();
        assert!(look(&dir.0.join("b.txt")).0.colours.is_empty(), "and that isn't");
        std::fs::remove_file(dir.0.join("b.txt")).unwrap();
        let made = archive::pack(&[text], &dir.0, &archive::Plan::new("x", archive::Kind::Zip), &archive::Progress::default()).unwrap();
        assert_eq!(look(&made).0.lines, ["a.rs"]);
        assert_eq!(look(&dir.0).0.facts, ["2 items"]);
        assert!(look(&dir.0.join("none")).0.facts.is_empty());
    }
}
