// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Several pictures become one PDF, a page for each: every page is as wide as
//! A4 and has the shape of its picture. The PDF is new, and whole or not at all.

use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use super::archive::{Progress, unused};
use super::convert::{self, Format, Into};
use super::folder;

/// A4 in points, of which 72 are an inch.
const SHORT: f64 = 595.0;
const LONG: f64 = 842.0;
/// What A4 takes at 300 dots an inch: more no printer shows.
const MOST: u32 = 3508;

/// How large a JPG is, and whether it is in colours.
fn shape(jpg: &[u8]) -> Option<(u16, u16, bool)> {
    let mut at = 2;
    loop {
        let head = jpg.get(at..at + 4)?;
        if head[0] != 0xFF {
            return None;
        }
        let two = |i: usize| jpg.get(at + i..at + i + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
        // Where a picture's sizes are, whichever way it is squeezed.
        if matches!(head[1], 0xC0..=0xC3) {
            return Some((two(7)?, two(5)?, *jpg.get(at + 9)? == 3));
        }
        at += 2 + usize::from(two(2)?);
    }
}

/// Counts what it writes: a PDF ends with a list of where everything is.
struct Out<W: Write> {
    to: W,
    at: u64,
    /// Where each part begins, in the order of their numbers.
    parts: Vec<u64>,
}

impl<W: Write> Out<W> {
    fn put(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.at += bytes.len() as u64;
        self.to.write_all(bytes)
    }

    fn part(&mut self, about: &str, stream: Option<&[u8]>) -> std::io::Result<()> {
        self.parts.push(self.at);
        let n = self.parts.len();
        self.put(format!("{n} 0 obj\n{about}\n").as_bytes())?;
        if let Some(bytes) = stream {
            self.put(b"stream\n")?;
            self.put(bytes)?;
            self.put(b"\nendstream\n")?;
        }
        self.put(b"endobj\n")
    }
}

/// Makes it beside the first picture. None: it was stopped.
pub fn make(pictures: &[PathBuf], progress: &Progress) -> Result<Option<PathBuf>, String> {
    let first = pictures.first().ok_or("There is no picture.")?;
    let dir = first.parent().unwrap_or(Path::new(""));
    let stem = first.file_stem().unwrap_or_default().to_string_lossy();
    progress.total.store(pictures.len() as u64, Ordering::Relaxed);
    let part = dir.join(format!(".pixelr-pdf-{}.part", std::process::id()));
    let made = write(&part, pictures, progress);
    let leave = || drop(std::fs::remove_file(folder::long(&part)));
    match made {
        Ok(true) => {
            let to = unused(dir, &stem, ".pdf");
            if super::archive::renamed(&folder::long(&part), &folder::long(&to), std::time::Duration::from_secs(5)) {
                return Ok(Some(to));
            }
            leave();
            Err("The PDF couldn't get its name.".into())
        }
        Ok(false) => {
            leave();
            Ok(None)
        }
        Err(why) => {
            leave();
            Err(why)
        }
    }
}

fn write(part: &Path, pictures: &[PathBuf], progress: &Progress) -> Result<bool, String> {
    let file = std::fs::File::create(folder::long(part)).map_err(|e| e.to_string())?;
    let mut out = Out { to: BufWriter::new(file), at: 0, parts: Vec::new() };
    let plain = |e: std::io::Error| e.to_string();
    out.put(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n").map_err(plain)?;
    let pages = (0..pictures.len()).map(|i| format!("{} 0 R", 3 + 3 * i)).collect::<Vec<_>>().join(" ");
    out.part("<< /Type /Catalog /Pages 2 0 R >>", None).map_err(plain)?;
    out.part(&format!("<< /Type /Pages /Count {} /Kids [{pages}] >>", pictures.len()), None).map_err(plain)?;
    for (i, picture) in pictures.iter().enumerate() {
        if progress.stop.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let said = |why: String| format!("“{}”: {why}", picture.file_name().unwrap_or_default().to_string_lossy());
        let jpg = convert::written(picture, Into { format: Format::Jpg, size: Some(MOST) }, |held| held).map_err(|e| said(e.message()))?;
        let (w, h, colours) = shape(&jpg).ok_or_else(|| said("It can't be read.".into()))?;
        let wide = if w > h { LONG } else { SHORT };
        let high = wide * f64::from(h) / f64::from(w.max(1));
        let draws = format!("q {wide:.2} 0 0 {high:.2} 0 0 cm /P Do Q");
        let n = 3 + 3 * i;
        let page = format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {wide:.2} {high:.2}] /Contents {} 0 R /Resources << /XObject << /P {} 0 R >> >> >>", n + 1, n + 2);
        let colours = if colours { "DeviceRGB" } else { "DeviceGray" };
        out.part(&page, None).map_err(plain)?;
        out.part(&format!("<< /Length {} >>", draws.len()), Some(draws.as_bytes())).map_err(plain)?;
        out.part(&format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /{colours} /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>", jpg.len()), Some(&jpg)).map_err(plain)?;
        progress.done.fetch_add(1, Ordering::Relaxed);
    }
    let (list, n) = (out.at, out.parts.len() + 1);
    let places: String = out.parts.iter().map(|at| format!("{at:010} 00000 n \n")).collect();
    out.put(format!("xref\n0 {n}\n0000000000 65535 f \n{places}trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{list}\n%%EOF\n").as_bytes()).map_err(plain)?;
    out.to.into_inner().map_err(|e| e.to_string())?.sync_all().map_err(plain)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::super::convert::tests::{com, made};
    use super::*;
    use crate::kept::TestDir;

    #[test]
    fn each_picture_is_a_page_and_every_part_is_where_the_list_says() {
        com();
        let dir = TestDir::new("one pdf");
        let (a, b) = (dir.0.join("ছবি.png"), dir.0.join("b.bmp"));
        made(&a, Format::Png, (300, 200), |x, _| [x as u8, 90, 200, 255]);
        made(&b, Format::Bmp, (100, 400), |_, y| [10, y as u8, 60, 255]);
        std::fs::write(dir.0.join("ছবি.pdf"), "mine").unwrap();
        let made = make(&[a.clone(), b.clone()], &Progress::default()).unwrap().unwrap();
        assert_eq!(made, dir.0.join("ছবি (2).pdf"));
        let pdf = std::fs::read(&made).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Count 2 /Kids [3 0 R 6 0 R]") && text.contains("/MediaBox [0 0 842.00 561.33]") && text.contains("/MediaBox [0 0 595.00 2380.00]"));
        // The list at the end leads to each part.
        let tail = String::from_utf8_lossy(&pdf[pdf.len() - 400..]).into_owned();
        let list: usize = tail.split("startxref\n").nth(1).unwrap().lines().next().unwrap().parse().unwrap();
        assert!(pdf[list..].starts_with(b"xref\n0 9\n"));
        let places = String::from_utf8_lossy(&pdf[list..]).into_owned();
        for (i, line) in places.lines().skip(3).take(8).enumerate() {
            let at: usize = line[..10].parse().unwrap();
            assert!(pdf[at..].starts_with(format!("{} 0 obj\n", i + 1).as_bytes()), "{i}");
        }
        assert_eq!(std::fs::read_to_string(dir.0.join("ছবি.pdf")).unwrap(), "mine");
    }

    #[test]
    fn nothing_half_is_left_when_it_fails_or_is_stopped() {
        com();
        let dir = TestDir::new("no pdf");
        let (good, bad) = (dir.0.join("a.png"), dir.0.join("b.png"));
        made(&good, Format::Png, (20, 20), |_, _| [1, 2, 3, 255]);
        std::fs::write(&bad, "no picture").unwrap();
        assert!(make(&[good.clone(), bad], &Progress::default()).unwrap_err().contains("b.png"));
        let stopped = Progress::default();
        stopped.stop.store(true, Ordering::Relaxed);
        assert_eq!(make(&[good], &stopped), Ok(None));
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 2);
    }
}
