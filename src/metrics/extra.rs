//! The optional items. Only what is switched on is read, so an unused item costs nothing. Web items are fetched in the
//! background (read only) every few minutes and shown from memory.

use super::http::{self, Url};
use super::nvml::{NvGpu, Nvml};
use super::pdh::{Counter, Query};
use super::{disk, hijri, net, prayer, Snapshot};
use crate::cities;
use crate::dates::{self, DAY};
use crate::fmt::{custom, cut, n0f};
use crate::settings::{ItemConfig, Settings};
use crate::win;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::NetworkManagement::IpHelper::{IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

struct Web {
    value: String,
    next: Instant,
    busy: bool,
}

pub struct ExtraSource {
    perf: Option<Counter>,
    base_mhz: f64,
    nvml: Nvml,
    gpus: Option<Vec<NvGpu>>, // read once per tick
    web: HashMap<String, Arc<Mutex<Web>>>,
    down: f64,
    up: f64,
    last_net: Instant,
    cpu_times: HashMap<u32, u64>,
    top_at: Option<Instant>,
    top: String,
}

const MONTHS: [&str; 12] =
    ["Muharram", "Safar", "Rabi I", "Rabi II", "Jumada I", "Jumada II", "Rajab", "Shaban", "Ramadan", "Shawwal", "Dhul Qadah", "Dhul Hijjah"];

/// "15 Rajab 1448"
pub fn hijri_text(now: i64) -> Option<String> {
    let (y, m, d) = hijri::from_day(dates::day_of(now))?;
    Some(format!("{d} {} {y}", MONTHS[m as usize - 1]))
}

/// "in 46 days", or "day 3" during Ramadan.
pub fn ramadan_text(now: i64) -> Option<String> {
    let today = dates::day_of(now);
    let (y, m, d) = hijri::from_day(today)?;
    if m == 9 {
        return Some(format!("day {d}"));
    }
    let start = hijri::month_start(if m > 9 { y + 1 } else { y }, 9)?;
    Some(format!("in {} days", start - today))
}

/// Time left until a date written as 2027-02-08 or 2027-02-08 18:00.
pub fn countdown(date: &str, now: i64) -> String {
    let Some(t) = dates::parse_local(date) else { return "set a date".into() };
    let left = t - now;
    if left <= 0 {
        return "now".into();
    }
    let (d, h, m) = (left / DAY, left / dates::HOUR % 24, left / dates::MIN % 60);
    if d >= 1 {
        format!("{d}d {h}h")
    } else {
        format!("{h}h {m:02}m")
    }
}

/// "931G", "1.8T"
pub fn size(bytes: u64) -> String {
    let b = bytes as f64;
    match bytes {
        0x100_0000_0000.. => custom(b / 1099511627776.0, 1) + "T",
        0x4000_0000.. => custom(b / 1073741824.0, 0) + "G",
        0x10_0000.. => custom(b / 1048576.0, 0) + "M",
        _ => custom(b / 1024.0, 0) + "K",
    }
}

/// One value out of an answer: `field` is a path such as "data.total"; without a field the whole text.
pub fn pick(body: &str, field: &str) -> Option<String> {
    use serde_json::value::RawValue;
    let result = if field.trim().is_empty() {
        body.trim().to_string()
    } else {
        let mut cur: Box<RawValue> = serde_json::from_str(body).ok()?;
        for part in field.split('.') {
            let mut o: BTreeMap<String, Box<RawValue>> = serde_json::from_str(cur.get()).ok()?;
            cur = o.remove(part)?;
        }
        match cur.get() {
            "true" => "True".into(),
            "false" => "False".into(),
            "null" => String::new(),
            t if t.starts_with('"') => serde_json::from_str(t).ok()?,
            t => t.into(),
        }
    };
    Some(cut(&result, 24))
}

fn ping() -> Option<String> {
    unsafe {
        let h = IcmpCreateFile().ok()?;
        let mut reply = [0u64; 16];
        let one = u32::from_ne_bytes([1, 1, 1, 1]);
        let data = [b'a'; 32];
        let mut buf = [reply; 2];
        let n = IcmpSendEcho(h, one, data.as_ptr().cast(), data.len() as u16, None, buf.as_mut_ptr().cast(), size_of_val(&buf) as u32, 3000);
        let _ = IcmpCloseHandle(h);
        reply.copy_from_slice(&buf[0]);
        let r = &*reply.as_ptr().cast::<ICMP_ECHO_REPLY>();
        (n > 0 && r.Status == 0).then(|| format!("{} ms", r.RoundTripTime))
    }
}

fn coin(symbol: &str) -> Option<String> {
    let j = http::json(&format!("https://api.coinbase.com/v2/prices/{symbol}-USD/spot"))?;
    Some(format!("${}", n0f(j["data"]["amount"].as_str()?.trim().parse().ok()?)))
}

fn battery() -> Option<String> {
    let mut p = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut p) }.ok()?;
    if p.BatteryFlag == 128 {
        return Some("none".into());
    }
    Some(format!("{}%{}", p.BatteryLifePercent.min(100), if p.ACLineStatus == 1 { " ⚡" } else { "" }))
}

/// Calls `f` with the id and program name of every process.
fn processes(mut f: impl FnMut(u32, &[u16])) {
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            f(e.th32ProcessID, &e.szExeFile);
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
}

/// Processor time used so far (100 ns ticks); None when Windows does not let us look.
fn cpu_time(pid: u32) -> Option<u64> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut a, mut b, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let r = GetProcessTimes(h, &mut a, &mut b, &mut kernel, &mut user);
        let _ = CloseHandle(h);
        let ticks = |f: FILETIME| u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime);
        r.ok().map(|()| ticks(kernel) + ticks(user))
    }
}

impl ExtraSource {
    pub fn new(q: &mut Query) -> Self {
        ExtraSource {
            perf: q.add(r"\Processor Information(_Total)\% Processor Performance"),
            base_mhz: win::base_mhz(),
            nvml: Nvml::default(),
            gpus: None,
            web: HashMap::new(),
            down: 0.0,
            up: 0.0,
            last_net: Instant::now(),
            cpu_times: HashMap::new(),
            top_at: None,
            top: "…".into(),
        }
    }

    pub fn read(&mut self, s: &Snapshot, set: &Settings, q: &Query) -> BTreeMap<String, String> {
        let dt = self.last_net.elapsed().as_secs_f64();
        self.last_net = Instant::now();
        if dt > 0.0 && dt < 30.0 {
            self.down += s.down_bps * dt;
            self.up += s.up_bps * dt;
        }
        self.gpus = None;
        set.items.iter().filter(|i| i.on && !i.def().core).map(|i| (i.id.clone(), self.value(i, s, set, q).unwrap_or_else(|| "–".into()))).collect()
    }

    /// None = no value ("–").
    fn value(&mut self, it: &ItemConfig, s: &Snapshot, set: &Settings, q: &Query) -> Option<String> {
        let now = win::now_local();
        let value = it.value.as_deref().unwrap_or("");
        Some(match it.kind.as_str() {
            "clock" if value == "seconds" => dates::hhmmss(now),
            "clock" => dates::hhmm(now),
            "date" => dates::short(now),
            "hijri" => hijri_text(now)?,
            "ramadan" => ramadan_text(now)?,
            "sunrise" => prayer::next_sun(cities::get(&set.city), win::now_utc()),
            "countdown" => countdown(value, now),
            "uptime" => {
                let up = unsafe { GetTickCount64() } as i64;
                let (d, h, m) = (up / DAY, up / dates::HOUR % 24, up / dates::MIN % 60);
                if d > 0 {
                    format!("{d}d {h}h")
                } else {
                    format!("{h}h {m:02}m")
                }
            }
            "cpuclock" => {
                let pct = q.value(self.perf?)?;
                if self.base_mhz <= 0.0 {
                    return None;
                }
                custom(self.base_mhz * pct / 100.0 / 1000.0, 2) + " GHz"
            }
            "ramgb" => format!("{} / {} GB", custom(s.ram_used_gb, 1), custom(s.ram_total_gb, 0)),
            "top" => self.top(),
            "procs" => {
                let mut n = 0;
                processes(|_, _| n += 1);
                n.to_string()
            }
            "gputemp" => self.gpu(|g| Some(format!("{}°", g.temp?)))?,
            "gpumem" => self.gpu(|g| Some(custom(g.mem_used? as f64 / 1073741824.0, 1) + "G"))?,
            "gpupower" => self.gpu(|g| Some(custom(g.watts?, 0) + "W"))?,
            "gpufan" => self.gpu(|g| Some(format!("{}%", g.fan?)))?,
            "diskfree" => disk::free_space().iter().map(|(l, free)| format!("{l} {}", size(*free))).collect::<Vec<_>>().join("  "),
            "battery" => battery()?,
            "ip" => net::local_ip()?,
            "datatoday" => format!("↓ {}  ↑ {}", size(self.down as u64), size(self.up as u64)),
            "text" if value.trim().is_empty() => "Your text".into(),
            "text" => value.into(),
            "ping" => self.cached("ping", 10, ping),
            "weather" => {
                let c = cities::get(&set.city);
                self.cached(&format!("weather:{}", c.name), 600, || {
                    let u = format!(
                        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m",
                        custom(c.lat, 4),
                        custom(c.lon, 4)
                    );
                    let t = http::json(&u)?["current"]["temperature_2m"].as_f64()?;
                    Some(format!("{}° {}", custom(t, 0), c.name))
                })
            }
            "btc" => self.cached("coin:BTC", 60, || coin("BTC")),
            "eth" => self.cached("coin:ETH", 60, || coin("ETH")),
            "gold" => self.cached("coin:PAXG", 60, || coin("PAXG")),
            "usdmad" => {
                self.cached("usdmad", 3600, || Some(custom(http::json("https://open.er-api.com/v6/latest/USD")?["rates"]["MAD"].as_f64()?, 2)))
            }
            "custom" => self.custom(value, it.extra.as_deref().unwrap_or("")),
            _ => return None,
        })
    }

    fn gpu(&mut self, pick: impl Fn(&NvGpu) -> Option<String>) -> Option<String> {
        let list = self.gpus.get_or_insert_with(|| self.nvml.read());
        let parts: Vec<String> = list.iter().filter_map(pick).collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    /// "chrome 12%"; the process list is heavy, so look every 3 seconds.
    fn top(&mut self) -> String {
        let wall = match self.top_at {
            Some(t) if t.elapsed() < Duration::from_secs(3) => return self.top.clone(),
            Some(t) => t.elapsed().as_secs_f64() * 1e7,
            None => f64::INFINITY,
        };
        self.top_at = Some(Instant::now());
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let mut times = HashMap::new();
        let mut best = (0.0, String::new());
        processes(|pid, name| {
            let Some(t) = (if pid == 0 { None } else { cpu_time(pid) }) else { return };
            times.insert(pid, t);
            if let Some(old) = self.cpu_times.get(&pid) {
                let pct = t.saturating_sub(*old) as f64 / wall / cores * 100.0;
                if pct > best.0 {
                    let n = win::from_wide(name);
                    best = (pct, if n.to_ascii_lowercase().ends_with(".exe") { n[..n.len() - 4].into() } else { n });
                }
            }
        });
        self.cpu_times = times;
        self.top = if best.1.is_empty() { "…".into() } else { format!("{} {}%", cut(&best.1, 16), custom(best.0, 0)) };
        self.top.clone()
    }

    /// The last known value of a web item; starts a new fetch in the background when it is due.
    fn cached(&mut self, key: &str, seconds: u64, fetch: impl FnOnce() -> Option<String> + Send + 'static) -> String {
        let web = self.web.entry(key.into()).or_insert_with(|| Arc::new(Mutex::new(Web { value: "…".into(), next: Instant::now(), busy: false })));
        let Ok(mut w) = web.lock() else { return "–".into() };
        if !w.busy && Instant::now() >= w.next {
            w.busy = true;
            w.next = Instant::now() + Duration::from_secs(seconds);
            let out = web.clone();
            let run = move || {
                let v = fetch().unwrap_or_else(|| "–".into());
                if let Ok(mut w) = out.lock() {
                    w.value = v;
                    w.busy = false;
                }
            };
            if std::thread::Builder::new().name("web".into()).stack_size(512 << 10).spawn(run).is_err() {
                w.busy = false;
            }
        }
        w.value.clone()
    }

    /// A number or text from a local link (this PC or the home network only).
    fn custom(&mut self, link: &str, field: &str) -> String {
        if link.trim().is_empty() {
            return "set a link".into();
        }
        let Some(url) = Url::parse(link).filter(Url::is_local) else { return "local links only".into() };
        let f = field.to_string();
        self.cached(&format!("custom:{link}|{field}"), 30, move || pick(&http::text(&url)?, &f))
    }
}
