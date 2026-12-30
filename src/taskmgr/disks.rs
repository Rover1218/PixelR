// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The drives in this PC and how they are: worn, warm, or about to fail. Asked
//! without administrator rights; what a drive doesn't tell is left out.

use std::ffi::c_void;
use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{CreateFileW, GetDriveTypeW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Power::GetDevicePowerState;
use windows::core::{BOOL, HSTRING};

use super::heat::DriveHeat;
use super::words;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Disk {
    pub number: u32,
    pub name: String,
    pub kind: &'static str,
    pub size: u64,
    /// The drive letters on it.
    pub letters: String,
    pub health: Option<Health>,
    /// Windows was told by the drive that it is about to fail.
    pub failing: bool,
}

/// What an NVMe drive says about itself.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Health {
    /// What is left of the life it was made for, in percent.
    pub left: u8,
    pub celsius: Option<i32>,
    pub hours: u64,
    pub written: u64,
    /// Times the power went away without a warning.
    pub cut_off: u64,
    pub errors: u64,
}

struct Device(HANDLE);

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl Device {
    /// Only to be asked: neither read nor written.
    fn open(name: &str) -> Option<Device> {
        unsafe { CreateFileW(&HSTRING::from(name), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None) }.ok().map(Device)
    }

    fn ask(&self, code: u32, question: &[u32], room: usize) -> Option<Vec<u8>> {
        // u64, so numbers in the answer lie where they should.
        let mut out = vec![0u64; room.div_ceil(8)];
        let mut got = 0u32;
        let q = (!question.is_empty()).then_some(question.as_ptr().cast::<c_void>());
        unsafe { DeviceIoControl(self.0, code, q, size_of_val(question) as u32, Some(out.as_mut_ptr().cast()), (out.len() * 8) as u32, Some(&mut got), None) }.ok()?;
        let all: Vec<u8> = out.iter().flat_map(|v| v.to_ne_bytes()).collect();
        Some(all[..(got as usize).min(all.len())].to_vec())
    }
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

const QUERY_PROPERTY: u32 = 0x002D_1400;
const PREDICT_FAILURE: u32 = 0x002D_1100;
const GEOMETRY: u32 = 0x0007_00A0;
const EXTENTS: u32 = 0x0056_0000;

/// The health page of an NVMe drive (its specification calls it log page 2).
fn health(page: &[u8]) -> Option<Health> {
    /// Data is counted in thousands of 512 bytes.
    const UNIT: u64 = 512_000;
    if page.len() < 176 || page.iter().all(|b| *b == 0) {
        return None;
    }
    let kelvin = i32::from(u16::from_le_bytes([page[1], page[2]]));
    Some(Health {
        left: 100u8.saturating_sub(page[5]),
        celsius: (200..400).contains(&kelvin).then_some(kelvin - 273),
        written: u64_at(page, 48)?.saturating_mul(UNIT),
        hours: u64_at(page, 128)?,
        cut_off: u64_at(page, 144)?,
        errors: u64_at(page, 160)?,
    })
}

/// What a drive's own temperatures are, from STORAGE_TEMPERATURE_DATA_DESCRIPTOR:
/// the first is the whole drive's, the others are places in it.
fn heat_of(number: u32, b: &[u8]) -> Option<DriveHeat> {
    const FIRST: usize = 24;
    const EACH: usize = 16;
    let i16_at = |at: usize| Some(i16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?));
    let real = |c: &i16| (1..=125).contains(c);
    let n = usize::from(i16_at(12)? as u16);
    let all: Vec<(i16, i16)> = (0..n).filter_map(|i| Some((i16_at(FIRST + i * EACH)?, i16_at(FIRST + i * EACH + 2)?))).filter(|s| real(&s.1)).collect();
    let whole = all.iter().find(|s| s.0 == 0).map(|s| f32::from(s.1))?;
    let spot = all.iter().filter(|s| s.0 != 0).map(|s| f32::from(s.1)).reduce(f32::max);
    let limit = [i16_at(10)?, i16_at(8)?].into_iter().find(real).map(f32::from);
    Some(DriveHeat { number, celsius: Some(whole), spot, limit })
}

/// How warm these drives are. One that has stopped turning isn't woken.
pub fn heat(numbers: &[u32]) -> Vec<DriveHeat> {
    const TEMPERATURE: u32 = 52;
    numbers
        .iter()
        .filter_map(|&n| {
            let d = Device::open(&format!(r"\\.\PhysicalDrive{n}"))?;
            let mut on = BOOL(1);
            if unsafe { GetDevicePowerState(d.0, &mut on) }.as_bool() && !on.as_bool() {
                return Some(DriveHeat { number: n, ..DriveHeat::default() });
            }
            let told = d.ask(QUERY_PROPERTY, &[TEMPERATURE, 0, 0], 1024).and_then(|b| heat_of(n, &b));
            told.or_else(|| {
                let c = disk(n, String::new())?.health?.celsius?;
                Some(DriveHeat { number: n, celsius: Some(c as f32), ..DriveHeat::default() })
            })
        })
        .collect()
}

/// Whether the drive `path` is on is built in and has no moving parts, so it
/// does many things at once well.
pub fn is_quick(path: &Path) -> bool {
    const FIXED: u32 = 3;
    let text = path.to_string_lossy();
    let Some(letter) = text.trim_start_matches(r"\\?\").get(..2).filter(|l| l.ends_with(':')) else { return false };
    let fixed = unsafe { GetDriveTypeW(&HSTRING::from(format!("{letter}\\"))) } == FIXED;
    // Whether it has to move something to get to another place.
    let seeks = Device::open(&format!(r"\\.\{letter}")).and_then(|d| d.ask(QUERY_PROPERTY, &[7, 0, 0], 16)).and_then(|b| b.get(8).copied());
    fixed && seeks == Some(0)
}

/// Whether the drive `path` is on stays in the PC: not one that is plugged in
/// from outside, a card, or one of another computer.
pub fn is_built_in(path: &Path) -> bool {
    const FIXED: u32 = 3;
    // How it is connected: USB, FireWire, SD and MMC.
    const OUTSIDE: [u32; 4] = [7, 4, 12, 13];
    let text = path.to_string_lossy();
    let Some(letter) = text.trim_start_matches(r"\\?\").get(..2).filter(|l| l.ends_with(':')) else { return false };
    let fixed = unsafe { GetDriveTypeW(&HSTRING::from(format!("{letter}\\"))) } == FIXED;
    let way = Device::open(&format!(r"\\.\{letter}")).and_then(|d| d.ask(QUERY_PROPERTY, &[0, 0, 0], 1024)).and_then(|b| u32_at(&b, 28));
    fixed && way.is_some_and(|w| !OUTSIDE.contains(&w))
}

fn disk(number: u32, letters: String) -> Option<Disk> {
    let d = Device::open(&format!(r"\\.\PhysicalDrive{number}"))?;
    let about = d.ask(QUERY_PROPERTY, &[0, 0, 0], 1024)?;
    let text = |at: usize| {
        let from = u32_at(&about, at).filter(|o| *o > 0)? as usize;
        let bytes: Vec<u8> = about.get(from..)?.iter().copied().take_while(|b| *b != 0).collect();
        Some(String::from_utf8_lossy(&bytes).trim().to_string())
    };
    let name = [text(12), text(16)].into_iter().flatten().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
    let (usb, nvme) = (u32_at(&about, 28) == Some(7), u32_at(&about, 28) == Some(17));
    let turns = d.ask(QUERY_PROPERTY, &[7, 0, 0], 16).and_then(|b| b.get(8).copied());
    // Device property 50, NVMe (3), a log page (2), number 2, 512 bytes behind 40.
    let page = nvme.then(|| d.ask(QUERY_PROPERTY, &[50, 0, 3, 2, 2, 0, 40, 512, 0, 0, 0, 0], 8 + 40 + 512)).flatten();
    let health = page.as_deref().and_then(|p| p.get(48..)).and_then(health);
    Some(Disk {
        number,
        name: if name.is_empty() { format!("Disk {number}") } else { name },
        kind: match (usb, nvme, turns) {
            (true, ..) => "USB",
            (_, true, _) => "NVMe SSD",
            (.., Some(0)) => "SSD",
            (.., Some(_)) => "Hard disk",
            _ => "",
        },
        size: d.ask(GEOMETRY, &[], 256).and_then(|g| u64_at(&g, 24)).unwrap_or(0),
        letters,
        failing: page.as_deref().and_then(|p| p.get(48)).is_some_and(|w| *w != 0) || d.ask(PREDICT_FAILURE, &[], 516).and_then(|b| u32_at(&b, 0)).is_some_and(|v| v != 0),
        health,
    })
}

pub fn all() -> Vec<Disk> {
    const MOST: u32 = 32;
    let on: Vec<(u32, String)> = (b'A'..=b'Z')
        .filter_map(|l| {
            let letter = format!("{}:", l as char);
            let extents = Device::open(&format!(r"\\.\{letter}"))?.ask(EXTENTS, &[], 256)?;
            Some((u32_at(&extents, 8)?, letter))
        })
        .collect();
    (0..MOST).filter_map(|n| disk(n, on.iter().filter(|(d, _)| *d == n).map(|(_, l)| l.as_str()).collect::<Vec<_>>().join(" "))).collect()
}

impl Disk {
    /// How it is, in a word or two.
    pub fn state(&self) -> String {
        match (self.failing, self.health) {
            (true, _) => "Failing: copy your files".into(),
            (_, Some(h)) => format!("{}% left", h.left),
            _ => "Says nothing bad".into(),
        }
    }

    /// The rest of what it says.
    pub fn about(&self) -> String {
        let Some(h) = self.health else { return format!("{} · this drive tells no more without an administrator", self.kind) };
        let errors = if h.errors > 0 { format!(" · {}", words::count(h.errors as usize, "error", "errors")) } else { String::new() };
        format!("On for {} h · {} written · power lost {} times{errors}", h.hours, words::size(h.written), h.cut_off)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Vec<u8> {
        let mut p = vec![0u8; 512];
        (p[1], p[2]) = (0x3C, 0x01);
        p[5] = 4;
        p[48..56].copy_from_slice(&2_000_000u64.to_le_bytes());
        p[128..136].copy_from_slice(&1234u64.to_le_bytes());
        p[144..152].copy_from_slice(&7u64.to_le_bytes());
        p
    }

    #[test]
    fn a_health_page_is_read() {
        let h = health(&page()).unwrap();
        assert_eq!((h.left, h.celsius, h.hours, h.cut_off, h.errors, h.written), (96, Some(43), 1234, 7, 0, 1_024_000_000_000));
        assert_eq!((health(&[0; 512]), health(&page()[..100])), (None, None));
        let mut worn = page();
        worn[5] = 180;
        assert_eq!(health(&worn).unwrap().left, 0, "used beyond what it was made for");
    }

    #[test]
    fn a_drives_temperatures_are_read_with_its_limit() {
        let sensor = |i: i16, c: i16| [i.to_le_bytes(), c.to_le_bytes(), [0; 2], [0; 2]].concat().into_iter().chain([0; 8]).collect::<Vec<u8>>();
        let told = |critical: i16, warning: i16, all: &[(i16, i16)]| {
            let head = [vec![24, 0, 0, 0, 72, 0, 0, 0], critical.to_le_bytes().to_vec(), warning.to_le_bytes().to_vec(), (all.len() as u16).to_le_bytes().to_vec(), vec![0; 10]].concat();
            heat_of(3, &head.into_iter().chain(all.iter().flat_map(|s| sensor(s.0, s.1))).collect::<Vec<u8>>())
        };
        assert_eq!(told(85, 81, &[(0, 33), (1, 43), (2, 33)]), Some(DriveHeat { number: 3, celsius: Some(33.0), spot: Some(43.0), limit: Some(81.0) }));
        // What isn't told is -32768.
        assert_eq!(told(85, i16::MIN, &[(0, 40)]), Some(DriveHeat { number: 3, celsius: Some(40.0), spot: None, limit: Some(85.0) }));
        assert_eq!((told(85, 81, &[(0, i16::MIN)]), told(0, 0, &[]), heat_of(3, &[0; 9])), (None, None, None));
    }

    #[test]
    fn a_drive_that_isnt_there_is_not_quick() {
        assert!(!is_quick(Path::new(r"\\server\share\x")) && !is_quick(Path::new("relative")));
        let windows = crate::taskmgr::sys::windows_dir();
        assert_eq!(is_quick(Path::new(&windows)), is_quick(Path::new(&format!(r"\\?\{windows}"))));
        println!("Windows is on a quick drive: {}", is_quick(Path::new(&windows)));
    }

    #[test]
    fn a_failing_drive_says_so_first() {
        let d = Disk { failing: true, health: health(&page()), ..Disk::default() };
        assert!(d.state().contains("copy your files"));
        assert_eq!(Disk { failing: false, ..d }.state(), "96% left");
    }

    #[test]
    fn this_pcs_own_drives_are_found_with_windows_on_one() {
        let all = all();
        let with_health = all.iter().filter(|d| d.health.is_some()).count();
        println!("{} drives, {with_health} tell their health", all.len());
        let letter = &crate::taskmgr::sys::windows_dir()[..2];
        let system = all.iter().find(|d| d.letters.contains(letter)).expect("Windows is on one of them");
        assert!(system.size > 1 << 30 && !system.name.is_empty());
    }
}
