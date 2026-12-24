//! Thin wrapper over the performance counters: one query, English counter names (works on any Windows language).

use crate::win::wide;
use windows::core::PCWSTR;
use windows::Win32::System::Performance::*;

/// as a double, and not cut off at 100 (PDH_FMT_NOCAP100)
const FORMAT: PDH_FMT = PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000);

#[derive(Clone, Copy)]
pub struct Counter(PDH_HCOUNTER);

pub struct Query {
    query: PDH_HQUERY,
    buffer: Vec<u64>, // u64 keeps the items aligned
}

impl Query {
    pub fn new() -> Option<Query> {
        let mut query = PDH_HQUERY::default();
        (unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } == 0).then_some(Query { query, buffer: Vec::new() })
    }

    /// None when the counter does not exist on this PC.
    pub fn add(&mut self, path: &str) -> Option<Counter> {
        let p = wide(path);
        let mut c = PDH_HCOUNTER::default();
        (unsafe { PdhAddEnglishCounterW(self.query, PCWSTR(p.as_ptr()), 0, &mut c) } == 0).then_some(Counter(c))
    }

    pub fn collect(&self) {
        unsafe {
            PdhCollectQueryData(self.query);
        }
    }

    pub fn value(&self, c: Counter) -> Option<f64> {
        let mut v = PDH_FMT_COUNTERVALUE::default();
        if unsafe { PdhGetFormattedCounterValue(c.0, FORMAT, None, &mut v) } != 0 || v.CStatus > 1 {
            return None;
        }
        Some(unsafe { v.Anonymous.doubleValue })
    }

    /// Calls `each` for every instance of a wildcard counter, e.g. \GPU Engine(*)\Utilization Percentage.
    pub fn each(&mut self, c: Option<Counter>, mut each: impl FnMut(&str, f64)) {
        let Some(c) = c else { return };
        for _ in 0..4 {
            let mut size = (self.buffer.len() * 8) as u32;
            let mut count = 0;
            let items: *mut PDH_FMT_COUNTERVALUE_ITEM_W = self.buffer.as_mut_ptr().cast();
            let r = unsafe { PdhGetFormattedCounterArrayW(c.0, FORMAT, &mut size, &mut count, (size > 0).then_some(items)) };
            if r == PDH_MORE_DATA {
                self.buffer = vec![0; (size as usize + 4096).div_ceil(8)];
                continue;
            }
            if r != 0 {
                return;
            }
            for i in 0..count as usize {
                let item = unsafe { &*items.add(i) };
                if item.FmtValue.CStatus > 1 || item.szName.is_null() {
                    continue;
                }
                if let Ok(name) = unsafe { item.szName.to_string() } {
                    each(&name, unsafe { item.FmtValue.Anonymous.doubleValue });
                }
            }
            return;
        }
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}
