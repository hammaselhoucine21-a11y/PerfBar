//! `PerfBar.exe --shots folder`: draws the bar and every settings tab to PNG files with made-up readings, for the README.
//! Nothing of this PC (names, numbers) is in the pictures.

use crate::dates::{self, HOUR, MIN};
use crate::gfx::{Color, Gfx, Surface};
use crate::metrics::{prayer, trades::TradesInfo, Adapter, Snapshot};
use crate::panel::{Act, Live, View, HEIGHT, TABS, WIDTH};
use crate::settings::{ItemConfig, Settings};
use crate::win::{self, wide, Monitor};
use crate::{bar, glow, settings_win, theme};
use std::path::Path;
use windows::core::{Result, PCWSTR};
use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;

const SCALE: f64 = 2.0;

pub fn sample() -> Snapshot {
    Snapshot {
        cpu: 26.0,
        ram: 49.0,
        ram_used_gb: 15.6,
        ram_total_gb: 31.9,
        gpus: vec![("RTX 5060 Ti".into(), 14.0), ("RTX 4060".into(), 3.0)],
        net_pct: 1.0,
        down_bps: 2.4 * 1048576.0,
        up_bps: 180.0 * 1024.0,
        disks: vec![("C:".into(), 4.0), ("D:".into(), 0.0)],
        tokens: Some(12_400_000_000),
        trades: Some(TradesInfo {
            grand_total: Some(1_906_000_000),
            runs: Some(4_000_000),
            screener: Some(1_895_000_000),
            exam: Some(6_200_000),
            dev: Some(3_100_000),
            claims: Some(1_500_000),
            old_lab: Some(199_000),
            paper: Some(940),
            demo: Some(60),
            updated: Some("2027-01-01T00:00:00Z".into()),
            ..Default::default()
        }),
        prayer: Some(prayer::PrayerInfo {
            name: "Asr",
            name_ar: "العصر",
            local: dates::days(2027, 1, 1) * dates::DAY + 14 * HOUR + 52 * MIN,
            remaining: 125 * MIN,
            since: 0,
            kind: prayer::Kind::Normal,
            key: "demo".into(),
            day_line: String::new(),
        }),
        ..Default::default()
    }
}

pub fn gpus() -> Vec<Adapter> {
    ["NVIDIA GeForce RTX 5060 Ti", "NVIDIA GeForce RTX 4060"].map(|n| Adapter { name: n.into(), luid: 0, memory: 0 }).into()
}

/// Writes premultiplied pixels as a PNG file.
pub fn save(s: &mut Surface, dpi: f64, file: &Path) -> Result<()> {
    let (w, h) = (s.w as u32, s.h as u32);
    let mut px: Vec<u8> = Vec::with_capacity((w * h * 4) as usize);
    for p in s.pixels() {
        let a = *p >> 24;
        let ch = |sh: u32| ((*p >> sh & 0xff) * 255 + a / 2).checked_div(a).unwrap_or(0).min(255) as u8;
        px.extend([ch(0), ch(8), ch(16), a as u8]);
    }
    let name = wide(&file.to_string_lossy());
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(PCWSTR(name.as_ptr()), GENERIC_WRITE.0)?;
        let png = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        png.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        png.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or(windows::Win32::Foundation::E_FAIL)?;
        frame.Initialize(None)?;
        frame.SetSize(w, h)?;
        frame.SetResolution(dpi, dpi)?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut format)?;
        frame.WritePixels(h, w * 4, &px)?;
        frame.Commit()?;
        png.Commit()?;
    }
    Ok(())
}

/// Draws `w` x `h` DIPs at twice the size into a file.
fn shot(folder: &Path, name: &str, w: f64, h: f64, f: impl FnOnce(&Gfx)) {
    if let Some(mut s) = Surface::new((w * SCALE).ceil() as i32, (h * SCALE).ceil() as i32) {
        s.draw(SCALE, f);
        let _ = save(&mut s, 96.0 * SCALE, &folder.join(format!("{name}.png")));
    }
}

pub fn render(folder: &Path) {
    let _ = std::fs::create_dir_all(folder);
    let mut set = Settings::fresh();
    set.start_with_windows = true;
    set.opacity_pct = 90;
    let snap = sample();
    let mon = Monitor { w: 2560, h: 1440, work_bottom: 1400, dpi: 96, device: r"\\.\DISPLAY1".into(), primary: true, ..Default::default() };
    let bar_shot = |name: &str, set: &Settings, snap: &Snapshot| {
        if let Some((tree, w, h)) = crate::gfx::with(|g| bar::preview(g, &mon, set, snap)) {
            shot(folder, name, w, h, |g| tree.draw(g, 0.0, 0.0, None, Act::None));
        }
    };
    for t in &theme::ALL {
        set.theme = t.name.into();
        bar_shot(&format!("bar-{}", t.name.to_lowercase()), &set, &snap);
    }
    set.theme = "Dark".into();

    // a bar with some of the added items
    let mut extras = Settings::fresh();
    extras.opacity_pct = 90;
    let mut full = sample();
    extras.items.clear();
    for (kind, v) in [
        ("clock", "14:52"),
        ("hijri", "22 Rajab 1448"),
        ("weather", "17° Oujda"),
        ("btc", "$98,400"),
        ("gputemp", "41° · 36°"),
        ("ping", "24 ms"),
        ("uptime", "3d 6h"),
        ("countdown", "12d 4h"),
    ] {
        extras.items.push(ItemConfig::new(kind, kind));
        full.extra.insert(kind.into(), v.into());
    }
    bar_shot("bar-items", &extras, &full);

    // the prayer glow on a dark screen
    if let Some(p) = &snap.prayer {
        let (w, h) = (1280, 720);
        let mut frame = glow::Frame::new(w, h, 96);
        frame.draw(1.2, "GreenGold");
        let (pw, ph) = (w as usize * 2, h as usize * 2);
        let mut px = vec![0; pw * ph];
        glow::Scaler::new(&frame, pw, ph).run(&frame, &mut px);
        let banner = crate::gfx::with(|g| glow::banner(g, p, "Oujda"));
        shot(folder, "prayer-glow", w.into(), h.into(), |g| {
            g.fill_rect(0.0, 0.0, w.into(), h.into(), Color(0xff0d_1018));
            g.picture(&px, pw as u32, ph as u32);
            banner.iter().for_each(|b| glow::draw_banner(g, b, w.into()));
        });
    }

    let gpus = gpus();
    let shadow = settings_win::shadow(SCALE);
    let live = Live { last: Some(&snap), gpus: Some(&gpus) };
    for (tab, name) in TABS.iter().enumerate() {
        let mut monitors = win::monitors();
        monitors.sort_by_key(|m| m.x);
        let mut view = View { tab, monitors, ..Default::default() };
        if let Some(tree) = crate::gfx::with(|g| view.build(g, &set, live, None)) {
            shot(folder, &format!("settings-{}", name.replace(' ', "-").to_lowercase()), WIDTH, HEIGHT, |g| {
                settings_win::paint(g, &tree, &shadow, None, Act::None);
            });
        }
    }
}
