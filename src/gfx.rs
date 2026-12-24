//! Drawing: Direct2D (its software rasteriser, so no graphics driver is loaded into the process) into a small memory bitmap
//! that is then handed to a layered window. Text is DirectWrite with the same fonts, sizes and fallbacks as before.

use crate::win::wide;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use windows::core::{w, Interface, BOOL, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};
use windows_numerics::{Matrix3x2, Vector2};

/// A colour as 0xAARRGGBB.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Color(pub u32);

pub const CLEAR: Color = Color(0);
pub const WHITE: Color = Color(0xffff_ffff);

impl Color {
    pub const fn argb(a: u8, r: u8, g: u8, b: u8) -> Color {
        Color((a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32)
    }
    pub const fn a(self) -> u8 {
        (self.0 >> 24) as u8
    }
    pub const fn r(self) -> u8 {
        (self.0 >> 16) as u8
    }
    pub const fn g(self) -> u8 {
        (self.0 >> 8) as u8
    }
    pub const fn b(self) -> u8 {
        self.0 as u8
    }
    pub const fn alpha(self, a: u8) -> Color {
        Color(self.0 & 0xff_ffff | (a as u32) << 24)
    }
    /// "#rgb", "#argb", "#rrggbb" or "#aarrggbb".
    pub fn parse(hex: &str) -> Option<Color> {
        let h = hex.trim().strip_prefix('#')?;
        if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let v = u32::from_str_radix(h, 16).ok()?;
        let wide = (v & 0xf000) << 12 | (v & 0xf00) << 8 | (v & 0xf0) << 4 | v & 0xf;
        match h.len() {
            3 => Some(Color(0xff00_0000 | (wide * 17))),
            4 => Some(Color(wide.wrapping_mul(17))),
            6 => Some(Color(0xff00_0000 | v)),
            8 => Some(Color(v)),
            _ => None,
        }
    }
    /// A colour from the settings; grey when it cannot be read.
    pub fn hex(hex: &str) -> Color {
        Color::parse(hex).unwrap_or(Color(0xff80_8080))
    }
    fn d2d(self) -> D2D1_COLOR_F {
        let f = |v: u8| f32::from(v) / 255.0;
        D2D1_COLOR_F { r: f(self.r()), g: f(self.g()), b: f(self.b()), a: f(self.a()) }
    }
}

/// A 32-bit picture in memory (premultiplied alpha) that both GDI and Direct2D can draw into.
pub struct Surface {
    pub w: i32,
    pub h: i32,
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
}

impl Surface {
    pub fn new(w: i32, h: i32) -> Option<Surface> {
        let (w, h) = (w.max(1), h.max(1));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let old = SelectObject(dc, bitmap.into());
            Some(Surface { w, h, dc, bitmap, old, bits: bits.cast() })
        }
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        // SAFETY: the section is w * h pixels and lives as long as self
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, self.w as usize * self.h as usize)
        }
    }

    pub fn bitmap(&self) -> HBITMAP {
        self.bitmap
    }

    /// Clears the picture and draws into it; coordinates are DIPs at the given scale.
    pub fn draw(&mut self, scale: f64, f: impl FnOnce(&Gfx)) {
        with(|g| {
            let r = RECT { left: 0, top: 0, right: self.w, bottom: self.h };
            unsafe {
                if g.rt.BindDC(self.dc, &r).is_err() {
                    return;
                }
                g.rt.SetDpi(96.0 * scale as f32, 96.0 * scale as f32);
                g.scale.set(scale);
                g.rt.BeginDraw();
                g.rt.SetTransform(&Matrix3x2::identity());
                g.rt.Clear(Some(&CLEAR.d2d()));
                f(g);
                let _ = g.rt.EndDraw(None, None);
            }
        });
    }

    /// Shows the picture as the content of a layered window.
    pub fn show(&self, hwnd: HWND, at: Option<(i32, i32)>, opacity: f64) {
        let pos = at.map(|(x, y)| POINT { x, y });
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            let _ = UpdateLayeredWindow(
                hwnd,
                None,
                pos.as_ref().map(std::ptr::from_ref),
                Some(&SIZE { cx: self.w, cy: self.h }),
                Some(self.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// One text ready to be drawn or measured.
#[derive(Clone)]
pub struct Text {
    pub layout: IDWriteTextLayout,
    /// natural width of the widest line, trailing spaces included
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct TextStyle {
    pub size: f64,
    pub bold: bool,
    pub rtl: bool,
}

pub struct Gfx {
    d2d: ID2D1Factory,
    dw: IDWriteFactory2,
    pub rt: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    family: PCWSTR,
    fallback: Option<IDWriteFontFallback>,
    /// line height and baseline of the main font, as a share of the font size
    line: f64,
    baseline: f64,
    formats: RefCell<HashMap<(u32, bool, bool), IDWriteTextFormat>>,
    scale: Cell<f64>,
    /// Some = element edges are moved to whole pixels at this total scale (a bar that is not at 100 %)
    pub snap: Cell<Option<f64>>,
}

thread_local! {
    // never freed: at the end of the process Direct2D may already be gone when Rust would free it
    static GFX: OnceCell<Option<&'static Gfx>> = const { OnceCell::new() };
}

/// Runs `f` with this thread's drawing tools; None when Direct2D is not available.
pub fn with<R>(f: impl FnOnce(&Gfx) -> R) -> Option<R> {
    GFX.with(|g| *g.get_or_init(|| Gfx::new().ok().map(|g| &*Box::leak(Box::new(g))))).map(f)
}

pub fn point(x: f64, y: f64) -> Vector2 {
    Vector2 { X: x as f32, Y: y as f32 }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> D2D_RECT_F {
    D2D_RECT_F { left: x as f32, top: y as f32, right: (x + w) as f32, bottom: (y + h) as f32 }
}

impl Gfx {
    fn new() -> windows::core::Result<Gfx> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory2 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let rt = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                ..Default::default()
            })?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            // the text smoothing of WPF, found by comparing pixels: hinted upright, gamma 1.3, contrast 0.5
            let flat = DWRITE_PIXEL_GEOMETRY_FLAT;
            rt.SetTextRenderingParams(&dw.CreateCustomRenderingParams(
                1.3,
                0.5,
                0.5,
                0.0,
                flat,
                DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
                DWRITE_GRID_FIT_MODE_ENABLED,
            )?);
            let brush = rt.CreateSolidColorBrush(&WHITE.d2d(), None)?;

            let mut fonts = None;
            dw.GetSystemFontCollection(&mut fonts, false)?;
            let fonts = fonts.ok_or(E_FAIL)?;
            let find = |name: PCWSTR| {
                let (mut i, mut ok) = (0, BOOL(0));
                fonts.FindFamilyName(name, &mut i, &mut ok).ok()?;
                ok.as_bool().then(|| fonts.GetFontFamily(i).ok()).flatten()
            };
            let modern = w!("Segoe UI Variable Text"); // Windows 11
            let (family, found) = find(modern).map_or_else(|| (w!("Segoe UI"), find(w!("Segoe UI"))), |f| (modern, Some(f)));
            let (mut line, mut baseline) = (1.33, 1.08);
            if let Some(f) = found {
                let mut m = DWRITE_FONT_METRICS::default();
                f.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)?.GetMetrics(&mut m);
                let (asc, desc, gap, em) = (f64::from(m.ascent), f64::from(m.descent), f64::from(m.lineGap), f64::from(m.designUnitsPerEm));
                line = (asc + desc + gap) / em;
                baseline = (asc + gap * 0.5) / em;
            }
            let fallback = Self::fallback(&dw).ok();
            Ok(Gfx {
                d2d,
                dw,
                rt,
                brush,
                family,
                fallback,
                line,
                baseline,
                formats: RefCell::default(),
                scale: Cell::new(1.0),
                snap: Cell::new(None),
            })
        }
    }

    /// Which font draws a character the main font does not have (the order the old version used).
    fn fallback(dw: &IDWriteFactory2) -> windows::core::Result<IDWriteFontFallback> {
        const EVERYTHING: [(u32, u32); 1] = [(0, 0x10_ffff)];
        const SYMBOLS: [(u32, u32); 4] = [(0x2100, 0x214f), (0x2300, 0x23ff), (0x2600, 0x27bf), (0x1f000, 0x1faff)];
        unsafe {
            let b = dw.CreateFontFallbackBuilder()?;
            let add = |ranges: &[(u32, u32)], font: PCWSTR| {
                let r: Vec<_> = ranges.iter().map(|(first, last)| DWRITE_UNICODE_RANGE { first: *first, last: *last }).collect();
                b.AddMapping(&r, &[font.0], None, PCWSTR::null(), PCWSTR::null(), 1.0)
            };
            add(&EVERYTHING, w!("Segoe UI"))?;
            add(&SYMBOLS, w!("Segoe UI Emoji"))?;
            add(&EVERYTHING, w!("Segoe UI Symbol"))?;
            b.AddMappings(&dw.GetSystemFontFallback()?)?;
            b.CreateFontFallback()
        }
    }

    fn format(&self, st: TextStyle) -> Option<IDWriteTextFormat> {
        let key = ((st.size * 100.0) as u32, st.bold, st.rtl);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Some(f.clone());
        }
        let f = unsafe {
            let weight = if st.bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
            let f = self
                .dw
                .CreateTextFormat(self.family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, st.size as f32, w!("en-us"))
                .ok()?;
            f.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, (self.line * st.size) as f32, (self.baseline * st.size) as f32).ok()?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP).ok()?;
            if st.rtl {
                f.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT).ok()?;
            }
            if let (Some(fb), Ok(f1)) = (&self.fallback, f.cast::<IDWriteTextFormat1>()) {
                f1.SetFontFallback(fb).ok()?;
            }
            f
        };
        self.formats.borrow_mut().insert(key, f.clone());
        Some(f)
    }

    /// Lays a text out; `wrap` = the width at which lines break.
    pub fn text(&self, s: &str, st: TextStyle, wrap: Option<f64>) -> Option<Text> {
        let f = self.format(st)?;
        let mut t = wide(s);
        t.pop();
        unsafe {
            let layout = self.dw.CreateTextLayout(&t, &f, wrap.unwrap_or(100_000.0) as f32, 100_000.0).ok()?;
            if wrap.is_some() {
                layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP).ok()?;
            }
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m).ok()?;
            let width = f64::from(if wrap.is_some() { m.width } else { m.widthIncludingTrailingWhitespace });
            if st.rtl {
                layout.SetMaxWidth(width as f32).ok()?; // the text starts at the right edge of its box
            }
            Some(Text { layout, width, height: self.line * st.size * f64::from(m.lineCount.max(1)) })
        }
    }

    /// Cuts a text off with "…" at a width.
    pub fn trim(&self, t: &Text, st: TextStyle, width: f64) {
        let Some(f) = self.format(st) else { return };
        unsafe {
            if let Ok(sign) = self.dw.CreateEllipsisTrimmingSign(&f) {
                let tr = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
                let _ = t.layout.SetMaxWidth(width as f32);
                let _ = t.layout.SetTrimming(&tr, &sign);
            }
        }
    }

    // -------------------------------------------------------------------------------------------- shapes

    fn brush(&self, c: Color) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&c.d2d()) };
        &self.brush
    }

    pub fn fill_rect(&self, x: f64, y: f64, w: f64, h: f64, c: Color) {
        unsafe { self.rt.FillRectangle(&rect(x, y, w, h), self.brush(c)) };
    }

    pub fn fill_round(&self, x: f64, y: f64, w: f64, h: f64, radius: f64, c: Color) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        if radius <= 0.0 {
            return self.fill_rect(x, y, w, h, c);
        }
        let r = D2D1_ROUNDED_RECT { rect: rect(x, y, w, h), radiusX: radius.min(w / 2.0) as f32, radiusY: radius.min(h / 2.0) as f32 };
        unsafe { self.rt.FillRoundedRectangle(&r, self.brush(c)) };
    }

    #[allow(clippy::too_many_arguments)]
    pub fn stroke_round(&self, x: f64, y: f64, w: f64, h: f64, radius: f64, width: f64, c: Color) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = D2D1_ROUNDED_RECT { rect: rect(x, y, w, h), radiusX: radius.min(w / 2.0) as f32, radiusY: radius.min(h / 2.0) as f32 };
        unsafe {
            if radius <= 0.0 {
                self.rt.DrawRectangle(&r.rect, self.brush(c), width as f32, None);
            } else {
                self.rt.DrawRoundedRectangle(&r, self.brush(c), width as f32, None);
            }
        }
    }

    pub fn fill_ellipse(&self, x: f64, y: f64, w: f64, h: f64, c: Color) {
        let e = D2D1_ELLIPSE { point: point(x + w / 2.0, y + h / 2.0), radiusX: (w / 2.0) as f32, radiusY: (h / 2.0) as f32 };
        unsafe { self.rt.FillEllipse(&e, self.brush(c)) };
    }

    pub fn draw_text(&self, x: f64, y: f64, t: &Text, c: Color) {
        unsafe { self.rt.DrawTextLayout(point(x, y), &t.layout, self.brush(c), D2D1_DRAW_TEXT_OPTIONS_NONE) };
    }

    /// Strokes an icon written in the small path language (M, H, V, A, Z), placed and scaled.
    pub fn stroke_path(&self, data: &str, x: f64, y: f64, scale: f64, width: f64, c: Color) {
        let Ok(geo) = self.path(data) else { return };
        unsafe {
            let round =
                D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, miterLimit: 10.0, ..Default::default() };
            let Ok(style) = self.d2d.CreateStrokeStyle(&round, None) else { return };
            self.transformed(x, y, scale, || self.rt.DrawGeometry(&geo, self.brush(c), width as f32, &style));
        }
    }

    fn path(&self, data: &str) -> windows::core::Result<ID2D1PathGeometry> {
        unsafe {
            let geo = self.d2d.CreatePathGeometry()?;
            let sink = geo.Open()?;
            let (mut x, mut y, mut open) = (0.0f32, 0.0f32, false);
            let num = |s: &str| s.split([',', ' ']).filter(|p| !p.is_empty()).filter_map(|p| p.parse().ok()).collect::<Vec<f32>>();
            let starts: Vec<usize> = data.char_indices().filter(|(_, c)| c.is_ascii_alphabetic()).map(|(i, _)| i).collect();
            for (n, i) in starts.iter().enumerate() {
                let v = num(&data[i + 1..starts.get(n + 1).copied().unwrap_or(data.len())]);
                match (data.as_bytes()[*i], v.as_slice()) {
                    (b'M', [a, b]) => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        (x, y, open) = (*a, *b, true);
                        sink.BeginFigure(Vector2 { X: x, Y: y }, D2D1_FIGURE_BEGIN_HOLLOW);
                    }
                    (b'H', [a]) => {
                        x = *a;
                        sink.AddLine(Vector2 { X: x, Y: y });
                    }
                    (b'V', [b]) => {
                        y = *b;
                        sink.AddLine(Vector2 { X: x, Y: y });
                    }
                    (b'A', [rx, ry, angle, large, sweep, a, b]) => {
                        (x, y) = (*a, *b);
                        sink.AddArc(&D2D1_ARC_SEGMENT {
                            point: Vector2 { X: x, Y: y },
                            size: D2D_SIZE_F { width: *rx, height: *ry },
                            rotationAngle: *angle,
                            sweepDirection: if *sweep > 0.0 { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                            arcSize: if *large > 0.0 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                        });
                    }
                    (b'Z', _) => {
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        open = false;
                    }
                    _ => {}
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            Ok(geo)
        }
    }

    /// Draws with the origin moved to (x, y) and everything scaled.
    pub fn transformed(&self, x: f64, y: f64, scale: f64, f: impl FnOnce()) {
        unsafe {
            let mut old = Matrix3x2::default();
            self.rt.GetTransform(&mut old);
            let m = Matrix3x2 { M11: scale as f32, M12: 0.0, M21: 0.0, M22: scale as f32, M31: x as f32, M32: y as f32 };
            self.rt.SetTransform(&(m * old));
            f();
            self.rt.SetTransform(&old);
        }
    }

    pub fn clipped(&self, x: f64, y: f64, w: f64, h: f64, f: impl FnOnce()) {
        unsafe {
            self.rt.PushAxisAlignedClip(&rect(x, y, w, h), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            f();
            self.rt.PopAxisAlignedClip();
        }
    }

    /// Draws a group at reduced opacity.
    pub fn faded(&self, opacity: f64, f: impl FnOnce()) {
        if opacity >= 1.0 {
            return f();
        }
        unsafe {
            let p = D2D1_LAYER_PARAMETERS {
                contentBounds: rect(-1e6, -1e6, 2e6, 2e6),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: opacity as f32,
                ..Default::default()
            };
            self.rt.PushLayer(&p, None);
            f();
            self.rt.PopLayer();
        }
    }

    /// A pixel-for-pixel copy of premultiplied pixels at the top left.
    pub fn picture(&self, px: &[u32], w: u32, h: u32) {
        let dpi = 96.0 * self.scale.get() as f32;
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: dpi,
            dpiY: dpi,
        };
        debug_assert!(px.len() >= (w * h) as usize);
        unsafe {
            if let Ok(b) = self.rt.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr().cast()), w * 4, &props) {
                self.rt.DrawBitmap(&b, None, 1.0, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None);
            }
        }
    }
}
