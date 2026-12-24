//! Disk active time like Task Manager = 100 - \PhysicalDisk(*)\% Idle Time. Instances look like "0 C:" or "1 D: E:"; every
//! letter on a physical disk shows that disk's value. Only fixed drives, plus removable ones while plugged in.

use super::pdh::{Counter, Query};
use crate::win::wide;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};

const REMOVABLE: u32 = 2;
const FIXED: u32 = 3;

/// (letter such as "C:", drive type, free bytes for this user or None when no disk is in it)
fn drives() -> Vec<(String, u32, Option<u64>)> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask >> i & 1 != 0)
        .filter_map(|i| {
            let letter = format!("{}:", (b'A' + i) as char);
            let root = wide(&format!("{letter}\\"));
            let kind = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
            if kind != REMOVABLE && kind != FIXED {
                return None;
            }
            let mut free = 0;
            let ok = unsafe { GetDiskFreeSpaceExW(PCWSTR(root.as_ptr()), Some(&mut free), None, None) }.is_ok();
            Some((letter, kind, ok.then_some(free)))
        })
        .collect()
}

/// Free bytes on every fixed drive.
pub fn free_space() -> Vec<(String, u64)> {
    drives().into_iter().filter(|d| d.1 == FIXED).filter_map(|(l, _, free)| Some((l, free?))).collect()
}

pub struct DiskSource {
    counter: Option<Counter>,
    next: Instant,
    allowed: Vec<String>,
}

impl DiskSource {
    pub fn new(q: &mut Query) -> Self {
        DiskSource { counter: q.add(r"\PhysicalDisk(*)\% Idle Time"), next: Instant::now(), allowed: Vec::new() }
    }

    pub fn read(&mut self, q: &mut Query) -> Vec<(String, f64)> {
        if Instant::now() >= self.next {
            self.allowed = drives().into_iter().filter(|d| d.1 == FIXED || d.2.is_some()).map(|d| d.0).collect();
            self.next = Instant::now() + Duration::from_secs(5);
        }
        let mut by_letter = BTreeMap::new();
        q.each(self.counter, |name, idle| {
            if name.len() >= 6 && name.as_bytes()[..6].eq_ignore_ascii_case(b"_Total") {
                return;
            }
            let active = (100.0 - idle).clamp(0.0, 100.0);
            for w in name.as_bytes().windows(2).filter(|w| w[0].is_ascii_alphabetic() && w[1] == b':') {
                let letter = format!("{}:", w[0].to_ascii_uppercase() as char);
                if self.allowed.contains(&letter) {
                    by_letter.insert(letter, active);
                }
            }
        });
        by_letter.into_iter().collect()
    }
}
