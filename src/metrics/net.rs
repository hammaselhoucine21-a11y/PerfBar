//! Network speeds and NET %. Only real, connected adapters are counted (no loopback, tunnels, VM or VPN adapters), otherwise
//! the same traffic would be added twice. NET % = max(down, up) / link speed of the busiest adapter, as in Task Manager.

use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{AF_INET, AF_UNSPEC, SOCKADDR_IN};

const BAD_WORDS: [&str; 18] = [
    "virtual",
    "vethernet",
    "hyper-v",
    "vmware",
    "virtualbox",
    "loopback",
    "isatap",
    "teredo",
    "pseudo",
    "bluetooth",
    "npcap",
    "wfp",
    "tap-",
    "wireguard",
    "tunnel",
    "miniport",
    "vpn",
    "wan ",
];

/// Ethernet, Wi-Fi and mobile broadband interface types.
const REAL_TYPES: [u32; 8] = [6, 117, 62, 69, 26, 71, 243, 244];

/// Calls `f` for every network adapter until it returns something.
fn adapters<T>(mut f: impl FnMut(&IP_ADAPTER_ADDRESSES_LH) -> Option<T>) -> Option<T> {
    let mut size = 16 << 10;
    for _ in 0..4 {
        let mut buf = vec![0u64; size as usize / 8 + 1];
        let first: *mut IP_ADAPTER_ADDRESSES_LH = buf.as_mut_ptr().cast();
        let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        match unsafe { GetAdaptersAddresses(AF_UNSPEC.0.into(), flags, None, Some(first), &mut size) } {
            0 => {
                let mut p = first.cast_const();
                while let Some(a) = unsafe { p.as_ref() } {
                    if let Some(r) = f(a) {
                        return Some(r);
                    }
                    p = a.Next;
                }
                return None;
            }
            111 => size += 4096, // more room needed
            _ => return None,
        }
    }
    None
}

/// This PC's address at home: the first IPv4 address of an adapter that has a gateway.
pub fn local_ip() -> Option<String> {
    adapters(|a| {
        if a.OperStatus != IfOperStatusUp || a.IfType == IF_TYPE_SOFTWARE_LOOPBACK || a.FirstGatewayAddress.is_null() {
            return None;
        }
        let mut u = a.FirstUnicastAddress.cast_const();
        while let Some(x) = unsafe { u.as_ref() } {
            let sa = x.Address.lpSockaddr;
            if !sa.is_null() && unsafe { (*sa).sa_family } == AF_INET {
                let b = unsafe { (*sa.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr }.to_ne_bytes();
                return Some(format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]));
            }
            u = x.Next;
        }
        None
    })
}

struct Nic {
    index: u32,
    speed: f64,
    rx: u64,
    tx: u64,
    primed: bool,
}

pub struct NetSource {
    nics: HashMap<u64, Nic>,
    last: Instant,
    next_list: Instant,
    pub down_bps: f64,
    pub up_bps: f64,
    pub pct: f64,
}

impl NetSource {
    pub fn new() -> Self {
        let now = Instant::now();
        NetSource { nics: HashMap::new(), last: now, next_list: now, down_bps: 0.0, up_bps: 0.0, pct: 0.0 }
    }

    fn refresh(&mut self) {
        let mut live = Vec::new();
        adapters(|a| {
            let speed = a.ReceiveLinkSpeed;
            if a.OperStatus == IfOperStatusUp && REAL_TYPES.contains(&a.IfType) && speed > 0 && speed != u64::MAX {
                let text = unsafe { format!("{} {}", a.Description.to_string().unwrap_or_default(), a.FriendlyName.to_string().unwrap_or_default()) }
                    .to_lowercase();
                if !BAD_WORDS.iter().any(|w| text.contains(w)) {
                    live.push((unsafe { a.Luid.Value }, unsafe { a.Anonymous1.Anonymous.IfIndex }, speed as f64));
                }
            }
            None::<()>
        });
        self.nics.retain(|id, _| live.iter().any(|l| l.0 == *id));
        for (id, index, speed) in live {
            let nic = self.nics.entry(id).or_insert(Nic { index, speed, rx: 0, tx: 0, primed: false });
            (nic.index, nic.speed) = (index, speed);
        }
    }

    pub fn read(&mut self) {
        let now = Instant::now();
        if now >= self.next_list {
            self.refresh();
            self.next_list = now + Duration::from_secs(5);
        }
        let dt = (now - self.last).as_secs_f64();
        self.last = now;
        let (mut down, mut up, mut pct) = (0.0, 0.0, 0.0f64);
        for nic in self.nics.values_mut() {
            let mut row = MIB_IF_ROW2 { InterfaceIndex: nic.index, ..Default::default() };
            if unsafe { GetIfEntry2(&mut row) }.is_err() {
                continue;
            }
            let (rx, tx) = (row.InOctets, row.OutOctets);
            if nic.primed && dt > 0.05 {
                let d = rx.saturating_sub(nic.rx) as f64 / dt;
                let u = tx.saturating_sub(nic.tx) as f64 / dt;
                down += d;
                up += u;
                pct = pct.max(d.max(u) * 8.0 / nic.speed * 100.0);
            }
            (nic.rx, nic.tx, nic.primed) = (rx, tx, true);
        }
        (self.down_bps, self.up_bps, self.pct) = (down, up, pct.clamp(0.0, 100.0));
    }
}
