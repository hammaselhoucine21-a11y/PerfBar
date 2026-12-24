//! Colours of the bar and of the settings window.

use crate::gfx::Color;

pub struct Theme {
    pub name: &'static str,
    pub back: Color,
    pub label: Color,
    pub value: Color,
    pub sep: Color,
    pub border: Color,
    pub light: bool,
}

const fn t(name: &'static str, back: u32, light: bool) -> Theme {
    let ink = if light { Color::argb(255, 20, 24, 32) } else { Color(0xffff_ffff) };
    Theme { name, back: Color(0xff00_0000 | back), label: ink.alpha(0xa8), value: ink, sep: ink.alpha(0x30), border: ink.alpha(0x29), light }
}

pub static ALL: [Theme; 6] = [
    t("Dark", 0x1c1c20, false),
    t("Light", 0xeceef3, true),
    t("Black", 0x000000, false),
    t("Emerald", 0x0f2b24, false),
    t("Midnight", 0x101a3a, false),
    t("Rose", 0x38161f, false),
];

pub fn get(name: &str) -> &'static Theme {
    ALL.iter().find(|t| t.name == name).unwrap_or(&ALL[0])
}

// the settings window
pub const INK: Color = Color(0xffee_f0f5);
pub const SOFT: Color = Color(0xffa7_adbb);
pub const DIM: Color = Color(0xff85_8c9c);
pub const LINE: Color = Color(0x12ff_ffff);
pub const CARD: Color = Color(0x0cff_ffff);
pub const RAISED: Color = Color(0x16ff_ffff);
pub const TRACK: Color = Color(0xff3b_3f4b);
