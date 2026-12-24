//! Prayer-time reminder: a soft glow along all four edges of every monitor with a light running around the border, and a small
//! banner under the pill. Click-through, never takes focus. It is worked out at a quarter of the screen size and scaled up.

use crate::dates;
use crate::gfx::{Color, Gfx, Surface};
use crate::metrics::prayer::PrayerInfo;
use crate::panel::Act;
use crate::ui::{border, column, text, Align, Node, Th};
use crate::win::{self, Monitor};
use std::f64::consts::PI;
use std::time::Instant;
use windows::core::w;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The glow is computed at 1/4 of the monitor size.
const DOWN: i32 = 4;
/// light length as a share of the border
const COMET_LEN: f64 = 0.16;
/// seconds for one lap
const COMET_PERIOD: f64 = 4.5;
/// milliseconds between two pictures
pub const FRAME_MS: u32 = 40;
/// banner width in DIPs and its distance from the top
const BANNER: f64 = 560.0;
const BANNER_TOP: f64 = 62.0;

/// The glowing frame of one picture size.
pub struct Frame {
    w: usize,
    h: usize,
    /// (pixel, 0..1 falloff from the edge, 0..1 position along the border)
    band: Vec<(u32, f32, f32)>,
    /// width of the band in small pixels
    thick: usize,
    buf: Vec<u32>,
}

impl Frame {
    pub fn new(w: i32, h: i32, dpi: u32) -> Frame {
        let (w, h) = ((w / DOWN).max(64) as usize, (h / DOWN).max(64) as usize);
        let thick = (150.0 * (f64::from(dpi) / 96.0) / f64::from(DOWN)).max(14.0);
        let per = 2.0 * (w + h) as f64;
        let mut band = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let (left, right, top, bottom) = (x, w - 1 - x, y, h - 1 - y);
                let d = left.min(right).min(top.min(bottom));
                if d as f64 >= thick {
                    continue;
                }
                let s = if d == top {
                    x
                } else if d == right {
                    w + y
                } else if d == bottom {
                    w + h + right
                } else {
                    2 * w + h + bottom
                };
                band.push(((y * w + x) as u32, (1.0 - d as f64 / thick) as f32, (s as f64 / per) as f32));
            }
        }
        Frame { w, h, band, thick: thick.ceil() as usize, buf: vec![0; w * h] }
    }

    /// Draws the glow `el` seconds after its start.
    pub fn draw(&mut self, el: f64, scheme: &str) {
        let breath = 0.5 + 0.5 * (2.0 * PI * el / 1.6).sin();
        let light = (el / COMET_PERIOD) % 1.0;
        let base = 0.55 + 0.45 * breath;
        let (b, c): ([f64; 3], [f64; 3]) = match scheme {
            "Blue" => ([79.0, 125.0, 255.0], [150.0, 220.0, 255.0]),
            "White" => ([200.0, 210.0, 225.0], [255.0, 255.0, 255.0]),
            _ => ([61.0, 220.0, 151.0], [255.0, 220.0, 120.0]), // emerald and gold
        };
        for (i, k, s) in &self.band {
            let k = f64::from(*k);
            let mut diff = (f64::from(*s) - light).abs();
            if diff > 0.5 {
                diff = 1.0 - diff;
            }
            let t = if diff < COMET_LEN { (1.0 - diff / COMET_LEN).powi(2) } else { 0.0 };
            let a = (k * k * k * base * 0.85 + k * k * t * 0.9).min(1.0);
            let p = |i: usize| ((b[i] + (c[i] - b[i]) * t) * a) as u32;
            self.buf[*i as usize] = ((a * 255.0) as u32) << 24 | p(0) << 16 | p(1) << 8 | p(2);
        }
    }
}

/// Two source pixels and the share (0..256) of the second.
type Blend = (usize, usize, u32);

/// Scales a frame up to full size with smooth edges. The empty middle is never touched.
pub struct Scaler {
    cols: Vec<Blend>,
    rows: Vec<Blend>,
    /// rows of the top and bottom bands: written over their whole width
    whole: Vec<bool>,
    /// in the other rows only the columns before and after these two are written
    inner: (usize, usize),
}

impl Scaler {
    pub fn new(f: &Frame, w: usize, h: usize) -> Scaler {
        let axis = |n: usize, src: usize| -> Vec<Blend> {
            (0..n)
                .map(|i| {
                    let p = ((i as f64 + 0.5) * src as f64 / n as f64 - 0.5).clamp(0.0, (src - 1) as f64);
                    (p as usize, (p as usize + 1).min(src - 1), (p.fract() * 256.0) as u32)
                })
                .collect()
        };
        let empty = |b: &Blend, src: usize| b.0 >= f.thick && b.1 + f.thick < src;
        let (cols, rows) = (axis(w, f.w), axis(h, f.h));
        let from = cols.iter().position(|c| empty(c, f.w)).unwrap_or(w);
        let to = cols.iter().rposition(|c| empty(c, f.w)).map_or(w, |i| i + 1);
        let whole = rows.iter().map(|r| !empty(r, f.h)).collect();
        Scaler { cols, rows, whole, inner: (from, to) }
    }

    /// True for the pixels `run` writes.
    pub fn writes(&self, x: usize, y: usize) -> bool {
        self.whole[y] || x < self.inner.0 || x >= self.inner.1
    }

    pub fn run(&self, f: &Frame, out: &mut [u32]) {
        // two colour channels at a time: 0x00RR00BB and 0xAA00GG00
        let mix = |a: u32, b: u32, f: u32| {
            let rb = ((a & 0xff_00ff) * (256 - f) + (b & 0xff_00ff) * f) >> 8 & 0xff_00ff;
            let ag = ((a >> 8 & 0xff_00ff) * (256 - f) + (b >> 8 & 0xff_00ff) * f) & 0xff00_ff00;
            rb | ag
        };
        let w = self.cols.len();
        for ((line, (r0, r1, fy)), whole) in out.chunks_exact_mut(w).zip(&self.rows).zip(&self.whole) {
            let a = &f.buf[r0 * f.w..][..f.w];
            let b = &f.buf[r1 * f.w..][..f.w];
            let mut run = |range: std::ops::Range<usize>| {
                for (px, (c0, c1, fx)) in line[range.clone()].iter_mut().zip(&self.cols[range]) {
                    *px = mix(mix(a[*c0], a[*c1], *fx), mix(b[*c0], b[*c1], *fx), *fy);
                }
            };
            if *whole {
                run(0..w);
            } else {
                run(0..self.inner.0);
                run(self.inner.1..w);
            }
        }
    }
}

/// The banner; laid out at (0, 0).
pub fn banner(g: &Gfx, p: &PrayerInfo, city: &str) -> Node {
    let title = text(format!("حان وقت صلاة {}", p.name_ar), Color(0xffff_e29a), 30.0, true).rtl().ha(Align::Center).va(Align::Stretch);
    let sub = format!("It's time for {}  ·  {}  ·  {city}", p.name, dates::hhmm(p.local));
    let sub = text(sub, Color(0xd7ff_ffff), 16.0, false).ha(Align::Center).va(Align::Stretch).margin(0.0, 4.0, 0.0, 0.0);
    let mut b = border(vec![column(vec![title, sub])])
        .w(BANNER)
        .radius(28.0)
        .pad(0.0, 12.0, 0.0, 14.0)
        .back(Color(0xaa14_161c))
        .line(Color(0x96ff_d166), Th::all(1.5));
    b.measure(g, (BANNER, f64::INFINITY), None);
    let (w, h) = b.desired;
    b.arrange(0.0, 0.0, w, h, None);
    b
}

/// Draws the banner into the middle of a picture that is `w` DIPs wide.
pub fn draw_banner(g: &Gfx, b: &Node, w: f64) {
    b.draw(g, (w - BANNER) / 2.0, BANNER_TOP, None, Act::None);
}

struct Window {
    hwnd: HWND,
    mon: Monitor,
    frame: Frame,
    scaler: Scaler,
    surface: Surface,
    /// the banner's pixels and its place in the window
    banner: Surface,
    at: (i32, i32),
}

impl Window {
    fn new(mon: Monitor, p: &PrayerInfo, city: &str) -> Option<Window> {
        let sc = mon.scale();
        let surface = Surface::new(mon.w, mon.h)?;
        let node = crate::gfx::with(|g| banner(g, p, city))?;
        // a little room around it for smooth edges
        let left = ((f64::from(mon.w) / sc - BANNER) / 2.0 * sc).floor() as i32 - 2;
        let top = (BANNER_TOP * sc).floor() as i32 - 2;
        let (bw, bh) = ((BANNER * sc).ceil() as i32 + 4, (node.rh * sc).ceil() as i32 + 4);
        let mut banner = Surface::new(bw, bh)?;
        banner.draw(sc, |g| {
            let x = (f64::from(mon.w) / sc - BANNER) / 2.0 - f64::from(left) / sc;
            node.draw(g, x, BANNER_TOP - f64::from(top) / sc, None, Act::None);
        });
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let hwnd = unsafe {
            CreateWindowExW(ex, crate::bar::CLASS, w!("PerfBar glow"), WS_POPUP, mon.x, mon.y, mon.w, mon.h, None, None, Some(win::instance()), None)
        }
        .ok()?;
        let frame = Frame::new(mon.w, mon.h, mon.dpi);
        let scaler = Scaler::new(&frame, mon.w as usize, mon.h as usize);
        Some(Window { hwnd, mon, frame, scaler, surface, banner, at: (left, top) })
    }

    fn draw(&mut self, el: f64, scheme: &str, opacity: f64) {
        self.frame.draw(el, scheme);
        let w = self.mon.w as usize;
        let out = self.surface.pixels();
        self.scaler.run(&self.frame, out);
        // the banner over it
        let (bw, bh) = (self.banner.w, self.banner.h);
        let src = self.banner.pixels();
        for y in 0..bh {
            for x in 0..bw {
                let (tx, ty) = (x + self.at.0, y + self.at.1);
                if tx < 0 || ty < 0 || tx >= self.mon.w || ty >= self.mon.h {
                    continue;
                }
                let s = src[(y * bw + x) as usize];
                let d = &mut out[ty as usize * w + tx as usize];
                *d = if self.scaler.writes(tx as usize, ty as usize) { over(s, *d) } else { s };
            }
        }
        self.surface.show(self.hwnd, Some((self.mon.x, self.mon.y)), opacity);
    }
}

/// Premultiplied source over destination.
fn over(s: u32, d: u32) -> u32 {
    let k = 255 - (s >> 24);
    let ch = |sh: u32| ((s >> sh & 0xff) + ((d >> sh & 0xff) * k + 127) / 255).min(255) << sh;
    ch(24) | ch(16) | ch(8) | ch(0)
}

impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// The glow on every monitor, while it lasts.
pub struct Glow {
    windows: Vec<Window>,
    start: Instant,
    seconds: f64,
    scheme: String,
}

impl Glow {
    pub fn start(p: &PrayerInfo, seconds: i32, scheme: &str, city: &str) -> Glow {
        let windows = win::monitors().into_iter().filter_map(|m| Window::new(m, p, city)).collect();
        let mut g = Glow { windows, start: Instant::now(), seconds: seconds.into(), scheme: scheme.into() };
        g.frame();
        for w in &g.windows {
            unsafe {
                let _ = ShowWindow(w.hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(w.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        g
    }

    /// Draws the next picture; false when the time is over.
    pub fn frame(&mut self) -> bool {
        let el = self.start.elapsed().as_secs_f64();
        if el >= self.seconds {
            return false;
        }
        let opacity = el.min(1.0) * ((self.seconds - el) / 2.5).min(1.0); // fade in 1 s, fade out 2.5 s
        for w in &mut self.windows {
            w.draw(el, &self.scheme, opacity);
        }
        true
    }
}
