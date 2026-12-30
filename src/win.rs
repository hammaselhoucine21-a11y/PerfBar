//! Small Windows helpers: strings, registry, clocks, monitors, blur, memory.

use crate::dates::{self, DAY};
use std::sync::{Mutex, OnceLock};
use windows::core::{s, w, BOOL, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTimeAsFileTime};
use windows::Win32::System::Threading::*;
use windows::Win32::System::Time::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

/// A copy started with PERFBAR_PROFILE=name runs beside the normal one (own settings folder, own single-instance name, no
/// autostart entry). Only used for testing.
pub fn profile() -> Option<&'static str> {
    static P: OnceLock<Option<String>> = OnceLock::new();
    P.get_or_init(|| {
        let v: String = std::env::var("PERFBAR_PROFILE").ok()?.chars().filter(char::is_ascii_alphanumeric).collect();
        (!v.is_empty()).then_some(v)
    })
    .as_deref()
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Text up to the first zero.
pub fn from_wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())])
}

pub fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None).map(HINSTANCE::from).unwrap_or_default() }
}

// ------------------------------------------------------------------------------------------------ registry (current user)

pub fn reg_exists(key: &str, name: &str) -> bool {
    let (k, n) = (wide(key), wide(name));
    unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), RRF_RT_ANY, None, None, None).is_ok() }
}

pub fn reg_set(key: &str, name: &str, value: &str) {
    let (k, n, v) = (wide(key), wide(name), wide(value));
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), REG_SZ.0, Some(v.as_ptr().cast()), (v.len() * 2) as u32);
    }
}

pub fn reg_set_dword(key: &str, name: &str, value: u32) {
    let (k, n) = (wide(key), wide(name));
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), REG_DWORD.0, Some((&raw const value).cast()), 4);
    }
}

pub fn reg_delete_tree(key: &str) {
    let k = wide(key);
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()));
    }
}

pub fn reg_delete(key: &str, name: &str) {
    let (k, n) = (wide(key), wide(name));
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()));
    }
}

/// The processor's base speed in MHz (0 = unknown).
pub fn base_mhz() -> f64 {
    let mut v = 0u32;
    let mut size = 4u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"),
            w!("~MHz"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut v).cast()),
            Some(&mut size),
        )
    };
    if r.is_ok() {
        f64::from(v)
    } else {
        0.0
    }
}

// ------------------------------------------------------------------------------------------------ clocks

fn to_systemtime(ms: i64) -> SYSTEMTIME {
    let (y, m, d) = dates::civil(dates::day_of(ms));
    let t = ms.rem_euclid(DAY);
    SYSTEMTIME {
        wYear: y as u16,
        wMonth: m as u16,
        wDayOfWeek: 0,
        wDay: d as u16,
        wHour: (t / 3_600_000) as u16,
        wMinute: (t / 60_000 % 60) as u16,
        wSecond: (t / 1000 % 60) as u16,
        wMilliseconds: (t % 1000) as u16,
    }
}

fn from_systemtime(t: &SYSTEMTIME) -> i64 {
    dates::days(t.wYear.into(), t.wMonth.into(), t.wDay.into()) * DAY
        + i64::from(t.wHour) * 3_600_000
        + i64::from(t.wMinute) * 60_000
        + i64::from(t.wSecond) * 1000
        + i64::from(t.wMilliseconds)
}

/// 100 ns ticks since 1601 to milliseconds since 1970.
pub fn filetime_ms(ticks: u64) -> i64 {
    ticks as i64 / 10_000 - 11_644_473_600_000
}

pub fn now_utc() -> i64 {
    let f = unsafe { GetSystemTimeAsFileTime() };
    filetime_ms(u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime))
}

pub fn now_local() -> i64 {
    from_systemtime(&unsafe { GetLocalTime() })
}

/// The PC's own clock at a UTC instant.
pub fn utc_to_local(ms: i64) -> i64 {
    let mut out = SYSTEMTIME::default();
    match unsafe { SystemTimeToTzSpecificLocalTimeEx(None, &to_systemtime(ms), &mut out) } {
        Ok(()) => from_systemtime(&out),
        Err(_) => ms,
    }
}

/// Clock offset (milliseconds) of a named Windows time zone at a UTC instant; 0 when Windows does not have that zone.
pub fn zone_offset(name: &str, utc: i64) -> i64 {
    static ZONE: OnceLock<Option<DYNAMIC_TIME_ZONE_INFORMATION>> = OnceLock::new();
    static YEARS: Mutex<Vec<(i64, TIME_ZONE_INFORMATION)>> = Mutex::new(Vec::new());
    let zone = ZONE.get_or_init(|| {
        let mut z = DYNAMIC_TIME_ZONE_INFORMATION::default();
        let mut i = 0;
        while unsafe { EnumDynamicTimeZoneInformation(i, &mut z) } == 0 {
            if from_wide(&z.TimeZoneKeyName) == name {
                return Some(z);
            }
            i += 1;
        }
        None
    });
    let Some(zone) = zone else { return 0 };
    let year = dates::civil(dates::day_of(utc)).0;
    let Ok(mut years) = YEARS.lock() else { return 0 };
    let info = match years.iter().find(|y| y.0 == year) {
        Some(y) => y.1,
        None => {
            let mut t = TIME_ZONE_INFORMATION::default();
            if unsafe { GetTimeZoneInformationForYear(year as u16, Some(zone), &mut t) }.is_err() {
                return 0;
            }
            if years.len() > 8 {
                years.clear();
            }
            years.push((year, t));
            t
        }
    };
    let mut out = SYSTEMTIME::default();
    match unsafe { SystemTimeToTzSpecificLocalTime(Some(&info), &to_systemtime(utc), &mut out) } {
        Ok(()) => from_systemtime(&out) - utc,
        Err(_) => 0,
    }
}

// ------------------------------------------------------------------------------------------------ monitors and windows

#[derive(Clone, Debug, Default)]
pub struct Monitor {
    /// physical pixels
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// lower edge of the area above the taskbar
    pub work_bottom: i32,
    pub dpi: u32,
    /// stable name such as \\.\DISPLAY1 (used by the per-screen setting)
    pub device: String,
    pub primary: bool,
}

impl Monitor {
    pub fn portrait(&self) -> bool {
        self.h > self.w
    }
    pub fn scale(&self) -> f64 {
        f64::from(self.dpi) / 96.0
    }
    /// "Screen 2  1080×1920 portrait" as the tray menu shows it; the number matches Windows' Display settings.
    pub fn label(&self) -> String {
        let digits = self.device.len() - self.device.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let num = if digits > 0 { &self.device[self.device.len() - digits..] } else { "?" };
        let portrait = if self.portrait() { " portrait" } else { "" };
        let main = if self.primary { "  main" } else { "" };
        format!("Screen {num}  {}×{}{portrait}{main}", self.w, self.h)
    }
}

/// All attached monitors in physical pixels.
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn each(h: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let list = unsafe { &mut *(data.0 as *mut Vec<Monitor>) };
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(h, (&raw mut mi).cast()) }.as_bool() {
            let (mut dx, mut dy) = (96, 96);
            let _ = unsafe { GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) };
            let r = mi.monitorInfo.rcMonitor;
            list.push(Monitor {
                x: r.left,
                y: r.top,
                w: r.right - r.left,
                h: r.bottom - r.top,
                work_bottom: mi.monitorInfo.rcWork.bottom,
                dpi: if dx == 0 { 96 } else { dx },
                device: from_wide(&mi.szDevice),
                primary: mi.monitorInfo.dwFlags & 1 != 0,
            });
        }
        TRUE
    }
    let mut list: Vec<Monitor> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut list as isize));
    }
    list
}

/// Changes when a monitor is added, removed, moved or scaled.
pub fn layout_key() -> String {
    monitors().iter().map(|m| format!("{},{},{},{},{};", m.x, m.y, m.w, m.h, m.dpi)).collect()
}

/// The rectangle of a full-screen foreground window of another program, if any.
pub fn fullscreen_rect() -> Option<RECT> {
    unsafe {
        let h = GetForegroundWindow();
        let mut r = RECT::default();
        // a maximized window also covers the whole screen when the taskbar auto-hides: that is not "full screen"
        if h.is_invalid() || IsZoomed(h).as_bool() || GetWindowRect(h, &mut r).is_err() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return None;
        }
        let mut name = [0u16; 64];
        let n = GetClassNameW(h, &mut name).max(0) as usize;
        let class = String::from_utf16_lossy(&name[..n]);
        (!["Progman", "WorkerW", "Shell_TrayWnd", "XamlExplorerHostIslandWindow"].contains(&class.as_str())).then_some(r)
    }
}

/// Switches the acrylic blur behind a window on (with a tint, AABBGGRR) or off.
pub fn set_accent(hwnd: HWND, tint: Option<u32>) {
    #[repr(C)]
    struct Accent {
        state: i32,
        flags: i32,
        color: u32,
        animation: i32,
    }
    #[repr(C)]
    struct Data {
        attribute: i32,
        data: *mut Accent,
        size: usize,
    }
    type SetAttribute = unsafe extern "system" fn(HWND, *mut Data) -> i32;
    static F: OnceLock<Option<SetAttribute>> = OnceLock::new();
    let f = F.get_or_init(|| unsafe {
        let user = GetModuleHandleW(w!("user32.dll")).ok()?;
        let p = GetProcAddress(user, s!("SetWindowCompositionAttribute"))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, SetAttribute>(p))
    });
    let Some(f) = f else { return };
    let mut a = Accent { state: if tint.is_some() { 4 } else { 0 }, flags: 0, color: tint.unwrap_or(0), animation: 0 };
    let mut d = Data { attribute: 19, data: &mut a, size: size_of::<Accent>() };
    unsafe {
        f(hwnd, &mut d);
    }
}

/// Hands unused pages back to Windows (keeps the Task Manager number small).
pub fn trim_memory() {
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}
