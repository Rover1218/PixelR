// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Small files in the data folder beside the program, written whole or not
//! at all.

use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
use windows::core::PCWSTR;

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
    save_bytes(file, &serde_json::to_vec(v)?)
}

pub fn save_bytes(file: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // With its whole name: `a.json` and `a.key` may be written at the same moment.
    let mut new = file.as_os_str().to_owned();
    new.push(".tmp");
    let new = PathBuf::from(new);
    // On the disk itself before it takes the old one's place: with the power
    // gone in between, one of the two is whole.
    let mut f = std::fs::File::create(&new)?;
    io::Write::write_all(&mut f, bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&new, file)
}

/// Has Windows turn some bytes into others.
fn turned(bytes: &[u8], how: impl FnOnce(&CRYPT_INTEGER_BLOB, &mut CRYPT_INTEGER_BLOB) -> windows::core::Result<()>) -> Option<Vec<u8>> {
    let from = CRYPT_INTEGER_BLOB { cbData: u32::try_from(bytes.len()).ok()?, pbData: bytes.as_ptr().cast_mut() };
    let mut to = CRYPT_INTEGER_BLOB::default();
    how(&from, &mut to).ok()?;
    if to.pbData.is_null() {
        return None;
    }
    // SAFETY: Windows made room for so many bytes; they are copied before it
    // gets that back.
    unsafe {
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(to.pbData.cast())));
        Some(out)
    }
}

/// A secret as it may lie on the drive: only this user of this PC can read it
/// again.
pub fn sealed(secret: &str) -> Option<String> {
    let out = turned(secret.as_bytes(), |from, to| unsafe { CryptProtectData(from, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, to) })?;
    Some(out.iter().map(|b| format!("{b:02x}")).collect())
}

/// None: somebody else's, from another PC, or damaged.
pub fn unsealed(text: &str) -> Option<String> {
    let bytes = (0..text.len()).step_by(2).map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok()).collect::<Option<Vec<u8>>>()?;
    let out = turned(&bytes, |from, to| unsafe { CryptUnprotectData(from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, to) })?;
    String::from_utf8(out).ok()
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

    /// `a.json` and `a.key` at the same moment: each is written beside itself.
    #[test]
    fn two_files_of_one_name_dont_get_into_each_others_way() {
        let dir = TestDir::new("kept two");
        std::thread::scope(|s| {
            for end in ["json", "key"] {
                let file = dir.0.join("a").with_extension(end);
                s.spawn(move || {
                    for i in 0..60 {
                        let text = format!("{end} {i} ").repeat(400);
                        save_bytes(&file, text.as_bytes()).unwrap();
                        assert!(std::fs::read_to_string(&file).unwrap() == text, "{end} {i}");
                    }
                });
            }
        });
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 2, "nothing else stays");
    }

    #[test]
    fn a_secret_is_read_again_and_stands_nowhere() {
        let kept = sealed("7K2M-9QXD-4TRB-HW3E").unwrap();
        assert!(!kept.contains("7K2M") && kept != sealed("7K2M-9QXD-4TRB-HW3E").unwrap_or_default(), "never the same twice");
        assert_eq!(unsealed(&kept).as_deref(), Some("7K2M-9QXD-4TRB-HW3E"));
        let mut damaged = kept.clone();
        damaged.replace_range(kept.len() - 2.., if kept.ends_with("00") { "01" } else { "00" });
        for wrong in ["", "7", "zz", "ছবি", "0011", &damaged] {
            assert_eq!(unsealed(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_file_that_cant_be_read_now_is_an_error_not_an_empty_one() {
        let dir = TestDir::new("unreadable");
        // A folder in its place can't be read as a file.
        assert!(load::<Vec<String>>(&dir.0).is_err());
    }
}
