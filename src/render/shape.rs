//! Decorations: a vector shape round one part of the ticket, or one round several parts at once.
//! Three kinds: one made here from its sides, the radius of its corners and the depth of its points;
//! plain drawings, which like it are a line or all black; and frames, which are finished drawings.
//! All of them keep their proportions and the text gets smaller to fit, except the rectangle.
//! Where they come from is in `assets/pictures/CREDITS.md`.

use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};

use super::svg;
use crate::protocol::Bitmap;

/// One per line: id, name, kind, size of the page, the part of it that is free for text, where it is
/// cut to be stretched, and the drawing (two halves for one that is cut).
const TABLE: &str = include_str!("../../assets/pictures/shapes.tsv");

/// A shape: one of the table, by its place in it, or one made from its measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    Table(u8),
    Made(Form),
}

impl Default for Shape {
    fn default() -> Self {
        Shape::Made(Form { sides: 4, radius: 0, depth: 0 })
    }
}

/// The measures of a shape made here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Form {
    /// 3 to [`Form::MOST_SIDES`]; with a depth, as many points.
    pub sides: u8,
    /// Of the corners, in half millimetres, or [`Form::ROUND`] for as much as there is room for.
    pub radius: u8,
    /// How far the sides go in, in hundredths: 0 is a polygon, and more is a star.
    pub depth: u8,
}

impl Form {
    pub const LEAST_SIDES: u8 = 3;
    pub const MOST_SIDES: u8 = 24;
    pub const MOST_RADIUS: u8 = 20;
    pub const ROUND: u8 = 255;
    pub const MOST_DEPTH: u8 = 80;

    /// The same with every measure inside its limits.
    pub fn tame(self) -> Form {
        Form {
            sides: self.sides.clamp(Form::LEAST_SIDES, Form::MOST_SIDES),
            radius: if self.radius > Form::MOST_RADIUS { Form::ROUND } else { self.radius },
            depth: self.depth.min(Form::MOST_DEPTH),
        }
    }

    /// A rectangle: the only shape that is stretched one way and not the other.
    pub fn is_box(self) -> bool {
        self.sides == 4 && self.depth == 0
    }

    /// The radius in dots.
    fn dots(self) -> f32 {
        if self.radius == Form::ROUND { 1e6 } else { f32::from(self.radius) * super::DOTS_PER_MM as f32 / 2.0 }
    }
}

/// The made shapes that have a button of their own: id, name, sides, radius and depth.
const MADE: [(&str, &str, u8, u8, u8); 8] = [
    ("rectangle", "Rectangle", 4, 0, 0),
    ("rounded-rectangle", "Rounded rectangle", 4, 6, 0),
    ("circle", "Circle", 12, Form::ROUND, 0),
    ("triangle", "Triangle", 3, 0, 0),
    ("pentagon", "Pentagon", 5, 0, 0),
    ("hexagon", "Hexagon", 6, 0, 0),
    ("star", "Star", 5, 0, 40),
    ("wavy-seal", "Wavy seal", 14, Form::ROUND, 15),
];

/// How the outline is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Line {
    #[default]
    Solid,
    Dashed,
    DashDot,
    None,
}

impl Line {
    pub const ALL: [Line; 4] = [Line::Solid, Line::Dashed, Line::DashDot, Line::None];

    pub fn id(self) -> &'static str {
        ["solid", "dashed", "dash-dot", "none"][self as usize]
    }

    pub fn label(self) -> &'static str {
        ["Solid", "Dashed", "Dash-dot", "None"][self as usize]
    }

    pub fn by_id(id: &str) -> Option<Line> {
        Line::ALL.into_iter().find(|l| l.id() == id.trim().to_ascii_lowercase())
    }
}

/// How big a shape is in its part of the ticket.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    /// Round its text.
    #[default]
    Auto,
    /// As big as its part has room for.
    Largest,
    /// Dots across and down. Only a rectangle looks at the second.
    Fixed(u16, u16),
}

/// The room a decoration has: the rows, and whether they are the fixed height of its part.
#[derive(Clone, Copy, Debug)]
pub(super) struct Space {
    pub limit: usize,
    pub locked: bool,
}

/// One decoration. Parts of the ticket with the same `id` are inside the same one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deco {
    pub id: u32,
    pub shape: Shape,
    /// Black, with the text in white. Otherwise only the outline.
    pub filled: bool,
    /// The outline, in dots.
    pub thick: u8,
    pub line: Line,
    /// How long the dashes are, in hundredths of the usual.
    pub scale: u8,
    pub size: Size,
}

pub const LEAST_SCALE: u8 = 25;
pub const MOST_SCALE: u8 = 200;
/// The smallest a shape is made, in dots.
pub const LEAST_WIDE: u16 = 32;

impl Deco {
    pub fn new(id: u32, shape: Shape) -> Deco {
        Deco { id, shape, filled: false, thick: USUAL_THICK, line: Line::Solid, scale: 100, size: shape.usual_size() }
    }

    /// What is behind the text is black.
    pub fn dark(&self) -> bool {
        if let Shape::Table(_) = self.shape {
            if let Art::Frame { dark, .. } = self.shape.def().art {
                return dark;
            }
        }
        self.filled
    }

    /// The same look on another shape. A rectangle fills its part, and the others go round their text.
    pub fn with_shape(self, shape: Shape) -> Deco {
        let keep = matches!(self.size, Size::Fixed(..)) || self.shape.is_box() == shape.is_box();
        Deco { shape, size: if keep { self.size } else { shape.usual_size() }, ..self }
    }

    /// Its shape, line and size in one word for a saved label; what is usual is left out. No commas.
    pub fn code(&self) -> String {
        let mut out = self.shape.code();
        if self.line != Line::Solid {
            out += &format!(";line={}", self.line.id());
        }
        if self.scale != 100 {
            out += &format!(";scale={}", self.scale);
        }
        match self.size {
            size if size == self.shape.usual_size() => {}
            Size::Auto => out += ";size=auto",
            Size::Largest => out += ";size=largest",
            Size::Fixed(w, h) => out += &format!(";size={w}x{h}"),
        }
        out
    }

    /// The decoration [`Deco::code`] wrote.
    pub fn read(id: u32, code: &str, filled: bool, thick: u8) -> Option<Deco> {
        let mut parts = code.split(';');
        let mut d = Deco { filled, thick: thick.clamp(MIN_THICK, MAX_THICK), ..Deco::new(id, Shape::by_id(parts.next()?)?) };
        for (key, value) in parts.filter_map(|p| p.split_once('=')) {
            match key {
                "line" => d.line = Line::by_id(value)?,
                "scale" => d.scale = value.parse::<u8>().ok()?.clamp(LEAST_SCALE, MOST_SCALE),
                "size" => {
                    d.size = match value {
                        "auto" => Size::Auto,
                        "largest" => Size::Largest,
                        _ => {
                            let (w, h) = value.split_once('x')?;
                            Size::Fixed(w.parse::<u16>().ok()?.clamp(LEAST_WIDE, 1200), h.parse::<u16>().ok()?.clamp(LEAST_WIDE, 1200))
                        }
                    }
                }
                _ => {}
            }
        }
        Some(d)
    }

    /// Change it as a client asked: `key=value` with the sides, radius_mm, depth, line, line_mm,
    /// line_scale, width_mm and height_mm, one after the other with `;` between.
    pub fn apply(&mut self, said: &str) -> Result<(), String> {
        let dots = super::DOTS_PER_MM as f32;
        let (mut wide, mut tall) = (None, None);
        for (key, value) in said.split(';').filter_map(|p| p.split_once('=')) {
            let (key, value) = (key.trim(), value.trim());
            let number = |from: f32, to: f32| value.parse::<f32>().ok().filter(|n| (from..=to).contains(n)).ok_or_else(|| format!("'{key}' of the shape goes from {from} to {to}"));
            if let "sides" | "radius_mm" | "depth" = key {
                let Shape::Made(mut form) = self.shape else {
                    return Err(format!("'{key}' is only for {}", MADE.map(|m| m.0).join(", ")));
                };
                match key {
                    "sides" => form.sides = number(3.0, 24.0)? as u8,
                    "radius_mm" if value == "round" => form.radius = Form::ROUND,
                    "radius_mm" => form.radius = (number(0.0, 10.0)? * 2.0).round() as u8,
                    _ => form.depth = number(0.0, 80.0)? as u8,
                }
                *self = self.with_shape(Shape::Made(form));
                continue;
            }
            match key {
                "line" => self.line = Line::by_id(value).ok_or_else(|| format!("unknown line '{value}' (use {})", Line::ALL.map(Line::id).join(", ")))?,
                "line_mm" => self.thick = (number(0.125, 1.5)? * dots).round() as u8,
                "line_scale" => self.scale = number(25.0, 200.0)? as u8,
                "width_mm" => wide = Some((number(4.0, 150.0)? * dots).round() as u16),
                "height_mm" => tall = Some((number(4.0, 150.0)? * dots).round() as u16),
                _ => return Err(format!("a shape has no '{key}'")),
            }
        }
        if let Some(w) = wide.or(tall) {
            let across = if wide.is_none() && !self.shape.is_box() { (f32::from(w) * self.shape.ratio(f32::from(w))).round() as u16 } else { w };
            self.size = Size::Fixed(across, tall.unwrap_or(w));
        }
        Ok(())
    }
}

pub const MIN_THICK: u8 = 1;
pub const MAX_THICK: u8 = 12;
pub const USUAL_THICK: u8 = 4;

enum Art {
    /// The ends keep their drawing; the middle, `x` across, has straight edges at `y`.
    Cut { left: &'static str, right: &'static str, x: f32, y: (f32, f32) },
    /// Stretched as a whole.
    Whole(&'static str),
    Frame { body: &'static str, dark: bool },
}

struct Def {
    id: &'static str,
    label: &'static str,
    w: f32,
    h: f32,
    /// The box for the text, in parts of the page: left, top, width, height.
    free: [f32; 4],
    art: Art,
}

fn defs() -> &'static [Def] {
    static DEFS: OnceLock<Vec<Def>> = OnceLock::new();
    DEFS.get_or_init(|| TABLE.lines().filter_map(read).collect())
}

fn numbers<const N: usize>(text: &str) -> Option<[f32; N]> {
    let list: Vec<f32> = text.split(' ').filter_map(|n| n.parse().ok()).collect();
    list.try_into().ok()
}

fn read(line: &'static str) -> Option<Def> {
    let part: Vec<&'static str> = line.split('\t').collect();
    let [id, label, kind, size, free, cut, body, right] = part[..] else { return None };
    let [w, h] = numbers(size)?;
    let art = match kind {
        "middle" => {
            let [x, y0, y1] = numbers(cut)?;
            Art::Cut { left: body, right, x, y: (y0, y1) }
        }
        "whole" => Art::Whole(body),
        _ => Art::Frame { body, dark: kind == "dark" },
    };
    Some(Def { id, label, w, h, free: numbers(free)?, art })
}

/// The shapes of the first versions, and the one that takes the place of each in a saved label.
const OLD: [(&str, &str); 6] = [
    ("heart", "puffy-flower"),
    ("oval", "braided-oval"),
    ("box", "rectangle"),
    ("bubble", "sun"),
    ("ribbon", "chevron"),
    ("cloud", "puffy-flower"),
];

impl Shape {
    /// The made ones that have a button, and then the table.
    pub fn all() -> impl Iterator<Item = Shape> {
        MADE.into_iter().map(|(_, _, sides, radius, depth)| Shape::Made(Form { sides, radius, depth })).chain((0..defs().len()).map(|i| Shape::Table(i as u8)))
    }

    /// Its line of the table; the made ones have none, and never ask.
    fn def(self) -> &'static Def {
        match self {
            Shape::Table(i) => &defs()[i as usize],
            Shape::Made(_) => &defs()[0],
        }
    }

    fn made(self) -> Option<&'static (&'static str, &'static str, u8, u8, u8)> {
        static LIST: [(&str, &str, u8, u8, u8); 8] = MADE;
        let Shape::Made(f) = self else { return None };
        LIST.iter().find(|m| (m.2, m.3, m.4) == (f.sides, f.radius, f.depth))
    }

    pub fn id(self) -> &'static str {
        match self {
            Shape::Table(_) => self.def().id,
            Shape::Made(_) => self.made().map_or("shape", |m| m.0),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Shape::Table(_) => self.def().label,
            Shape::Made(_) => self.made().map_or("Shape", |m| m.1),
        }
    }

    /// The one of [`Shape::all`] it is, or is made from: the same kind, with about as many sides.
    pub fn nearest(self) -> Shape {
        let Shape::Made(f) = self else { return self };
        if self.made().is_some() {
            return self;
        }
        let made = MADE.into_iter().map(|(_, _, sides, radius, depth)| Form { sides, radius, depth });
        let alike = made.filter(|m| m.is_box() == f.is_box() && (m.depth > 0) == (f.depth > 0) && (m.radius == Form::ROUND) <= (f.radius == Form::ROUND));
        alike.min_by_key(|m| (m.sides.abs_diff(f.sides), (m.radius > 0) != (f.radius > 0))).map_or(self, Shape::Made)
    }

    /// What [`Shape::by_id`] finds it by, whatever its measures.
    fn code(self) -> String {
        match self {
            Shape::Made(f) if self.made().is_none() => format!("made:{}:{}:{}", f.sides, f.radius, f.depth),
            _ => self.id().to_string(),
        }
    }

    pub fn by_id(id: &str) -> Option<Shape> {
        let id = id.trim().to_ascii_lowercase();
        if let Some(measures) = id.strip_prefix("made:") {
            let list: Vec<u8> = measures.split(':').filter_map(|n| n.parse().ok()).collect();
            let [sides, radius, depth] = list[..] else { return None };
            return Some(Shape::Made(Form { sides, radius, depth }.tame()));
        }
        let id = OLD.iter().find(|(old, _)| *old == id).map_or(id.as_str(), |(_, new)| *new);
        Shape::all().find(|s| s.id() == id)
    }

    /// The shape with this name, or the first one.
    pub fn named(id: &str) -> Shape {
        Shape::by_id(id).unwrap_or_default()
    }

    /// A finished drawing: it has no outline to thicken, nor an inside to fill.
    pub fn is_frame(self) -> bool {
        matches!(self, Shape::Table(_)) && matches!(self.def().art, Art::Frame { .. })
    }

    pub fn is_box(self) -> bool {
        matches!(self, Shape::Made(f) if f.is_box())
    }

    fn usual_size(self) -> Size {
        if self.is_box() { Size::Largest } else { Size::Auto }
    }

    /// Width over height, and the part of the page that is free for text, when it is `w` dots across:
    /// round corners take less of a big one. Not for a rectangle, which has no proportions.
    fn geometry(self, w: f32) -> (f32, [f32; 4]) {
        match self {
            Shape::Table(_) => (self.def().w / self.def().h, self.def().free),
            Shape::Made(f) => {
                let plan = plan(f, w);
                (1.0 / plan.tall, plan.free)
            }
        }
    }

    pub fn ratio(self, w: f32) -> f32 {
        self.geometry(w).0
    }

    /// The drawing as an SVG of `w` by `h` dots, all filled.
    fn page(self, w: usize, h: usize) -> String {
        if let Shape::Made(f) = self {
            let (points, _) = edge(f, w, h);
            let path: String = points.iter().enumerate().map(|(i, (x, y))| format!("{}{x:.2} {y:.2}", if i == 0 { 'M' } else { 'L' })).collect();
            return format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><path d=\"{path}Z\"/></svg>");
        }
        let d = self.def();
        let (body, long) = match &d.art {
            Art::Cut { left, right, x, y: (y0, y1) } => {
                // The middle is as long as it takes; one narrower than its ends is squeezed whole.
                let more = (w as f32 * d.h / h as f32 - d.w).max(0.0);
                let middle = format!("M{} {y0}H{}V{y1}H{}z", x - 1.0, x + more + 1.0, x - 1.0);
                (format!("<path d=\"{left}\"/><path d=\"{middle}\"/><path transform=\"translate({more})\" d=\"{right}\"/>"), d.w + more)
            }
            Art::Whole(body) | Art::Frame { body, .. } => (body.to_string(), d.w),
        };
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {long} {}\" preserveAspectRatio=\"none\">{body}</svg>", d.h)
    }

    /// The shape as the window shows it on its button, inside `w` by `h`: smooth, not in dots.
    pub fn picture(self, w: usize, h: usize) -> Result<(u32, u32, Vec<u8>), String> {
        let r = if self.is_box() { 1.7 } else { self.ratio(w as f32) };
        let (w, h) = if r > w as f32 / h as f32 { (w, (w as f32 / r) as usize) } else { ((h as f32 * r) as usize, h) };
        let (w, h) = (w.max(1), h.max(1));
        svg::smooth(&self.page(w, h), w as u32, h as u32)
    }
}

/// How a decoration sits round its text.
impl Deco {
    /// Dots between the text and the edge of the box that is free for it.
    fn pad(&self) -> f32 {
        if self.shape.is_frame() {
            2.0
        } else {
            f32::from(self.thick) + if self.shape.is_box() { 5.0 } else { 2.0 }
        }
    }

    /// The widest it may be in a box `wide` dots across.
    fn widest(&self, wide: f32, space: Space) -> f32 {
        let most = if self.shape.is_box() { wide } else { wide.min(self.shape.ratio(wide) * space.limit as f32) };
        match self.size {
            Size::Fixed(w, _) => most.min(f32::from(w)),
            _ => most,
        }
    }

    /// The height a rectangle has whatever its text, if it has one.
    fn set_height(&self, space: Space) -> Option<f32> {
        match self.size {
            _ if !self.shape.is_box() => None,
            Size::Fixed(_, h) => Some(f32::from(h).min(space.limit as f32)),
            Size::Largest if space.locked => Some(space.limit as f32),
            _ => None,
        }
    }

    /// The radius of a rectangle `w` by `h`.
    fn radius(&self, w: f32, h: f32) -> f32 {
        let Shape::Made(f) = self.shape else { return 0.0 };
        f.dots().min(w / 2.0).min(h / 2.0)
    }

    /// What it keeps left and right of the text when it is `w` by `h`.
    fn sides(&self, w: f32, h: f32) -> (f32, f32) {
        if self.shape.is_box() {
            let side = CORNER_ACROSS * self.radius(w, h) + self.pad();
            return (side, side);
        }
        let [x, _, wide, _] = self.shape.geometry(w).1;
        (x * w + self.pad(), (1.0 - x - wide) * w + self.pad())
    }

    /// The columns of a box `x0..x1` that text may use inside this shape, when it is `h` rows tall.
    pub(super) fn room(&self, x0: usize, x1: usize, h: usize, space: Space) -> (usize, usize) {
        let all = (x1 - x0) as f32;
        let w = self.widest(all, space);
        let (left, right) = self.sides(w, self.set_height(space).unwrap_or(h as f32));
        let from = x0 as f32 + (all - w) / 2.0;
        let a = ((from + left).ceil() as usize).min(x1);
        (a, ((from + w - right).max(0.0) as usize).clamp((a + 1).min(x1), x1).max(a + 1))
    }

    /// The width a box needs for `room` dots of text inside this shape, on a label along the paper.
    pub(super) fn width_for(&self, room: usize, space: Space) -> usize {
        let text = room as f32 + 2.0 * self.pad();
        let limit = space.limit as f32;
        let w = match self.size {
            Size::Fixed(w, _) => f32::from(w),
            _ if self.shape.is_box() => text + 2.0 * CORNER_ACROSS * self.radius(limit, limit),
            Size::Largest => (limit * self.shape.ratio(limit)).max(self.grown(text, 0.0, f32::MAX).0),
            Size::Auto => self.grown(text, 0.0, f32::MAX).0,
        };
        w.ceil() as usize + 2
    }

    /// How many rows of text fit in this shape in a box `wide` dots across, when it does not grow.
    pub(super) fn rows_free(&self, wide: usize, space: Space) -> Option<usize> {
        let w = self.widest(wide as f32, space);
        let free = if self.shape.is_box() {
            let h = self.set_height(space)?;
            h - 2.0 * CORNER_DOWN * self.radius(w, h)
        } else {
            let (ratio, [_, _, _, down]) = self.shape.geometry(w);
            w / ratio * down
        };
        Some((free - 2.0 * self.pad()).max(1.0) as usize)
    }

    /// The smallest of its proportions with `wide` by `tall` free inside, and its height.
    fn grown(&self, wide: f32, tall: f32, max: f32) -> (f32, f32) {
        let need = |w: f32| {
            let (ratio, [_, _, across, down]) = self.shape.geometry(w);
            (wide / across).max(ratio * tall / down)
        };
        // Round corners take more of a small one, so the need changes with the size.
        let mut w = need(1200.0).min(max);
        for _ in 0..6 {
            w = w.max(need(w)).min(max);
        }
        (w, w / self.shape.ratio(w))
    }

    /// The shape for text `wide` by `tall`, in a box at most `max` dots wide.
    pub(super) fn fit(&self, wide: usize, tall: usize, max: usize, space: Space) -> Fit {
        let max = self.widest(max as f32, space);
        let (need_w, need_h) = (wide as f32 + 2.0 * self.pad(), tall as f32 + 2.0 * self.pad());
        let (w, h, y, down) = if self.shape.is_box() {
            // Round ends as tall as it is, or corners of the radius that was asked for.
            let r = self.radius(max, need_h / (1.0 - CORNER_DOWN));
            let h = self.set_height(space).unwrap_or(0.0).max(need_h + 2.0 * CORNER_DOWN * r);
            let r = self.radius(max, h);
            let w = if self.size == Size::Auto { (need_w + 2.0 * CORNER_ACROSS * r).min(max) } else { max };
            let y = CORNER_DOWN * r / h;
            (w, h, y, 1.0 - 2.0 * y)
        } else {
            let (w, h) = if self.size == Size::Auto { self.grown(need_w, need_h, max) } else { (max, max / self.shape.ratio(max)) };
            let [_, y, _, down] = self.shape.geometry(w).1;
            // Past the smallest letters it is better stretched than written over.
            (w, h.max(need_h / down), y, down)
        };
        let (w, h) = ((w.ceil() as usize).max(8), (h.ceil() as usize).max(8));
        // A dot of rounding must not push it out of a fixed height.
        let h = if space.locked && h == space.limit + 1 { space.limit } else { h };
        let spare = (down * h as f32 - tall as f32) / 2.0;
        let above = ((y * h as f32 + spare).round().max(0.0) as usize).min(h.saturating_sub(tall));
        Fit { w, h, above, below: h.saturating_sub(above + tall) }
    }

    /// The same for a label drawn `by` times smaller to fit the width of the roll.
    pub(super) fn shrunk(self, by: f32, limit: usize) -> Deco {
        let small = |n: f32| (n * by).max(8.0) as u16;
        let size = match self.size {
            _ if by >= 1.0 => self.size,
            Size::Fixed(w, h) => Size::Fixed(small(f32::from(w)), small(f32::from(h))),
            Size::Largest if !self.shape.is_box() => Size::Fixed(small(limit as f32 * self.shape.ratio(limit as f32)), small(limit as f32)),
            size => size,
        };
        Deco { size, ..self }
    }
}

/// What the corner of a rectangle takes from its text, in parts of the radius: half of it at the side
/// is a seventh at the top.
const CORNER_ACROSS: f32 = 0.5;
const CORNER_DOWN: f32 = 0.134;

/// A made shape one unit wide, before it is stretched to its dots.
struct Plan {
    tall: f32,
    points: Vec<(f32, f32)>,
    /// The points that are sharp corners.
    corners: Vec<usize>,
    free: [f32; 4],
}

/// The plan of a shape about `w` dots across. The same few are asked for over and over.
fn plan(form: Form, w: f32) -> Arc<Plan> {
    static PLANS: OnceLock<Mutex<HashMap<(Form, u16), Arc<Plan>>>> = OnceLock::new();
    // Only a radius in millimetres depends on the size.
    let near = if form.radius == 0 || form.radius == Form::ROUND { 100 } else { ((w.clamp(8.0, 1200.0) / 4.0).floor() * 4.0) as u16 };
    let mut plans = PLANS.get_or_init(Mutex::default).lock().unwrap();
    if plans.len() > 400 {
        plans.clear();
    }
    plans.entry((form, near)).or_insert_with(|| Arc::new(make_plan(form, f32::from(near)))).clone()
}

fn make_plan(form: Form, w: f32) -> Plan {
    let n = usize::from(form.sides);
    let star = form.depth > 0;
    let count = if star { 2 * n } else { n };
    // A polygon stands on a side. The middles of its sides are where a star starts to go in.
    let turn = if star || n % 2 == 1 { 0.0 } else { PI / n as f32 };
    let inner = (PI / n as f32).cos() * (1.0 - f32::from(form.depth) / 100.0);
    let sharp: Vec<(f32, f32)> = (0..count)
        .map(|i| {
            let a = 2.0 * PI * i as f32 / count as f32 + turn;
            let r = if star && i % 2 == 1 { inner } else { 1.0 };
            (r * a.sin(), -r * a.cos())
        })
        .collect();
    let (x0, _, x1, _) = bounds(&sharp);
    let points = rounded(&sharp, form.dots() * (x1 - x0) / w);
    let (x0, y0, x1, y1) = bounds(&points);
    let points: Vec<(f32, f32)> = points.iter().map(|(x, y)| ((x - x0) / (x1 - x0), (y - y0) / (x1 - x0))).collect();
    let tall = (y1 - y0) / (x1 - x0);
    let corners = if form.radius == 0 { (0..points.len()).collect() } else { Vec::new() };
    Plan { tall, free: free_box(&points, tall), points, corners }
}

fn bounds(points: &[(f32, f32)]) -> (f32, f32, f32, f32) {
    points.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |(a, b, c, d), (x, y)| (a.min(*x), b.min(*y), c.max(*x), d.max(*y)))
}

/// The closed line through these corners with each of them rounded, as far as its sides allow.
fn rounded(corners: &[(f32, f32)], radius: f32) -> Vec<(f32, f32)> {
    if radius <= 0.0 {
        return corners.to_vec();
    }
    let n = corners.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (a, b, c) = (corners[(i + n - 1) % n], corners[i], corners[(i + 1) % n]);
        let to = |p: (f32, f32)| {
            let (x, y) = (p.0 - b.0, p.1 - b.1);
            let long = x.hypot(y).max(1e-6);
            ((x / long, y / long), long)
        };
        let ((u, lu), (v, lv)) = (to(a), to(c));
        let between = (u.0 * v.0 + u.1 * v.1).clamp(-1.0, 1.0).acos();
        let (mx, my) = (u.0 + v.0, u.1 + v.1);
        let middle = mx.hypot(my);
        if middle < 1e-3 || between < 1e-3 {
            out.push(b);
            continue;
        }
        let half = between / 2.0;
        let along = (radius / half.tan()).min(lu.min(lv) / 2.0);
        let r = along * half.tan();
        let far = r / half.sin();
        let centre = (b.0 + mx / middle * far, b.1 + my / middle * far);
        let angle = |d: (f32, f32)| (b.1 + d.1 * along - centre.1).atan2(b.0 + d.0 * along - centre.0);
        let (from, mut sweep) = (angle(u), angle(v) - angle(u));
        if sweep > PI {
            sweep -= 2.0 * PI;
        } else if sweep < -PI {
            sweep += 2.0 * PI;
        }
        let steps = ((sweep.abs() / (PI / 40.0)).ceil() as usize).max(1);
        out.extend((0..=steps).map(|k| from + sweep * k as f32 / steps as f32).map(|t| (centre.0 + r * t.cos(), centre.1 + r * t.sin())));
    }
    out
}

/// The best box for text round the middle column of a closed line one unit wide: the biggest, and
/// rather wide than tall. In parts of its width and height: left, top, width, height.
fn free_box(points: &[(f32, f32)], tall: f32) -> [f32; 4] {
    const ROWS: usize = 120;
    // How far it is clear to each side of the middle, at every row.
    let clear: Vec<f32> = (0..=ROWS)
        .map(|j| {
            let y = tall * (j as f32 + 0.01) / (ROWS as f32 + 0.02);
            let across = (0..points.len()).filter_map(|i| {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                ((a.1 <= y) != (b.1 <= y)).then(|| a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0) - 0.5)
            });
            let list: Vec<f32> = across.collect();
            let inside = list.iter().filter(|x| **x > 0.0).count() % 2 == 1;
            if inside { list.iter().fold(0.5_f32, |m, x| m.min(x.abs())) } else { 0.0 }
        })
        .collect();
    let mut best = (0.0, [0.3, 0.3, 0.4, 0.4]);
    for from in 0..ROWS {
        let mut half = clear[from];
        for to in from + 1..=ROWS {
            half = half.min(clear[to]);
            let (w, h) = (2.0 * (half - 0.008), tall * (to - from) as f32 / ROWS as f32);
            if w <= 0.0 {
                break;
            }
            let score = w * h * (w / h).min(1.0);
            if score > best.0 {
                best = (score, [0.5 - w / 2.0, from as f32 / ROWS as f32, w, (to - from) as f32 / ROWS as f32]);
            }
        }
    }
    best.1
}

/// The line round a made shape of `w` by `h` dots, and which of its points are sharp corners.
fn edge(form: Form, w: usize, h: usize) -> (Vec<(f32, f32)>, Vec<usize>) {
    let (w, h) = (w as f32, h as f32);
    if form.is_box() {
        let points = rounded(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)], form.dots());
        return (points, if form.radius == 0 { vec![0, 1, 2, 3] } else { Vec::new() });
    }
    let plan = plan(form, w);
    (plan.points.iter().map(|(x, y)| (x * w, y * h / plan.tall)).collect(), plan.corners.clone())
}

/// How big a shape is, and the rows it adds above and below its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Fit {
    pub w: usize,
    pub h: usize,
    pub above: usize,
    pub below: usize,
}

/// The dots of a decoration `w` by `h`: a frame as it is, and any other all black or a line along its
/// edge.
pub fn draw(deco: &Deco, w: usize, h: usize) -> Result<Bitmap, String> {
    // Every letter typed draws the ticket again, and its frame has not changed.
    type Key = (Shape, usize, usize, bool, u8, Line, u8);
    static LAST: Mutex<Vec<(Key, Bitmap)>> = Mutex::new(Vec::new());
    let shape = deco.shape;
    let filled = deco.filled || shape.is_frame();
    let key = if filled { (shape, w, h, true, 0, Line::Solid, 0) } else { (shape, w, h, false, deco.thick, deco.line, deco.scale) };
    if let Some((_, b)) = LAST.lock().unwrap().iter().find(|(k, _)| *k == key) {
        return Ok(b.clone());
    }
    let full = svg::render_svg(&shape.page(w, h), w as u32, h as u32)?;
    let out = if filled {
        full
    } else {
        match deco.line {
            Line::None => Bitmap::blank_at(w, h),
            Line::Solid => outline(&full, deco.thick),
            _ => {
                let (points, corners) = match shape {
                    Shape::Made(f) => edge(f, w, h),
                    Shape::Table(_) => (trace(&full), Vec::new()),
                };
                dashed(&outline(&full, deco.thick), &points, &corners, deco)
            }
        }
    };
    let mut last = LAST.lock().unwrap();
    if last.len() >= 12 {
        last.remove(0);
    }
    last.push((key, out.clone()));
    Ok(out)
}

/// The dots of `band` that a dash or a dot covers. The dashes are measured along `points`, the closed
/// line round the shape; from one sharp corner to the next there is a whole number of them, with the
/// middle of a dash on the corner, so the line closes with no odd piece.
fn dashed(band: &Bitmap, points: &[(f32, f32)], corners: &[usize], deco: &Deco) -> Bitmap {
    let (w, h) = (band.width, band.height);
    let mut out = Bitmap::blank_at(w, h);
    if points.len() < 3 {
        return out;
    }
    // A place on the line every half dot, and how far along each is.
    let mut line: Vec<(f32, f32, f32)> = Vec::new();
    let mut stops: Vec<f32> = Vec::new();
    let mut far = 0.0;
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        if corners.contains(&i) {
            stops.push(far);
        }
        let long = (b.0 - a.0).hypot(b.1 - a.1);
        let steps = (long * 2.0).ceil() as usize;
        line.extend((0..steps).map(|k| k as f32 / steps as f32).map(|t| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, far + long * t)));
        far += long;
    }
    if stops.is_empty() {
        stops.push(0.0);
    }
    stops.push(far + stops[0]);

    let dash = DASH * f32::from(deco.scale) / 100.0;
    let dot = f32::from(deco.thick).max(2.0);
    let turn = if deco.line == Line::DashDot { dash * 2.1 + dot } else { dash * 2.0 };
    let inked = |s: f32| {
        let s = if s < stops[0] { s + far } else { s };
        let k = stops.iter().rposition(|x| *x <= s).unwrap_or(0).min(stops.len() - 2);
        let long = (stops[k + 1] - stops[k]).max(0.1);
        let one = long / (long / turn).round().max(1.0);
        let at = (s - stops[k]) % one;
        let half = dash * one / turn / 2.0;
        at <= half || at >= one - half || (deco.line == Line::DashDot && (at - one / 2.0).abs() <= dot / 2.0)
    };
    let on: Vec<bool> = line.iter().map(|p| inked(p.2)).collect();

    // The place on the line nearest to every dot, passed on from dot to dot.
    const NOWHERE: u32 = u32::MAX;
    let mut near = vec![NOWHERE; w * h];
    for (i, (x, y, _)) in line.iter().enumerate() {
        let at = (*y as usize).min(h - 1) * w + (*x as usize).min(w - 1);
        if near[at] == NOWHERE {
            near[at] = i as u32;
        }
    }
    let off = |x: usize, y: usize, i: u32| {
        let p = line[i as usize];
        (p.0 - x as f32 - 0.5).powi(2) + (p.1 - y as f32 - 0.5).powi(2)
    };
    let mut pass = |x: usize, y: usize, from: &[(i64, i64)]| {
        for (dx, dy) in from {
            let (i, j) = (x as i64 + dx, y as i64 + dy);
            if i < 0 || j < 0 || i >= w as i64 || j >= h as i64 {
                continue;
            }
            let (there, here) = (near[j as usize * w + i as usize], near[y * w + x]);
            if there != NOWHERE && (here == NOWHERE || off(x, y, there) < off(x, y, here)) {
                near[y * w + x] = there;
            }
        }
    };
    for _ in 0..2 {
        for y in 0..h {
            for x in 0..w {
                pass(x, y, &[(-1, 0), (0, -1), (-1, -1), (1, -1)]);
            }
        }
        for y in (0..h).rev() {
            for x in (0..w).rev() {
                pass(x, y, &[(1, 0), (0, 1), (1, 1), (-1, 1)]);
            }
        }
    }
    for y in 0..h {
        for x in (0..w).filter(|x| band.get(*x, y)) {
            let i = near[y * w + x];
            if i != NOWHERE && on[i as usize] {
                out.set(x, y);
            }
        }
    }
    out
}

/// The length of a dash, in dots.
const DASH: f32 = 13.0;

/// The line round the first black part of a drawing, dot by dot, clockwise.
fn trace(full: &Bitmap) -> Vec<(f32, f32)> {
    const AROUND: [(i64, i64); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];
    let (w, h) = (full.width as i64, full.height as i64);
    let get = |x: i64, y: i64| x >= 0 && y >= 0 && x < w && y < h && full.get(x as usize, y as usize);
    let Some(start) = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).find(|(x, y)| get(*x, *y)) else { return Vec::new() };
    let (mut at, mut way) = (start, 0);
    let mut out = vec![(start.0 as f32 + 0.5, start.1 as f32 + 0.5)];
    for _ in 0..8 * (w + h) {
        let Some(next) = (0..8).map(|k| (way + 6 + k) % 8).find(|d| get(at.0 + AROUND[*d].0, at.1 + AROUND[*d].1)) else { break };
        at = (at.0 + AROUND[next].0, at.1 + AROUND[next].1);
        way = next;
        if at == start {
            break;
        }
        out.push((at.0 as f32 + 0.5, at.1 as f32 + 0.5));
    }
    out
}

/// A stroke would be cut in half by the edge of the box, and stretched with the shape. The dots near
/// the outside are the same line everywhere: count the way out, 3 for a side, 4 for a corner.
fn outline(full: &Bitmap, thick: u8) -> Bitmap {
    let (w, h) = (full.width, full.height);
    let mut way = vec![0u32; w * h];
    let get = |way: &[u32], x: i64, y: i64| if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 { 0 } else { way[y as usize * w + x as usize] };
    for y in 0..h {
        for x in 0..w {
            if full.get(x, y) {
                let (i, j) = (x as i64, y as i64);
                way[y * w + x] = [(i - 1, j, 3), (i, j - 1, 3), (i - 1, j - 1, 4), (i + 1, j - 1, 4)].into_iter().map(|(a, b, d)| get(&way, a, b) + d).min().unwrap_or(0);
            }
        }
    }
    let mut out = Bitmap::blank_at(w, h);
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            if full.get(x, y) {
                let (i, j) = (x as i64, y as i64);
                let back = [(i + 1, j, 3), (i, j + 1, 3), (i + 1, j + 1, 4), (i - 1, j + 1, 4)].into_iter().map(|(a, b, d)| get(&way, a, b) + d).min().unwrap_or(0);
                let least = back.min(way[y * w + x]);
                way[y * w + x] = least;
                if least <= 3 * u32::from(thick.clamp(MIN_THICK, MAX_THICK)) {
                    out.set(x, y);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(b: &Bitmap) -> u32 {
        b.data.iter().map(|x| x.count_ones()).sum()
    }

    #[test]
    fn every_line_of_the_table_is_a_shape_with_a_name_of_its_own() {
        assert_eq!((defs().len(), TABLE.lines().count(), Shape::all().count()), (44, 44, 52));
        assert_eq!(crate::jobspec::SHAPES.to_vec(), Shape::all().map(Shape::id).collect::<Vec<_>>());
        for shape in Shape::all() {
            assert_eq!((Shape::by_id(shape.id()), Shape::by_id(&shape.code())), (Some(shape), Some(shape)));
        }
        for (old, _) in OLD {
            assert!(Shape::by_id(old).is_some(), "{old} is in saved labels");
        }
        assert_eq!(Shape::all().filter(|s| s.is_frame()).count(), 33);
    }

    #[test]
    fn every_shape_draws_and_the_plain_ones_as_a_line_too() {
        for shape in Shape::all() {
            let (w, h, px) = shape.picture(196, 140).unwrap();
            assert!(w <= 196 && h <= 140 && px.chunks(4).any(|p| p[3] == 255), "{shape:?}");
            for (w, h) in [(300, 280), (384, 90), (120, 200)] {
                let look = |filled, thick| draw(&Deco { filled, thick, ..Deco::new(1, shape) }, w, h).unwrap();
                let full = look(true, 4);
                assert!(ink(&full) as usize > w * h / 60, "{} {w}x{h}: {}", shape.id(), ink(&full));
                let line = look(false, 4);
                if shape.is_frame() {
                    assert_eq!(line, full);
                    continue;
                }
                let thicker = look(false, 8);
                assert!(ink(&full) as usize > w * h / 5, "{} {w}x{h} is filled", shape.id());
                assert!(ink(&line) > 0 && ink(&line) < ink(&thicker) && ink(&thicker) <= ink(&full), "{} {w}x{h}", shape.id());
                assert!((0..h).all(|y| (0..w).all(|x| !line.get(x, y) || full.get(x, y))), "{}: the line is inside the shape", shape.id());
            }
        }
    }

    const PAPER: Space = Space { limit: 1200, locked: false };

    #[test]
    fn the_text_of_a_shape_stays_clear_of_its_outline() {
        let odd = [(3, 4, 0), (4, 255, 0), (5, 8, 30), (8, 255, 30), (24, 0, 10), (4, 0, 50)].map(|(sides, radius, depth)| Shape::Made(Form { sides, radius, depth }));
        for shape in Shape::all().chain(odd) {
            let deco = Deco::new(1, shape);
            for (wide, tall) in [(60, 40), (180, 40), (120, 130)] {
                let max = 384;
                let tall = tall.min(deco.rows_free(max, PAPER).unwrap_or(tall));
                let fit = deco.fit(wide, tall, max, PAPER);
                assert!(fit.w <= max && fit.above + tall + fit.below == fit.h, "{}: {fit:?}", shape.id());
                let drawn = draw(&deco, fit.w, fit.h).unwrap();
                let (a, b) = deco.room(0, fit.w, fit.h, PAPER);
                let half = wide.min(b - a) / 2;
                let c = (a + b) / 2;
                let dark = deco.dark();
                let touched = (fit.above..fit.above + tall).flat_map(|y| (c - half..c + half).map(move |x| (x, y))).filter(|(x, y)| drawn.get(*x, *y) != dark).count();
                assert_eq!(touched, 0, "{} {wide}x{tall}: {fit:?} {a}..{b}", shape.id());
            }
        }
    }

    #[test]
    fn a_shape_keeps_its_proportions_and_only_the_rectangle_stretches() {
        for shape in Shape::all() {
            let deco = Deco { size: Size::Largest, ..Deco::new(1, shape) };
            let cell = Space { limit: 240, locked: true };
            let tall = |d: &Deco, most: usize| most.min(d.rows_free(154, cell).unwrap());
            let fit = deco.fit(40, tall(&deco, 20), 154, cell);
            assert!(fit.w <= 154 && fit.h <= 241, "{}: {fit:?}", shape.id());
            if shape.is_box() {
                assert_eq!((fit.w, fit.h), (154, 240));
            } else {
                assert!((fit.w as f32 / fit.h as f32 / shape.ratio(154.0) - 1.0).abs() < 0.04, "{}: {fit:?}", shape.id());
            }
            let small = Deco { size: Size::Fixed(96, 64), ..deco };
            let small = small.fit(10, tall(&small, 8), 154, cell);
            assert_eq!(small.w, 96, "{}", shape.id());
            assert!(small.h < fit.h || shape.is_box() && small.h == 64);
        }
        // A corner as round as it goes makes a circle of a polygon.
        assert!((Shape::named("circle").ratio(200.0) - 1.0).abs() < 0.02);
        assert!((Shape::named("hexagon").ratio(200.0) - 1.155).abs() < 0.01);
    }

    #[test]
    fn dashes_go_round_with_no_odd_piece() {
        for shape in Shape::all().filter(|s| !s.is_frame()) {
            let draw = |line, scale| draw(&Deco { line, scale, ..Deco::new(1, shape) }, 200, 160).unwrap();
            let (solid, dashed) = (draw(Line::Solid, 100), draw(Line::Dashed, 100));
            let part = ink(&dashed) as f32 / ink(&solid) as f32;
            assert!((0.35..0.68).contains(&part), "{}: {part}", shape.id());
            assert!((0..160).all(|y| (0..200).all(|x| !dashed.get(x, y) || solid.get(x, y))));
            assert_ne!(draw(Line::DashDot, 100), dashed);
            assert_ne!(draw(Line::Dashed, 200), dashed);
            assert_eq!(ink(&draw(Line::None, 100)), 0);
        }
        let b = draw(&Deco { line: Line::Dashed, ..Deco::new(1, Shape::named("rectangle")) }, 200, 160).unwrap();
        for (x, y) in [(0, 0), (199, 0), (0, 159), (199, 159)] {
            assert!(b.get(x, y), "a dash on every corner");
        }
        assert!((0..200).filter(|x| b.get(*x, 1) != b.get(199 - x, 1)).count() < 20, "the same from both ends");
    }

    #[test]
    fn a_look_is_saved_and_read_back() {
        let plain = Deco::new(3, Shape::named("shield"));
        assert_eq!(plain.code(), "shield");
        let made = Deco { line: Line::DashDot, scale: 50, size: Size::Fixed(200, 120), ..Deco::new(3, Shape::Made(Form { sides: 9, radius: 3, depth: 25 })) };
        for d in [plain, made, Deco { size: Size::Auto, ..Deco::new(3, Shape::named("rectangle")) }] {
            assert!(!d.code().contains(','));
            assert_eq!(Deco::read(3, &d.code(), false, 4), Some(d));
        }
        assert_eq!(Deco::read(1, "nothing", false, 4), None);
        let mut d = Deco::new(1, Shape::named("hexagon"));
        d.apply("sides=8;radius_mm=1.5;line=dashed;line_mm=1;line_scale=50;width_mm=20").unwrap();
        assert_eq!((d.shape, d.line, d.thick, d.scale), (Shape::Made(Form { sides: 8, radius: 3, depth: 0 }), Line::Dashed, 8, 50));
        assert!(matches!(d.size, Size::Fixed(160, _)));
        assert!(d.apply("sides=40").is_err() && d.apply("line=wavy").is_err() && d.apply("colour=red").is_err());
        assert!(Deco::new(1, Shape::named("shield")).apply("sides=5").is_err());
    }

    #[test]
    fn a_changed_shape_is_still_known_by_the_one_it_came_from() {
        let from = |sides, radius, depth| Shape::Made(Form { sides, radius, depth }).nearest().id();
        assert_eq!([from(5, 5, 0), from(6, 0, 0), from(4, 3, 0), from(5, 2, 30), from(12, Form::ROUND, 0)], ["pentagon", "hexagon", "rounded-rectangle", "star", "circle"]);
        assert!(Shape::all().all(|s| s.nearest() == s));
    }
}
