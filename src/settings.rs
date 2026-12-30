//! The settings file (%APPDATA%\PerfBar\settings.json). Same file, same names as version 2.0 in C#.

use crate::{cities, items, win};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// One item on the bar: what it is, whether it shows, and its own options.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ItemConfig {
    /// unique, e.g. "cpu", "text-2"
    #[serde(deserialize_with = "nullable")]
    pub id: String,
    /// a kind from `items::ALL`
    #[serde(rename = "Type", deserialize_with = "nullable")]
    pub kind: String,
    pub on: bool,
    /// None = the default label
    pub label: Option<String>,
    /// None = the default dot colour
    pub color: Option<String>,
    /// option: seconds, countdown date, text, link ...
    pub value: Option<String>,
    /// second option: JSON field
    pub extra: Option<String>,
}

impl Default for ItemConfig {
    fn default() -> Self {
        ItemConfig { id: String::new(), kind: String::new(), on: true, label: None, color: None, value: None, extra: None }
    }
}

impl ItemConfig {
    pub fn new(id: &str, kind: &str) -> Self {
        ItemConfig { id: id.into(), kind: kind.into(), ..Default::default() }
    }
    pub fn def(&self) -> &'static items::ItemDef {
        items::find(&self.kind).unwrap_or(&items::ALL[0])
    }
    pub fn color(&self) -> &str {
        self.color.as_deref().unwrap_or(self.def().color)
    }
    pub fn label(&self) -> &str {
        self.label.as_deref().unwrap_or(self.def().label)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Settings {
    pub visible: bool,
    /// 500 / 1000 / 2000
    pub refresh_ms: i32,
    /// false = plain tint, no blur
    pub acrylic: bool,
    pub start_with_windows: bool,
    /// in bar order
    #[serde(deserialize_with = "item_list")]
    pub items: Vec<ItemConfig>,
    /// Dark / Light / Black / Emerald / Midnight / Rose
    #[serde(deserialize_with = "nullable")]
    pub theme: String,
    #[serde(deserialize_with = "nullable")]
    pub accent: String,
    /// percent, 80..150
    pub size: i32,
    /// 0..100 (-1 = take it from the old Opacity value)
    pub opacity_pct: i32,
    /// old setting (Low / Med / High), only read for migration
    pub opacity: Option<String>,
    /// percent of a full pill
    pub roundness: i32,
    /// DIPs each side of a separator
    pub spacing: i32,
    /// TopLeft / TopCentre / TopRight / Bottom
    #[serde(deserialize_with = "nullable")]
    pub position: String,
    /// Both / Dots / Labels
    #[serde(deserialize_with = "nullable")]
    pub dots_labels: String,
    /// monitor -> Full / Small / Off
    #[serde(deserialize_with = "nullable")]
    pub screen_modes: BTreeMap<String, String>,
    /// old setting, only read for migration
    pub hidden_screens: Option<Vec<String>>,
    pub hide_on_fullscreen: bool,
    /// false = a click on the bar opens Settings
    pub click_through: bool,
    /// old setting, only read for migration
    pub prayer_bar: bool,
    /// glowing screen frame at prayer time
    pub prayer_glow: bool,
    pub prayer_sound: bool,
    pub glow_seconds: i32,
    /// GreenGold / Blue / White
    #[serde(deserialize_with = "nullable")]
    pub glow_color: String,
    /// Fajr, Dhuhr, Asr, Maghrib, Isha
    #[serde(deserialize_with = "nullable")]
    pub prayer_adjust_minutes: Vec<i32>,
    /// prayer times and weather
    #[serde(deserialize_with = "nullable")]
    pub city: String,
}

/// `null` counts as "not set".
fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

fn item_list<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<ItemConfig>, D::Error> {
    Ok(Option::<Vec<Option<ItemConfig>>>::deserialize(d)?.unwrap_or_default().into_iter().flatten().collect())
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            visible: true,
            refresh_ms: 1000,
            acrylic: true,
            start_with_windows: false,
            items: Vec::new(),
            theme: "Dark".into(),
            accent: "#4f7dff".into(),
            size: 100,
            opacity_pct: -1,
            opacity: None,
            roundness: 100,
            spacing: 11,
            position: "TopCentre".into(),
            dots_labels: "Both".into(),
            screen_modes: BTreeMap::new(),
            hidden_screens: None,
            hide_on_fullscreen: true,
            click_through: true,
            prayer_bar: true,
            prayer_glow: true,
            prayer_sound: false,
            glow_seconds: 60,
            glow_color: "GreenGold".into(),
            prayer_adjust_minutes: vec![0; 5],
            city: "Oujda".into(),
        }
    }
}

impl Settings {
    pub fn screen_mode(&self, device: &str, portrait: bool) -> &str {
        match self.screen_modes.get(device) {
            Some(m) => m,
            None if portrait => "Small",
            None => "Full",
        }
    }

    pub fn set_screen_mode(&mut self, device: &str, mode: &str) {
        self.screen_modes.insert(device.into(), mode.into());
    }

    /// True when an item of this kind is switched on.
    pub fn has(&self, kind: &str) -> bool {
        self.items.iter().any(|i| i.on && i.kind == kind)
    }

    fn path() -> Option<PathBuf> {
        let name = win::profile().map_or("PerfBar".into(), |p| format!("PerfBar-{p}"));
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join(name).join("settings.json"))
    }

    pub fn load() -> Settings {
        Self::path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| Self::parse(&t)).unwrap_or_else(Self::fresh)
    }

    pub fn fresh() -> Settings {
        Settings::default().normalized()
    }

    /// None when the text is not a usable settings file.
    pub fn parse(json: &str) -> Option<Settings> {
        // through a Value first, so that a name written twice is not an error (the last one counts)
        let v: serde_json::Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
        if v.is_null() {
            return Some(Self::fresh());
        }
        Some(serde_json::from_value::<Settings>(v).ok()?.normalized())
    }

    pub fn default_items() -> Vec<ItemConfig> {
        ["cpu", "ram", "gpu1", "gpu2", "net", "trades", "prayer", "tokens", "disks"]
            .iter()
            .map(|t| ItemConfig { on: *t != "disks", ..ItemConfig::new(t, t) })
            .collect()
    }

    /// Repairs bad values and brings settings of version 1 up to date.
    fn normalized(mut self) -> Settings {
        if ![500, 1000, 2000].contains(&self.refresh_ms) {
            self.refresh_ms = 1000;
        }
        if self.prayer_adjust_minutes.len() != 5 {
            self.prayer_adjust_minutes = vec![0; 5];
        }
        for d in self.hidden_screens.take().unwrap_or_default() {
            self.screen_modes.insert(d, "Off".into());
        }
        if self.opacity_pct < 0 {
            self.opacity_pct = match self.opacity.as_deref() {
                Some("Low") => 20,
                Some("High") => 85,
                _ => 50,
            };
        }
        self.opacity = None;
        if self.items.is_empty() {
            self.items = Self::default_items();
            if !self.prayer_bar {
                self.items.iter_mut().filter(|i| i.kind == "prayer").for_each(|i| i.on = false);
            }
        }
        self.prayer_bar = true;
        self.items.retain(|i| items::find(&i.kind).is_some());
        for (n, i) in self.items.iter_mut().enumerate() {
            if i.id.is_empty() {
                i.id = format!("{}-{}", i.kind, n);
            }
        }
        self.size = self.size.clamp(80, 150);
        self.opacity_pct = self.opacity_pct.clamp(0, 100);
        self.roundness = self.roundness.clamp(0, 100);
        self.spacing = self.spacing.clamp(4, 20);
        self.glow_seconds = self.glow_seconds.clamp(15, 180);
        if !self.accent.starts_with('#') {
            self.accent = "#4f7dff".into();
        }
        if cities::find(&self.city).is_none() {
            self.city = "Oujda".into();
        }
        self
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let (Some(dir), Ok(text)) = (path.parent(), serde_json::to_string_pretty(self)) {
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(path, text);
        }
    }
}

/// Puts the item at `from` before the item that is now at `index`.
pub fn move_item(items: &mut Vec<ItemConfig>, from: usize, index: i32) {
    if from >= items.len() {
        return;
    }
    let it = items.remove(from);
    let index = if index > from as i32 { index - 1 } else { index };
    items.insert(index.clamp(0, items.len() as i32) as usize, it);
}

/// Start with Windows = a value under HKCU\...\Run (current user, no admin needed).
pub mod autostart {
    use crate::win;
    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "PerfBar";

    pub fn is_enabled() -> bool {
        win::reg_exists(RUN_KEY, NAME)
    }

    pub fn set(enable: bool) {
        if win::profile().is_some() {
            return; // a test copy never touches the real autostart entry
        }
        write(RUN_KEY, NAME, enable);
    }

    /// The installer: starts the installed copy, not the file it runs from.
    pub fn set_exe(exe: &std::path::Path) {
        if win::profile().is_none() {
            win::reg_set(RUN_KEY, NAME, &format!("\"{}\" --autostart", exe.display()));
        }
    }

    pub fn remove() {
        set(false);
    }

    pub fn write(key: &str, name: &str, enable: bool) {
        if enable {
            if let Ok(exe) = std::env::current_exe() {
                win::reg_set(key, name, &format!("\"{}\" --autostart", exe.display()));
            }
        } else {
            win::reg_delete(key, name);
        }
    }
}
