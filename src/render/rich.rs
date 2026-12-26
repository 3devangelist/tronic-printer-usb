//! Text the way a word processor sets it: a list of paragraphs, each with its own typeface, size,
//! weight, alignment and colour (black on white, or white on a black band).

use std::ops::Range;

use super::attach::{self, Attached, QrAttach};
use super::draw;
use super::svg;
use super::text::{self, Align, FontChoice, TextOpts};
use crate::jobspec::ParagraphSpec;
use crate::protocol::Bitmap;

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
}

impl Default for Paragraph {
    fn default() -> Self {
        let o = TextOpts::default();
        Paragraph { text: String::new(), font: o.font, px: o.px, bold: false, align: o.align, invert: false }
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
                .ok_or_else(|| format!("unknown font '{}' (use {})", spec.font.trim(), FontChoice::ALL.map(FontChoice::id).join(", ")))?;
        }
        if !spec.size.trim().is_empty() {
            p.px = size_by_name(&spec.size)
                .ok_or_else(|| format!("unknown size '{}' (use {MIN_POINTS} to {MAX_POINTS} points, or small, medium, large, xl)", spec.size.trim()))?;
        }
        if !spec.align.trim().is_empty() {
            p.align = Align::by_id(&spec.align).ok_or_else(|| format!("unknown align '{}' (use left, center or right)", spec.align.trim()))?;
        }
        Ok(p)
    }

    /// Black on white, no room above or below.
    fn ink(&self, width: usize) -> Result<Bitmap, String> {
        let asked = if self.px.is_finite() { self.px.clamp(points_to_dots(MIN_POINTS), points_to_dots(MAX_POINTS)) } else { TextOpts::default().px };
        if self.text.trim().is_empty() {
            return Ok(Bitmap::blank_at(width, (asked * 1.2) as usize));
        }
        // Sans has a real bold face. The others are struck again a little to the right, except
        // Bold itself, which is as heavy as it gets.
        let (font, strikes) = match (self.bold, self.font) {
            (true, FontChoice::Sans) => (FontChoice::Bold, 0),
            (true, f) if f != FontChoice::Bold => (f, ((asked / 28.0).round() as usize).clamp(1, 6)),
            (_, f) => (f, 0),
        };
        // Pictograms are characters of the line: same size, same alignment, same band.
        let words = svg::with_icon_chars(&self.text);
        let px = fit_words(&words, font, asked, width as f32 - 2.0 * MARGIN_X)?;
        let once = text::text_at(width, &words, TextOpts { px, font, align: self.align, margin_x: MARGIN_X, margin_y: 0.0, ..TextOpts::default() })?;
        let mut out = once.clone();
        for dx in 1..=strikes {
            draw::or_at(&mut out, &once, dx as i32, 0);
        }
        Ok(out)
    }
}

/// The size at which the longest word still fits on one line: a name broken in the middle ruins a
/// sticker, a slightly smaller one does not. It gives up at half the size asked for, so a long
/// link wraps instead of dragging its whole paragraph down to small print.
fn fit_words(s: &str, font: FontChoice, asked: f32, room: f32) -> Result<f32, String> {
    let mut px = asked;
    while px >= asked / 2.0 {
        if text::widest_word(s, font, px)? <= room {
            return Ok(px);
        }
        px *= 0.96;
    }
    Ok(asked)
}

/// Every dot of `b` flipped. Unlike [`draw::invert`] it leaves the padding bits of a width that is
/// not a multiple of eight alone.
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
    Ok(paragraphs_mapped(width, list)?.0)
}

/// [`paragraphs`], and the rows each one takes on the ticket, so that a press on the paper finds
/// the paragraph under it.
fn paragraphs_mapped(width: usize, list: &[Paragraph]) -> Result<(Bitmap, Vec<Range<usize>>), String> {
    if list.iter().all(|p| p.text.trim().is_empty()) {
        return Err("nothing to print".into());
    }
    if list.len() > MAX_PARAGRAPHS {
        return Err(format!("{} paragraphs are too many for one ticket (at most {MAX_PARAGRAPHS})", list.len()));
    }
    let mut parts = Vec::with_capacity(list.len());
    let mut rows = Vec::with_capacity(list.len());
    let mut y = 0;
    for (i, p) in list.iter().enumerate() {
        let edge = |other: Option<&Paragraph>| if other.is_none_or(|o| o.invert != p.invert) { BAND_PAD } else { 0 };
        let above = edge(i.checked_sub(1).and_then(|k| list.get(k)));
        let below = edge(list.get(i + 1));
        let ink = draw::pad(&p.ink(width)?, above, below);
        rows.push(y..y + ink.height);
        y += ink.height;
        parts.push(if p.invert { negative(&ink) } else { ink });
    }
    Ok((super::stack(&parts, 0), rows))
}

/// The paragraphs, with a code joined to them when one is given. Beside a code they are set in the
/// width it leaves. With a code, there may be no text at all.
pub fn paragraphs_with_qr(list: &[Paragraph], qr: Option<&QrAttach>) -> Result<Attached, String> {
    Ok(paragraphs_with_qr_mapped(list, qr)?.0)
}

/// [`paragraphs_with_qr`], and where each paragraph landed on the ticket: its columns and its
/// rows. There are none when there is no text at all.
pub fn paragraphs_with_qr_mapped(list: &[Paragraph], qr: Option<&QrAttach>) -> Result<(Attached, Vec<(Range<usize>, Range<usize>)>), String> {
    let width = attach::content_width(qr)?;
    let blank = list.iter().all(|p| p.text.trim().is_empty());
    let (content, rows) = if blank && qr.is_some() { (Bitmap::blank_at(width, 0), Vec::new()) } else { paragraphs_mapped(width, list)? };
    let out = match qr {
        Some(qr) => attach::attach_qr(&content, qr)?,
        None => Attached { bitmap: content, content: (0, 0), qr: None },
    };
    let (dx, dy) = out.content;
    let spots = rows.into_iter().map(|r| (dx..dx + width, r.start + dy..r.end + dy)).collect();
    Ok((out, spots))
}

#[cfg(test)]
mod tests {
    use super::super::attach::QrPlace;
    use super::*;
    use crate::protocol::WIDTH_DOTS;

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
        assert_eq!(fit_words("Ana", FontChoice::Sans, asked, room).unwrap(), asked);
        assert!(fit_words("Bernardo", FontChoice::Sans, asked, room).unwrap() < asked);
        let link = "https://example.com/a/very/long/path/that/never/ends/on/one/line";
        assert_eq!(fit_words(link, FontChoice::Sans, asked, room).unwrap(), asked);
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
        assert!(spots.iter().all(|(x, _)| *x == (0..WIDTH_DOTS)));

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
