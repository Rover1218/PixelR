// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The files that were opened last and the folders something was put into, for
//! Home and for "Copy to…" (kept in `data/recent.json`, only on this PC).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// So many are kept: more than are shown, as some are gone by then.
const FILES: usize = 40;
const FOLDERS: usize = 20;

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Recent {
    /// The last one first.
    pub files: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
}

fn same(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

/// With these in front, each only once.
fn first(new: &[PathBuf], old: &[PathBuf], most: usize) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = Vec::new();
    for p in new.iter().chain(old) {
        if !all.iter().any(|a| same(a, p)) {
            all.push(p.clone());
        }
    }
    all.truncate(most);
    all
}

impl Recent {
    pub fn with(&self, files: &[PathBuf], folders: &[PathBuf]) -> Recent {
        Recent { files: first(files, &self.files, FILES), folders: first(folders, &self.folders, FOLDERS) }
    }

    /// Only what is still there. A drive that sleeps is woken by that, so not on
    /// the window's thread.
    fn there(self) -> Recent {
        let is_there = |p: &PathBuf| p.is_absolute() && std::fs::symlink_metadata(super::folder::long(p)).is_ok();
        Recent { files: self.files.into_iter().filter(is_there).collect(), folders: self.folders.into_iter().filter(is_there).collect() }
    }
}

fn file() -> PathBuf {
    crate::kept::data_dir().join("recent.json")
}

/// What is still there of it.
pub fn load() -> Recent {
    crate::kept::load::<Recent>(&file()).unwrap_or_default().there()
}

/// Remembers these. What another window has noted meanwhile stays.
pub fn note(files: &[PathBuf], folders: &[PathBuf]) {
    if let Err(e) = note_in(&file(), files, folders) {
        crate::log::debug(&format!("what was opened isn't remembered: {e}"));
    }
}

fn note_in(file: &Path, files: &[PathBuf], folders: &[PathBuf]) -> std::io::Result<()> {
    let now: Recent = crate::kept::load(file)?;
    let new = now.with(files, folders);
    if new == now { Ok(()) } else { crate::kept::save(file, &new) }
}

/// All of it is forgotten.
pub fn forget() -> std::io::Result<()> {
    crate::kept::save(&file(), &Recent::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    #[test]
    fn the_last_one_comes_first_and_each_only_once() {
        let dir = TestDir::new("recent");
        let file = dir.0.join("recent.json");
        let p = |n: &str| dir.0.join(n);
        for n in ["a.txt", "b.txt", "A.TXT", "c.txt"] {
            note_in(&file, &[p(n)], &[p("in")]).unwrap();
        }
        let all: Recent = crate::kept::load(&file).unwrap();
        assert_eq!((all.files.clone(), all.folders.clone()), (vec![p("c.txt"), p("A.TXT"), p("b.txt")], vec![p("in")]));
        std::fs::write(p("b.txt"), "x").unwrap();
        let there = all.there();
        assert_eq!((there.files, there.folders), (vec![p("b.txt")], vec![]), "what is gone isn't offered");
        let many: Vec<PathBuf> = (0..90).map(|i| p(&format!("{i}"))).collect();
        let full = Recent::default().with(&many, &many);
        assert_eq!((full.files.len(), full.folders.len(), full.files[0].clone()), (FILES, FOLDERS, many[0].clone()));
    }
}
