//! `--selftest`: writes a few readings of everything to %TEMP%\perfbar_selftest.txt (used to compare against Task Manager).

use crate::fmt::{fixed, n0};
use crate::items::{self, Opt};
use crate::metrics::{prayer, Sampler, Snapshot};
use crate::settings::{ItemConfig, Settings};
use crate::win;
use std::fmt::Write;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

fn describe(x: &Snapshot) -> String {
    let gpus: Vec<String> = x.gpus.iter().map(|(n, p)| format!("{n}={}", fixed(*p, 1))).collect();
    let mut s = format!(
        "CPU {} | RAM {} ({}/{} GB) | GPU {} | NET {}% down {} B/s up {} B/s | TOKENS {} (ready={})\r\n",
        fixed(x.cpu, 1),
        fixed(x.ram, 1),
        fixed(x.ram_used_gb, 1),
        fixed(x.ram_total_gb, 1),
        gpus.join(", "),
        fixed(x.net_pct, 1),
        fixed(x.down_bps, 0),
        fixed(x.up_bps, 0),
        n0(x.tokens.unwrap_or(0)),
        if x.tokens.is_some() { "True" } else { "False" }
    );
    if let Some(p) = &x.prayer {
        let _ = write!(
            s,
            "PRAYER next={} {} kind={:?} in={} | {}\r\n",
            p.name,
            crate::dates::hhmm(p.local),
            p.kind,
            prayer::format_remaining(p.remaining),
            p.day_line
        );
    }
    s
}

pub fn run() -> String {
    let mut out: String = win::monitors().iter().map(|m| format!("SCREEN {} | {}\r\n", m.device, m.label())).collect();
    let mut all = Settings::fresh();
    all.items = items::ALL
        .iter()
        .map(|d| {
            let mut i = ItemConfig::new(d.kind, d.kind);
            match d.opt {
                Opt::Countdown => i.value = Some("2030-01-01".into()),
                Opt::Url => (i.value, i.extra) = (Some("http://127.0.0.1:8765/api/t/trade-counts".into()), Some("total".into())),
                _ => {}
            }
            i
        })
        .collect();
    let order: Vec<String> = all.items.iter().map(|i| i.id.clone()).collect();
    let (tx, rx) = mpsc::channel();
    let s = Sampler::start(1000, Arc::new(Mutex::new(Arc::new(all))), move |x| {
        let _ = tx.send(x);
    });
    let gpus: Vec<String> = s.adapters.iter().map(|a| format!("{} luid=0x{:X} vram={}MB", a.name, a.luid, a.memory >> 20)).collect();
    let _ = write!(out, "GPU adapters: {}\r\n", gpus.join(" | "));
    let end = Instant::now() + Duration::from_secs(15);
    for n in 0..5 {
        let Ok(x) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) else { break };
        out += &describe(&x);
        if n == 4 {
            for (k, v) in order.iter().filter_map(|k| Some((k, x.extra.get(k)?))) {
                let _ = write!(out, "ITEM {k} = {v}\r\n");
            }
        }
    }
    out
}
