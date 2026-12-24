<div align="center">

<img src="docs/logo.png" width="96" alt="PerfBar logo">

# PerfBar

**A tiny glass status bar for Windows: your PC, your prayer times and anything else you care about, on every screen.**

![Windows 10 | 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4) ![Rust](https://img.shields.io/badge/Rust-native-ce422b) ![version 2.0](https://img.shields.io/badge/version-2.0-3ddc97) ![no telemetry](https://img.shields.io/badge/telemetry-none-868e96)

<img src="docs/bar-dark.png" alt="The PerfBar pill">

</div>

It floats at the top of each monitor, always on top, click-through, and never takes focus. One file of under 1 MB, written in Rust, with nothing else to install.

## Settings

Double-click the Desktop icon, or right-click the tray icon and choose **Settings…**. A small window opens in the middle of the screen; drag it anywhere. Every change shows on the bar at once.

<table>
<tr>
<td width="50%"><img src="docs/settings-my-bar.png" alt="My bar"><p align="center"><b>My bar</b>: switch items, drag to reorder, rename, recolour</p></td>
<td width="50%"><img src="docs/settings-add-items.png" alt="Add items"><p align="center"><b>Add items</b>: 30+ things to put on the bar</p></td>
</tr>
<tr>
<td><img src="docs/settings-look.png" alt="Look"><p align="center"><b>Look</b>: 6 themes, accent, size, opacity, shape, position</p></td>
<td><img src="docs/settings-screens.png" alt="Screens"><p align="center"><b>Screens</b>: full, small or off per monitor</p></td>
</tr>
<tr>
<td><img src="docs/settings-prayer.png" alt="Prayer"><p align="center"><b>Prayer</b>: city, glow, chime, fine tuning</p></td>
<td><img src="docs/settings-general.png" alt="General"><p align="center"><b>General</b>: start with Windows, refresh rate, live details</p></td>
</tr>
</table>

## What you can put on it

| Group | Items |
|---|---|
| **PC** | CPU, RAM, 2 GPUs, network, disks, free space, CPU speed, RAM in GB, busiest app, processes, uptime, battery, GPU temperature / memory / power / fan (NVIDIA) |
| **Faith** | Next prayer, Hijri date, days to Ramadan, sunrise and sunset |
| **Time** | Clock, date, countdowns |
| **Network** | Ping, local IP, data since start |
| **Online** | Weather, Bitcoin, Ethereum, gold (PAXG), dollar to dirham |
| **Yours** | Custom text, and a number from a link on your own PC or home network |

<div align="center"><img src="docs/bar-items.png" alt="A bar with other items"></div>

## Themes

<div align="center">
<img src="docs/bar-light.png" alt="Light"><br><br>
<img src="docs/bar-black.png" alt="Black"><br><br>
<img src="docs/bar-emerald.png" alt="Emerald"><br><br>
<img src="docs/bar-midnight.png" alt="Midnight"><br><br>
<img src="docs/bar-rose.png" alt="Rose">
</div>

## Prayer times

Worked out on your PC (no internet) with the Moroccan method: Fajr 19°, Isha 17°, standard Asr, Dhuhr and Maghrib +5 minutes, on Morocco's own clock. Twelve Moroccan cities are built in. The pill turns amber in the last 10 minutes and gold at the time, and a soft light runs around every screen:

<img src="docs/prayer-glow.png" alt="The prayer glow">

## Install

Needs Windows 10 or 11, and to build it [Rust](https://rustup.rs) with the Visual Studio C++ build tools.

```powershell
git clone https://github.com/hammaselhoucine21-a11y/PerfBar.git
cd PerfBar
cargo build --release
powershell -NoProfile -ExecutionPolicy Bypass -File tools\install.ps1
```

This copies the app to `%LOCALAPPDATA%\PerfBar`, adds a Desktop shortcut and starts it with Windows. No admin rights. To remove it: quit PerfBar, delete that folder and the shortcut, and switch off *Start with Windows* first.

## Privacy and network

No account, no telemetry, no keys. Settings live in `%APPDATA%\PerfBar\settings.json`. Web requests happen only for items you switch on:

| Item | Request |
|---|---|
| Weather | `api.open-meteo.com` (the chosen city's coordinates) |
| Bitcoin, Ethereum, gold | `api.coinbase.com` |
| Dollar to dirham | `open.er-api.com` |
| Ping | ping to `1.1.1.1` |

Two items are made for the author's own setup and stay on your PC: **Trades** reads `http://127.0.0.1:8765` (a local trading research app; shows `–` without it) and **Tokens** adds up the local Claude Code logs in `~/.claude`. Switch them off if you do not use those.

## For developers

```powershell
cargo test
target\release\PerfBar.exe --test            # settings, items, prayer and every settings control
target\release\PerfBar.exe --shots docs      # redraws the pictures on this page with made-up readings
```

Drawn with Direct2D and DirectWrite through the [`windows`](https://crates.io/crates/windows) crate, no GUI toolkit. In `src/`: `bar` (the pill), `glow`, `tray` and `menu`, `panel` and `settings_win` (the settings window), `metrics/` (readers), `items` (the item list). Set `PERFBAR_PROFILE=name` to run a test copy with its own settings beside the normal one.
