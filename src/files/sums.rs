// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What tells a file from all others: its sum (SHA-256), as download pages show
//! it. With Windows' own means.

use std::io::Read;
use std::path::Path;
use std::sync::atomic::Ordering;

use windows::Win32::Security::Cryptography::{BCRYPT_ALG_HANDLE, BCRYPT_HASH_HANDLE, BCRYPT_SHA1_ALG_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash, BCryptHashData};

use super::archive::Progress;
use super::folder;

/// A sum that is being made, piece by piece.
struct Adding(BCRYPT_HASH_HANDLE);

impl Adding {
    fn begin(how: BCRYPT_ALG_HANDLE) -> Option<Adding> {
        let mut h = BCRYPT_HASH_HANDLE::default();
        // SAFETY: it is given back when this is dropped.
        unsafe { BCryptCreateHash(how, &mut h, None, None, 0) }.is_ok().then_some(Adding(h))
    }

    fn add(&self, bytes: &[u8]) -> Option<()> {
        // SAFETY: a plain call on a slice that is there.
        unsafe { BCryptHashData(self.0, bytes, 0) }.is_ok().then_some(())
    }

    fn end<const N: usize>(self) -> Option<[u8; N]> {
        let mut out = [0u8; N];
        // SAFETY: `out` is as long as this kind of sum is.
        unsafe { BCryptFinishHash(self.0, &mut out, 0) }.is_ok().then_some(out)
    }
}

impl Drop for Adding {
    fn drop(&mut self) {
        unsafe {
            let _ = BCryptDestroyHash(self.0);
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The sum of a file, however large. An empty text as trouble: it was stopped.
pub fn of(file: &Path, progress: &Progress) -> Result<String, String> {
    const PIECE: usize = 1 << 20;
    const NO: &str = "Windows couldn't make the sum.";
    let mut from = std::fs::File::open(folder::long(file)).map_err(|e| e.to_string())?;
    progress.total.store(from.metadata().map_or(0, |m| m.len()), Ordering::Relaxed);
    let sum = Adding::begin(BCRYPT_ALG_HANDLE(BCRYPT_SHA256_ALG_HANDLE.0)).ok_or(NO)?;
    let mut piece = vec![0u8; PIECE];
    loop {
        if progress.stop.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        let n = from.read(&mut piece).map_err(|e| e.to_string())?;
        if n == 0 {
            return sum.end::<32>().map(|s| hex(&s)).ok_or_else(|| NO.into());
        }
        sum.add(&piece[..n]).ok_or(NO)?;
        progress.done.fetch_add(n as u64, Ordering::Relaxed);
    }
}

/// What Git calls a file with this in it.
pub fn of_git(bytes: &[u8]) -> Option<[u8; 20]> {
    let sum = Adding::begin(BCRYPT_ALG_HANDLE(BCRYPT_SHA1_ALG_HANDLE.0))?;
    sum.add(format!("blob {}\0", bytes.len()).as_bytes())?;
    sum.add(bytes)?;
    sum.end::<20>()
}

/// How a sum that somebody has pasted stands to this one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Same {
    Yes,
    No,
    /// It is no sum of this kind.
    Other,
}

/// Compares with what a download page says, however that is written: with
/// spaces, in capitals, with the kind before it.
pub fn compared(sum: &str, pasted: &str) -> Option<Same> {
    let text = pasted.trim().to_lowercase();
    let text = text.strip_prefix("sha256:").or_else(|| text.strip_prefix("sha-256:")).unwrap_or(&text);
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if text.is_empty() {
        return None;
    }
    let is_one = text.len() == 64 && text.chars().all(|c| c.is_ascii_hexdigit());
    Some(if !is_one { Same::Other } else if text == sum { Same::Yes } else { Same::No })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn the_sum_is_the_one_everybody_gets() {
        let dir = TestDir::new("sums");
        let file = dir.0.join("abc.txt");
        std::fs::write(&file, "abc").unwrap();
        let p = Progress::default();
        assert_eq!(of(&file, &p), Ok(ABC.into()));
        assert_eq!((p.done.load(Ordering::Relaxed), p.total.load(Ordering::Relaxed)), (3, 3));
        p.stop.store(true, Ordering::Relaxed);
        assert_eq!(of(&file, &p), Err(String::new()));
        assert!(of(&dir.0.join("none"), &Progress::default()).is_err());
        // `git hash-object` on an empty file, and on "hello\n".
        assert_eq!(hex(&of_git(b"").unwrap()), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
        assert_eq!(hex(&of_git(b"hello\n").unwrap()), "ce013625030ba8dba906f756967f9e9ca394464a");
    }

    #[test]
    fn a_pasted_sum_is_compared_however_it_is_written() {
        assert_eq!(compared(ABC, &format!("  SHA256: {}\r\n", ABC.to_uppercase())), Some(Same::Yes));
        assert_eq!(compared(ABC, &ABC.replace("ba78", "ba79")), Some(Same::No));
        assert_eq!((compared(ABC, "900150983cd24fb0d6963f7d28e17f72"), compared(ABC, "hello")), (Some(Same::Other), Some(Same::Other)));
        assert_eq!(compared(ABC, "  "), None);
    }
}
