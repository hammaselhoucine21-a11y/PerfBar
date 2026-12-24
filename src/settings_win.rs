//! The settings window itself: a layered window that shows the panel, moves with its title and passes on mouse and keyboard.

use crate::gfx::{self, Surface};
use crate::metrics::{Adapter, Snapshot};
use crate::panel::{Act, Drag, Edit, Effect, Live, View, HEIGHT, MARGIN, WIDTH};
use crate::settings::{move_item, Settings};
use crate::ui::{caret_at, caret_x, Cursor, Hit, Kind, Node};
use crate::win::{self, wide};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: PCWSTR = w!("PerfBar.Settings");
const BLINK: usize = 1;
/// DIPs per mouse wheel line
const LINE: f64 = 16.0;

/// What the app has to do once the window's state is free again.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum After {
    Panel(Effect),
    /// let Windows move the window with the mouse
    Move,
    /// Cut / Copy / Paste menu of a text box
    EditMenu,
}

impl After {
    const NOTHING: After = After::Panel(Effect::None);
}

pub struct SettingsWindow {
    pub hwnd: HWND,
    scale: f64,
    pub view: View,
    tree: Option<Node>,
    shadow: (u32, u32, Vec<u32>),
    hover: Act,
    /// the button is down on a slider, a grip, the scroll thumb or a text box
    capture: Option<Act>,
    /// where the scroll thumb was taken
    grab: f64,
    tracking: bool,
}

/// The soft shadow around the window: premultiplied black, the same size as the window.
pub fn shadow(scale: f64) -> (u32, u32, Vec<u32>) {
    // WPF's drop shadow: blur 24, depth 6 towards the lower right, opacity 0.55
    const SIGMA: f64 = 7.4;
    const STRENGTH: f64 = 0.4824;
    let (w, h) = ((WIDTH * scale).round() as usize, (HEIGHT * scale).round() as usize);
    let shift = (4.2426 * scale).floor();
    let (x0, y0) = (MARGIN * scale + shift, MARGIN * scale + shift);
    let (x1, y1) = ((WIDTH - MARGIN) * scale + shift, (HEIGHT - MARGIN) * scale + shift);
    let radius = 18.5 * scale;
    // coverage of the rounded shape, then one blur along each axis
    let mut a: Vec<f32> = vec![0.0; w * h];
    for y in 0..h {
        let py = y as f64 + 0.5;
        for x in 0..w {
            let px = x as f64 + 0.5;
            let dx = (x0 + radius - px).max(px - (x1 - radius)).max(0.0);
            let dy = (y0 + radius - py).max(py - (y1 - radius)).max(0.0);
            let edge = if dx > 0.0 && dy > 0.0 { radius - dx.hypot(dy) } else { (px - x0).min(x1 - px).min((py - y0).min(y1 - py)) };
            a[y * w + x] = (edge + 0.5).clamp(0.0, 1.0) as f32;
        }
    }
    let s = SIGMA * scale;
    let reach = (24.0 * scale) as usize;
    let mut kernel: Vec<f32> = (0..=reach).map(|i| (-((i * i) as f64) / (2.0 * s * s)).exp() as f32).collect();
    let sum = kernel[0] + 2.0 * kernel[1..].iter().sum::<f32>();
    kernel.iter_mut().for_each(|k| *k /= sum);
    let blur = |a: &[f32], n: usize, lines: usize, step: usize, next: usize| {
        let mut out = vec![0.0f32; a.len()];
        for l in 0..lines {
            for i in 0..n {
                let mut v = a[l * next + i * step] * kernel[0];
                for (k, f) in kernel.iter().enumerate().skip(1) {
                    if i >= k {
                        v += a[l * next + (i - k) * step] * f;
                    }
                    if i + k < n {
                        v += a[l * next + (i + k) * step] * f;
                    }
                }
                out[l * next + i * step] = v;
            }
        }
        out
    };
    // the shape reaches past the window on the right and at the bottom: outside counts as empty, which is what WPF does too
    let a = blur(&a, w, h, 1, w);
    let a = blur(&a, h, w, w, 1);
    let px = a.iter().map(|v| ((f64::from(*v) * STRENGTH * 255.0).round() as u32) << 24).collect();
    (w as u32, h as u32, px)
}

/// Draws the whole window.
pub fn paint(g: &gfx::Gfx, tree: &Node, shadow: &(u32, u32, Vec<u32>), round: crate::ui::Round, hover: Act) {
    g.picture(&shadow.2, shadow.0, shadow.1);
    tree.draw(g, 0.0, 0.0, round, hover);
}

fn key_down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0.into()) < 0 }
}

impl SettingsWindow {
    /// Opens in the middle of the screen the mouse is on.
    pub fn open(set: &Settings, live: Live) -> Option<SettingsWindow> {
        let mut at = POINT::default();
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (mut dpi, mut dy) = (96, 96);
        let hwnd = unsafe {
            let _ = GetCursorPos(&mut at);
            let m = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
            let _ = GetMonitorInfoW(m, &mut mi);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy);
            let sc = f64::from(dpi) / 96.0;
            let (w, h) = ((WIDTH * sc).round() as i32, (HEIGHT * sc).round() as i32);
            let r = mi.rcWork;
            let (x, y) = (r.left + (r.right - r.left - w) / 2, r.top + (r.bottom - r.top - h) / 2);
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_APPWINDOW,
                CLASS,
                w!("PerfBar Settings"),
                WS_POPUP | WS_SYSMENU,
                x,
                y,
                w,
                h,
                None,
                None,
                Some(win::instance()),
                None,
            )
            .ok()?
        };
        let mut s = SettingsWindow {
            hwnd,
            scale: f64::from(dpi) / 96.0,
            view: View { monitors: sorted_monitors(), ..Default::default() },
            tree: None,
            shadow: shadow(f64::from(dpi) / 96.0),
            hover: Act::None,
            capture: None,
            grab: 0.0,
            tracking: false,
        };
        s.render(set, live);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        s.activate();
        Some(s)
    }

    pub fn activate(&self) {
        unsafe {
            if IsIconic(self.hwnd).as_bool() {
                let _ = ShowWindow(self.hwnd, SW_RESTORE);
            }
            raise(self.hwnd);
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    /// Builds the page again from the settings and shows it.
    pub fn render(&mut self, set: &Settings, live: Live) {
        self.view.monitors = sorted_monitors();
        let r = Some(self.scale);
        self.tree = gfx::with(|g| self.view.build(g, set, live, r));
        if self.keep_caret_visible() {
            self.tree = gfx::with(|g| self.view.build(g, set, live, r));
        }
        self.show();
    }

    /// Scrolls the open text box so that its caret can be seen; true when it moved.
    fn keep_caret_visible(&mut self) -> bool {
        let (Some(tree), Some(e)) = (&self.tree, &mut self.view.edit) else { return false };
        let Some((n, ..)) = tree.find(0.0, 0.0, &|n| matches!(&n.kind, Kind::Text(t) if matches!(t.edit, Some(Some(_))))) else { return false };
        let Kind::Text(t) = &n.kind else { return false };
        let Some(text) = &t.text else { return false };
        let x = caret_x(text, e.caret as u32);
        let most = (text.width + 1.0 - n.rw).max(0.0);
        let want = e.scroll.min(x).max(x + 1.0 - n.rw).clamp(0.0, most);
        std::mem::replace(&mut e.scroll, want) != want
    }

    fn show(&mut self) {
        let Some(tree) = &self.tree else { return };
        let (w, h) = (self.shadow.0 as i32, self.shadow.1 as i32);
        let Some(mut s) = Surface::new(w, h) else { return };
        s.draw(self.scale, |g| paint(g, tree, &self.shadow, Some(self.scale), self.hover));
        s.show(self.hwnd, None, 1.0);
    }

    pub fn set_dpi(&mut self, dpi: u32, set: &Settings, live: Live) {
        self.scale = f64::from(dpi) / 96.0;
        self.shadow = shadow(self.scale);
        self.render(set, live);
    }

    // -------------------------------------------------------------------------------------------- mouse

    fn hit(&self, x: f64, y: f64) -> Hit {
        self.tree.as_ref().and_then(|t| t.hit(x, y)).unwrap_or_default()
    }

    /// Absolute place of the element with an action.
    fn place(&self, a: Act) -> Option<(&Node, f64, f64)> {
        self.tree.as_ref()?.find(0.0, 0.0, &|n| n.act == a)
    }

    fn scroll_area(&self) -> Option<(&Node, f64, f64)> {
        self.tree.as_ref()?.find(0.0, 0.0, &|n| matches!(n.kind, Kind::Scroll(_)))
    }

    fn set_cursor(&self, c: Cursor) {
        let id = match c {
            Cursor::Hand => IDC_HAND,
            Cursor::UpDown => IDC_SIZENS,
            Cursor::Beam => IDC_IBEAM,
            Cursor::None => IDC_ARROW,
        };
        unsafe {
            SetCursor(LoadCursorW(None, id).ok());
        }
    }

    pub fn mouse_move(&mut self, px: i32, py: i32, set: &mut Settings, live: Live) -> After {
        let (x, y) = (f64::from(px) / self.scale, f64::from(py) / self.scale);
        if !self.tracking {
            self.tracking = true;
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
            unsafe {
                let _ = TrackMouseEvent(&mut t);
            }
        }
        match self.capture {
            Some(a @ Act::Slide(s)) => {
                self.set_cursor(Cursor::Hand);
                let left = self.place(a).map_or(0.0, |p| p.1);
                if s.slide(set, x - left) {
                    self.render(set, live);
                    return After::Panel(Effect::Changed);
                }
                return After::NOTHING;
            }
            Some(Act::Grip(from)) => {
                self.set_cursor(Cursor::UpDown);
                let target = self.row_at(y);
                if self.view.drag.is_none_or(|d| d.target != target) {
                    self.view.drag = Some(Drag { from, target });
                    self.render(set, live);
                }
                return After::NOTHING;
            }
            Some(Act::Thumb) => {
                if let Some((n, _, top)) = self.scroll_area() {
                    if let (Some((_, len)), Some(page)) = (n.thumb(), n.kids.first()) {
                        self.view.scroll = ((y - top - self.grab) / (n.rh - len).max(1.0) * (page.desired.1 - n.rh)).max(0.0);
                        self.render(set, live);
                    }
                }
                return After::NOTHING;
            }
            Some(Act::Edit(..)) => {
                self.set_cursor(Cursor::Beam);
                if let Some(at) = self.caret_under(x) {
                    if let Some(e) = &mut self.view.edit {
                        e.move_to(at, true);
                    }
                    self.render(set, live);
                }
                return After::NOTHING;
            }
            _ => {}
        }
        let hit = self.hit(x, y);
        self.set_cursor(hit.cursor);
        self.set_hover(hit.act, set, live);
        After::NOTHING
    }

    fn set_hover(&mut self, a: Act, set: &Settings, live: Live) {
        if a == self.hover {
            return;
        }
        let edit = |a: Act| if matches!(a, Act::Edit(..)) { a } else { Act::None };
        self.hover = a;
        if self.view.hot != edit(a) {
            self.view.hot = edit(a);
            self.render(set, live);
        } else {
            self.show();
        }
    }

    pub fn mouse_leave(&mut self, set: &Settings, live: Live) {
        self.tracking = false;
        if self.capture.is_none() {
            self.set_hover(Act::None, set, live);
        }
    }

    /// The row before which a dragged item would land (the number of rows = at the end).
    fn row_at(&self, y: f64) -> Option<usize> {
        let mut i = 0;
        loop {
            let Some((_, _, grip_y)) = self.place(Act::Grip(i)) else { return Some(i) };
            // a row starts at its grip and goes on to the next row (or the end of the list)
            let end = match self.place(Act::Grip(i + 1)) {
                Some((_, _, next)) => next,
                None => self
                    .tree
                    .as_ref()?
                    .find(0.0, 0.0, &|n| {
                        n.kids.len() > i
                            && matches!(n.kind, Kind::Stack { across: false })
                            && n.kids[i].find(0.0, 0.0, &|m| m.act == Act::Grip(i)).is_some()
                    })
                    .map(|(n, _, ny)| ny + n.kids[i].y + n.kids[i].rh)?,
            };
            if y < (grip_y + end) / 2.0 {
                return Some(i);
            }
            i += 1;
        }
    }

    fn caret_under(&self, x: f64) -> Option<usize> {
        let (n, left, _) = self.tree.as_ref()?.find(0.0, 0.0, &|n| matches!(&n.kind, Kind::Text(t) if matches!(t.edit, Some(Some(_)))))?;
        let Kind::Text(t) = &n.kind else { return None };
        Some(caret_at(t.text.as_ref()?, x - left + self.view.edit.as_ref()?.scroll) as usize)
    }

    pub fn mouse_down(&mut self, px: i32, py: i32, twice: bool, set: &mut Settings, live: Live) -> After {
        let (x, y) = (f64::from(px) / self.scale, f64::from(py) / self.scale);
        let a = self.hit(x, y).act;
        match a {
            Act::Title => return After::Move,
            Act::Slide(_) | Act::Grip(_) | Act::Thumb | Act::Edit(..) => {}
            _ => return After::NOTHING,
        }
        self.capture = Some(a);
        unsafe {
            SetCapture(self.hwnd);
        }
        match a {
            Act::Grip(from) => {
                self.view.drag = Some(Drag { from, target: None });
                self.render(set, live);
            }
            Act::Thumb => {
                self.grab = self.scroll_area().and_then(|(n, _, top)| Some(y - top - n.thumb()?.0)).unwrap_or(0.0);
            }
            Act::Edit(i, f) => {
                self.view.focus(set, i, f);
                self.blink(true);
                self.render(set, live);
                let at = self.caret_under(x);
                if let (Some(e), Some(at)) = (&mut self.view.edit, at) {
                    e.move_to(at, key_down(VK_SHIFT) && !twice);
                    if twice {
                        e.select_word();
                        self.capture = None;
                    }
                }
                self.render(set, live);
            }
            _ => return self.mouse_move(px, py, set, live),
        }
        After::NOTHING
    }

    pub fn mouse_up(&mut self, px: i32, py: i32, set: &mut Settings, live: Live) -> After {
        let (x, y) = (f64::from(px) / self.scale, f64::from(py) / self.scale);
        if let Some(a) = self.capture.take() {
            unsafe {
                let _ = ReleaseCapture();
            }
            let mut e = Effect::None;
            if let Some(Drag { from, target: Some(t) }) = self.view.drag.take() {
                self.view.commit(set);
                move_item(&mut set.items, from, t as i32);
                e = Effect::Changed;
            }
            if matches!(a, Act::Grip(_)) {
                self.render(set, live);
            }
            self.after_change(px, py, set, live);
            return After::Panel(e);
        }
        let a = self.hit(x, y).act;
        if matches!(a, Act::None | Act::Title) {
            return After::NOTHING;
        }
        let e = self.view.perform(set, a);
        if matches!(e, Effect::Close | Effect::Minimize | Effect::Quit) {
            return After::Panel(e);
        }
        self.after_change(px, py, set, live);
        After::Panel(e)
    }

    /// The page may have changed under a mouse that did not move.
    fn after_change(&mut self, px: i32, py: i32, set: &Settings, live: Live) {
        self.render(set, live);
        let h = self.hit(f64::from(px) / self.scale, f64::from(py) / self.scale);
        self.set_cursor(h.cursor);
        self.set_hover(h.act, set, live);
    }

    /// Something else took the mouse (Alt+Tab while dragging): stop without moving anything.
    pub fn capture_lost(&mut self, set: &Settings, live: Live) {
        if self.capture.take().is_some() && self.view.drag.take().is_some() {
            self.render(set, live);
        }
    }

    /// Right click in a text box.
    pub fn context(&mut self, px: i32, py: i32, set: &mut Settings, live: Live) -> After {
        let (x, y) = (f64::from(px) / self.scale, f64::from(py) / self.scale);
        let Act::Edit(i, f) = self.hit(x, y).act else { return After::NOTHING };
        self.view.focus(set, i, f);
        self.blink(true);
        self.render(set, live);
        After::EditMenu
    }

    pub fn wheel(&mut self, px: i32, py: i32, delta: i32, set: &Settings, live: Live) {
        let mut p = POINT { x: px, y: py };
        unsafe {
            let _ = ScreenToClient(self.hwnd, &mut p);
        }
        let (x, y) = (f64::from(p.x) / self.scale, f64::from(p.y) / self.scale);
        let Some((n, nx, ny)) = self.scroll_area() else { return };
        if x < nx || y < ny || x > nx + n.rw || y > ny + n.rh || self.view.drag.is_some() {
            return;
        }
        let mut lines = 3u32;
        unsafe {
            let _ = SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some((&raw mut lines).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        }
        let step = if lines == u32::MAX { n.rh } else { f64::from(lines) * LINE };
        self.view.scroll = (self.view.scroll - step * f64::from(delta.signum())).max(0.0);
        self.after_change(p.x, p.y, set, live);
    }

    // -------------------------------------------------------------------------------------------- keyboard

    fn blink(&mut self, on: bool) {
        unsafe {
            if on && self.view.edit.is_some() {
                let t = GetCaretBlinkTime();
                SetTimer(Some(self.hwnd), BLINK, if t == 0 || t == u32::MAX { 1 << 30 } else { t }, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), BLINK);
            }
        }
        if let Some(e) = &mut self.view.edit {
            e.caret_on = on;
        }
    }

    pub fn timer(&mut self, set: &Settings, live: Live) {
        match &mut self.view.edit {
            Some(e) => {
                e.caret_on = !e.caret_on;
                self.render(set, live);
            }
            None => self.blink(false),
        }
    }

    /// The window lost the keyboard: store what was typed.
    pub fn deactivated(&mut self, set: &mut Settings, live: Live) {
        if self.view.edit.is_some() {
            self.view.commit(set);
            self.blink(false);
            self.render(set, live);
        }
    }

    pub fn key(&mut self, key: VIRTUAL_KEY, set: &mut Settings, live: Live) -> After {
        if key == VK_ESCAPE {
            return After::Panel(Effect::Close);
        }
        let (ctrl, shift) = (key_down(VK_CONTROL), key_down(VK_SHIFT));
        let Some(e) = &mut self.view.edit else { return After::NOTHING };
        match key {
            VK_RETURN => self.view.commit(set),
            VK_TAB => {
                self.view.focus_next(set, shift);
                if let Some(e) = &mut self.view.edit {
                    e.move_to(0, false);
                }
            }
            VK_LEFT | VK_RIGHT => e.arrow(key == VK_RIGHT, ctrl, shift),
            VK_HOME | VK_UP => e.move_to(0, shift),
            VK_END | VK_DOWN => e.move_to(usize::MAX, shift),
            VK_BACK => e.delete(false, ctrl),
            VK_DELETE if shift => cut(e, self.hwnd),
            VK_DELETE => e.delete(true, ctrl),
            VK_INSERT if ctrl => copy(e, self.hwnd),
            VK_INSERT if shift => paste(e, self.hwnd),
            VK_A if ctrl => e.select_all(),
            VK_C if ctrl => copy(e, self.hwnd),
            VK_X if ctrl => cut(e, self.hwnd),
            VK_V if ctrl => paste(e, self.hwnd),
            VK_Z if ctrl => e.undo(shift),
            VK_Y if ctrl => e.undo(true),
            _ => return After::NOTHING,
        }
        self.blink(true);
        self.render(set, live);
        After::NOTHING
    }

    pub fn typed(&mut self, unit: u16, set: &Settings, live: Live) {
        let Some(e) = &mut self.view.edit else { return };
        if unit < 0x20 || unit == 0x7f || (key_down(VK_CONTROL) && !key_down(VK_MENU)) {
            return;
        }
        e.insert(&[unit]);
        self.blink(true);
        self.render(set, live);
    }

    /// An entry of the Cut / Copy / Paste menu was chosen.
    pub fn edit_command(&mut self, id: i32, set: &Settings, live: Live) {
        let Some(e) = &mut self.view.edit else { return };
        match id {
            1 => cut(e, self.hwnd),
            2 => copy(e, self.hwnd),
            3 => paste(e, self.hwnd),
            _ => {}
        }
        self.blink(true);
        self.render(set, live);
    }

    /// (something is selected, the clipboard has text)
    pub fn edit_state(&self) -> (bool, bool) {
        let selected = self.view.edit.as_ref().is_some_and(|e| !e.selection().is_empty());
        (selected, unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) }.is_ok())
    }
}

/// Shows the Cut / Copy / Paste menu at the mouse and returns the chosen entry (0 = none).
pub fn edit_menu(hwnd: HWND, (selected, can_paste): (bool, bool)) -> i32 {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return 0 };
        let gray = |on: bool| if on { MF_STRING } else { MF_STRING | MF_GRAYED };
        let _ = AppendMenuW(m, gray(selected), 1, w!("Cut\tCtrl+X"));
        let _ = AppendMenuW(m, gray(selected), 2, w!("Copy\tCtrl+C"));
        let _ = AppendMenuW(m, gray(can_paste), 3, w!("Paste\tCtrl+V"));
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, hwnd, None);
        let _ = DestroyMenu(m);
        r.0
    }
}

fn sorted_monitors() -> Vec<win::Monitor> {
    let mut m = win::monitors();
    m.sort_by_key(|m| m.x);
    m
}

const CF_UNICODETEXT: u32 = 13;

fn copy(e: &Edit, hwnd: HWND) {
    if e.selection().is_empty() {
        return;
    }
    let t = wide(&e.selected());
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, t.len() * 2) {
            let p = GlobalLock(mem).cast::<u16>();
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(t.as_ptr(), p, t.len());
                let _ = GlobalUnlock(mem);
                // the clipboard owns the memory from here on
                let _ = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(mem.0)));
            }
        }
        let _ = CloseClipboard();
    }
}

fn cut(e: &mut Edit, hwnd: HWND) {
    copy(e, hwnd);
    if !e.selection().is_empty() {
        e.insert(&[]);
    }
}

/// Inserts the first line of the clipboard text.
fn paste(e: &mut Edit, hwnd: HWND) {
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return;
        }
        if let Ok(h) = GetClipboardData(CF_UNICODETEXT) {
            let mem = HGLOBAL(h.0);
            let p = GlobalLock(mem).cast::<u16>();
            if !p.is_null() {
                let all = std::slice::from_raw_parts(p, GlobalSize(mem) / 2);
                let end = all.iter().position(|c| matches!(c, 0 | 10 | 13)).unwrap_or(all.len());
                let t: Vec<u16> = all[..end].iter().map(|c| if *c == 9 { 0x20 } else { *c }).collect();
                let _ = GlobalUnlock(mem);
                e.insert(&t);
            }
        }
        let _ = CloseClipboard();
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

pub fn live<'a>(last: &'a Option<Snapshot>, gpus: Option<&'a [Adapter]>) -> Live<'a> {
    Live { last: last.as_ref(), gpus }
}

/// Above every ordinary window, even when Windows does not let PerfBar take the focus (it may be started from a background
/// program). It does not stay on top.
unsafe fn raise(hwnd: HWND) {
    for after in [HWND_TOPMOST, HWND_NOTOPMOST] {
        let _ = SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}
