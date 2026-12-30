// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Plays a film or a piece of music with Windows' own player. The film is a
//! picture of its own over what the window draws. A file is only opened when
//! somebody presses Play, and let go of when they are done: while it is open
//! nobody could rename or delete it.

use std::path::Path;

use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::{Size, TimeSpan, TypedEventHandler};
use windows::Media::Core::MediaSource;
use windows::Media::Playback::{MediaPlaybackState, MediaPlayer, MediaPlayerFailedEventArgs};
use windows::Storage::StorageFile;
use windows::UI::Composition::{CompositionStretch, Compositor, SpriteVisual};
use windows::core::{HSTRING, IInspectable, Result};
use windows_core::Interface;

use crate::layout::RectF;

/// In a second.
const TICKS: f64 = 1e7;

/// How far it is.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Playing {
    /// In seconds; 0 in all: not known yet.
    pub at: f32,
    pub all: f32,
    pub on: bool,
    pub muted: bool,
}

pub struct Player {
    player: MediaPlayer,
    screen: Option<SpriteVisual>,
}

/// Opens it, on any thread: Windows takes a moment. `failed` is told when it
/// can't be played after all, `changed` when it begins or ends.
pub fn open(path: &Path, failed: impl Fn() + Send + Sync + 'static, changed: impl Fn() + Send + Sync + Clone + 'static) -> Result<Player> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
    let player = MediaPlayer::new()?;
    // Not by the keys of the keyboard, and not in Windows' own controls.
    player.CommandManager()?.SetIsEnabled(false)?;
    player.SetAutoPlay(true)?;
    player.MediaFailed(&TypedEventHandler::<MediaPlayer, MediaPlayerFailedEventArgs>::new(move |_, _| {
        failed();
        Ok(())
    }))?;
    let (opened, ended) = (changed.clone(), changed);
    player.MediaOpened(&TypedEventHandler::<MediaPlayer, IInspectable>::new(move |_, _| {
        opened();
        Ok(())
    }))?;
    player.MediaEnded(&TypedEventHandler::<MediaPlayer, IInspectable>::new(move |_, _| {
        ended();
        Ok(())
    }))?;
    player.SetSource(&MediaSource::CreateFromStorageFile(&file)?)?;
    Ok(Player { player, screen: None })
}

impl Player {
    /// Shows the film in `r`, over everything in `root`. In pixels.
    pub fn show(&mut self, c: &Compositor, root: &SpriteVisual, r: RectF) -> Result<()> {
        let screen = match &self.screen {
            Some(s) => s.clone(),
            None => {
                self.player.SetSurfaceSize(Size { Width: r.w, Height: r.h })?;
                let brush = c.CreateSurfaceBrushWithSurface(&self.player.GetSurface(c)?.CompositionSurface()?)?;
                brush.SetStretch(CompositionStretch::Uniform)?;
                let s = c.CreateSpriteVisual()?;
                s.SetBrush(&brush)?;
                root.Children()?.InsertAtTop(&s)?;
                self.screen.insert(s).clone()
            }
        };
        screen.SetOffset(Vector3 { x: r.x, y: r.y, z: 0.0 })?;
        screen.SetSize(Vector2 { x: r.w, y: r.h })
    }

    pub fn state(&self) -> Playing {
        let of = || -> Result<Playing> {
            let s = self.player.PlaybackSession()?;
            let seconds = |t: TimeSpan| (t.duration as f64 / TICKS) as f32;
            let on = matches!(s.PlaybackState()?, MediaPlaybackState::Playing | MediaPlaybackState::Buffering | MediaPlaybackState::Opening);
            Ok(Playing { at: seconds(s.Position()?), all: seconds(s.NaturalDuration()?), on, muted: self.player.IsMuted()? })
        };
        of().unwrap_or_default()
    }

    /// Goes on, or stands still.
    pub fn toggle(&self) -> Result<()> {
        let now = self.state();
        if now.on {
            return self.player.Pause();
        }
        if now.all > 0.0 && now.at >= now.all - 0.2 {
            // At its end: once more.
            self.seek(0.0)?;
        }
        self.player.Play()
    }

    /// To a part (0..=1) of the whole.
    pub fn seek(&self, part: f32) -> Result<()> {
        let all = self.state().all;
        self.player.PlaybackSession()?.SetPosition(TimeSpan { duration: (f64::from(all * part.clamp(0.0, 1.0)) * TICKS) as i64 })
    }

    pub fn mute(&self) -> Result<()> {
        self.player.SetIsMuted(!self.player.IsMuted()?)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        if let Some(s) = self.screen.take()
            && let Ok(all) = s.Parent().and_then(|p| p.Children())
        {
            let _ = all.Remove(&s);
        }
        // Only then is the file free again.
        let _ = self.player.SetSource(None::<&windows::Media::Playback::IMediaPlaybackSource>);
        let _ = self.player.cast::<windows::Foundation::IClosable>().and_then(|c| c.Close());
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::kept::TestDir;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, Instant};

    /// Two seconds of silence, as a WAV file.
    pub fn silence() -> Vec<u8> {
        const RATE: u32 = 8000;
        let data = vec![0x80u8; 2 * RATE as usize];
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + data.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        for v in [1u16, 1] {
            wav.extend(v.to_le_bytes());
        }
        wav.extend(RATE.to_le_bytes());
        wav.extend(RATE.to_le_bytes());
        for v in [1u16, 8] {
            wav.extend(v.to_le_bytes());
        }
        wav.extend(b"data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(data);
        wav
    }

    fn wait(what: &str, done: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(15);
        while !done() {
            assert!(Instant::now() < end, "never: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_sound_is_played_stopped_and_its_file_is_free_again() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let dir = TestDir::new("play");
        let file = dir.0.join("ছবি.wav");
        std::fs::write(&file, silence()).unwrap();
        let (failed, changed) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
        let count = |n: &Arc<AtomicU32>| { let n = n.clone(); move || drop(n.fetch_add(1, Ordering::Relaxed)) };
        let p = match open(&file, count(&failed), count(&changed)) {
            Ok(p) => p,
            // Some kinds of Windows come without a player.
            Err(e) => return eprintln!("no player here: {}", e.code().0),
        };
        p.mute().unwrap();
        wait("it is open", || changed.load(Ordering::Relaxed) > 0 || failed.load(Ordering::Relaxed) > 0);
        assert_eq!(failed.load(Ordering::Relaxed), 0);
        wait("its length is known", || (1.9..2.1).contains(&p.state().all));
        assert!(p.state().muted);
        wait("it goes on", || p.state().at > 0.1);
        p.toggle().unwrap();
        wait("it stands still", || !p.state().on);
        p.seek(0.5).unwrap();
        wait("it is in the middle", || (0.9..1.2).contains(&p.state().at));
        drop(p);
        wait("the file is free", || std::fs::rename(&file, dir.0.join("b.wav")).is_ok());

        let not = dir.0.join("not.mp4");
        std::fs::write(&not, "no film at all").unwrap();
        let _p = open(&not, count(&failed), count(&changed)).unwrap();
        wait("it is said that it can't be played", || failed.load(Ordering::Relaxed) > 0);
    }
}
