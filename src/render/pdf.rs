// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The pages of a PDF as pictures, drawn by Windows itself, in a process of its
//! own: what a PDF holds comes from anybody, and Windows' part for it keeps a
//! graphics device that some drivers never let go of when a program ends
//! (Intel's waited for ever, on 2026-12-30). That process ends the hard way.

use std::io::{self, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::Duration;

use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Foundation::IClosable;
use windows::Storage::FileAccessMode;
use windows::Storage::Streams::{IRandomAccessStream, InMemoryRandomAccessStream};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Imaging::CLSID_WICBmpEncoder;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, IStream};
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::System::WinRT::{CreateRandomAccessStreamOnFile, CreateStreamOverRandomAccessStream};
use windows::core::{HSTRING, Interface, Result};

use super::image::Pixels;
use crate::files::foreign::Leash;

/// The longest side of a page, in units of the screen.
const MOST: f32 = 3000.0;
/// The same in pixels, on a screen where everything is as large as can be.
#[cfg(test)]
const MOST_PX: u32 = 3 * MOST as u32;

/// `pixelr --page <file> <page> <width>` draws one into its output.
pub const PAGE: &str = "--page";
/// What stands before it there.
const MARK: &[u8] = b"\nPixelR page:";
/// How long one may take, and how much memory.
const LONGEST: Duration = Duration::from_secs(20);
const MEMORY: usize = 1 << 30;

/// Page `at`, counted from 0, at least `px` wide, and how many there are. Takes a
/// moment. The file isn't held afterwards.
pub fn page(path: &Path, at: usize, px: u32) -> io::Result<(usize, Pixels)> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut child = command(path, at, px)?.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW).spawn()?;
    // It goes when this program goes, and takes only so much.
    let _leash = Leash::with(&child, Some(MEMORY));
    let out = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let (tell, told) = channel();
    std::thread::spawn(move || {
        let mut all = Vec::new();
        let read = out.take(super::image::MOST_BYTES as u64 + 4096).read_to_end(&mut all);
        let _ = tell.send(read.map(|_| all));
    });
    let all = told.recv_timeout(LONGEST).map_err(|_| io::ErrorKind::TimedOut);
    let _ = child.kill();
    let _ = child.wait();
    unpacked(all??).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// The page out of what that process wrote.
fn unpacked(mut all: Vec<u8>) -> Option<(usize, Pixels)> {
    let from = all.windows(MARK.len()).position(|w| w == MARK)? + MARK.len();
    let number = |i: usize| Some(u32::from_le_bytes(all.get(from + 4 * i..from + 4 * i + 4)?.try_into().ok()?));
    let (n, w, h) = (number(0)?, number(1)?, number(2)?);
    let bytes = super::image::bytes_of(w, h)?;
    let mut bgra = all.split_off(from + 12);
    // Something of the program may stand behind it.
    (bgra.len() >= bytes).then(|| bgra.truncate(bytes))?;
    Some((n as usize, Pixels { w, h, bgra }))
}

#[cfg(not(test))]
fn command(path: &Path, at: usize, px: u32) -> io::Result<Command> {
    let mut c = Command::new(std::env::current_exe()?);
    c.arg(PAGE).arg(path).args([at.to_string(), px.to_string()]);
    Ok(c)
}

/// In a test this program is the one with the tests: one of them does it.
#[cfg(test)]
fn command(path: &Path, at: usize, px: u32) -> io::Result<Command> {
    let mut c = Command::new(std::env::current_exe()?);
    c.args(["--ignored", "--exact", "--nocapture", "render::pdf::tests::draws_one_for_another_test"]).env("PIXELR_PAGE", path).env("PIXELR_AT", at.to_string()).env("PIXELR_PX", px.to_string());
    Ok(c)
}

/// Does what `page` asked this process for, and ends it. None: it is here for
/// something else.
pub fn asked(args: &[String]) -> Option<()> {
    let [page, path, at, px] = args else { return None };
    if page != PAGE {
        return None;
    }
    answer(Path::new(path), at.parse().ok()?, px.parse().ok()?)
}

fn answer(path: &Path, at: usize, px: u32) -> ! {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let done = drawn(path, at, px).map_err(io::Error::other).and_then(|(n, p)| {
        let mut out = io::stdout().lock();
        out.write_all(MARK)?;
        [n as u32, p.w, p.h].iter().try_for_each(|v| out.write_all(&v.to_le_bytes()))?;
        out.write_all(&p.bgra)?;
        out.flush()
    });
    // Nothing is asked to tidy up any more: see above.
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), u32::from(done.is_err()));
    }
    std::process::abort()
}

fn drawn(path: &Path, at: usize, px: u32) -> Result<(usize, Pixels)> {
    // SAFETY: plain calls on objects that live until the end.
    let file: IRandomAccessStream = unsafe { CreateRandomAccessStreamOnFile(&HSTRING::from(path), FileAccessMode::Read.0 as u32)? };
    let page = draw(&file, at, px);
    // Whoever looks at a file has to be able to delete it, too.
    let _ = file.cast::<IClosable>().and_then(|f| f.Close());
    page
}

/// How large a page is drawn: `px` wide, but no side longer than `MOST`.
fn fitting((w, h): (f32, f32), px: f32) -> Option<(f32, f32)> {
    let can = w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0;
    can.then(|| {
        let k = (px / w).min(MOST / h).min(MOST / w);
        (w * k, h * k)
    })
}

fn draw(file: &IRandomAccessStream, at: usize, px: u32) -> Result<(usize, Pixels)> {
    let all = PdfDocument::LoadFromStreamAsync(file)?.join()?;
    let page = all.GetPage(at as u32)?;
    let size = page.Size()?;
    // A page can have any shape: one that is very high would take gigabytes.
    let (w, h) = fitting((size.Width, size.Height), px as f32).ok_or(E_INVALIDARG)?;
    let how = PdfPageRenderOptions::new()?;
    how.SetDestinationWidth(w.ceil().max(1.0) as u32)?;
    how.SetDestinationHeight(h.ceil().max(1.0) as u32)?;
    // Quicker than packing it only to unpack it again.
    how.SetBitmapEncoderId(CLSID_WICBmpEncoder)?;
    let out = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&out, &how)?.join()?;
    let _ = page.Close();
    out.Seek(0)?;
    // SAFETY: as above.
    let picture: IStream = unsafe { CreateStreamOverRandomAccessStream(&out)? };
    Ok((all.PageCount()? as usize, super::image::decoded(&picture)?))
}

/// A PDF of the test's own: as many pages as there are texts, each A5 upright.
#[cfg(test)]
pub fn made_up(texts: &[&str]) -> Vec<u8> {
    made_with(texts, (420, 595))
}

#[cfg(test)]
fn made_with(texts: &[&str], (w, h): (u32, u32)) -> Vec<u8> {
    let n = texts.len();
    let mut parts = vec!["<< /Type /Catalog /Pages 2 0 R >>".to_string(), format!("<< /Type /Pages /Count {n} /Kids [{}] >>", (0..n).map(|i| format!("{} 0 R", 4 + 2 * i)).collect::<Vec<_>>().join(" ")), "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into()];
    for (i, t) in texts.iter().enumerate() {
        let draws = format!("0.2 0.3 0.9 rg 40 500 340 40 re f BT 0 g /F1 24 Tf 40 440 Td ({t}) Tj ET");
        parts.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>", 5 + 2 * i));
        parts.push(format!("<< /Length {} >>\nstream\n{draws}\nendstream", draws.len()));
    }
    let mut out = "%PDF-1.4\n".to_string();
    let mut at = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        at.push(out.len());
        out += &format!("{} 0 obj\n{part}\nendobj\n", i + 1);
    }
    let table = out.len();
    out += &format!("xref\n0 {}\n0000000000 65535 f \n", parts.len() + 1);
    at.iter().for_each(|a| out += &format!("{a:010} 00000 n \n"));
    out += &format!("trailer << /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n", parts.len() + 1);
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    /// The other end of `page` in a test.
    #[test]
    #[ignore = "started by other tests"]
    fn draws_one_for_another_test() {
        let of = |name: &str| std::env::var_os(name).unwrap();
        let number = |name: &str| of(name).to_str().unwrap().parse::<u32>().unwrap();
        answer(Path::new(&of("PIXELR_PAGE")), number("PIXELR_AT") as usize, number("PIXELR_PX"));
    }

    #[test]
    fn this_program_never_loads_windows_part_for_it() {
        let dir = TestDir::new("pdf apart");
        let file = dir.0.join("a.pdf");
        std::fs::write(&file, made_up(&["x"])).unwrap();
        page(&file, 0, 200).unwrap();
        let there = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(windows::core::w!("Windows.Data.Pdf.dll")) };
        assert!(there.is_err(), "some drivers never let this process end then");
    }

    #[test]
    fn what_comes_back_is_looked_at_closely() {
        let of = |n: u32, w: u32, h: u32, rest: usize| unpacked([b"running 1 test".as_slice(), MARK, &n.to_le_bytes(), &w.to_le_bytes(), &h.to_le_bytes(), &vec![7; rest]].concat());
        assert_eq!(of(3, 2, 1, 9), Some((3, Pixels { w: 2, h: 1, bgra: vec![7; 8] })));
        assert_eq!((of(3, 2, 1, 7), of(1, u32::MAX, u32::MAX, 16), of(1, 0, 5, 0)), (None, None, None));
        assert_eq!((unpacked(Vec::new()), unpacked(MARK.to_vec())), (None, None));
    }

    #[test]
    fn windows_draws_the_pages_and_lets_go_of_the_file() {
        let dir = TestDir::new("pdf");
        let file = dir.0.join("Letter & more.pdf");
        std::fs::write(&file, made_up(&["One", "Two", "Three"])).unwrap();
        let (n, first) = page(&file, 0, 300).unwrap();
        // As much larger as everything is on this screen.
        assert!(n == 3 && (300..=900).contains(&first.w), "{n} pages, {} wide", first.w);
        assert!((first.h as f32 / first.w as f32 - 595.0 / 420.0).abs() < 0.01, "it keeps its shape");
        // White paper with the blue bar on it.
        let at = |p: &Pixels, x: u32, y: u32| { let i = ((y * p.w / 300 * p.w + x * p.w / 300) * 4) as usize; [p.bgra[i], p.bgra[i + 1], p.bgra[i + 2], p.bgra[i + 3]] };
        assert_eq!(at(&first, 5, 5), [255; 4]);
        assert!(at(&first, 150, 54)[0] > 200 && at(&first, 150, 54)[2] < 90, "{:?}", at(&first, 150, 54));
        assert_ne!(page(&file, 2, 300).unwrap().1, first, "another page");
        assert!(page(&file, 3, 300).is_err(), "there is no such page");
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn a_page_of_any_shape_takes_only_so_much_memory() {
        let dir = TestDir::new("odd pdf");
        for (i, shape) in [(1, 14_000), (14_000, 1), (3, 14_000), (14_000, 14_000)].into_iter().enumerate() {
            let file = dir.0.join(format!("{i}.pdf"));
            std::fs::write(&file, made_with(&["x"], shape)).unwrap();
            if let Ok((_, p)) = page(&file, 0, 1000) {
                assert!(p.w.max(p.h) <= MOST_PX && p.bgra.len() == (p.w * p.h * 4) as usize, "{shape:?}: {} x {}", p.w, p.h);
            }
        }
        assert!(fitting((420.0, 595.0), 1000.0).is_some_and(|(w, h)| (w - 1000.0).abs() < 0.1 && (h - 1416.7).abs() < 0.1));
        assert_eq!((fitting((1.0, 14_000.0), 1000.0).map(|s| s.1), fitting((0.0, 5.0), 9.0), fitting((f32::NAN, 5.0), 9.0), fitting((5.0, f32::INFINITY), 9.0)), (Some(MOST), None, None, None));
    }

    #[test]
    fn what_is_no_pdf_is_said_to_be_none() {
        let dir = TestDir::new("no pdf");
        let file = dir.0.join("x.pdf");
        std::fs::write(&file, b"not a page in it").unwrap();
        assert!(page(&file, 0, 300).is_err() && page(&dir.0.join("none.pdf"), 0, 300).is_err());
        std::fs::remove_file(&file).unwrap();
    }
}
