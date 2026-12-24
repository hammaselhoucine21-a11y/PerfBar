//! The dark right-click menu of the tray icon, drawn by the app itself so it keeps the look of version 2.0.

use crate::app;
use crate::gfx::{Color, Surface};
use crate::win::{self, wide};
use std::cell::RefCell;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: windows::core::PCWSTR = w!("PerfBar.Menu");
const OPEN_TIMER: usize = 1;

const BACK: Color = Color(0xff20_222a);
const EDGE: Color = Color(0xff3e_424e);
const INK: Color = Color(0xffee_f0f5);

// sizes at 100 %
const ITEM: i32 = 22;
const SEPARATOR: i32 = 6;
const TEXT_X: i32 = 36;
/// everything beside the text
const AROUND: i32 = 75;

/// The small check picture (16 x 16): alpha and brightness of every pixel, row by row, in hex.
const CHECK: &str = include_str!("../res/check.txt");

pub struct Item {
    pub text: String,
    pub bold: bool,
    pub checked: bool,
    pub kind: ItemKind,
}

pub enum ItemKind {
    Command(app::Command),
    Sub(Vec<Item>),
    Separator,
}

impl Item {
    pub fn command(text: &str, checked: bool, c: app::Command) -> Item {
        Item { text: text.into(), bold: false, checked, kind: ItemKind::Command(c) }
    }
    pub fn sub(text: &str, items: Vec<Item>) -> Item {
        Item { text: text.into(), bold: false, checked: false, kind: ItemKind::Sub(items) }
    }
    pub fn separator() -> Item {
        Item { text: String::new(), bold: false, checked: false, kind: ItemKind::Separator }
    }
    fn is_separator(&self) -> bool {
        matches!(self.kind, ItemKind::Separator)
    }
}

struct Popup {
    hwnd: HWND,
    items: Vec<Item>,
    hot: Option<usize>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

struct Menu {
    root: Popup,
    /// open sub-menu and the item it belongs to
    sub: Option<(usize, Popup)>,
    /// the keyboard is in the sub-menu
    in_sub: bool,
    dpi: i32,
    /// top left corner of the monitor and its size
    screen: RECT,
}

thread_local! {
    static MENU: RefCell<Option<Menu>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Menu) -> R) -> Option<R> {
    MENU.with(|m| m.try_borrow_mut().ok().and_then(|mut m| m.as_mut().map(f)))
}

fn colorref(c: Color) -> COLORREF {
    COLORREF(u32::from(c.b()) << 16 | u32::from(c.g()) << 8 | u32::from(c.r()))
}

/// Windows' highlight colour, and its light version behind a chosen item.
fn highlight() -> (Color, Color) {
    let c = unsafe { GetSysColor(COLOR_HIGHLIGHT) };
    let (r, g, b) = (c as u8, (c >> 8) as u8, (c >> 16) as u8);
    let mix = |v: u8| (255.0 - (255.0 - f64::from(v)) * 0.29) as u8;
    (Color::argb(255, r, g, b), Color::argb(255, mix(r), mix(g), mix(b)))
}

fn font(dpi: i32, bold: bool) -> HFONT {
    let mut f = LOGFONTW {
        lfHeight: -(9 * dpi + 36) / 72,
        lfWeight: if bold { 700 } else { 400 },
        lfCharSet: DEFAULT_CHARSET,
        lfQuality: CLEARTYPE_QUALITY,
        ..Default::default()
    };
    for (to, from) in f.lfFaceName.iter_mut().zip(wide("Segoe UI")) {
        *to = from;
    }
    unsafe { CreateFontIndirectW(&f) }
}

fn text_width(s: &str, dpi: i32, bold: bool) -> i32 {
    let mut t = wide(s);
    t.pop();
    let mut r = RECT::default();
    unsafe {
        let dc = CreateCompatibleDC(None);
        let f = font(dpi, bold);
        let old = SelectObject(dc, f.into());
        DrawTextW(dc, &mut t, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(dc, old);
        let _ = DeleteObject(f.into());
        let _ = DeleteDC(dc);
    }
    r.right
}

fn scaled(v: i32, dpi: i32) -> i32 {
    (v * dpi + 48) / 96
}

fn size(items: &[Item], dpi: i32) -> (i32, i32) {
    let w = items.iter().map(|i| text_width(&i.text, dpi, i.bold)).max().unwrap_or(0) + scaled(AROUND, dpi);
    let h: i32 = items.iter().map(|i| scaled(if i.is_separator() { SEPARATOR } else { ITEM }, dpi)).sum();
    (w, h + scaled(4, dpi))
}

impl Popup {
    fn new(items: Vec<Item>, dpi: i32, focus: bool, place: impl FnOnce(i32, i32) -> (i32, i32)) -> Option<Popup> {
        let (w, h) = size(&items, dpi);
        let (x, y) = place(w, h);
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | if focus { WINDOW_EX_STYLE(0) } else { WS_EX_NOACTIVATE };
        let hwnd = unsafe { CreateWindowExW(ex, CLASS, w!(""), WS_POPUP, x, y, w, h, None, None, Some(win::instance()), None) }.ok()?;
        Some(Popup { hwnd, items, hot: None, x, y, w, h })
    }

    /// Top and height of an item inside the window.
    fn item_at(&self, i: usize, dpi: i32) -> (i32, i32) {
        let h = |i: &Item| scaled(if i.is_separator() { SEPARATOR } else { ITEM }, dpi);
        (scaled(2, dpi) + self.items[..i].iter().map(h).sum::<i32>(), h(&self.items[i]))
    }

    fn hit(&self, x: i32, y: i32, dpi: i32) -> Option<usize> {
        (0..self.items.len()).find(|i| {
            let (top, h) = self.item_at(*i, dpi);
            x >= 0 && x < self.w && y >= top && y < top + h && !self.items[*i].is_separator()
        })
    }

    /// The next item in a direction, skipping lines.
    fn next(&self, down: bool) -> Option<usize> {
        let n = self.items.len();
        let step = if down { 1 } else { n - 1 };
        let mut i = self.hot.unwrap_or(if down { n - 1 } else { 0 });
        for _ in 0..n {
            i = (i + step) % n;
            if !self.items[i].is_separator() {
                return Some(i);
            }
        }
        None
    }

    fn paint(&self, dpi: i32) -> Option<Surface> {
        let mut s = Surface::new(self.w, self.h)?;
        let (w, h) = (self.w, self.h);
        let dc = s.dc;
        let fill = |x: i32, y: i32, w: i32, h: i32, c: Color| unsafe {
            let b = CreateSolidBrush(colorref(c));
            FillRect(dc, &RECT { left: x, top: y, right: x + w, bottom: y + h }, b);
            let _ = DeleteObject(b.into());
        };
        let framed = |x: i32, y: i32, w: i32, h: i32, line: Color, back: Color| {
            fill(x, y, w, h, line);
            fill(x + 1, y + 1, w - 2, h - 2, back);
        };
        let px = |v: i32| scaled(v, dpi);
        let (strong, light) = highlight();
        framed(0, 0, w, h, EDGE, BACK);
        let mut checks = Vec::new();
        for (i, it) in self.items.iter().enumerate() {
            let (top, ih) = self.item_at(i, dpi);
            if it.is_separator() {
                fill(px(33), top + px(3), w - px(33) - px(2), 1, EDGE);
                continue;
            }
            let hot = self.hot == Some(i);
            if hot {
                framed(px(2), top, w - px(4), ih, strong, light);
            }
            if it.checked {
                framed(px(3), top + px(1), px(20), px(20), strong, light);
                checks.push((px(5), top + px(3)));
            }
            unsafe {
                let f = font(dpi, it.bold);
                let old = SelectObject(dc, f.into());
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, colorref(INK));
                let mut t = wide(&it.text);
                t.pop();
                let mut r = RECT { left: px(TEXT_X), top, right: w, bottom: top + ih };
                DrawTextW(dc, &mut t, &mut r, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_NOCLIP);
                SelectObject(dc, old);
                let _ = DeleteObject(f.into());
            }
            if let ItemKind::Sub(_) = it.kind {
                let (x, y) = (w - px(16), top + ih / 2);
                for k in 0..px(4) {
                    fill(x + k, y - px(4) + 1 + k, 1, 2 * (px(4) - k) - 1, Color(0xff00_0000));
                }
            }
        }
        // the check picture, blended by hand
        let data: Vec<u32> = CHECK.split_whitespace().filter_map(|v| u32::from_str_radix(v, 16).ok()).collect();
        let out = s.pixels();
        for (cx, cy) in checks {
            for (y, x) in (0..px(16)).flat_map(|y| (0..px(16)).map(move |x| (y, x))) {
                let v = data.get((y * 96 / dpi).min(15) as usize * 16 + (x * 96 / dpi).min(15) as usize).copied().unwrap_or(0);
                let (a, l) = (v >> 8, v & 0xff);
                let Some(d) = out.get_mut(((cy + y) * w + cx + x) as usize) else { continue };
                let ch = |sh: u32| ((l * a + (*d >> sh & 0xff) * (255 - a) + 127) / 255) << sh;
                *d = ch(16) | ch(8) | ch(0);
            }
        }
        Some(s)
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Opens the menu with its lower right corner at a point (the mouse at the tray icon).
pub fn open(items: Vec<Item>, at: POINT) {
    close();
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut dpi, mut dy) = (96, 96);
    unsafe {
        let m = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(m, &mut mi);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy);
    }
    let r = mi.rcMonitor;
    let dpi = dpi.max(96) as i32;
    let place = |w: i32, h: i32| ((at.x - w).min(r.right - w).max(r.left), (at.y - h).min(r.bottom - h).max(r.top));
    let Some(root) = Popup::new(items, dpi, true, place) else { return };
    let hwnd = root.hwnd;
    MENU.with(|m| *m.borrow_mut() = Some(Menu { root, sub: None, in_sub: false, dpi, screen: r }));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
    }
}

pub fn close() {
    // taken out first: destroying the windows sends messages that look at MENU again
    let old = MENU.with(|m| m.try_borrow_mut().ok().and_then(|mut m| m.take()));
    drop(old);
}

/// What to do after the menu state is no longer borrowed.
enum Then {
    Nothing,
    Close,
    Run(app::Command),
}

impl Menu {
    fn popup(&mut self, sub: bool) -> &mut Popup {
        match &mut self.sub {
            Some((_, p)) if sub => p,
            _ => &mut self.root,
        }
    }

    fn set_hot(&mut self, sub: bool, hot: Option<usize>) {
        let p = self.popup(sub);
        if p.hot != hot {
            p.hot = hot;
            unsafe {
                let _ = InvalidateRect(Some(p.hwnd), None, false);
            }
        }
    }

    /// Opens the sub-menu of a root item (or closes the open one when the item has none).
    fn open_sub(&mut self, i: Option<usize>) {
        if self.sub.as_ref().map(|s| s.0) == i {
            return;
        }
        self.sub = None;
        self.in_sub = false;
        let Some(i) = i else { return };
        let ItemKind::Sub(items) = &mut self.root.items[i].kind else { return };
        // the root keeps an empty list: nothing reads it while the menu is open
        let items = if items.is_empty() { return } else { std::mem::take(items) };
        let (top, _) = self.root.item_at(i, self.dpi);
        let (rx, ry, rw, screen) = (self.root.x, self.root.y, self.root.w, self.screen);
        let place = |w: i32, h: i32| {
            let right = rx + rw - 1;
            let x = if right + w <= screen.right { right } else { (rx - w + 1).max(screen.left) };
            (x, (ry + top).min(screen.bottom - h).max(screen.top))
        };
        if let Some(p) = Popup::new(items, self.dpi, false, place) {
            unsafe {
                let _ = ShowWindow(p.hwnd, SW_SHOWNOACTIVATE);
            }
            self.sub = Some((i, p));
        }
    }

    fn close_sub(&mut self) {
        if let Some((i, mut p)) = self.sub.take() {
            self.root.items[i].kind = ItemKind::Sub(std::mem::take(&mut p.items));
        }
        self.in_sub = false;
    }

    fn choose(&mut self, sub: bool, i: usize) -> Then {
        let p = self.popup(sub);
        match &p.items[i].kind {
            ItemKind::Command(c) => Then::Run(c.clone()),
            ItemKind::Sub(_) => {
                if self.sub.as_ref().map(|s| s.0) != Some(i) {
                    self.close_sub();
                    self.open_sub(Some(i));
                }
                Then::Nothing
            }
            ItemKind::Separator => Then::Nothing,
        }
    }

    fn key(&mut self, key: VIRTUAL_KEY) -> Then {
        let sub = self.in_sub && self.sub.is_some();
        match key {
            VK_ESCAPE | VK_LEFT if sub => self.close_sub(),
            VK_ESCAPE | VK_MENU | VK_F10 => return Then::Close,
            VK_DOWN | VK_UP | VK_TAB => {
                let back = key == VK_UP || key == VK_TAB && unsafe { GetKeyState(VK_SHIFT.0.into()) } < 0;
                if !sub {
                    self.close_sub();
                }
                let next = self.popup(sub).next(!back);
                self.set_hot(sub, next);
            }
            VK_HOME | VK_END => {
                self.popup(sub).hot = None;
                let next = self.popup(sub).next(key == VK_HOME);
                self.set_hot(sub, next);
            }
            VK_RETURN | VK_SPACE | VK_RIGHT => {
                let Some(i) = self.popup(sub).hot else { return Then::Nothing };
                let opens = !sub && matches!(self.root.items[i].kind, ItemKind::Sub(_));
                if key == VK_RIGHT && !opens {
                    return Then::Nothing;
                }
                let then = self.choose(sub, i);
                if opens && self.sub.is_some() {
                    self.in_sub = true;
                    self.set_hot(true, Some(0));
                }
                return then;
            }
            _ => {}
        }
        Then::Nothing
    }

    /// A letter chooses the item that starts with it (or goes round when there are several).
    fn letter(&mut self, c: char) -> Then {
        let sub = self.in_sub && self.sub.is_some();
        let p = self.popup(sub);
        let same = |i: &usize| p.items[*i].text.to_lowercase().starts_with(&c.to_lowercase().to_string());
        let found: Vec<usize> = (0..p.items.len()).filter(same).collect();
        let Some(next) = found.iter().find(|i| p.hot.is_none_or(|h| **i > h)).or(found.first()).copied() else { return Then::Nothing };
        self.set_hot(sub, Some(next));
        if found.len() == 1 {
            self.choose(sub, next)
        } else {
            Then::Nothing
        }
    }
}

pub unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let point = || ((lp.0 & 0xffff) as i16 as i32, (lp.0 >> 16 & 0xffff) as i16 as i32);
    let is_sub = |m: &Menu| m.sub.as_ref().is_some_and(|s| s.1.hwnd == hwnd);
    let then = match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            with(|m| {
                let (sub, dpi) = (is_sub(m), m.dpi);
                let p = m.popup(sub);
                if let Some(s) = p.paint(dpi) {
                    let _ = BitBlt(dc, 0, 0, p.w, p.h, Some(s.dc), 0, 0, SRCCOPY);
                }
            });
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEACTIVATE if with(|m| is_sub(m)) == Some(true) => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            let (x, y) = point();
            with(|m| {
                let (sub, dpi) = (is_sub(m), m.dpi);
                let i = m.popup(sub).hit(x, y, dpi);
                if m.popup(sub).hot != i {
                    if sub {
                        let parent = m.sub.as_ref().map(|s| s.0);
                        m.set_hot(false, parent);
                        m.in_sub = true;
                        let _ = KillTimer(Some(m.root.hwnd), OPEN_TIMER);
                    } else {
                        // the sub-menu under the mouse opens after the usual short wait
                        let mut wait = 400u32;
                        let _ = SystemParametersInfoW(SPI_GETMENUSHOWDELAY, 0, Some((&raw mut wait).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
                        SetTimer(Some(hwnd), OPEN_TIMER, wait.max(1), None);
                        m.in_sub = false;
                    }
                    m.set_hot(sub, i);
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                }
            });
            Then::Nothing
        }
        WM_MOUSELEAVE => {
            with(|m| {
                let sub = is_sub(m);
                // while its sub-menu is open an item stays marked
                let keep = if sub { None } else { m.sub.as_ref().map(|s| s.0) };
                m.set_hot(sub, keep);
            });
            Then::Nothing
        }
        WM_TIMER => {
            let _ = KillTimer(Some(hwnd), OPEN_TIMER);
            with(|m| {
                let hot = m.root.hot.filter(|i| matches!(m.root.items[*i].kind, ItemKind::Sub(_)));
                if m.root.hot.is_some() && m.sub.as_ref().map(|s| s.0) != hot {
                    m.close_sub();
                    m.open_sub(hot);
                }
            });
            Then::Nothing
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let (x, y) = point();
            with(|m| {
                let (sub, dpi) = (is_sub(m), m.dpi);
                match m.popup(sub).hit(x, y, dpi) {
                    Some(i) => m.choose(sub, i),
                    None => Then::Nothing,
                }
            })
            .unwrap_or(Then::Nothing)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => with(|m| m.key(VIRTUAL_KEY(wp.0 as u16))).unwrap_or(Then::Nothing),
        WM_CHAR => match char::from_u32(wp.0 as u32).filter(|c| c.is_alphanumeric()) {
            Some(c) => with(|m| m.letter(c)).unwrap_or(Then::Nothing),
            None => Then::Nothing,
        },
        WM_ACTIVATE if wp.0 & 0xffff == 0 => Then::Close, // another window was clicked
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    };
    match then {
        Then::Nothing => {}
        Then::Close => close(),
        Then::Run(c) => {
            close();
            app::command(c);
        }
    }
    LRESULT(0)
}

/// Pictures of the menu for comparing: the root with one item marked.
#[cfg(test)]
pub fn picture(items: Vec<Item>, hot: Option<usize>) -> Option<Surface> {
    let (w, h) = size(&items, 96);
    let mut s = std::mem::ManuallyDrop::new(Popup { hwnd: HWND::default(), items, hot, x: 0, y: 0, w, h }).paint(96)?;
    s.pixels().iter_mut().for_each(|p| *p |= 0xff00_0000);
    Some(s)
}
