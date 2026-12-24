//! What the settings window shows and what its controls do. Nothing here knows about a real window, so the tests and the
//! README pictures use exactly the same code.

use crate::cities;
use crate::dates;
use crate::fmt::{fixed, n0};
use crate::gfx::{Color, Gfx, CLEAR, WHITE};
use crate::items::{self, ItemDef, Opt};
use crate::metrics::{prayer, Adapter, Snapshot};
use crate::settings::{move_item, ItemConfig, Settings};
use crate::theme::{self, CARD, DIM, INK, LINE, RAISED, SOFT, TRACK};
use crate::ui::{border, column, dock, ellipse, node, row, text, Align, Cursor, Dock, EditView, Kind, Node, Round, Th};
use crate::win::{self, Monitor};

pub const VERSION: &str = "2.0";
pub const TABS: [&str; 6] = ["My bar", "Add items", "Look", "Screens", "Prayer", "General"];
pub const WIDTH: f64 = 684.0;
pub const HEIGHT: f64 = 604.0;
/// room for the shadow around the window
pub const MARGIN: f64 = 12.0;
const SLIDER: f64 = 250.0;

const ICONS: [&str; 6] = [
    "M4,6 H20 M4,12 H20 M4,18 H16",
    "M12,5 V19 M5,12 H19",
    "M12,4 A8,8 0 1 1 11.9,4 M12,4 V20",
    "M3,5 H21 V17 H3 Z M9,21 H15",
    "M18,15 A8,8 0 0 1 9,6 A8,8 0 1 0 18,15 Z",
    "M4,7 H20 M4,17 H20 M9,4.5 V9.5 M15,14.5 V19.5",
];
const ACCENTS: [&str; 7] = ["#4f7dff", "#3ddc97", "#ffd166", "#ff922b", "#ff6b81", "#b197fc", "#66d9e8"];
const DOTS: [&str; 11] = ["#4dabf7", "#b197fc", "#69db7c", "#38d9a9", "#ffd43b", "#ff922b", "#ff8787", "#f783ac", "#66d9e8", "#f1f3f5", "#868e96"];
const POSITIONS: [&str; 4] = ["TopLeft", "TopCentre", "TopRight", "Bottom"];
const DOTS_LABELS: [&str; 3] = ["Both", "Dots", "Labels"];
const MODES: [&str; 3] = ["Full", "Small", "Off"];
const GLOWS: [&str; 3] = ["GreenGold", "Blue", "White"];
const RATES: [i32; 3] = [500, 1000, 2000];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Field {
    Name,
    Value,
    Extra,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Slider {
    Size,
    Opacity,
    Roundness,
    Spacing,
    Glow,
}

/// Everything a click in the window can mean. Numbers are positions in the lists above or in the user's items.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Act {
    #[default]
    None,
    Title,
    Thumb,
    Close,
    Minimize,
    Quit,
    Reset,
    Tab(usize),
    Grip(usize),
    Item(usize),
    Gear(usize),
    Edit(usize, Field),
    DotColor(usize, usize),
    Seconds(usize, bool),
    Up(usize),
    Down(usize),
    Remove(usize),
    Add(usize),
    Theme(usize),
    Accent(usize),
    Slide(Slider),
    Blur,
    Position(usize),
    DotsLabels(usize),
    Screen(usize),
    ScreenMode(usize, usize),
    HideFull,
    ClickThrough,
    PrayerOn,
    Glow,
    Sound,
    GlowColor(usize),
    Preview,
    City(usize),
    Adjust(usize, i32),
    Visible,
    Autostart,
    Rate(usize),
}

impl Act {
    pub fn is_slider(self) -> bool {
        matches!(self, Act::Slide(_))
    }
}

/// What the app has to do after an action.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Effect {
    #[default]
    None,
    /// save the settings and redraw the bars
    Changed,
    Close,
    Minimize,
    Quit,
    Preview,
    Autostart(bool),
    /// changed, and let the chime be heard
    Chime,
}

/// The text box that has the keyboard.
pub struct Edit {
    /// id of the item it belongs to
    id: String,
    field: Field,
    pub text: Vec<u16>,
    saved: Vec<u16>,
    pub caret: usize,
    pub anchor: usize,
    pub scroll: f64,
    pub caret_on: bool,
    undo: Vec<(Vec<u16>, usize)>,
    redo: Vec<(Vec<u16>, usize)>,
}

#[derive(Clone, Copy)]
pub struct Drag {
    pub from: usize,
    pub target: Option<usize>,
}

/// State of the window that is not part of the settings.
#[derive(Default)]
pub struct View {
    pub tab: usize,
    /// id of the item whose options are open
    pub open: Option<String>,
    pub scroll: f64,
    pub edit: Option<Edit>,
    pub drag: Option<Drag>,
    pub monitors: Vec<Monitor>,
    /// the text box under the mouse (its frame turns blue)
    pub hot: Act,
    /// a text box changed the settings and the app does not know yet
    pub unsaved: bool,
}

/// Live values some pages show.
#[derive(Clone, Copy, Default)]
pub struct Live<'a> {
    pub last: Option<&'a Snapshot>,
    pub gpus: Option<&'a [Adapter]>,
}

// ------------------------------------------------------------------------------------------------ controls

fn accent(set: &Settings) -> Color {
    Color::parse(&set.accent).unwrap_or(Color(0xff4f_7dff))
}

fn label(s: impl Into<String>, c: Color, size: f64) -> Node {
    text(s, c, size, false)
}

fn bold(s: impl Into<String>, c: Color, size: f64) -> Node {
    text(s, c, size, true)
}

fn button(s: &str, a: Act, primary: Option<Color>) -> Node {
    let (back, ink) = primary.map_or((RAISED, INK), |c| (c, WHITE));
    border(vec![bold(s, ink, 12.5)]).back(back).radius(9.0).pad(14.0, 6.0, 14.0, 6.0).click(a)
}

fn toggle(on: bool, a: Act, accent: Color) -> Node {
    let knob = ellipse(14.0, WHITE).margin(2.0, 2.0, 2.0, 2.0).ha(if on { Align::End } else { Align::Start });
    border(vec![knob]).w(34.0).h(18.0).radius(9.0).back(if on { accent } else { TRACK }).va(Align::Center).click(a)
}

fn segmented(labels: &[&str], selected: Option<usize>, accent: Color, act: impl Fn(usize) -> Act) -> Node {
    let cells = labels.iter().enumerate().map(|(i, s)| {
        let on = selected == Some(i);
        border(vec![label(*s, if on { WHITE } else { SOFT }, 12.0)])
            .back(if on { accent } else { CLEAR })
            .radius(7.0)
            .pad(10.0, 3.0, 10.0, 4.0)
            .click(act(i))
    });
    border(vec![row(cells.collect())]).back(RAISED).radius(9.0).pad(2.0, 2.0, 2.0, 2.0).va(Align::Center)
}

/// Position of a saved value in a list; an unknown value counts as the first.
fn index(list: &[&str], v: &str) -> Option<usize> {
    Some(list.iter().position(|x| *x == v).unwrap_or(0))
}

fn slider(s: Slider, set: &Settings, unit: &str) -> Node {
    let (min, max) = s.range();
    let v = s.get(set);
    let f = f64::from(v - min) / f64::from(max - min);
    let bar = |w: f64, c: Color| border(vec![]).w(w).h(4.0).radius(2.0).back(c).at(0.0, 7.0);
    let kids = vec![bar(SLIDER, TRACK), bar(f * SLIDER, accent(set)), ellipse(14.0, WHITE).at(f * SLIDER - 7.0, 2.0)];
    let canvas = node(Kind::Canvas, kids).w(SLIDER).h(18.0).click(Act::Slide(s));
    row(vec![canvas, label(format!("{v}{unit}"), SOFT, 12.0).w(54.0).text_align(Align::End)]).va(Align::Center)
}

impl Slider {
    fn range(self) -> (i32, i32) {
        match self {
            Slider::Size => (80, 150),
            Slider::Opacity | Slider::Roundness => (0, 100),
            Slider::Spacing => (4, 20),
            Slider::Glow => (15, 180),
        }
    }
    fn get(self, s: &Settings) -> i32 {
        match self {
            Slider::Size => s.size,
            Slider::Opacity => s.opacity_pct,
            Slider::Roundness => s.roundness,
            Slider::Spacing => s.spacing,
            Slider::Glow => s.glow_seconds,
        }
    }
    /// Sets the value for a mouse position on the slider; true when it changed.
    pub fn slide(self, set: &mut Settings, x: f64) -> bool {
        let (min, max) = self.range();
        let f = (x / SLIDER).clamp(0.0, 1.0);
        let v = (f64::from(min) + f * f64::from(max - min)).round_ties_even() as i32;
        let place = match self {
            Slider::Size => &mut set.size,
            Slider::Opacity => &mut set.opacity_pct,
            Slider::Roundness => &mut set.roundness,
            Slider::Spacing => &mut set.spacing,
            Slider::Glow => &mut set.glow_seconds,
        };
        std::mem::replace(place, v) != v
    }
}

/// Round colour dots; the chosen one has a white ring.
fn swatches(colors: &[&str], selected: &str, size: f64, act: impl Fn(usize) -> Act) -> Node {
    let dots = colors.iter().enumerate().map(|(i, c)| {
        let ring = if c.eq_ignore_ascii_case(selected) { WHITE } else { CLEAR };
        border(vec![ellipse(size, Color::hex(c))])
            .back(CLEAR)
            .line(ring, Th::all(2.0))
            .pad(2.0, 2.0, 2.0, 2.0)
            .radius(size)
            .margin(0.0, 0.0, 4.0, 4.0)
            .click(act(i))
    });
    node(Kind::Wrap, dots.collect())
}

/// A rounded box holding rows divided by hairlines.
fn card(rows: Vec<Node>) -> Node {
    let n = rows.len();
    let lines = rows.into_iter().enumerate().map(|(i, r)| border(vec![r]).line(LINE, Th(0.0, 0.0, 0.0, if i + 1 == n { 0.0 } else { 1.0 })));
    border(vec![column(lines.collect())]).back(CARD).line(LINE, Th::all(1.0)).radius(12.0)
}

/// Name on the left, a control on the right.
fn setting(name: impl Into<String>, control: Option<Node>, hint: Option<&str>) -> Node {
    let mut left = vec![bold(name, INK, 13.0)];
    left.extend(hint.map(|h| label(h, DIM, 11.5)));
    let mut kids: Vec<Node> = control.map(|c| c.dock(Dock::Right)).into_iter().collect();
    kids.push(column(left).va(Align::Center));
    dock(kids).margin(12.0, 7.0, 12.0, 7.0).min_h(24.0)
}

fn section(s: &str) -> Node {
    label(s.to_uppercase(), DIM, 11.0).margin(2.0, 12.0, 0.0, 6.0)
}

fn header(title: &str, sub: &str) -> Vec<Node> {
    vec![bold(title, INK, 16.0), label(sub, DIM, 12.0).margin(0.0, 1.0, 0.0, 10.0).wrap()]
}

// ------------------------------------------------------------------------------------------------ the window

impl View {
    /// Builds the whole window from the settings and lays it out.
    pub fn build(&mut self, g: &Gfx, set: &Settings, live: Live, r: Round) -> Node {
        let mut root = self.frame(set, live);
        root.measure(g, (WIDTH, HEIGHT), r);
        root.arrange(0.0, 0.0, WIDTH, HEIGHT, r);
        // the page may have become shorter
        if let Some((n, ..)) = root.find(0.0, 0.0, &|n| matches!(n.kind, Kind::Scroll(_))) {
            if let Kind::Scroll(o) = n.kind {
                self.scroll = o;
            }
        }
        root
    }

    fn frame(&self, set: &Settings, live: Live) -> Node {
        let accent = accent(set);
        let close = border(vec![label("✕", SOFT, 14.0).center()]).back(CLEAR).w(40.0).dock(Dock::Right).click(Act::Close);
        let mini = border(vec![label("–", SOFT, 16.0).center()]).back(CLEAR).w(36.0).dock(Dock::Right).click(Act::Minimize);
        let head = row(vec![
            node(Kind::Logo, vec![]).w(22.0).h(22.0),
            bold("PerfBar Settings", INK, 13.5).margin(9.0, 0.0, 8.0, 0.0),
            label(format!("v{VERSION}"), DIM, 12.0),
        ])
        .margin(14.0, 0.0, 0.0, 0.0);
        let title = border(vec![dock(vec![close, mini, head])]).back(CLEAR).h(44.0).act(Act::Title, Cursor::None);
        let title = border(vec![title]).line(LINE, Th(0.0, 0.0, 0.0, 1.0)).dock(Dock::Top);

        let quit = border(vec![label("Quit PerfBar", DIM, 13.0)]).back(CLEAR).pad(10.0, 6.0, 10.0, 6.0).dock(Dock::Bottom).click(Act::Quit);
        let tabs = TABS.iter().enumerate().map(|(i, t)| {
            let on = i == self.tab;
            let ink = if on { INK } else { SOFT };
            let icon = node(Kind::Icon(ICONS[i], ink), vec![]).w(24.0).h(24.0).margin(-4.0, -4.0, 2.0, -4.0);
            border(vec![row(vec![icon, text(*t, ink, 13.0, on)])])
                .back(if on { accent.alpha(0x30) } else { CLEAR })
                .radius(9.0)
                .pad(10.0, 8.0, 10.0, 8.0)
                .margin(0.0, 0.0, 0.0, 2.0)
                .click(Act::Tab(i))
        });
        let side = dock(vec![quit, column(tabs.collect())]).w(150.0).margin(8.0, 10.0, 8.0, 10.0);
        let side = border(vec![side]).line(LINE, Th(0.0, 0.0, 1.0, 0.0)).dock(Dock::Left);

        let foot = dock(vec![
            button("Done", Act::Close, Some(accent)).dock(Dock::Right),
            button("Reset this tab", Act::Reset, None).margin(0.0, 0.0, 8.0, 0.0).dock(Dock::Right),
            label("● Changes show on the bar right away", Color(0xff6f_d99a), 12.0),
        ])
        .margin(0.0, 10.0, 8.0, 0.0)
        .dock(Dock::Bottom);
        let page = match self.tab {
            0 => self.my_bar(set, live, accent),
            1 => add_items(set, accent),
            2 => look(set, accent),
            3 => self.screens(set, accent),
            4 => prayer_page(set, accent),
            _ => general(set, live, accent),
        };
        let page = node(Kind::Scroll(self.scroll), vec![column(page).margin(0.0, 0.0, 8.0, 0.0)]);
        let main = dock(vec![foot, page]).margin(16.0, 12.0, 8.0, 12.0);

        border(vec![dock(vec![title, side, main])])
            .margin(MARGIN, MARGIN, MARGIN, MARGIN)
            .radius(18.0)
            .back(Color(0xf819_1b22))
            .line(Color(0x24ff_ffff), Th::all(1.0))
    }

    // -------------------------------------------------------------------------------------------- My bar

    fn my_bar(&self, set: &Settings, live: Live, accent: Color) -> Vec<Node> {
        let mut page = header("My bar", "Turn items on or off. Drag ⋮⋮ to change the order, ⚙ for each item's options.");
        let mark = self.drag.and_then(|d| d.target);
        let n = set.items.len();
        let rows = set.items.iter().enumerate().map(|(i, it)| {
            let def = it.def();
            let open = self.open.as_deref() == Some(&it.id);
            let own_name = it.label.as_deref().filter(|l| !l.is_empty() && it.kind != "gpu1" && it.kind != "gpu2");
            let name = own_name.map_or(def.name.to_string(), |l| format!("{} · {l}", def.name));
            let line = dock(vec![
                border(vec![label("⋮⋮", DIM, 12.0).center()]).back(CLEAR).w(22.0).dock(Dock::Left).act(Act::Grip(i), Cursor::UpDown),
                toggle(it.on, Act::Item(i), accent).dock(Dock::Right),
                border(vec![label("⚙", if open { accent } else { DIM }, 14.0).center()]).back(CLEAR).w(30.0).dock(Dock::Right).click(Act::Gear(i)),
                ellipse(7.0, Color::hex(it.color())).margin(2.0, 0.0, 9.0, 0.0).dock(Dock::Left),
                bold(name, INK, 13.0).w(148.0).dock(Dock::Left),
                label(describe(it, def, live), DIM, 12.0),
            ])
            .margin(6.0, 0.0, 12.0, 0.0)
            .h(34.0);
            let mut kids = vec![line];
            if open {
                kids.push(self.options(i, it, def, accent));
            }
            let (c, w) = match mark {
                Some(t) if t < n && t == i => (accent, Th(0.0, 2.0, 0.0, 0.0)),
                Some(t) if t >= n && i + 1 == n => (accent, Th(0.0, 0.0, 0.0, 2.0)),
                _ => (LINE, Th(0.0, 0.0, 0.0, 1.0)),
            };
            let dragged = self.drag.is_some_and(|d| d.from == i);
            border(vec![column(kids)]).back(CLEAR).line(c, w).opacity(if dragged { 0.5 } else { 1.0 })
        });
        page.push(border(vec![column(rows.collect())]).back(CARD).line(LINE, Th::all(1.0)).radius(12.0));
        page
    }

    fn options(&self, i: usize, it: &ItemConfig, def: &ItemDef, accent: Color) -> Node {
        let line = |n: &str, c: Node| dock(vec![label(n, SOFT, 12.0).w(92.0).dock(Dock::Left), c]).margin(0.0, 3.0, 0.0, 3.0);
        let hint = |s: &str| label(s, DIM, 11.0).margin(92.0, 0.0, 0.0, 0.0);
        let value = it.value.as_deref().unwrap_or("");
        let mut kids = Vec::new();
        if it.kind != "prayer" && it.kind != "disks" {
            kids.push(line("Name on bar", self.input(i, it, Field::Name)));
        }
        kids.push(line("Dot colour", swatches(&DOTS, it.color(), 14.0, |c| Act::DotColor(i, c))));
        match def.opt {
            Opt::None => {}
            Opt::Seconds => kids.push(line(
                "Format",
                segmented(&["HH:mm", "HH:mm:ss"], Some(usize::from(value == "seconds")), accent, |s| Act::Seconds(i, s == 1)).ha(Align::Start),
            )),
            Opt::Countdown => {
                kids.push(line("Date", self.input(i, it, Field::Value)));
                kids.push(hint("Write it as 2027-02-08 or 2027-02-08 18:00"));
            }
            Opt::Text => kids.push(line("Text", self.input(i, it, Field::Value))),
            Opt::Url => {
                kids.push(line("Local link", self.input(i, it, Field::Value)));
                kids.push(line("JSON field", self.input(i, it, Field::Extra)));
                kids.push(hint("Only links on this PC or your home network, e.g. http://127.0.0.1:8000/status"));
            }
        }
        let b = |s, a| button(s, a, None).margin(0.0, 0.0, 6.0, 0.0);
        kids.push(row(vec![b("Move up", Act::Up(i)), b("Move down", Act::Down(i)), b("Remove", Act::Remove(i))]).margin(92.0, 6.0, 0.0, 0.0));
        column(kids).margin(37.0, 2.0, 12.0, 10.0)
    }

    fn input(&self, i: usize, it: &ItemConfig, field: Field) -> Node {
        let act = Act::Edit(i, field);
        let edit = self.edit.as_ref().filter(|e| e.id == it.id && e.field == field);
        let s = edit.map_or_else(|| field_text(it, field), |e| String::from_utf16_lossy(&e.text));
        let view = edit.map(|e| EditView { caret: e.caret as u32, anchor: e.anchor as u32, caret_on: e.caret_on, scroll: e.scroll });
        // Windows' own text box frame: blue while it has the keyboard, lighter blue under the mouse
        let line = match (edit.is_some(), self.hot == act) {
            (true, _) => Color(0xff56_9de5),
            (_, true) => Color(0xff7e_b4ea),
            _ => RAISED,
        };
        let content = label(s, INK, 12.5).editable(view).margin(2.0, 0.0, 2.0, 0.0);
        border(vec![content]).back(Color(0xff14_161c)).line(line, Th::all(1.0)).pad(6.0, 3.0, 6.0, 3.0).act(act, Cursor::Beam)
    }

    // -------------------------------------------------------------------------------------------- Screens

    fn screens(&self, set: &Settings, accent: Color) -> Vec<Node> {
        let mut page = header("Screens", "Click a screen to show or hide the bar on it.");
        let biggest = f64::from(self.monitors.iter().map(|m| m.w.max(m.h)).max().unwrap_or(1920));
        let number = |m: &Monitor| m.device.chars().filter(char::is_ascii_digit).collect::<String>();
        let strip = self.monitors.iter().enumerate().map(|(i, m)| {
            let off = set.screen_mode(&m.device, m.portrait()) == "Off";
            let mut kids = Vec::new();
            if !off {
                kids.push(border(vec![]).h(5.0).radius(3.0).back(Color(0xffaa_b6d8)).margin(12.0, 5.0, 12.0, 0.0).va(Align::Start));
            }
            kids.push(bold(number(m), if off { DIM } else { INK }, 20.0).center());
            border(vec![node(Kind::Grid, kids)])
                .w(160.0 * f64::from(m.w) / biggest)
                .h(160.0 * f64::from(m.h) / biggest)
                .min_w(44.0)
                .margin(7.0, 0.0, 7.0, 0.0)
                .radius(7.0)
                .line(if off { TRACK } else { accent }, Th::all(2.0))
                .back(if off { CLEAR } else { accent.alpha(0x30) })
                .va(Align::End)
                .click(Act::Screen(i))
        });
        page.push(card(vec![row(strip.collect()).ha(Align::Center).margin(0.0, 14.0, 0.0, 14.0)]));
        page.push(section("What each screen shows"));
        let rows = self.monitors.iter().enumerate().map(|(i, m)| {
            let note = if m.primary {
                "  (main)"
            } else if m.portrait() {
                "  (portrait)"
            } else {
                ""
            };
            let mode = index(&MODES, set.screen_mode(&m.device, m.portrait()));
            setting(format!("Screen {}  {}×{}{note}", number(m), m.w, m.h), Some(segmented(&MODES, mode, accent, |k| Act::ScreenMode(i, k))), None)
        });
        page.push(card(rows.collect()));
        page.push(label("Small shows only CPU, RAM, the GPUs and the next prayer.", DIM, 11.5).margin(2.0, 5.0, 0.0, 0.0));
        page.push(section("Behaviour"));
        page.push(card(vec![
            setting("Hide while a game or video is full screen", Some(toggle(set.hide_on_fullscreen, Act::HideFull, accent)), None),
            setting(
                "Clicks pass through the bar",
                Some(toggle(set.click_through, Act::ClickThrough, accent)),
                Some("Off: clicking the bar opens these settings"),
            ),
        ]));
        page
    }

    // -------------------------------------------------------------------------------------------- actions

    /// Does what a click on `a` means.
    pub fn perform(&mut self, set: &mut Settings, a: Act) -> Effect {
        self.commit(set);
        self.act(set, a)
    }

    fn act(&mut self, set: &mut Settings, a: Act) -> Effect {
        let n = set.items.len();
        match a {
            Act::None | Act::Title | Act::Thumb | Act::Grip(_) | Act::Edit(..) | Act::Slide(_) => return Effect::None,
            Act::Close => return Effect::Close,
            Act::Minimize => return Effect::Minimize,
            Act::Quit => return Effect::Quit,
            Act::Preview => return Effect::Preview,
            Act::Tab(i) => {
                (self.tab, self.open, self.scroll) = (i, None, 0.0);
                return Effect::None;
            }
            Act::Gear(i) => {
                let id = set.items.get(i).map(|x| x.id.clone());
                self.open = if self.open == id { None } else { id };
                return Effect::None;
            }
            Act::Autostart => {
                set.start_with_windows ^= true;
                return Effect::Autostart(set.start_with_windows);
            }
            Act::Reset => self.reset(set),
            Act::Item(i) if i < n => set.items[i].on ^= true,
            Act::DotColor(i, c) if i < n => set.items[i].color = Some(DOTS[c].into()),
            Act::Seconds(i, on) if i < n => set.items[i].value = on.then(|| "seconds".into()),
            Act::Up(i) => move_item(&mut set.items, i, i as i32 - 1),
            Act::Down(i) => move_item(&mut set.items, i, i as i32 + 2),
            Act::Remove(i) if i < n => {
                set.items.remove(i);
                self.open = None;
            }
            Act::Add(i) => self.add(set, &items::ALL[i]),
            Act::Theme(i) => set.theme = theme::ALL[i].name.into(),
            Act::Accent(i) => set.accent = ACCENTS[i].into(),
            Act::Blur => set.acrylic ^= true,
            Act::Position(i) => set.position = POSITIONS[i].into(),
            Act::DotsLabels(i) => set.dots_labels = DOTS_LABELS[i].into(),
            Act::Screen(i) => {
                let Some(m) = self.monitors.get(i) else { return Effect::None };
                let on = set.screen_mode(&m.device, m.portrait()) != "Off";
                set.set_screen_mode(
                    &m.device,
                    if on {
                        "Off"
                    } else if m.portrait() {
                        "Small"
                    } else {
                        "Full"
                    },
                );
            }
            Act::ScreenMode(i, k) => {
                let Some(m) = self.monitors.get(i) else { return Effect::None };
                set.set_screen_mode(&m.device, MODES[k]);
            }
            Act::HideFull => set.hide_on_fullscreen ^= true,
            Act::ClickThrough => set.click_through ^= true,
            Act::PrayerOn => match set.items.iter_mut().find(|i| i.kind == "prayer") {
                Some(p) => p.on ^= true,
                None => set.items.push(ItemConfig::new("prayer", "prayer")),
            },
            Act::Glow => set.prayer_glow ^= true,
            Act::Sound => {
                set.prayer_sound ^= true;
                if set.prayer_sound {
                    return Effect::Chime;
                }
            }
            Act::GlowColor(i) => set.glow_color = GLOWS[i].into(),
            Act::City(i) => set.city = cities::ALL[i].name.into(),
            Act::Adjust(i, d) => set.prayer_adjust_minutes[i] = (set.prayer_adjust_minutes[i] + d).clamp(-30, 30),
            Act::Visible => set.visible ^= true,
            Act::Rate(i) => set.refresh_ms = RATES[i],
            _ => return Effect::None, // an item that is gone
        }
        Effect::Changed
    }

    fn reset(&mut self, set: &mut Settings) {
        let f = Settings::fresh();
        match self.tab {
            0 | 1 => set.items = Settings::default_items(),
            2 => {
                *set = Settings {
                    theme: f.theme,
                    accent: f.accent,
                    size: f.size,
                    opacity_pct: f.opacity_pct,
                    roundness: f.roundness,
                    spacing: f.spacing,
                    position: f.position,
                    dots_labels: f.dots_labels,
                    acrylic: f.acrylic,
                    ..set.clone()
                }
            }
            3 => (set.screen_modes, set.hide_on_fullscreen, set.click_through) = (f.screen_modes, f.hide_on_fullscreen, f.click_through),
            4 => {
                *set = Settings {
                    prayer_glow: f.prayer_glow,
                    prayer_sound: f.prayer_sound,
                    glow_seconds: f.glow_seconds,
                    glow_color: f.glow_color,
                    prayer_adjust_minutes: f.prayer_adjust_minutes,
                    city: f.city,
                    ..set.clone()
                }
            }
            _ => (set.refresh_ms, set.visible) = (f.refresh_ms, true),
        }
    }

    fn add(&mut self, set: &mut Settings, def: &ItemDef) {
        if let Some(old) = set.items.iter_mut().find(|i| i.kind == def.kind).filter(|_| !def.multi) {
            old.on = true;
            return;
        }
        let mut id = def.kind.to_string();
        let mut n = 1;
        while set.items.iter().any(|i| i.id == id) {
            n += 1;
            id = format!("{}-{n}", def.kind);
        }
        set.items.push(ItemConfig::new(&id, def.kind));
        if def.opt != Opt::None && def.opt != Opt::Seconds {
            // show its options right away
            (self.tab, self.open, self.scroll) = (0, Some(id), f64::MAX);
        }
    }

    // -------------------------------------------------------------------------------------------- text boxes

    /// Gives a text box the keyboard.
    pub fn focus(&mut self, set: &mut Settings, i: usize, field: Field) {
        let Some(it) = set.items.get(i) else { return };
        if self.edit.as_ref().is_some_and(|e| e.id == it.id && e.field == field) {
            return;
        }
        let text: Vec<u16> = field_text(it, field).encode_utf16().collect();
        let id = it.id.clone();
        self.commit(set);
        self.edit = Some(Edit { id, field, saved: text.clone(), text, caret: 0, anchor: 0, scroll: 0.0, caret_on: true, undo: vec![], redo: vec![] });
    }

    /// Next (or previous) text box in the open options.
    pub fn focus_next(&mut self, set: &mut Settings, back: bool) {
        let Some(e) = &self.edit else { return };
        let Some(i) = set.items.iter().position(|x| x.id == e.id) else { return };
        let fields: &[Field] = match set.items[i].def().opt {
            Opt::Countdown | Opt::Text => &[Field::Name, Field::Value],
            Opt::Url => &[Field::Name, Field::Value, Field::Extra],
            _ => &[Field::Name],
        };
        let at = fields.iter().position(|f| *f == e.field).unwrap_or(0);
        let next = (at + if back { fields.len() - 1 } else { 1 }) % fields.len();
        self.focus(set, i, fields[next]);
    }

    /// Stores the text of the open text box and gives up the keyboard.
    pub fn commit(&mut self, set: &mut Settings) {
        let Some(e) = self.edit.take().filter(|e| e.text != e.saved) else { return };
        let Some(it) = set.items.iter_mut().find(|i| i.id == e.id) else { return };
        let s = String::from_utf16_lossy(&e.text);
        match e.field {
            Field::Name => it.label = (s != it.def().label).then_some(s),
            Field::Value => it.value = Some(s),
            Field::Extra => it.extra = Some(s),
        }
        self.unsaved = true;
    }
}

fn field_text(it: &ItemConfig, f: Field) -> String {
    match f {
        Field::Name => it.label().into(),
        Field::Value => it.value.clone().unwrap_or_default(),
        Field::Extra => it.extra.clone().unwrap_or_default(),
    }
}

impl Edit {
    pub fn selection(&self) -> std::ops::Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    pub fn selected(&self) -> String {
        String::from_utf16_lossy(&self.text[self.selection()])
    }

    /// Replaces the selection.
    pub fn insert(&mut self, s: &[u16]) {
        let r = self.selection();
        if r.is_empty() && s.is_empty() {
            return;
        }
        self.undo.push((self.text.clone(), self.caret));
        self.redo.clear();
        self.caret = r.start + s.len();
        self.anchor = self.caret;
        self.text.splice(r, s.iter().copied());
    }

    pub fn undo(&mut self, again: bool) {
        let (from, to) = if again { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some((text, caret)) = from.pop() {
            to.push((std::mem::replace(&mut self.text, text), self.caret));
            (self.caret, self.anchor) = (caret, caret);
        }
    }

    /// The position one character (or word) away.
    fn step(&self, forward: bool, word: bool) -> usize {
        let t = &self.text;
        let low = |c: &u16| (0xdc00..0xe000).contains(c); // second half of a surrogate pair
        let space = |c: u16| c == 0x20;
        let mut i = self.caret;
        if forward {
            if i < t.len() {
                i += 1;
            }
            while i < t.len() && low(&t[i]) {
                i += 1;
            }
            while word && i < t.len() && !(space(t[i - 1]) && !space(t[i])) {
                i += 1;
            }
        } else {
            i = i.saturating_sub(1);
            while i > 0 && low(&t[i]) {
                i -= 1;
            }
            while word && i > 0 && !(space(t[i - 1]) && !space(t[i])) {
                i -= 1;
            }
        }
        i
    }

    pub fn move_to(&mut self, at: usize, select: bool) {
        self.caret = at.min(self.text.len());
        if !select {
            self.anchor = self.caret;
        }
    }

    pub fn arrow(&mut self, forward: bool, word: bool, select: bool) {
        let r = self.selection();
        if !select && !r.is_empty() && !word {
            return self.move_to(if forward { r.end } else { r.start }, false);
        }
        self.move_to(self.step(forward, word), select);
    }

    pub fn delete(&mut self, forward: bool, word: bool) {
        if self.selection().is_empty() {
            self.anchor = self.step(forward, word);
        }
        self.insert(&[]);
    }

    pub fn select_all(&mut self) {
        (self.anchor, self.caret) = (0, self.text.len());
    }

    /// Selects the word at the caret (double click).
    pub fn select_word(&mut self) {
        let word = |c: &u16| char::from_u32(u32::from(*c)).is_none_or(char::is_alphanumeric);
        let at = self.caret.min(self.text.len());
        self.anchor = self.text[..at].iter().rposition(|c| !word(c)).map_or(0, |i| i + 1);
        self.caret = at + self.text[at..].iter().position(|c| !word(c)).unwrap_or(self.text.len() - at);
    }
}

/// The small grey text beside an item's name.
fn describe(it: &ItemConfig, def: &ItemDef, live: Live) -> String {
    let value = it.value.as_deref().filter(|v| !v.is_empty());
    match (it.kind.as_str(), live) {
        ("gpu1" | "gpu2", Live { gpus: Some(g), .. }) => {
            g.get(usize::from(it.kind == "gpu2")).map_or("not in this PC".into(), |a| a.name.replace("NVIDIA GeForce ", ""))
        }
        ("disks", Live { last: Some(s), .. }) if !s.disks.is_empty() => s.disks.iter().map(|d| d.0.as_str()).collect::<Vec<_>>().join(" "),
        ("text" | "countdown", _) => value.unwrap_or(def.desc).into(),
        _ => def.desc.into(),
    }
}

// ------------------------------------------------------------------------------------------------ the other pages

fn add_items(set: &Settings, accent: Color) -> Vec<Node> {
    let mut page = header("Add items", "Press + to put it on your bar. Items marked \"web\" read from the internet, only while they are on.");
    let mut groups: Vec<&str> = Vec::new();
    for d in &items::ALL {
        if !groups.contains(&d.group) {
            groups.push(d.group);
        }
    }
    for group in groups {
        page.push(section(group));
        let tiles = items::ALL.iter().enumerate().filter(|(_, d)| d.group == group).map(|(i, d)| {
            let used = !d.multi && set.has(d.kind);
            let sign = if used { bold("✓", WHITE, 11.0) } else { bold("+", WHITE, 14.0) };
            let head = dock(vec![
                border(vec![sign.center()]).w(19.0).h(19.0).radius(6.0).back(if used { RAISED } else { accent }).dock(Dock::Right),
                ellipse(7.0, Color::hex(d.color)).margin(0.0, 0.0, 6.0, 0.0).dock(Dock::Left),
                bold(d.name, INK, 12.5),
            ]);
            let desc = format!("{}{}", d.desc, if d.online { " · web" } else { "" });
            let tile = border(vec![column(vec![head, label(desc, DIM, 11.5).margin(0.0, 3.0, 0.0, 0.0).wrap()])])
                .h(66.0)
                .margin(4.0, 4.0, 4.0, 4.0)
                .pad(9.0, 7.0, 8.0, 6.0)
                .radius(11.0)
                .back(CARD)
                .line(LINE, Th::all(1.0));
            if used {
                tile
            } else {
                tile.click(Act::Add(i))
            }
        });
        page.push(node(Kind::Uniform(3), tiles.collect()).margin(-4.0, 0.0, -4.0, 0.0));
    }
    page
}

fn look(set: &Settings, accent: Color) -> Vec<Node> {
    let mut page = header("Look", "Make the bar yours.");
    let tiles = theme::ALL.iter().enumerate().map(|(i, t)| {
        let on = t.name == set.theme;
        let sample = column(vec![
            border(vec![]).w(70.0).h(12.0).radius(6.0).back(t.sep).margin(0.0, 0.0, 0.0, 5.0),
            label(t.name, t.value, 11.5).ha(Align::Center),
        ])
        .va(Align::Center);
        border(vec![sample])
            .h(50.0)
            .margin(4.0, 4.0, 4.0, 4.0)
            .radius(11.0)
            .back(t.back)
            .line(if on { accent } else { LINE }, Th::all(if on { 2.0 } else { 1.0 }))
            .click(Act::Theme(i))
    });
    page.push(node(Kind::Uniform(3), tiles.collect()).margin(-4.0, 0.0, -4.0, 0.0));
    page.push(section("Accent colour"));
    page.push(swatches(&ACCENTS, &set.accent, 22.0, Act::Accent));
    page.push(section("Shape"));
    page.push(card(vec![
        setting("Size", Some(slider(Slider::Size, set, "%")), None),
        setting("Opacity", Some(slider(Slider::Opacity, set, "%")), None),
        setting("Roundness", Some(slider(Slider::Roundness, set, "%")), None),
        setting("Spacing", Some(slider(Slider::Spacing, set, "")), None),
        setting("Glass blur", Some(toggle(set.acrylic, Act::Blur, accent)), None),
        setting(
            "Position",
            Some(segmented(&["Top left", "Top centre", "Top right", "Bottom"], index(&POSITIONS, &set.position), accent, Act::Position)),
            None,
        ),
        setting("Dots and labels", Some(segmented(&DOTS_LABELS, index(&DOTS_LABELS, &set.dots_labels), accent, Act::DotsLabels)), None),
    ]));
    page
}

fn prayer_page(set: &Settings, accent: Color) -> Vec<Node> {
    let mut page = header("Prayer", &format!("{}, Morocco. Worked out on this PC, no internet.", set.city));
    page.push(card(vec![
        setting("Show the next prayer on the bar", Some(toggle(set.has("prayer"), Act::PrayerOn, accent)), None),
        setting("Glow around the screens at prayer time", Some(toggle(set.prayer_glow, Act::Glow, accent)), None),
        setting("Play a soft chime", Some(toggle(set.prayer_sound, Act::Sound, accent)), None),
        setting("Glow lasts", Some(slider(Slider::Glow, set, " s")), None),
        setting("Glow colour", Some(segmented(&["Green gold", "Blue", "White"], index(&GLOWS, &set.glow_color), accent, Act::GlowColor)), None),
        setting("See it now", Some(button("Preview", Act::Preview, None)), None),
    ]));
    page.push(section("City"));
    let chips =
        cities::ALL.iter().enumerate().map(|(i, c)| button(c.name, Act::City(i), (c.name == set.city).then_some(accent)).margin(0.0, 0.0, 6.0, 6.0));
    page.push(node(Kind::Wrap, chips.collect()));
    page.push(section("Fine tune the minutes"));
    let today = prayer::day(cities::get(&set.city), dates::day_of(win::now_utc()), &set.prayer_adjust_minutes);
    let rows = (0..5).map(|k| {
        let v = set.prayer_adjust_minutes[k];
        let shown = if v == 0 { "0 min".into() } else { format!("{v:+} min") };
        let right = row(vec![
            button("−", Act::Adjust(k, -1), None),
            label(shown, INK, 12.0).w(56.0).text_align(Align::Center),
            button("+", Act::Adjust(k, 1), None),
        ]);
        setting(format!("{}   {}", prayer::NAMES[k], dates::hhmm(today[k] + prayer::offset(today[k]))), Some(right), None)
    });
    page.push(card(rows.collect()));
    page
}

fn general(set: &Settings, live: Live, accent: Color) -> Vec<Node> {
    let mut page = header("General", &format!("PerfBar {VERSION}"));
    let rate = Some(RATES.iter().position(|r| *r == set.refresh_ms).unwrap_or(0));
    page.push(card(vec![
        setting("Show the bar", Some(toggle(set.visible, Act::Visible, accent)), Some("Also: left-click the tray icon")),
        setting("Start with Windows", Some(toggle(set.start_with_windows, Act::Autostart, accent)), None),
        setting("Refresh every", Some(segmented(&["0.5 s", "1 s", "2 s"], rate, accent, Act::Rate)), None),
    ]));
    let Some(last) = live.last else { return page };
    let fact = |name: String, v: String| setting(name, Some(label(v, SOFT, 13.0)), None);
    page.push(section("Right now"));
    let mut rows = vec![fact("Memory".into(), format!("{} / {} GB", fixed(last.ram_used_gb, 1), fixed(last.ram_total_gb, 1)))];
    rows.extend(live.gpus.unwrap_or_default().iter().take(2).enumerate().map(|(i, g)| fact(format!("GPU {}", i + 1), g.name.clone())));
    rows.extend(last.tokens.map(|t| fact("All-time tokens".into(), n0(t))));
    page.push(card(rows));
    page.push(section("Nexa trades"));
    page.push(card(match &last.trades {
        None => vec![setting("Nexa Terminal v2 is not running", None, None)],
        Some(t) => t.lines().into_iter().map(|(n, v)| fact(n.into(), v)).collect(),
    }));
    page
}
