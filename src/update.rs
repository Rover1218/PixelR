// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Newer versions, from the project's releases on GitHub: looked for once a day
//! unless that is switched off, fetched, and put in place when the user says so.
//! Nothing is taken that isn't signed with the project's own key: `update.json`
//! in a release names the version, the size and the sum of the program, and is
//! signed over all three (`scripts/sign-update.ps1`).

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use windows::Win32::Security::Cryptography::{
    BCRYPT_ALG_HANDLE, BCRYPT_ECCPUBLIC_BLOB, BCRYPT_ECDSA_P256_ALG_HANDLE, BCRYPT_ECDSA_PUBLIC_P256_MAGIC, BCRYPT_FLAGS, BCRYPT_KEY_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptDestroyKey, BCryptHash,
    BCryptImportKeyPair, BCryptVerifySignature,
};

use crate::kept;
use crate::net::Net;

/// Where the newest release keeps its files, under names that never change.
const FEED: &str = "https://github.com/Rover1218/PixelR/releases/latest/download/";
/// Each kind of PC has its own.
const PROGRAM: &str = if cfg!(target_arch = "aarch64") { "pixelr-arm64.exe" } else { "pixelr.exe" };
const OFFER: &str = if cfg!(target_arch = "aarch64") { "update-arm64.json" } else { "update.json" };
/// What is signed says so too: one kind's program is never taken for the other's.
const SIGNED_FOR: &str = if cfg!(target_arch = "aarch64") { "PixelR arm64 update" } else { "PixelR update" };
/// The key's public half: X and Y, in hex.
const KEY: &str = include_str!("../res/update-key.txt");
/// The program is about 15 MB; nothing near this is it.
pub const MAX_SIZE: u64 = 60 << 20;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

pub type Version = [u32; 3];

/// "1.2.3"; anything else isn't a release's number.
fn version_of(s: &str) -> Option<Version> {
    s.split('.').map(|p| p.parse().ok()).collect::<Option<Vec<u32>>>()?.try_into().ok()
}

/// This program's own.
fn current() -> Version {
    version_of(env!("CARGO_PKG_VERSION")).unwrap_or_default()
}

/// What a release says about its program.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Offer {
    pub version: String,
    size: u64,
    sha256: String,
    signature: String,
}

impl Offer {
    fn signed_text(&self) -> String {
        format!("{SIGNED_FOR}\n{}\n{}\n{}", self.version, self.size, self.sha256)
    }

    /// It is the project's own.
    fn is_believed(&self) -> bool {
        self.size <= MAX_SIZE && version_of(&self.version).is_some() && signed_by(KEY, self.signed_text().as_bytes(), &self.signature)
    }

    fn is_newer(&self, than: Version) -> bool {
        version_of(&self.version).is_some_and(|v| v > than)
    }

    /// `file` is the very program the offer is about.
    fn matches(&self, file: &[u8]) -> bool {
        file.len() as u64 == self.size && sha256(file).is_some_and(|h| unhex(&self.sha256).as_deref() == Some(&h[..]))
    }
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim().as_bytes();
    s.len().is_multiple_of(2).then_some(())?;
    s.chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect()
}

pub fn sha256(data: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    // SAFETY: a plain call on slices that live until the end.
    unsafe { BCryptHash(BCRYPT_ALG_HANDLE(BCRYPT_SHA256_ALG_HANDLE.0), None, data, &mut out) }.is_ok().then_some(out)
}

fn signed_by(key: &str, text: &[u8], signature: &str) -> bool {
    let (Some(point), Some(sig), Some(hash)) = (unhex(key), unhex(signature), sha256(text)) else { return false };
    if point.len() != 64 || sig.len() != 64 {
        return false;
    }
    let blob = [&BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes()[..], &32u32.to_le_bytes(), &point].concat();
    // SAFETY: the key is destroyed again, and the slices live until the end.
    unsafe {
        let mut k = BCRYPT_KEY_HANDLE::default();
        if BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut k, &blob, 0).is_err() {
            return false;
        }
        let good = BCryptVerifySignature(k, None, &hash, &sig, BCRYPT_FLAGS(0)).is_ok();
        let _ = BCryptDestroyKey(k);
        good
    }
}

/// Where things stand.
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Status {
    #[default]
    Unknown,
    Looking,
    Latest,
    /// This version is fetched, and can be put in place.
    Ready(String),
    /// It is in place, and this window is still the old one. `later`: this one
    /// can't start it, it comes when PixelR is opened again.
    Placed { later: bool },
    Trouble,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// The user doesn't want it.
    off: bool,
    /// When it was looked last, in seconds since 1970.
    looked: u64,
}

/// What is fetched lies here until it is put in place.
struct Store(PathBuf);

impl Store {
    fn real() -> Store {
        Store(kept::data_dir().join("update"))
    }

    fn settings(&self) -> PathBuf {
        self.0.with_file_name("update.json")
    }

    /// The program that was fetched, checked once more, if it is newer.
    fn fetched(&self, now: Version) -> Option<(Offer, Vec<u8>)> {
        let offer: Offer = serde_json::from_slice(&std::fs::read(self.0.join(OFFER)).ok()?).ok()?;
        let file = std::fs::read(self.0.join(PROGRAM)).ok()?;
        (offer.is_believed() && offer.is_newer(now) && offer.matches(&file)).then_some((offer, file))
    }

    fn keep(&self, offer: &Offer, file: &[u8]) -> io::Result<()> {
        std::fs::create_dir_all(&self.0)?;
        // The program first: without its offer it is nothing.
        let _ = std::fs::remove_file(self.0.join(OFFER));
        std::fs::write(self.0.join(PROGRAM), file)?;
        std::fs::write(self.0.join(OFFER), serde_json::to_vec(offer)?)
    }

    /// Nothing is left of one that was put in place, or that is older by now.
    fn clear(&self) {
        for name in [OFFER, PROGRAM] {
            let _ = std::fs::remove_file(self.0.join(name));
        }
        let _ = std::fs::remove_dir(&self.0);
    }

    /// Looks at the newest release, and fetches its program if it is newer.
    /// `get`: what lies at an address; None where there is nothing.
    fn look(&self, now: Version, get: impl Fn(&str) -> Result<Option<Vec<u8>>, String>) -> Result<Status, String> {
        // No release at all: then this one is the newest.
        let Some(said) = get(OFFER)? else { return Ok(Status::Latest) };
        let offer: Offer = serde_json::from_slice(&said).map_err(|e| e.to_string())?;
        if !offer.is_believed() {
            return Err("the release isn't signed by the project".into());
        }
        if !offer.is_newer(now) {
            self.clear();
            return Ok(Status::Latest);
        }
        if self.fetched(now).is_some_and(|(o, _)| o == offer) {
            return Ok(Status::Ready(offer.version));
        }
        let file = get(PROGRAM)?.ok_or("the release has no program")?;
        if !offer.matches(&file) {
            return Err("the program isn't the one the release speaks of".into());
        }
        self.keep(&offer, &file).map_err(|e| e.to_string())?;
        Ok(Status::Ready(offer.version))
    }
}

fn seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Whether it is time to look again. A clock that was put back doesn't stop it.
fn is_time(looked: u64, now: u64) -> bool {
    now.abs_diff(looked) >= DAY.as_secs()
}

/// Whether PixelR looks by itself.
pub fn is_wanted() -> bool {
    !kept::load::<Kept>(&Store::real().settings()).unwrap_or_default().off
}

pub fn want(on: bool) -> io::Result<()> {
    let file = Store::real().settings();
    kept::save(&file, &Kept { off: !on, ..kept::load(&file)? })
}

/// Another window has put a newer version in this one's place: the file that
/// runs here was renamed for it.
fn is_replaced() -> bool {
    let (Some(runs), Ok(place)) = (crate::taskmgr::sys::exe_path(std::process::id()), std::env::current_exe()) else { return false };
    was_replaced(Path::new(&runs), &place)
}

fn was_replaced(runs: &Path, place: &Path) -> bool {
    crate::setup::is_old(runs, place) && place.is_file()
}

/// What there is without asking anybody, and whether it is time to ask. Reads the
/// whole program that was fetched: not on the UI thread.
pub fn known() -> (Status, bool) {
    if is_replaced() {
        return (Status::Placed { later: false }, false);
    }
    let store = Store::real();
    let kept: Kept = kept::load(&store.settings()).unwrap_or_default();
    let status = store.fetched(current()).map_or(Status::Unknown, |(o, _)| Status::Ready(o.version));
    (status, !kept.off && is_time(kept.looked, seconds()))
}

/// Asks GitHub. Takes a while, and COM on this thread.
pub fn look() -> Status {
    if is_replaced() {
        return Status::Placed { later: false };
    }
    let store = Store::real();
    let net = match Net::new() {
        Ok(net) => net,
        Err(e) => {
            crate::log::debug(&format!("update: {e}"));
            return Status::Trouble;
        }
    };
    let done = store.look(current(), |name| {
        let most = if name == PROGRAM { MAX_SIZE as u32 } else { 64 << 10 };
        net.bytes_up_to(&format!("{FEED}{name}"), most).map_err(|e| e.to_string())
    });
    match done {
        Ok(status) => {
            let file = store.settings();
            let noted = kept::load::<Kept>(&file).and_then(|k| kept::save(&file, &Kept { looked: seconds(), ..k }));
            if let Err(e) = noted {
                crate::log::debug(&format!("update: it isn't noted that it was looked: {e}"));
            }
            status
        }
        Err(e) => {
            crate::log::debug(&format!("update: {e}"));
            store.fetched(current()).map_or(Status::Trouble, |(o, _)| Status::Ready(o.version))
        }
    }
}

/// Puts what was fetched in this program's place. Whoever runs goes on as it was
/// until it is started again.
pub fn install() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if is_replaced() {
        return Ok(exe);
    }
    let store = Store::real();
    let (offer, file) = store.fetched(current()).ok_or("The update is no longer there. Look for it once more.")?;
    let program = crate::setup::renew(&exe, &file, &offer.version)?;
    store.clear();
    Ok(program)
}

/// Signed with the project's key, about a file that is no program.
#[cfg(test)]
const SIGNED: &str = r#"{"version":"0.0.1","size":13,"sha256":"677c93aa613cf4ca6ad3b1083a7bbec27e691668a5eecb02e08a93ff55049589","signature":"3c8b1b7c9c2c7d79feb42448e8dbe0d1ec8dd5d5cbf088bad3bd68438e3374a059476afd563f5cc4b5eaba9cb2d373384babd0eae67eecef2aa6d076ed014d90"}"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::TestDir;
    use std::cell::RefCell;

    fn offer() -> Offer {
        serde_json::from_str(SIGNED).unwrap()
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(version_of("1.10.0") > version_of("1.9.9"));
        assert!(["1.0", "1.0.0-beta", "", "1.0.0.0", "a.b.c"].iter().all(|v| version_of(v).is_none()));
        assert_ne!(current(), [0, 0, 0]);
    }

    #[test]
    fn only_what_the_project_has_signed_is_believed() {
        let o = offer();
        assert!(o.is_believed() && o.matches(b"not a program") && !o.matches(b"not a prograM") && !o.matches(b"not a programm"));
        for changed in [Offer { version: "9.0.0".into(), ..o.clone() }, Offer { size: 14, ..o.clone() }, Offer { sha256: "00".repeat(32), ..o.clone() }, Offer { signature: "00".repeat(64), ..o.clone() }, Offer { signature: String::new(), ..o.clone() }] {
            assert!(!changed.is_believed(), "{changed:?}");
        }
        // Signed for another of the same maker's programs it is no good here.
        assert!(!signed_by(KEY, o.signed_text().replace("PixelR", "PixelPerch").as_bytes(), &o.signature));
        // Nor is one that is signed for the other kind of PC.
        assert!(!signed_by(KEY, o.signed_text().replace("PixelR", "PixelR arm64").as_bytes(), &o.signature));
    }

    #[test]
    fn a_newer_version_is_fetched_once_and_checked() {
        let dir = TestDir::new("update");
        let store = Store(dir.0.join("data").join("update"));
        let asked = RefCell::new(Vec::new());
        let get = |name: &str| {
            asked.borrow_mut().push(name.to_string());
            Ok(Some(if name == OFFER { SIGNED.as_bytes().to_vec() } else { b"not a program".to_vec() }))
        };
        assert_eq!(store.look([0, 0, 1], get), Ok(Status::Latest), "the same");
        assert_eq!(store.look([1, 0, 0], get), Ok(Status::Latest), "an older one is never taken");
        assert_eq!(store.look([0, 0, 0], get), Ok(Status::Ready("0.0.1".into())));
        assert_eq!(store.look([0, 0, 0], get), Ok(Status::Ready("0.0.1".into())));
        assert_eq!(asked.borrow().iter().filter(|n| *n == PROGRAM).count(), 1);
        assert_eq!(store.fetched([0, 0, 0]).unwrap().1, b"not a program");
        // It has been lying there: what somebody else has put in its place isn't taken.
        std::fs::write(store.0.join(PROGRAM), "not a prograM").unwrap();
        assert!(store.fetched([0, 0, 0]).is_none());
        store.clear();
        assert!(!store.0.exists());
    }

    #[test]
    fn what_isnt_right_is_not_kept() {
        let dir = TestDir::new("update wrong");
        let store = Store(dir.0.join("update"));
        let of = |said: &str, file: Option<&str>| {
            let (said, file) = (said.as_bytes().to_vec(), file.map(|f| f.as_bytes().to_vec()));
            store.look([0, 0, 0], move |name: &str| Ok(if name == OFFER { Some(said.clone()) } else { file.clone() }))
        };
        assert!(of(&SIGNED.replace("0.0.1", "0.0.2"), Some("not a program")).is_err());
        assert!(of(SIGNED, Some("another program")).is_err() && of(SIGNED, None).is_err() && of("<html>", None).is_err());
        assert!(!store.0.exists());
        assert_eq!(store.look([0, 0, 0], |_| Ok(None)), Ok(Status::Latest), "there is no release yet");
        assert!(store.look([0, 0, 0], |_| Err("no internet".into())).is_err());
    }

    #[test]
    fn a_window_knows_when_a_newer_one_has_taken_its_place() {
        let dir = TestDir::new("update placed");
        let (place, old) = (dir.0.join("pixelr.exe"), dir.0.join("pixelr-12.old"));
        assert!(!was_replaced(&old, &place), "there is none in its place");
        std::fs::write(&place, "new").unwrap();
        assert!(was_replaced(&old, &place) && !was_replaced(&place, &place));
        assert!(!was_replaced(&dir.0.join("elsewhere").join("pixelr-12.old"), &place));
        assert!(!is_replaced());
    }

    #[test]
    fn it_looks_once_a_day() {
        let day = DAY.as_secs();
        assert!(is_time(0, 1_800_000_000) && is_time(1_800_000_000 - day, 1_800_000_000));
        assert!(!is_time(1_800_000_000 - day + 5, 1_800_000_000));
        assert!(is_time(1_900_000_000, 1_800_000_000), "the clock was wrong before");
    }

    /// What a version that people have (`PIXELR_AS=0.1.0`) makes of the files of a
    /// release: those in a folder (`PIXELR_FILES`), or the ones on GitHub.
    #[test]
    #[ignore = "asks GitHub"]
    fn live_what_an_older_one_makes_of_it() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let old = version_of(&std::env::var("PIXELR_AS").unwrap()).unwrap();
        let dir = TestDir::new("update as");
        let store = Store(dir.0.join("update"));
        let found = match std::env::var_os("PIXELR_FILES") {
            Some(files) => store.look(old, |name| std::fs::read(PathBuf::from(&files).join(name)).map(Some).map_err(|e| e.to_string())),
            None => {
                let net = Net::new().unwrap();
                store.look(old, |name| net.bytes_up_to(&format!("{FEED}{name}"), MAX_SIZE as u32).map_err(|e| e.to_string()))
            }
        };
        println!("{found:?}, {} bytes are here", std::fs::metadata(store.0.join(PROGRAM)).map_or(0, |m| m.len()));
    }

    /// Asks GitHub for real.
    #[test]
    #[ignore = "asks GitHub"]
    fn live_is_there_a_newer_one() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let net = Net::new().unwrap();
        let dir = TestDir::new("update live");
        let began = std::time::Instant::now();
        println!("{:?} after {:.1} s", Store(dir.0.join("update")).look(current(), |name| net.bytes_up_to(&format!("{FEED}{name}"), MAX_SIZE as u32).map_err(|e| e.to_string())), began.elapsed().as_secs_f32());
    }
}
