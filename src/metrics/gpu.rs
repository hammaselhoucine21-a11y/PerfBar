//! GPU % like Task Manager. Counter instances look like
//!   pid_1234_luid_0x00000000_0x0000C1F2_phys_0_eng_0_engtype_3D
//! Per GPU: add up the utilization over all processes for each physical engine, then take the busiest engine.

use super::pdh::{Counter, Query};
use crate::win::from_wide;
use std::collections::{HashMap, HashSet};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};

#[derive(Clone, Debug)]
pub struct Adapter {
    pub name: String,
    /// same value as the luid_0x..._0x... part of the counters
    pub luid: u64,
    pub memory: u64,
}

/// Real graphics cards in Windows' order.
pub fn adapters() -> Vec<Adapter> {
    // DXGI can also list duplicate / virtual-display adapters; the counters know which ones exist
    let mut real = HashSet::new();
    if let Some(mut q) = Query::new() {
        let c = q.add(r"\GPU Adapter Memory(*)\Dedicated Usage");
        q.collect();
        q.each(c, |name, _| real.extend(luid(name).map(|l| l.0)));
    }
    let mut list = Vec::new();
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return list };
    for i in 0.. {
        let Ok(a) = (unsafe { factory.EnumAdapters1(i) }) else { break };
        let Ok(d) = (unsafe { a.GetDesc1() }) else { continue };
        let luid = u64::from(d.AdapterLuid.HighPart as u32) << 32 | u64::from(d.AdapterLuid.LowPart);
        // "Microsoft Basic Render Driver" is software
        if d.Flags & 2 != 0 || d.VendorId == 0x1414 || (!real.is_empty() && !real.contains(&luid)) {
            continue;
        }
        list.push(Adapter { name: from_wide(&d.Description), luid, memory: d.DedicatedVideoMemory as u64 });
    }
    list
}

/// The adapter id in an instance name, and the text after it.
fn luid(name: &str) -> Option<(u64, &str)> {
    let hex = |s: &str| s.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(s.len());
    let rest = &name[name.find("luid_0x")? + 7..];
    let (hi, rest) = rest.split_at(hex(rest));
    let rest = rest.strip_prefix("_0x")?;
    let (lo, rest) = rest.split_at(hex(rest));
    Some((u64::from_str_radix(hi, 16).ok()? << 32 | u64::from_str_radix(lo, 16).ok()?, rest))
}

pub struct GpuSource {
    counter: Option<Counter>,
    adapters: Vec<Adapter>,
    seen: HashSet<u64>,
}

impl GpuSource {
    pub fn new(q: &mut Query, adapters: Vec<Adapter>) -> Self {
        GpuSource { counter: q.add(r"\GPU Engine(*)\Utilization Percentage"), adapters, seen: HashSet::new() }
    }

    pub fn read(&mut self, q: &mut Query) -> Vec<(String, f64)> {
        let mut engines: HashMap<(u64, String), f64> = HashMap::new();
        q.each(self.counter, |name, v| {
            if let Some((luid, engine)) = luid(name).filter(|(_, e)| e.starts_with("_phys_") && e.contains("_engtype_")) {
                *engines.entry((luid, engine.to_string())).or_default() += v;
                self.seen.insert(luid);
            }
        });
        self.adapters
            .iter()
            // skip adapters that never show up in the counters and have no real video memory (virtual displays)
            .filter(|a| self.seen.contains(&a.luid) || a.memory >= 256 << 20)
            .map(|a| {
                let max = engines.iter().filter(|(k, _)| k.0 == a.luid).fold(0.0, |m: f64, (_, v)| m.max(*v));
                (a.name.clone(), max.clamp(0.0, 100.0))
            })
            .collect()
    }
}
