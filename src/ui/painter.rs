// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! Painter: a small drawing toolkit over Direct2D + DirectWrite.
//!
//! All coordinates are DIPs from the window's top-left corner; they are scaled
//! to the monitor's DPI so text stays crisp. PixelPerch's painter without what
//! only the island needs (mirroring, lights, drawings in SVG).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::UI::Composition::CompositionDrawingSurface;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_LAYER_PARAMETERS1, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_LINE_JOIN_ROUND, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_MAP_OPTIONS_READ, ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext, ID2D1PathGeometry, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_HIT_TEST_METRICS, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::System::WinRT::Composition::ICompositionDrawingSurfaceInterop;
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};

use crate::config::{Rgba, Theme};
use crate::lang::{self, tr};
use crate::layout::RectF;
use crate::render::image::Pixels;
use crate::ui::field::Boxes;
use crate::ui::motion::{Motion, Moved};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// How one line of text looks; what is too long ends in "…".
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: u16,
    pub color: Rgba,
    pub align: Align,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self { size: 13.0, weight: 400, color: Rgba(0xFF, 0xFF, 0xFF, 0xFF), align: Align::Left }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum Family {
    Text,
    Icon,
    Code,
}

/// Text formats are cached by (size in tenths, weight, family, align, language).
#[derive(Default)]
pub struct TextCache {
    formats: RefCell<HashMap<(u32, u16, Family, Align, &'static str), IDWriteTextFormat>>,
    /// What was written and where, while a screen reader wants to know.
    pub heard: RefCell<Option<Vec<(RectF, String)>>>,
    /// Where things were a frame ago: for a picture that is drawn once all stand still.
    pub motion: Motion,
    /// The boxes one can type into, as they were drawn: for the mouse.
    pub boxes: Boxes,
}

fn d2d_color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.0 as f32 / 255.0, g: c.1 as f32 / 255.0, b: c.2 as f32 / 255.0, a: c.3 as f32 / 255.0 }
}

fn d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h }
}

pub struct Painter<'a> {
    pub ctx: ID2D1DeviceContext,
    pub theme: &'a Theme,
    dwrite: &'a IDWriteFactory,
    cache: &'a TextCache,
    brush: ID2D1SolidColorBrush,
}

/// Sets `ctx` up for DIPs at `scale`. The surface may be an atlas: `offset`
/// (pixels) is where ours starts, another place each time. The scale is in the
/// transform, not the DPI: there Direct2D rounds text to whole DIPs of the
/// atlas, and it would shake from one frame to the next.
fn place(ctx: &ID2D1DeviceContext, scale: f32, offset: POINT) {
    unsafe {
        ctx.SetDpi(96.0, 96.0);
        ctx.SetTransform(&Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: offset.x as f32, m32: offset.y as f32 });
    }
}

/// Begins drawing on a composition surface, runs `f`, ends drawing.
/// The surface is cleared to transparent first.
pub fn draw_on<F: FnOnce(&mut Painter)>(
    surface: &CompositionDrawingSurface,
    dwrite: &IDWriteFactory,
    cache: &TextCache,
    theme: &Theme,
    scale: f32,
    f: F,
) -> Result<()> {
    unsafe {
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        let mut offset = POINT::default();
        let ctx: ID2D1DeviceContext = interop.BeginDraw(None, &mut offset)?;
        place(&ctx, scale, offset);
        ctx.Clear(Some(&D2D1_COLOR_F::default()));
        let brush = ctx.CreateSolidColorBrush(&d2d_color(theme.text), None)?;
        f(&mut Painter { ctx, theme, dwrite, cache, brush });
        interop.EndDraw()
    }
}

/// Draws `size` DIPs at `scale` into pixels of its own, on nothing.
pub fn to_pixels(d2d: &ID2D1Device, dwrite: &IDWriteFactory, cache: &TextCache, theme: &Theme, size: (f32, f32), scale: f32, f: impl FnOnce(&mut Painter)) -> Result<Pixels> {
    let (w, h) = ((size.0 * scale) as u32, (size.1 * scale) as u32);
    unsafe {
        let ctx = d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        let mut how = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };
        let size = D2D_SIZE_U { width: w, height: h };
        let target = ctx.CreateBitmap(size, None, 0, &how)?;
        how.bitmapOptions = D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW;
        let read = ctx.CreateBitmap(size, None, 0, &how)?;
        ctx.SetTarget(&target);
        ctx.BeginDraw();
        place(&ctx, scale, POINT::default());
        ctx.Clear(Some(&D2D1_COLOR_F::default()));
        let brush = ctx.CreateSolidColorBrush(&d2d_color(theme.text), None)?;
        f(&mut Painter { ctx: ctx.clone(), theme, dwrite, cache, brush });
        ctx.EndDraw(None, None)?;
        read.CopyFromBitmap(None, &target, None)?;
        let map = read.Map(D2D1_MAP_OPTIONS_READ)?;
        // SAFETY: Direct2D gives `h` lines, `pitch` bytes from one to the next.
        let row = |y: u32| std::slice::from_raw_parts(map.bits.add((y * map.pitch) as usize), w as usize * 4);
        let bgra = (0..h).flat_map(|y| row(y).iter().copied()).collect();
        read.Unmap()?;
        Ok(Pixels { w, h, bgra })
    }
}

/// A font that came with Windows 11, and whether this PC has it.
struct NewFont {
    name: PCWSTR,
    here: OnceLock<bool>,
}

// SAFETY: the name is a static string.
unsafe impl Sync for NewFont {}

static TEXT_FONT: NewFont = NewFont { name: w!("Segoe UI Variable Text"), here: OnceLock::new() };
static ICON_FONT: NewFont = NewFont { name: w!("Segoe Fluent Icons"), here: OnceLock::new() };

fn has_font(dwrite: &IDWriteFactory, name: PCWSTR) -> bool {
    let (mut all, mut index, mut there) = (None, 0, windows::core::BOOL(0));
    unsafe {
        let asked = dwrite.GetSystemFontCollection(&mut all, false);
        asked.is_ok() && all.is_some_and(|f| f.FindFamilyName(name, &mut index, &mut there).is_ok()) && there.as_bool()
    }
}

impl Painter<'_> {
    fn set(&self, c: Rgba) {
        unsafe { self.brush.SetColor(&d2d_color(c)) }
    }

    fn has(&self, font: &NewFont) -> bool {
        *font.here.get_or_init(|| has_font(self.dwrite, font.name))
    }

    fn format(&self, size: f32, weight: u16, fam: Family, align: Align) -> Option<IDWriteTextFormat> {
        let locale = lang::locale();
        let key = ((size * 10.0).round() as u32, weight, fam, align, locale);
        if let Some(f) = self.cache.formats.borrow().get(&key) {
            return Some(f.clone());
        }
        let family = match fam {
            Family::Text if self.has(&TEXT_FONT) => TEXT_FONT.name,
            Family::Text => w!("Segoe UI"),
            Family::Icon if self.has(&ICON_FONT) => ICON_FONT.name,
            Family::Icon => w!("Segoe MDL2 Assets"),
            Family::Code => w!("Consolas"),
        };
        unsafe {
            let f = self
                .dwrite
                .CreateTextFormat(family, None, DWRITE_FONT_WEIGHT(i32::from(weight)), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, &HSTRING::from(locale))
                .ok()?;
            let _ = f.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            if let Ok(sign) = self.dwrite.CreateEllipsisTrimmingSign(&f) {
                let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                let _ = f.SetTrimming(&trim, &sign);
            }
            self.cache.formats.borrow_mut().insert(key, f.clone());
            Some(f)
        }
    }

    pub fn round_rect(&mut self, r: RectF, radius: f32, c: Rgba) {
        self.set(c);
        let rr = D2D1_ROUNDED_RECT { rect: d2d_rect(r), radiusX: radius, radiusY: radius };
        unsafe { self.ctx.FillRoundedRectangle(&rr, &self.brush) }
    }

    /// The outline of a rounded rectangle, `width` thick, just inside `r`.
    pub fn round_rect_stroke(&mut self, r: RectF, radius: f32, width: f32, c: Rgba) {
        self.set(c);
        let half = width / 2.0;
        let rr = D2D1_ROUNDED_RECT { rect: d2d_rect(r.inset(half)), radiusX: (radius - half).max(0.0), radiusY: (radius - half).max(0.0) };
        unsafe { self.ctx.DrawRoundedRectangle(&rr, &self.brush, width, None) }
    }

    /// Where things are that are on their way.
    pub fn motion(&self) -> &Motion {
        &self.cache.motion
    }

    /// Draws something that is on its way. What can be clicked in it is where it
    /// belongs already.
    pub fn moved<T>(&mut self, m: Moved, draw: impl FnOnce(&mut Painter) -> T) -> T {
        if m.is_still() {
            return draw(self);
        }
        const ALL: D2D_RECT_F = D2D_RECT_F { left: f32::MIN, top: f32::MIN, right: f32::MAX, bottom: f32::MAX };
        let (s, (x, y)) = (m.scale, m.about);
        let on_its_way = Matrix3x2 { m11: s, m12: 0.0, m21: 0.0, m22: s, m31: x - s * x + m.by.0, m32: y - s * y + m.by.1 };
        let mut before = Matrix3x2::default();
        // SAFETY: plain calls; the layer goes before the transform is what it was.
        unsafe {
            self.ctx.GetTransform(&mut before);
            self.ctx.SetTransform(&(on_its_way * before));
            let layer = D2D1_LAYER_PARAMETERS1 { contentBounds: ALL, maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, maskTransform: Matrix3x2::identity(), opacity: m.seen, ..Default::default() };
            if m.seen < 1.0 {
                self.ctx.PushLayer(&layer, None);
            }
            let drawn = draw(self);
            if m.seen < 1.0 {
                self.ctx.PopLayer();
            }
            self.ctx.SetTransform(&before);
            drawn
        }
    }

    /// Clips drawing to `r` until `pop_clip`.
    pub fn push_clip(&mut self, r: RectF) {
        unsafe { self.ctx.PushAxisAlignedClip(&d2d_rect(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) }
    }

    pub fn pop_clip(&mut self) {
        unsafe { self.ctx.PopAxisAlignedClip() }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, c: Rgba) {
        self.set(c);
        let e = D2D1_ELLIPSE { point: Vector2 { x: cx, y: cy }, radiusX: radius, radiusY: radius };
        unsafe { self.ctx.FillEllipse(&e, &self.brush) }
    }

    /// Words of the window's own, in the language it is in.
    pub fn text(&mut self, s: &str, r: RectF, st: &TextStyle) {
        self.name(&tr(s), r, st);
    }

    /// The name of a file, a program or a person: as it is, in any language.
    pub fn name(&mut self, s: &str, r: RectF, st: &TextStyle) {
        self.hear(s, r, st);
        self.draw_string(s, r, Family::Text, st);
    }

    fn hear(&self, s: &str, r: RectF, st: &TextStyle) {
        if let Some(heard) = &mut *self.cache.heard.borrow_mut() {
            // Where the words are, not all the room they have.
            let w = r.w.min(s.chars().count() as f32 * st.size * 0.6);
            let x = match st.align {
                Align::Left => r.x,
                Align::Center => r.x + (r.w - w) / 2.0,
                Align::Right => r.right() - w,
            };
            heard.push((RectF { x, w, ..r }, s.to_string()));
        }
    }

    /// What is drawn here is only for the eye.
    pub fn unheard(&mut self, draw: impl FnOnce(&mut Painter)) {
        let heard = self.cache.heard.borrow_mut().take();
        draw(self);
        *self.cache.heard.borrow_mut() = heard;
    }

    /// Something is laid over all that was drawn: only what comes now is heard.
    pub fn over(&self) {
        if let Some(heard) = &mut *self.cache.heard.borrow_mut() {
            heard.clear();
        }
    }

    /// A Segoe Fluent Icons glyph centred in `r`.
    pub fn icon(&mut self, glyph: char, r: RectF, size: f32, c: Rgba) {
        let mut buf = [0u8; 4];
        self.draw_string(glyph.encode_utf8(&mut buf), r, Family::Icon, &TextStyle { size, weight: 400, color: c, align: Align::Center });
    }

    fn draw_string(&mut self, s: &str, r: RectF, fam: Family, st: &TextStyle) {
        let Some(f) = self.format(st.size, st.weight, fam, st.align) else { return };
        self.set(st.color);
        unsafe { self.ctx.DrawText(&HSTRING::from(s), &f, &d2d_rect(r), &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL) };
    }

    /// A line of code whose `pieces` have colours of their own: where each
    /// begins and how long it is, in UTF-16.
    pub fn coloured(&mut self, s: &str, r: RectF, st: &TextStyle, pieces: impl Iterator<Item = (u32, u32, Rgba)>) {
        let Some(f) = self.format(st.size, st.weight, Family::Code, Align::Left) else { return };
        let wide: Vec<u16> = s.encode_utf16().collect();
        // SAFETY: plain calls on objects that live until the end.
        unsafe {
            let Ok(layout) = self.dwrite.CreateTextLayout(&wide, &f, r.w, r.h) else { return };
            for (from, length, colour) in pieces {
                if let Ok(brush) = self.ctx.CreateSolidColorBrush(&d2d_color(colour), None) {
                    let _ = layout.SetDrawingEffect(&brush, DWRITE_TEXT_RANGE { startPosition: from, length });
                }
            }
            self.set(st.color);
            self.ctx.DrawTextLayout(Vector2 { x: r.x, y: r.y }, &layout, &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
    }

    /// The width words of ours take in style `st` (DIPs).
    /// The same, and a little smaller where that saves it from being cut off:
    /// what is short in English can be long in another language.
    pub fn text_fit(&mut self, s: &str, r: RectF, st: &TextStyle) {
        let st = self.fitted(s, r.w, st);
        self.text(s, r, &st);
    }

    pub fn fitted(&self, s: &str, room: f32, st: &TextStyle) -> TextStyle {
        const LEAST: f32 = 0.8;
        let w = self.text_width(s, st);
        let part = if w > room { (room / w).max(LEAST) } else { 1.0 };
        TextStyle { size: (st.size * part * 10.0).floor() / 10.0, ..*st }
    }

    pub fn text_width(&self, s: &str, st: &TextStyle) -> f32 {
        self.name_width(&tr(s), st)
    }

    /// The same for a name.
    pub fn name_width(&self, s: &str, st: &TextStyle) -> f32 {
        if s.is_empty() {
            return 0.0;
        }
        let Some(f) = self.format(st.size, st.weight, Family::Text, Align::Left) else { return 0.0 };
        let wide: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let Ok(layout) = self.dwrite.CreateTextLayout(&wide, &f, f32::MAX, st.size * 2.0) else { return 0.0 };
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m).map_or(0.0, |()| m.widthIncludingTrailingWhitespace)
        }
    }

    /// How far right each of these places in a name is, given as bytes of it.
    pub fn name_stops(&self, s: &str, bytes: &[usize], st: &TextStyle) -> Vec<f32> {
        let none = || vec![0.0; bytes.len()];
        let Some(f) = self.format(st.size, st.weight, Family::Text, Align::Left) else { return none() };
        let wide: Vec<u16> = s.encode_utf16().collect();
        let Ok(layout) = (unsafe { self.dwrite.CreateTextLayout(&wide, &f, f32::MAX, st.size * 2.0) }) else { return none() };
        let (mut units, mut last) = (0, 0);
        bytes
            .iter()
            .map(|b| {
                units += s[last..*b].encode_utf16().count() as u32;
                last = *b;
                let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
                // SAFETY: Windows writes two numbers and one struct.
                unsafe { layout.HitTestTextPosition(units, false, &mut x, &mut y, &mut m) }.map_or(0.0, |()| x)
            })
            .collect()
    }

    pub fn boxes(&self) -> &Boxes {
        &self.cache.boxes
    }

    /// Draws a bitmap scaled to exactly `r`.
    pub fn image(&mut self, bmp: &ID2D1Bitmap1, r: RectF) {
        unsafe {
            let _ = self.ctx.DrawBitmap(bmp, Some(&d2d_rect(r)), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None);
        }
    }

    /// Draws a bitmap as large as fits into `r`, in its middle, never larger
    /// than it is.
    pub fn picture(&mut self, bmp: &ID2D1Bitmap1, r: RectF) {
        let (size, mut now) = (unsafe { bmp.GetPixelSize() }, Matrix3x2::default());
        unsafe { self.ctx.GetTransform(&mut now) };
        let (w, h) = (size.width as f32 / now.m11, size.height as f32 / now.m11);
        let k = (r.w / w).min(r.h / h).min(1.0);
        self.image(bmp, RectF { x: r.x + (r.w - w * k) / 2.0, y: r.y + (r.h - h * k) / 2.0, w: w * k, h: h * k });
    }

    /// A line of text whose letters are all equally wide.
    pub fn code(&mut self, s: &str, r: RectF, st: &TextStyle) {
        self.draw_string(s, r, Family::Code, st);
    }

    /// A path through `pts`: filled and closed, or stroked open with round
    /// caps and joins.
    fn geometry(&self, pts: &[Vector2], fill: bool) -> Option<ID2D1PathGeometry> {
        if pts.len() < 2 {
            return None;
        }
        unsafe {
            let geo = self.ctx.GetFactory().ok()?.CreatePathGeometry().ok()?;
            let sink = geo.Open().ok()?;
            let begin = if fill { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW };
            sink.BeginFigure(pts[0], begin);
            sink.AddLines(&pts[1..]);
            sink.EndFigure(if fill { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            sink.Close().ok()?;
            Some(geo)
        }
    }

    fn path(&mut self, pts: &[Vector2], fill: bool, width: f32, c: Rgba) {
        let Some(geo) = self.geometry(pts, fill) else { return };
        self.set(c);
        unsafe {
            let Ok(factory) = self.ctx.GetFactory() else { return };
            if fill {
                self.ctx.FillGeometry(&geo, &self.brush, None);
                return;
            }
            let props = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                ..Default::default()
            };
            let style = factory.CreateStrokeStyle(&props, None).ok();
            self.ctx.DrawGeometry(&geo, &self.brush, width, style.as_ref());
        }
    }

    /// A round-capped line (or polyline).
    pub fn stroke(&mut self, pts: &[Vector2], width: f32, c: Rgba) {
        self.path(pts, false, width, c);
    }

    /// An area chart as Windows' Task Manager draws it: straight from one
    /// reading to the next, over a tint. Values are in 0..=1, oldest first,
    /// across all of `r`.
    pub fn area_chart(&mut self, values: &[f32], r: RectF, c: Rgba) {
        if values.len() < 2 {
            return;
        }
        let step = r.w / (values.len() - 1) as f32;
        let line: Vec<Vector2> = values.iter().enumerate().map(|(i, v)| Vector2 { x: r.x + i as f32 * step, y: r.bottom() - v * r.h }).collect();
        let area: Vec<Vector2> = line.iter().copied().chain([Vector2 { x: r.right(), y: r.bottom() }, Vector2 { x: r.x, y: r.bottom() }]).collect();
        if let Some(geo) = self.geometry(&area, true) {
            self.set(c.at(0x38));
            unsafe { self.ctx.FillGeometry(&geo, &self.brush, None) }
        }
        self.stroke(&line, 1.3, c);
    }
}

/// Draws without a window, for tests; a picture of it is kept in the folder
/// PIXELR_SHOTS names (as BGRA, "name-WxH.raw").
#[cfg(test)]
pub mod shot {
    use super::*;
    use windows::Win32::Graphics::Direct2D::{D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory, ID2D1Device, ID2D1Factory1};
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
    use windows::Win32::Graphics::Direct3D11::{D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice};
    use windows::Win32::Graphics::DirectWrite::{DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory};
    use windows::Win32::Graphics::Dxgi::IDXGIDevice;

    const SCALE: f32 = 1.5;

    fn device() -> ID2D1Device {
        unsafe {
            let mut d3d = None;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, Default::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None).unwrap();
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
            factory.CreateDevice(&d3d.unwrap().cast::<IDXGIDevice>().unwrap()).unwrap()
        }
    }

    /// The same for the film: at another size, into another folder, and with
    /// what `ready` makes on the same device.
    #[allow(clippy::too_many_arguments)]
    pub fn take_at<T>(dir: &std::path::Path, name: &str, (w, h): (f32, f32), scale: f32, theme: &Theme, back: Rgba, ready: impl FnOnce(&ID2D1Device) -> T, f: impl FnOnce(&mut Painter, &T)) {
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }.unwrap();
        let device = device();
        let with = ready(&device);
        let px = to_pixels(&device, &dwrite, &TextCache::default(), theme, (w, h), scale, |p| {
            p.round_rect(RectF { x: 0.0, y: 0.0, w: w + 1.0, h: h + 1.0 }, 0.0, back);
            f(p, &with);
        })
        .unwrap();
        std::fs::write(dir.join(format!("{name}-{}x{}.raw", px.w, px.h)), px.bgra).unwrap();
    }

    /// What is drawn before something changes, and then so many milliseconds after it:
    /// `f` is told which of them it is, 0 for the one before.
    pub fn take_moments(name: &str, (w, h): (f32, f32), theme: &Theme, back: Rgba, after: &[f64], mut f: impl FnMut(&mut Painter, usize)) {
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }.unwrap();
        let (device, text) = (device(), TextCache::default());
        // The first picture after the change is where it all begins.
        for (i, now) in [0.0, 1000.0].into_iter().chain(after.iter().map(|ms| 1000.0 + ms)).enumerate() {
            text.motion.begin(now, true);
            let px = to_pixels(&device, &dwrite, &text, theme, (w, h), SCALE, |p| {
                p.round_rect(RectF { x: 0.0, y: 0.0, w: w + 1.0, h: h + 1.0 }, 0.0, back);
                f(p, i);
            })
            .unwrap();
            if let Some(dir) = std::env::var_os("PIXELR_SHOTS").filter(|_| i > 1) {
                std::fs::write(std::path::Path::new(&dir).join(format!("{name}-{:03}-{}x{}.raw", after[i - 2], px.w, px.h)), px.bgra).unwrap();
            }
        }
        assert!(!text.motion.is_busy(), "{name}: the last moment is when all stands still");
    }

    /// Draws `w` by `h` DIP on `back`.
    pub fn take(name: &str, w: f32, h: f32, theme: &Theme, back: Rgba, f: impl FnOnce(&mut Painter)) {
        look(name, w, h, theme, back, f);
    }

    /// The same, and how bright each place is: asked for in DIPs.
    pub fn look(name: &str, w: f32, h: f32, theme: &Theme, back: Rgba, f: impl FnOnce(&mut Painter)) -> Box<dyn Fn(f32, f32) -> u8> {
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }.unwrap();
        let px = to_pixels(&device(), &dwrite, &TextCache::default(), theme, (w, h), SCALE, |p| {
            p.round_rect(RectF { x: 0.0, y: 0.0, w: w + 1.0, h: h + 1.0 }, 0.0, back);
            f(p);
        })
        .unwrap();
        let (pw, ph, px) = (px.w, px.h, px.bgra);
        if let Some(dir) = std::env::var_os("PIXELR_SHOTS") {
            std::fs::write(std::path::Path::new(&dir).join(format!("{name}-{pw}x{ph}.raw")), &px).unwrap();
        }
        Box::new(move |x, y| px[((y * SCALE) as usize * pw as usize + (x * SCALE) as usize) * 4 + 1])
    }
}
