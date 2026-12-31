// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Searches that are kept in the sidebar (in `data/searches.json`).

use std::path::{Path, PathBuf};

/// Before the text of one, where the sidebar has a path.
const MARK: &str = "search:";

/// So many are kept: more nobody would look through.
const MOST: usize = 30;

pub fn path_of(text: &str) -> PathBuf {
    format!("{MARK}{text}").into()
}

/// What is searched for, when this is no folder but a kept search.
pub fn text_of(path: &Path) -> Option<&str> {
    path.to_str()?.strip_prefix(MARK)
}

fn file() -> PathBuf {
    crate::kept::data_dir().join("searches.json")
}

pub fn load() -> Vec<String> {
    crate::kept::load(&file()).unwrap_or_default()
}

/// Keeps one, or no longer. What another window has done meanwhile stays.
pub fn set(text: &str, on: bool) -> std::io::Result<Vec<String>> {
    set_in(&file(), text, on)
}

fn set_in(file: &Path, text: &str, on: bool) -> std::io::Result<Vec<String>> {
    let old: Vec<String> = crate::kept::load(file)?;
    let mut all: Vec<String> = old.into_iter().filter(|t| t != text).chain(on.then(|| text.to_string())).collect();
    let more = all.len().saturating_sub(MOST);
    all.drain(..more);
    crate::kept::save(file, &all)?;
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    #[test]
    fn a_search_is_kept_once_and_forgotten_again() {
        let dir = TestDir::new("searches");
        let file = dir.0.join("searches.json");
        for t in ["*.pdf date:week", "ছবি", "*.pdf date:week"] {
            set_in(&file, t, true).unwrap();
        }
        assert_eq!(crate::kept::load::<Vec<String>>(&file).unwrap(), ["ছবি", "*.pdf date:week"]);
        assert_eq!(set_in(&file, "ছবি", false).unwrap(), ["*.pdf date:week"]);
        for i in 0..40 {
            set_in(&file, &i.to_string(), true).unwrap();
        }
        assert_eq!(crate::kept::load::<Vec<String>>(&file).unwrap().len(), MOST);
        assert_eq!(text_of(&path_of("a b")), Some("a b"));
        assert_eq!(text_of(Path::new(r"C:\search:x")), None);
    }
}
