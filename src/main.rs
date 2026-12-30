//! PerfBar: a tiny glass status bar on every monitor.
#![windows_subsystem = "windows"]

mod app;
mod bar;
mod checks;
mod chime;
mod cities;
mod dates;
mod fmt;
mod gfx;
mod glow;
mod install;
mod items;
mod menu;
mod metrics;
mod panel;
mod selftest;
mod settings;
mod settings_win;
mod shots;
mod theme;
mod tray;
mod ui;
mod win;

#[cfg(test)]
mod parity;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    let temp = std::env::temp_dir();
    if has("--selftest") {
        let _ = std::fs::write(temp.join("perfbar_selftest.txt"), selftest::run());
    } else if has("--test") || has("--test-trades") {
        let failed = checks::run();
        let text = if failed.is_empty() { "PASS".into() } else { format!("FAIL\r\n{}", failed.join("\r\n")) };
        let _ = std::fs::write(temp.join("perfbar_trades_test.txt"), text);
        std::process::exit(i32::from(!failed.is_empty()));
    } else if let Some(i) = args.iter().position(|a| a == "--shots") {
        shots::render(args.get(i + 1).map_or(temp.as_path(), std::path::Path::new));
    } else if has("--uninstall") {
        std::process::exit(install::uninstall(has("--quiet")));
    } else if has("--install") || std::env::current_exe().is_ok_and(|e| install::is_setup(&e)) {
        std::process::exit(install::install(has("--quiet")));
    } else {
        app::run(&args);
    }
}
