//! The checks behind `PerfBar.exe --test` (writes PASS or FAIL to %TEMP%\perfbar_trades_test.txt); `cargo test` runs them too.

use crate::metrics::http::Url;
use crate::metrics::trades::{parse, parse_home, short, TradesInfo};
use crate::metrics::{extra, prayer, Snapshot};
use crate::panel::{Effect, Live, View, TABS};
use crate::settings::{move_item, Settings};
use crate::ui::Cursor;
use crate::{cities, dates, gfx, items};
use std::collections::HashSet;

struct Checks(Vec<String>);

impl Checks {
    fn check(&mut self, ok: bool, name: &str) {
        if !ok {
            self.0.push(name.into());
        }
    }
}

/// The names of all checks that failed.
pub fn run() -> Vec<String> {
    let mut c = Checks(Vec::new());
    trades(&mut c);
    settings(&mut c);
    click(&mut c);
    c.0
}

fn trades(c: &mut Checks) {
    // 1. full new JSON
    let t = parse(
        r#"{"grand_total_trades":1906123456,"runs":{"total":4012345},"screener":{"trades":1800000000,"indexing":false},"backtest":{"trades":140705,"exam":106774,"dev":33931},"claims":{"trades":67220},"old_lab":{"trades":5000},"paper":{"taken":64,"net_r":12.94},"demo":{"trades":12,"net_r":1.1},"total":208001,"line":"short","updated_utc":"2026-12-20T00:53:37Z"}"#,
    );
    let Ok(Some(t)) = t else { return c.check(false, "full: parsed") };
    let counts = [t.grand_total, t.runs, t.screener, t.exam, t.dev, t.claims, t.old_lab, t.paper, t.demo];
    c.check(counts == [1906123456, 4012345, 1800000000, 106774, 33931, 67220, 5000, 64, 12].map(Some), "full: counts");
    c.check(t.full() == "1.906B · 4.0M tests", "full: bar text");
    c.check(t.compact() == "1.906B", "full: compact");
    c.check(!t.full().contains("Paper") && !t.full().contains("Demo"), "full: no Paper or Demo in the bar text");
    let lines = t.lines();
    let names = ["Loose screen", "Exams", "Dev runs", "Claim checks", "Old lab", "Paper", "Demo", "Tests run", "Updated"];
    c.check(lines.iter().map(|l| l.0).eq(names) && lines[8].1 == "2026-12-20T00:53:37Z", "full: lines");
    c.check(lines[0].1 == "1,800,000,000", "full: number");

    // 2. grand_total_trades missing -> total; runs missing -> only the big number
    let ok = |json: &str| parse(json).ok().flatten().unwrap_or_default();
    let t = ok(r#"{"total":208001,"backtest":{"trades":140705},"paper":{"taken":64}}"#);
    c.check(t.full() == "208.0K" && t.compact() == "208.0K", "no grand total: uses total");
    c.check(t.runs.is_none() && t.demo.is_none() && t.lines()[6].1 == "unknown", "missing fields are unknown, not 0");

    // 3. runs only / nothing known
    c.check(ok(r#"{"runs":{"total":4000000}}"#).full() == "4.0M tests", "runs only");
    c.check(TradesInfo::default().full() == "–" && TradesInfo::default().compact() == "–", "nothing known: dash");

    // 4. indexing (inside screener, or at the top level) -> "…"
    let t = ok(r#"{"grand_total_trades":5,"screener":{"indexing":true}}"#);
    c.check(t.indexing && t.full() == "…" && t.compact() == "…", "screener.indexing true: dots");
    let t = ok(r#"{"total":5,"indexing":true}"#);
    c.check(t.indexing && t.full() == "…", "top-level indexing true: dots");
    let t = ok(r#"{"total":5,"indexing":false}"#);
    c.check(!t.indexing && t.full() == "5", "indexing false: normal text");

    // 5. short form
    let shorts = [(1906000000, "1.906B"), (4012345, "4.0M"), (208001, "208.0K"), (999, "999"), (0, "0")];
    c.check(shorts.iter().all(|(v, s)| short(*v) == *s), "short form K / M / B");

    // 6. wrong types ignored; nothing usable -> None (then the fallback is tried); bad JSON is an error
    let t = ok(r#"{"paper":{"taken":"seven"},"total":9}"#);
    c.check(t.paper.is_none() && t.total == Some(9), "wrong type: unknown, not 0");
    let none = |json: &str| matches!(parse(json), Ok(None));
    c.check(none("{}"), "empty object -> none");
    c.check(none("[]"), "array -> none");
    c.check(none(r#"{"line":"x","updated_utc":"y"}"#), "no counts -> none");
    c.check(parse("not json").is_err(), "bad JSON is an error");

    // 7. fallback /api/t/home
    let t = parse_home(r#"{"now":"x","version":2,"counter":{"trades_simulated":106774,"strategies_tested":80}}"#).ok().flatten().unwrap_or_default();
    c.check(t.backtest == Some(106774) && t.from_fallback, "home: backtest from counter.trades_simulated");
    c.check([t.paper, t.demo, t.claims, t.grand_total, t.runs].iter().all(Option::is_none), "home: everything else unknown");
    c.check(t.full() == "106.8K" && t.compact() == "106.8K", "home: text is the backtest count");
    c.check(matches!(parse_home(r#"{"counter":{}}"#), Ok(None)), "home: no trades_simulated -> none");
    c.check(matches!(parse_home("{}"), Ok(None)), "home: no counter -> none");
}

fn settings(c: &mut Checks) {
    let Some(old) = Settings::parse(r#"{"Opacity":"Low","PrayerBar":false,"HiddenScreens":["DISPLAY2"],"Acrylic":false}"#) else {
        return c.check(false, "v1 settings can be read");
    };
    c.check(old.opacity_pct == 20 && !old.acrylic, "v1 opacity and blur are kept");
    c.check(old.screen_mode("DISPLAY2", false) == "Off", "v1 hidden screen stays off");
    c.check(old.items.len() == 9 && !old.has("prayer"), "v1 prayer-off is kept");
    c.check(old.screen_mode("X", true) == "Small" && old.screen_mode("X", false) == "Full", "default screen modes");

    let junk = Settings::parse(r#"{"Items":[{"Type":"nope"},{"Type":"cpu"}],"Size":999,"City":"Atlantis","Accent":"red"}"#).unwrap_or_default();
    c.check(
        junk.items.len() == 1 && !junk.items[0].id.is_empty() && junk.size == 150 && junk.city == "Oujda" && junk.accent == "#4f7dff",
        "bad values are repaired",
    );

    let items = Settings::default_items();
    let mut moved = items.clone();
    move_item(&mut moved, 0, 3);
    c.check(moved[2] == items[0] && moved.len() == items.len(), "move down");
    let mut moved = items.clone();
    move_item(&mut moved, 4, 0);
    c.check(moved[0] == items[4] && moved[1] == items[0], "move up");

    c.check(items::ALL.iter().map(|d| d.kind).collect::<HashSet<_>>().len() == items::ALL.len(), "item types are unique");
    let local = |u: &str| Url::parse(u).is_some_and(|u| u.is_local());
    c.check(local("http://127.0.0.1:8000/x") && local("http://192.168.1.4/x"), "local links allowed");
    c.check(!local("http://example.com/x") && !local("http://172.32.0.1/") && !local("file:///c:/x"), "other links refused");
    let pick = |b: &str, f: &str| extra::pick(b, f).unwrap_or_else(|| "–".into());
    c.check(pick(r#"{"a":{"b":42}}"#, "a.b") == "42" && pick(" 7 ", "") == "7" && pick("{}", "a") == "–", "custom number field");
    let day = dates::days(2026, 12, 24);
    let noon = day * dates::DAY + 12 * dates::HOUR;
    c.check(extra::countdown("2026-12-26", noon) == "1d 12h" && extra::countdown("x", noon) == "set a date", "countdown");
    c.check(
        extra::ramadan_text(noon).is_some_and(|t| t.starts_with("in ")) && extra::hijri_text(noon).is_some_and(|t| t.ends_with("1448")),
        "Hijri calendar",
    );
    let dhuhr = |city: &str| prayer::day(cities::get(city), day, &[])[1];
    c.check(dhuhr("Casablanca") - dhuhr("Oujda") > 15 * dates::MIN, "city changes the times");
}

/// Presses every button, switch and tile of every settings tab, options included: the settings must stay readable.
fn click(c: &mut Checks) {
    let last = Snapshot::default();
    let live = Live { last: Some(&last), gpus: None };
    let done = gfx::with(|g| {
        for tab in 0..TABS.len() {
            for open in [false, true] {
                let start = || {
                    let mut set = Settings::fresh();
                    let mut view = View { tab, monitors: crate::win::monitors(), ..Default::default() };
                    if open {
                        set.items.push(crate::settings::ItemConfig::new("clock", "clock"));
                        view.open = Some("clock".into());
                    }
                    (view, set)
                };
                let (mut view, set) = start();
                let mut found = Vec::new();
                view.build(g, &set, live, Some(1.0)).walk(&mut |n| {
                    if n.cursor == Cursor::Hand {
                        found.push(n.act);
                    }
                });
                c.check(found.len() >= 3, &format!("tab {tab}: no controls found"));
                for a in found {
                    let (mut view, mut set) = start();
                    let before = set.clone();
                    let e = view.perform(&mut set, a);
                    let text = serde_json::to_string(&set).unwrap_or_default();
                    c.check(Settings::parse(&text).is_some_and(|s| s == set), &format!("tab {tab} {a:?}: settings survive saving"));
                    c.check(e != Effect::None || set == before, &format!("tab {tab} {a:?}: a change is announced"));
                    view.build(g, &set, live, Some(1.0));
                }
            }
        }
    });
    c.check(done.is_some(), "Direct2D is available");
}
