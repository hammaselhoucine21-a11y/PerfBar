//! Prayer times for a Moroccan city, worked out offline (no internet). Morocco method: Fajr 19 degrees, Isha 17 degrees, Asr
//! with the standard shadow, Dhuhr and Maghrib 5 minutes after the sun's passage / sunset (like the Habous timetable).
//! Times are shown on the Moroccan clock, taken from Windows' "Morocco Standard Time" zone data, whatever the PC's own time
//! zone is. The countdown always uses real (UTC) instants. All instants are milliseconds since 1970.

use crate::cities::City;
use crate::dates::{self, DAY, MIN};
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Normal,
    Soon,
    Now,
}

/// What the pill shows: the next prayer (or the one that just started).
#[derive(Clone, Debug)]
pub struct PrayerInfo {
    pub name: &'static str,
    pub name_ar: &'static str,
    /// prayer time on the Moroccan clock
    pub local: i64,
    /// until the prayer (Normal / Soon)
    pub remaining: i64,
    /// since the prayer started (Now)
    pub since: i64,
    pub kind: Kind,
    /// "2026-12-07-Asr": one glow per prayer
    pub key: String,
    /// "Fajr 06:28 · Dhuhr 13:05 · ..." (today)
    pub day_line: String,
}

pub const NAMES: [&str; 5] = ["Fajr", "Dhuhr", "Asr", "Maghrib", "Isha"];
const NAMES_AR: [&str; 5] = ["الفجر", "الظهر", "العصر", "المغرب", "العشاء"];
/// amber when this close
const SOON: i64 = 10 * MIN;
/// "NOW" for this long after the time
const NOW: i64 = 5 * MIN;

/// Equation of time (minutes) and the sun's declination (radians) at noon of a day.
fn sun_position(day: i64) -> (f64, f64) {
    let (y, _, _) = dates::civil(day);
    let doy = (day - dates::days(y, 1, 1) + 1) as f64;
    let g = 2.0 * PI / 365.0 * (doy - 1.0);
    let eq = 229.18 * (0.000075 + 0.001868 * g.cos() - 0.032077 * g.sin() - 0.014615 * (2.0 * g).cos() - 0.040849 * (2.0 * g).sin());
    let decl = 0.006918 - 0.399912 * g.cos() + 0.070257 * g.sin() - 0.006758 * (2.0 * g).cos() + 0.000907 * (2.0 * g).sin()
        - 0.002697 * (3.0 * g).cos()
        + 0.00148 * (3.0 * g).sin();
    (eq, decl)
}

/// Minutes between solar noon and the sun standing at `alt` degrees.
fn hour_angle(alt: f64, lat: f64, decl: f64) -> f64 {
    let c = ((alt * PI / 180.0).sin() - lat.sin() * decl.sin()) / (lat.cos() * decl.cos());
    4.0 * (c.clamp(-1.0, 1.0).acos() * 180.0 / PI)
}

/// The five prayers of one Moroccan calendar day as UTC instants.
pub fn day(city: &City, day: i64, adjust: &[i32]) -> [i64; 5] {
    let (eq, decl) = sun_position(day);
    let lat = city.lat * PI / 180.0;
    let noon = 720.0 - 4.0 * city.lon - eq; // minutes after 00:00 UTC
    let asr_alt = (1.0 / (1.0 + (lat - decl).abs().tan())).atan() * 180.0 / PI;
    let min = [
        noon - hour_angle(-19.0, lat, decl),
        noon + 5.0,
        noon + hour_angle(asr_alt, lat, decl),
        noon + hour_angle(-0.833, lat, decl) + 5.0,
        noon + hour_angle(-17.0, lat, decl),
    ];
    std::array::from_fn(|i| {
        let adj = if adjust.len() == 5 { i64::from(adjust[i]) } else { 0 };
        day * DAY + (min[i].round_ties_even() as i64 + adj) * MIN
    })
}

pub fn state(city: &City, now: i64, adjust: &[i32]) -> Option<PrayerInfo> {
    // the five prayers of one civil day all fall inside the same UTC date in Morocco, so work per UTC date
    let date = dates::day_of(now);
    let mut evs: Vec<(i64, usize)> =
        (-1..=1).flat_map(|d| day(city, date + d, adjust).into_iter().enumerate().map(|(i, t)| (t, i)).collect::<Vec<_>>()).collect();
    evs.sort_by_key(|e| e.0);

    let last = evs.iter().rev().find(|e| e.0 <= now);
    let next = evs.iter().find(|e| e.0 > now)?;
    let (pick, kind, remaining, since) = match last {
        Some(l) if now - l.0 < NOW => (l, Kind::Now, 0, now - l.0),
        _ => {
            let left = next.0 - now;
            (next, if left <= SOON { Kind::Soon } else { Kind::Normal }, left, 0)
        }
    };
    let local = pick.0 + offset(pick.0);
    let today = day(city, date, adjust);
    let parts: Vec<String> = (0..5).map(|i| format!("{} {}", NAMES[i], dates::hhmm(today[i] + offset(today[i])))).collect();
    Some(PrayerInfo {
        name: NAMES[pick.1],
        name_ar: NAMES_AR[pick.1],
        local,
        remaining,
        since,
        kind,
        key: format!("{}-{}", dates::ymd(dates::day_of(local)), NAMES[pick.1]),
        day_line: parts.join(" · "),
    })
}

/// The next sunrise or sunset on the Moroccan clock, e.g. "Sunset 18:20".
pub fn next_sun(city: &City, now: i64) -> String {
    for d in 0..=1 {
        let date = dates::day_of(now) + d;
        let (eq, decl) = sun_position(date);
        let h = hour_angle(-0.833, city.lat * PI / 180.0, decl);
        let noon = 720.0 - 4.0 * city.lon - eq;
        for (name, min) in [("Sunrise ", noon - h), ("Sunset ", noon + h)] {
            let t = date * DAY + min.round_ties_even() as i64 * MIN;
            if t > now {
                return format!("{name}{}", dates::hhmm(t + offset(t)));
            }
        }
    }
    "–".into()
}

/// "2h 05m", "34m"; rounds up so the last minute shows "1m".
pub fn format_remaining(ms: i64) -> String {
    let m = (ms.max(0) + MIN - 1) / MIN;
    if m >= 60 {
        format!("{}h {:02}m", m / 60, m % 60)
    } else {
        format!("{m}m")
    }
}

/// Moroccan clock offset at a real (UTC) instant. UTC+0 if Windows has no Morocco zone.
pub fn offset(utc: i64) -> i64 {
    // the same twenty instants are asked for every second: remember them, by the minute
    static KNOWN: Mutex<BTreeMap<i64, i64>> = Mutex::new(BTreeMap::new());
    let minute = utc.div_euclid(MIN);
    let Ok(mut known) = KNOWN.lock() else { return 0 };
    if known.len() > 100 {
        known.clear();
    }
    *known.entry(minute).or_insert_with(|| crate::win::zone_offset("Morocco Standard Time", utc))
}
