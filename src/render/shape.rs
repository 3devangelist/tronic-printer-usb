//! Decorations: a vector shape round one part of the ticket, or one round several parts at once.
//! The plain ones are made to the size of what they hold, as an outline or filled with black. The
//! frames are finished drawings: they keep their proportions, and the text gets smaller to fit.
//! Where they come from is in `assets/pictures/CREDITS.md`.

use std::sync::{Mutex, OnceLock};

use super::svg;
use crate::protocol::Bitmap;

/// One per line: id, name, kind, size of the page, the part of it that is free for text, where it is
/// cut to be stretched, and the drawing (two halves for one that is cut).
const TABLE: &str = include_str!("../../assets/pictures/shapes.tsv");

/// A shape, by its place in the table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Shape(u8);

/// One decoration. Parts of the ticket with the same `id` are inside the same one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deco {
    pub id: u32,
    pub shape: Shape,
    /// Black, with the text in white. Otherwise only the outline.
    pub filled: bool,
    /// The outline, in dots.
    pub thick: u8,
}

impl Deco {
    /// What is behind the text is black.
    pub fn dark(&self) -> bool {
        match self.shape.def().art {
            Art::Frame { dark, .. } => dark,
            _ => self.filled,
        }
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
const OLD: [(&str, &str); 8] = [
    ("heart", "puffy-flower"),
    ("star", "burst"),
    ("oval", "braided-oval"),
    ("box", "ticket"),
    ("seal", "cookie"),
    ("bubble", "sun"),
    ("ribbon", "chevron"),
    ("cloud", "puffy-flower"),
];

impl Shape {
    pub fn all() -> impl Iterator<Item = Shape> {
        (0..defs().len()).map(|i| Shape(i as u8))
    }

    fn def(self) -> &'static Def {
        &defs()[self.0 as usize]
    }

    pub fn id(self) -> &'static str {
        self.def().id
    }

    pub fn label(self) -> &'static str {
        self.def().label
    }

    pub fn by_id(id: &str) -> Option<Shape> {
        let id = id.trim().to_ascii_lowercase();
        let id = OLD.iter().find(|(old, _)| *old == id).map_or(id.as_str(), |(_, new)| *new);
        Shape::all().find(|s| s.id() == id)
    }

    /// The shape with this name, or the first one.
    pub fn named(id: &str) -> Shape {
        Shape::by_id(id).unwrap_or_default()
    }

    /// A finished drawing: it has no outline to thicken, nor an inside to fill.
    pub fn is_frame(self) -> bool {
        matches!(self.def().art, Art::Frame { .. })
    }

    /// Width over height of the page it is drawn on.
    fn ratio(self) -> f32 {
        self.def().w / self.def().h
    }

    /// Dots between the text and the edge of the box that is free for it.
    fn pad(self, thick: u8) -> f32 {
        if self.is_frame() { 2.0 } else { f32::from(thick) + 2.0 }
    }

    /// The widest it may be in a box `wide` dots across, on paper with room for `limit` rows.
    fn widest(self, wide: f32, limit: usize) -> f32 {
        if self.is_frame() { wide.min(self.ratio() * limit as f32) } else { wide }
    }

    /// What it keeps left and right of the text when it is `w` by `h`.
    fn sides(self, w: f32, h: f32, thick: u8) -> (f32, f32) {
        let [x, _, wide, _] = self.def().free;
        // Only the ends of a shape that is cut take room, however long its middle is.
        let across = if matches!(self.def().art, Art::Cut { .. }) { w.min(self.ratio() * h) } else { w };
        (x * across + self.pad(thick), (1.0 - x - wide) * across + self.pad(thick))
    }

    /// The columns of a box `x0..x1` that text may use inside this shape, when it is `h` rows tall.
    pub(super) fn room(self, x0: usize, x1: usize, h: usize, limit: usize, thick: u8) -> (usize, usize) {
        let all = (x1 - x0) as f32;
        let w = self.widest(all, limit);
        let (left, right) = self.sides(w, h as f32, thick);
        let from = x0 as f32 + (all - w) / 2.0;
        let a = ((from + left).ceil() as usize).min(x1);
        (a, ((from + w - right).max(0.0) as usize).clamp((a + 1).min(x1), x1).max(a + 1))
    }

    /// The width a box needs for `room` dots of text inside this shape, on a label along the paper.
    pub(super) fn width_for(self, room: usize, limit: usize, thick: u8) -> usize {
        let text = room as f32 + 2.0 * self.pad(thick);
        let [_, _, wide, _] = self.def().free;
        let w = match self.def().art {
            Art::Cut { .. } => {
                let ends = self.ratio() * limit as f32;
                (text + (1.0 - wide) * ends).max(ends * 0.5)
            }
            _ => text / wide,
        };
        w.ceil() as usize + 2
    }

    /// How many rows of text fit in a frame in a box `wide` dots across. The other shapes grow.
    pub(super) fn rows_free(self, wide: usize, limit: usize, thick: u8) -> Option<usize> {
        self.is_frame().then(|| {
            let h = self.widest(wide as f32, limit) / self.ratio();
            (h * self.def().free[3] - 2.0 * self.pad(thick)).max(1.0) as usize
        })
    }

    /// The shape for text `wide` by `tall`, in a box at most `max` dots wide.
    pub(super) fn fit(self, wide: usize, tall: usize, max: usize, limit: usize, thick: u8) -> Fit {
        let [_, y, across, down] = self.def().free;
        let (pad, ratio, max) = (self.pad(thick), self.ratio(), self.widest(max as f32, limit));
        let need_w = wide as f32 + 2.0 * pad;
        let need_h = (tall as f32 + 2.0 * pad) / down;
        let (w, h) = match self.def().art {
            Art::Cut { .. } => {
                let natural = ratio * need_h;
                ((need_w + (1.0 - across) * natural).max(natural).min(max), need_h)
            }
            Art::Whole(_) => {
                let w = (need_w / across).max(need_h * 0.8).min(max);
                (w, need_h.max(w * 0.6))
            }
            Art::Frame { .. } => {
                let w = (need_w / across).max(ratio * need_h).min(max);
                // Past the smallest letters it is better stretched than written over.
                (w, (w / ratio).max(need_h))
            }
        };
        let (w, h) = ((w.ceil() as usize).max(8), (h.ceil() as usize).max(8));
        let spare = (down * h as f32 - tall as f32) / 2.0;
        let above = ((y * h as f32 + spare).round().max(0.0) as usize).min(h.saturating_sub(tall));
        Fit { w, h, above, below: h.saturating_sub(above + tall) }
    }

    /// The drawing as an SVG of `w` by `h` dots, all filled.
    fn page(self, w: usize, h: usize) -> String {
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
        let r = self.ratio();
        let (w, h) = if r > w as f32 / h as f32 { (w, (w as f32 / r) as usize) } else { ((h as f32 * r) as usize, h) };
        let (w, h) = (w.max(1), h.max(1));
        svg::smooth(&self.page(w, h), w as u32, h as u32)
    }
}

/// How big a shape is, and the rows it adds above and below its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Fit {
    pub w: usize,
    pub h: usize,
    pub above: usize,
    pub below: usize,
}

/// The dots of a shape: a frame as it is, and any other all black or a line `thick` dots wide along its
/// edge.
pub fn draw(shape: Shape, w: usize, h: usize, filled: bool, thick: u8) -> Result<Bitmap, String> {
    // Every letter typed draws the ticket again, and its frame has not changed.
    type Key = (Shape, usize, usize, bool, u8);
    static LAST: Mutex<Vec<(Key, Bitmap)>> = Mutex::new(Vec::new());
    let (filled, thick) = if shape.is_frame() { (true, 0) } else { (filled, thick) };
    let key = (shape, w, h, filled, thick);
    if let Some((_, b)) = LAST.lock().unwrap().iter().find(|(k, _)| *k == key) {
        return Ok(b.clone());
    }
    let full = svg::render_svg(&shape.page(w, h), w as u32, h as u32)?;
    let out = if filled { full } else { outline(&full, thick) };
    let mut last = LAST.lock().unwrap();
    if last.len() >= 12 {
        last.remove(0);
    }
    last.push((key, out.clone()));
    Ok(out)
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
        assert_eq!((defs().len(), TABLE.lines().count()), (44, 44));
        assert_eq!(crate::jobspec::SHAPES.to_vec(), Shape::all().map(Shape::id).collect::<Vec<_>>());
        for shape in Shape::all() {
            assert_eq!(Shape::by_id(shape.id()), Some(shape));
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
                let full = draw(shape, w, h, true, 4).unwrap();
                assert!(ink(&full) as usize > w * h / 60, "{} {w}x{h}: {}", shape.id(), ink(&full));
                let line = draw(shape, w, h, false, 4).unwrap();
                if shape.is_frame() {
                    assert_eq!(line, full);
                    continue;
                }
                let thicker = draw(shape, w, h, false, 8).unwrap();
                assert!(ink(&full) as usize > w * h / 5, "{} {w}x{h} is filled", shape.id());
                assert!(ink(&line) > 0 && ink(&line) < ink(&thicker) && ink(&thicker) <= ink(&full), "{} {w}x{h}", shape.id());
                assert!((0..h).all(|y| (0..w).all(|x| !line.get(x, y) || full.get(x, y))), "{}: the line is inside the shape", shape.id());
            }
        }
    }

    #[test]
    fn the_text_of_a_shape_stays_clear_of_its_outline() {
        for shape in Shape::all() {
            for (wide, tall) in [(60, 40), (180, 40), (120, 130)] {
                let max = 384;
                let tall = tall.min(shape.rows_free(max, 1200, 4).unwrap_or(tall));
                let fit = shape.fit(wide, tall, max, 1200, 4);
                assert!(fit.w <= max && fit.above + tall + fit.below == fit.h, "{}: {fit:?}", shape.id());
                let drawn = draw(shape, fit.w, fit.h, false, 4).unwrap();
                let (a, b) = shape.room(0, fit.w, fit.h, 1200, 4);
                let half = wide.min(b - a) / 2;
                let c = (a + b) / 2;
                let dark = Deco { id: 1, shape, filled: false, thick: 4 }.dark();
                let touched = (fit.above..fit.above + tall).flat_map(|y| (c - half..c + half).map(move |x| (x, y))).filter(|(x, y)| drawn.get(*x, *y) != dark).count();
                assert_eq!(touched, 0, "{} {wide}x{tall}: {fit:?} {a}..{b}", shape.id());
            }
        }
    }
}
