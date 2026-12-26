//! Text the way a word processor sets it: a list of paragraphs, each with its own typeface, size,
//! weight, alignment and colour (black on white, or white on a black band). Paragraphs may share a
//! row, side by side, and a decoration may go round one or several of them. The same list can be set
//! along the paper instead of across it.

use std::ops::Range;

use super::attach::{self, Attached, QrAttach};
use super::draw;
use super::inline::Drawn;
use super::shape::{self, Deco, Fit, Shape};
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

/// The paper is as long as it takes: only a label set along it has to fit in its width.
pub const NO_LIMIT: usize = 1200;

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
}

impl Default for Paragraph {
    fn default() -> Self {
        let o = TextOpts::default();
        Paragraph { text: String::new(), font: o.font, px: o.px, bold: false, align: o.align, invert: false, beside: false, share: 1.0, deco: None }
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
                    Some(Deco { id: i as u32 + 1, shape, filled: spec.filled, thick: shape::USUAL_THICK })
                }
            };
            list.push(p);
        }
        Ok(list)
    }

    /// The size, weight and strikes of the letters.
    fn face(&self) -> (f32, FontChoice, usize) {
        let asked = if self.px.is_finite() { self.px.clamp(points_to_dots(MIN_POINTS), points_to_dots(MAX_POINTS)) } else { TextOpts::default().px };
        // Some have a real bold face. The others are struck again a little to the right, except
        // Bold itself, which is as heavy as it gets.
        match (self.bold, self.font.heavier()) {
            (true, Some(heavy)) => (asked, heavy, 0),
            (true, None) if self.font != FontChoice::Bold => (asked, self.font, ((asked / 28.0).round() as usize).clamp(1, 6)),
            _ => (asked, self.font, 0),
        }
    }

    /// The text with a character for each pictogram and object, and the objects drawn.
    fn words(&self, room: usize, tall: usize) -> Result<(String, Vec<Drawn>), String> {
        let (words, objects) = svg::with_icon_chars(&self.text);
        Ok((words, objects.iter().map(|o| o.draw(room, tall)).collect::<Result<_, _>>()?))
    }

    /// Black on white, no room above or below, the boxes of the codes and pictures in it, and where
    /// the caret can stand.
    fn ink(&self, width: usize, tall: usize) -> Result<(Bitmap, Vec<ObjectBox>, Vec<Stop>), String> {
        let (asked, font, strikes) = self.face();
        if self.text.trim().is_empty() {
            let x = match self.align {
                Align::Left => MARGIN_X,
                Align::Center => width as f32 / 2.0,
                Align::Right => width as f32 - MARGIN_X,
            };
            let stops = vec![Stop { x, h: asked * 1.2, ..Stop::default() }; self.text.chars().count() + 1];
            return Ok((Bitmap::blank_at(width, (asked * 1.2) as usize), Vec::new(), stops));
        }
        // Pictograms are characters of the line: same size, same alignment, same band.
        let (words, objects) = self.words(width.saturating_sub(2 * (MARGIN_X as usize + text::OBJECT_GAP)), tall)?;
        let px = fit_words(&words, font, asked, width as f32 - 2.0 * MARGIN_X, &objects)?;
        let opts = TextOpts { px, font, align: self.align, margin_x: MARGIN_X, margin_y: 0.0, ..TextOpts::default() };
        let (once, boxes) = text::flow(width, &words, opts, &objects)?;
        let stops = text::stops(width, &words, opts, &objects)?;
        let mut out = once.clone();
        for dx in 1..=strikes {
            draw::or_at(&mut out, &once, dx as i32, 0);
        }
        // Striking twice would smear a code.
        for &(x, y, w, h) in boxes.iter().filter(|_| strikes > 0) {
            copy_box(&mut out, &once, (x, y, w, h), 0, 0);
        }
        Ok((out, boxes, stops))
    }

    /// The width it takes when no line has to wrap.
    fn natural_width(&self, tall: usize) -> Result<usize, String> {
        if self.text.trim().is_empty() {
            return Ok(0);
        }
        let (asked, font, strikes) = self.face();
        let (words, objects) = self.words(WIDTH_DOTS, tall)?;
        Ok(text::widest_line(&words, font, asked, &objects)?.ceil() as usize + 2 * MARGIN_X as usize + strikes + 1)
    }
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

/// Where a paragraph landed: its columns, its rows, and where the caret can stand in it.
pub type Spot = (Range<usize>, Range<usize>, Vec<Stop>);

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

/// The columns of each paragraph of one row, by their shares of it.
fn columns(row: &[Paragraph], width: usize) -> Vec<(usize, usize)> {
    let share = |p: &Paragraph| if p.share.is_finite() { p.share.clamp(0.05, 20.0) } else { 1.0 };
    let all: f32 = row.iter().map(share).sum();
    let (mut at, mut from) = (0.0, 0);
    let mut out = Vec::with_capacity(row.len());
    for (i, p) in row.iter().enumerate() {
        at += share(p);
        let to = if i + 1 == row.len() { width } else { (at / all * width as f32).round() as usize };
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

    // Room above and below each row. A run of one colour has it only at its ends.
    let tone = |r: usize| {
        let row = rows.get(r)?.clone();
        let mut tones = row.filter(|i| inside[*i].is_none()).map(|i| list[i].invert);
        let first = tones.next().unwrap_or(false);
        tones.all(|t| t == first).then_some(first)
    };
    let edge = |r: usize, other: Option<usize>| {
        let (mine, theirs) = (tone(r), other.and_then(tone));
        if mine.is_none() || mine != theirs { BAND_PAD } else { 0 }
    };
    let bare: Vec<(usize, usize)> = (0..rows.len()).map(|r| (edge(r, r.checked_sub(1)), edge(r, Some(r + 1)))).collect();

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
                let (a, b) = g.deco.shape.room(g.x.0, g.x.1, tries[n].0, tall, g.deco.thick);
                let along = |x: usize| a + (x - g.x.0) * (b - a) / (g.x.1 - g.x.0).max(1);
                (along(cells[i].0), along(cells[i].1))
            })
            .collect::<Vec<(usize, usize)>>();
        inks = Vec::with_capacity(list.len());
        for (i, (x0, x1)) in text_cells.iter().enumerate() {
            // Too thin for a single letter: the layout would run off its part.
            let wide = (x1 - x0).max(24);
            let scale = inside[i].map_or(1.0, |n| tries[n].1);
            inks.push(if scale < 1.0 { Paragraph { px: list[i].px * scale, ..list[i].clone() }.ink(wide, tall)? } else { list[i].ink(wide, tall)? });
        }
        content = rows.iter().map(|r| r.clone().map(|i| inks[i].0.height).max().unwrap_or(0)).collect::<Vec<usize>>();
        held = groups
            .iter()
            .map(|g| {
                let (first, last) = (g.rows.start, g.rows.end - 1);
                g.rows.clone().map(|r| content[r] + (if r > first { bare[r].0 } else { 0 }) + (if r < last { bare[r].1 } else { 0 })).sum::<usize>()
            })
            .collect::<Vec<_>>();
        let mut again = false;
        for (n, g) in groups.iter().enumerate() {
            let (shape, room) = (g.deco.shape, (g.x.1 - g.x.0).max(8));
            match shape.rows_free(room, tall, g.deco.thick) {
                Some(free) => {
                    if held[n] > free && tries[n].1 > 0.2 {
                        tries[n].1 *= (free as f32 / held[n] as f32).sqrt().clamp(0.7, 0.96);
                        again = true;
                    }
                }
                None => {
                    let h = shape.fit(8, held[n], room, tall, g.deco.thick).h;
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
    for (n, g) in groups.iter().enumerate() {
        let (first, last) = (g.rows.start, g.rows.end - 1);
        let mut span: Option<(usize, usize)> = None;
        for i in (0..list.len()).filter(|i| inside[*i] == Some(n)) {
            if let Some((x0, _, x1, _)) = draw::ink_box(&inks[i].0) {
                let (a, b) = (text_cells[i].0 + x0, text_cells[i].0 + x1 + 1);
                span = Some(span.map_or((a, b), |(s, e)| (s.min(a), e.max(b))));
            }
        }
        let (a, b) = span.unwrap_or_else(|| {
            let (a, b) = g.deco.shape.room(g.x.0, g.x.1, tries[n].0, tall, g.deco.thick);
            ((a + b) / 2 - ((b - a) / 2).min(12), (a + b) / 2 + 12)
        });
        let room = g.x.1 - g.x.0;
        let fit = g.deco.shape.fit(b - a, held[n], room.max(8), tall, g.deco.thick);
        // Round its text, without leaving its own part of the ticket.
        let (left, right) = g.deco.shape.room(0, fit.w, fit.h, tall, g.deco.thick);
        let x = ((a + b) / 2).saturating_sub((left + right) / 2).clamp(g.x.0, g.x.1.saturating_sub(fit.w).max(g.x.0));
        above[first] = above[first].max(fit.above + DECO_GAP);
        below[last] = below[last].max(fit.below + DECO_GAP);
        fits.push((fit, x));
    }

    let mut tops = Vec::with_capacity(rows.len());
    let mut height = 0;
    for r in 0..rows.len() {
        tops.push(height);
        height += above[r] + content[r] + below[r];
    }
    let mut out = Bitmap::blank_at(width, height);
    let spots: Vec<Spot> = (0..list.len())
        .map(|i| {
            let r = row_at(i);
            let (dx, dy) = (text_cells[i].0 as f32, (tops[r] + above[r] + (content[r] - inks[i].0.height) / 2) as f32);
            let stops = inks[i].2.iter().map(|s| Stop { x: s.x + dx, y: s.y + dy, ..*s }).collect();
            (cells[i].0..cells[i].1, tops[r]..tops[r] + above[r] + content[r] + below[r], stops)
        })
        .collect();
    for (i, (x, y, _)) in spots.iter().enumerate() {
        if list[i].invert && inside[i].is_none() && !x.is_empty() && !y.is_empty() {
            draw::fill_rect(&mut out, x.start, y.start, x.end - 1, y.end - 1);
        }
    }
    for (g, (fit, x)) in groups.iter().zip(&fits) {
        let r = g.rows.start;
        let y = tops[r] + above[r] - fit.above;
        draw::or_at(&mut out, &shape::draw(g.deco.shape, fit.w, fit.h, g.deco.filled, g.deco.thick)?, *x as i32, y as i32);
    }
    for (i, (ink, boxes, _)) in inks.iter().enumerate() {
        let r = row_at(i);
        let dark = inside[i].map_or(list[i].invert, |g| groups[g].deco.dark());
        let (dx, dy) = (text_cells[i].0, tops[r] + above[r] + (content[r] - ink.height) / 2);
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
    spots.into_iter().map(|(x, y, stops)| (x.start + dx..x.end + dx, y.start + dy..y.end + dy, stops.into_iter().map(shift).collect())).collect()
}

/// White rows between a decoration and what is above and below it.
const DECO_GAP: usize = 6;

/// The shortest and the longest label printed along the paper, in dots: 1 cm and 30 cm.
pub const MIN_LENGTH: usize = 80;
pub const MAX_LENGTH: usize = 2400;

/// The paragraphs set along the paper: lines as long as the label, and the width of the roll for all
/// of them. The label is as long as its longest line, or `length` dots; when the lines do not all
/// fit in the width of the roll, every letter gets smaller. The bitmap is the label as it is read;
/// [`super::rotate_ccw`] turns it the way it prints.
pub fn along(list: &[Paragraph], length: Option<usize>) -> Result<(Bitmap, Vec<Spot>), String> {
    let mut scale = 1.0_f32;
    loop {
        let smaller: Vec<Paragraph> = list.iter().map(|p| Paragraph { px: p.px * scale, ..p.clone() }).collect();
        let long = match length {
            Some(l) => l,
            None => natural_length(&smaller)?,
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
        let all: usize = columns(row, 10_000).last().map_or(1, |c| c.1);
        for (p, (x0, x1)) in row.iter().zip(columns(row, 10_000)) {
            let mut need = p.natural_width(WIDTH_DOTS - 2 * BAND_PAD)?;
            if let Some(d) = p.deco {
                need = d.shape.width_for(need, WIDTH_DOTS - 2 * BAND_PAD, d.thick);
            }
            // Rounding a share must not cost a word its line.
            long = long.max((need * all).div_ceil((x1 - x0).max(1)) + 2);
        }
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
        Some(Deco { id, shape: shape::Shape::named("heart"), filled, thick: 4 })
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
        let (_, boxes, _) = p.ink(WIDTH_DOTS, NO_LIMIT).unwrap();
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
}
