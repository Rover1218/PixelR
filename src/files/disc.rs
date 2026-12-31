// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Drives that come and go: the file of a disc (ISO) is opened like a drive, and
//! what is plugged in is taken out so that nothing on it is lost.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Parent, CM_Request_Device_EjectW, CR_SUCCESS, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, HDEVINFO, PNP_VETO_TYPE, SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, GENERIC_READ, HANDLE};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW, GetLogicalDrives, OPEN_EXISTING};
use windows::Win32::Storage::Vhd::{
    ATTACH_VIRTUAL_DISK_FLAG_PERMANENT_LIFETIME, ATTACH_VIRTUAL_DISK_FLAG_READ_ONLY, AttachVirtualDisk, OPEN_VIRTUAL_DISK_FLAG_NONE, OpenVirtualDisk, VIRTUAL_DISK_ACCESS_READ, VIRTUAL_STORAGE_TYPE, VIRTUAL_STORAGE_TYPE_DEVICE_ISO,
    VIRTUAL_STORAGE_TYPE_VENDOR_MICROSOFT,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::GUID_DEVINTERFACE_DISK;
use windows::core::{HSTRING, PCWSTR};

/// What GetDriveTypeW calls them.
const TAKEN_OUT: u32 = 2;
const FIXED: u32 = 3;
const DISC: u32 = 5;

fn kind_of(root: &Path) -> u32 {
    unsafe { GetDriveTypeW(&HSTRING::from(root)) }
}

/// `E:` of `E:\`.
fn letter(root: &Path) -> Option<String> {
    let text = root.to_string_lossy();
    let mut c = text.chars();
    match (c.next(), c.next(), c.next(), c.next()) {
        (Some(l), Some(':'), Some('\\') | None, None) if l.is_ascii_alphabetic() => Some(format!("{l}:")),
        _ => None,
    }
}

/// Whether this whole drive can be taken out: a stick, a card, a disc, or a disk
/// that is plugged in from outside. Never the one Windows is on.
pub fn may_go(root: &Path) -> bool {
    let Some(own) = letter(root) else { return false };
    if crate::taskmgr::sys::windows_dir().get(..2).is_some_and(|w| w.eq_ignore_ascii_case(&own)) {
        return false;
    }
    match kind_of(root) {
        TAKEN_OUT | DISC => true,
        FIXED => !crate::taskmgr::disks::is_built_in(root),
        _ => false,
    }
}

/// Closed when dropped.
struct Held(HANDLE);

impl Drop for Held {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl Held {
    /// `access`: 0 is only to be asked.
    fn open(name: &str, access: u32) -> Option<Held> {
        unsafe { CreateFileW(&HSTRING::from(name), access, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None) }.ok().map(Held)
    }

    fn tell(&self, code: u32) -> windows::core::Result<()> {
        let mut got = 0;
        // SAFETY: these take nothing and answer nothing.
        unsafe { DeviceIoControl(self.0, code, None, 0, None, 0, Some(&mut got), None) }
    }

    /// What kind of device it is, and its number among those.
    fn number(&self) -> Option<(u32, u32)> {
        const DEVICE_NUMBER: u32 = 0x002D_1080;
        let (mut out, mut got) = ([0u32; 3], 0);
        // SAFETY: the answer is three numbers.
        unsafe { DeviceIoControl(self.0, DEVICE_NUMBER, None, 0, Some(out.as_mut_ptr().cast()), 12, Some(&mut got), None) }.ok()?;
        Some((out[0], out[1]))
    }
}

/// Opens a disc's file like a drive, and says which one it is.
pub fn open(iso: &Path) -> Result<PathBuf, String> {
    const PATIENCE: Duration = Duration::from_secs(10);
    let discs = || -> u32 {
        let mask = unsafe { GetLogicalDrives() };
        (0..26).filter(|i| mask >> i & 1 == 1 && kind_of(&root_of(*i)) == DISC).map(|i| 1 << i).sum()
    };
    let before = discs();
    let what = VIRTUAL_STORAGE_TYPE { DeviceId: VIRTUAL_STORAGE_TYPE_DEVICE_ISO, VendorId: VIRTUAL_STORAGE_TYPE_VENDOR_MICROSOFT };
    let mut disc = HANDLE::default();
    let said = |e: windows::Win32::Foundation::WIN32_ERROR| if e == ERROR_SUCCESS { Ok(()) } else { Err(windows::core::Error::from(e.to_hresult()).message()) };
    // SAFETY: the handle is closed again; the disc stays, as its life isn't bound to it.
    unsafe {
        said(OpenVirtualDisk(&what, &HSTRING::from(iso), VIRTUAL_DISK_ACCESS_READ, OPEN_VIRTUAL_DISK_FLAG_NONE, None, &mut disc))?;
        let _held = Held(disc);
        said(AttachVirtualDisk(disc, None, ATTACH_VIRTUAL_DISK_FLAG_READ_ONLY | ATTACH_VIRTUAL_DISK_FLAG_PERMANENT_LIFETIME, 0, None, None))?;
    }
    // It gets its letter a moment later.
    let until = Instant::now() + PATIENCE;
    while Instant::now() < until {
        let new = discs() & !before;
        if new != 0 {
            return Ok(root_of(new.trailing_zeros()));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("Windows gave it no drive letter.".into())
}

fn root_of(i: u32) -> PathBuf {
    format!("{}:\\", char::from(b'A' + i as u8)).into()
}

/// Why something wasn't taken out.
#[derive(Clone, PartialEq, Debug)]
pub enum Stays {
    /// A program still has something open on it.
    InUse,
    Why(String),
}

/// Takes it out: all is written by then, and it can be pulled.
pub fn take_out(root: &Path) -> Result<(), Stays> {
    const NOT_THIS: &str = "This drive can't be taken out.";
    // Nobody's drive goes away in a test.
    if cfg!(test) || !may_go(root) {
        return Err(Stays::Why(NOT_THIS.into()));
    }
    let name = format!(r"\\.\{}", letter(root).ok_or_else(|| Stays::Why(NOT_THIS.into()))?);
    if kind_of(root) == DISC || !is_plugged_in(&name) {
        return let_out(&name);
    }
    let number = Held::open(&name, 0).and_then(|d| d.number()).ok_or_else(|| Stays::Why(NOT_THIS.into()))?;
    let device = device_with(number).ok_or_else(|| Stays::Why(NOT_THIS.into()))?;
    // A stick is more than the disk in it: what it is plugged in with has to go.
    let (mut whole, mut veto, mut by) = (0u32, PNP_VETO_TYPE::default(), [0u16; 260]);
    // SAFETY: plain calls; the name fits into what is there for it.
    unsafe {
        if CM_Get_Parent(&mut whole, device, 0) != CR_SUCCESS {
            return Err(Stays::Why(NOT_THIS.into()));
        }
        // Windows' own services let go of it a moment after they are asked.
        for wait in [0, 300, 900] {
            std::thread::sleep(Duration::from_millis(wait));
            if CM_Request_Device_EjectW(whole, Some(&mut veto), Some(&mut by), 0) == CR_SUCCESS && veto == PNP_VETO_TYPE::default() {
                return Ok(());
            }
        }
    }
    Err(Stays::InUse)
}

/// Whether it comes by USB or FireWire, and not in a slot that stays.
fn is_plugged_in(name: &str) -> bool {
    const QUERY_PROPERTY: u32 = 0x002D_1400;
    const OUTSIDE: [u32; 2] = [7, 4];
    let ask = || {
        let d = Held::open(name, 0)?;
        let (question, mut out, mut got) = ([0u32; 3], [0u32; 256], 0);
        // SAFETY: both are as long as is said.
        unsafe { DeviceIoControl(d.0, QUERY_PROPERTY, Some(question.as_ptr().cast()), 12, Some(out.as_mut_ptr().cast()), 1024, Some(&mut got), None) }.ok()?;
        Some(out[7])
    };
    ask().is_some_and(|way| OUTSIDE.contains(&way))
}

/// A disc or a card: only what is in the slot goes.
fn let_out(name: &str) -> Result<(), Stays> {
    const LOCK: u32 = 0x0009_0018;
    const LEAVE: u32 = 0x0009_0020;
    const EJECT: u32 = 0x002D_4808;
    let d = Held::open(name, GENERIC_READ.0).ok_or_else(|| Stays::Why(windows::core::Error::from_thread().message()))?;
    // Nobody else may have anything open on it.
    if (0..5).all(|i| {
        std::thread::sleep(Duration::from_millis(i * 100));
        d.tell(LOCK).is_err()
    }) {
        return Err(Stays::InUse);
    }
    d.tell(LEAVE).and_then(|()| d.tell(EJECT)).map_err(|e| Stays::Why(e.message()))
}

/// The list of devices, given back when dropped.
struct Devices(HDEVINFO);

impl Drop for Devices {
    fn drop(&mut self) {
        unsafe {
            let _ = SetupDiDestroyDeviceInfoList(self.0);
        }
    }
}

/// Which of the PC's disks has this number, as Windows' device manager knows it.
fn device_with(number: (u32, u32)) -> Option<u32> {
    // SAFETY: the structures say how large they are, and `room` is as long as is said.
    unsafe {
        let all = Devices(SetupDiGetClassDevsW(Some(&GUID_DEVINTERFACE_DISK), PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE).ok()?);
        for i in 0.. {
            let mut one = SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
            SetupDiEnumDeviceInterfaces(all.0, None, &GUID_DEVINTERFACE_DISK, i, &mut one).ok()?;
            let mut about = SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
            // The path begins behind the size, which is only that of the beginning.
            let mut room = [0u32; 512];
            room[0] = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(all.0, &one, Some(room.as_mut_ptr().cast()), size_of_val(&room) as u32, None, Some(&mut about)).is_err() {
                continue;
            }
            let path: Vec<u16> = room[1..].iter().flat_map(|two| [*two as u16, (*two >> 16) as u16]).take_while(|c| *c != 0).collect();
            if Held::open(&String::from_utf16_lossy(&path), 0).and_then(|d| d.number()) == Some(number) {
                return Some(about.DevInst);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_drive_that_isnt_windows_can_be_taken_out() {
        let windows: PathBuf = format!("{}\\", &crate::taskmgr::sys::windows_dir()[..2]).into();
        assert!(!may_go(&windows) && !may_go(Path::new(r"C:\Work")) && !may_go(Path::new(r"\\server\share")) && !may_go(Path::new("")));
        assert_eq!((letter(Path::new(r"e:\")), letter(Path::new(r"E:\a"))), (Some("e:".into()), None));
        assert!(matches!(take_out(&windows), Err(Stays::Why(_))));
    }

    #[test]
    fn the_disk_windows_is_on_is_found_among_the_devices() {
        // Nothing is done with it.
        let d = Held::open(&format!(r"\\.\{}", &crate::taskmgr::sys::windows_dir()[..2]), 0).unwrap();
        if let Some(number) = d.number() {
            assert!(device_with(number).is_some());
            assert_eq!(device_with((number.0, 9999)), None);
        }
    }

    /// Whether Windows lets this user open a disc's file. It gets no letter, so
    /// nothing is seen of it, and it is gone with the handle.
    #[test]
    #[ignore]
    fn live_disc() {
        use windows::Win32::Storage::Vhd::{ATTACH_VIRTUAL_DISK_FLAG_NO_DRIVE_LETTER, DETACH_VIRTUAL_DISK_FLAG_NONE, DetachVirtualDisk};
        let dir = crate::kept::TestDir::new("live disc");
        let file = dir.0.join("a.iso");
        let mut iso = vec![0u8; 64 * 2048];
        for (sector, kind) in [(16, 1u8), (17, 255)] {
            iso[sector * 2048..][..7].copy_from_slice(&[kind, b'C', b'D', b'0', b'0', b'1', 1]);
        }
        std::fs::write(&file, iso).unwrap();
        let what = VIRTUAL_STORAGE_TYPE { DeviceId: VIRTUAL_STORAGE_TYPE_DEVICE_ISO, VendorId: VIRTUAL_STORAGE_TYPE_VENDOR_MICROSOFT };
        let mut disc = HANDLE::default();
        unsafe {
            println!("opened: {:?}", OpenVirtualDisk(&what, &HSTRING::from(file.as_path()), VIRTUAL_DISK_ACCESS_READ, OPEN_VIRTUAL_DISK_FLAG_NONE, None, &mut disc));
            let _held = Held(disc);
            println!("attached: {:?}", AttachVirtualDisk(disc, None, ATTACH_VIRTUAL_DISK_FLAG_READ_ONLY | ATTACH_VIRTUAL_DISK_FLAG_NO_DRIVE_LETTER, 0, None, None));
            println!("detached: {:?}", DetachVirtualDisk(disc, DETACH_VIRTUAL_DISK_FLAG_NONE, 0));
        }
    }

    #[test]
    fn a_disc_that_isnt_there_isnt_opened() {
        // One that is there would come up as a drive on the PC of whoever runs this.
        assert!(open(Path::new(r"C:\there is no such disc.iso")).is_err());
    }
}
