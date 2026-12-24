//! The little calendar arithmetic the app needs. Instants are milliseconds since 1970-01-01 (UTC, or local where noted).

pub const MIN: i64 = 60_000;
pub const HOUR: i64 = 60 * MIN;
pub const DAY: i64 = 24 * HOUR;

/// Days since 1970-01-01 of a Gregorian date.
pub fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

/// (year, month, day) of a day number.
pub fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

pub fn day_of(ms: i64) -> i64 {
    ms.div_euclid(DAY)
}

/// "14:52"
pub fn hhmm(ms: i64) -> String {
    let t = ms.rem_euclid(DAY);
    format!("{:02}:{:02}", t / HOUR, t % HOUR / MIN)
}

/// "14:52:09"
pub fn hhmmss(ms: i64) -> String {
    let t = ms.rem_euclid(DAY);
    format!("{:02}:{:02}:{:02}", t / HOUR, t % HOUR / MIN, t % MIN / 1000)
}

/// "2026-12-24"
pub fn ymd(day: i64) -> String {
    let (y, m, d) = civil(day);
    format!("{y:04}-{m:02}-{d:02}")
}

/// "Thu 24 Dec"
pub fn short(ms: i64) -> String {
    const D: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let day = day_of(ms);
    let (_, m, d) = civil(day);
    format!("{} {} {}", D[day.rem_euclid(7) as usize], d, M[m as usize - 1])
}

fn num(b: &[u8]) -> Option<i64> {
    if b.is_empty() || !b.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(b.iter().fold(0, |a, c| a * 10 + i64::from(c - b'0')))
}

/// Strictly "yyyy-MM-dd": the day number.
pub fn parse_day(s: &[u8]) -> Option<i64> {
    if s.len() != 10 || s[4] != b'-' || s[7] != b'-' {
        return None;
    }
    let (y, m, d) = (num(&s[..4])?, num(&s[5..7])?, num(&s[8..])?);
    let day = days(y, m, d);
    (y >= 1 && (1..=12).contains(&m) && civil(day) == (y, m, d)).then_some(day)
}

/// Strictly "HH:mm": milliseconds since midnight.
fn parse_hhmm(s: &[u8]) -> Option<i64> {
    if s.len() != 5 || s[2] != b':' {
        return None;
    }
    let (h, m) = (num(&s[..2])?, num(&s[3..])?);
    (h < 24 && m < 60).then_some(h * HOUR + m * MIN)
}

/// "yyyy-MM-dd" or "yyyy-MM-dd HH:mm" (a countdown date, local time).
pub fn parse_local(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    match b.len() {
        10 => Some(parse_day(b)? * DAY),
        16 if b[10] == b' ' => Some(parse_day(&b[..10])? * DAY + parse_hhmm(&b[11..])?),
        _ => None,
    }
}

/// An ISO time such as "2026-12-20T00:53:37.123Z" or "...+01:00". Returns (milliseconds, true when it is UTC / false when
/// the text names no zone and therefore means local time).
pub fn parse_iso(s: &str) -> Option<(i64, bool)> {
    let b = s.trim().as_bytes();
    if b.len() < 16 || (b[10] != b'T' && b[10] != b' ' && b[10] != b't') {
        return None;
    }
    let mut ms = parse_day(&b[..10])? * DAY + parse_hhmm(&b[11..16])?;
    let mut i = 16;
    if b.get(i) == Some(&b':') {
        let sec = num(b.get(i + 1..i + 3)?)?;
        if sec > 59 {
            return None;
        }
        ms += sec * 1000;
        i += 3;
        if b.get(i) == Some(&b'.') {
            let start = i + 1;
            i = start;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i == start {
                return None;
            }
            let mut frac = b[start..i.min(start + 3)].to_vec();
            frac.resize(3, b'0');
            ms += num(&frac)?;
        }
    }
    match &b[i..] {
        [] => Some((ms, false)),
        [b'Z' | b'z'] => Some((ms, true)),
        [sign @ (b'+' | b'-'), rest @ ..] => {
            let off = match rest.len() {
                5 => parse_hhmm(rest)?,
                4 => num(&rest[..2])? * HOUR + num(&rest[2..])? * MIN,
                2 => num(rest)? * HOUR,
                _ => return None,
            };
            Some((if *sign == b'+' { ms - off } else { ms + off }, true))
        }
        _ => None,
    }
}
