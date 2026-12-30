// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! A film or a sound into another format, with what Windows and the graphics
//! card bring along, in a process of its own: what a film holds comes from
//! anybody, and Windows' part for it keeps a graphics device (see `pdf.rs`).
//! It tells how far it is, line by line, and is simply ended to stop it.

use std::io::{self, BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use windows::Media::Core::MediaSource;
use windows::Media::MediaProperties::{AudioEncodingProperties, AudioEncodingQuality, ContainerEncodingProperties, MediaEncodingProfile, VideoEncodingProperties};
use windows::Media::Transcoding::{MediaTranscoder, TranscodeFailureReason};
use windows::Storage::StorageFile;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::core::{HSTRING, Result};
use windows_future::AsyncActionProgressHandler;

use crate::files::convert::{Format, Into, fitted};
use crate::files::foreign::Leash;

/// `pixelr --film <from> <to> <format> <size>` does one. `to` is there and empty.
pub const FILM: &str = "--film";
/// What stands before each line that is meant for us.
const MARK: &str = "PixelR film: ";
const DONE: &str = "done";

/// Makes `to`, an empty file that is ours, into what `from` is in the other
/// format. `far` hears how far it is, 0..=1, and answers whether to go on.
pub fn make(from: &Path, to: &Path, into: Into, mut far: impl FnMut(f32) -> bool) -> std::result::Result<(), String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // Whoever plays or works meanwhile goes first.
    const BELOW_NORMAL: u32 = 0x0000_4000;
    const LOOK: Duration = Duration::from_millis(150);
    let started = command(from, to, into).and_then(|mut c| c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL).spawn());
    let mut child = started.map_err(|e| e.to_string())?;
    let _leash = Leash::with(&child, None);
    let out = child.stdout.take().ok_or("it can't be heard")?;
    let (tell, told) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(io::Result::ok) {
            // In a test there may be something before it.
            if let Some(at) = line.find(MARK)
                && tell.send(line[at + MARK.len()..].to_string()).is_err()
            {
                break;
            }
        }
    });
    let mut at = 0.0;
    let end = loop {
        match told.recv_timeout(LOOK) {
            Ok(line) => match line.parse::<f32>() {
                Ok(part) => at = part.clamp(at, 1.0),
                Err(_) if line == DONE => break Ok(()),
                Err(_) => break Err(line),
            },
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break Err("Windows stopped in the middle of it.".into()),
        }
        if !far(at) {
            break Err(String::new());
        }
    };
    let _ = child.kill();
    // Only then is the file free again.
    let _ = child.wait();
    end
}

#[cfg(not(test))]
fn command(from: &Path, to: &Path, into: Into) -> io::Result<Command> {
    let mut c = Command::new(std::env::current_exe()?);
    c.arg(FILM).arg(from).arg(to).args([into.format.word().to_string(), into.size.unwrap_or(0).to_string()]);
    Ok(c)
}

/// In a test this program is the one with the tests: one of them does it.
#[cfg(test)]
fn command(from: &Path, to: &Path, into: Into) -> io::Result<Command> {
    let mut c = Command::new(std::env::current_exe()?);
    c.args(["--ignored", "--exact", "--nocapture", "render::film::tests::makes_one_for_another_test"]).env("PIXELR_FROM", from).env("PIXELR_TO", to).env("PIXELR_INTO", into.format.word()).env("PIXELR_SIZE", into.size.unwrap_or(0).to_string());
    Ok(c)
}

/// Does what `make` asked this process for, and ends it. None: it is here for
/// something else.
pub fn asked(args: &[String]) -> Option<()> {
    let [film, from, to, format, size] = args else { return None };
    if film != FILM {
        return None;
    }
    answer(Path::new(from), Path::new(to), Into { format: Format::of_word(format)?, size: size.parse().ok().filter(|s| *s > 0) })
}

fn say(words: &str) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "\n{MARK}{}", words.replace(['\r', '\n'], " ")).and_then(|()| out.flush());
}

fn answer(from: &Path, to: &Path, into: Into) -> ! {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let done = turn(from, to, into);
    say(match &done {
        Ok(()) => DONE,
        Err(why) => why,
    });
    // Nothing is asked to tidy up any more: see above.
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), u32::from(done.is_err()));
    }
    std::process::abort()
}

fn turn(from: &Path, to: &Path, into: Into) -> std::result::Result<(), String> {
    let plain = |e: windows::core::Error| if e.message().is_empty() { format!("Windows can't do it ({:08x}).", e.code().0) } else { e.message() };
    let source = StorageFile::GetFileFromPathAsync(&HSTRING::from(from)).and_then(|f| f.join()).map_err(plain)?;
    let target = StorageFile::GetFileFromPathAsync(&HSTRING::from(to)).and_then(|f| f.join()).map_err(plain)?;
    let is = MediaEncodingProfile::CreateFromFileAsync(&source).and_then(|p| p.join()).map_err(|_| "Windows can't read this file.".to_string())?;
    let is_film = matches!(into.format, Format::Mp4 | Format::Hevc);
    if !is_film && is.Audio().is_err() {
        return Err("There is no sound in it.".into());
    }
    let wanted = profile(&is, into).map_err(plain)?;
    let ready = MediaTranscoder::new().and_then(|t| {
        t.SetHardwareAccelerationEnabled(true)?;
        t.PrepareFileTranscodeAsync(&source, &target, &wanted)?.join()
    });
    let ready = ready.map_err(plain)?;
    if !ready.CanTranscode().map_err(plain)? {
        return Err(match ready.FailureReason() {
            Ok(TranscodeFailureReason::CodecNotFound) => "Windows has nothing on this PC that can do it.".into(),
            _ => "Windows can't make this out of it.".into(),
        });
    }
    let work = ready.TranscodeAsync().map_err(plain)?;
    let heard = AsyncActionProgressHandler::new(|_, part| {
        say(&format!("{:.4}", part / 100.0));
        Ok(())
    });
    let _ = work.SetProgress(&heard);
    work.join().map_err(plain)?;
    let (was, became) = (length(&source), length(&target));
    // One that is damaged somewhere may end there without a word. The sound of a
    // film may end long before its pictures.
    let least = if is_film || is.Video().is_err() { was * 95 } else { 0 };
    if (was > 0 && became == 0) || became * 100 < least {
        return Err("Only a part of it could be read.".into());
    }
    Ok(())
}

/// How long it plays, in Windows' units; 0 when nobody knows.
fn length(file: &StorageFile) -> i64 {
    let of = || -> Result<i64> {
        let s = MediaSource::CreateFromStorageFile(file)?;
        s.OpenAsync()?.join()?;
        s.Duration()?.Value().map(|d| d.duration)
    };
    of().unwrap_or(0)
}

/// What Windows is to make of something that is like `is`.
fn profile(is: &MediaEncodingProfile, into: Into) -> Result<MediaEncodingProfile> {
    let sound = is.Audio().ok();
    let number = |of: Result<u32>, usual: u32| of.ok().filter(|n| *n > 0).unwrap_or(usual);
    let (rate, channels) = sound.as_ref().map_or((48_000, 2), |s| (number(s.SampleRate(), 48_000), number(s.ChannelCount(), 2)));
    // What Windows' own can make: two channels at most, at one of two speeds.
    let (two, usual) = (channels.min(2), if rate == 44_100 { 44_100 } else { 48_000 });
    let kbits = |most: u32| into.size.map_or(most, |s| s.min(most)) * 1000;
    Ok(match into.format {
        Format::Mp3 => {
            let p = MediaEncodingProfile::CreateMp3(AudioEncodingQuality::High)?;
            p.SetAudio(&AudioEncodingProperties::CreateMp3(usual, 2, kbits(320))?)?;
            p
        }
        Format::M4a => {
            let p = MediaEncodingProfile::CreateM4a(AudioEncodingQuality::High)?;
            p.SetAudio(&AudioEncodingProperties::CreateAac(usual, two, kbits(192))?)?;
            p
        }
        Format::Flac | Format::Wav => {
            let deep = if sound.as_ref().is_some_and(|s| number(s.BitsPerSample(), 16) > 16) { 24 } else { 16 };
            if into.format == Format::Flac {
                let p = MediaEncodingProfile::CreateFlac(AudioEncodingQuality::High)?;
                p.SetAudio(&AudioEncodingProperties::CreateFlac(rate, channels, deep)?)?;
                p
            } else {
                let p = MediaEncodingProfile::CreateWav(AudioEncodingQuality::High)?;
                p.SetAudio(&AudioEncodingProperties::CreatePcm(rate, channels, deep)?)?;
                p
            }
        }
        _ => {
            let film = is.Video()?;
            let small = into.format == Format::Hevc;
            let (w, h) = fitted((film.Width()?, film.Height()?), into.size);
            // Films are made of squares of colour that are two pixels wide.
            let (w, h) = ((w / 2 * 2).max(2), (h / 2 * 2).max(2));
            let (n, of) = film.FrameRate().and_then(|r| Ok((r.Numerator()?, r.Denominator()?))).ok().filter(|r| r.0 > 0 && r.1 > 0).unwrap_or((30, 1));
            let v = if small { VideoEncodingProperties::CreateHevc()? } else { VideoEncodingProperties::CreateH264()? };
            v.SetWidth(w)?;
            v.SetHeight(h)?;
            v.FrameRate()?.SetNumerator(n)?;
            v.FrameRate()?.SetDenominator(of)?;
            if let Ok(shape) = film.PixelAspectRatio() {
                let _ = v.PixelAspectRatio().and_then(|to| to.SetNumerator(shape.Numerator()?.max(1)).and_then(|()| to.SetDenominator(shape.Denominator()?.max(1))));
            }
            v.SetBitrate(bits((w, h), f64::from(n) / f64::from(of), small, (number(film.Bitrate(), 0), film.Width()? * film.Height()?)))?;
            let p = MediaEncodingProfile::new()?;
            let box_ = ContainerEncodingProperties::new()?;
            box_.SetSubtype(&HSTRING::from("MPEG4"))?;
            p.SetContainer(&box_)?;
            p.SetVideo(&v)?;
            match sound {
                Some(_) => p.SetAudio(&AudioEncodingProperties::CreateAac(usual, two, 192_000)?)?,
                None => p.SetAudio(None)?,
            }
            p
        }
    })
}

/// How many bits a second are spent on the picture: enough that nobody sees it,
/// and never more than it had. `had`: those of the old one, and its pixels.
fn bits((w, h): (u32, u32), rate: f64, small: bool, had: (u32, u32)) -> u32 {
    const LEAST: f64 = 300_000.0;
    const MOST: f64 = 120_000_000.0;
    let pixels = f64::from(w) * f64::from(h);
    // Large pictures need less for each pixel, and more pictures less for each.
    let each = 0.13 * (1920.0 * 1080.0 / pixels).powf(0.25).min(1.6);
    let good = pixels * 30.0 * (rate / 30.0).powf(0.6) * each * if small { 0.55 } else { 1.0 };
    let had = f64::from(had.0) * (pixels / f64::from(had.1.max(1))).powf(0.8);
    let good = if had > 0.0 { good.min(had * if small { 0.7 } else { 1.0 }) } else { good };
    good.clamp(LEAST, MOST) as u32
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::kept::TestDir;
    use std::path::PathBuf;
    use windows::Foundation::TimeSpan;
    use windows::Media::Editing::{MediaClip, MediaComposition, MediaTrimmingPreference, VideoFramePrecision};
    use windows::Media::MediaProperties::VideoEncodingQuality;

    #[test]
    #[ignore = "only for the test that starts it"]
    fn makes_one_for_another_test() {
        let of = |name: &str| std::env::var(name).unwrap_or_default();
        let Some(format) = Format::of_word(&of("PIXELR_INTO")) else { return };
        answer(of("PIXELR_FROM").as_ref(), of("PIXELR_TO").as_ref(), Into { format, size: of("PIXELR_SIZE").parse().ok().filter(|s| *s > 0) });
    }

    /// Two seconds: red on the left, blue on the right. None: this Windows can't.
    pub fn film(dir: &Path) -> Option<PathBuf> {
        film_with(dir, "ছবি film.mp4", true)
    }

    fn film_with(dir: &Path, name: &str, has_sound: bool) -> Option<PathBuf> {
        const SECONDS: i64 = 2;
        let picture = dir.join("half.bmp");
        let (w, h) = (640i32, 360i32);
        let mut bmp = Vec::new();
        let bytes = (w * h * 4) as u32;
        bmp.extend(b"BM");
        [54 + bytes, 0, 54, 40].iter().for_each(|v| bmp.extend(v.to_le_bytes()));
        [w, -h].iter().for_each(|v| bmp.extend(v.to_le_bytes()));
        [1u16, 32].iter().for_each(|v| bmp.extend(v.to_le_bytes()));
        [0, bytes, 0, 0, 0, 0].iter().for_each(|v: &u32| bmp.extend(v.to_le_bytes()));
        (0..h).flat_map(|_| 0..w).for_each(|x| bmp.extend(if x < w / 2 { [0u8, 0, 220, 255] } else { [220, 0, 0, 255] }));
        std::fs::write(&picture, bmp).unwrap();
        let to = dir.join(name);
        std::fs::write(&to, b"").unwrap();
        let of = |p: &Path| StorageFile::GetFileFromPathAsync(&HSTRING::from(p))?.join();
        let made = || -> Result<bool> {
            let all = MediaComposition::new()?;
            all.Clips()?.Append(&MediaClip::CreateFromImageFileAsync(&of(&picture)?, TimeSpan { duration: SECONDS * 10_000_000 })?.join()?)?;
            let p = MediaEncodingProfile::CreateMp4(VideoEncodingQuality::HD720p)?;
            p.Video()?.SetWidth(w as u32)?;
            p.Video()?.SetHeight(h as u32)?;
            if !has_sound {
                p.SetAudio(None)?;
            }
            Ok(all.RenderToFileWithProfileAsync(&of(&to)?, MediaTrimmingPreference::Precise, &p)?.join()? == TranscodeFailureReason::None)
        };
        let made = made();
        std::fs::remove_file(&picture).unwrap();
        match made {
            Ok(true) => Some(to),
            other => { eprintln!("no films here: {other:?}"); None }
        }
    }

    /// How large it is, and its colour at two places across the middle.
    fn look(file: &Path) -> ((u32, u32), [[u8; 3]; 2]) {
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(file)).unwrap().join().unwrap();
        let is = MediaEncodingProfile::CreateFromFileAsync(&file).unwrap().join().unwrap();
        let size = (is.Video().unwrap().Width().unwrap(), is.Video().unwrap().Height().unwrap());
        let all = MediaComposition::new().unwrap();
        all.Clips().unwrap().Append(&MediaClip::CreateFromFileAsync(&file).unwrap().join().unwrap()).unwrap();
        let picture = all.GetThumbnailAsync(TimeSpan { duration: 5_000_000 }, 64, 0, VideoFramePrecision::NearestFrame).unwrap().join().unwrap();
        let (w, h, bgra) = crate::files::convert::tests::pixels(&picture);
        let at = |x: u32, y: u32| { let i = ((y * w + x) * 4) as usize; [bgra[i + 2], bgra[i + 1], bgra[i]] };
        (size, if w > h { [at(w / 4, h / 2), at(w * 3 / 4, h / 2)] } else { [at(w / 2, h / 4), at(w / 2, h * 3 / 4)] })
    }

    fn is_red(c: [u8; 3]) -> bool {
        c[0] > 150 && c[2] < 90
    }

    fn is_blue(c: [u8; 3]) -> bool {
        c[2] > 150 && c[0] < 90
    }

    fn empty(dir: &Path, name: &str) -> PathBuf {
        let to = dir.join(name);
        std::fs::write(&to, b"").unwrap();
        to
    }

    #[test]
    fn a_film_becomes_another_one_and_stays_what_it_shows() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let dir = TestDir::new("film");
        let Some(from) = film(&dir.0) else { return };
        let to = empty(&dir.0, "a.mp4.part");
        let mut far = Vec::new();
        make(&from, &to, Into { format: Format::Mp4, size: Some(320) }, |part| { far.push(part); true }).unwrap();
        let (size, [left, right]) = look(&to);
        assert_eq!(size, (320, 180));
        assert!(is_red(left) && is_blue(right), "{left:?} {right:?}");
        assert!(far.is_sorted() && far.iter().all(|p| (0.0..=1.0).contains(p)));

        assert_eq!(make(&from, &empty(&dir.0, "c.mp3.part"), Into { format: Format::Mp3, size: None }, |_| true), Ok(()));
        let silent = film_with(&dir.0, "silent.mp4", false).unwrap();
        assert_eq!(make(&silent, &empty(&dir.0, "d.mp3.part"), Into { format: Format::Mp3, size: None }, |_| true), Err("There is no sound in it.".into()));
        assert_eq!(make(&silent, &empty(&dir.0, "e.mp4.part"), Into { format: Format::Mp4, size: Some(320) }, |_| true), Ok(()));
        assert_eq!(make(&from, &empty(&dir.0, "stopped"), Into { format: Format::Mp4, size: None }, |_| false), Err(String::new()));
        assert!(length(&StorageFile::GetFileFromPathAsync(&HSTRING::from(to.as_path())).unwrap().join().unwrap()) > 19_000_000);

        // One that a phone filmed upright: it lies in the file, with a note.
        let mut bytes = std::fs::read(&from).unwrap();
        let track = bytes.windows(4).enumerate().filter(|(_, w)| *w == b"tkhd").map(|(i, _)| i + 4).find(|at| bytes[at + 76..at + 80] != [0; 4]).unwrap();
        for (i, v) in [0i32, 1 << 16, 0, -(1 << 16), 0, 0].into_iter().enumerate() {
            bytes[track + 40 + 4 * i..track + 44 + 4 * i].copy_from_slice(&v.to_be_bytes());
        }
        let upright = dir.0.join("upright.mp4");
        std::fs::write(&upright, bytes).unwrap();
        let was = look(&upright);
        let to = empty(&dir.0, "b.mp4.part");
        make(&upright, &to, Into { format: Format::Mp4, size: Some(320) }, |_| true).unwrap();
        let (_, [first, second]) = look(&to);
        assert_eq!((is_red(first), is_blue(second)), (is_red(was.1[0]), is_blue(was.1[1])), "the same side is up: {was:?} {first:?} {second:?}");
    }

    #[test]
    fn a_sound_becomes_each_other_kind() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let dir = TestDir::new("sound");
        let from = dir.0.join("a.wav");
        std::fs::write(&from, super::super::play::tests::silence()).unwrap();
        for (format, start) in [(Format::Mp3, &b""[..]), (Format::M4a, b""), (Format::Flac, b"fLaC"), (Format::Wav, b"RIFF")] {
            let to = empty(&dir.0, &format!("{format:?}.part"));
            match make(&from, &to, Into { format, size: None }, |_| true) {
                Ok(()) => {}
                // Some kinds of Windows come without them.
                Err(why) => { eprintln!("{format:?}: {why}"); continue }
            }
            let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(to.as_path())).unwrap().join().unwrap();
            assert!(MediaEncodingProfile::CreateFromFileAsync(&file).unwrap().join().unwrap().Audio().unwrap().SampleRate().unwrap() > 0, "{format:?}");
            assert!(std::fs::read(&to).unwrap().starts_with(start), "{format:?}");
            assert!(length(&file) > 19_000_000, "{format:?}: its length is known");
        }
    }

    #[test]
    fn what_is_no_film_is_said_to_be_none() {
        let dir = TestDir::new("no film");
        let from = dir.0.join("a.mp4");
        std::fs::write(&from, "nothing to see").unwrap();
        let to = empty(&dir.0, "b.part");
        let why = make(&from, &to, Into { format: Format::Mp4, size: None }, |_| true).unwrap_err();
        assert!(why.ends_with('.') && why.len() > 5, "{why}");
        // Nobody holds it any more.
        std::fs::remove_file(&to).unwrap();
        std::fs::remove_file(&from).unwrap();
    }

    #[test]
    fn a_film_gets_as_many_bits_as_it_needs_and_never_more_than_it_had() {
        let full = |had| bits((1920, 1080), 30.0, false, (had, 1920 * 1080));
        assert!((7_000_000..9_000_000).contains(&full(0)));
        assert_eq!(full(2_000_000), 2_000_000);
        assert!(bits((1920, 1080), 30.0, true, (0, 0)) < full(0) * 6 / 10);
        assert!(bits((1920, 1080), 60.0, false, (0, 0)) < full(0) * 2);
        assert!(bits((3840, 2160), 30.0, false, (0, 0)) < full(0) * 4);
        assert!(bits((1280, 720), 30.0, false, (2_000_000, 1920 * 1080)) < 2_000_000);
        assert_eq!(bits((2, 2), 1.0, false, (1, 4)), 300_000);
    }
}
