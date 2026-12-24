//! One glass pill pinned to an edge of one monitor. Which items it shows and how it looks come from the settings.

use crate::gfx::{self, Color, Gfx, Surface, TextStyle, CLEAR};
use crate::metrics::{prayer, tokens, Snapshot};
use crate::settings::{ItemConfig, Settings};
use crate::theme::{self, Theme};
use crate::ui::{border, ellipse, row, text, Align, Node, Round, Th};
use crate::win::{self, Monitor};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
use windows::Win32::UI::WindowsAndMessaging::*;

/// DIPs at size 100 %
const PILL_HEIGHT: f64 = 30.0;
/// DIPs from the screen edge
const EDGE: f64 = 8.0;
/// widest the pill may be, as a share of the screen
const MAX_SHARE: f64 = 0.94;
const DISK_COLORS: [&str; 4] = ["#ff8787", "#ffa94d", "#f783ac", "#da77f2"];
const SMALL: [&str; 5] = ["cpu", "ram", "gpu1", "gpu2", "prayer"];
pub const CLASS: windows::core::PCWSTR = w!("PerfBar.Bar");

fn pct(v: f64) -> String {
    format!("{:>2}%", v.clamp(0.0, 100.0).round_ties_even() as i64)
}

/// "↓ 11.8 MB/s": KB/s under 1 MB/s, MB/s above. The width padding goes in front of the arrow.
fn rate(arrow: char, bps: f64) -> String {
    let (n, unit) = if bps < 1048576.0 { (bps / 1024.0, "KB/s") } else { (bps / 1048576.0, "MB/s") };
    let n = crate::fmt::fixed(n, 1);
    format!("{}{arrow} {n} {unit}", " ".repeat(5usize.saturating_sub(n.len())))
}

/// How much was left out to fit a narrow screen.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Fit {
    /// 0 = full, 1 = short trades text, 2 = also no network speeds
    compact: u8,
    /// how many items are shown
    items: usize,
}

struct Look<'a> {
    set: &'a Settings,
    snap: &'a Snapshot,
    theme: &'static Theme,
    small: bool,
}

impl Look<'_> {
    fn wanted(&self) -> Vec<&ItemConfig> {
        let s = self.snap;
        self.set
            .items
            .iter()
            .filter(|i| i.on && (!self.small || SMALL.contains(&i.kind.as_str())))
            .filter(|i| match i.kind.as_str() {
                "gpu1" => !s.gpus.is_empty(),
                "gpu2" => s.gpus.len() > 1,
                "disks" => !s.disks.is_empty(),
                "prayer" => s.prayer.is_some(),
                _ => true,
            })
            .collect()
    }

    fn value(&self, s: String) -> Node {
        text(s, self.theme.value, 12.0, true)
    }

    /// Dot, label, value.
    fn entry(&self, color: Color, label: &str, value: String) -> Vec<Node> {
        let mut v = Vec::new();
        if self.set.dots_labels != "Labels" {
            v.push(self.dot(color));
        }
        if self.set.dots_labels != "Dots" && !label.is_empty() {
            v.push(text(label, self.theme.label, 12.0, false).margin(0.0, 0.0, 4.0, 0.0));
        }
        v.push(self.value(value));
        v
    }

    fn dot(&self, c: Color) -> Node {
        ellipse(6.0, c).margin(0.0, 1.0, 5.0, 0.0).va(Align::Center)
    }

    fn item(&self, g: &Gfx, it: &ItemConfig, compact: u8) -> Vec<Node> {
        let s = self.snap;
        let one = |v: String| vec![row(self.entry(Color::hex(it.color()), it.label(), v)).va(Align::Center)];
        let gpu = |i: usize| s.gpus.get(i).map_or("–".into(), |x| pct(x.1));
        match it.kind.as_str() {
            "cpu" => one(pct(s.cpu)),
            "ram" => one(pct(s.ram)),
            "gpu1" => one(gpu(0)),
            "gpu2" => one(gpu(1)),
            "net" => {
                let mut v = self.entry(Color::hex(it.color()), it.label(), pct(s.net_pct));
                if compact < 2 {
                    v.push(self.value(rate('↓', s.down_bps)).margin(8.0, 0.0, 0.0, 0.0));
                    v.push(self.value(rate('↑', s.up_bps)).margin(8.0, 0.0, 0.0, 0.0));
                }
                vec![row(v).va(Align::Center)]
            }
            "disks" => {
                let disk = |(i, d): (usize, &(String, f64))| {
                    let gap = if i == 0 { 0.0 } else { 9.0 };
                    row(self.entry(Color::hex(DISK_COLORS[i % DISK_COLORS.len()]), &d.0, pct(d.1))).va(Align::Center).margin(gap, 0.0, 0.0, 0.0)
                };
                s.disks.iter().enumerate().map(disk).collect()
            }
            "trades" => one(s.trades.as_ref().map_or("–".into(), |t| if compact > 0 { t.compact() } else { t.full() })),
            "tokens" => one(s.tokens.map_or("--".into(), tokens::format)),
            "prayer" => s.prayer.as_ref().map(|p| self.prayer(g, it, p)).into_iter().collect(),
            _ => one(s.extra.get(&it.id).cloned().unwrap_or_else(|| "…".into())),
        }
    }

    /// Next prayer in a capsule of fixed width, so the pill does not jump every minute. Amber when close, gold at the time.
    fn prayer(&self, g: &Gfx, it: &ItemConfig, p: &prayer::PrayerInfo) -> Node {
        let width = |s: &str, bold: bool| g.text(s, TextStyle { size: 12.0, bold, rtl: false }, None).map_or(0.0, |t| t.width);
        let w = 6.0 + 5.0 + width(p.name, false) + 4.0 + width("00:00 · 0h 00m", true) + 20.0;
        let now = p.kind == prayer::Kind::Now;
        let value = if now { "NOW".into() } else { format!("{} · {}", crate::dates::hhmm(p.local), prayer::format_remaining(p.remaining)) };
        let tint = if now { Color(0xffff_d166) } else { Color(0xffff_b454) };
        let (dot, back, line, ink) = if p.kind == prayer::Kind::Normal {
            (Color::hex(it.color()), CLEAR, CLEAR, self.theme.value)
        } else {
            (tint, tint.alpha(0x46), tint.alpha(0xaa), if self.theme.light { Color(0xff7a_4b00) } else { Color(0xffff_e29a) })
        };
        let mut inner = Vec::new();
        if self.set.dots_labels != "Labels" {
            inner.push(self.dot(dot));
        }
        inner.push(text(p.name, self.theme.label, 12.0, false).margin(0.0, 0.0, 4.0, 0.0));
        inner.push(text(value, ink, 12.0, true));
        border(vec![row(inner).center()])
            .w(w.ceil())
            .h(22.0)
            .radius(11.0 * f64::from(self.set.roundness) / 100.0)
            .back(back)
            .line(line, Th::all(1.0))
            .va(Align::Center)
    }

    fn pill(&self, g: &Gfx, items: &[&ItemConfig], compact: u8, back: Color) -> Node {
        let mut kids = Vec::new();
        let gap = f64::from(self.set.spacing);
        for it in items {
            if !kids.is_empty() {
                kids.push(border(vec![]).w(1.0).h(12.0).back(self.theme.sep).margin(gap, 0.0, gap, 0.0).va(Align::Center));
            }
            kids.extend(self.item(g, it, compact));
        }
        border(vec![row(kids).center().margin(14.0, 0.0, 14.0, 0.0)])
            .radius(PILL_HEIGHT / 2.0 * f64::from(self.set.roundness) / 100.0)
            .line(self.theme.border, Th::all(1.0))
            .back(back)
    }

    /// Full layout first; on a narrow screen shorten texts, then leave items off the end until it fits.
    fn fit(&self, g: &Gfx, max: f64, r: Round) -> Fit {
        let items = self.wanted();
        let mut f = Fit { compact: 0, items: items.len() };
        loop {
            let mut p = self.pill(g, &items[..f.items], f.compact, CLEAR);
            p.measure(g, (f64::INFINITY, f64::INFINITY), r);
            if p.desired.0 * f64::from(self.set.size) / 100.0 <= max {
                return f;
            }
            if f.compact < 2 {
                f.compact += 1;
            } else if f.items > 1 {
                f.items -= 1;
            } else {
                return f;
            }
        }
    }

    /// What decides which items fit: when this changes the bar is fitted again.
    fn signature(&self) -> String {
        let s = self.snap;
        let mut sig = format!("{}|", s.gpus.len());
        s.disks.iter().for_each(|d| sig.push_str(&d.0));
        sig.push_str(&format!("|{}|{}", s.prayer.as_ref().map_or("-", |p| p.name), s.trades.as_ref().map_or("-".into(), |t| t.full())));
        for v in s.extra.values() {
            sig.push_str(&format!("|{}", crate::fmt::len16(v) / 4)); // text length decides what fits
        }
        sig
    }
}

fn plain_back(set: &Settings, t: &Theme) -> Color {
    t.back.alpha(((0.30 + 0.70 * f64::from(set.opacity_pct) / 100.0) * 255.0).round_ties_even() as u8)
}

/// The pill alone, laid out without a window (used for the pictures in the README). Returns its size in DIPs.
pub fn preview(g: &Gfx, mon: &Monitor, set: &Settings, snap: &Snapshot) -> (Node, f64, f64) {
    let look = Look { set, snap, theme: theme::get(&set.theme), small: set.screen_mode(&mon.device, mon.portrait()) == "Small" };
    let f = look.fit(g, f64::from(mon.w) * MAX_SHARE, None);
    let mut p = look.pill(g, &look.wanted()[..f.items], f.compact, plain_back(set, look.theme)).h(PILL_HEIGHT);
    p.measure(g, (f64::INFINITY, f64::INFINITY), None);
    let (w, h) = p.desired;
    p.arrange(0.0, 0.0, w, h, None);
    (p, w, h)
}

/// Place and picture of a bar.
pub struct Drawn {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub tree: Node,
    pub size: f64,
}

fn compose(g: &Gfx, mon: &Monitor, set: &Settings, snap: &Snapshot, fit: Option<Fit>) -> (Drawn, Fit) {
    let sc = mon.scale();
    let r = Some(sc);
    let look = Look { set, snap, theme: theme::get(&set.theme), small: set.screen_mode(&mon.device, mon.portrait()) == "Small" };
    let items = look.wanted();
    let fit = fit.filter(|f| f.items <= items.len()).unwrap_or_else(|| look.fit(g, f64::from(mon.w) / sc * MAX_SHARE, r));
    let back = match (set.acrylic, set.click_through) {
        (false, _) => plain_back(set, look.theme),
        (true, true) => CLEAR,
        // a click-catching bar needs a nearly invisible, not a fully transparent, surface
        (true, false) => look.theme.back.alpha(1),
    };
    let size = f64::from(set.size) / 100.0;
    let mut tree = look.pill(g, &items[..fit.items], fit.compact, back);
    tree.measure(g, (f64::INFINITY, f64::INFINITY), r);
    let w = (tree.desired.0 * size * sc).round_ties_even() as i32;
    let h = (PILL_HEIGHT * size * sc).round_ties_even() as i32;
    let m = (EDGE * sc).round_ties_even() as i32;
    let (iw, ih) = (f64::from(w) / sc / size, f64::from(h) / sc / size);
    tree.measure(g, (iw, ih), r);
    tree.arrange(0.0, 0.0, iw, ih, r);
    let x = match set.position.as_str() {
        "TopLeft" => mon.x + m,
        "TopRight" => mon.x + mon.w - w - m,
        _ => mon.x + (mon.w - w) / 2,
    };
    let y = if set.position == "Bottom" { mon.work_bottom - h - m } else { mon.y + m };
    (Drawn { x, y, w, h, tree, size }, fit)
}

/// The bar as it looks on a monitor (for comparing pictures).
#[cfg(test)]
pub fn live(g: &Gfx, mon: &Monitor, set: &Settings, snap: &Snapshot) -> Drawn {
    compose(g, mon, set, snap, None).0
}

pub fn paint(g: &Gfx, d: &Drawn, scale: f64) {
    g.snap.set(Some(scale * d.size));
    g.transformed(0.0, 0.0, d.size, || d.tree.draw(g, 0.0, 0.0, Some(scale), crate::panel::Act::None));
    g.snap.set(None);
}

/// Everything visible, as text: the same text means the same picture.
fn fingerprint(d: &Drawn) -> String {
    let mut s = format!("{},{},{},{}", d.x, d.y, d.w, d.h);
    d.tree.walk(&mut |n| match &n.kind {
        crate::ui::Kind::Text(t) => s.push_str(&format!("|{}{:x}", t.s, t.color.0)),
        crate::ui::Kind::Border { back: Some(b), .. } => s.push_str(&format!("|{:x}", b.0)),
        _ => {}
    });
    s
}

pub struct Bar {
    pub hwnd: HWND,
    pub mon: Monitor,
    /// hidden while a full-screen program covers this monitor
    suppressed: bool,
    shown: bool,
    sig: String,
    fit: Option<Fit>,
    drawn: String,
    rect: (i32, i32, i32, i32),
}

impl Bar {
    pub fn new(mon: Monitor, set: &Settings, snap: &Snapshot) -> Option<Bar> {
        // no taskbar / Alt+Tab entry, never takes focus, always on top; click-through unless switched off
        let mut ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        if set.click_through {
            ex |= WS_EX_TRANSPARENT;
        }
        let hwnd =
            unsafe { CreateWindowExW(ex, CLASS, w!("PerfBar"), WS_POPUP, mon.x, mon.y, 1, 1, None, None, Some(win::instance()), None) }.ok()?;
        let mut b = Bar { hwnd, mon, suppressed: false, shown: false, sig: String::new(), fit: None, drawn: String::new(), rect: (0, 0, 0, 0) };
        if set.acrylic {
            let a = ((0.15 + 0.60 * f64::from(set.opacity_pct) / 100.0) * 255.0).round_ties_even() as u32;
            let c = theme::get(&set.theme).back;
            win::set_accent(hwnd, Some(a << 24 | u32::from(c.b()) << 16 | u32::from(c.g()) << 8 | u32::from(c.r())));
        }
        b.set_visible(set.visible, set, snap);
        Some(b)
    }

    /// New readings.
    pub fn update(&mut self, set: &Settings, snap: &Snapshot) {
        if !self.shown {
            return;
        }
        let look = Look { set, snap, theme: theme::get(&set.theme), small: set.screen_mode(&self.mon.device, self.mon.portrait()) == "Small" };
        let sig = look.signature();
        if sig != self.sig {
            self.sig = sig;
            self.fit = None;
        }
        gfx::with(|g| {
            let (d, fit) = compose(g, &self.mon, set, snap, self.fit);
            self.fit = Some(fit);
            let f = fingerprint(&d);
            if f == self.drawn {
                return; // nothing changed on screen
            }
            let sc = self.mon.scale();
            let Some(mut s) = Surface::new(d.w, d.h) else { return };
            s.draw(sc, |g| paint(g, &d, sc));
            s.show(self.hwnd, Some((d.x, d.y)), 1.0);
            self.drawn = f;
            if self.rect != (d.x, d.y, d.w, d.h) {
                self.rect = (d.x, d.y, d.w, d.h);
                if set.acrylic {
                    // clip the blur to the pill shape; Windows owns the region afterwards
                    let round = (f64::from(d.h) * f64::from(set.roundness) / 100.0).round_ties_even() as i32;
                    unsafe { SetWindowRgn(self.hwnd, Some(CreateRoundRectRgn(0, 0, d.w + 1, d.h + 1, round, round)), true) };
                }
            }
        });
    }

    fn set_visible(&mut self, on: bool, set: &Settings, snap: &Snapshot) {
        let on = on && !self.suppressed;
        if on == self.shown {
            return;
        }
        self.shown = on;
        self.update(set, snap);
        unsafe {
            let _ = ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
        self.keep_on_top();
    }

    /// The bar was switched on or off.
    pub fn show(&mut self, set: &Settings, snap: &Snapshot) {
        self.set_visible(set.visible, set, snap);
    }

    pub fn suppress(&mut self, on: bool, set: &Settings, snap: &Snapshot) {
        if on != self.suppressed {
            self.suppressed = on;
            self.set_visible(set.visible, set, snap);
        }
    }

    /// Called every second so the pill stays above other topmost windows.
    pub fn keep_on_top(&self) {
        if self.shown {
            unsafe {
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts() {
        assert_eq!(pct(4.4), " 4%");
        assert_eq!(pct(250.0), "100%");
        assert_eq!(rate('↓', 2.4 * 1048576.0), "  ↓ 2.4 MB/s");
        assert_eq!(rate('↑', 180.0 * 1024.0), "↑ 180.0 KB/s");
    }

    /// A narrow screen gets short texts first, then fewer items, and the pill never gets wider than allowed.
    #[test]
    fn fits_narrow_screens() {
        let (set, snap) = (Settings::fresh(), crate::shots::sample());
        let mut before = usize::MAX;
        for w in [2560, 1100, 1000, 900, 700, 400] {
            let mon = Monitor { w, h: 300, dpi: 96, ..Default::default() };
            let (d, fit) = gfx::with(|g| compose(g, &mon, &set, &snap, None)).unwrap();
            assert!(f64::from(d.w) <= f64::from(w) * MAX_SHARE + 1.0, "{w}: {}", d.w);
            assert!(fit.items <= before && fit.items > 1, "{w}: {fit:?}");
            before = fit.items;
        }
    }
}
