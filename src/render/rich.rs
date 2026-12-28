//! Text the way a word processor sets it: a list of paragraphs, each with its own typeface, size,
//! weight, alignment and colour (black on white, or white on a black band). Paragraphs may share a
//! row, side by side, and a decoration may go round one or several of them. The same list can be set
//! along the paper instead of across it.

use std::ops::Range;

use super::attach::{self, Attached, QrAttach};
use super::draw;
use super::inline::{Drawn, Object, Wide};
use super::shape::{self, Deco, Fit, Shape, Size, Space};
use super::svg;
use super::text::{self, Align, FontChoice, ObjectBox, TextOpts};
pub use super::text::Stop;
use crate::jobspec::ParagraphSpec;
use crate::protocol::{Bitmap, WIDTH_DOTS};

/// Letter sizes are typographic points, as in any word processor; the printer has 203 dots an inch.
const DOTS_PER_POINT: f32 = 203.0 / 72.0;
pub const MIN_POINTS: f32 = 5.0;
pub const MAX_POINTS: f32 = 96.0;
/// More than this on one sticker is a mistake.
pub const MAX_PARAGRAPHS: usize = 40;

/// Blank dots left and right of the text.
const MARGIN_X: f32 = 8.0;
/// Room above the first and below the last line of a run of one colour, so a black band has an edge.
const BAND_PAD: usize = 8;

/// The longest label, in dots: 15 cm.
pub const MAX_LENGTH: usize = 1200;
/// The most rows a shape may count on across the paper.
pub const NO_LIMIT: usize = MAX_LENGTH;

/// The narrowest a part gets, in dots. A fixed measure is never under it either: 3 mm.
pub const LEAST: usize = 24;
/// White rows over and under what is in a line of a fixed height.
const CELL_PAD: usize = 4;
/// Letters that have to fit in a fixed height get no smaller than this, in dots.
const LEAST_PX: f32 = 8.0;

/// Where a text stands in a part taller than it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Valign {
    Top,
    #[default]
    Middle,
    Bottom,
}

impl Valign {
    pub const ALL: [Valign; 3] = [Valign::Top, Valign::Middle, Valign::Bottom];

    pub fn id(self) -> &'static str {
        ["top", "middle", "bottom"][self as usize]
    }

    pub fn by_id(id: &str) -> Option<Valign> {
        let id = id.trim().to_ascii_lowercase();
        Valign::ALL.into_iter().find(|v| v.id() == id)
    }

    /// The rows left over it, of `spare` in all.
    fn over(self, spare: usize) -> usize {
        match self {
            Valign::Top => 0,
            Valign::Middle => spare / 2,
            Valign::Bottom => spare,
        }
    }
}

/// Points to the dots [`TextOpts::px`] counts in, kept between the limits.
pub fn points_to_dots(points: f32) -> f32 {
    if points.is_finite() { points.clamp(MIN_POINTS, MAX_POINTS) * DOTS_PER_POINT } else { TextOpts::default().px }
}

pub fn dots_to_points(dots: f32) -> f32 {
    dots / DOTS_PER_POINT
}

/// A letter size as a job writes it, in dots: one of the four names `print_text` has always taken,
/// or a number of points (`14`, `14pt`, `10,5`) between the limits.
pub fn size_by_name(name: &str) -> Option<f32> {
    let name = name.trim().to_ascii_lowercase();
    Some(match name.as_str() {
        "s" | "small" => 22.0,
        "m" | "medium" => 32.0,
        "l" | "large" => 48.0,
        "xl" | "huge" => 72.0,
        _ => {
            let points: f32 = name.trim_end_matches("pt").trim_end().replace(',', ".").parse().ok()?;
            if !(MIN_POINTS..=MAX_POINTS).contains(&points) {
                return None;
            }
            points_to_dots(points)
        }
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Paragraph {
    /// May hold several lines, and pictograms by name, like `:heart-fill:`. A blank paragraph leaves the height of one line.
    pub text: String,
    pub font: FontChoice,
    /// Letter size in dots, like [`TextOpts::px`] (see [`points_to_dots`]).
    pub px: f32,
    pub bold: bool,
    pub align: Align,
    /// White on black, across the whole width given to the text.
    pub invert: bool,
    /// On the row of the paragraph before it, to its right, instead of under it.
    pub beside: bool,
    /// How much of its row it takes, next to the shares of the others on that row.
    pub share: f32,
    /// The decoration round it. Paragraphs with the same one are inside it together.
    pub deco: Option<Deco>,
    /// Its width in dots, whatever its share; the others of its row have what is left.
    pub wide: Option<usize>,
    /// The height of its row in dots, whatever is in it: the text gets smaller until it fits.
    pub tall: Option<usize>,
    /// In a row of a fixed height, letters as big as it takes, up to the width on one line.
    pub fit: bool,
    pub valign: Valign,
}

impl Default for Paragraph {
    fn default() -> Self {
        let o = TextOpts::default();
        Paragraph { text: String::new(), font: o.font, px: o.px, bold: false, align: o.align, invert: false, beside: false, share: 1.0, deco: None, wide: None, tall: None, fit: false, valign: Valign::default() }
    }
}

impl Paragraph {
    pub fn new(text: impl Into<String>) -> Paragraph {
        Paragraph { text: text.into(), ..Paragraph::default() }
    }

    /// The paragraph a job asks for. Settings left out take their default; an unknown one is an error.
    pub fn from_spec(spec: &ParagraphSpec) -> Result<Paragraph, String> {
        // The text comes from outside: colour codes and control characters would print as boxes.
        let mut p = Paragraph { bold: spec.bold, invert: spec.invert, ..Paragraph::new(crate::ansi::clean(&spec.text)) };
        if !spec.font.trim().is_empty() {
            p.font = FontChoice::by_id(&spec.font.trim().to_ascii_lowercase())
                .ok_or_else(|| format!("unknown font '{}' (use the name of a typeface of this computer, or {})", spec.font.trim(), FontChoice::ALL.map(FontChoice::id).join(", ")))?;
        }
        if !spec.size.trim().is_empty() {
            p.px = size_by_name(&spec.size)
                .ok_or_else(|| format!("unknown size '{}' (use {MIN_POINTS} to {MAX_POINTS} points, or small, medium, large, xl)", spec.size.trim()))?;
        }
        if !spec.align.trim().is_empty() {
            p.align = Align::by_id(&spec.align).ok_or_else(|| format!("unknown align '{}' (use left, center or right)", spec.align.trim()))?;
        }
        p.beside = spec.beside;
        if !spec.share.trim().is_empty() {
            p.share = spec.share.trim().parse().ok().filter(|s: &f32| (0.05..=20.0).contains(s)).ok_or("'share' is a number from 0.05 to 20")?;
        }
        let measure = |said: &str, name: &str, most: usize| -> Result<Option<usize>, String> {
            if said.trim().is_empty() {
                return Ok(None);
            }
            let dots = said.trim().parse::<f32>().ok().map(|mm| (mm * super::DOTS_PER_MM as f32).round()).filter(|d| (LEAST as f32..=most as f32).contains(d));
            dots.map(|d| Some(d as usize)).ok_or_else(|| format!("'{name}' goes from {} to {}", LEAST / super::DOTS_PER_MM, most / super::DOTS_PER_MM))
        };
        p.wide = measure(&spec.width_mm, "width_mm", MAX_LENGTH)?;
        p.tall = measure(&spec.height_mm, "height_mm", MAX_LENGTH)?;
        // Without a size of its own, the text fills the height it is given.
        p.fit = p.tall.is_some() && spec.size.trim().is_empty();
        if !spec.valign.trim().is_empty() {
            p.valign = Valign::by_id(&spec.valign).ok_or_else(|| format!("unknown valign '{}' (use top, middle or bottom)", spec.valign.trim()))?;
        }
        Ok(p)
    }

    /// The paragraphs a job asks for. A decoration called "same" goes on with the one before it.
    pub fn list_from_specs(specs: &[ParagraphSpec]) -> Result<Vec<Paragraph>, String> {
        let mut list: Vec<Paragraph> = Vec::with_capacity(specs.len());
        for (i, spec) in specs.iter().enumerate() {
            let at = |e: String| format!("paragraph {}: {e}", i + 1);
            let mut p = Paragraph::from_spec(spec).map_err(at)?;
            p.deco = match spec.decoration.trim() {
                "" => None,
                "same" => Some(list.iter().rev().find_map(|p| p.deco).ok_or_else(|| at("there is no decoration before it to go on with".into()))?),
                name => {
                    let shape = Shape::by_id(name).ok_or_else(|| at(format!("unknown decoration '{name}' (use {}, or same)", Shape::all().map(Shape::id).collect::<Vec<_>>().join(", "))))?;
                    let mut deco = Deco { filled: spec.filled || spec.invert, ..Deco::new(i as u32 + 1, shape) };
                    deco.apply(&spec.shape).map_err(at)?;
                    Some(deco)
                }
            };
            list.push(p);
        }
        Ok(list)
    }

    /// The size and weight of the letters, and whether they are struck again to be bold.
    fn face(&self) -> (f32, FontChoice, bool) {
        let asked = if self.px.is_finite() { self.px.clamp(points_to_dots(MIN_POINTS), points_to_dots(MAX_POINTS)) } else { TextOpts::default().px };
        // Some have a real bold face. The others are struck again a little to the right, except
        // Bold itself, which is as heavy as it gets.
        match (self.bold, self.font.heavier()) {
            (true, Some(heavy)) => (asked, heavy, false),
            (true, None) if self.font != FontChoice::Bold => (asked, self.font, true),
            _ => (asked, self.font, false),
        }
    }

    /// The picture, when there is nothing else.
    fn photo(&self) -> Option<(String, Wide)> {
        let name = self.text.strip_prefix(':')?.strip_suffix(':').filter(|n| !n.contains(':'))?;
        match Object::parse(name)? {
            Object::Picture { path, wide } => Some((path, wide)),
            _ => None,
        }
    }

    /// The text with a character for each pictogram and object, and the objects drawn.
    fn words(&self, room: usize, tall: usize) -> Result<(String, Vec<Drawn>), String> {
        let (words, objects) = svg::with_icon_chars(&self.text);
        Ok((words, objects.iter().map(|o| o.draw(room, tall)).collect::<Result<_, _>>()?))
    }

    /// Black on white, no room above or below. With a `cap`, at most that many rows: the letters get
    /// smaller, or as big as it takes when they are made to fit.
    fn ink(&self, width: usize, tall: usize, cap: Option<usize>) -> Result<Ink, String> {
        let (asked, font, struck) = self.face();
        // Letters as tall as the part would leave a picture nowhere to go but the middle.
        let fit = self.fit && cap.is_some() && self.photo().is_none();
        if self.text.trim().is_empty() {
            let px = match cap {
                Some(cap) if fit => (cap as f32 / 1.2).min(points_to_dots(MAX_POINTS)),
                Some(cap) => asked.min(cap as f32 / 1.2),
                None => asked,
            };
            let x = match self.align {
                Align::Left => MARGIN_X,
                Align::Center => width as f32 / 2.0,
                Align::Right => width as f32 - MARGIN_X,
            };
            let stops = vec![Stop { x, h: px * 1.2, ..Stop::default() }; self.text.chars().count() + 1];
            return Ok(Ink { bitmap: Bitmap::blank_at(width, (px * 1.2) as usize), boxes: Vec::new(), stops, px });
        }
        // Pictograms are characters of the line: same size, same alignment, same band.
        let (words, objects) = self.words(width.saturating_sub(2 * (MARGIN_X as usize + text::OBJECT_GAP)), tall.min(cap.unwrap_or(tall)).saturating_sub(2 * text::OBJECT_GAP).max(8))?;
        let room = width as f32 - 2.0 * MARGIN_X;
        let Some(cap) = cap else {
            let px = fit_words(&words, font, asked, room, &objects)?;
            return self.set(width, &words, &objects, px, font, struck);
        };
        // On one line as long as the letters can be read; longer than that, the text wraps.
        let line = if fit { line_px(&words, font, struck, room, &objects)? } else { None };
        let mut px = match line {
            Some(px) => px,
            None => fit_words(&words, font, asked, room, &objects)?,
        };
        loop {
            let ink = trimmed(self.set(width, &words, &objects, px, font, struck)?, font, px)?;
            if ink.bitmap.height <= cap || px <= LEAST_PX {
                return Ok(ink);
            }
            let over = cap as f32 / ink.bitmap.height as f32;
            // Smaller letters that wrap less gain rows twice.
            px = (px * if line.is_some() { over.clamp(0.4, 0.985) } else { over.sqrt().clamp(0.6, 0.97) }).max(LEAST_PX);
        }
    }

    /// The words set in letters of `px`.
    fn set(&self, width: usize, words: &str, objects: &[Drawn], px: f32, font: FontChoice, struck: bool) -> Result<Ink, String> {
        let opts = TextOpts { px, font, align: self.align, margin_x: MARGIN_X, margin_y: 0.0, ..TextOpts::default() };
        let (once, boxes) = text::flow(width, words, opts, objects)?;
        let stops = text::stops(width, words, opts, objects)?;
        let strikes = strikes(struck, px);
        let mut out = once.clone();
        for dx in 1..=strikes {
            draw::or_at(&mut out, &once, dx as i32, 0);
        }
        // Striking twice would smear a code.
        for &(x, y, w, h) in boxes.iter().filter(|_| strikes > 0) {
            copy_box(&mut out, &once, (x, y, w, h), 0, 0);
        }
        Ok(Ink { bitmap: out, boxes, stops, px })
    }

    /// The width it takes when no line has to wrap.
    fn natural_width(&self, tall: usize) -> Result<usize, String> {
        if self.text.trim().is_empty() {
            return Ok(0);
        }
        let (asked, font, struck) = self.face();
        let cap = self.tall.map(|t| t.saturating_sub(2 * CELL_PAD).max(LEAST_PX as usize));
        // A picture alone makes its part as wide as it is.
        let room = if self.photo().is_some() { Wide::Largest.dots() } else { WIDTH_DOTS };
        let (words, objects) = self.words(room, tall.min(cap.unwrap_or(tall)).saturating_sub(2 * text::OBJECT_GAP).max(8))?;
        let wide = |px: f32| Ok::<usize, String>(text::widest_line(&words, font, px, &objects)?.ceil() as usize + 2 * MARGIN_X as usize + strikes(struck, px) + 1);
        let Some(cap) = cap else { return wide(asked) };
        let mut px = if self.fit { points_to_dots(MAX_POINTS) } else { asked };
        loop {
            let need = wide(px)?;
            let high = trimmed(self.set(need, &words, &objects, px, font, struck)?, font, px)?.bitmap.height;
            if high <= cap || px <= LEAST_PX {
                return Ok(need);
            }
            px = (px * (cap as f32 / high as f32).clamp(0.4, 0.985)).max(LEAST_PX);
        }
    }
}

/// A paragraph drawn: its dots, the boxes of the codes and pictures in it, where the caret can stand,
/// and the size its letters came out at.
struct Ink {
    bitmap: Bitmap,
    boxes: Vec<ObjectBox>,
    stops: Vec<Stop>,
    px: f32,
}

/// How many times letters with no bold face are struck again.
fn strikes(struck: bool, px: f32) -> usize {
    if struck { ((px / 28.0).round() as usize).clamp(1, 6) } else { 0 }
}

/// The biggest letters that keep every line of the text on one line, or `None` when they would be too
/// small to read.
fn line_px(words: &str, font: FontChoice, struck: bool, room: f32, objects: &[Drawn]) -> Result<Option<f32>, String> {
    let fits = |px: f32| Ok::<bool, String>(text::widest_line(words, font, px, objects)? + strikes(struck, px) as f32 <= room);
    let (mut low, mut high) = (points_to_dots(MIN_POINTS), points_to_dots(MAX_POINTS));
    if fits(high)? {
        return Ok(Some(high));
    }
    if !fits(low)? {
        return Ok(None);
    }
    for _ in 0..12 {
        let middle = (low + high) / 2.0;
        if fits(middle)? { low = middle } else { high = middle }
    }
    Ok(Some(low))
}

/// Without the blank rows a typeface keeps over its tall letters and under its low ones, so that letters
/// made to fit a height fill it. Room for a "g" stays when there is none, or typing one would move the line.
fn trimmed(ink: Ink, font: FontChoice, px: f32) -> Result<Ink, String> {
    let sample = TextOpts { px, font, margin_x: MARGIN_X, margin_y: 0.0, ..TextOpts::default() };
    let sample = text::flow((px * 4.0) as usize + 40, "ljg", sample, &[])?.0;
    let blank = |b: &Bitmap| draw::ink_box(b).map(|(_, y0, _, y1)| (y0, b.height - 1 - y1));
    let (Some(usual), Some(own)) = (blank(&sample), blank(&ink.bitmap)) else { return Ok(ink) };
    let (top, bottom) = (usual.0.min(own.0), usual.1.min(own.1));
    Ok(Ink {
        bitmap: draw::slice(&ink.bitmap, top, ink.bitmap.height - bottom),
        boxes: ink.boxes.into_iter().map(|(x, y, w, h)| (x, y.saturating_sub(top), w, h)).collect(),
        stops: ink.stops.into_iter().map(|s| Stop { y: s.y - top as f32, ..s }).collect(),
        px: ink.px,
    })
}

/// Put a box of `src` on `dst`, moved by `dx`, `dy`, white dots included.
fn copy_box(dst: &mut Bitmap, src: &Bitmap, (x, y, w, h): ObjectBox, dx: usize, dy: usize) {
    for j in y..(y + h).min(src.height) {
        for i in x..(x + w).min(src.width) {
            draw::put(dst, (i + dx) as i32, (j + dy) as i32, src.get(i, j));
        }
    }
}

/// The size at which the longest word still fits on one line: a name broken in the middle ruins a
/// sticker, a slightly smaller one does not. It gives up at half the size asked for, so a long
/// link wraps instead of dragging its whole paragraph down to small print.
fn fit_words(s: &str, font: FontChoice, asked: f32, room: f32, objects: &[Drawn]) -> Result<f32, String> {
    let mut px = asked;
    while px >= asked / 2.0 {
        if text::widest_word(s, font, px, objects)? <= room {
            return Ok(px);
        }
        px *= 0.96;
    }
    Ok(asked)
}

/// Every dot of `b` flipped. Unlike [`draw::invert`] it leaves the padding bits of a width that is
/// not a multiple of eight alone.
#[cfg(test)]
fn negative(b: &Bitmap) -> Bitmap {
    let mut out = Bitmap::blank_at(b.width, b.height);
    for y in 0..b.height {
        for x in 0..b.width {
            if !b.get(x, y) {
                out.set(x, y);
            }
        }
    }
    out
}

/// The paragraphs one under the other, `width` dots wide. Neighbours of the same colour join
/// without a seam, so several inverted ones make a single black band.
#[cfg(test)]
pub fn paragraphs(width: usize, list: &[Paragraph]) -> Result<Bitmap, String> {
    if all_blank(list) {
        return Err("nothing to print".into());
    }
    Ok(paragraphs_mapped(width, list, NO_LIMIT)?.0)
}

/// Where a paragraph landed: its columns, its rows, where the caret can stand in it, and the size its
/// letters came out at, in dots. Last, the left, top, width and height of the shape round it, and those
/// of the picture that is alone in it.
pub type Spot = (Range<usize>, Range<usize>, Vec<Stop>, f32, Option<[usize; 4]>, Option<[usize; 4]>);

/// The rows of a list: the paragraphs that stand side by side.
pub fn rows_of(list: &[Paragraph]) -> Vec<Range<usize>> {
    let mut rows: Vec<Range<usize>> = Vec::new();
    for (i, p) in list.iter().enumerate() {
        match rows.last_mut() {
            Some(row) if p.beside => row.end = i + 1,
            _ => rows.push(i..i + 1),
        }
    }
    rows
}

/// How much of what is left of its row a paragraph takes.
fn share(p: &Paragraph) -> f32 {
    if p.share.is_finite() { p.share.clamp(0.05, 20.0) } else { 1.0 }
}

/// The columns of each paragraph of one row: the fixed ones first, and the others by their shares of
/// what is left. When every one is fixed, the end of the row may stay empty.
fn columns(row: &[Paragraph], width: usize) -> Vec<(usize, usize)> {
    let free = row.iter().filter(|p| p.wide.is_none()).count();
    let all: f32 = row.iter().filter(|p| p.wide.is_none()).map(share).sum();
    let fixed: usize = row.iter().filter_map(|p| p.wide).sum();
    // Too much is fixed: they all get narrower alike, and the others keep room for a letter.
    let most = width.saturating_sub(free * LEAST);
    let squeeze = if fixed > most { most as f32 / fixed as f32 } else { 1.0 };
    let rest = width as f32 - fixed as f32 * squeeze;
    let (mut set, mut shares, mut from) = (0.0, 0.0, 0);
    let mut out = Vec::with_capacity(row.len());
    for (i, p) in row.iter().enumerate() {
        match p.wide {
            Some(w) => set += w as f32 * squeeze,
            None => shares += share(p),
        }
        let left = if free > 0 { shares / all * rest } else { 0.0 };
        let to = if i + 1 == row.len() && free > 0 { width } else { ((set + left).round() as usize).min(width) };
        out.push((from, to.max(from)));
        from = to.max(from);
    }
    out
}

/// A decoration on this list: its look, the box of what it holds, and the paragraphs inside.
struct Group {
    deco: Deco,
    x: (usize, usize),
    rows: Range<usize>,
}

/// The paragraphs set in `width` dots, and where each one landed, so that a press on the paper finds
/// the paragraph under it.
fn paragraphs_mapped(width: usize, list: &[Paragraph], tall: usize) -> Result<(Bitmap, Vec<Spot>), String> {
    if list.len() > MAX_PARAGRAPHS {
        return Err(format!("{} paragraphs are too many for one ticket (at most {MAX_PARAGRAPHS})", list.len()));
    }
    let rows = rows_of(list);
    let cells: Vec<(usize, usize)> = rows.iter().flat_map(|r| columns(&list[r.clone()], width)).collect();
    let row_at = |i: usize| rows.iter().position(|r| r.contains(&i)).unwrap_or(0);

    // A decoration holds everything in the box round its paragraphs, so a filled one hides nothing.
    let mut groups: Vec<Group> = Vec::new();
    for (i, p) in list.iter().enumerate() {
        let (Some(deco), (x0, x1), r) = (p.deco, cells[i], row_at(i)) else { continue };
        match groups.iter_mut().find(|g| g.deco.id == deco.id) {
            Some(g) => {
                g.x = (g.x.0.min(x0), g.x.1.max(x1));
                g.rows = g.rows.start.min(r)..g.rows.end.max(r + 1);
            }
            None => groups.push(Group { deco, x: (x0, x1), rows: r..r + 1 }),
        }
    }
    let inside: Vec<Option<usize>> = (0..list.len())
        .map(|i| {
            let own = list[i].deco.and_then(|d| groups.iter().position(|g| g.deco.id == d.id));
            let (x0, x1) = cells[i];
            own.or_else(|| groups.iter().position(|g| g.rows.contains(&row_at(i)) && x0 >= g.x.0 && x1 <= g.x.1))
        })
        .collect();

    // The rows of a fixed height: the tallest that is asked for in each.
    let tall_of: Vec<Option<usize>> = rows.iter().map(|r| list[r.clone()].iter().filter_map(|p| p.tall).max().map(|t| t.max(LEAST))).collect();

    // The rows a shape may take: the fixed height of its part, or the paper.
    let spaces: Vec<Space> = groups
        .iter()
        .map(|g| match tall_of[g.rows.start] {
            Some(t) if g.rows.len() == 1 => Space { limit: t, locked: true },
            // Round several rows that are all fixed, no taller than all of them.
            _ => Space { limit: tall_of[g.rows.clone()].iter().copied().sum::<Option<usize>>().unwrap_or(tall), locked: false },
        })
        .collect();

    // Room above and below each row. A run of one colour has it only at its ends.
    let tone = |r: usize| {
        let row = rows.get(r)?.clone();
        let mut tones = row.filter(|i| inside[*i].is_none()).map(|i| list[i].invert);
        let first = tones.next().unwrap_or(false);
        tones.all(|t| t == first).then_some(first)
    };
    let edge = |r: usize, other: Option<usize>| {
        let (mine, theirs) = (tone(r), other.and_then(tone));
        if tall_of[r].is_some() {
            CELL_PAD
        } else if mine.is_none() || mine != theirs {
            BAND_PAD
        } else {
            0
        }
    };
    let bare: Vec<(usize, usize)> = (0..rows.len()).map(|r| (edge(r, r.checked_sub(1)), edge(r, Some(r + 1)))).collect();

    // What is in a row of a fixed height gets smaller until it all fits, with the shape round it.
    let mut caps: Vec<Option<usize>> = tall_of.iter().map(|t| t.map(|t| t - 2 * CELL_PAD)).collect();
    let mut turns = 0;
    let (text_cells, inks, mut content, mut above, mut below, mut fits, own) = loop {
        // The ends of a shape take more of the line the taller it is, and it is as tall as the text that is
        // left room for. A frame has the room it has: its letters get smaller until they fit. So the text is
        // set again until both agree.
        let mut tries: Vec<(usize, f32)> = vec![(0, 1.0); groups.len()];
        let (mut text_cells, mut inks, mut content, mut held);
        let mut round = 0;
        loop {
            // The columns left to the text: inside a decoration, its part of the room the shape leaves.
            text_cells = (0..list.len())
                .map(|i| {
                    let Some(n) = inside[i] else { return cells[i] };
                    let g = &groups[n];
                    let (a, b) = g.deco.room(g.x.0, g.x.1, tries[n].0, spaces[n]);
                    let along = |x: usize| a + (x - g.x.0) * (b - a) / (g.x.1 - g.x.0).max(1);
                    (along(cells[i].0), along(cells[i].1))
                })
                .collect::<Vec<(usize, usize)>>();
            inks = Vec::with_capacity(list.len());
            for (i, (x0, x1)) in text_cells.iter().enumerate() {
                // Too thin for a single letter: the layout would run off its part.
                let wide = (x1 - x0).max(24);
                let scale = inside[i].map_or(1.0, |n| tries[n].1);
                let cap = caps[row_at(i)].map(|c| ((c as f32 * scale) as usize).max(1));
                inks.push(if scale < 1.0 { Paragraph { px: list[i].px * scale, ..list[i].clone() }.ink(wide, tall, cap)? } else { list[i].ink(wide, tall, cap)? });
            }
            // Beside a shape, what is outside it does not make it any taller.
            content = rows
                .iter()
                .map(|r| {
                    let shaped = r.clone().any(|i| inside[i].is_some());
                    r.clone().filter(|i| !shaped || inside[*i].is_some()).map(|i| inks[i].bitmap.height).max().unwrap_or(0)
                })
                .collect::<Vec<usize>>();
            // A row in the middle of a shape is as tall as it was fixed; the first and the last share their
            // height with the edge of the shape, further down.
            for r in 0..rows.len() {
                if let Some(t) = tall_of[r].filter(|_| groups.iter().any(|g| r > g.rows.start && r + 1 < g.rows.end)) {
                    content[r] = content[r].max(t - 2 * CELL_PAD);
                }
            }
            held = groups
                .iter()
                .enumerate()
                .map(|(n, g)| {
                    let (first, last) = (g.rows.start, g.rows.end - 1);
                    if first == last {
                        // Two shapes side by side are each as tall as their own text.
                        return rows[first].clone().filter(|i| inside[*i] == Some(n)).map(|i| inks[i].bitmap.height).max().unwrap_or(0);
                    }
                    g.rows.clone().map(|r| content[r] + (if r > first { bare[r].0 } else { 0 }) + (if r < last { bare[r].1 } else { 0 })).sum::<usize>()
                })
                .collect::<Vec<_>>();
            let mut again = false;
            for (n, g) in groups.iter().enumerate() {
                let room = (g.x.1 - g.x.0).max(8);
                match g.deco.rows_free(room, spaces[n]) {
                    Some(free) => {
                        if held[n] > free && tries[n].1 > 0.2 {
                            tries[n].1 *= (free as f32 / held[n] as f32).sqrt().clamp(0.7, 0.96);
                            again = true;
                        }
                    }
                    None => {
                        let h = g.deco.fit(8, held[n], room, spaces[n]).h;
                        if h > tries[n].0 + 1 && round < 8 {
                            tries[n].0 = h;
                            again = true;
                        }
                    }
                }
            }
            round += 1;
            if !again || round > 40 {
                break;
            }
        }
        let mut above: Vec<usize> = bare.iter().map(|b| b.0).collect();
        let mut below: Vec<usize> = bare.iter().map(|b| b.1).collect();

        // Each decoration takes the size of its text, and pushes the rows round it apart.
        let mut fits: Vec<(Fit, usize)> = Vec::with_capacity(groups.len());
        // How far down its row the text of each shape begins, and how tall it is.
        let mut own: Vec<(usize, usize)> = Vec::with_capacity(groups.len());
        for (n, g) in groups.iter().enumerate() {
            let (first, last) = (g.rows.start, g.rows.end - 1);
            let mut span: Option<(usize, usize)> = None;
            for i in (0..list.len()).filter(|i| inside[*i] == Some(n)) {
                if let Some((x0, _, x1, _)) = draw::ink_box(&inks[i].bitmap) {
                    let (a, b) = (text_cells[i].0 + x0, text_cells[i].0 + x1 + 1);
                    span = Some(span.map_or((a, b), |(s, e)| (s.min(a), e.max(b))));
                }
            }
            let (a, b) = span.unwrap_or_else(|| {
                let (a, b) = g.deco.room(g.x.0, g.x.1, tries[n].0, spaces[n]);
                ((a + b) / 2 - ((b - a) / 2).min(12), (a + b) / 2 + 12)
            });
            let room = g.x.1 - g.x.0;
            let fit = g.deco.fit(b - a, held[n], room.max(8), spaces[n]);
            // Round its text, without leaving its own part of the ticket.
            let (left, right) = g.deco.room(0, fit.w, fit.h, spaces[n]);
            // One with a size of its own is in the middle of its part, and the text moves inside it.
            let middle = if g.deco.size == Size::Auto { (a + b) / 2 } else { g.x.0 + (room.saturating_sub(fit.w) + left + right) / 2 };
            let x = middle.saturating_sub((left + right) / 2).clamp(g.x.0, g.x.1.saturating_sub(fit.w).max(g.x.0));
            let gap = |r: usize| if tall_of[r].is_some() { 0 } else { DECO_GAP };
            let less = if first == last { content[first] - held[n] } else { 0 };
            above[first] = above[first].max((fit.above + gap(first)).saturating_sub(less / 2));
            below[last] = below[last].max((fit.below + gap(last)).saturating_sub(less - less / 2));
            own.push((less / 2, held[n]));
            fits.push((fit, x));
        }
        // Bigger letters beside a shape, in a row that is not fixed, make room for themselves.
        for i in (0..list.len()).filter(|i| inside[*i].is_none()) {
            let r = row_at(i);
            let more = inks[i].bitmap.height.saturating_sub(content[r]);
            if tall_of[r].is_none() && more > 0 {
                let over = list[i].valign.over(more);
                above[r] = above[r].max(bare[r].0 + over);
                below[r] = below[r].max(bare[r].1 + more - over);
            }
        }
        let mut tight = false;
        for r in 0..rows.len() {
            let (Some(t), Some(cap)) = (tall_of[r], caps[r]) else { continue };
            let over = (above[r] + content[r] + below[r]).saturating_sub(t);
            if over > 0 && cap > LEAST_PX as usize {
                caps[r] = Some(cap.saturating_sub(over).max(LEAST_PX as usize));
                tight = true;
            }
        }
        turns += 1;
        if !tight || turns > 24 {
            break (text_cells, inks, content, above, below, fits, own);
        }
    };
    // The rows left of a fixed height go over or under what is in it.
    for r in 0..rows.len() {
        let Some(spare) = tall_of[r].map(|t| t.saturating_sub(above[r] + content[r] + below[r])) else { continue };
        let Some((n, g)) = groups.iter().enumerate().find(|(_, g)| g.rows.contains(&r)) else {
            content[r] += spare;
            continue;
        };
        let over = match (r == g.rows.start, r + 1 == g.rows.end) {
            (true, true) => list[rows[r].start].valign.over(spare),
            (true, false) => spare,
            _ => 0,
        };
        above[r] += over;
        below[r] += spare - over;
        // A rectangle that fills its part goes to the ends of the fixed rows.
        if g.deco.shape.is_box() && g.deco.size == Size::Largest {
            fits[n].0.above += over;
            fits[n].0.h += spare;
        }
    }

    let mut tops = Vec::with_capacity(rows.len());
    let mut height = 0;
    for r in 0..rows.len() {
        tops.push(height);
        height += above[r] + content[r] + below[r];
    }
    // The first row of each text. One with no shape round it has the whole of a fixed height.
    let top_of = |i: usize| {
        let (r, h) = (row_at(i), inks[i].bitmap.height);
        if tall_of[r].is_some() && inside[i].is_none() {
            let all = above[r] + content[r] + below[r];
            return tops[r] + CELL_PAD + list[i].valign.over(all.saturating_sub(2 * CELL_PAD + h));
        }
        match inside[i] {
            Some(n) if groups[n].rows.len() == 1 => tops[r] + above[r] + own[n].0 + list[i].valign.over(own[n].1 - h),
            _ if h > content[r] => tops[r] + above[r] - list[i].valign.over(h - content[r]),
            _ => tops[r] + above[r] + list[i].valign.over(content[r] - h),
        }
    };
    let box_of = |n: usize| {
        let (fit, x) = &fits[n];
        let r = groups[n].rows.start;
        [*x, (tops[r] + above[r] + own[n].0).saturating_sub(fit.above), fit.w, fit.h]
    };
    let mut out = Bitmap::blank_at(width, height);
    let spots: Vec<Spot> = (0..list.len())
        .map(|i| {
            let r = row_at(i);
            let (dx, dy) = (text_cells[i].0 as f32, top_of(i) as f32);
            let stops = inks[i].stops.iter().map(|s| Stop { x: s.x + dx, y: s.y + dy, ..*s }).collect();
            let photo = inks[i].boxes.first().filter(|_| list[i].photo().is_some()).map(|b| [b.0 + text_cells[i].0, b.1 + top_of(i), b.2, b.3]);
            (cells[i].0..cells[i].1, tops[r]..tops[r] + above[r] + content[r] + below[r], stops, inks[i].px, inside[i].map(|n| box_of(n)), photo)
        })
        .collect();
    for (i, (x, y, ..)) in spots.iter().enumerate() {
        if list[i].invert && inside[i].is_none() && !x.is_empty() && !y.is_empty() {
            draw::fill_rect(&mut out, x.start, y.start, x.end - 1, y.end - 1);
        }
    }
    for (n, g) in groups.iter().enumerate() {
        let [x, y, w, h] = box_of(n);
        draw::or_at(&mut out, &shape::draw(&g.deco, w, h)?, x as i32, y as i32);
    }
    for (i, Ink { bitmap: ink, boxes, .. }) in inks.iter().enumerate() {
        let dark = inside[i].map_or(list[i].invert, |g| groups[g].deco.dark());
        let (dx, dy) = (text_cells[i].0, top_of(i));
        for y in 0..ink.height {
            for x in (0..ink.width).filter(|x| ink.get(*x, y)) {
                draw::put(&mut out, (x + dx) as i32, (y + dy) as i32, !dark);
            }
        }
        for b in boxes {
            copy_box(&mut out, ink, *b, dx, dy);
        }
    }
    Ok((out, spots))
}

/// Nothing is written in any of them.
fn all_blank(list: &[Paragraph]) -> bool {
    list.iter().all(|p| p.text.trim().is_empty())
}

/// The paragraphs across the paper, as the window shows them while they are written: blank ones have
/// their place too.
pub fn sheet(list: &[Paragraph]) -> Result<(Bitmap, Vec<Spot>), String> {
    paragraphs_mapped(WIDTH_DOTS, list, NO_LIMIT)
}

/// The spots moved by `dx`, `dy`.
fn moved(spots: Vec<Spot>, dx: usize, dy: usize) -> Vec<Spot> {
    let shift = |s: Stop| Stop { x: s.x + dx as f32, y: s.y + dy as f32, ..s };
    let boxed = |[x, y, w, h]: [usize; 4]| [x + dx, y + dy, w, h];
    spots.into_iter().map(|(x, y, stops, px, round, photo)| (x.start + dx..x.end + dx, y.start + dy..y.end + dy, stops.into_iter().map(shift).collect(), px, round.map(boxed), photo.map(boxed))).collect()
}

/// The room a part has beside a picture alone in it, and over and under it: in a row of a fixed height,
/// or in one that is not.
pub const PHOTO_SIDE: usize = 2 * (MARGIN_X as usize + text::OBJECT_GAP);
pub const PHOTO_OVER: (usize, usize) = (2 * (CELL_PAD + text::OBJECT_GAP), 2 * (BAND_PAD + text::OBJECT_GAP));

/// White rows between a decoration and what is above and below it.
const DECO_GAP: usize = 6;

/// The shortest label printed along the paper, in dots: 1 cm.
pub const MIN_LENGTH: usize = 80;

/// Why a label past [`MAX_LENGTH`] is not printed: cutting it without a word would lose part of it.
fn too_long(dots: usize) -> String {
    let mm = |dots: usize| dots.div_ceil(super::DOTS_PER_MM);
    format!("this label is {} mm long and the longest is {} mm: take something out, or make it smaller", mm(dots), mm(MAX_LENGTH))
}

/// Refuse a label past the longest one.
pub fn check_length(dots: usize) -> Result<(), String> {
    if dots > MAX_LENGTH { Err(too_long(dots)) } else { Ok(()) }
}

/// The length the fixed widths of a label along the paper ask for, with a little for the parts beside
/// them that are not fixed. 0 when no width is fixed.
pub fn fixed_length(list: &[Paragraph]) -> usize {
    let row = |r: Range<usize>| {
        let fixed: usize = list[r.clone()].iter().filter_map(|p| p.wide).sum();
        if fixed > 0 && list[r].iter().any(|p| p.wide.is_none()) { fixed + 15 * super::DOTS_PER_MM } else { fixed }
    };
    rows_of(list).into_iter().map(row).max().unwrap_or(0)
}

/// The paragraphs set along the paper: lines as long as the label, and the width of the roll for all
/// of them. The label is as long as its longest line, or `length` dots; when the lines do not all
/// fit in the width of the roll, every letter gets smaller. The bitmap is the label as it is read;
/// [`super::rotate_ccw`] turns it the way it prints.
pub fn along(list: &[Paragraph], length: Option<usize>) -> Result<(Bitmap, Vec<Spot>), String> {
    let mut scale = 1.0_f32;
    loop {
        // The largest picture leaves room for the other lines, as they do for it.
        let words = |p: &Paragraph| -> Result<String, String> {
            match p.photo() {
                Some((path, Wide::Largest)) if scale < 1.0 => {
                    let (_, whole) = p.words(Wide::Largest.dots(), WIDTH_DOTS - PHOTO_OVER.1)?;
                    let wide = whole.first().map_or(0, |d| d.0.width) as f32 * scale;
                    Ok(format!(":{}:", Object::Picture { path, wide: Wide::Dots(wide.max(8.0) as u16) }.name()))
                }
                _ => Ok(p.text.clone()),
            }
        };
        let texts = list.iter().map(words).collect::<Result<Vec<_>, _>>()?;
        let smaller: Vec<Paragraph> = list.iter().zip(texts).map(|(p, text)| Paragraph { text, px: p.px * scale, tall: p.tall.map(|t| (t as f32 * scale) as usize), deco: p.deco.map(|d| d.shrunk(scale, WIDTH_DOTS - 2 * BAND_PAD)), ..p.clone() }).collect();
        let long = match length {
            Some(l) => l,
            None => {
                let fixed = |r: Range<usize>| list[r].iter().filter_map(|p| p.wide).sum::<usize>();
                check_length(rows_of(list).into_iter().map(fixed).max().unwrap_or(0))?;
                natural_length(&smaller)?
            }
        };
        let (drawn, spots) = paragraphs_mapped(long.clamp(MIN_LENGTH, MAX_LENGTH), &smaller, WIDTH_DOTS - 2 * BAND_PAD)?;
        if drawn.height <= WIDTH_DOTS {
            let top = (WIDTH_DOTS - drawn.height) / 2;
            let out = draw::pad(&drawn, top, WIDTH_DOTS - drawn.height - top);
            return Ok((out, moved(spots, 0, top)));
        }
        scale *= 0.93;
        if scale < 0.2 {
            return Err("too much for the width of the paper: take a line out, or turn the sheet back".into());
        }
    }
}

/// How long the lines are when none of them wraps.
fn natural_length(list: &[Paragraph]) -> Result<usize, String> {
    let mut long = MIN_LENGTH;
    for row in rows_of(list) {
        let row = &list[row];
        let all: f32 = row.iter().filter(|p| p.wide.is_none()).map(share).sum();
        let (mut fixed, mut free) = (0, 0);
        for p in row {
            if let Some(w) = p.wide {
                fixed += w;
                continue;
            }
            let mut need = p.natural_width(WIDTH_DOTS - 2 * BAND_PAD)?.max(LEAST);
            if let Some(d) = p.deco {
                need = d.width_for(need, Space { limit: p.tall.unwrap_or(WIDTH_DOTS - 2 * BAND_PAD), locked: p.tall.is_some() });
            }
            // Rounding a share must not cost a word its line.
            free = free.max((need as f32 * all / share(p)).ceil() as usize + 2);
        }
        long = long.max(fixed + free);
    }
    Ok(long)
}

/// The paragraphs, with a code joined to them when one is given. Beside a code they are set in the
/// width it leaves. With a code, there may be no text at all.
pub fn paragraphs_with_qr(list: &[Paragraph], qr: Option<&QrAttach>) -> Result<Attached, String> {
    Ok(paragraphs_with_qr_mapped(list, qr)?.0)
}

/// [`paragraphs_with_qr`], and where each paragraph landed on the ticket: its columns and its
/// rows. There are none when there is no text at all.
pub fn paragraphs_with_qr_mapped(list: &[Paragraph], qr: Option<&QrAttach>) -> Result<(Attached, Vec<Spot>), String> {
    let width = attach::content_width(qr)?;
    let blank = all_blank(list);
    if blank && qr.is_none() {
        return Err("nothing to print".into());
    }
    let (content, spots) = if blank && qr.is_some() { (Bitmap::blank_at(width, 0), Vec::new()) } else { paragraphs_mapped(width, list, NO_LIMIT)? };
    let out = match qr {
        Some(qr) => attach::attach_qr(&content, qr)?,
        None => Attached { bitmap: content, content: (0, 0), qr: None },
    };
    let (dx, dy) = out.content;
    Ok((out, moved(spots, dx, dy)))
}

#[cfg(test)]
mod tests {
    use super::super::attach::QrPlace;
    use super::*;

    fn ink(b: &Bitmap) -> u32 {
        b.data.iter().map(|x| x.count_ones()).sum()
    }

    fn hello() -> Vec<Paragraph> {
        let band = |text: &str, font, points| Paragraph { font, px: points_to_dots(points), align: Align::Center, invert: true, ..Paragraph::new(text) };
        vec![
            band("HELLO WORLD", FontChoice::Impact, 24.0),
            band("my name is", FontChoice::Sans, 12.0),
            Paragraph { font: FontChoice::Script, px: points_to_dots(40.0), align: Align::Center, ..Paragraph::new("Ana") },
        ]
    }

    #[test]
    fn hello_world_my_name_is_a_black_band_over_a_name() {
        let b = paragraphs(WIDTH_DOTS, &hello()).unwrap();
        assert_eq!(b.width, WIDTH_DOTS);
        // The margins tell the band from the paper: black to the edges, with no seam, then white.
        let band = (0..b.height).take_while(|y| b.get(0, *y) && b.get(WIDTH_DOTS - 1, *y)).count();
        assert!(band > 100 && band < b.height, "the band is {band} of {} rows", b.height);
        assert!((band..b.height).all(|y| !b.get(0, y) && !b.get(WIDTH_DOTS - 1, y)), "the name is on white paper");
        let black = ink(&draw::slice(&b, 0, band)) as usize;
        assert!(black > band * WIDTH_DOTS / 2 && black < band * WIDTH_DOTS, "white letters on black");
        assert!(ink(&draw::slice(&b, band, b.height)) > 0, "the name is written");
    }

    #[test]
    fn every_paragraph_keeps_its_own_look() {
        let base = Paragraph::new("Hamburg");
        let draw = |p: Paragraph| paragraphs(WIDTH_DOTS, &[p]).unwrap();
        let plain = draw(base.clone());
        assert!(draw(Paragraph { px: 60.0, ..base.clone() }).height > plain.height, "size");
        assert!(ink(&draw(Paragraph { bold: true, ..base.clone() })) > ink(&plain), "bold sans");
        let mono = Paragraph { font: FontChoice::Mono, ..base.clone() };
        assert!(ink(&draw(Paragraph { bold: true, ..mono.clone() })) > ink(&draw(mono)), "bold of a face with no bold file");
        let left_of = |b: &Bitmap| draw::ink_box(b).unwrap().0;
        let right = draw(Paragraph { align: Align::Right, ..base.clone() });
        assert!(left_of(&right) > left_of(&plain) + 50, "alignment");
        // The size is continuous, not four steps.
        let heights: Vec<usize> = [10.0, 13.0, 17.0, 22.0].map(|p| draw(Paragraph { px: points_to_dots(p), ..base.clone() }).height).to_vec();
        assert!(heights.windows(2).all(|w| w[0] < w[1]), "{heights:?}");
    }

    #[test]
    fn a_long_name_shrinks_to_one_line_and_a_link_wraps() {
        let big = |text: &str| Paragraph { px: points_to_dots(48.0), ..Paragraph::new(text) };
        let room = WIDTH_DOTS as f32 - 2.0 * MARGIN_X;
        let asked = points_to_dots(48.0);
        assert_eq!(fit_words("Ana", FontChoice::Sans, asked, room, &[]).unwrap(), asked);
        assert!(fit_words("Bernardo", FontChoice::Sans, asked, room, &[]).unwrap() < asked);
        let link = "https://example.com/a/very/long/path/that/never/ends/on/one/line";
        assert_eq!(fit_words(link, FontChoice::Sans, asked, room, &[]).unwrap(), asked);
        let height = |t: &str| paragraphs(WIDTH_DOTS, &[big(t)]).unwrap().height;
        assert!(height("Bernardo") <= height("Ana"), "still one line");
        assert!(height(link) > 2 * height("Ana"));
    }

    #[test]
    fn blank_paragraphs_are_room_and_nothing_at_all_is_refused() {
        let two = [Paragraph::new("a"), Paragraph::new("b")];
        let spaced = [Paragraph::new("a"), Paragraph::new(""), Paragraph::new("b")];
        assert!(paragraphs(WIDTH_DOTS, &spaced).unwrap().height > paragraphs(WIDTH_DOTS, &two).unwrap().height);
        assert!(paragraphs(WIDTH_DOTS, &[]).is_err());
        assert!(paragraphs(WIDTH_DOTS, &[Paragraph::new(" \n")]).is_err());
        assert!(paragraphs(WIDTH_DOTS, &vec![Paragraph::new("x"); MAX_PARAGRAPHS + 1]).is_err());
        let odd = Paragraph { px: f32::NAN, ..Paragraph::new("x") };
        assert!(paragraphs(WIDTH_DOTS, &[odd]).is_ok());
    }

    #[test]
    fn the_band_takes_a_code_below_or_beside() {
        for place in QrPlace::ALL {
            let qr = QrAttach { place, ..QrAttach::new("https://example.com") };
            let out = paragraphs_with_qr(&hello(), Some(&qr)).unwrap();
            let s = out.qr.unwrap();
            assert_eq!(out.bitmap.width, WIDTH_DOTS);
            let quiet = attach::QUIET_MODULES * s.module;
            let white = (0..s.side).all(|k| (0..quiet).all(|q| !out.bitmap.get(s.x + q, s.y + k) && !out.bitmap.get(s.x + k, s.y + q)));
            assert!(white, "{place:?}: the band stays out of the quiet zone");
            assert!(paragraphs_with_qr(&[], Some(&qr)).is_ok(), "a code alone");
        }
        assert_eq!(paragraphs_with_qr(&hello(), None).unwrap().bitmap, paragraphs(WIDTH_DOTS, &hello()).unwrap());
    }

    #[test]
    fn every_paragraph_says_where_it_landed() {
        let (out, spots) = paragraphs_with_qr_mapped(&hello(), None).unwrap();
        assert_eq!(spots.len(), hello().len());
        assert_eq!((spots[0].1.start, spots.last().unwrap().1.end), (0, out.bitmap.height));
        assert!(spots.windows(2).all(|w| w[0].1.end == w[1].1.start), "one under the other: {spots:?}");
        assert!(spots.iter().all(|(x, ..)| *x == (0..WIDTH_DOTS)));

        // A code above moves them down, a code on the left moves them right.
        let above = QrAttach { place: attach::QrPlace::Above, ..QrAttach::new("hi") };
        let (out, spots) = paragraphs_with_qr_mapped(&hello(), Some(&above)).unwrap();
        assert_eq!(spots[0].1.start, out.content.1);
        assert!(spots[0].1.start > 0);
        let left = QrAttach { place: attach::QrPlace::Left, ..QrAttach::new("hi") };
        let (_, spots) = paragraphs_with_qr_mapped(&hello(), Some(&left)).unwrap();
        assert!(spots[0].0.start > 0 && spots[0].0.end == WIDTH_DOTS);
        assert!(paragraphs_with_qr_mapped(&[], Some(&above)).unwrap().1.is_empty());
    }

    #[test]
    fn the_client_list_of_fonts_matches_the_real_ones() {
        assert_eq!(crate::jobspec::FONTS, FontChoice::ALL.map(FontChoice::id));
        assert_eq!(crate::jobspec::PICTOGRAMS.to_vec(), svg::ICONS.iter().map(|(name, _)| *name).collect::<Vec<_>>());
    }

    #[test]
    fn a_pictogram_is_a_character_of_its_line() {
        let base = Paragraph { px: 48.0, ..Paragraph::new("I :heart-fill: tea") };
        let draw = |p: &Paragraph| paragraphs(WIDTH_DOTS, std::slice::from_ref(p)).unwrap();
        let with = draw(&base);
        let without = draw(&Paragraph { text: "I  tea".into(), ..base.clone() });
        assert_eq!(with.height, without.height, "it does not push the lines apart");
        assert!(ink(&with) > ink(&without) + 300, "the heart is on the paper");
        let alone = |p: Paragraph| draw::ink_box(&draw(&Paragraph { text: ":heart-fill:".into(), ..p })).unwrap();
        let (left, right) = (alone(base.clone()), alone(Paragraph { align: Align::Right, ..base.clone() }));
        assert!(right.0 > left.0 + 200, "it follows the alignment: {left:?} {right:?}");
        let small = ink(&draw(&Paragraph { text: ":heart-fill:".into(), px: 24.0, ..base.clone() }));
        assert!(ink(&draw(&Paragraph { text: ":heart-fill:".into(), ..base.clone() })) > 2 * small, "and the size of the letters");
        let band = draw(&Paragraph { invert: true, ..base.clone() });
        assert_eq!(band, negative(&with), "white on a black band");
        // They wrap like words, and shrink with a long one only as words do.
        let many = Paragraph { text: vec![":star-fill:"; 20].join(" "), ..base.clone() };
        assert!(draw(&many).height > 2 * with.height);
        assert!(draw(&Paragraph { text: ":star-fill:".repeat(20), ..base.clone() }).height > with.height, "a run with no spaces wraps too");
        // Only the names of pictograms count: a time, a link or a wrong name prints as written.
        for plain in ["10:30:15", "http://a.b:80", ":nothing:"] {
            assert_eq!(svg::pieces(plain), [svg::Piece::Text(plain)]);
        }
        assert_eq!(svg::pieces("a::fire:"), [svg::Piece::Text("a:"), svg::Piece::Icon("fire")]);
    }

    fn part(text: &str, share: f32) -> Paragraph {
        Paragraph { beside: true, share, ..Paragraph::new(text) }
    }

    fn heart(id: u32, filled: bool) -> Option<Deco> {
        Some(Deco { filled, ..Deco::new(id, shape::Shape::named("heart")) })
    }

    #[test]
    fn a_row_divides_between_its_parts() {
        let one = paragraphs(WIDTH_DOTS, &[Paragraph::new("Coffee")]).unwrap();
        let list = [Paragraph { share: 3.0, ..Paragraph::new("Coffee") }, Paragraph { align: Align::Right, ..part("1.20", 1.0) }, Paragraph::new("Total")];
        let (b, spots) = paragraphs_mapped(WIDTH_DOTS, &list, NO_LIMIT).unwrap();
        assert_eq!(rows_of(&list), [0..2, 2..3]);
        assert_eq!((spots[0].0.clone(), spots[1].0.clone(), spots[2].0.clone()), (0..288, 288..384, 0..384));
        assert_eq!(spots[0].1, spots[1].1, "side by side");
        assert_eq!(spots[2].1.start, spots[0].1.end);
        assert!(b.height < 2 * one.height, "the parts share a row");
        let ink_in = |x0: usize, x1: usize| (spots[0].1.clone()).any(|y| (x0..x1).any(|x| b.get(x, y)));
        assert!(ink_in(0, 288) && ink_in(288, 384) && !ink_in(200, 288), "each word in its own part");
        // A lone part of the first row, or a share that is no number, is a plain line.
        let odd = [Paragraph { beside: true, share: f32::NAN, ..Paragraph::new("Coffee") }];
        assert_eq!(paragraphs(WIDTH_DOTS, &odd).unwrap(), one);
        // Half a row may be black.
        let half = [Paragraph::new("a"), Paragraph { invert: true, ..part("b", 1.0) }];
        let b = paragraphs(WIDTH_DOTS, &half).unwrap();
        assert!((0..b.height).all(|y| !b.get(0, y) && b.get(WIDTH_DOTS - 1, y) && b.get(192, y)));
    }

    #[test]
    fn a_code_in_the_text_stays_black_on_white() {
        let p = Paragraph { bold: true, font: FontChoice::Mono, align: Align::Center, ..Paragraph::new("Menu :qr=small=https%3A//example.com:") };
        let light = paragraphs(WIDTH_DOTS, std::slice::from_ref(&p)).unwrap();
        assert!(light.height >= crate::render::inline::MIN_QR_DOTS);
        let dark = paragraphs(WIDTH_DOTS, &[Paragraph { invert: true, ..p.clone() }]).unwrap();
        let Ink { boxes, .. } = p.ink(WIDTH_DOTS, NO_LIMIT, None).unwrap();
        let (x, y, w, h) = boxes[0];
        let y = y + BAND_PAD;
        assert!((y..y + h).all(|j| (x..x + w).all(|i| light.get(i, j) == dark.get(i, j))), "the same code on the band");
        assert!(dark.get(0, 0) && !dark.get(x, y), "in its own white box");
        let thin = [Paragraph::new("a"), part(":qr=small=hi:", 0.2)];
        assert!(paragraphs(WIDTH_DOTS, &thin).unwrap_err().contains("17 mm"));
    }

    #[test]
    fn one_decoration_goes_round_parts_of_two_rows() {
        let list = |deco: Option<Deco>| {
            let centre = |p: Paragraph| Paragraph { align: Align::Center, ..p };
            vec![
                centre(Paragraph { deco, share: 2.0, ..Paragraph::new("Para a") }),
                centre(part(":gift-fill:", 1.0)),
                centre(Paragraph { deco, share: 2.0, ..Paragraph::new("Maria") }),
                centre(part("Natal", 1.0)),
            ]
        };
        let plain = paragraphs(WIDTH_DOTS, &list(None)).unwrap();
        let (line, spots) = paragraphs_mapped(WIDTH_DOTS, &list(heart(1, false)), NO_LIMIT).unwrap();
        let full = paragraphs(WIDTH_DOTS, &list(heart(1, true))).unwrap();
        assert!(line.height > plain.height && line.height == full.height);
        assert_eq!(spots[0].1.start, 0);
        assert_eq!(spots[3].1.end, line.height);
        let right = |b: &Bitmap| (0..b.height).flat_map(|y| (256..WIDTH_DOTS).map(move |x| (x, y))).filter(|(x, y)| b.get(*x, *y)).collect::<Vec<_>>();
        assert_eq!(right(&line), right(&full), "the parts beside it are left alone");
        assert!(ink(&full) > 2 * ink(&line), "filled is black, with the words in white");
        // Two shapes, one for each, when the ids differ.
        let mut two = list(heart(1, false));
        two[2].deco = heart(2, false);
        assert!(paragraphs(WIDTH_DOTS, &two).unwrap().height > line.height);
    }

    #[test]
    fn the_caret_has_a_place_before_and_after_every_character() {
        let list = [Paragraph { align: Align::Center, ..Paragraph::new("Ol\u{e1} :heart-fill: mundo ") }, Paragraph { align: Align::Right, ..part("", 1.0) }];
        let (b, spots) = sheet(&list).unwrap();
        let stops = &spots[0].2;
        assert_eq!(stops.len(), "Ol\u{e1} x mundo ".chars().count() + 1, "a pictogram is one character");
        assert!(stops.windows(2).all(|w| w[0].x < w[1].x || w[0].y < w[1].y), "they go forward: {stops:?}");
        let (x0, _, _, _) = draw::ink_box(&b).unwrap();
        assert!((stops[0].x - x0 as f32).abs() < 6.0, "the first one is by the first letter: {} and {x0}", stops[0].x);
        assert!(stops.iter().all(|s| s.h > 10.0 && s.y >= spots[0].1.start as f32 && s.y + s.h <= spots[0].1.end as f32 + 1.0));
        assert_eq!(spots[1].2.len(), 1, "an empty part has one");
        assert!(spots[1].2[0].x > 300.0);
        // A sheet with nothing written still has its lines, but it is not a ticket.
        assert_eq!(sheet(&[Paragraph::new(""), Paragraph::new("")]).unwrap().1.len(), 2);
        assert!(paragraphs(WIDTH_DOTS, &[Paragraph::new("")]).is_err());
        let (_, turned) = along(&list, None).unwrap();
        assert_eq!(turned[0].2.len(), stops.len());
    }

    #[test]
    fn a_label_along_the_paper_grows_with_its_text_or_shrinks_into_its_length() {
        let list = |text: &str| [Paragraph { px: 90.0, ..Paragraph::new(text) }];
        let long = |text: &str, l: Option<usize>| along(&list(text), l).unwrap().0;
        let (short, longer) = (long("Sal", None), long("Pimenta preta", None));
        assert_eq!((short.height, longer.height), (WIDTH_DOTS, WIDTH_DOTS));
        assert!(longer.width > 2 * short.width && longer.width > WIDTH_DOTS, "{} {}", short.width, longer.width);
        // On one line: the ink is no taller than that of a short word with the same letters.
        let tall = |b: &Bitmap| draw::ink_box(b).map(|(_, y0, _, y1)| y1 - y0).unwrap();
        assert!(tall(&longer) < 130, "{}", tall(&longer));
        assert_eq!(long("Pimenta preta", Some(400)).width, 400);
        let many = vec![Paragraph { px: 90.0, ..Paragraph::new("Linha") }; 6];
        let (b, spots) = along(&many, None).unwrap();
        assert!(b.height == WIDTH_DOTS && spots.len() == 6 && spots[5].1.end <= WIDTH_DOTS, "six lines fit, smaller");
        assert!(along(&vec![Paragraph::new("x"); MAX_PARAGRAPHS], None).unwrap_err().contains("turn the sheet back"));
        let printed = crate::render::rotate_ccw(&b);
        assert_eq!((printed.width, printed.height), (WIDTH_DOTS, b.width));
    }

    #[test]
    fn sizes_are_names_or_points() {
        assert_eq!(size_by_name("Large"), Some(48.0));
        assert_eq!(size_by_name("14"), Some(points_to_dots(14.0)));
        assert_eq!(size_by_name(" 10,5 pt"), Some(points_to_dots(10.5)));
        for bad in ["", "big", "0", "4", "97", "NaN", "inf", "-12"] {
            assert_eq!(size_by_name(bad), None, "{bad}");
        }
        assert!((dots_to_points(points_to_dots(20.0)) - 20.0).abs() < 0.001);
    }

    fn heights(list: &[Paragraph]) -> Vec<usize> {
        sheet(list).unwrap().1.iter().map(|s| s.1.len()).collect()
    }

    #[test]
    fn a_fixed_width_leaves_the_rest_to_the_others() {
        let wide = |w: usize| Paragraph { wide: Some(w), beside: true, ..Paragraph::new("a") };
        let free = |share: f32| Paragraph { beside: true, ..part("b", share) };
        assert_eq!(columns(&[wide(240), free(1.0)], 384), [(0, 240), (240, 384)]);
        assert_eq!(columns(&[free(1.0), wide(160), free(1.0)], 384), [(0, 112), (112, 272), (272, 384)]);
        assert_eq!(columns(&[wide(100), wide(80)], 384), [(0, 100), (100, 180)], "the end stays empty");
        let tight = columns(&[wide(384), wide(384), free(1.0)], 384);
        assert_eq!((tight[0], tight[2]), ((0, 180), (360, 384)), "there is always room for a letter");
    }

    #[test]
    fn a_fixed_height_is_kept_and_the_letters_fill_it() {
        let cell = |text: &str, tall: usize| Paragraph { tall: Some(tall), fit: true, ..Paragraph::new(text) };
        for (text, tall) in [("Sal", 80), ("Sal", 160), ("Orégãos", 160), ("", 120), ("a long line of words that has to get smaller", 48), ("two\nlines", 160)] {
            assert_eq!(heights(&[cell(text, tall)]), [tall], "{text}");
        }
        let px = |p: Paragraph| sheet(&[p]).unwrap().1[0].3;
        assert!(px(cell("Sal", 160)) > 1.5 * px(cell("Sal", 80)), "they grow with the height");
        assert!(px(cell("Orégãos e canela", 160)) < px(cell("Sal", 160)), "until the width stops them");
        // The ink reaches near both ends of the part: nothing is lost to blank rows.
        let (b, _) = sheet(&[cell("lg", 160)]).unwrap();
        let (_, top, _, bottom) = draw::ink_box(&b).unwrap();
        assert!(top < 16 && bottom > 142, "{top}..{bottom}");
        // A size chosen by hand is kept while it fits, and gets smaller when it does not.
        let by_hand = |points: f32, tall: usize| Paragraph { fit: false, px: points_to_dots(points), ..cell("Sal", tall) };
        assert_eq!(px(by_hand(12.0, 160)), points_to_dots(12.0));
        assert!(px(by_hand(60.0, 80)) < points_to_dots(60.0));
        assert_eq!(heights(&[by_hand(60.0, 80)]), [80]);
    }

    #[test]
    fn text_stands_at_the_top_the_middle_or_the_bottom_of_its_part() {
        let at = |valign| {
            let p = Paragraph { tall: Some(200), valign, ..Paragraph::new("Sal") };
            draw::ink_box(&sheet(&[p]).unwrap().0).unwrap().1
        };
        let (top, middle, bottom) = (at(Valign::Top), at(Valign::Middle), at(Valign::Bottom));
        assert!(top < 20 && middle > top + 50 && bottom > middle + 50, "{top} {middle} {bottom}");
        // Beside a taller part it moves too, with nothing fixed.
        let big = Paragraph { px: 150.0, ..Paragraph::new("A") };
        let small = |valign| Paragraph { beside: true, valign, ..Paragraph::new("b") };
        let y = |valign| sheet(&[big.clone(), small(valign)]).unwrap().1[1].2[0].y;
        assert!(y(Valign::Top) < y(Valign::Middle) && y(Valign::Middle) < y(Valign::Bottom));
    }

    #[test]
    fn a_shape_fits_in_a_fixed_height_with_its_text() {
        for shape in ["ticket", "cookie", "art-nouveau", "rectangle", "circle", "star"].map(shape::Shape::named) {
            let deco = Some(Deco::new(1, shape));
            let p = Paragraph { tall: Some(160), fit: true, deco, ..Paragraph::new("Sal") };
            assert_eq!(heights(&[p]), [160], "{}", shape.id());
        }
    }

    #[test]
    fn a_shape_has_the_size_it_is_given_inside_its_part() {
        let boxed = |size, shape: &str, wide, tall| {
            let deco = Some(Deco { size, ..Deco::new(1, shape::Shape::named(shape)) });
            sheet(&[Paragraph { deco, wide, tall, fit: tall.is_some(), ..Paragraph::new("Sal") }]).unwrap().1[0].clone()
        };
        let cell = (Some(154), Some(240));
        let auto = boxed(Size::Auto, "shield", None, None).4.unwrap();
        let bigger = boxed(Size::Fixed(240, 0), "shield", None, None);
        assert!(bigger.4.unwrap()[2] == 240 && auto[2] < 240, "{auto:?}");
        assert!(bigger.1.len() > 280, "the row grows with its shape: {:?}", bigger.1);
        // In a fixed part it stops at the edge, and the part keeps its height.
        let most = boxed(Size::Fixed(300, 0), "shield", cell.0, cell.1);
        assert_eq!((most.1.len(), most.4.unwrap()[2]), (240, 154));
        assert_eq!(boxed(Size::Largest, "rectangle", cell.0, cell.1).4, Some([0, 0, 154, 240]));
        assert_eq!(boxed(Size::Fixed(100, 80), "rectangle", cell.0, cell.1).4, Some([27, 80, 100, 80]));
    }

    #[test]
    fn what_is_beside_a_shape_does_not_change_it() {
        let hexagon = shape::Shape::named("hexagon");
        let deco = Some(Deco::new(1, hexagon));
        let round = |list: &[Paragraph]| sheet(list).unwrap().1[0].clone();
        // The empty part that comes with a fixed width, made to fill the height like its neighbour.
        let one = Paragraph { deco, wide: Some(200), tall: Some(240), fit: true, ..Paragraph::new("Mel") };
        let empty = Paragraph { beside: true, tall: Some(240), fit: true, ..Paragraph::new("") };
        let spot = round(&[one, empty]);
        let [_, _, w, h] = spot.4.unwrap();
        assert!((w as f32 / h as f32 - hexagon.ratio(w as f32)).abs() < 0.03, "not pulled out of shape: {w}x{h}");
        assert!(spot.3 > 40.0, "the letters fill it: {}", spot.3);
        // Tall letters beside it, and another shape with more in it.
        let small = Paragraph { deco, ..Paragraph::new("Sal") };
        let alone = round(&[small.clone()]).4.unwrap();
        let big = Paragraph { beside: true, px: 150.0, ..Paragraph::new("A") };
        assert_eq!(round(&[small.clone(), big.clone()]).4.unwrap()[2..], alone[2..]);
        let other = Paragraph { deco: Some(Deco::new(2, shape::Shape::named("rectangle"))), px: 80.0, ..big };
        assert_eq!(round(&[small, other]).4.unwrap()[2..], alone[2..]);
    }

    #[test]
    fn along_the_paper_a_fixed_width_is_the_length() {
        let p = Paragraph { wide: Some(480), ..Paragraph::new("Canela") };
        let (b, spots) = along(&[p.clone()], None).unwrap();
        assert_eq!((b.width, b.height, spots[0].0.clone()), (480, WIDTH_DOTS, 0..480));
        let more = [p.clone(), Paragraph { beside: true, ..Paragraph::new("e mais") }];
        assert!(along(&more, None).unwrap().0.width > 480);
        let long = Paragraph { wide: Some(MAX_LENGTH), ..p.clone() };
        assert_eq!(along(&[long.clone()], None).unwrap().0.width, 1200);
        let over = along(&[long, Paragraph { beside: true, ..p }], None).unwrap_err();
        assert!(over.contains("210 mm") && over.contains("150 mm"), "{over}");
        // The height is the width of the roll at most, and the letters fill it.
        let tall = Paragraph { tall: Some(WIDTH_DOTS), fit: true, ..Paragraph::new("Sal") };
        let (b, spots) = along(&[tall], None).unwrap();
        assert_eq!((b.height, spots[0].1.len()), (WIDTH_DOTS, WIDTH_DOTS));
    }
}
