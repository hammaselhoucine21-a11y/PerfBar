//! The "Trades" item: everything Nexa ever simulated or traded, read (never written) from Nexa Terminal v2 on this PC: one GET
//! every 60 seconds. Main source /api/t/trade-counts; an error status or unusable body falls back to /api/t/home. While the
//! server is off (it only runs with the Nexa Terminal v2 app) there is no value until the next try works.

use super::http::{self, Url};
use crate::fmt::{custom, n0};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const URL: &str = "http://127.0.0.1:8765/api/t/trade-counts";
const FALLBACK_URL: &str = "http://127.0.0.1:8765/api/t/home";

/// Every field is optional: None means "not known" (the fallback only knows one count), never 0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TradesInfo {
    /// loose screen + exams + dev + claim checks + old lab + paper + demo
    pub grand_total: Option<i64>,
    /// older field, used when grand_total_trades is missing
    pub total: Option<i64>,
    /// backtest versions run ("tests")
    pub runs: Option<i64>,
    pub screener: Option<i64>,
    pub exam: Option<i64>,
    pub dev: Option<i64>,
    /// exam + dev; also the only count the fallback knows
    pub backtest: Option<i64>,
    pub claims: Option<i64>,
    pub old_lab: Option<i64>,
    pub paper: Option<i64>,
    pub demo: Option<i64>,
    /// true for about 10 s after the Nexa app starts
    pub indexing: bool,
    pub updated: Option<String>,
    pub from_fallback: bool,
}

/// 1,906,123,456 -> "1.906B", 4,012,345 -> "4.0M", 208,001 -> "208.0K", 64 -> "64".
pub fn short(v: i64) -> String {
    let d = v as f64;
    match v {
        1_000_000_000.. => custom(d / 1e9, 3) + "B",
        1_000_000.. => custom(d / 1e6, 1) + "M",
        1000.. => custom(d / 1e3, 1) + "K",
        _ => v.to_string(),
    }
}

impl TradesInfo {
    /// The big number: grand total, else total, else (fallback source) the backtest count.
    fn headline(&self) -> Option<i64> {
        self.grand_total.or(self.total).or(self.backtest)
    }

    /// Bar text after "Trades": "1.906B · 4.0M tests". "…" while the app is still indexing; "–" when nothing is known.
    pub fn full(&self) -> String {
        if self.indexing {
            return "…".into();
        }
        match (self.headline(), self.runs) {
            (Some(h), Some(r)) => format!("{} · {} tests", short(h), short(r)),
            (Some(h), None) => short(h),
            (None, Some(r)) => short(r) + " tests",
            _ => "–".into(),
        }
    }

    /// Short form for narrow screens: only the big number.
    pub fn compact(&self) -> String {
        match self.headline() {
            Some(h) if !self.indexing => short(h),
            _ => self.full(),
        }
    }

    /// (name, count) lines for the settings window, then the update time.
    pub fn lines(&self) -> [(&'static str, String); 9] {
        let f = |v: Option<i64>| v.map_or("unknown".into(), n0);
        let updated = match self.updated.as_deref() {
            Some(u) if !u.is_empty() => u.into(),
            _ if self.from_fallback => "(counts from the home page only)".into(),
            _ => "unknown".into(),
        };
        [
            ("Loose screen", f(self.screener)),
            ("Exams", f(self.exam)),
            ("Dev runs", f(self.dev)),
            ("Claim checks", f(self.claims)),
            ("Old lab", f(self.old_lab)),
            ("Paper", f(self.paper)),
            ("Demo", f(self.demo)),
            ("Tests run", f(self.runs)),
            ("Updated", updated),
        ]
    }
}

fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().map(|d| d.round_ties_even() as i64))
}

/// /api/t/trade-counts. Err = bad JSON; Ok(None) = no count at all in it (then the fallback is tried).
pub fn parse(json: &str) -> serde_json::Result<Option<TradesInfo>> {
    let r: Value = serde_json::from_str(json)?;
    let t = TradesInfo {
        grand_total: int(&r["grand_total_trades"]),
        total: int(&r["total"]),
        runs: int(&r["runs"]["total"]),
        screener: int(&r["screener"]["trades"]),
        exam: int(&r["backtest"]["exam"]),
        dev: int(&r["backtest"]["dev"]),
        backtest: int(&r["backtest"]["trades"]),
        claims: int(&r["claims"]["trades"]),
        old_lab: int(&r["old_lab"]["trades"]),
        paper: int(&r["paper"]["taken"]),
        demo: int(&r["demo"]["trades"]),
        indexing: r["screener"]["indexing"] == true || r["indexing"] == true,
        updated: r["updated_utc"].as_str().map(Into::into),
        from_fallback: false,
    };
    let counts = [t.grand_total, t.total, t.runs, t.screener, t.exam, t.dev, t.backtest, t.claims, t.old_lab, t.paper, t.demo];
    Ok(counts.iter().any(Option::is_some).then_some(t))
}

/// /api/t/home: counter.trades_simulated is the backtest count; everything else stays unknown.
pub fn parse_home(json: &str) -> serde_json::Result<Option<TradesInfo>> {
    let r: Value = serde_json::from_str(json)?;
    Ok(int(&r["counter"]["trades_simulated"]).map(|b| TradesInfo { backtest: Some(b), from_fallback: true, ..Default::default() }))
}

fn read() -> Option<TradesInfo> {
    let fetch = |u| http::get(&Url::parse(u)?, Duration::from_secs(3)); // None = server off or too slow
    let (status, body) = fetch(URL)?;
    if (200..300).contains(&status) {
        if let Ok(Some(t)) = parse(&body) {
            return Some(t);
        }
    }
    let (status, body) = fetch(FALLBACK_URL)?;
    if (200..300).contains(&status) {
        parse_home(&body).ok().flatten()
    } else {
        None
    }
}

pub struct TradesSource(Arc<Mutex<Option<TradesInfo>>>);

impl TradesSource {
    pub fn start() -> Self {
        let cur = Arc::new(Mutex::new(None));
        let out = cur.clone();
        let _ = std::thread::Builder::new().name("trades".into()).stack_size(256 << 10).spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            loop {
                let t = read();
                if let Ok(mut g) = out.lock() {
                    *g = t;
                }
                std::thread::sleep(Duration::from_secs(60));
            }
        });
        TradesSource(cur)
    }

    pub fn current(&self) -> Option<TradesInfo> {
        self.0.lock().ok().and_then(|g| g.clone())
    }
}
