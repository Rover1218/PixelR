// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The folders the user has pinned to the sidebar (kept in `data/pins.json`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Pins {
    folders: Vec<PathBuf>,
}

fn same(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

impl Pins {
    pub fn has(&self, folder: &Path) -> bool {
        self.folders.iter().any(|f| same(f, folder))
    }

    /// With this folder at the end, or without it.
    pub fn with(&self, folder: &Path, on: bool) -> Pins {
        let others = self.folders.iter().filter(|f| !same(f, folder)).cloned();
        Pins { folders: others.chain(on.then(|| folder.to_path_buf())).collect() }
    }

    pub fn all(&self) -> &[PathBuf] {
        &self.folders
    }
}

fn file() -> PathBuf {
    crate::kept::data_dir().join("pins.json")
}

pub fn load() -> Pins {
    crate::kept::load(&file()).unwrap_or_default()
}

/// Pins a folder, or no longer. What another window has done meanwhile stays.
pub fn set(folder: &Path, on: bool) -> std::io::Result<()> {
    set_in(&file(), folder, on)
}

fn set_in(file: &Path, folder: &Path, on: bool) -> std::io::Result<()> {
    // One that can't be read now isn't written over.
    let pins: Pins = crate::kept::load(file)?;
    crate::kept::save(file, &pins.with(folder, on))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    #[test]
    fn a_folder_is_pinned_once_and_taken_away_again() {
        let dir = TestDir::new("pins");
        let file = dir.0.join("pins.json");
        let (work, music) = (Path::new(r"C:\Work"), Path::new(r"D:\ছবি"));
        for (folder, on) in [(work, true), (music, true), (Path::new(r"c:\WORK"), true)] {
            set_in(&file, folder, on).unwrap();
        }
        let pins: Pins = crate::kept::load(&file).unwrap();
        assert_eq!(pins.all(), [music.to_path_buf(), PathBuf::from(r"c:\WORK")]);
        assert!(pins.has(work) && !pins.has(Path::new(r"C:\Wor")));
        set_in(&file, work, false).unwrap();
        assert_eq!(crate::kept::load::<Pins>(&file).unwrap().all(), [music.to_path_buf()]);
    }
}
