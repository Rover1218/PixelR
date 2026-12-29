// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Dragging files: out of the window into other programs, and into it. What
//! is dropped here is copied or moved by us, through Windows' own engine.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use windows::Win32::Foundation::{COLORREF, GlobalFree, HWND, LPARAM, LRESULT, POINT, POINTL, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, HBITMAP};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE, IDropSource, IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_SHIFT, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{
    BHID_DataObject, CLSID_DragDropHelper, DROPDESCRIPTION, DROPIMAGE_COPY, DROPIMAGE_INVALID, DROPIMAGE_MOVE, DROPIMAGETYPE, DSH_ALLOWDROPDESCRIPTIONTEXT, DragQueryFileW, HDROP, IDragSourceHelper2, IDropTargetHelper, ILCreateFromPathW,
    ILFree, SHCreateShellItemArrayFromIDLists, SHDRAGIMAGE, SHDoDragDrop,
};
use windows::Win32::UI::WindowsAndMessaging::SendMessageW;
use windows::core::{HSTRING, Ref, Result, implement, w};

use crate::lang::tr;
use crate::render::image::Pixels;

/// Sent to the window while something is dragged over it: `wparam` holds the
/// keys, `lparam` the place on the screen. It answers with what would happen.
pub const WM_DRAG_OVER: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 10;
/// It went away again.
pub const WM_DRAG_LEAVE: u32 = WM_DRAG_OVER + 1;
/// It was dropped: `take` gives the files.
pub const WM_DROPPED: u32 = WM_DRAG_OVER + 2;

thread_local! {
    static FILES: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    /// What the folder is called they would go to.
    static THERE: RefCell<String> = const { RefCell::new(String::new()) };
    /// Goes on showing the picture of what is dragged over the window.
    static SHOWS: RefCell<Option<IDropTargetHelper>> = const { RefCell::new(None) };
    /// What is dragged, and the words that were put beside the pointer last.
    static DATA: RefCell<Option<IDataObject>> = const { RefCell::new(None) };
    static SAID: RefCell<Option<(DROPIMAGETYPE, String, String)>> = const { RefCell::new(None) };
    /// Not everybody lets us put words beside their pointer.
    static MUTE: Cell<bool> = const { Cell::new(false) };
}

/// Says where the files would go, for the words beside the pointer.
pub fn goes_to(name: &str) {
    THERE.set(name.to_string());
}

/// The files that are being dragged over the window.
pub fn files() -> Vec<PathBuf> {
    FILES.with_borrow(Clone::clone)
}

/// As if these were dragged here.
#[cfg(test)]
pub fn pretend(files: Vec<PathBuf>) {
    FILES.set(files);
}

/// What the keys say: Ctrl copies and Shift moves; else files stay on their
/// drive by being moved, and come to another one as a copy, as in Explorer.
pub fn moves(files: &[PathBuf], to: &std::path::Path, ctrl: bool, shift: bool) -> bool {
    if ctrl != shift {
        return shift;
    }
    let drive = |p: &std::path::Path| p.components().next().map(|c| c.as_os_str().to_ascii_lowercase());
    files.iter().all(|f| drive(f) == drive(to))
}

/// Whether these can go there: not where they are, and no folder into itself.
pub fn fits(files: &[PathBuf], to: &std::path::Path, moved: bool) -> bool {
    !files.is_empty() && files.iter().all(|f| !to.starts_with(f) && !(moved && f.parent() == Some(to)))
}

/// The words beside the pointer: Windows' picture for it, and the two parts.
fn words_for(effect: DROPEFFECT, there: &str) -> (DROPIMAGETYPE, String, String) {
    match effect {
        DROPEFFECT_MOVE if !there.is_empty() => (DROPIMAGE_MOVE, tr("Move to %1").into_owned(), there.into()),
        DROPEFFECT_COPY if !there.is_empty() => (DROPIMAGE_COPY, tr("Copy to %1").into_owned(), there.into()),
        // Outside of the explorer a file is only asked about.
        DROPEFFECT_COPY => (DROPIMAGE_COPY, tr("See who holds it").into_owned(), String::new()),
        _ => (DROPIMAGE_INVALID, String::new(), String::new()),
    }
}

/// Has Windows show these words beside the pointer.
fn say(data: &IDataObject, (image, message, insert): &(DROPIMAGETYPE, String, String)) -> Result<()> {
    let text = |s: &str| {
        let mut to = [0u16; 260];
        // The last place stays 0.
        to[..259].iter_mut().zip(s.encode_utf16()).for_each(|(t, c)| *t = c);
        to
    };
    let words = DROPDESCRIPTION { r#type: *image, szMessage: text(message), szInsert: text(insert) };
    unsafe {
        let format = FORMATETC { cfFormat: RegisterClipboardFormatW(w!("DropDescription")) as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let memory = GlobalAlloc(GMEM_MOVEABLE, size_of::<DROPDESCRIPTION>())?;
        let to = GlobalLock(memory).cast::<DROPDESCRIPTION>();
        if to.is_null() {
            let _ = GlobalFree(Some(memory));
            return Err(windows::core::Error::from_thread());
        }
        to.write(words);
        let _ = GlobalUnlock(memory);
        let medium = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: memory }, pUnkForRelease: Default::default() };
        // Taken over, it is theirs to free.
        data.SetData(&format, &medium, true).inspect_err(|_| {
            let _ = GlobalFree(Some(memory));
        })
    }
}

#[implement(IDropTarget)]
struct Target {
    hwnd: isize,
}

impl Target {
    fn ask(&self, msg: u32, keys: MODIFIERKEYS_FLAGS, at: &POINTL) -> LRESULT {
        let place = (at.y as u32 as isize) << 32 | at.x as u32 as isize;
        unsafe { SendMessageW(HWND(self.hwnd as *mut _), msg, Some(WPARAM(keys.0 as usize)), Some(LPARAM(place))) }
    }

    fn tell(&self, effect: DROPEFFECT) {
        let words = words_for(effect, &THERE.with_borrow(Clone::clone));
        if MUTE.get() || SAID.with_borrow(|s| s.as_ref() == Some(&words)) {
            return;
        }
        // Its own object: what it calls may come back to us.
        if let Some(data) = DATA.with_borrow(Clone::clone) {
            MUTE.set(say(&data, &words).is_err());
        }
        SAID.set(Some(words));
    }

    fn show(&self, how: impl FnOnce(&IDropTargetHelper) -> Result<()>) {
        if let Some(Err(e)) = SHOWS.with_borrow(Clone::clone).as_ref().map(how) {
            crate::log::debug(&format!("what is dragged isn't shown: {e}"));
        }
    }
}

fn point(at: &POINTL) -> POINT {
    POINT { x: at.x, y: at.y }
}

fn effect(answer: LRESULT, allowed: DROPEFFECT) -> DROPEFFECT {
    let wanted = DROPEFFECT(answer.0 as u32);
    if wanted == DROPEFFECT_NONE {
        // Nothing would happen, and so it is said.
        return DROPEFFECT_NONE;
    }
    if allowed & wanted != DROPEFFECT_NONE { wanted } else { allowed & DROPEFFECT_COPY }
}

#[allow(non_snake_case)]
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, how: *mut DROPEFFECT) -> Result<()> {
        FILES.set(data.as_ref().map(files_in).unwrap_or_default());
        // Made for the first drag: it takes Windows a moment, and most windows never see one.
        if SHOWS.with_borrow(Option::is_none) {
            let made = unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) };
            SHOWS.set(made.inspect_err(|e| crate::log::debug(&format!("what is dragged won't be seen here: {e}"))).ok());
        }
        DATA.set(data.cloned());
        SAID.take();
        MUTE.set(false);
        // SAFETY: as in `DragOver`.
        unsafe {
            *how = effect(self.ask(WM_DRAG_OVER, keys, at), *how);
            self.tell(*how);
            self.show(|s| s.DragEnter(HWND(self.hwnd as *mut _), data.as_ref(), &point(at), *how));
        }
        Ok(())
    }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, how: *mut DROPEFFECT) -> Result<()> {
        // SAFETY: OLE hands over what is allowed and wants the answer there.
        unsafe {
            *how = effect(self.ask(WM_DRAG_OVER, keys, at), *how);
            self.tell(*how);
            self.show(|s| s.DragOver(&point(at), *how));
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        FILES.take();
        THERE.take();
        self.tell(DROPEFFECT_NONE);
        DATA.take();
        self.show(|s| unsafe { s.DragLeave() });
        self.ask(WM_DRAG_LEAVE, MODIFIERKEYS_FLAGS(0), &POINTL::default());
        Ok(())
    }
    fn Drop(&self, data: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, how: *mut DROPEFFECT) -> Result<()> {
        FILES.set(data.as_ref().map(files_in).unwrap_or_default());
        // Its picture goes first: what is asked now may take a moment.
        self.show(|s| unsafe { s.Drop(data.as_ref(), &point(at), *how) });
        let done = effect(self.ask(WM_DROPPED, keys, at), unsafe { *how });
        FILES.take();
        THERE.take();
        DATA.take();
        // We move them ourselves. Told of a move, the other program would
        // delete the originals, perhaps before they were moved.
        unsafe { *how = if done == DROPEFFECT_MOVE { DROPEFFECT_NONE } else { done } };
        Ok(())
    }
}

/// The files in what is dragged.
fn files_in(data: &IDataObject) -> Vec<PathBuf> {
    let format = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe {
        let Ok(mut medium) = data.GetData(&format) else { return Vec::new() };
        let drop = HDROP(medium.u.hGlobal.0);
        let files = (0..DragQueryFileW(drop, u32::MAX, None))
            .map(|i| {
                let mut buf = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                let n = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
                PathBuf::from(String::from_utf16_lossy(&buf[..n]))
            })
            .collect();
        ReleaseStgMedium(&mut medium);
        files
    }
}

/// From now on files can be dropped on the window.
pub fn accept(hwnd: HWND) {
    let target: IDropTarget = Target { hwnd: hwnd.0 as isize }.into();
    if let Err(e) = unsafe { RegisterDragDrop(hwnd, &target) } {
        crate::log::debug(&format!("nothing can be dropped here: {e}"));
    }
}

pub fn refuse(hwnd: HWND) {
    unsafe {
        let _ = RevokeDragDrop(hwnd);
        SHOWS.take();
    }
}

/// What is dragged, as a picture, and where in it the pointer is.
#[derive(Clone, PartialEq, Debug)]
pub struct Picture {
    pub pixels: Pixels,
    pub pointer: (i32, i32),
}

/// The picture as Windows' older drawing wants it.
fn bitmap(px: &Pixels) -> Result<HBITMAP> {
    let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: px.w as i32, biHeight: -(px.h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() };
    let mut bits = std::ptr::null_mut();
    unsafe {
        let made = CreateDIBSection(None, &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0)?;
        // SAFETY: the section has w * h pixels of 4 bytes, as many as there are here.
        debug_assert_eq!(px.bgra.len(), (px.w * px.h * 4) as usize);
        std::ptr::copy_nonoverlapping(px.bgra.as_ptr(), bits.cast(), px.bgra.len().min((px.w * px.h * 4) as usize));
        Ok(made)
    }
}

/// Has Windows show this picture at the pointer, with words beside it.
fn wear(data: &IDataObject, picture: &Picture) -> Result<()> {
    /// No colour stands for "nothing": the picture says itself what is clear.
    const NO_KEY: COLORREF = COLORREF(0xFFFF_FFFF);
    unsafe {
        let helper: IDragSourceHelper2 = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER)?;
        helper.SetFlags(DSH_ALLOWDROPDESCRIPTIONTEXT.0 as u32)?;
        let made = bitmap(&picture.pixels)?;
        let image = SHDRAGIMAGE { sizeDragImage: SIZE { cx: picture.pixels.w as i32, cy: picture.pixels.h as i32 }, ptOffset: POINT { x: picture.pointer.0, y: picture.pointer.1 }, hbmpDragImage: made, crColorKey: NO_KEY };
        // When it works, the picture belongs to Windows.
        helper.InitializeFromBitmap(&image, data).inspect_err(|_| {
            let _ = DeleteObject(made.into());
        })
    }
}

/// Drags files out of the window until they are dropped. Messages go on being
/// handled meanwhile.
pub fn drag(hwnd: HWND, files: &[PathBuf], picture: Option<&Picture>) -> Result<()> {
    unsafe {
        let ids: Vec<_> = files.iter().map(|f| ILCreateFromPathW(&HSTRING::from(f.as_path()))).filter(|id| !id.is_null()).collect();
        let done = (|| {
            if ids.is_empty() {
                return Ok(());
            }
            let list: Vec<*const _> = ids.iter().map(|id| id.cast_const()).collect();
            let data: IDataObject = SHCreateShellItemArrayFromIDLists(&list)?.BindToHandler(None, &BHID_DataObject)?;
            if let Some(Err(e)) = picture.map(|p| wear(&data, p)) {
                // Then Windows shows its own.
                crate::log::debug(&format!("the picture of what is dragged: {e}"));
            }
            SHDoDragDrop(Some(hwnd), &data, None::<&IDropSource>, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK).map(drop)
        })();
        for id in ids {
            ILFree(Some(id));
        }
        done
    }
}

/// Ctrl and Shift, from what comes with a drag.
pub fn keys(wparam: WPARAM) -> (bool, bool) {
    (wparam.0 as u32 & MK_CONTROL.0 != 0, wparam.0 as u32 & MK_SHIFT.0 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_words_beside_the_pointer_say_what_will_happen() {
        assert_eq!(words_for(DROPEFFECT_MOVE, "Work"), (DROPIMAGE_MOVE, "Move to %1".into(), "Work".into()));
        assert_eq!(words_for(DROPEFFECT_COPY, "Work"), (DROPIMAGE_COPY, "Copy to %1".into(), "Work".into()));
        assert_eq!(words_for(DROPEFFECT_COPY, "").1, "See who holds it");
        assert_eq!(words_for(DROPEFFECT_NONE, "Work").0, DROPIMAGE_INVALID, "Windows' own sign that it can't");
        let all = DROPEFFECT_COPY | DROPEFFECT_MOVE;
        assert_eq!((effect(LRESULT(0), all), effect(LRESULT(2), all), effect(LRESULT(2), DROPEFFECT_COPY)), (DROPEFFECT_NONE, DROPEFFECT_MOVE, DROPEFFECT_COPY));
    }

    /// Windows takes the picture and the words, for a real file.
    #[test]
    fn a_dragged_file_wears_its_picture() {
        use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
        let dir = crate::kept::TestDir::new("drag");
        let file = dir.0.join("a.txt");
        std::fs::write(&file, "x").unwrap();
        unsafe {
            OleInitialize(None).unwrap();
            let id = ILCreateFromPathW(&HSTRING::from(file.as_path()));
            {
                let data: IDataObject = SHCreateShellItemArrayFromIDLists(&[id.cast_const()]).unwrap().BindToHandler(None, &BHID_DataObject).unwrap();
                assert_eq!(files_in(&data).len(), 1);
                wear(&data, &Picture { pixels: Pixels { w: 8, h: 4, bgra: vec![0x80; 8 * 4 * 4] }, pointer: (2, 6) }).unwrap();
                say(&data, &words_for(DROPEFFECT_MOVE, "Work")).unwrap();
                let format = |name| FORMATETC { cfFormat: RegisterClipboardFormatW(name) as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
                assert!(data.QueryGetData(&format(w!("DragImageBits"))).is_ok() && data.QueryGetData(&format(w!("DropDescription"))).is_ok());
            }
            ILFree(Some(id));
            OleUninitialize();
        }
    }

    #[test]
    fn on_one_drive_files_are_moved_and_to_another_copied() {
        let f = [PathBuf::from(r"C:\a\x.txt")];
        assert!(moves(&f, Path::new(r"c:\b"), false, false));
        assert!(!moves(&f, Path::new(r"D:\b"), false, false));
        assert!(!moves(&f, Path::new(r"C:\b"), true, false), "Ctrl copies");
        assert!(moves(&f, Path::new(r"D:\b"), false, true), "Shift moves");
        assert!(!moves(&[f[0].clone(), r"D:\y".into()], Path::new(r"C:\b"), false, false), "one of them comes from elsewhere");
    }

    #[test]
    fn nothing_goes_into_itself_or_to_where_it_is() {
        let f = [PathBuf::from(r"C:\a")];
        assert!(!fits(&f, Path::new(r"C:\a\b"), false) && !fits(&f, Path::new(r"C:\a"), true));
        assert!(!fits(&f, Path::new(r"C:\"), true), "it is there");
        assert!(fits(&f, Path::new(r"C:\"), false), "a copy beside it");
        assert!(fits(&f, Path::new(r"C:\ab"), true) && !fits(&[], Path::new(r"C:\"), false));
    }
}
