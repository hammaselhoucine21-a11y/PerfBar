//! The tray icon and what its short right-click menu offers; everything else is in the settings window.

use crate::app::Command;
use crate::gfx::{Color, Surface};
use crate::menu::Item;
use crate::metrics::Snapshot;
use crate::settings::Settings;
use crate::theme;
use crate::win;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Mouse messages of the icon arrive at the app's window as this one.
pub const MESSAGE: u32 = WM_APP + 1;

pub struct Tray {
    hwnd: HWND,
    icon: HICON,
    tip: String,
    ticks: u32,
}

/// The round icon with three coloured bars (32 x 32).
pub fn picture() -> Option<Surface> {
    let mut s = Surface::new(32, 32)?;
    s.draw(1.0, |g| {
        // GDI+ (which drew it before) counts from the middle of a pixel, so everything sits half a pixel to the right and down
        g.fill_ellipse(0.5, 0.5, 31.0, 31.0, Color(0xff24_262c));
        for (i, (c, h)) in [(0xff4d_abf7, 11.0), (0xff69_db7c, 17.0), (0xffff_d43b, 8.0)].into_iter().enumerate() {
            g.fill_rect(7.5 + i as f64 * 6.0, 23.5 - h, 4.0, h, Color(c));
        }
    });
    Some(s)
}

fn make_icon() -> HICON {
    let Some(mut s) = picture() else { return HICON::default() };
    // an icon wants its colours not multiplied with alpha
    for p in s.pixels() {
        let a = *p >> 24;
        if a > 0 && a < 255 {
            let ch = |sh: u32| ((*p >> sh & 0xff) * 255 / a).min(255) << sh;
            *p = a << 24 | ch(16) | ch(8) | ch(0);
        }
    }
    unsafe {
        let mask = CreateBitmap(32, 32, 1, 1, None);
        let info = ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: s.bitmap() };
        let icon = CreateIconIndirect(&info).unwrap_or_default();
        let _ = DeleteObject(mask.into());
        icon
    }
}

impl Tray {
    pub fn new(hwnd: HWND) -> Tray {
        let t = Tray { hwnd, icon: make_icon(), tip: "PerfBar".into(), ticks: 0 };
        t.add();
        t
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: MESSAGE,
            hIcon: self.icon,
            ..Default::default()
        };
        for (to, from) in d.szTip.iter_mut().zip(self.tip.encode_utf16().take(127)) {
            *to = from;
        }
        d
    }

    /// Also called when Explorer starts again (it forgets all icons).
    pub fn add(&self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &self.data());
        }
    }

    /// Tooltip of the icon; refreshed about every 10 seconds.
    pub fn update(&mut self, s: &Snapshot) {
        self.ticks += 1;
        if self.ticks % 10 != 1 {
            return;
        }
        self.tip = tip(s);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &self.data());
        }
    }
}

pub fn tip(s: &Snapshot) -> String {
    let trades = s.trades.as_ref().map_or("–".into(), |t| t.full());
    format!("PerfBar · double-click for settings\nCPU {}% · RAM {}%\nTrades {trades}", s.cpu as i32, s.ram as i32)
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            let _ = DestroyIcon(self.icon);
        }
    }
}

/// Built each time the menu opens, so plugged and unplugged screens show up.
pub fn menu(set: &Settings) -> Vec<Item> {
    let screens = win::monitors().into_iter().map(|m| {
        let on = set.screen_mode(&m.device, m.portrait()) != "Off";
        let mode = if on {
            "Off"
        } else if m.portrait() {
            "Small"
        } else {
            "Full"
        };
        Item::command(&m.label(), on, Command::ScreenMode(m.device.clone(), mode))
    });
    let themes = theme::ALL.iter().map(|t| Item::command(t.name, set.theme == t.name, Command::Theme(t.name)));
    let mut settings = Item::command("Settings…", false, Command::OpenSettings);
    settings.bold = true;
    vec![
        settings,
        Item::command("Show the bar", set.visible, Command::ToggleVisible),
        Item::sub("Screens", screens.collect()),
        Item::sub("Theme", themes.collect()),
        Item::command("Preview the prayer glow", false, Command::PreviewGlow),
        Item::separator(),
        Item::command("Start with Windows", set.start_with_windows, Command::Autostart(!set.start_with_windows)),
        Item::command("Quit PerfBar", false, Command::Quit),
    ]
}
