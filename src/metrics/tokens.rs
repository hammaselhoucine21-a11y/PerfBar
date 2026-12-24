//! All-time token total exactly like Claude Code's /status > Stats ("Total tokens"). Claude Code adds up input + output +
//! cache read + cache write over EVERY assistant line in its session logs (sub-agent lines included, no de-duplication).
//!   total = sum of modelUsage in ~/.claude/stats-cache.json (days up to lastComputedDate)
//!         + the same sum over the logs of the days after that date, read incrementally.

use crate::dates;
use crate::fmt::fixed;
use crate::win;
use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, Visitor};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};

#[derive(Default, Clone, Copy)]
struct FileState {
    offset: u64,
    tokens: i64,
}

/// "12.4B"
pub fn format(t: i64) -> String {
    let d = t as f64;
    match t {
        1_000_000_000.. => fixed(d / 1e9, 1) + "B",
        1_000_000.. => fixed(d / 1e6, 1) + "M",
        1000.. => fixed(d / 1e3, 1) + "K",
        _ => t.to_string(),
    }
}

pub struct TokenSource(Arc<AtomicI64>);

impl TokenSource {
    /// Counts on its own quiet background thread, every 15 seconds.
    pub fn start() -> Self {
        let total = Arc::new(AtomicI64::new(-1));
        let out = total.clone();
        let _ = std::thread::Builder::new().name("tokens".into()).stack_size(512 << 10).spawn(move || {
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
            }
            let Some(home) = std::env::var_os("USERPROFILE") else { return };
            let mut c = Counter::new(PathBuf::from(home).join(".claude"));
            loop {
                if let Ok(Some(t)) = c.refresh() {
                    out.store(t, Ordering::Relaxed);
                }
                std::thread::sleep(Duration::from_secs(15));
            }
        });
        TokenSource(total)
    }

    /// None until the first count is ready.
    pub fn total(&self) -> Option<i64> {
        Some(self.0.load(Ordering::Relaxed)).filter(|t| *t >= 0)
    }
}

pub struct Counter {
    dir: PathBuf,
    files: HashMap<PathBuf, FileState>,
    cache_total: i64,
    /// last day inside the cache total
    cache_day: Option<i64>,
    cache_stamp: Option<SystemTime>,
    passes: u32,
}

/// The date in a folder listing is free, but it can be behind while a program keeps the file open; so every now and then
/// (10 minutes) every file is asked itself.
const EXACT_EVERY: u32 = 40;

impl Counter {
    pub fn new(dir: PathBuf) -> Self {
        Counter { dir, files: HashMap::new(), cache_total: 0, cache_day: None, cache_stamp: None, passes: 0 }
    }

    /// The new total; None while there is no stats cache.
    pub fn refresh(&mut self) -> io::Result<Option<i64>> {
        self.read_cache()?;
        let Some(cache_day) = self.cache_day else { return Ok(None) };
        let mut live = 0;
        let mut dirs = vec![self.dir.join("projects")];
        if !dirs[0].is_dir() {
            dirs.clear();
        }
        let mut chunk = Vec::new(); // only while there is something to read
        let exact = self.passes.is_multiple_of(EXACT_EVERY);
        self.passes = self.passes.wrapping_add(1);
        while let Some(dir) = dirs.pop() {
            for e in std::fs::read_dir(dir)? {
                let e = e?;
                let kind = e.file_type()?;
                let path = e.path();
                if kind.is_dir() || (kind.is_symlink() && path.is_dir()) {
                    dirs.push(path);
                    continue;
                }
                if !path.extension().is_some_and(|x| x.eq_ignore_ascii_case("jsonl")) {
                    continue;
                }
                let old = |m: std::fs::Metadata| m.modified().is_ok_and(|t| local_day(t) <= cache_day);
                if !exact && !self.files.contains_key(&path) && e.metadata().is_ok_and(old) {
                    continue;
                }
                let Ok(changed) = std::fs::metadata(&path).and_then(|m| m.modified()) else { continue };
                if local_day(changed) <= cache_day {
                    continue; // nothing newer than the cache in this file
                }
                let mut st = self.files.get(&path).copied().unwrap_or_default();
                let _ = scan(&path, &mut st, cache_day, &mut chunk);
                live += st.tokens;
                self.files.insert(path, st);
            }
        }
        Ok(Some(self.cache_total + live))
    }

    fn read_cache(&mut self) -> io::Result<()> {
        let p = self.dir.join("stats-cache.json");
        let Ok(stamp) = std::fs::metadata(&p).and_then(|m| m.modified()) else { return Ok(()) };
        if Some(stamp) == self.cache_stamp {
            return Ok(());
        }
        let root: serde_json::Value = serde_json::from_slice(&std::fs::read(&p)?)?;
        let Some(day) = root["lastComputedDate"].as_str().and_then(|s| dates::parse_day(s.as_bytes())) else { return Ok(()) };
        let mut sum = 0;
        for m in root["modelUsage"].as_object().into_iter().flat_map(|o| o.values()) {
            for k in ["inputTokens", "outputTokens", "cacheReadInputTokens", "cacheCreationInputTokens"] {
                if m[k].is_number() {
                    sum += m[k].as_i64().ok_or(io::ErrorKind::InvalidData)?;
                }
            }
        }
        if self.cache_day != Some(day) {
            self.files.clear(); // the cache moved on: read the newer logs from scratch
        }
        (self.cache_day, self.cache_total, self.cache_stamp) = (Some(day), sum, Some(stamp));
        Ok(())
    }
}

fn local_day(t: SystemTime) -> i64 {
    let ms = match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i64,
        Err(e) => -(e.duration().as_millis() as i64),
    };
    dates::day_of(win::utc_to_local(ms))
}

/// Reads only what was appended since last time, in chunks, line by line (a session log can be hundreds of MB, so it is never
/// loaded whole). The offset only moves past complete lines.
fn scan(path: &Path, st: &mut FileState, cache_day: i64, chunk: &mut Vec<u8>) -> io::Result<()> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    if len < st.offset {
        *st = FileState::default(); // the file was written again
    }
    if len == st.offset {
        return Ok(());
    }
    f.seek(SeekFrom::Start(st.offset))?;
    chunk.resize(256 << 10, 0);
    let mut part: Vec<u8> = Vec::new(); // start of a line that goes on in the next chunk
    loop {
        let n = f.read(chunk)?;
        if n == 0 {
            return Ok(()); // an incomplete last line waits for the rest
        }
        let mut data = &chunk[..n];
        while let Some(i) = memchr::memchr(b'\n', data) {
            let line = if part.is_empty() {
                &data[..i]
            } else {
                part.extend_from_slice(&data[..i]);
                &part[..]
            };
            st.offset += line.len() as u64 + 1;
            if line.len() >= 20 && memchr::memmem::find(line, b"\"usage\"").is_some() {
                st.tokens += line_tokens(line, cache_day);
            }
            part.clear();
            data = &data[i + 1..];
        }
        part.extend_from_slice(data);
    }
}

/// Tokens of one log line; 0 when it is not a finished assistant message after the cache day.
pub fn line_tokens(line: &[u8], cache_day: i64) -> i64 {
    let Ok(l) = serde_json::from_slice::<Line>(line) else { return 0 };
    let (Str(Some(kind)), Some(Some(usage)), Str(Some(ts))) = (l.kind, l.usage.0, l.timestamp) else { return 0 };
    if kind != "assistant" {
        return 0;
    }
    let Some((ms, utc)) = dates::parse_iso(&ts) else { return 0 };
    let local = if utc { win::utc_to_local(ms) } else { ms };
    if dates::day_of(local) <= cache_day {
        return 0; // already inside the cache total
    }
    usage
}

// Reads just the wanted fields of a line without building the rest in memory. When a name is written twice the last one counts.

/// A text, or None for any other kind of value.
#[derive(Default)]
struct Str(Option<String>);
/// message.usage added up: outer None = no usage object, inner None = a count that is not a whole number.
#[derive(Default)]
struct Usage(Option<Option<i64>>);

#[derive(Default)]
struct Line {
    kind: Str,
    usage: Usage,
    timestamp: Str,
}

macro_rules! object_visitor {
    ($t:ty, |$map:ident| $body:expr) => {
        impl<'de> Deserialize<'de> for $t {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                struct V;
                impl<'de> Visitor<'de> for V {
                    type Value = $t;
                    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                        f.write_str("an object")
                    }
                    fn visit_map<A: MapAccess<'de>>(self, mut $map: A) -> Result<Self::Value, A::Error> {
                        $body
                    }
                }
                d.deserialize_map(V)
            }
        }
    };
}

impl<'de> Deserialize<'de> for Str {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Str(Option::<String>::deserialize(d)?))
    }
}

object_visitor!(Line, |map| {
    let mut l = Line::default();
    while let Some(k) = map.next_key::<std::borrow::Cow<str>>()? {
        match k.as_ref() {
            "type" => l.kind = map.next_value()?,
            "timestamp" => l.timestamp = map.next_value()?,
            "message" => l.usage = map.next_value()?,
            _ => {
                map.next_value::<IgnoredAny>()?;
            }
        }
    }
    Ok(l)
});

object_visitor!(Usage, |map| {
    let mut u = Usage::default();
    while let Some(k) = map.next_key::<std::borrow::Cow<str>>()? {
        if k == "usage" {
            u = Usage(Some(map.next_value::<Counts>()?.sum()));
        } else {
            map.next_value::<IgnoredAny>()?;
        }
    }
    Ok(u)
});

/// input, output, cache read, cache write
#[derive(Default)]
struct Counts([Option<serde_json::Number>; 4]);

impl Counts {
    fn sum(self) -> Option<i64> {
        self.0.into_iter().flatten().try_fold(0i64, |a, n| a.checked_add(n.as_i64()?))
    }
}

object_visitor!(Counts, |map| {
    let mut c = Counts::default();
    while let Some(k) = map.next_key::<std::borrow::Cow<str>>()? {
        let i = match k.as_ref() {
            "input_tokens" => 0,
            "output_tokens" => 1,
            "cache_read_input_tokens" => 2,
            "cache_creation_input_tokens" => 3,
            _ => {
                map.next_value::<IgnoredAny>()?;
                continue;
            }
        };
        c.0[i] = match map.next_value::<serde_json::Value>()? {
            serde_json::Value::Number(n) => Some(n),
            _ => None, // a missing or odd count is 0
        };
    }
    Ok(c)
});
