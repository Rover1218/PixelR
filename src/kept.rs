// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Small files in the data folder beside the program, written whole or not
//! at all.

use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Where everything is kept: `data`, next to the program. A user can't keep
/// anything beside the one in Program Files; an administrator keeps it there.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = crate::setup::leaves() {
        return dir.join("data");
    }
    let exe = std::env::current_exe().unwrap_or_default();
    if crate::stand_in::is_it(&exe)
        && !crate::stand_in::is_alone()
        && let Some(own) = std::env::var_os("LOCALAPPDATA")
    {
        return PathBuf::from(own).join(r"PixelR\data");
    }
    exe.parent().map(Path::to_path_buf).unwrap_or_default().join("data")
}

/// What is in `file`; the default when there is none. One that can't be
/// understood is put aside as ".bad", never written over. An error means it
/// is there but can't be read now: then nothing may be saved in its place.
pub fn load<T: DeserializeOwned + Default>(file: &Path) -> io::Result<T> {
    let bytes = match std::fs::read(file) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        Err(e) => return Err(e),
    };
    match serde_json::from_slice(&bytes) {
        Ok(v) => Ok(v),
        Err(e) => {
            crate::log::debug(&format!("{} is damaged: {e}", file.display()));
            std::fs::rename(file, file.with_extension("bad"))?;
            Ok(T::default())
        }
    }
}

pub fn save<T: Serialize>(file: &Path, v: &T) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let new = file.with_extension("tmp");
    // On the disk itself before it takes the old one's place: with the power
    // gone in between, one of the two is whole.
    let mut f = std::fs::File::create(&new)?;
    io::Write::write_all(&mut f, &serde_json::to_vec(v)?)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&new, file)
}

/// Makes a link of the kind that needs no administrator, from `link` to the
/// folder `to`, without a console window on the user's screen.
#[cfg(test)]
pub fn link_folder(link: &Path, to: &Path) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let made = std::process::Command::new("cmd").creation_flags(CREATE_NO_WINDOW).args(["/c", "mklink", "/J"]).arg(link).arg(to).output().unwrap();
    assert!(made.status.success(), "{} wasn't made", link.display());
}

/// A folder of its own for one test, gone when it is dropped.
#[cfg(test)]
pub struct TestDir(pub PathBuf);

#[cfg(test)]
impl TestDir {
    pub fn new(name: &str) -> TestDir {
        let dir = std::env::temp_dir().join(format!("pixelr-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TestDir(dir)
    }
}

#[cfg(test)]
impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_saved_comes_back_and_a_damaged_file_is_kept() {
        let dir = TestDir::new("kept");
        let file = dir.0.join("deeper").join("a.json");
        assert_eq!(load::<Vec<String>>(&file).unwrap(), Vec::<String>::new());
        save(&file, &["চা", "b"]).unwrap();
        assert_eq!(load::<Vec<String>>(&file).unwrap(), ["চা", "b"]);
        std::fs::write(&file, "[\"cut o").unwrap();
        assert_eq!(load::<Vec<String>>(&file).unwrap(), Vec::<String>::new());
        assert_eq!(std::fs::read_to_string(file.with_extension("bad")).unwrap(), "[\"cut o");
    }

    #[test]
    fn a_file_that_cant_be_read_now_is_an_error_not_an_empty_one() {
        let dir = TestDir::new("unreadable");
        // A folder in its place can't be read as a file.
        assert!(load::<Vec<String>>(&dir.0).is_err());
    }
}
