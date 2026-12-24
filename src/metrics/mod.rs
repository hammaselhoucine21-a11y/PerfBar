//! Everything the bar can show, read in the background.

pub mod disk;
pub mod extra;
pub mod gpu;
pub mod hijri;
pub mod http;
pub mod net;
pub mod nvml;
pub mod pdh;
pub mod prayer;
pub mod tokens;
pub mod trades;

use crate::cities;
use crate::settings::Settings;
use crate::win;
use pdh::Query;
use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

pub use gpu::Adapter;

/// One reading of everything.
#[derive(Clone, Default)]
pub struct Snapshot {
    pub cpu: f64,
    pub ram: f64,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    /// (name, percent)
    pub gpus: Vec<(String, f64)>,
    pub net_pct: f64,
    pub down_bps: f64,
    pub up_bps: f64,
    /// (letter such as "C:", percent)
    pub disks: Vec<(String, f64)>,
    /// all-time Claude tokens; None until the first count is ready
    pub tokens: Option<i64>,
    /// None when both prayer options are off
    pub prayer: Option<prayer::PrayerInfo>,
    /// None = Nexa not reachable
    pub trades: Option<trades::TradesInfo>,
    /// text of every optional item that is switched on, by item id
    pub extra: BTreeMap<String, String>,
}

/// The settings as the background threads see them (replaced as a whole on every change).
pub type SharedSettings = Arc<Mutex<Arc<Settings>>>;

pub fn current(s: &SharedSettings) -> Arc<Settings> {
    s.lock().map(|g| g.clone()).unwrap_or_else(|p| p.into_inner().clone())
}

/// (percent, used GB, total GB)
fn memory() -> (f64, f64, f64) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_err() {
        return (0.0, 0.0, 0.0);
    }
    const GB: f64 = 1073741824.0;
    (f64::from(m.dwMemoryLoad), (m.ullTotalPhys - m.ullAvailPhys) as f64 / GB, m.ullTotalPhys as f64 / GB)
}

struct Interval {
    ms: Mutex<(u64, u32)>, // interval, number of changes
    changed: Condvar,
}

/// One background thread reads every source once per tick.
pub struct Sampler {
    interval: Arc<Interval>,
    pub adapters: Vec<Adapter>,
}

impl Sampler {
    pub fn start(ms: i32, set: SharedSettings, updated: impl Fn(Snapshot) + Send + 'static) -> Sampler {
        let interval = Arc::new(Interval { ms: Mutex::new((ms as u64, 0)), changed: Condvar::new() });
        let adapters = gpu::adapters();
        let (iv, ad) = (interval.clone(), adapters.clone());
        let _ = std::thread::Builder::new().name("sampler".into()).stack_size(256 << 10).spawn(move || run(&iv, ad, &set, updated));
        Sampler { interval, adapters }
    }

    pub fn set_interval(&self, ms: i32) {
        if let Ok(mut g) = self.interval.ms.lock() {
            if g.0 != ms as u64 {
                *g = (ms as u64, g.1 + 1);
                self.interval.changed.notify_all();
            }
        }
    }
}

fn run(interval: &Interval, adapters: Vec<Adapter>, set: &SharedSettings, updated: impl Fn(Snapshot)) {
    let Some(mut q) = Query::new() else { return };
    // CPU % like Task Manager
    let cpu = q.add(r"\Processor Information(_Total)\% Processor Utility").or_else(|| q.add(r"\Processor(_Total)\% Processor Time"));
    let mut gpu = gpu::GpuSource::new(&mut q, adapters);
    let mut disk = disk::DiskSource::new(&mut q);
    let mut extra = extra::ExtraSource::new(&mut q);
    let mut net = net::NetSource::new();
    let tokens = tokens::TokenSource::start();
    let trades = trades::TradesSource::start();

    q.collect(); // the first reading is always 0
    net.read(); // first look at the byte counters

    let first = interval.ms.lock().map(|g| g.0.min(700)).unwrap_or(700);
    let mut next = Instant::now() + Duration::from_millis(first);
    loop {
        // wait for the next tick; a changed interval starts counting again
        let ms = {
            let Ok(mut g) = interval.ms.lock() else { return };
            let mut seen = g.1;
            loop {
                let now = Instant::now();
                if now >= next {
                    break g.0;
                }
                let Ok((back, _)) = interval.changed.wait_timeout(g, next - now) else { return };
                g = back;
                if g.1 != seen {
                    seen = g.1;
                    next = Instant::now() + Duration::from_millis(g.0);
                }
            }
        };
        next += Duration::from_millis(ms);
        if next < Instant::now() {
            next = Instant::now() + Duration::from_millis(ms); // after sleep: do not catch up
        }

        let cfg = current(set);
        q.collect();
        let (ram, ram_used_gb, ram_total_gb) = memory();
        net.read();
        let mut s = Snapshot {
            cpu: cpu.and_then(|c| q.value(c)).unwrap_or(0.0).clamp(0.0, 100.0),
            ram,
            ram_used_gb,
            ram_total_gb,
            gpus: gpu.read(&mut q),
            net_pct: net.pct,
            down_bps: net.down_bps,
            up_bps: net.up_bps,
            disks: disk.read(&mut q),
            tokens: tokens.total(),
            trades: trades.current(),
            ..Default::default()
        };
        s.extra = extra.read(&s, &cfg, &q);
        if cfg.prayer_glow || cfg.has("prayer") {
            s.prayer = prayer::state(cities::get(&cfg.city), win::now_utc(), &cfg.prayer_adjust_minutes);
        }
        updated(s);
    }
}
