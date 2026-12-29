// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! What a screen reader is told about the window. The window draws itself, so
//! Windows knows nothing of what is on it: while somebody listens, all that is
//! drawn is written down with its words, and this hands it on (UI Automation).

// Windows' own names, in patterns.
#![allow(non_upper_case_globals)]

use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::{BOOL, Error, HRESULT, IUnknown, Result, implement};
use windows_core::IUnknownImpl;

use crate::layout::RectF;

/// Something is wanted of the element with the number in WPARAM: one of the
/// below, in LPARAM.
pub const WM_SPOKEN: u32 = WM_APP + 20;
pub const PRESS: isize = 0;
pub const CHOOSE: isize = 1;
/// Beside what is chosen already.
pub const ADD: isize = 2;
/// The reader looks at it. That changes nothing but where the keyboard is.
pub const LOOK: isize = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Button,
    Row,
    Tab,
    Edit,
    Text,
}

/// One thing on the window.
#[derive(Clone, PartialEq, Debug)]
pub struct Element {
    /// Tells it from the others, also when it is drawn again.
    pub id: i32,
    pub kind: Kind,
    pub name: String,
    pub r: RectF,
    pub chosen: bool,
}

/// A number for a thing that stays the same as long as it is that thing.
pub fn id_of(what: &impl Hash) -> i32 {
    let mut h = DefaultHasher::new();
    what.hash(&mut h);
    (h.finish() & 0x3FFF_FFFF) as i32
}

#[derive(Default)]
struct Shown {
    window: HWND,
    scale: f32,
    all: Vec<Element>,
    /// Where the keyboard is.
    focus: Option<i32>,
}

thread_local! {
    /// Asked for only on the window's thread: COM brings the calls here.
    static SHOWN: RefCell<Rc<Shown>> = RefCell::default();
}

fn shown() -> Rc<Shown> {
    SHOWN.with_borrow(Rc::clone)
}

/// Whether anybody listens.
pub fn is_heard() -> bool {
    unsafe { UiaClientsAreListening() }.as_bool()
}

/// The window was drawn again.
pub fn show(window: HWND, scale: f32, all: Vec<Element>, focus: Option<i32>) {
    let before = shown();
    let ids = |all: &[Element]| all.iter().map(|e| e.id).collect::<Vec<_>>();
    let other = ids(&before.all) != ids(&all);
    let moved = focus.is_some() && focus != before.focus;
    SHOWN.set(Rc::new(Shown { window, scale, all, focus }));
    unsafe {
        let root: IRawElementProviderSimple = Root.into();
        if other {
            let _ = UiaRaiseStructureChangedEvent(&root, StructureChangeType_ChildrenInvalidated, std::ptr::null_mut(), 0);
        }
        if let Some(id) = focus.filter(|_| moved) {
            let one: IRawElementProviderSimple = One(id).into();
            let _ = UiaRaiseAutomationEvent(&one, UIA_AutomationFocusChangedEventId);
        }
    }
}

/// What the window answers to WM_GETOBJECT. None: it is about something else.
pub fn answer(window: HWND, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    (lparam.0 as i32 == UiaRootObjectId).then(|| unsafe {
        let root: IRawElementProviderSimple = Root.into();
        UiaReturnRawElementProvider(window, wparam, lparam, &root)
    })
}

/// The window goes: nobody may ask it anything any more.
pub fn end(window: HWND) {
    SHOWN.set(Rc::default());
    unsafe { UiaReturnRawElementProvider(window, WPARAM(0), LPARAM(0), None::<&IRawElementProviderSimple>) };
}

fn gone() -> Error {
    Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}

/// Nothing there, which is no error.
fn nothing<T>() -> Result<T> {
    Err(Error::empty())
}

fn on_screen(s: &Shown, r: RectF) -> UiaRect {
    let mut at = POINT::default();
    let _ = unsafe { ClientToScreen(s.window, &mut at) };
    let k = f64::from(s.scale);
    UiaRect { left: f64::from(at.x) + f64::from(r.x) * k, top: f64::from(at.y) + f64::from(r.y) * k, width: f64::from(r.w) * k, height: f64::from(r.h) * k }
}

// Not agile: every call is brought to the window's thread, where what is shown is.
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot, Agile = false)]
struct Root;

#[allow(non_snake_case)]
impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        nothing()
    }
    fn GetPropertyValue(&self, _: UIA_PROPERTY_ID) -> Result<VARIANT> {
        // Windows knows the window itself.
        Ok(VARIANT::default())
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(shown().window) }
    }
}

#[allow(non_snake_case)]
impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, to: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let s = shown();
        let one = match to {
            NavigateDirection_FirstChild => s.all.first(),
            NavigateDirection_LastChild => s.all.last(),
            _ => None,
        };
        one.map_or_else(nothing, |e| Ok(One(e.id).into()))
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(UiaRect::default())
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root.into())
    }
}

#[allow(non_snake_case)]
impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let s = shown();
        let has = |e: &&Element| {
            let r = on_screen(&s, e.r);
            (r.left..r.left + r.width).contains(&x) && (r.top..r.top + r.height).contains(&y)
        };
        // The smallest: a button on a row, not the row.
        let area = |e: &&Element| (e.r.w * e.r.h) as i64;
        s.all.iter().filter(has).min_by_key(area).map_or_else(nothing, |e| Ok(One(e.id).into()))
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        shown().focus.map_or_else(nothing, |id| Ok(One(id).into()))
    }
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IInvokeProvider, ISelectionItemProvider, IValueProvider, Agile = false)]
struct One(i32);

impl One {
    /// The element as it is now, and its place among the others.
    fn now(&self) -> Result<(Rc<Shown>, usize)> {
        let s = shown();
        let at = s.all.iter().position(|e| e.id == self.0).ok_or_else(gone)?;
        Ok((s, at))
    }

    fn element(&self) -> Result<Element> {
        self.now().map(|(s, at)| s.all[at].clone())
    }

    /// Later: the reader waits for the answer to this call first.
    fn want(&self, what: isize) -> Result<()> {
        let (s, _) = self.now()?;
        unsafe { PostMessageW(Some(s.window), WM_SPOKEN, WPARAM(self.0 as usize), LPARAM(what)) }
    }
}

#[allow(non_snake_case)]
impl IRawElementProviderSimple_Impl for One_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }
    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        let kind = self.element()?.kind;
        match pattern {
            UIA_InvokePatternId if matches!(kind, Kind::Button | Kind::Row) => Ok(self.to_interface::<IInvokeProvider>().into()),
            UIA_SelectionItemPatternId if matches!(kind, Kind::Row | Kind::Tab) => Ok(self.to_interface::<ISelectionItemProvider>().into()),
            UIA_ValuePatternId if kind == Kind::Edit => Ok(self.to_interface::<IValueProvider>().into()),
            _ => nothing(),
        }
    }
    fn GetPropertyValue(&self, what: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let e = self.element()?;
        Ok(match what {
            UIA_NamePropertyId => VARIANT::from(e.name.as_str()),
            UIA_ControlTypePropertyId => VARIANT::from(
                match e.kind {
                    Kind::Button => UIA_ButtonControlTypeId,
                    Kind::Row => UIA_ListItemControlTypeId,
                    Kind::Tab => UIA_TabItemControlTypeId,
                    Kind::Edit => UIA_EditControlTypeId,
                    Kind::Text => UIA_TextControlTypeId,
                }
                .0,
            ),
            UIA_IsEnabledPropertyId | UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => VARIANT::from(true),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(matches!(e.kind, Kind::Row | Kind::Edit)),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(shown().focus == Some(e.id)),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}

#[allow(non_snake_case)]
impl IRawElementProviderFragment_Impl for One_Impl {
    fn Navigate(&self, to: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let (s, at) = self.now()?;
        let next = match to {
            NavigateDirection_Parent => return Ok(Root.into()),
            NavigateDirection_NextSibling => s.all.get(at + 1),
            NavigateDirection_PreviousSibling => at.checked_sub(1).and_then(|i| s.all.get(i)),
            _ => None,
        };
        next.map_or_else(nothing, |e| Ok(One(e.id).into()))
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        unsafe {
            let ids = SafeArrayCreateVector(VT_I4, 0, 2);
            if ids.is_null() {
                return Err(gone());
            }
            for (i, v) in [UiaAppendRuntimeId as i32, self.0].iter().enumerate() {
                SafeArrayPutElement(ids, &(i as i32), (&raw const *v).cast())?;
            }
            Ok(ids)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let (s, at) = self.now()?;
        Ok(on_screen(&s, s.all[at].r))
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        let _ = unsafe { SetFocus(Some(shown().window)) };
        // Looked at is not pressed: a button only when it is meant.
        if matches!(self.element()?.kind, Kind::Row | Kind::Edit) { self.want(LOOK) } else { Ok(()) }
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root.into())
    }
}

#[allow(non_snake_case)]
impl IInvokeProvider_Impl for One_Impl {
    fn Invoke(&self) -> Result<()> {
        self.want(PRESS)
    }
}

#[allow(non_snake_case)]
impl ISelectionItemProvider_Impl for One_Impl {
    fn Select(&self) -> Result<()> {
        self.want(CHOOSE)
    }
    fn AddToSelection(&self) -> Result<()> {
        if self.element()?.chosen { Ok(()) } else { self.want(ADD) }
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        Ok(())
    }
    fn IsSelected(&self) -> Result<BOOL> {
        Ok(self.element()?.chosen.into())
    }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        Ok(Root.into())
    }
}

#[allow(non_snake_case)]
impl IValueProvider_Impl for One_Impl {
    fn SetValue(&self, _: &windows::core::PCWSTR) -> Result<()> {
        // It is typed into with the keyboard.
        Err(Error::from_hresult(windows::Win32::Foundation::E_NOTIMPL))
    }
    fn Value(&self) -> Result<windows::core::BSTR> {
        Ok(self.element()?.name.split_once(": ").map(|n| n.1).unwrap_or_default().into())
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(false.into())
    }
}

/// Texts and what can be pressed, put together in the order one reads them.
/// `pressed`: where, what kind, the number, the words for one that has only a
/// picture, and whether it is chosen. What lies under a menu isn't there.
pub fn elements(texts: &[(RectF, String)], pressed: Vec<(RectF, Kind, i32, &'static str, bool)>, sidebar: f32) -> Vec<Element> {
    let middle = |r: &RectF| (r.x + r.w.min(4.0) / 2.0, r.y + r.h / 2.0);
    let mut own: Vec<Vec<&str>> = vec![Vec::new(); pressed.len()];
    let mut free = Vec::new();
    for (r, words) in texts.iter().filter(|t| !t.1.trim().is_empty()) {
        let (x, y) = middle(r);
        // The topmost, as with the mouse.
        match pressed.iter().rposition(|p| p.0.contains(x, y)) {
            Some(i) => own[i].push(words),
            None => free.push((r, words)),
        }
    }
    let mut all: Vec<Element> = pressed
        .into_iter()
        .zip(own)
        .map(|((r, kind, id, label, chosen), own)| {
            let words = own.join(", ");
            let name = match (kind, label.is_empty(), words.is_empty()) {
                (Kind::Edit, ..) => format!("{label}: {words}"),
                (_, _, true) => label.to_string(),
                (_, true, false) => words,
                (_, false, false) => format!("{words}, {label}"),
            };
            Element { id, kind, name, r, chosen }
        })
        .filter(|e| !e.name.is_empty())
        .collect();
    all.extend(free.into_iter().map(|(r, words)| Element { id: id_of(&("text", r.x as i32, r.y as i32)), kind: Kind::Text, name: words.clone(), r: *r, chosen: false }));
    all.sort_by_key(|e| (e.r.x >= sidebar, e.r.y as i32, e.r.x as i32));
    // Two of one number would be one to the reader.
    let mut seen = std::collections::HashSet::new();
    all.retain(|e| seen.insert(e.id));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_drawn_is_told_in_the_order_one_reads_it() {
        let r = |x: f32, y: f32, w: f32, h: f32| RectF { x, y, w, h };
        let texts = [(r(210.0, 10.0, 300.0, 30.0), "Title".to_string()), (r(230.0, 105.0, 80.0, 20.0), "a.txt".into()), (r(400.0, 105.0, 80.0, 20.0), "5 MB".into()), (r(20.0, 50.0, 80.0, 20.0), "Home".into()), (r(0.0, 0.0, 9.0, 9.0), " ".into())];
        let pressed = vec![
            (r(200.0, 100.0, 400.0, 30.0), Kind::Row, 1, "", true),
            (r(200.0, 60.0, 30.0, 30.0), Kind::Button, 2, "Back", false),
            (r(10.0, 45.0, 180.0, 30.0), Kind::Tab, 3, "", false),
            (r(300.0, 60.0, 30.0, 30.0), Kind::Edit, 4, "Search", false),
            (r(400.0, 60.0, 30.0, 30.0), Kind::Button, 5, "", false),
            (r(500.0, 60.0, 30.0, 30.0), Kind::Button, 2, "Twice", false),
        ];
        let all = elements(&texts, pressed, 200.0);
        assert_eq!(all.iter().map(|e| (e.kind, e.name.as_str())).collect::<Vec<_>>(), [(Kind::Tab, "Home"), (Kind::Text, "Title"), (Kind::Button, "Back"), (Kind::Edit, "Search: "), (Kind::Row, "a.txt, 5 MB")]);
        assert!(all[4].chosen && id_of(&"a") == id_of(&"a") && id_of(&"a") != id_of(&"b"));
    }
}
