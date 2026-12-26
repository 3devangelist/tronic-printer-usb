//! Decorations: a vector shape round one part of the ticket, or one round several parts at once.
//! The shape is made to the size of what it holds, as an outline or filled with black.

use super::svg;
use crate::protocol::Bitmap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Heart,
    Star,
    Oval,
    Box,
    Seal,
    Bubble,
    Tag,
    Ribbon,
    Cloud,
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
}

pub const MIN_THICK: u8 = 1;
pub const MAX_THICK: u8 = 12;
pub const USUAL_THICK: u8 = 4;

/// The room a shape keeps between its box and its text: a part of its width or height, and dots.
#[derive(Clone, Copy)]
struct Safe {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    /// Left, top, right, bottom.
    dots: [usize; 4],
}

impl Shape {
    pub const ALL: [Shape; 9] = [Shape::Heart, Shape::Star, Shape::Oval, Shape::Box, Shape::Seal, Shape::Bubble, Shape::Tag, Shape::Ribbon, Shape::Cloud];

    pub fn id(self) -> &'static str {
        match self {
            Shape::Heart => "heart",
            Shape::Star => "star",
            Shape::Oval => "oval",
            Shape::Box => "box",
            Shape::Seal => "seal",
            Shape::Bubble => "bubble",
            Shape::Tag => "tag",
            Shape::Ribbon => "ribbon",
            Shape::Cloud => "cloud",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Shape::Heart => "Heart",
            Shape::Star => "Star",
            Shape::Oval => "Oval",
            Shape::Box => "Rounded box",
            Shape::Seal => "Seal",
            Shape::Bubble => "Speech bubble",
            Shape::Tag => "Tag",
            Shape::Ribbon => "Ribbon",
            Shape::Cloud => "Cloud",
        }
    }

    pub fn by_id(id: &str) -> Option<Shape> {
        let id = id.trim().to_ascii_lowercase();
        Shape::ALL.into_iter().find(|s| s.id() == id)
    }

    /// Width over height, for a shape that looks wrong when it is stretched.
    fn ratio(self) -> Option<f32> {
        match self {
            Shape::Heart => Some(1.06),
            Shape::Star | Shape::Seal => Some(1.0),
            Shape::Cloud => Some(1.6),
            _ => None,
        }
    }

    fn safe(self) -> Safe {
        let of = |left, top, right, bottom, dots| Safe { left, top, right, bottom, dots };
        match self {
            Shape::Heart => of(0.24, 0.25, 0.24, 0.31, [0; 4]),
            Shape::Star => of(0.30, 0.37, 0.30, 0.27, [0; 4]),
            Shape::Oval => of(0.15, 0.15, 0.15, 0.15, [4; 4]),
            Shape::Box => of(0.0, 0.0, 0.0, 0.0, [12; 4]),
            Shape::Seal => of(0.21, 0.21, 0.21, 0.21, [0; 4]),
            Shape::Bubble => of(0.0, 0.0, 0.0, 0.0, [12, 10, 12, 10 + TAIL]),
            Shape::Tag => of(0.0, 0.0, 0.0, 0.0, [NOTCH + 26, 10, 12, 10]),
            Shape::Ribbon => of(0.0, 0.0, 0.0, 0.0, [NOTCH + 8, 10, NOTCH + 8, 10]),
            Shape::Cloud => of(0.16, 0.32, 0.16, 0.14, [0; 4]),
        }
    }

    /// The outline of the shape, for a page `w` by `h`.
    pub fn path(self, w: f32, h: f32) -> String {
        // Drawn on a page of 100 by 100 and stretched.
        let on_page = |points: &[(f32, f32)]| {
            let at = |p: &(f32, f32)| format!("{:.2} {:.2}", p.0 * w / 100.0, p.1 * h / 100.0);
            points.iter().map(at).collect::<Vec<_>>()
        };
        let polygon = |points: &[(f32, f32)]| format!("M{}Z", on_page(points).join("L"));
        // The first point, then three for each curve.
        let curves = |points: &[(f32, f32)]| {
            let p = on_page(points);
            let bends: String = p[1..].chunks(3).map(|c| format!("C{}", c.join(" "))).collect();
            format!("M{}{bends}Z", p[0])
        };
        let round = |points: usize, inner: f32, cy: f32, r: f32| {
            let list: Vec<(f32, f32)> = (0..2 * points)
                .map(|i| {
                    let (sin, cos) = (i as f32 * std::f32::consts::PI / points as f32).sin_cos();
                    let r = if i % 2 == 0 { r } else { r * inner };
                    (50.0 + r * sin, cy - r * cos)
                })
                .collect();
            polygon(&list)
        };
        match self {
            Shape::Heart => curves(&[
                (50.0, 99.0), (20.0, 74.0), (0.5, 54.0), (0.5, 29.0), (0.5, 11.0), (13.0, 1.0), (27.0, 1.0), (38.0, 1.0), (46.0, 7.0), (50.0, 18.0),
                (54.0, 7.0), (62.0, 1.0), (73.0, 1.0), (87.0, 1.0), (99.5, 11.0), (99.5, 29.0), (99.5, 54.0), (80.0, 74.0), (50.0, 99.0),
            ]),
            Shape::Star => round(5, 0.45, 53.0, 52.0),
            Shape::Seal => round(18, 0.88, 50.0, 50.0),
            Shape::Oval => curves(&[
                (50.0, 0.0), (77.6, 0.0), (100.0, 22.4), (100.0, 50.0), (100.0, 77.6), (77.6, 100.0), (50.0, 100.0), (22.4, 100.0), (0.0, 77.6), (0.0, 50.0),
                (0.0, 22.4), (22.4, 0.0), (50.0, 0.0),
            ]),
            Shape::Cloud => curves(&[
                (22.0, 100.0), (8.0, 100.0), (0.0, 89.0), (0.0, 74.0), (0.0, 58.0), (8.0, 48.0), (18.0, 47.0), (18.0, 20.0), (32.0, 0.0), (49.0, 0.0),
                (62.0, 0.0), (73.0, 11.0), (76.0, 28.0), (90.0, 27.0), (100.0, 43.0), (100.0, 63.0), (100.0, 85.0), (91.0, 100.0), (78.0, 100.0),
                (60.0, 100.0), (40.0, 100.0), (22.0, 100.0),
            ]),
            Shape::Box => rounded(w, h, 18.0),
            Shape::Bubble => {
                let (r, low) = (16.0_f32.min(h / 4.0), h - TAIL as f32);
                format!(
                    "M{r} 0H{a}Q{w} 0 {w} {r}V{b}Q{w} {low} {a} {low}H{c}L{d} {h}V{low}H{r}Q0 {low} 0 {b}V{r}Q0 0 {r} 0Z",
                    a = w - r,
                    b = low - r,
                    c = w * 0.2 + 26.0,
                    d = w * 0.2,
                )
            }
            Shape::Tag => {
                let (n, y, r) = (NOTCH as f32, h / 2.0, 6.0);
                format!("M{n} 0H{w}V{h}H{n}L0 {y}ZM{a} {y}A{r} {r} 0 1 0 {b} {y}A{r} {r} 0 1 0 {a} {y}Z", a = n - 2.0, b = n + 10.0)
            }
            Shape::Ribbon => {
                let n = NOTCH as f32;
                format!("M0 0H{w}L{a} {y}L{w} {h}H0L{n} {y}Z", a = w - n, y = h / 2.0)
            }
        }
    }

    /// The columns of a box `x0..x1` that text may use inside this shape.
    pub(super) fn room(self, x0: usize, x1: usize, thick: u8) -> (usize, usize) {
        let (s, wide) = (self.safe(), (x1 - x0) as f32);
        let left = (s.left * wide) as usize + s.dots[0] + thick as usize;
        let right = (s.right * wide) as usize + s.dots[2] + thick as usize;
        let a = (x0 + left).min(x1);
        (a, x1.saturating_sub(right).max(a + 1).min(x1.max(a + 1)))
    }

    /// The width a box needs for `room` dots of text inside this shape.
    pub(super) fn width_for(self, room: usize, thick: u8) -> usize {
        let s = self.safe();
        ((room + s.dots[0] + s.dots[2] + 2 * thick as usize) as f32 / (1.0 - s.left - s.right)).ceil() as usize + 2
    }

    /// The shape for text `wide` by `tall`, in a box at most `max` dots wide.
    pub(super) fn fit(self, wide: usize, tall: usize, max: usize, thick: u8) -> Fit {
        let (s, t) = (self.safe(), thick as usize);
        let need_w = (wide + s.dots[0] + s.dots[2] + 2 * t) as f32 / (1.0 - s.left - s.right);
        let need_h = (tall + s.dots[1] + s.dots[3] + 2 * t) as f32 / (1.0 - s.top - s.bottom);
        let (w, h) = match self.ratio() {
            Some(r) => {
                let w = need_w.max(r * need_h).min(max as f32);
                (w, need_h.max(w / r))
            }
            None => (max as f32, need_h),
        };
        let (w, h) = ((w.ceil() as usize).min(max).max(8), (h.ceil() as usize).max(8));
        // Paper left over goes above and below alike.
        let top = (s.top * h as f32) as usize + s.dots[1] + t;
        let bottom = (s.bottom * h as f32) as usize + s.dots[3] + t;
        let above = top + h.saturating_sub(top + bottom + tall) / 2;
        Fit { w, h, above, below: h.saturating_sub(above + tall) }
    }
}

const TAIL: usize = 20;
const NOTCH: usize = 24;

fn rounded(w: f32, h: f32, r: f32) -> String {
    let r = r.min(w / 2.0).min(h / 2.0);
    format!("M{r} 0H{a}Q{w} 0 {w} {r}V{b}Q{w} {h} {a} {h}H{r}Q0 {h} 0 {b}V{r}Q0 0 {r} 0Z", a = w - r, b = h - r)
}

/// How big a shape is, and the rows it adds above and below its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Fit {
    pub w: usize,
    pub h: usize,
    pub above: usize,
    pub below: usize,
}

/// The dots of a shape: all of it, or a line `thick` dots wide along its edge.
pub fn draw(shape: Shape, w: usize, h: usize, filled: bool, thick: u8) -> Result<Bitmap, String> {
    let path = shape.path(w as f32, h as f32);
    let page = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><path fill=\"#000000\" fill-rule=\"evenodd\" d=\"{path}\"/></svg>");
    let full = svg::render_svg(&page, w as u32, h as u32)?;
    if filled {
        return Ok(full);
    }
    // A stroke would be cut in half by the edge of the box, and stretched with the shape. The dots
    // near the outside are the same line everywhere: count the way out, 3 for a side, 4 for a corner.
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
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(b: &Bitmap) -> u32 {
        b.data.iter().map(|x| x.count_ones()).sum()
    }

    #[test]
    fn every_shape_draws_an_outline_and_a_filled_one() {
        for shape in Shape::ALL {
            assert_eq!(Shape::by_id(shape.id()), Some(shape));
            for (w, h) in [(300, 280), (384, 90), (120, 200)] {
                let full = draw(shape, w, h, true, 4).unwrap();
                let line = draw(shape, w, h, false, 4).unwrap();
                let thicker = draw(shape, w, h, false, 8).unwrap();
                assert!(ink(&full) as usize > w * h / 5, "{shape:?} {w}x{h} is filled");
                assert!(ink(&line) > 0 && ink(&line) < ink(&thicker) && ink(&thicker) <= ink(&full), "{shape:?} {w}x{h}: {} {} {}", ink(&line), ink(&thicker), ink(&full));
                assert!((0..h).all(|y| (0..w).all(|x| !line.get(x, y) || full.get(x, y))), "{shape:?}: the line is inside the shape");
            }
        }
    }

    #[test]
    fn the_text_of_a_shape_stays_clear_of_its_outline() {
        for shape in Shape::ALL {
            for (wide, tall) in [(60, 40), (180, 40), (120, 130)] {
                let fit = shape.fit(wide, tall, 384, 4);
                assert_eq!(fit.above + tall + fit.below, fit.h, "{shape:?}");
                let full = draw(shape, fit.w, fit.h, true, 4).unwrap();
                let line = draw(shape, fit.w, fit.h, false, 4).unwrap();
                // The middle of each side of the text, where a word or a line reaches furthest.
                let (a, b) = shape.room(0, fit.w, 4);
                let (cx, cy) = ((a + b) / 2, fit.above + tall / 2);
                for (x, y) in [(cx, fit.above), (cx, fit.above + tall - 1), (cx - wide.min(b - a) / 2, cy), (cx + wide.min(b - a) / 2 - 1, cy)] {
                    assert!(full.get(x, y) && !line.get(x, y), "{shape:?} {wide}x{tall}: {x},{y} in {fit:?}");
                }
            }
        }
    }
}
