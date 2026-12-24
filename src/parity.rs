//! Tests that compare this version with values written by the C# version (`testdata`, or the folder in PERFBAR_VECTORS for a
//! bigger set), and helpers that draw live pictures for comparing by eye.

use crate::metrics::http::Url;
use crate::metrics::{extra, prayer, tokens, trades};
use crate::{cities, dates, fmt};
use std::path::PathBuf;

fn vectors(name: &str) -> Vec<String> {
    let dir = std::env::var_os("PERFBAR_VECTORS").map_or(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/testdata")), PathBuf::from);
    std::fs::read_to_string(dir.join(name)).unwrap().lines().map(Into::into).collect()
}

#[test]
fn all_checks_pass() {
    assert_eq!(crate::checks::run(), Vec::<String>::new());
}

#[test]
fn numbers_read_like_dotnet() {
    for l in vectors("fmt.txt") {
        let p: Vec<&str> = l.split('|').collect();
        let v = f64::from_bits(u64::from_str_radix(p[0], 16).unwrap());
        let mine = [
            fmt::fixed(v, 1),
            fmt::custom(v, 0),
            fmt::custom(v, 1),
            fmt::custom(v, 2),
            fmt::custom(v, 3),
            fmt::n0f(v),
            (v.round_ties_even() as i64).to_string(),
        ];
        assert_eq!(mine.to_vec(), p[1..], "{v}");
    }
}

#[test]
fn hijri_dates() {
    for l in vectors("hijri_v.txt") {
        let p: Vec<&str> = l.split('|').collect();
        let now = dates::parse_local(&format!("{}:00", p[0])).unwrap();
        assert_eq!(extra::hijri_text(now).unwrap(), p[1], "{l}");
        assert_eq!(extra::ramadan_text(now).unwrap(), p[2], "{l}");
    }
}

/// The Moroccan clock, from Windows' own data; the vectors are only right for the data of the day they were written, so a
/// difference here can also mean that Windows learned new rules.
#[test]
fn moroccan_clock() {
    for l in vectors("tz.txt") {
        let (t, off) = l.split_once('|').unwrap();
        let t = dates::parse_local(t).unwrap();
        assert_eq!(prayer::offset(t) / dates::MIN, off.parse::<i64>().unwrap(), "{l}");
    }
}

#[test]
fn prayer_times() {
    for l in vectors("prayer.txt") {
        let p: Vec<&str> = l.split('|').collect();
        let now = dates::parse_iso(&format!("{}Z", p[0].replace(' ', "T"))).unwrap().0;
        let adjust: Vec<i32> = if p[2] == "-" { vec![] } else { p[2].split(',').map(|v| v.parse().unwrap()).collect() };
        let city = cities::find(p[1]).unwrap();
        let s = prayer::state(city, now, &adjust).unwrap();
        let mine = [
            s.name.to_string(),
            s.name_ar.to_string(),
            format!("{} {}", dates::ymd(dates::day_of(s.local)), dates::hhmm(s.local)),
            format!("{:?}", s.kind),
            (s.remaining / 1000).to_string(),
            (s.since / 1000).to_string(),
            s.key,
            s.day_line,
            prayer::format_remaining(s.remaining),
            prayer::next_sun(city, now),
        ];
        assert_eq!(mine.to_vec(), p[3..], "{l}");
    }
}

#[test]
fn local_links() {
    for l in vectors("local.txt") {
        let p: Vec<&str> = l.split('|').collect();
        let u = Url::parse(p[0]);
        assert_eq!(u.as_ref().is_some_and(Url::is_local), p[1] == "1", "{l}");
        if let (Some(u), "1") = (u, p[1]) {
            let host = if u.host.contains("::ffff") { "[::ffff:127.0.0.1]".into() } else { u.host };
            assert_eq!(format!("{host} {} {}", u.port, u.path), p[2], "{l}");
        }
    }
}

#[test]
fn odds_and_ends() {
    let now = dates::parse_local("2026-12-24 12:00").unwrap();
    for l in vectors("misc.txt") {
        let (q, a) = l.rsplit_once("=>").unwrap();
        if let Some(d) = q.strip_prefix("CD ") {
            assert_eq!(extra::countdown(d, now), a, "{l}");
        } else if let Some(n) = q.strip_prefix("SZ ") {
            let n: i64 = n.parse().unwrap();
            assert_eq!(format!("{} {} {}", extra::size(n as u64), tokens::format(n), trades::short(n)), a, "{l}");
        } else {
            let (body, field) = q.rsplit_once('|').unwrap();
            assert_eq!(extra::pick(body, field).unwrap_or("–".into()), a, "{l}");
        }
    }
}

/// The user's real version 2 settings file must load unchanged, and saving it must not lose anything.
#[test]
fn settings_file_of_version_2() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/settings-v2.json")).unwrap();
    let s = crate::settings::Settings::parse(&text).unwrap();
    let old: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(serde_json::to_value(&s).unwrap(), old);
    // the names also stay in the same order
    let keys = |t: &str| t.lines().filter_map(|l| l.trim().split_once("\": ").map(|x| x.0.to_string())).collect::<Vec<_>>();
    assert_eq!(keys(&serde_json::to_string_pretty(&s).unwrap()), keys(&text));
}

#[test]
fn unusual_settings_files() {
    let parse = crate::settings::Settings::parse;
    assert!(parse("").is_none() && parse("{").is_none() && parse(r#"{"Size":null}"#).is_none());
    let s = parse("\u{feff}{\"Items\":[null,{\"Type\":\"cpu\",\"On\":false}],\"City\":null,\"Theme\":null,\"ScreenModes\":null,\"Size\":90,\"Size\":110,\"New\":1}").unwrap();
    assert_eq!((s.items.len(), s.items[0].on, s.items[0].id.as_str(), s.size, s.city.as_str()), (1, false, "cpu-0", 110, "Oujda"));
}

#[test]
fn token_lines() {
    let day = dates::days(2026, 12, 1);
    let t = |l: &str| tokens::line_tokens(l.as_bytes(), day);
    let usage = r#"{"input_tokens":1,"output_tokens":20,"cache_read_input_tokens":300,"cache_creation_input_tokens":4000,"x":{"input_tokens":9}}"#;
    let line =
        |kind: &str, time: &str| format!(r#"{{"message":{{"content":[{{"usage":1}}],"usage":{usage}}},"type":"{kind}","timestamp":"{time}"}}"#);
    assert_eq!(t(&line("assistant", "2026-12-05T10:00:00.123Z")), 4321);
    assert_eq!(t(&line("user", "2026-12-05T10:00:00.123Z")), 0);
    assert_eq!(t(&line("assistant", "2026-11-05T10:00:00.123Z")), 0, "already inside the cache");
    assert_eq!(t(r#"{"type":"assistant","timestamp":"2026-12-05T10:00:00Z","message":{"usage":{"input_tokens":"7","output_tokens":2}}}"#), 2);
    assert_eq!(t(r#"{"type":"assistant","timestamp":"2026-12-05T10:00:00Z","message":{"usage":{"input_tokens":1.5,"output_tokens":2}}}"#), 0);
    assert_eq!(t(r#"{"type":"assistant","timestamp":"2026-12-05T10:00:00Z","message":{"usage":null}}"#), 0);
    assert_eq!(t(r#"{"type":"assistant","timestamp":"2026-12-05T10:00:00Z","message":{"usage":{"output_tokens":2}}"#), 0, "cut off");
}

/// Logs that grow, end in the middle of a line, or are written again.
#[test]
fn token_files() {
    let dir = std::env::temp_dir().join(format!("perfbar-tokens-{}", std::process::id()));
    let logs = dir.join("projects/a/b");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(
        dir.join("stats-cache.json"),
        r#"{"lastComputedDate":"2020-01-01","modelUsage":{"m":{"inputTokens":1000,"outputTokens":1,"costUSD":1.5}}}"#,
    )
    .unwrap();
    let line = r#"{"type":"assistant","timestamp":"2026-12-05T10:00:00Z","message":{"usage":{"output_tokens":5}}}"#;
    let log = logs.join("x.jsonl");
    std::fs::write(&log, format!("{line}\n{line}\n{}", &line[..40])).unwrap();
    std::fs::write(logs.join("x.txt"), format!("{line}\n")).unwrap();
    let mut c = tokens::Counter::new(dir.clone());
    assert_eq!(c.refresh().unwrap(), Some(1011));
    std::fs::write(&log, format!("{line}\n{line}\n{line}\n")).unwrap();
    assert_eq!(c.refresh().unwrap(), Some(1016));
    std::fs::write(&log, format!("{line}\n")).unwrap();
    assert_eq!(c.refresh().unwrap(), Some(1006));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn autostart_entry() {
    // a key of our own: the real Run key is never touched by tests
    let key = r"Software\PerfBarTest";
    crate::settings::autostart::write(key, "PerfBar", true);
    assert!(crate::win::reg_exists(key, "PerfBar"));
    crate::settings::autostart::write(key, "PerfBar", false);
    assert!(!crate::win::reg_exists(key, "PerfBar"));
    unsafe {
        let _ = windows::Win32::System::Registry::RegDeleteKeyW(
            windows::Win32::System::Registry::HKEY_CURRENT_USER,
            windows::core::w!(r"Software\PerfBarTest"),
        );
    }
}

#[test]
fn text_box_editing() {
    use crate::panel::{Field, View};
    let mut set = crate::settings::Settings::fresh();
    let mut v = View::default();
    v.focus(&mut set, 0, Field::Name);
    let u = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    let e = v.edit.as_mut().unwrap();
    e.select_all();
    e.insert(&u("my cpu 😀"));
    e.arrow(false, false, false);
    assert_eq!(e.caret, 7, "an emoji is one step");
    e.arrow(false, true, true);
    assert_eq!(e.selected(), "cpu ");
    e.delete(true, false);
    assert_eq!(String::from_utf16_lossy(&e.text), "my 😀");
    e.undo(false);
    assert_eq!(String::from_utf16_lossy(&e.text), "my cpu 😀");
    e.undo(true);
    v.commit(&mut set);
    assert!(std::mem::take(&mut v.unsaved));
    assert_eq!(set.items[0].label.as_deref(), Some("my 😀"));
    v.focus(&mut set, 0, Field::Name);
    let e = v.edit.as_mut().unwrap();
    e.select_all();
    e.insert(&u("CPU"));
    v.commit(&mut set);
    assert_eq!(set.items[0].label, None, "the usual name is not stored");
}

/// Answers every request on a port of its own with fixed text; `silent` = takes the connection but never answers.
fn server(address: &str, answer: &'static str, silent: bool) -> u16 {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind(address).unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let mut s = s.unwrap();
            let _ = s.read(&mut [0; 4096]);
            if silent {
                std::thread::sleep(std::time::Duration::from_secs(20));
            }
            let _ = s.write_all(answer.as_bytes());
        }
    });
    port
}

#[test]
fn web_requests() {
    use crate::metrics::http;
    use std::time::{Duration, Instant};
    let url = |p: u16| Url::parse(&format!("http://127.0.0.1:{p}/a b?x=1")).unwrap();
    let ok = "HTTP/1.1 200 OK\r\nContent-Length: 15\r\nConnection: close\r\n\r\n{\"a\":{\"b\":4.5}}";
    let p = server("127.0.0.1:0", ok, false);
    assert_eq!(http::text(&url(p)).and_then(|t| extra::pick(&t, "a.b")).as_deref(), Some("4.5"));
    let p = server("[::1]:0", ok, false);
    assert!(http::text(&Url::parse(&format!("http://[::1]:{p}/")).unwrap()).is_some(), "IPv6");
    let p = server("127.0.0.1:0", "HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\nConnection: close\r\n\r\nno", false);
    assert_eq!(http::get(&url(p), Duration::from_secs(3)), Some((404, "no".into())));
    assert_eq!(http::text(&url(p)), None);
    let p = server("127.0.0.1:0", "", true);
    let t = Instant::now();
    assert_eq!(http::get(&url(p), Duration::from_secs(1)), None);
    assert!(t.elapsed() < Duration::from_secs(4), "gives up in time: {:?}", t.elapsed());
}

/// Draws what the real windows show, for comparing with pictures of the C# version:
/// `PERFBAR_PICTURES=folder cargo test pictures -- --ignored`
#[test]
#[ignore]
fn pictures() {
    use crate::gfx::Surface;
    use crate::panel::{Act, Live, View, HEIGHT, TABS, WIDTH};
    use crate::settings::{ItemConfig, Settings};
    use crate::win::Monitor;
    let dir = PathBuf::from(std::env::var_os("PERFBAR_PICTURES").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let save = |s: &mut Surface, name: &str| crate::shots::save(s, 96.0, &dir.join(format!("{name}.png"))).unwrap();
    let snap = crate::shots::sample();
    let gpus = crate::shots::gpus();
    let live = Live { last: Some(&snap), gpus: Some(&gpus) };

    // the settings window
    let mut set = Settings::fresh();
    set.start_with_windows = true;
    for (id, label, value, extra) in [
        ("clock", None, None, None),
        ("countdown", None, Some("2027-02-08"), None),
        ("text", Some("Note"), Some("Hello"), None),
        ("custom", None, Some("http://127.0.0.1:8000/a/very/long/link/that/does/not/fit/in/the/box/at/all/and/more/of/it"), Some("data.total")),
    ] {
        let s = |v: Option<&str>| v.map(String::from);
        set.items.push(ItemConfig { label: s(label), value: s(value), extra: s(extra), ..ItemConfig::new(id, id) });
    }
    let shadow = crate::settings_win::shadow(1.0);
    let window = |name: String, tab: usize, open: Option<&str>, scroll: f64| {
        let mut monitors = crate::win::monitors();
        monitors.sort_by_key(|m| m.x);
        let mut v = View { tab, open: open.map(Into::into), scroll, monitors, ..Default::default() };
        let tree = crate::gfx::with(|g| v.build(g, &set, live, Some(1.0))).unwrap();
        let mut s = Surface::new(WIDTH as i32, HEIGHT as i32).unwrap();
        s.draw(1.0, |g| crate::settings_win::paint(g, &tree, &shadow, Some(1.0), Act::None));
        save(&mut s, &name);
    };
    for tab in 0..TABS.len() {
        window(format!("live-tab{tab}"), tab, None, 0.0);
        window(format!("live-tab{tab}b"), tab, None, 1e9);
    }
    for id in ["cpu", "prayer", "clock", "countdown", "text", "custom"] {
        window(format!("live-open-{id}"), 0, Some(id), if id == "cpu" || id == "prayer" { 0.0 } else { 1e9 });
    }

    // bars
    let mut places = String::new();
    let mut bar = |name: &str, w: i32, kind: Option<prayer::Kind>, change: &dyn Fn(&mut Settings)| {
        let mut set = Settings::fresh();
        (set.acrylic, set.opacity_pct) = (false, 90);
        change(&mut set);
        let mut snap = snap.clone();
        if let (Some(k), Some(p)) = (kind, &mut snap.prayer) {
            (p.kind, p.remaining) = (k, 7 * dates::MIN);
        }
        let mon = Monitor { w, h: 1440, work_bottom: 1400, dpi: 96, device: "X".into(), primary: true, ..Default::default() };
        let d = crate::gfx::with(|g| crate::bar::live(g, &mon, &set, &snap)).unwrap();
        let mut s = Surface::new(d.w, d.h).unwrap();
        s.draw(1.0, |g| crate::bar::paint(g, &d, 1.0));
        save(&mut s, name);
        places += &format!("{name} {} {} {} {}\n", d.x, d.y, d.w, d.h);
    };
    use prayer::Kind::{Now, Soon};
    bar("bar-plain", 2560, None, &|_| {});
    bar("bar-130", 2560, None, &|s| s.size = 130);
    bar("bar-85", 2560, None, &|s| (s.size, s.position) = (85, "Bottom".into()));
    bar("bar-r40", 2560, None, &|s| (s.roundness, s.spacing, s.position, s.theme) = (40, 18, "TopRight".into(), "Light".into()));
    bar("bar-dots", 2560, None, &|s| (s.dots_labels, s.position) = ("Dots".into(), "TopLeft".into()));
    bar("bar-labels", 2560, None, &|s| s.dots_labels = "Labels".into());
    bar("bar-disks", 2560, None, &|s| s.items.iter_mut().for_each(|i| i.on = true));
    bar("bar-1000", 1000, None, &|_| {});
    bar("bar-800", 800, None, &|_| {});
    bar("bar-500", 500, None, &|_| {});
    bar("bar-acrylic", 2560, None, &|s| s.acrylic = true);
    bar("bar-Soon-Dark", 2560, Some(Soon), &|_| {});
    bar("bar-Soon-Light", 2560, Some(Soon), &|s| s.theme = "Light".into());
    bar("bar-Now-Dark", 2560, Some(Now), &|_| {});
    bar("bar-Now-Light", 2560, Some(Now), &|s| s.theme = "Light".into());
    std::fs::write(dir.join("bars.txt"), places).unwrap();

    // the tray menu and icon
    set.start_with_windows = true;
    let menu = || crate::tray::menu(&set);
    save(&mut crate::menu::picture(menu(), None).unwrap(), "menu");
    save(&mut crate::menu::picture(menu(), Some(0)).unwrap(), "menu-hover");
    for (i, name) in [(2, "menu-screens"), (3, "menu-theme")] {
        let crate::menu::ItemKind::Sub(items) = menu().remove(i).kind else { panic!() };
        save(&mut crate::menu::picture(items, None).unwrap(), name);
    }
    save(&mut crate::tray::picture().unwrap(), "icon");
}

/// The token total of a copied log folder (PERFBAR_CLAUDE), to compare with the C# version.
#[test]
#[ignore]
fn token_total() {
    let start = std::time::Instant::now();
    let mut c = tokens::Counter::new(PathBuf::from(std::env::var_os("PERFBAR_CLAUDE").unwrap()));
    println!("TOTAL {} in {:?}", c.refresh().unwrap().unwrap(), start.elapsed());
}
