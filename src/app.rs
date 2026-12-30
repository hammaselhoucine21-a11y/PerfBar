//! The running app: one hidden window that gets all timers and events, the bars, the tray icon and the settings window.

use crate::bar::{self, Bar};
use crate::cities;
use crate::glow::{self, Glow};
use crate::metrics::{prayer, Sampler, SharedSettings, Snapshot};
use crate::panel::{Effect, Live};
use crate::settings::{autostart, Settings};
use crate::settings_win::{self, After, SettingsWindow};
use crate::tray::{self, Tray};
use crate::{chime, menu, win};
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;
use windows::Win32::UI::WindowsAndMessaging::*;

const HOST_CLASS: PCWSTR = w!("PerfBar.Host");
/// a new reading is ready
const SAMPLE: u32 = WM_APP + 2;
/// the settings window lost the keyboard while the app was busy
const DEACTIVATED: u32 = WM_APP + 3;

// timers of the hidden window
const T_START: usize = 1;
const T_TOP: usize = 2;
const T_REBUILD: usize = 3;
const T_APPLY: usize = 4;
const T_TRIM: usize = 5;
const T_GLOW: usize = 6;
const T_GLOW_TEST: usize = 7;

/// What the tray menu can ask for.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    OpenSettings,
    ToggleVisible,
    ScreenMode(String, &'static str),
    Theme(&'static str),
    PreviewGlow,
    Autostart(bool),
    Quit,
}

struct App {
    hwnd: HWND,
    set: Settings,
    shared: SharedSettings,
    sampler: Option<Sampler>,
    tray: Option<Tray>,
    last: Option<Snapshot>,
    bars: Vec<Bar>,
    window: Option<SettingsWindow>,
    glow: Option<Glow>,
    last_glow: String,
    layout: String,
    /// readings from the background thread
    inbox: Arc<Mutex<Option<Snapshot>>>,
    taskbar_created: u32,
    /// the tray icon was just double-clicked
    double_click: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` with the app; None when a message arrives while the app is already in use (Windows sends some of them from inside
/// other calls) or after it has quit.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn name(base: &str) -> Vec<u16> {
    win::wide(&win::profile().map_or(format!(r"Local\{base}"), |p| format!(r"Local\{base}.{p}")))
}

/// The hidden window's title: a test copy has its own.
fn host_title() -> Vec<u16> {
    win::wide(&win::profile().map_or("PerfBar".into(), |p| format!("PerfBar.{p}")))
}

/// Asks a running copy to quit (it saves its settings) and waits for it; one that hangs is ended.
pub fn close_running() {
    let title = host_title();
    unsafe {
        let Ok(hwnd) = FindWindowW(HOST_CLASS, PCWSTR(title.as_ptr())) else { return };
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) else { return };
        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        if WaitForSingleObject(process, 8000) != WAIT_OBJECT_0 {
            let _ = TerminateProcess(process, 1);
            WaitForSingleObject(process, 3000);
        }
        let _ = CloseHandle(process);
    }
}

/// Runs the app until it quits.
pub fn run(args: &[String]) {
    let has = |a: &str| args.iter().any(|x| x == a);
    let (mutex_name, signal_name) = (name("PerfBar.SingleInstance"), name("PerfBar.OpenSettings"));
    unsafe {
        let mutex = CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr()));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // already running: a second start (the Desktop icon) opens its settings window
            if !has("--autostart") {
                if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(signal_name.as_ptr())) {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                    let _ = SetEvent(e);
                }
            }
            return;
        }
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);

        let class = |name: PCWSTR, proc: WNDPROC, style: WNDCLASS_STYLES, cursor: PCWSTR| {
            let icon = LoadIconW(Some(win::instance()), PCWSTR(1 as _)).unwrap_or_default();
            let c = WNDCLASSW {
                style,
                lpfnWndProc: proc,
                hInstance: win::instance(),
                hIcon: icon,
                hCursor: LoadCursorW(None, cursor).unwrap_or_default(),
                lpszClassName: name,
                ..Default::default()
            };
            RegisterClassW(&c);
        };
        class(HOST_CLASS, Some(host_proc), WNDCLASS_STYLES(0), IDC_ARROW);
        class(bar::CLASS, Some(bar_proc), WNDCLASS_STYLES(0), IDC_HAND);
        class(settings_win::CLASS, Some(settings_proc), CS_DBLCLKS, IDC_ARROW);
        class(menu::CLASS, Some(menu::proc), CS_DROPSHADOW, IDC_ARROW);

        let title = host_title();
        // a normal (never shown) window: message-only windows do not hear about display changes
        let Ok(hwnd) = CreateWindowExW(WS_EX_TOOLWINDOW, HOST_CLASS, PCWSTR(title.as_ptr()), WS_POPUP, 0, 0, 0, 0, None, None, Some(win::instance()), None)
        else {
            return;
        };
        let mut set = Settings::load();
        set.start_with_windows = autostart::is_enabled();
        set.save(); // creates the file on the first run
        APP.with(|a| {
            *a.borrow_mut() = Some(App {
                hwnd,
                shared: Arc::new(Mutex::new(Arc::new(set.clone()))),
                set,
                sampler: None,
                tray: None,
                last: None,
                bars: Vec::new(),
                window: None,
                glow: None,
                last_glow: String::new(),
                layout: String::new(),
                inbox: Arc::default(),
                taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
                double_click: false,
            });
        });
        if has("--autostart") {
            SetTimer(Some(hwnd), T_START, 4000, None); // at logon: give Explorer and the display drivers a few seconds
        } else {
            with(App::start);
        }
        if has("--glow-test") {
            SetTimer(Some(hwnd), T_GLOW_TEST, 6000, None);
        }

        // messages, and the signal of a second start (which exists once the app has started)
        let mut signal: Option<HANDLE> = None;
        let mut msg = MSG::default();
        'run: loop {
            if signal.is_none() && with(|a| a.sampler.is_some()) == Some(true) {
                signal = CreateEventW(None, false, false, PCWSTR(signal_name.as_ptr())).ok();
            }
            let woke = MsgWaitForMultipleObjectsEx(signal.as_ref().map(std::slice::from_ref), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            if signal.is_some() && woke == WAIT_OBJECT_0 {
                command(Command::OpenSettings);
            }
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'run;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let app = APP.with(|a| a.borrow_mut().take());
        drop(app);
        if let Ok(m) = mutex {
            let _ = ReleaseMutex(m);
        }
    }
}

/// Does what a tray menu entry says.
pub fn command(c: Command) {
    with(|a| match c {
        Command::OpenSettings => a.open_settings(),
        Command::ToggleVisible => a.toggle_visible(),
        Command::ScreenMode(device, mode) => {
            a.set.set_screen_mode(&device, mode);
            a.changed();
            a.render_window();
        }
        Command::Theme(t) => {
            a.set.theme = t.into();
            a.changed();
            a.render_window();
        }
        Command::PreviewGlow => a.preview_glow(),
        Command::Autostart(on) => a.set_autostart(on),
        Command::Quit => a.quit(),
    });
}

impl App {
    fn timer(&self, id: usize, ms: u32) {
        unsafe {
            SetTimer(Some(self.hwnd), id, ms, None);
        }
    }

    fn stop_timer(&self, id: usize) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), id);
        }
    }

    fn start(&mut self) {
        if self.sampler.is_some() {
            return;
        }
        let (inbox, hwnd) = (self.inbox.clone(), self.hwnd.0 as isize);
        self.sampler = Some(Sampler::start(self.set.refresh_ms, self.shared.clone(), move |s| {
            if let Ok(mut g) = inbox.lock() {
                *g = Some(s);
            }
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as _)), SAMPLE, WPARAM(0), LPARAM(0));
            }
        }));
        self.tray = Some(Tray::new(self.hwnd));
        // keep above other topmost windows, step aside for full-screen programs, notice monitor changes we got no event for
        self.timer(T_TOP, 1000);
        // keep the memory footprint small (Task Manager shows the working set)
        self.timer(T_TRIM, 10_000);
    }

    fn live(&self) -> Live<'_> {
        settings_win::live(&self.last, self.sampler.as_ref().map(|s| s.adapters.as_slice()))
    }

    /// Runs `f` on the settings window with the settings and the live values.
    fn on_window<R>(&mut self, f: impl FnOnce(&mut SettingsWindow, &mut Settings, Live) -> R) -> Option<R> {
        let mut w = self.window.take()?;
        let mut set = std::mem::take(&mut self.set);
        let r = f(&mut w, &mut set, self.live());
        self.set = set;
        self.window = Some(w);
        Some(r)
    }

    fn render_window(&mut self) {
        self.on_window(|w, set, live| w.render(set, live));
    }

    fn open_settings(&mut self) {
        if let Some(w) = &self.window {
            w.activate();
        } else if self.sampler.is_some() {
            self.window = SettingsWindow::open(&self.set, self.live());
        }
    }

    fn close_window(&mut self) {
        if self.window.is_some() {
            self.on_window(|w, set, _| w.view.commit(set));
            self.typed_text();
            self.window = None;
            self.set.save();
        }
    }

    /// Text typed into a box of the settings window becomes a change like any other.
    fn typed_text(&mut self) {
        if self.window.as_mut().is_some_and(|w| std::mem::take(&mut w.view.unsaved)) {
            self.changed();
        }
    }

    fn quit(&mut self) {
        self.close_window();
        unsafe { PostQuitMessage(0) };
    }

    /// Save and redraw, a moment later (a dragged slider calls this many times a second).
    fn changed(&mut self) {
        self.publish();
        self.timer(T_APPLY, 120);
    }

    /// Hands the background threads the current settings.
    fn publish(&self) {
        if let Ok(mut g) = self.shared.lock() {
            *g = Arc::new(self.set.clone());
        }
    }

    fn apply(&mut self) {
        self.stop_timer(T_APPLY);
        self.set.save();
        if let Some(s) = &self.sampler {
            s.set_interval(self.set.refresh_ms);
        }
        if !self.set.prayer_glow {
            self.stop_glow();
        }
        self.rebuild();
    }

    fn set_autostart(&mut self, on: bool) {
        autostart::set(on);
        self.set.start_with_windows = on;
        self.set.save();
    }

    fn sample(&mut self) {
        let Some(s) = self.inbox.lock().ok().and_then(|mut g| g.take()) else { return };
        if let Some(t) = &mut self.tray {
            t.update(&s);
        }
        let first = self.last.is_none();
        if first {
            self.last = Some(s);
            self.rebuild();
        } else {
            self.bars.iter_mut().for_each(|b| b.update(&self.set, &s));
            self.last = Some(s);
        }
        self.check_glow();
    }

    /// Glow once per prayer: when the prayer time has just passed (first 90 seconds).
    fn check_glow(&mut self) {
        let Some(p) = self.last.as_ref().and_then(|s| s.prayer.as_ref()) else { return };
        if p.kind != prayer::Kind::Now || p.since > 90_000 || p.key == self.last_glow || !(self.set.prayer_glow || self.set.prayer_sound) {
            return;
        }
        self.last_glow = p.key.clone();
        let p = p.clone();
        if self.set.prayer_sound {
            chime::play();
        }
        if self.set.prayer_glow {
            self.start_glow(&p, self.set.glow_seconds);
        }
    }

    fn start_glow(&mut self, p: &prayer::PrayerInfo, seconds: i32) {
        self.glow = None;
        self.glow = Some(Glow::start(p, seconds, &self.set.glow_color, cities::get(&self.set.city).name));
        self.timer(T_GLOW, glow::FRAME_MS);
        self.bars.iter().for_each(Bar::keep_on_top); // the pill stays above the glow
    }

    fn stop_glow(&mut self) {
        self.stop_timer(T_GLOW);
        self.glow = None;
    }

    /// "Preview": show the glow now with the next prayer's details.
    fn preview_glow(&mut self) {
        if let Some(p) = prayer::state(cities::get(&self.set.city), win::now_utc(), &self.set.prayer_adjust_minutes) {
            self.start_glow(&p, 15);
        }
    }

    fn rebuild(&mut self) {
        self.bars.clear();
        self.layout = win::layout_key();
        let Some(last) = &self.last else { return };
        for m in win::monitors() {
            if self.set.screen_mode(&m.device, m.portrait()) != "Off" {
                self.bars.extend(Bar::new(m, &self.set, last));
            }
        }
    }

    fn every_second(&mut self) {
        let Some(last) = &self.last else { return };
        if win::layout_key() != self.layout {
            self.rebuild();
            return;
        }
        let full = if self.set.hide_on_fullscreen { win::fullscreen_rect() } else { None };
        for b in &mut self.bars {
            let m = &b.mon;
            let covered = full.is_some_and(|r| r.left <= m.x && r.top <= m.y && r.right >= m.x + m.w && r.bottom >= m.y + m.h);
            b.suppress(covered, &self.set, last);
            b.keep_on_top();
        }
    }

    fn toggle_visible(&mut self) {
        if self.glow.is_some() {
            return self.stop_glow(); // a click on the tray icon dismisses the prayer glow
        }
        self.set.visible = !self.set.visible;
        self.publish();
        self.set.save();
        if let Some(last) = &self.last {
            self.bars.iter_mut().for_each(|b| b.show(&self.set, last));
        }
        self.render_window();
    }

    fn effect(&mut self, e: Effect) {
        self.typed_text();
        match e {
            Effect::None => {}
            Effect::Changed => self.changed(),
            Effect::Close => self.close_window(),
            Effect::Minimize => {
                if let Some(w) = &self.window {
                    unsafe {
                        let _ = ShowWindow(w.hwnd, SW_MINIMIZE);
                    }
                }
            }
            Effect::Quit => self.quit(),
            Effect::Preview => self.preview_glow(),
            Effect::Autostart(on) => self.set_autostart(on),
            Effect::Chime => {
                chime::play();
                self.changed();
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------ window procedures

unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        SAMPLE => {
            with(App::sample);
        }
        WM_CLOSE => command(Command::Quit),
        tray::MESSAGE => match lp.0 as u32 {
            WM_LBUTTONUP => {
                // Windows sends another "up" after a double click: that one does not count
                if with(|a| std::mem::take(&mut a.double_click)) == Some(false) {
                    command(Command::ToggleVisible);
                }
            }
            WM_LBUTTONDBLCLK => {
                with(|a| a.double_click = true);
                command(Command::OpenSettings);
            }
            WM_RBUTTONUP => {
                if let Some(items) = with(|a| tray::menu(&a.set)) {
                    let mut p = POINT::default();
                    let _ = GetCursorPos(&mut p);
                    menu::open(items, p);
                }
            }
            _ => {}
        },
        WM_TIMER => {
            with(|a| match wp.0 {
                T_START => {
                    a.stop_timer(T_START);
                    a.start();
                }
                T_TOP => a.every_second(),
                T_REBUILD => {
                    a.stop_timer(T_REBUILD);
                    a.rebuild();
                }
                T_APPLY => a.apply(),
                T_TRIM if a.window.is_none() => win::trim_memory(),
                T_GLOW => {
                    if !a.glow.as_mut().is_some_and(Glow::frame) {
                        a.stop_glow();
                    }
                }
                T_GLOW_TEST => {
                    a.stop_timer(T_GLOW_TEST);
                    a.preview_glow();
                }
                _ => {}
            });
        }
        // screens changed or the PC woke up: wait until things are quiet, then build the bars again
        WM_DISPLAYCHANGE => {
            with(|a| a.timer(T_REBUILD, 1200));
        }
        WM_POWERBROADCAST if wp.0 as u32 == PBT_APMRESUMEAUTOMATIC || wp.0 as u32 == PBT_APMRESUMESUSPEND => {
            with(|a| a.timer(T_REBUILD, 1200));
            return LRESULT(1);
        }
        _ => {
            if with(|a| a.taskbar_created == msg) == Some(true) {
                with(|a| a.tray.as_ref().map(Tray::add)); // Explorer started again
            }
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
    }
    LRESULT(0)
}

unsafe extern "system" fn bar_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_CLOSE => LRESULT(0), // a bar goes away with the settings, not one by one
        // only arrives when "Clicks pass through the bar" is off
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            command(Command::OpenSettings);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn settings_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = ((lp.0 & 0xffff) as i16 as i32, (lp.0 >> 16 & 0xffff) as i16 as i32);
    const NOTHING: After = After::Panel(Effect::None);
    if msg == WM_SETCURSOR && lp.0 & 0xffff == HTCLIENT as isize {
        return LRESULT(1); // every mouse move sets the right one; the usual arrow in between would flicker
    }
    let after = with(|a| {
        a.on_window(|w, set, live| {
            Some(match msg {
                WM_MOUSEMOVE => w.mouse_move(x, y, set, live),
                WM_MOUSELEAVE => {
                    w.mouse_leave(set, live);
                    NOTHING
                }
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => w.mouse_down(x, y, msg == WM_LBUTTONDBLCLK, set, live),
                WM_LBUTTONUP => w.mouse_up(x, y, set, live),
                WM_RBUTTONUP => w.context(x, y, set, live),
                WM_CAPTURECHANGED => {
                    w.capture_lost(set, live);
                    NOTHING
                }
                WM_MOUSEWHEEL => {
                    w.wheel(x, y, i32::from((wp.0 >> 16) as i16), set, live);
                    NOTHING
                }
                WM_KEYDOWN => w.key(VIRTUAL_KEY(wp.0 as u16), set, live),
                WM_CHAR => {
                    w.typed(wp.0 as u16, set, live);
                    NOTHING
                }
                WM_TIMER => {
                    w.timer(set, live);
                    NOTHING
                }
                DEACTIVATED => {
                    w.deactivated(set, live);
                    NOTHING
                }
                WM_ACTIVATE if wp.0 & 0xffff == 0 => {
                    w.deactivated(set, live);
                    NOTHING
                }
                WM_CLOSE => After::Panel(Effect::Close),
                WM_DPICHANGED => {
                    let r = &*(lp.0 as *const RECT);
                    let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                    w.set_dpi((wp.0 & 0xffff) as u32, set, live);
                    NOTHING
                }
                _ => return None,
            })
        })
        .flatten()
    });
    match after {
        Some(Some(After::Panel(e))) => {
            with(|a| a.effect(e));
            LRESULT(0)
        }
        Some(Some(After::Move)) => {
            // Windows moves the window until the button is released (timers keep running meanwhile)
            const SC_MOVE_BY_MOUSE: usize = 0xf012;
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
            SendMessageW(hwnd, WM_SYSCOMMAND, Some(WPARAM(SC_MOVE_BY_MOUSE)), Some(LPARAM(0)));
            LRESULT(0)
        }
        Some(Some(After::EditMenu)) => {
            if let Some(state) = with(|a| a.window.as_ref().map(SettingsWindow::edit_state)).flatten() {
                let id = settings_win::edit_menu(hwnd, state);
                with(|a| a.on_window(|w, set, live| w.edit_command(id, set, live)));
            }
            LRESULT(0)
        }
        None if msg == WM_ACTIVATE && wp.0 & 0xffff == 0 => {
            let _ = PostMessageW(Some(hwnd), DEACTIVATED, WPARAM(0), LPARAM(0));
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
