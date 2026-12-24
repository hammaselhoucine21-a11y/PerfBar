//! A small layout engine for the bar and the settings window. It follows the measure / arrange rules of WPF (in which the
//! first version was written), rounding to whole pixels included, so every element lands on the same pixel.

use crate::gfx::{self, Color, Gfx, Text, TextStyle, CLEAR};
use crate::panel::Act;

const INF: f64 = f64::INFINITY;

/// Left, top, right, bottom.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Th(pub f64, pub f64, pub f64, pub f64);

impl Th {
    pub const fn all(v: f64) -> Th {
        Th(v, v, v, v)
    }
    fn is_uniform(self) -> bool {
        self.0 == self.1 && self.1 == self.2 && self.2 == self.3
    }
    fn width(self) -> f64 {
        self.0 + self.2
    }
    fn height(self) -> f64 {
        self.1 + self.3
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Align {
    #[default]
    Stretch,
    /// left or top
    Start,
    Center,
    /// right or bottom
    End,
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Dock {
    #[default]
    Left,
    Top,
    Right,
    Bottom,
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Cursor {
    #[default]
    None,
    Hand,
    UpDown,
    Beam,
}

/// Caret and selection of the text box that has the keyboard (positions in UTF-16 units).
#[derive(Clone, Copy, Default)]
pub struct EditView {
    pub caret: u32,
    pub anchor: u32,
    pub caret_on: bool,
    /// how far the text is scrolled to the left
    pub scroll: f64,
}

pub struct TextNode {
    pub s: String,
    pub st: TextStyle,
    pub color: Color,
    pub align: Align,
    pub wrap: bool,
    /// Some = the content of a text box
    pub edit: Option<Option<EditView>>,
    pub text: Option<Text>,
    trimmed: bool,
}

pub enum Kind {
    Border {
        back: Option<Color>,
        line: Color,
        width: Th,
        pad: Th,
        radius: f64,
    },
    Stack {
        across: bool,
    },
    /// the last child fills the rest
    Dock,
    Grid,
    /// cells of equal size, this many in a row
    Uniform(usize),
    Wrap,
    Canvas,
    Text(TextNode),
    Ellipse(Color),
    Icon(&'static str, Color),
    Logo,
    Scroll(f64),
}

pub struct Node {
    pub kind: Kind,
    pub kids: Vec<Node>,
    margin: Th,
    w: Option<f64>,
    h: Option<f64>,
    min_w: f64,
    min_h: f64,
    ha: Align,
    va: Align,
    dock: Dock,
    pos: (f64, f64),
    pub opacity: f64,
    pub act: Act,
    pub cursor: Cursor,
    // results
    pub desired: (f64, f64),
    natural: (f64, f64),
    /// place inside the parent
    pub x: f64,
    pub y: f64,
    pub rw: f64,
    pub rh: f64,
    clip: Option<(f64, f64)>,
}

/// What lies under the mouse.
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Hit {
    pub act: Act,
    pub cursor: Cursor,
}

/// Pixel rounding at a display scale; None = no rounding (the README pictures).
pub type Round = Option<f64>;

fn round(v: f64, r: Round) -> f64 {
    match r {
        Some(s) if v.is_finite() => (v * s).round_ties_even() / s,
        _ => v,
    }
}

fn round_th(t: Th, r: Round) -> Th {
    Th(round(t.0, r), round(t.1, r), round(t.2, r), round(t.3, r))
}

// ------------------------------------------------------------------------------------------------ building

pub fn node(kind: Kind, kids: Vec<Node>) -> Node {
    Node {
        kind,
        kids,
        margin: Th::default(),
        w: None,
        h: None,
        min_w: 0.0,
        min_h: 0.0,
        ha: Align::Stretch,
        va: Align::Stretch,
        dock: Dock::Left,
        pos: (0.0, 0.0),
        opacity: 1.0,
        act: Act::None,
        cursor: Cursor::None,
        desired: (0.0, 0.0),
        natural: (0.0, 0.0),
        x: 0.0,
        y: 0.0,
        rw: 0.0,
        rh: 0.0,
        clip: None,
    }
}

pub fn border(kids: Vec<Node>) -> Node {
    node(Kind::Border { back: None, line: CLEAR, width: Th::default(), pad: Th::default(), radius: 0.0 }, kids)
}
pub fn row(kids: Vec<Node>) -> Node {
    node(Kind::Stack { across: true }, kids)
}
pub fn column(kids: Vec<Node>) -> Node {
    node(Kind::Stack { across: false }, kids)
}
pub fn dock(kids: Vec<Node>) -> Node {
    node(Kind::Dock, kids)
}
pub fn ellipse(size: f64, c: Color) -> Node {
    node(Kind::Ellipse(c), vec![]).w(size).h(size)
}
pub fn text(s: impl Into<String>, c: Color, size: f64, bold: bool) -> Node {
    let t = TextNode {
        s: s.into(),
        st: TextStyle { size, bold, rtl: false },
        color: c,
        align: Align::Start,
        wrap: false,
        edit: None,
        text: None,
        trimmed: false,
    };
    node(Kind::Text(t), vec![]).va(Align::Center)
}

impl Node {
    pub fn margin(mut self, l: f64, t: f64, r: f64, b: f64) -> Node {
        self.margin = Th(l, t, r, b);
        self
    }
    pub fn w(mut self, v: f64) -> Node {
        self.w = Some(v);
        self
    }
    pub fn h(mut self, v: f64) -> Node {
        self.h = Some(v);
        self
    }
    pub fn min_w(mut self, v: f64) -> Node {
        self.min_w = v;
        self
    }
    pub fn min_h(mut self, v: f64) -> Node {
        self.min_h = v;
        self
    }
    pub fn ha(mut self, a: Align) -> Node {
        self.ha = a;
        self
    }
    pub fn va(mut self, a: Align) -> Node {
        self.va = a;
        self
    }
    pub fn center(self) -> Node {
        self.ha(Align::Center).va(Align::Center)
    }
    pub fn dock(mut self, d: Dock) -> Node {
        self.dock = d;
        self
    }
    /// Place on a canvas.
    pub fn at(mut self, x: f64, y: f64) -> Node {
        self.pos = (x, y);
        self
    }
    pub fn opacity(mut self, o: f64) -> Node {
        self.opacity = o;
        self
    }
    pub fn act(mut self, a: Act, c: Cursor) -> Node {
        self.act = a;
        self.cursor = c;
        self
    }
    /// Reacts to a click, with a hand cursor.
    pub fn click(self, a: Act) -> Node {
        self.act(a, Cursor::Hand)
    }
    pub fn back(mut self, c: Color) -> Node {
        if let Kind::Border { back, .. } = &mut self.kind {
            *back = Some(c);
        }
        self
    }
    pub fn line(mut self, c: Color, w: Th) -> Node {
        if let Kind::Border { line, width, .. } = &mut self.kind {
            (*line, *width) = (c, w);
        }
        self
    }
    pub fn pad(mut self, l: f64, t: f64, r: f64, b: f64) -> Node {
        if let Kind::Border { pad, .. } = &mut self.kind {
            *pad = Th(l, t, r, b);
        }
        self
    }
    pub fn radius(mut self, r: f64) -> Node {
        if let Kind::Border { radius, .. } = &mut self.kind {
            *radius = r;
        }
        self
    }
    fn edit_text(mut self, f: impl FnOnce(&mut TextNode)) -> Node {
        if let Kind::Text(t) = &mut self.kind {
            f(t);
        }
        self
    }
    pub fn wrap(self) -> Node {
        self.edit_text(|t| t.wrap = true)
    }
    pub fn text_align(self, a: Align) -> Node {
        self.edit_text(|t| t.align = a)
    }
    pub fn rtl(self) -> Node {
        self.edit_text(|t| t.st.rtl = true)
    }
    pub fn editable(self, v: Option<EditView>) -> Node {
        self.edit_text(|t| t.edit = Some(v))
    }

    // -------------------------------------------------------------------------------------------- layout

    fn min_max(&self, r: Round) -> ((f64, f64), (f64, f64)) {
        let one = |size: Option<f64>, min: f64| match size {
            Some(v) => (round(v.max(min), r), round(v.max(min), r)),
            None => (round(min, r), INF),
        };
        (one(self.w, self.min_w), one(self.h, self.min_h))
    }

    pub fn measure(&mut self, g: &Gfx, avail: (f64, f64), r: Round) {
        let mw = round(self.margin.width(), r);
        let mh = round(self.margin.height(), r);
        let ((min_w, max_w), (min_h, max_h)) = self.min_max(r);
        let inner = (round((avail.0 - mw).max(0.0).min(max_w).max(min_w), r), round((avail.1 - mh).max(0.0).min(max_h).max(min_h), r));
        let d = self.measure_content(g, inner, r);
        let d = (d.0.max(min_w), d.1.max(min_h));
        self.natural = d;
        let fit = |d: f64, max: f64, m: f64, avail: f64| round((d.min(max) + m).min(avail), r).max(0.0);
        self.desired = (fit(d.0, max_w, mw, avail.0), fit(d.1, max_h, mh, avail.1));
    }

    fn measure_content(&mut self, g: &Gfx, a: (f64, f64), r: Round) -> (f64, f64) {
        let kids = &mut self.kids;
        match &mut self.kind {
            Kind::Border { width, pad, .. } => {
                let b = round_th(*width, r);
                let (ew, eh) = (b.width() + pad.width(), b.height() + pad.height());
                let (mut w, mut h) = (0.0, 0.0);
                for k in kids {
                    k.measure(g, ((a.0 - ew).max(0.0), (a.1 - eh).max(0.0)), r);
                    (w, h) = k.desired;
                }
                (w + ew, h + eh)
            }
            Kind::Stack { across } => {
                let across = *across;
                let (mut along, mut other) = (0.0, 0.0f64);
                for k in kids {
                    k.measure(g, if across { (INF, a.1) } else { (a.0, INF) }, r);
                    let (l, o) = if across { k.desired } else { (k.desired.1, k.desired.0) };
                    along += l;
                    other = other.max(o);
                }
                if across {
                    (along, other)
                } else {
                    (other, along)
                }
            }
            Kind::Dock => {
                let (mut w, mut h, mut used_w, mut used_h) = (0.0f64, 0.0f64, 0.0, 0.0);
                for k in kids {
                    k.measure(g, ((a.0 - used_w).max(0.0), (a.1 - used_h).max(0.0)), r);
                    if matches!(k.dock, Dock::Left | Dock::Right) {
                        h = h.max(used_h + k.desired.1);
                        used_w += k.desired.0;
                    } else {
                        w = w.max(used_w + k.desired.0);
                        used_h += k.desired.1;
                    }
                }
                (w.max(used_w), h.max(used_h))
            }
            Kind::Grid => kids.iter_mut().fold((0.0, 0.0), |m: (f64, f64), k| {
                k.measure(g, a, r);
                (m.0.max(k.desired.0), m.1.max(k.desired.1))
            }),
            Kind::Uniform(cols) => {
                let rows = kids.len().div_ceil(*cols).max(1) as f64;
                let cols = *cols as f64;
                let m = kids.iter_mut().fold((0.0, 0.0), |m: (f64, f64), k| {
                    k.measure(g, (a.0 / cols, a.1 / rows), r);
                    (m.0.max(k.desired.0), m.1.max(k.desired.1))
                });
                (m.0 * cols, m.1 * rows)
            }
            Kind::Wrap => {
                let (mut w, mut h, mut line_w, mut line_h) = (0.0f64, 0.0, 0.0f64, 0.0f64);
                for k in kids {
                    k.measure(g, a, r);
                    if line_w + k.desired.0 > a.0 + 1e-6 {
                        w = w.max(line_w);
                        h += line_h;
                        (line_w, line_h) = (0.0, 0.0);
                    }
                    line_w += k.desired.0;
                    line_h = line_h.max(k.desired.1);
                }
                (w.max(line_w), h + line_h)
            }
            Kind::Canvas => {
                kids.iter_mut().for_each(|k| k.measure(g, (INF, INF), r));
                (0.0, 0.0)
            }
            Kind::Text(t) => {
                t.text = g.text(&t.s, t.st, t.wrap.then_some(a.0.min(100_000.0)));
                let (w, h) = t.text.as_ref().map_or((0.0, 0.0), |x| (x.width, x.height));
                t.trimmed = !t.wrap && t.edit.is_none() && w > a.0 + 0.01;
                (if t.trimmed { a.0 } else { w }, h)
            }
            Kind::Ellipse(_) | Kind::Icon(..) | Kind::Logo => (0.0, 0.0),
            Kind::Scroll(_) => {
                // the slim scroll bar takes 6 DIPs, only when the page does not fit
                let Some(k) = kids.first_mut() else { return (0.0, 0.0) };
                k.measure(g, (a.0, INF), r);
                if k.desired.1 > a.1 + 1e-6 {
                    k.measure(g, ((a.0 - SCROLL_BAR).max(0.0), INF), r);
                }
                (k.desired.0.min(a.0), k.desired.1.min(a.1))
            }
        }
    }

    pub fn arrange(&mut self, x: f64, y: f64, w: f64, h: f64, r: Round) {
        let mw = round(self.margin.width(), r);
        let mh = round(self.margin.height(), r);
        let (cw, ch) = ((w - mw).max(0.0), (h - mh).max(0.0));
        let ((_, max_w), (_, max_h)) = self.min_max(r);
        let mut clip = false;
        let mut size = |client: f64, natural: f64, a: Align, max: f64| {
            let mut s = client;
            if s < natural - 1e-6 {
                clip = true;
                s = natural;
            }
            if a != Align::Stretch {
                s = natural;
            }
            round(s.min(natural.max(max)), r)
        };
        self.rw = size(cw, self.natural.0, self.ha, max_w);
        self.rh = size(ch, self.natural.1, self.va, max_h);
        let offset = |client: f64, ink: f64, a: Align| match a {
            Align::Center => (client - ink) * 0.5,
            Align::Stretch if ink <= client => (client - ink) * 0.5,
            Align::End => client - ink,
            _ => 0.0,
        };
        let (iw, ih) = (self.rw.min(max_w), self.rh.min(max_h));
        self.x = round(x + self.margin.0 + offset(cw, iw, self.ha), r);
        self.y = round(y + self.margin.1 + offset(ch, ih, self.va), r);
        self.clip = clip.then_some((cw, ch));
        self.arrange_content(r);
    }

    fn arrange_content(&mut self, r: Round) {
        let (w, h) = (self.rw, self.rh);
        let kids = &mut self.kids;
        match &mut self.kind {
            Kind::Border { width, pad, .. } => {
                let b = round_th(*width, r);
                for k in kids {
                    k.arrange(b.0 + pad.0, b.1 + pad.1, (w - b.width() - pad.width()).max(0.0), (h - b.height() - pad.height()).max(0.0), r);
                }
            }
            Kind::Stack { across } => {
                let mut at = 0.0;
                for k in kids {
                    let (dw, dh) = k.desired;
                    if *across {
                        k.arrange(at, 0.0, dw, h.max(dh), r);
                        at += dw;
                    } else {
                        k.arrange(0.0, at, w.max(dw), dh, r);
                        at += dh;
                    }
                }
            }
            Kind::Dock => {
                let (mut left, mut top, mut right, mut bottom) = (0.0, 0.0, 0.0, 0.0);
                let n = kids.len();
                for (i, k) in kids.iter_mut().enumerate() {
                    let (dw, dh) = k.desired;
                    let mut at = (left, top, (w - left - right).max(0.0), (h - top - bottom).max(0.0));
                    if i + 1 < n {
                        match k.dock {
                            Dock::Left => {
                                left += dw;
                                at.2 = dw;
                            }
                            Dock::Right => {
                                right += dw;
                                at.0 = (w - right).max(0.0);
                                at.2 = dw;
                            }
                            Dock::Top => {
                                top += dh;
                                at.3 = dh;
                            }
                            Dock::Bottom => {
                                bottom += dh;
                                at.1 = (h - bottom).max(0.0);
                                at.3 = dh;
                            }
                        }
                    }
                    k.arrange(at.0, at.1, at.2, at.3, r);
                }
            }
            Kind::Grid => kids.iter_mut().for_each(|k| k.arrange(0.0, 0.0, w, h, r)),
            Kind::Uniform(cols) => {
                let rows = kids.len().div_ceil(*cols).max(1) as f64;
                let (cw, ch) = (w / *cols as f64, h / rows);
                for (i, k) in kids.iter_mut().enumerate() {
                    k.arrange((i % *cols) as f64 * cw, (i / *cols) as f64 * ch, cw, ch, r);
                }
            }
            Kind::Wrap => {
                let mut i = 0;
                let mut y = 0.0;
                while i < kids.len() {
                    let (mut end, mut line_w, mut line_h) = (i, 0.0, 0.0f64);
                    while end < kids.len() && (end == i || line_w + kids[end].desired.0 <= w + 1e-6) {
                        line_w += kids[end].desired.0;
                        line_h = line_h.max(kids[end].desired.1);
                        end += 1;
                    }
                    let mut x = 0.0;
                    for k in &mut kids[i..end] {
                        let dw = k.desired.0;
                        k.arrange(x, y, dw, line_h, r);
                        x += dw;
                    }
                    y += line_h;
                    i = end;
                }
            }
            Kind::Canvas => {
                for k in kids {
                    let (dw, dh) = k.desired;
                    k.arrange(k.pos.0, k.pos.1, dw, dh, r);
                }
            }
            Kind::Text(t) => {
                if let (true, Some(x)) = (t.trimmed, &t.text) {
                    gfx::with(|g| g.trim(x, t.st, w));
                }
            }
            Kind::Scroll(offset) => {
                let Some(k) = kids.first_mut() else { return };
                *offset = offset.min(k.desired.1 - h).max(0.0);
                let bar = if k.desired.1 > h + 1e-6 { SCROLL_BAR } else { 0.0 };
                let (dw, dh) = k.desired;
                k.arrange(0.0, -*offset, (w - bar).max(dw), h.max(dh), r);
            }
            Kind::Ellipse(_) | Kind::Icon(..) | Kind::Logo => {}
        }
    }

    // -------------------------------------------------------------------------------------------- drawing

    /// `hot` = the action under the mouse (that element is drawn a little fainter).
    pub fn draw(&self, g: &Gfx, ox: f64, oy: f64, r: Round, hot: Act) {
        let (x, y) = (ox + self.x, oy + self.y);
        let hovered = self.cursor == Cursor::Hand && self.act != Act::None && self.act == hot && !self.act.is_slider();
        let opacity = self.opacity * if hovered { 0.85 } else { 1.0 };
        g.faded(opacity, || match self.clip {
            Some((w, h)) => g.clipped(x, y, w, h, || self.draw_content(g, x, y, r, hot)),
            None => self.draw_content(g, x, y, r, hot),
        });
    }

    fn draw_content(&self, g: &Gfx, x: f64, y: f64, r: Round, hot: Act) {
        let (w, h) = (self.rw, self.rh);
        // the edges of shapes on whole pixels
        let edges = |v: f64, len: f64| match g.snap.get() {
            Some(s) => (round(v, Some(s)), round(v + len, Some(s)) - round(v, Some(s))),
            None => (v, len),
        };
        match &self.kind {
            Kind::Border { back, line, width, radius, .. } => {
                let ((x, w), (y, h)) = (edges(x, w), edges(y, h));
                let b = round_th(*width, r);
                if let Some(c) = back.filter(|c| c.a() > 0) {
                    g.fill_round(x + b.0, y + b.1, w - b.width(), h - b.height(), (radius - b.0 / 2.0).max(0.0), c);
                }
                if line.a() > 0 && b != Th::default() {
                    if b.is_uniform() {
                        g.stroke_round(x + b.0 / 2.0, y + b.0 / 2.0, w - b.0, h - b.0, *radius, b.0, *line);
                    } else {
                        g.fill_rect(x, y, w, b.1, *line);
                        g.fill_rect(x, y + h - b.3, w, b.3, *line);
                        g.fill_rect(x, y, b.0, h, *line);
                        g.fill_rect(x + w - b.2, y, b.2, h, *line);
                    }
                }
            }
            Kind::Text(t) => self.draw_text(g, t, x, y),
            Kind::Ellipse(c) => {
                let ((x, w), (y, h)) = (edges(x, w), edges(y, h));
                g.fill_ellipse(x, y, w, h, *c);
            }
            // 24 x 24 icons are drawn at 65 % around their middle
            Kind::Icon(data, c) => g.stroke_path(data, x + 4.2, y + 4.2, 0.65, 1.8, *c),
            Kind::Logo => g.transformed(x, y, w / 32.0, || {
                g.fill_ellipse(0.0, 0.0, 32.0, 32.0, Color(0xff2f_323b));
                for (i, (c, h)) in [(0xff4d_abf7, 11.0), (0xff69_db7c, 17.0), (0xffff_d43b, 8.0)].into_iter().enumerate() {
                    g.fill_round(7.5 + i as f64 * 6.5, 24.0 - h, 4.0, h, 1.0, Color(c));
                }
            }),
            Kind::Scroll(_) => {
                g.clipped(x, y, w, h, || self.kids.iter().for_each(|k| k.draw(g, x, y, r, hot)));
                if let Some((ty, th)) = self.thumb() {
                    g.fill_round(x + w - SCROLL_BAR, round(y + ty, r), SCROLL_BAR, round(th, r), 3.0, Color(0x40ff_ffff));
                }
                return;
            }
            _ => {}
        }
        self.kids.iter().for_each(|k| k.draw(g, x, y, r, hot));
    }

    fn draw_text(&self, g: &Gfx, t: &TextNode, x: f64, y: f64) {
        let Some(text) = &t.text else { return };
        if let Some(edit) = t.edit {
            let e = edit.unwrap_or_default();
            return g.clipped(x - 2.0, y, self.rw + 4.0, self.rh, || {
                let left = x - e.scroll;
                if e.caret != e.anchor {
                    let (a, b) = (caret_x(text, e.caret.min(e.anchor)), caret_x(text, e.caret.max(e.anchor)));
                    g.fill_rect(left + a.min(b), y, (b - a).abs(), self.rh, Color(0x6600_78d7));
                }
                g.draw_text(left, y + 0.1, text, t.color); // WPF's text box puts the line on the lower pixel here
                if e.caret_on {
                    g.fill_rect((left + caret_x(text, e.caret)).round(), y, 1.0, self.rh, t.color);
                }
            });
        }
        let free = self.rw - text.width;
        let shift = match t.align {
            Align::Center if !t.trimmed => free / 2.0,
            Align::End if !t.trimmed => free,
            _ => 0.0,
        };
        g.draw_text(x + shift, y, text, t.color);
    }

    // -------------------------------------------------------------------------------------------- questions

    /// Top and height of the scroll thumb inside a scroll area; None when everything fits.
    pub fn thumb(&self) -> Option<(f64, f64)> {
        let (Kind::Scroll(offset), Some(k)) = (&self.kind, self.kids.first()) else { return None };
        let range = k.desired.1 - self.rh;
        if range <= 1e-6 {
            return None;
        }
        let len = (self.rh * self.rh / k.desired.1).max(8.5).min(self.rh);
        Some(((self.rh - len) * offset / range, len))
    }

    /// What is at a point (in the parent's coordinates).
    pub fn hit(&self, px: f64, py: f64) -> Option<Hit> {
        let (x, y) = (px - self.x, py - self.y);
        let inside = x >= 0.0 && y >= 0.0 && x < self.rw && y < self.rh;
        let clips = self.clip.is_some() || matches!(self.kind, Kind::Scroll(_));
        if clips && !inside {
            return None;
        }
        let own = Hit { act: self.act, cursor: self.cursor };
        if let Kind::Scroll(_) = self.kind {
            if x >= self.rw - SCROLL_BAR && self.thumb().is_some_and(|(t, h)| y >= t && y < t + h) {
                return Some(Hit { act: Act::Thumb, cursor: Cursor::None });
            }
        }
        for k in self.kids.iter().rev() {
            if let Some(h) = k.hit(x, y) {
                return Some(if h.act == Act::None { own } else { h });
            }
        }
        let solid = match &self.kind {
            Kind::Border { back, .. } => back.is_some(),
            Kind::Text(_) | Kind::Ellipse(_) | Kind::Logo => true,
            Kind::Canvas => self.act != Act::None,
            _ => false,
        };
        (solid && inside).then_some(own)
    }

    /// The first element that passes the test, with its absolute place.
    pub fn find(&self, ox: f64, oy: f64, test: &dyn Fn(&Node) -> bool) -> Option<(&Node, f64, f64)> {
        let (x, y) = (ox + self.x, oy + self.y);
        if test(self) {
            return Some((self, x, y));
        }
        self.kids.iter().find_map(|k| k.find(x, y, test))
    }

    /// Calls `f` for every element.
    pub fn walk(&self, f: &mut dyn FnMut(&Node)) {
        f(self);
        self.kids.iter().for_each(|k| k.walk(f));
    }
}

pub const SCROLL_BAR: f64 = 6.0;

/// Where the caret stands before a character, from the start of the text.
pub fn caret_x(t: &Text, pos: u32) -> f64 {
    let (mut x, mut y) = (0.0, 0.0);
    let mut m = Default::default();
    unsafe {
        let _ = t.layout.HitTestTextPosition(pos, false, &mut x, &mut y, &mut m);
    }
    f64::from(x)
}

/// The caret position nearest to a point in the text.
pub fn caret_at(t: &Text, x: f64) -> u32 {
    let (mut trailing, mut inside) = Default::default();
    let mut m = windows::Win32::Graphics::DirectWrite::DWRITE_HIT_TEST_METRICS::default();
    unsafe {
        let _ = t.layout.HitTestPoint(x as f32, 1.0, &mut trailing, &mut inside, &mut m);
    }
    m.textPosition + if trailing.as_bool() { m.length } else { 0 }
}
