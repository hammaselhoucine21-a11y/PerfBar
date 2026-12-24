//! One plain HTTP GET (Windows' own WinHTTP) and the link rules for the "Custom number" item.

use std::ffi::c_void;
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Networking::WinHttp::*;

use crate::win::wide;

#[derive(Debug, Clone, PartialEq)]
pub struct Url {
    pub https: bool,
    /// lower case; a numeric address is always written as a.b.c.d
    pub host: String,
    pub port: u16,
    /// path and query
    pub path: String,
    /// "localhost" was written exactly like that
    local_name: bool,
}

impl Url {
    /// An absolute http or https link; None for anything else.
    pub fn parse(text: &str) -> Option<Url> {
        let text = text.trim();
        let colon = text.find("://")?;
        let https = match text[..colon].to_ascii_lowercase().as_str() {
            "http" => false,
            "https" => true,
            _ => return None,
        };
        let rest = &text[colon + 3..];
        let (auth, tail) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
        if auth.contains(['\\', ' ', '%']) {
            return None;
        }
        let auth = auth.rsplit('@').next()?;
        let (raw, port) = if auth.starts_with('[') {
            let end = auth.find(']')? + 1;
            (&auth[..end], auth[end..].strip_prefix(':').or(auth[end..].is_empty().then_some(""))?)
        } else {
            auth.split_once(':').unwrap_or((auth, ""))
        };
        let port = match port {
            "" => 80 + if https { 363 } else { 0 },
            p if p.bytes().all(|b| b.is_ascii_digit()) => p.parse().ok()?,
            _ => return None,
        };
        let mut host = raw.to_ascii_lowercase();
        if host.starts_with('[') {
            host = format!("[{}]", host.trim_matches(['[', ']']).parse::<std::net::Ipv6Addr>().ok()?);
        } else {
            let ok = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_');
            if host.is_empty() || !host.bytes().all(ok) || host.starts_with('.') || host.contains("..") {
                return None;
            }
            if let Some(ip) = ipv4(&host) {
                host = ip.to_string();
            }
        }
        let local_name = raw == "localhost" || raw == "loopback";
        if raw == "loopback" {
            host = "localhost".into();
        }
        let tail = tail.split('#').next().unwrap_or("");
        let mut path = String::from(if tail.starts_with('/') { "" } else { "/" });
        for b in tail.bytes() {
            match b {
                b'\\' => path.push('/'),
                0..=0x20 | b'"' | b'<' | b'>' | b'`' | b'^' | b'{' | b'|' | b'}' | 0x7f.. => path.push_str(&format!("%{b:02X}")),
                _ => path.push(b as char),
            }
        }
        Some(Url { https, host, port, path, local_name })
    }

    /// True for this PC and the home network only.
    pub fn is_local(&self) -> bool {
        if let Some(v6) = self.host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).and_then(|h| h.parse::<std::net::Ipv6Addr>().ok()) {
            return v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback());
        }
        if let Ok(ip) = self.host.parse::<Ipv4Addr>() {
            return ip.is_loopback() || ip.is_private();
        }
        self.local_name || self.host.ends_with(".local")
    }
}

/// Every way of writing an IPv4 address that Windows accepts ("10.1", "0x7f.1", "2130706433").
fn ipv4(h: &str) -> Option<Ipv4Addr> {
    let parts: Vec<u64> = h
        .split('.')
        .map(|p| match p {
            "" => None,
            _ if p.starts_with("0x") => u64::from_str_radix(&p[2..], 16).ok(),
            _ if p.len() > 1 && p.starts_with('0') => u64::from_str_radix(p, 8).ok(),
            _ => p.bytes().all(|b| b.is_ascii_digit()).then(|| p.parse().ok()).flatten(),
        })
        .collect::<Option<_>>()?;
    let (last, first) = parts.split_last()?;
    if parts.len() > 4 || first.iter().any(|p| *p > 255) || *last >= 1u64 << (8 * (4 - first.len())) {
        return None;
    }
    let head = first.iter().enumerate().fold(0, |a, (i, p)| a | p << (24 - 8 * i));
    Some(Ipv4Addr::from((head | last) as u32))
}

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}
impl Handle {
    fn new(h: *mut c_void) -> Option<Handle> {
        (!h.is_null()).then_some(Handle(h))
    }
}

/// (status code, body). None = no connection, or it took longer than `timeout`.
pub fn get(url: &Url, timeout: Duration) -> Option<(u32, String)> {
    const MAX_BODY: usize = 8 << 20;
    let end = Instant::now() + timeout;
    let ms = timeout.as_millis() as i32;
    let (host, path) = (wide(&url.host), wide(&url.path));
    unsafe {
        let session = Handle::new(WinHttpOpen(w!("PerfBar/2.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(session.0, ms, ms, ms, ms).ok()?;
        let conn = Handle::new(WinHttpConnect(session.0, PCWSTR(host.as_ptr()), url.port, 0))?;
        let flags = if url.https { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let req = Handle::new(WinHttpOpenRequest(conn.0, w!("GET"), PCWSTR(path.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags))?;
        WinHttpSendRequest(req.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut()).ok()?;
        let (mut status, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut len,
            std::ptr::null_mut(),
        )
        .ok()?;
        let mut body = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let mut n = 0;
            WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n).ok()?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&buf[..n as usize]);
            if body.len() > MAX_BODY || Instant::now() > end {
                return None;
            }
        }
        let text = String::from_utf8_lossy(&body);
        Some((status, text.trim_start_matches('\u{feff}').to_string()))
    }
}

/// The body of a successful GET.
pub fn text(url: &Url) -> Option<String> {
    get(url, Duration::from_secs(8)).filter(|r| (200..300).contains(&r.0)).map(|r| r.1)
}

pub fn json(url: &str) -> Option<serde_json::Value> {
    serde_json::from_str(&text(&Url::parse(url)?)?).ok()
}
