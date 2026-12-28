//! The sheet as the new window works on it: the caret on the paper, lines divided into parts,
//! decorations round them, codes and pictures inside the text, the sheet turned along the paper, and
//! the ready-made labels. State and rules only: `ui::desk` draws it, `render::rich` prints it.

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

use rune::{Image, TextEdit};

use super::sticker::{ICON_LABEL, Line, Pen, QrCard};
use super::{App, Mode};
use crate::protocol::{Bitmap, WIDTH_DOTS};
use crate::render::faces;
use crate::render::pictures::{self, Kind};
use crate::render::attach::{QrAttach, QrPlace, QrSize};
use crate::render::inline::{MAX_PICTURE_MM, Object, Wide};
use crate::render::rich::{self, Spot, Stop};
use crate::render::shape::{self, Deco, Form, Shape, Size};
use crate::render::{self, Align, CodeKind, Family, TextOpts, Theme};

/// The most parts a line is divided into: a sixth would be 8 mm wide.
pub const MAX_PARTS: usize = 5;
/// The least paper shown while there is little on it, in dots.
const MIN_SHOWN: usize = 150;
/// How long an empty sheet turned along the paper is shown, in dots: 5 cm.
const EMPTY_LENGTH: usize = 400;
/// The longest label, in millimetres.
pub const LONGEST_MM: u16 = (rich::MAX_LENGTH / render::DOTS_PER_MM) as u16;
/// From here on the window says how long a label may be. Before that nobody needs to know.
const NEAR_LONGEST_MM: usize = 135;
/// The narrowest a picture gets, in dots.
const LEAST_PICTURE: usize = 32;
/// The letters of a line that a picture takes, in points: bigger ones would make the line taller than it.
const PICTURE_LINE: f32 = 16.0;

/// What is open over the sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Panel {
    #[default]
    None,
    Icons,
    Qr,
    Barcode,
    Shapes,
    /// The picture that is alone in its part.
    Picture,
    Fonts,
    Print,
    /// The settings of a ready-made ticket, on a small screen.
    Ticket,
    About,
}

/// A measure of the part being typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    Width,
    Height,
}

/// The page of ready-made labels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gallery {
    #[default]
    Closed,
    Open,
    /// With the tickets of one family shown too.
    Family(Family),
}

/// A label to fill in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    Receipt,
    Gift,
    Spice,
    Blank,
}

impl Template {
    pub const ALL: [Template; 4] = [Template::Receipt, Template::Gift, Template::Spice, Template::Blank];

    pub fn name(self) -> &'static str {
        match self {
            Template::Receipt => "Receipt",
            Template::Gift => "Gift tag",
            Template::Spice => "Spice jar",
            Template::Blank => "Blank",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Template::Receipt => "Items, prices and a total",
            Template::Gift => "To and from, in a frame",
            Template::Spice => "Printed lengthwise",
            Template::Blank => "Start from nothing",
        }
    }

    /// It is printed along the paper.
    pub fn turned(self) -> bool {
        self == Template::Spice
    }

    pub fn lines(self) -> Vec<Line> {
        let pen = |points: f32, bold: bool, align: Align| Pen { px: rich::points_to_dots(points), bold, align, ..Pen::of(&TextOpts::default()) };
        let line = |words: &str, points: f32, bold: bool, align: Align| Line::new(words, pen(points, bold, align));
        let part = |words: &str, points: f32, bold: bool, align: Align, share: f32| Line { beside: true, share, ..line(words, points, bold, align) };
        let divider = || line(":divider:", 8.0, false, Align::Center);
        match self {
            Template::Receipt => {
                let mut out = vec![line("Your shop", 20.0, true, Align::Center), divider()];
                for _ in 0..3 {
                    out.push(Line { share: 2.0, ..line("Item", 13.0, false, Align::Left) });
                    out.push(part("0.00", 13.0, false, Align::Right, 1.0));
                }
                out.push(divider());
                out.push(line("Total", 16.0, true, Align::Left));
                out.push(part("0.00", 16.0, true, Align::Right, 1.0));
                out.push(line("Thank you :emoji-smile:", 12.0, false, Align::Center));
                out
            }
            Template::Gift => {
                let deco = Some(Deco::new(1, Shape::named("art-nouveau")));
                vec![
                    Line { deco, ..line("To", 14.0, false, Align::Center) },
                    Line { deco, ..line("Name", 22.0, true, Align::Center) },
                    line(":gift-fill: From: Name", 14.0, false, Align::Center),
                ]
            }
            Template::Spice => vec![line(":flower1:", 58.0, false, Align::Center), part("Spice\n:divider:\nOpened on", 20.0, true, Align::Left, 1.8)],
            Template::Blank => vec![line("", 16.0, false, Align::Left)],
        }
    }
}

/// What the window keeps about the sheet besides its lines.
pub struct Desk {
    pub open: Panel,
    /// The lines as they were when the panel opened, and the one being typed: "Cancel" puts them back.
    before: Option<(Vec<Line>, usize)>,
    pub gallery: Gallery,
    /// Printed along the paper instead of across it.
    pub turned: bool,
    /// The length of a turned label in millimetres; `None` for as long as its text.
    pub length_mm: Option<u16>,
    /// The box the length is typed in, in centimetres.
    pub length_text: TextEdit,
    /// Where each line is on the picture of the paper, in dots.
    pub spots: Vec<Spot>,
    /// Where the first dot of the ticket is on that picture, and how big the picture is, in points.
    pub at: (f32, f32),
    pub size: (f32, f32),
    /// The picture of the paper is turned so that a label along the paper reads across.
    pub lying: bool,
    /// The line a press started on, while the button is down.
    pub pressed: Option<usize>,
    /// A border between two parts being dragged: the part after it, and the first part's columns.
    pub border: Option<(usize, f32)>,
    /// A shape being pulled by one of its handles: the box it had, and which way the handle is.
    pub pulling: Option<([usize; 4], (i8, i8))>,
    /// The measure being typed beside the paper, and what is typed.
    pub measuring: Option<Measure>,
    pub measure_text: TextEdit,
    /// The code being typed for a barcode, and its kind.
    pub barcode: TextEdit,
    pub bars: CodeKind,
    /// Why the last code or picture could not be added.
    pub refused: Option<String>,
    /// The characters the code being changed takes, when the panel was opened on one.
    pub replaces: Option<Range<usize>>,
    /// Small pictures of the ready-made labels, drawn the first time the page is opened.
    pub samples: Vec<Image>,
    /// The shapes of the decorations, for their buttons, in the order of `Shape::all`.
    pub shapes: Vec<Image>,
    /// The pictures of the label, small and as they are, by their files.
    pub thumbs: HashMap<String, Option<Image>>,
    /// The page of the icons that is open, and what is looked for in all of them.
    pub kind: Kind,
    pub icon_search: TextEdit,
    /// The icons drawn so far, by name. One that cannot be drawn is not tried twice.
    pub tiles: HashMap<&'static str, Option<Image>>,
    pub font_search: TextEdit,
    /// The names of the typefaces in their own letters, in ink for a dark row or a light one, with their
    /// size in points. `None` for a typeface with no letters to write its name.
    pub names: HashMap<(&'static str, bool), Option<(Image, f32, f32)>>,
    /// The menu of a part, and where in the window it was asked for.
    pub menu: Option<(usize, (f32, f32))>,
    /// The part that was copied or cut.
    pub copied: Option<Line>,
    /// What "−", "Cut cell" and "Paste cell" changed, the last at the end.
    removed: Vec<Removed>,
}

/// The sheet before lines were taken out, and the words that were left: Ctrl+Z puts it back only
/// while nothing else was written.
struct Removed {
    lines: Vec<Line>,
    at: usize,
    left: Vec<(bool, String)>,
}

impl Default for Desk {
    fn default() -> Self {
        Desk {
            open: Panel::None,
            before: None,
            gallery: Gallery::Closed,
            turned: false,
            length_mm: None,
            length_text: TextEdit::new("6"),
            spots: Vec::new(),
            at: (0.0, 0.0),
            size: (0.0, 0.0),
            lying: false,
            pressed: None,
            border: None,
            pulling: None,
            measuring: None,
            measure_text: TextEdit::new(""),
            barcode: TextEdit::new(""),
            bars: CodeKind::Code128,
            refused: None,
            replaces: None,
            samples: Vec::new(),
            shapes: Vec::new(),
            thumbs: HashMap::new(),
            kind: Kind::default(),
            icon_search: TextEdit::new(""),
            tiles: HashMap::new(),
            font_search: TextEdit::new(""),
            names: HashMap::new(),
            menu: None,
            copied: None,
            removed: Vec::new(),
        }
    }
}

/// The byte where character `index` starts.
fn byte_at(text: &str, index: usize) -> usize {
    text.char_indices().nth(index).map_or(text.len(), |(b, _)| b)
}

/// How many characters there are before a byte.
fn index_at(text: &str, byte: usize) -> usize {
    text.char_indices().take_while(|(b, _)| *b < byte).count()
}

/// The word round character `index`: letters and digits, or whatever single character is there.
fn word_at(text: &str, index: usize) -> Range<usize> {
    let chars: Vec<char> = text.chars().collect();
    let word = |i: usize| chars.get(i).is_some_and(|c| c.is_alphanumeric());
    let at = if word(index) || index == 0 { index } else { index - 1 };
    if !word(at) {
        return index.min(chars.len())..(index + 1).min(chars.len());
    }
    let start = (0..=at).rev().take_while(|i| word(*i)).last().unwrap_or(at);
    let end = (at..chars.len()).take_while(|i| word(*i)).last().unwrap_or(at) + 1;
    start..end
}

/// The next whole millimetre up or down from a measure in dots.
fn whole_mm(dots: usize, by: i32) -> usize {
    let mm = dots as f32 / render::DOTS_PER_MM as f32;
    let mm = if by > 0 { (mm + 0.05).floor() + 1.0 } else { (mm - 0.05).ceil() - 1.0 };
    if by == 0 { dots } else { (mm.max(1.0) * render::DOTS_PER_MM as f32) as usize }
}

/// Straight-alpha pixels turned a quarter clockwise.
fn turn_rgba(w: u32, h: u32, px: &[u8]) -> (u32, u32, Vec<u8>) {
    let (w, h) = (w as usize, h as usize);
    let mut out = vec![0; px.len()];
    for y in 0..h {
        for x in 0..w {
            let (from, to) = ((y * w + x) * 4, (x * h + (h - 1 - y)) * 4);
            out[to..to + 4].copy_from_slice(&px[from..from + 4]);
        }
    }
    (h as u32, w as u32, out)
}

impl App {
    // ---- the caret -----------------------------------------------------------------------------

    /// The new window shows lines on the paper itself.
    pub fn on_desk(&self) -> bool {
        !self.classic && self.mode == Mode::Text && self.styles_lines()
    }

    /// The parts of the row a line is on.
    pub fn row_of(&self, index: usize) -> Range<usize> {
        let start = (0..=index.min(self.lines.len().saturating_sub(1))).rev().find(|i| *i == 0 || !self.lines[*i].beside).unwrap_or(0);
        let end = (start + 1..self.lines.len()).find(|i| !self.lines[*i].beside).unwrap_or(self.lines.len());
        start..end
    }

    /// Give the keys to the line being typed.
    pub fn focus_line(&mut self) {
        let at = self.line_at;
        for (i, line) in self.lines.iter_mut().enumerate() {
            line.text.focused = i == at;
        }
    }

    /// The caret is on the paper from the start: the first thing to do is write. A snapshot's scene
    /// has already chosen its lines, and a new app its only one: they still need the keys.
    pub fn open_desk(&mut self) {
        if self.lines.iter().any(|l| l.picked) {
            self.focus_line();
        } else {
            self.pick_line(0);
        }
    }

    /// Put the caret before character `index` of a line, picking that line alone.
    pub fn place_caret(&mut self, line: usize, index: usize) {
        self.pick_line(line);
        if let Some(line) = self.lines.get_mut(self.line_at) {
            let byte = byte_at(&line.text.text, index);
            line.text.set_caret(byte);
        }
    }

    /// The character the caret of the typed line is before.
    fn caret_index(&self) -> usize {
        self.lines.get(self.line_at).map_or(0, |l| index_at(&l.text.text, l.text.focus))
    }

    /// Where the caret is drawn, in dots.
    pub fn caret_stop(&self) -> Option<Stop> {
        let stops = &self.desk.spots.get(self.line_at)?.2;
        stops.get(self.caret_index()).or_else(|| stops.last()).copied()
    }

    /// The boxes that light what is selected in the typed line, in dots: x, y, width, height.
    pub fn selection_boxes(&self) -> Vec<(f32, f32, f32, f32)> {
        let (Some(line), Some(spot)) = (self.lines.get(self.line_at), self.desk.spots.get(self.line_at)) else { return Vec::new() };
        if line.photo().is_some() {
            return Vec::new();
        }
        let (a, b) = line.text.range();
        let (a, b) = (index_at(&line.text.text, a), index_at(&line.text.text, b));
        let mut out: Vec<(f32, f32, f32, f32)> = Vec::new();
        for s in spot.2.get(a..b.min(spot.2.len())).unwrap_or_default().iter().filter(|s| s.w > 0.0) {
            match out.last_mut() {
                Some(last) if last.1 == s.y && (last.0 + last.2 - s.x).abs() < 0.5 => last.2 = s.x + s.w - last.0,
                _ => out.push((s.x, s.y, s.w, s.h)),
            }
        }
        out
    }

    /// The line and the character nearest to a point of the ticket, in dots.
    pub fn hit(&self, x: f32, y: f32) -> Option<(usize, usize)> {
        let off = |r: &Range<usize>, v: f32| (r.start as f32 - v).max(v - r.end as f32).max(0.0);
        let far = |s: &Spot| off(&s.1, y) * 4.0 + off(&s.0, x);
        let spots = &self.desk.spots[..self.desk.spots.len().min(self.lines.len())];
        let (line, spot) = spots.iter().enumerate().min_by(|(_, a), (_, b)| far(a).total_cmp(&far(b)))?;
        let away = |s: &Stop| (s.y - s.over - y).max(y - s.y - s.h - s.over).max(0.0) * 1000.0 + (s.x - x).abs();
        let index = spot.2.iter().enumerate().min_by(|(_, a), (_, b)| away(a).total_cmp(&away(b))).map_or(0, |(i, _)| i);
        Some((line, index))
    }

    /// The code, picture or divider under a point of a line, by the character it is.
    fn object_under(&self, line: usize, x: f32, y: f32) -> Option<(Range<usize>, Object)> {
        let stops = &self.desk.spots.get(line)?.2;
        let on_row = stops.get(self.hit(x, y)?.1)?.y;
        let index = stops.iter().position(|s| s.y == on_row && x >= s.x && x < s.x + s.w)?;
        let text = &self.lines.get(line)?.text;
        let (from, to) = (byte_at(&text.text, index), byte_at(&text.text, index + 1));
        let (range, name) = text.pills().find(|(r, _)| r.start < to && r.end > from)?;
        Some((range, Object::parse(name)?))
    }

    /// A press on the paper, at a point of the ticket: the caret goes there. Two clicks take a word,
    /// or open the code that is there; three take the whole line. Shift and Ctrl pick more parts.
    pub fn press_paper(&mut self, x: f32, y: f32, clicks: u32, shift: bool, ctrl: bool) {
        let Some((line, index)) = self.hit(x, y) else {
            self.pick_line(self.line_at);
            return;
        };
        self.desk.pressed = Some(line);
        if shift || ctrl {
            self.press_line(line, shift, ctrl);
            self.focus_line();
            return;
        }
        if self.lines[line].photo().is_some() {
            self.place_caret(line, usize::MAX);
            if clicks == 2 {
                self.toggle_panel(Panel::Picture);
            }
            return;
        }
        let object = self.object_under(line, x, y);
        self.place_caret(line, index);
        if let Some((range, object)) = object {
            self.lines[line].text.set_selection(range.start, range.end);
            if clicks == 2 {
                self.open_object(range, object);
            }
        } else if clicks >= 2 {
            let text = &mut self.lines[line].text;
            let chars = if clicks == 2 { word_at(&text.text, index) } else { 0..text.text.chars().count() };
            let (a, b) = (byte_at(&text.text, chars.start), byte_at(&text.text, chars.end));
            text.set_selection(a, b);
        }
    }

    /// The pointer moved with the button down: letters are selected inside a line, and whole parts
    /// when it leaves it.
    pub fn drag_paper(&mut self, x: f32, y: f32) {
        let (Some(from), Some((line, index))) = (self.desk.pressed, self.hit(x, y)) else { return };
        if from >= self.lines.len() {
            return;
        }
        if line == from {
            if self.lines.iter().filter(|l| l.picked).count() > 1 {
                self.pick_range(from, from);
            }
            let text = &mut self.lines[from].text;
            let byte = byte_at(&text.text, index);
            text.set_selection(text.anchor, byte);
        } else if !self.lines[line].picked || self.lines.iter().filter(|l| l.picked).count() != line.abs_diff(from) + 1 {
            self.press_line(line, true, false);
        }
    }

    /// Up or Down on the paper: to the nearest place on the line of letters above or below, in any part.
    pub fn move_caret_line(&mut self, down: bool) -> bool {
        let Some(now) = self.caret_stop() else { return false };
        let middle = |s: &Stop| s.y + s.h / 2.0;
        let mut best: Option<(f32, usize, usize)> = None;
        for (line, spot) in self.desk.spots.iter().enumerate().take(self.lines.len()) {
            for (index, s) in spot.2.iter().enumerate() {
                let gone = if down { s.y - (now.y + now.h) } else { now.y - (s.y + s.h) };
                if gone < -0.3 * now.h.min(s.h) || (middle(s) - middle(&now)).abs() < 1.0 {
                    continue;
                }
                // The nearest line first, and on it the nearest column.
                let far = (gone.max(0.0) / 8.0).round() * 2000.0 + (s.x - now.x).abs();
                if best.is_none_or(|b| far < b.0) {
                    best = Some((far, line, index));
                }
            }
        }
        let Some((_, line, index)) = best else { return false };
        self.place_caret(line, index);
        true
    }

    /// Left at the start of a part, or Right at its end: on to the next one.
    pub fn leave_part(&mut self, forward: bool) -> bool {
        let Some(line) = self.lines.get(self.line_at) else { return false };
        let (a, b) = line.text.range();
        if line.photo().is_none() && (a != b || a != if forward { line.text.text.len() } else { 0 }) {
            return false;
        }
        self.next_part(forward, !forward)
    }

    /// To the part after this one or before it, at its end or its start.
    pub fn next_part(&mut self, forward: bool, at_end: bool) -> bool {
        let to = if forward { Some(self.line_at + 1) } else { self.line_at.checked_sub(1) };
        let Some(to) = to.filter(|t| *t < self.lines.len()) else { return false };
        self.place_caret(to, if at_end { usize::MAX } else { 0 });
        true
    }

    // ---- lines and their parts -------------------------------------------------------------------

    /// Take lines out, keeping every row in order: the first part left of a row starts it.
    fn drop_lines(&mut self, gone: impl Fn(usize) -> bool) {
        let mut starts_row = false;
        let mut index = 0;
        self.lines.retain_mut(|line| {
            let out = gone(index);
            index += 1;
            if out {
                starts_row = !line.beside || starts_row;
                return false;
            }
            if std::mem::take(&mut starts_row) {
                line.beside = false;
            }
            true
        });
        if self.lines.is_empty() {
            self.lines.push(Line::new("", Pen::of(&self.text_opts)));
        }
        self.lines[0].beside = false;
    }

    /// There is room for `more` lines, or the window says there is not.
    fn room_for(&mut self, more: usize) -> bool {
        if self.lines.len() + more <= rich::MAX_PARAGRAPHS {
            return true;
        }
        self.error = Some(format!("A ticket takes at most {} lines.", rich::MAX_PARAGRAPHS));
        self.touch();
        false
    }

    /// Enter: what is after the caret goes to a new line. Under a divided line comes another divided
    /// alike, so a list of items and prices goes on by itself; an empty one becomes a plain line.
    pub fn break_line(&mut self) {
        self.sync_lines();
        let at = self.line_at.min(self.lines.len() - 1);
        let row = self.row_of(at);
        if row.len() > 1 {
            if row.clone().all(|i| self.lines[i].words().trim().is_empty()) {
                let first = row.start;
                self.drop_lines(|i| row.contains(&i) && i != first);
                let line = &mut self.lines[first];
                (line.share, line.wide, line.tall, line.filler) = (1.0, None, None, false);
                self.pick_line(first);
                return;
            }
            if !self.room_for(row.len()) {
                return;
            }
            let new: Vec<Line> = row.clone().map(|i| self.fresh(i, row.end)).collect();
            self.lines.splice(row.end..row.end, new);
            self.pick_line(row.end);
            return;
        }
        if !self.room_for(1) {
            return;
        }
        let fresh = self.fresh(at, at + 1);
        let line = &mut self.lines[at];
        if line.photo().is_some() {
            line.text.set_caret(line.text.text.len());
        }
        let (a, b) = line.text.range();
        let after = line.words_in(b, line.text.text.len());
        if b < line.text.text.len() || a != b {
            line.text.set_selection(a, line.text.text.len());
            line.text.insert("");
        }
        let new = Line { text: Line::new(&after, line.pen).text, ..fresh };
        self.lines.insert(at + 1, new);
        self.place_caret(at + 1, 0);
    }

    /// Backspace at the start of a line: it joins the one above, as in a word processor. An empty
    /// part goes away, and the caret steps back into the part before it.
    pub fn join_back(&mut self) -> bool {
        let at = self.line_at;
        let Some(line) = self.lines.get(at) else { return false };
        if line.text.range() != (0, 0) || self.lines.len() < 2 {
            return false;
        }
        let empty = line.text.text.is_empty();
        if at == 0 {
            if !empty {
                return false;
            }
            self.drop_lines(|i| i == 0);
            self.place_caret(0, 0);
            return true;
        }
        if empty {
            self.drop_lines(|i| i == at);
            self.place_caret(at - 1, usize::MAX);
            return true;
        }
        let whole = |r: Range<usize>| r.len() == 1;
        if self.lines[at - 1].text.text.is_empty() && whole(self.row_of(at - 1)) {
            self.drop_lines(|i| i == at - 1);
            self.place_caret(at - 1, 0);
        } else if whole(self.row_of(at)) && whole(self.row_of(at - 1)) && line.photo().is_none() && self.lines[at - 1].photo().is_none() {
            let words = line.words();
            let end = self.lines[at - 1].text.text.chars().count();
            self.drop_lines(|i| i == at);
            self.place_caret(at - 1, usize::MAX);
            self.lines[at - 1].write(&words);
            self.place_caret(at - 1, end);
        } else {
            self.place_caret(at - 1, usize::MAX);
        }
        true
    }

    /// Take the picked lines out.
    pub fn remove_picked(&mut self) {
        self.sync_lines();
        let first = self.lines.iter().position(|l| l.picked).unwrap_or(self.line_at);
        let picked: Vec<bool> = self.lines.iter().enumerate().map(|(i, l)| l.picked || i == self.line_at).collect();
        self.take_out(|i| picked[i], first.saturating_sub(1));
    }

    /// There is something "−" can take out: anything but a lone empty line.
    pub fn can_remove(&self) -> bool {
        self.lines.len() > 1 || self.lines.first().is_some_and(|l| !l.text.text.is_empty() || l.deco.is_some())
    }

    /// "−": the part being typed goes, or the whole line when it has no other part.
    pub fn remove_part(&mut self) {
        self.sync_lines();
        if !self.can_remove() {
            return;
        }
        let at = self.line_at.min(self.lines.len() - 1);
        let row = self.row_of(at);
        // The caret stays on the same row while there is one.
        let next = if row.len() > 1 && at == row.start { at } else { at.saturating_sub(1) };
        self.take_out(|i| i == at, next);
    }

    fn take_out(&mut self, gone: impl Fn(usize) -> bool, next: usize) {
        let (lines, at) = (self.lines.clone(), self.line_at);
        self.drop_lines(gone);
        self.place_caret(next.min(self.lines.len() - 1), usize::MAX);
        self.remember(lines, at);
    }

    /// Keep the lines as they were before a change, for Ctrl+Z.
    fn remember(&mut self, lines: Vec<Line>, at: usize) {
        const KEPT: usize = 50;
        if self.desk.removed.len() >= KEPT {
            self.desk.removed.remove(0);
        }
        let left = self.said();
        self.desk.removed.push(Removed { lines, at, left });
        self.touch();
    }

    // ---- a part cut, copied and pasted whole -------------------------------------------------------------

    /// The right button on the paper: the menu of the part that is there.
    pub fn open_menu(&mut self, x: f32, y: f32, window: (f32, f32)) {
        self.sync_lines();
        let Some((line, index)) = self.hit(x, y) else { return };
        if self.line_at != line || self.picked_count() > 1 {
            self.place_caret(line, index);
        }
        self.desk.menu = Some((line, window));
        self.touch();
    }

    pub fn close_menu(&mut self) {
        self.desk.menu = None;
        self.focus_line();
        self.touch();
    }

    pub fn copy_cell(&mut self) {
        if let Some((at, _)) = self.desk.menu {
            self.desk.copied = self.lines.get(at).cloned();
        }
        self.close_menu();
    }

    /// The part stays, empty and with nothing round it.
    pub fn cut_cell(&mut self) {
        let Some((at, _)) = self.desk.menu.filter(|m| m.0 < self.lines.len()) else { return };
        self.copy_cell();
        let before = (self.lines.clone(), self.line_at);
        let line = &mut self.lines[at];
        line.text = TextEdit::new("");
        line.deco = None;
        line.pen.invert = false;
        self.changed_cell(at, before);
    }

    /// What was copied takes the place of what is in the part, which keeps its own width and height.
    pub fn paste_cell(&mut self) {
        let Some((at, _)) = self.desk.menu.filter(|m| m.0 < self.lines.len()) else { return };
        let Some(copied) = self.desk.copied.clone() else { return };
        let before = (self.lines.clone(), self.line_at);
        // A decoration of its own, even when the one copied was round more parts.
        let id = self.lines.iter().filter_map(|l| l.deco).map(|d| d.id).max().unwrap_or(0) + 1;
        let line = &mut self.lines[at];
        line.text = Line::new(&copied.words(), copied.pen).text;
        line.pen = copied.pen;
        line.deco = copied.deco.map(|d| Deco { id, ..d });
        line.filler = false;
        self.close_menu();
        self.changed_cell(at, before);
    }

    fn changed_cell(&mut self, at: usize, (lines, was): (Vec<Line>, usize)) {
        self.follow_lines();
        self.place_caret(at, usize::MAX);
        self.remember(lines, was);
    }

    fn said(&self) -> Vec<(bool, String)> {
        self.lines.iter().map(|l| (l.beside, l.words())).collect()
    }

    /// Ctrl+Z puts back what was last taken out. When something was written since, undoing that comes
    /// first, and it is the text box that does it.
    pub fn put_back(&mut self) -> bool {
        if self.desk.removed.last().is_none_or(|r| r.left != self.said()) {
            return false;
        }
        let Some(back) = self.desk.removed.pop() else { return false };
        self.lines = back.lines;
        self.follow_lines();
        self.pick_line(back.at);
        self.touch();
        true
    }

    /// An empty line like `index`, to go in before `next`. A decoration stays where it was put, and its
    /// white ink with it; only a line that goes in the middle of one is in it too.
    fn fresh(&self, index: usize, next: usize) -> Line {
        let mut new = self.lines[index].like();
        if let Some(deco) = new.deco {
            if !self.lines[next..].iter().any(|l| l.deco.is_some_and(|d| d.id == deco.id)) {
                new.deco = None;
                new.pen.invert = false;
            }
        }
        new
    }

    /// Another part beside the line being typed. After a word on the left it is set to the right, where a
    /// price goes.
    pub fn divide_line(&mut self) {
        self.sync_lines();
        let at = self.line_at.min(self.lines.len() - 1);
        if self.row_of(at).len() >= MAX_PARTS {
            self.error = Some(format!("A line takes at most {MAX_PARTS} parts."));
            self.touch();
            return;
        }
        if !self.room_for(1) {
            return;
        }
        let mut new = Line { beside: true, wide: None, filler: false, ..self.fresh(at, at + 1) };
        if new.pen.align == Align::Left {
            new.pen.align = Align::Right;
        }
        self.lines.insert(at + 1, new);
        self.pick_line(at + 1);
    }

    /// Start moving the border before part `index`.
    pub fn border_grab(&mut self, index: usize) {
        let wide = |i: usize| self.desk.spots.get(i).map(|s| s.0.len() as f32);
        self.desk.border = index.checked_sub(1).and_then(wide).map(|w| (index, w));
    }

    /// The border was dragged `by` dots from where it was: the two parts beside it share their room anew.
    pub fn border_move(&mut self, by: f32) {
        let Some((index, left)) = self.desk.border.filter(|b| b.0 < self.lines.len()) else { return };
        let both = [index - 1, index].iter().filter_map(|i| self.desk.spots.get(*i)).map(|s| s.0.len() as f32).sum::<f32>();
        if both < 60.0 {
            return;
        }
        let left = (left + by).clamp(30.0, both - 30.0);
        // A fixed width changes to where the border is let go, and stays fixed.
        let (first, second) = (self.lines[index - 1].wide.is_some(), self.lines[index].wide.is_some());
        if first || second {
            if first {
                self.lines[index - 1].wide = Some(left.round() as u16);
            }
            if second {
                self.lines[index].wide = Some((both - left).round() as u16);
            }
            self.touch();
            return;
        }
        let left = left / both;
        let shares = self.lines[index - 1].share + self.lines[index].share;
        (self.lines[index - 1].share, self.lines[index].share) = (shares * left, shares * (1.0 - left));
        self.touch();
    }

    /// Move the whole row being typed above the one before it, or below the next.
    pub fn move_row(&mut self, up: bool) {
        self.sync_lines();
        let row = self.row_of(self.line_at);
        let caret = self.caret_index();
        if up && row.start > 0 {
            let other = self.row_of(row.start - 1);
            self.lines[other.start..row.end].rotate_left(other.len());
            self.place_caret(self.line_at - other.len(), caret);
        } else if !up && row.end < self.lines.len() {
            let other = self.row_of(row.end);
            self.lines[row.start..other.end].rotate_left(row.len());
            self.place_caret(self.line_at + other.len(), caret);
        }
    }

    // ---- the measures of a part ------------------------------------------------------------------

    /// The width or the height of the part being typed, in dots, as it is on the paper.
    pub fn measured(&self, side: Measure) -> Option<usize> {
        let spot = self.desk.spots.get(self.line_at)?;
        Some(if side == Measure::Width { spot.0.len() } else { spot.1.len() })
    }

    /// The same in words: "30 mm", "12.5 mm".
    pub fn measure_label(&self, side: Measure) -> String {
        let mm = self.measured(side).unwrap_or(0) as f32 / render::DOTS_PER_MM as f32;
        let tenths = (mm * 10.0).round() / 10.0;
        if tenths.fract() == 0.0 { format!("{tenths:.0} mm") } else { format!("{tenths:.1} mm") }
    }

    /// Somebody chose this measure, so it stays whatever is written.
    pub fn is_fixed(&self, side: Measure) -> bool {
        let Some(line) = self.lines.get(self.line_at) else { return false };
        match side {
            Measure::Width => line.wide.is_some(),
            Measure::Height => self.lines[self.row_of(self.line_at)].iter().any(|l| l.tall.is_some()),
        }
    }

    /// A press on a measure: it becomes a box with the number selected, to write another.
    pub fn start_measuring(&mut self, side: Measure) {
        self.sync_lines();
        let label = self.measure_label(side);
        let number = label.trim_end_matches(" mm");
        let mut text = TextEdit::new(number);
        text.set_selection(0, number.len());
        text.focused = true;
        self.desk.measure_text = text;
        self.desk.measuring = Some(side);
        self.lines.iter_mut().for_each(|l| l.text.focused = false);
        self.touch();
    }

    pub(super) fn stop_measuring(&mut self) {
        self.desk.measuring = None;
        self.desk.measure_text.focused = false;
    }

    /// Escape: the measure stays as it was, and the keys go back to the line.
    pub fn leave_measure(&mut self) {
        self.stop_measuring();
        self.focus_line();
        self.touch();
    }

    /// Enter in the box. What is not a number leaves the measure as it was.
    pub fn measure_typed(&mut self) {
        let Some(side) = self.desk.measuring else { return };
        let said = self.desk.measure_text.display().0.trim().to_ascii_lowercase().replace(',', ".");
        let mm = said.trim_end_matches("mm").trim().parse::<f32>().ok().filter(|mm| mm.is_finite() && *mm > 0.0);
        self.leave_measure();
        if let Some(mm) = mm {
            let dots = (mm * render::DOTS_PER_MM as f32).round().min(60_000.0) as usize;
            match side {
                Measure::Width => self.fix_width(dots),
                Measure::Height => self.fix_height(dots),
            }
        }
    }

    /// The label is close to the longest one.
    pub fn near_longest(&self) -> bool {
        self.on_desk() && !self.shows_blank_sheet() && self.composed.as_ref().is_ok_and(|b| b.height >= NEAR_LONGEST_MM * render::DOTS_PER_MM)
    }

    /// Say that a measure went past what the paper has, when it did.
    fn most(&mut self, asked: usize, most: usize) -> usize {
        if asked > most {
            let mm = most / render::DOTS_PER_MM;
            self.error = Some(if most == rich::MAX_LENGTH { format!("Max {mm} mm.") } else { format!("There is room for {mm} mm here.") });
        }
        asked.clamp(rich::LEAST, most.max(rich::LEAST))
    }

    /// Fix the width of the part being typed. Across the paper a line has 48 mm: what this part leaves goes
    /// to the others that are not fixed, or to an empty part that appears beside it. Along the paper the
    /// label grows instead.
    pub fn fix_width(&mut self, dots: usize) {
        self.sync_lines();
        self.error = None;
        let at = self.line_at.min(self.lines.len() - 1);
        let row = self.row_of(at);
        let across = !self.desk.turned;
        let paper = if across { WIDTH_DOTS } else { rich::MAX_LENGTH };
        let others = |s: &App| -> usize { row.clone().filter(|i| *i != at).map(|i| s.lines[i].wide.map_or(rich::LEAST, usize::from)).sum() };
        let room = paper.saturating_sub(others(self));
        let wide = self.most(dots, room);
        let rest = room - wide.min(room);
        if across && row.len() == 1 && rest >= rich::LEAST {
            if !self.room_for(1) {
                return;
            }
            let filler = Line { beside: true, wide: None, filler: true, ..self.fresh(at, self.lines.len()) };
            self.lines.insert(at + 1, filler);
        }
        self.lines[at].wide = Some(wide as u16);
        self.follow_lines();
        self.touch();
    }

    /// Fix the height of the whole row: its parts stand side by side. The letters fill it until
    /// somebody chooses their size.
    pub fn fix_height(&mut self, dots: usize) {
        self.sync_lines();
        self.error = None;
        let tall = self.most(dots, if self.desk.turned { WIDTH_DOTS } else { rich::MAX_LENGTH });
        for i in self.row_of(self.line_at) {
            let line = &mut self.lines[i];
            if line.tall.is_none() {
                line.pen.fit = true;
            }
            line.tall = Some(tall as u16);
        }
        self.touch();
    }

    /// The padlock: the measure is as big as it takes again, and an empty part that came with it goes.
    pub fn unfix(&mut self, side: Measure) {
        self.sync_lines();
        self.error = None;
        self.stop_measuring();
        let at = self.line_at.min(self.lines.len() - 1);
        match side {
            Measure::Height => {
                for i in self.row_of(at) {
                    self.lines[i].tall = None;
                    self.lines[i].pen.fit = false;
                }
            }
            Measure::Width => {
                self.lines[at].wide = None;
                let row = self.row_of(at);
                if self.lines[row.clone()].iter().all(|l| l.wide.is_none()) {
                    self.drop_fillers(|i| row.contains(&i));
                }
            }
        }
        self.focus_line();
        self.touch();
    }

    /// Take out the parts that only filled a line, while nothing is written in them.
    fn drop_fillers(&mut self, here: impl Fn(usize) -> bool) {
        let gone: Vec<bool> = self.lines.iter().enumerate().map(|(i, l)| here(i) && l.filler && l.beside && l.text.text.is_empty()).collect();
        let before = gone.iter().take(self.line_at).filter(|g| **g).count();
        let typed = gone.get(self.line_at) == Some(&true);
        self.line_at -= before + usize::from(typed);
        self.drop_lines(|i| gone[i]);
        self.follow_lines();
        if typed {
            self.pick_line(self.line_at);
        }
    }

    // ---- decorations -----------------------------------------------------------------------------

    pub fn picked_count(&self) -> usize {
        self.lines.iter().filter(|l| l.picked).count()
    }

    /// The decoration of the line being typed.
    pub fn deco(&self) -> Option<Deco> {
        self.lines.get(self.line_at)?.deco
    }

    /// Change every line inside the decorations of the picked ones.
    fn redecorate(&mut self, change: impl Fn(&mut Option<Deco>)) {
        self.sync_lines();
        let ids: Vec<u32> = self.lines.iter().filter(|l| l.picked).filter_map(|l| l.deco).map(|d| d.id).collect();
        self.lines.iter_mut().filter(|l| l.deco.is_some_and(|d| ids.contains(&d.id))).for_each(|l| change(&mut l.deco));
        self.touch();
    }

    /// One shape round all the picked lines. When it is their shape already, it is only changed.
    pub fn decorate(&mut self, shape: Shape) {
        self.sync_lines();
        let picked: Vec<Option<Deco>> = self.lines.iter().filter(|l| l.picked).map(|l| l.deco).collect();
        let same = picked.first().copied().flatten().filter(|d| picked.iter().all(|p| p.is_some_and(|p| p.id == d.id)));
        if same.is_some() {
            self.change_deco(|d| d.with_shape(shape));
            return;
        }
        let id = self.lines.iter().filter_map(|l| l.deco).map(|d| d.id).max().unwrap_or(0) + 1;
        // A black part goes on being black, inside the shape.
        let look = self.deco().map_or(Deco { filled: self.pen().invert, ..Deco::new(id, shape) }, |d| Deco { id, ..d.with_shape(shape) });
        self.lines.iter_mut().filter(|l| l.picked).for_each(|l| l.deco = Some(look));
        self.touch();
    }

    pub fn undecorate(&mut self) {
        self.redecorate(|d| *d = None);
    }

    fn change_deco(&mut self, change: impl Fn(Deco) -> Deco) {
        self.redecorate(|d| *d = d.map(&change));
    }

    /// White letters on black, or black on white. In a shape it is the shape that turns black, whole.
    pub fn set_ink(&mut self, white: bool) {
        self.restyle(|p| p.invert = white);
        let ids: Vec<u32> = self.lines.iter().filter(|l| l.picked).filter_map(|l| l.deco).map(|d| d.id).collect();
        for l in self.lines.iter_mut() {
            if let Some(d) = l.deco.as_mut().filter(|d| ids.contains(&d.id)) {
                d.filled = white;
                l.pen.invert = white;
            }
        }
    }

    /// The letters being typed are white.
    pub fn white_ink(&self) -> bool {
        self.deco().map_or(self.pen().invert, |d| d.dark())
    }

    pub fn thicken_deco(&mut self, up: bool) {
        self.change_deco(|d| Deco { thick: step(d.thick, 1, up).clamp(shape::MIN_THICK, shape::MAX_THICK), ..d });
    }

    pub fn line_deco(&mut self, line: shape::Line) {
        self.change_deco(|d| Deco { line, ..d });
    }

    pub fn scale_deco(&mut self, up: bool) {
        self.change_deco(|d| Deco { scale: step(d.scale, 25, up).clamp(shape::LEAST_SCALE, shape::MOST_SCALE), ..d });
    }

    fn reform_deco(&mut self, change: impl Fn(Form) -> Form) {
        self.change_deco(|d| match d.shape {
            Shape::Made(form) => d.with_shape(Shape::Made(change(form).tame())),
            _ => d,
        });
    }

    pub fn sides_deco(&mut self, up: bool) {
        self.reform_deco(|f| Form { sides: step(f.sides, 1, up), ..f });
    }

    /// Half a millimetre at a time, and past the last one as round as it goes.
    pub fn round_deco(&mut self, up: bool) {
        self.reform_deco(|f| Form { radius: if f.radius > Form::MOST_RADIUS && !up { Form::MOST_RADIUS } else { step(f.radius, 1, up) }, ..f });
    }

    pub fn deepen_deco(&mut self, up: bool) {
        self.reform_deco(|f| Form { depth: step(f.depth, 5, up), ..f });
    }

    // ---- the size of a shape ---------------------------------------------------------------------------

    /// Where the shape round the line being typed is on the label: left, top, width and height.
    pub fn deco_box(&self) -> Option<[usize; 4]> {
        self.deco()?;
        self.desk.spots.get(self.line_at)?.4
    }

    /// Round its text, or as big as there is room for.
    pub fn fit_deco(&mut self, largest: bool) {
        let size = if largest { Size::Largest } else { Size::Auto };
        self.change_deco(|d| Deco { size, ..d });
    }

    /// A millimetre more or less across and down, from the size it is drawn at.
    pub fn step_deco(&mut self, across: i32, down: i32) {
        let Some([_, _, w, h]) = self.deco_box() else { return };
        self.size_deco(whole_mm(w, across), whole_mm(h, down));
    }

    /// The width of the parts of this line that are not fixed, and how many there are beside this one.
    fn shared(&self) -> (usize, Vec<usize>) {
        let free: Vec<usize> = self.row_of(self.line_at).filter(|i| self.lines[*i].wide.is_none()).collect();
        let shared = free.iter().filter_map(|i| self.desk.spots.get(*i)).map(|s| s.0.len()).sum();
        (shared, free.into_iter().filter(|i| *i != self.line_at).collect())
    }

    /// How wide the part being typed can get: a fixed one no more than it is, and the others of the line
    /// keep room for a letter.
    fn widest(&self) -> usize {
        let part = self.desk.spots.get(self.line_at).map_or(0, |s| s.0.len());
        if self.lines[self.line_at].wide.is_some() {
            return part;
        }
        if self.desk.turned && self.desk.length_mm.is_none() {
            return rich::MAX_LENGTH;
        }
        let (shared, others) = self.shared();
        shared.saturating_sub(others.len() * rich::LEAST).max(part)
    }

    /// Make the part being typed at least `wide` dots, with room the others give it.
    fn widen(&mut self, wide: usize) {
        let part = self.desk.spots.get(self.line_at).map_or(0, |s| s.0.len());
        let (shared, others) = self.shared();
        if self.lines[self.line_at].wide.is_none() && !self.desk.turned && !others.is_empty() && wide > part && wide < shared {
            let theirs: f32 = others.iter().map(|i| self.lines[*i].share).sum();
            self.lines[self.line_at].share = theirs * wide as f32 / (shared - wide) as f32;
        }
    }

    /// Give the shape a size in dots. Its part grows with it, up to the paper; a fixed part does not.
    pub fn size_deco(&mut self, wide: usize, tall: usize) {
        let (Some(deco), Some(spot)) = (self.deco(), self.desk.spots.get(self.line_at)) else { return };
        let part = spot.0.len();
        let alone = self.lines.iter().filter(|l| l.deco.is_some_and(|d| d.id == deco.id)).count() == 1;
        let roll = if self.desk.turned { WIDTH_DOTS } else { rich::MAX_LENGTH };
        let down = self.lines[self.line_at].tall.filter(|_| alone).map_or(roll, usize::from);
        // A shape round several parts has the room it has.
        let most = if alone { self.widest().max(part) } else if self.desk.turned { rich::MAX_LENGTH } else { WIDTH_DOTS };
        let mut wide = wide.clamp(usize::from(shape::LEAST_WIDE), most.max(usize::from(shape::LEAST_WIDE)));
        if !deco.shape.is_box() {
            wide = wide.min((deco.shape.ratio(wide as f32) * down as f32) as usize);
        }
        let tall = tall.clamp(usize::from(shape::LEAST_WIDE), down);
        if alone {
            self.widen(wide);
        }
        self.change_deco(|d| Deco { size: Size::Fixed(wide as u16, tall as u16), ..d });
    }

    /// What the handles are round: the picture, or the shape.
    pub fn grip_box(&self) -> Option<[usize; 4]> {
        if self.photo().is_some() { self.photo_box() } else { self.deco_box() }
    }

    /// The picture that is all there is in the part being typed.
    pub fn photo(&self) -> Option<(String, Wide)> {
        self.lines.get(self.line_at)?.photo()
    }

    /// Where it is on the label: left, top, width and height.
    pub fn photo_box(&self) -> Option<[usize; 4]> {
        self.photo()?;
        self.desk.spots.get(self.line_at)?.5
    }

    fn write_photo(&mut self, path: String, wide: Wide) {
        let line = &mut self.lines[self.line_at];
        let focused = line.text.focused;
        line.text = Line::new(&format!(":{}:", Object::Picture { path, wide }.name()), line.pen).text;
        line.text.focused = focused;
        self.follow_lines();
        self.touch();
    }

    /// Another picture or another size, in the same part. Ctrl+Z still takes back what came before.
    fn change_photo(&mut self, path: String, wide: Wide) {
        let was = self.said();
        self.write_photo(path, wide);
        let now = self.said();
        if let Some(last) = self.desk.removed.last_mut().filter(|r| r.left == was) {
            last.left = now;
        }
    }

    /// As wide as pictures go in, or as big as there is room for.
    pub fn fit_photo(&mut self, largest: bool) {
        if let Some((path, _)) = self.photo() {
            self.change_photo(path, if largest { Wide::Largest } else { Wide::Auto });
        }
    }

    /// A millimetre wider or narrower, from the size it is drawn at.
    pub fn step_photo(&mut self, up: bool) {
        if let Some([_, _, w, _]) = self.photo_box() {
            self.size_photo(whole_mm(w, if up { 1 } else { -1 }));
        }
    }

    /// Give the picture a width in dots, and the height that goes with it. Its part grows with it, up to
    /// the paper; a fixed one does not.
    pub fn size_photo(&mut self, wide: usize) {
        let (Some((path, _)), Some([_, _, w, h])) = (self.photo(), self.photo_box()) else { return };
        let roll = if self.desk.turned { WIDTH_DOTS } else { rich::MAX_LENGTH };
        let down = self.lines[self.line_at].tall.map_or(roll - rich::PHOTO_OVER.1, |t| usize::from(t).saturating_sub(rich::PHOTO_OVER.0));
        let most = self.widest().saturating_sub(rich::PHOTO_SIDE).min(down * w / h.max(1)).min(Wide::Largest.dots());
        let wide = wide.min(most).max(LEAST_PICTURE);
        self.widen(wide + rich::PHOTO_SIDE);
        self.change_photo(path, Wide::Dots(wide as u16));
    }

    /// The part stays, empty.
    pub fn remove_photo(&mut self) {
        if self.photo().is_none() {
            return;
        }
        if self.desk.open == Panel::Picture {
            self.close_panel();
        }
        let before = (self.lines.clone(), self.line_at);
        self.lines[self.line_at].text = TextEdit::new("");
        self.changed_cell(self.line_at, before);
    }

    /// Letters typed or composed in the part of a picture go nowhere. `words` is what it had.
    pub fn keep_photo(&mut self, at: usize, words: &str) {
        let Some(line) = self.lines.get_mut(at).filter(|l| self.line_at == at && l.text.pills().next().is_some()) else { return };
        if line.words() != words {
            line.text = Line::new(words, line.pen).text;
            line.text.focused = true;
        }
    }

    /// A line of its own under this one, for what cannot go in it.
    fn line_below(&mut self) -> bool {
        if !self.room_for(1) {
            return false;
        }
        let end = self.row_of(self.line_at).end;
        let like = self.fresh(self.line_at, end);
        let pen = Pen { fit: false, valign: rich::Valign::default(), invert: like.deco.is_some() && like.pen.invert, ..like.pen };
        self.lines.insert(end, Line { deco: like.deco, ..Line::new("", pen) });
        self.pick_line(end);
        true
    }

    /// The part of a picture takes nothing else: what is added goes under it.
    pub(super) fn past_photo(&mut self) -> bool {
        self.photo().is_none() || self.line_below()
    }

    /// Take hold of a handle of the shape or the picture: -1, 0 or 1 across and down from its middle.
    pub fn pull_grab(&mut self, way: (i8, i8)) {
        self.desk.pulling = self.grip_box().map(|b| (b, way));
    }

    /// The handle was pulled `dx`, `dy` dots from where it was.
    pub fn pull_deco(&mut self, dx: f32, dy: f32) {
        let Some(([_, _, w, h], way)) = self.desk.pulling else { return };
        let photo = self.photo().is_some();
        // It is in the middle of its part, so it grows to both sides. A row that is not fixed grows down.
        // A picture is where its part puts it.
        let pen = self.pen();
        let sides = if photo && pen.align != Align::Center { 1.0 } else { 2.0 };
        let both = if self.lines[self.line_at].tall.is_some() && (!photo || pen.valign == rich::Valign::default()) { 2.0 } else { 1.0 };
        let wide = w as f32 + sides * dx * f32::from(way.0);
        let tall = h as f32 + both * dy * f32::from(way.1);
        let wide = if !photo && self.deco().is_some_and(|d| d.shape.is_box()) {
            wide
        } else {
            // The corner follows the way the hand went most.
            let by_height = tall * w as f32 / h.max(1) as f32;
            if (by_height - w as f32).abs() > (wide - w as f32).abs() { by_height } else { wide }
        };
        if photo {
            self.size_photo(wide.max(1.0) as usize);
        } else {
            self.size_deco(wide.max(1.0) as usize, tall.max(1.0) as usize);
        }
    }

    // ---- codes and pictures in the text --------------------------------------------------------------

    /// Put a code, a picture or a divider where the caret is, or in place of the one being changed.
    pub fn put_object(&mut self, object: &Object) {
        self.sync_lines();
        if !self.past_photo() {
            return;
        }
        let at = self.line_at.min(self.lines.len() - 1);
        let text = &mut self.lines[at].text;
        match self.desk.replaces.take().filter(|r| r.end <= text.text.len()) {
            Some(range) => text.replace_with_pill(range, object.name(), ICON_LABEL),
            None => text.insert_pill(object.name(), ICON_LABEL),
        }
        self.close_panel();
    }

    /// A dashed line across the paper: on a line of its own, with somewhere to go on writing after it.
    pub fn put_divider(&mut self) {
        self.sync_lines();
        let alone = |s: &App| s.lines[s.line_at].text.text.is_empty() && s.row_of(s.line_at).len() == 1;
        if !alone(self) {
            if !self.room_for(2) {
                return;
            }
            let row = self.row_of(self.line_at);
            let pen = self.pen();
            self.lines.insert(row.end, Line::new("", pen));
            self.pick_line(row.end);
        }
        self.put_object(&Object::Divider);
        if self.line_at + 1 == self.lines.len() && self.room_for(1) {
            let pen = self.pen();
            self.lines.push(Line::new("", pen));
        }
        if self.line_at + 1 < self.lines.len() {
            self.place_caret(self.line_at + 1, 0);
        }
    }

    /// A picture has its part for itself: an empty one, or a new line under one with something in it. With
    /// the panel of a picture open it takes the place of that one.
    pub fn put_picture(&mut self, path: &Path) {
        if let Err(e) = render::load_picture(path) {
            self.error = Some(e);
            self.touch();
            return;
        }
        self.error = None;
        self.sync_lines();
        let path = path.to_string_lossy().into_owned();
        if let Some((_, wide)) = self.photo().filter(|_| self.desk.open == Panel::Picture) {
            self.change_photo(path, wide);
            return;
        }
        let before = (self.lines.clone(), self.line_at);
        if !self.lines[self.line_at].text.text.is_empty() && !self.line_below() {
            return;
        }
        let line = &mut self.lines[self.line_at];
        line.pen.px = line.pen.px.min(rich::points_to_dots(PICTURE_LINE));
        line.filler = false;
        self.write_photo(path, Wide::Auto);
        self.close_panel();
        self.remember(before.0, before.1);
    }

    /// Keep a pasted picture in a file of its own, so the label can be printed again another day.
    pub fn put_pasted(&mut self, png: &[u8]) {
        use std::hash::{Hash, Hasher};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        png.hash(&mut hash);
        let kept = crate::settings::config_dir().ok_or("there is no folder to keep it in".to_string()).and_then(|dir| {
            let dir = dir.join("pasted");
            let path: PathBuf = dir.join(format!("{:016x}.png", hash.finish()));
            std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, png)).map_err(|e| e.to_string())?;
            Ok(path)
        });
        match kept {
            Ok(path) => self.put_picture(&path),
            Err(e) => {
                self.error = Some(format!("The picture could not be pasted: {e}"));
                self.touch();
            }
        }
    }

    /// The QR code as its panel is filled in.
    pub fn put_qr(&mut self) {
        match self.qr.encoded() {
            Ok(data) => {
                self.desk.refused = None;
                self.put_checked(Object::Qr { data, size: self.qr.size });
            }
            Err(e) => self.refuse(e),
        }
    }

    pub fn put_barcode(&mut self) {
        let data = self.desk.barcode.display().0.trim().to_string();
        if data.is_empty() {
            self.refuse("write what the barcode says".into());
            return;
        }
        self.put_checked(Object::Barcode { data, kind: self.desk.bars });
    }

    /// Only a code that can be drawn goes in: otherwise the panel stays open and says why.
    fn put_checked(&mut self, object: Object) {
        match object.draw(WIDTH_DOTS - 16, rich::NO_LIMIT) {
            Ok(_) => self.put_object(&object),
            Err(e) => self.refuse(e),
        }
    }

    fn refuse(&mut self, why: String) {
        self.desk.refused = Some(why);
        self.touch();
    }

    /// Two clicks on a code open it to be changed.
    fn open_object(&mut self, range: Range<usize>, object: Object) {
        match object {
            Object::Qr { data, size } => {
                self.qr = QrCard { size, ..QrCard::saying(&data) };
                self.desk.open = Panel::Qr;
            }
            Object::Barcode { data, kind } => {
                self.desk.barcode = TextEdit::new(&data);
                self.desk.bars = kind;
                self.desk.open = Panel::Barcode;
            }
            _ => return,
        }
        self.desk.replaces = Some(range);
        self.desk.refused = None;
    }

    /// The one object selected, when the selection is exactly that.
    pub fn picked_object(&self) -> Option<(Range<usize>, Object)> {
        let text = &self.lines.get(self.line_at)?.text;
        let (a, b) = text.range();
        let (range, name) = text.pills().find(|(r, _)| (r.start, r.end) == (a, b))?;
        Some((range, Object::parse(name)?))
    }

    /// "+" and "−": the size of the selected picture or code, or else of the letters of the picked lines.
    pub fn step_size(&mut self, up: bool) {
        let bigger = match self.picked_object() {
            Some((range, Object::Picture { path, wide })) => {
                let mm = (wide.dots() / render::DOTS_PER_MM) as u16;
                let mm = if up { mm + 2 } else { mm.saturating_sub(2) }.clamp(4, u16::from(MAX_PICTURE_MM));
                Some((range, Object::Picture { path, wide: Wide::Dots(mm * render::DOTS_PER_MM as u16) }))
            }
            Some((range, Object::Qr { data, size })) => {
                let at = QrSize::ALL.iter().position(|s| *s == size).unwrap_or(0);
                let to = if up { at + 1 } else { at.saturating_sub(1) }.min(QrSize::ALL.len() - 1);
                Some((range, Object::Qr { data, size: QrSize::ALL[to] }))
            }
            _ => None,
        };
        let Some((range, object)) = bigger else {
            // From the size it was made to fit, the first step is the next one.
            let drawn: Vec<Option<f32>> = (0..self.lines.len()).map(|i| self.desk.spots.get(i).map(|s| s.3).filter(|_| self.fits(i))).collect();
            for (line, px) in self.lines.iter_mut().zip(drawn).filter(|(l, _)| l.picked) {
                if let Some(px) = px {
                    line.pen.px = px;
                }
                line.pen.fit = false;
            }
            self.restyle(|p| p.step(up));
            return;
        };
        let text = &mut self.lines[self.line_at].text;
        let start = range.start;
        text.replace_with_pill(range, object.name(), ICON_LABEL);
        text.set_selection(start, start + ICON_LABEL.len());
        self.touch();
    }

    /// The size shown between "−" and "+".
    pub fn size_label(&self) -> String {
        match self.picked_object() {
            Some((_, Object::Picture { wide, .. })) => format!("{} mm", wide.dots() / render::DOTS_PER_MM),
            Some((_, Object::Qr { size, .. })) => match size {
                QrSize::Small => "Small".into(),
                QrSize::Medium => "Medium".into(),
                QrSize::Large => "Large".into(),
            },
            _ if self.fits(self.line_at) => "Auto".into(),
            _ => format!("{} pt", self.pen().points()),
        }
    }

    /// The letters of this line are as big as its fixed height takes.
    fn fits(&self, index: usize) -> bool {
        self.lines.get(index).is_some_and(|l| l.tall.is_some() && l.pen.fit)
    }

    // ---- panels ----------------------------------------------------------------------------------

    /// Open a panel, or close it when it is the one open.
    pub fn toggle_panel(&mut self, panel: Panel) {
        if self.desk.open == panel {
            self.close_panel();
            return;
        }
        self.sync_lines();
        self.desk.before = Some((self.lines.clone(), self.line_at));
        self.desk.open = panel;
        self.desk.replaces = None;
        self.desk.refused = None;
        self.desk.icon_search = TextEdit::new("");
        self.desk.font_search = TextEdit::new("");
        // These two are looked through by typing: their box has the keys.
        let search = match panel {
            Panel::Icons => Some(&mut self.desk.icon_search),
            Panel::Fonts => Some(&mut self.desk.font_search),
            _ => None,
        };
        if let Some(search) = search {
            search.focused = true;
            self.lines.iter_mut().for_each(|l| l.text.focused = false);
        }
        self.panel_changed();
        self.touch();
    }

    /// The icons the panel shows, by name and label.
    pub fn icons_listed(&self) -> Vec<(&'static str, &'static str)> {
        pictures::listed(self.desk.kind, &self.desk.icon_search.display().0)
    }

    /// The typefaces whose names have what is typed in them.
    pub fn fonts_listed(&self) -> Vec<&'static faces::Face> {
        let asked = pictures::fold(self.desk.font_search.display().0.trim());
        faces::all().iter().filter(|f| pictures::fold(f.family).contains(&asked)).collect()
    }

    /// A snapshot draws one frame: it needs every picture of the panel now.
    pub fn panel_changed(&mut self) {
        if rune::is_headless() {
            while self.tick_panel().is_some() {}
        }
    }

    /// Called every frame: draw a few more pictures of the panel that is open, so that it opens at once.
    /// Returns when to go on, if any was drawn.
    pub fn tick_panel(&mut self) -> Option<std::time::Duration> {
        let drawn = match self.desk.open {
            Panel::Icons => self.make_tiles(24),
            Panel::Fonts => self.make_names(6),
            _ => false,
        };
        drawn.then_some(std::time::Duration::from_millis(16))
    }

    fn make_tiles(&mut self, most: usize) -> bool {
        let missing: Vec<&str> = self.icons_listed().into_iter().map(|(name, _)| name).filter(|n| !self.desk.tiles.contains_key(n)).take(most).collect();
        let Some(cache) = self.images.as_ref() else { return false };
        for name in &missing {
            let image = render::svg::icon_smooth(name, 60).ok().map(|(w, h, px)| shown(cache.rgba(w, h, px)));
            self.desk.tiles.insert(name, image);
        }
        !missing.is_empty()
    }

    fn make_names(&mut self, most: usize) -> bool {
        // The one in use is on a light row.
        let used = self.pen().font.family();
        let wanted = self.fonts_listed().into_iter().map(|f| (f, f.family == used));
        let missing: Vec<_> = wanted.filter(|(f, on)| !self.desk.names.contains_key(&(f.family, *on))).take(most).collect();
        let Some(cache) = self.images.as_ref() else { return false };
        for (face, on) in &missing {
            let picture = faces::name_picture(face, (560, 68), 38.0, if *on { 20 } else { 240 });
            let image = picture.map(|(w, h, px)| (shown(cache.rgba(w, h, px)), w as f32 / 2.0, h as f32 / 2.0));
            self.desk.names.insert((face.family, *on), image);
        }
        !missing.is_empty()
    }

    /// Close the panel and take back what was done in it.
    pub fn cancel_panel(&mut self) {
        if let Some((lines, at)) = self.desk.before.take() {
            self.lines = lines;
            self.line_at = at;
            self.follow_lines();
        }
        self.close_panel();
    }

    /// An icon from the panel goes where the caret is. The panel stays, with the keys in its search, for
    /// the next one.
    pub fn drop_icon(&mut self, name: &str) {
        self.put_icon(name);
        self.lines.iter_mut().for_each(|l| l.text.focused = false);
        self.desk.icon_search.focused = true;
    }

    pub fn close_panel(&mut self) {
        self.desk.open = Panel::None;
        self.desk.before = None;
        self.desk.replaces = None;
        self.desk.refused = None;
        self.desk.icon_search.focused = false;
        self.desk.font_search.focused = false;
        self.focus_line();
        self.touch();
    }

    // ---- the sheet along the paper --------------------------------------------------------------------

    pub fn turn_sheet(&mut self) {
        self.sync_lines();
        self.stop_measuring();
        self.desk.turned = !self.desk.turned;
        if self.desk.turned {
            // Along the paper a fixed width is only a length: nothing is left beside it to fill.
            self.drop_fillers(|_| true);
        }
        for line in &mut self.lines {
            let most = |along: bool| (if along { rich::MAX_LENGTH } else { WIDTH_DOTS }) as u16;
            line.wide = line.wide.map(|w| w.min(most(self.desk.turned)));
            line.tall = line.tall.map(|t| t.min(most(!self.desk.turned)));
        }
        self.focus_line();
        self.touch();
    }

    /// The fixed length typed in the box, or as long as the text.
    pub fn fix_length(&mut self, fixed: bool) {
        self.desk.length_mm = fixed.then(|| self.typed_length().unwrap_or(60));
        self.touch();
    }

    fn typed_length(&self) -> Option<u16> {
        let cm: f32 = self.desk.length_text.display().0.trim().trim_end_matches("cm").trim().replace(',', ".").parse().ok()?;
        (1.0..=f32::from(LONGEST_MM) / 10.0).contains(&cm).then(|| (cm * 10.0).round() as u16)
    }

    /// The box of the length changed. What is not a length between 1 and 15 cm waits to be finished.
    pub fn length_typed(&mut self) {
        if let Some(mm) = self.typed_length() {
            self.desk.length_mm = Some(mm);
        }
        self.touch();
    }

    // ---- ready-made labels ------------------------------------------------------------------------------

    pub fn open_gallery(&mut self) {
        self.desk.gallery = Gallery::Open;
        self.desk.open = Panel::None;
        self.make_samples();
        self.touch();
    }

    /// Draw the shapes for their buttons, once, with the code that prints them.
    pub(super) fn make_shapes(&mut self) {
        let Some(cache) = self.images.as_ref().filter(|_| self.desk.shapes.is_empty()) else { return };
        let pictures: Vec<Image> = Shape::all()
            .map(|s| {
                let (w, h, px) = s.picture(140, 72).unwrap_or((1, 1, vec![0; 4]));
                shown(cache.rgba(w, h, px))
            })
            .collect();
        self.desk.shapes = pictures;
    }

    /// The picture being changed, small, for its panel.
    pub(super) fn make_thumb(&mut self) {
        let Some((path, _)) = self.photo().filter(|p| !self.desk.thumbs.contains_key(&p.0)) else { return };
        let Some(cache) = self.images.as_ref() else { return };
        let image = render::load_picture(Path::new(&path)).ok().map(|s| {
            let small = s.image().thumbnail(240, 160).to_rgba8();
            shown(cache.rgba(small.width(), small.height(), small.into_raw()))
        });
        self.desk.thumbs.insert(path, image);
    }

    pub fn make_samples(&mut self) {
        let Some(cache) = self.images.as_ref().filter(|_| self.desk.samples.is_empty()) else { return };
        let pictures = Template::ALL.map(|t| {
            let list: Vec<_> = t.lines().iter().map(Line::paragraph).collect();
            let bitmap = if t.turned() { rich::along(&list, None).map(|(b, _)| render::rotate_ccw(&b)) } else { rich::sheet(&list).map(|(b, _)| b) };
            let bitmap = bitmap.unwrap_or_else(|_| Bitmap::blank(MIN_SHOWN));
            let (w, h, px) = render::preview_rgba(&at_least(bitmap, MIN_SHOWN));
            let (w, h, px) = if t.turned() { turn_rgba(w, h, &px) } else { (w, h, px) };
            let image = cache.rgba(w, h, px);
            if rune::is_headless() {
                let _ = image.wait();
            }
            image
        });
        self.desk.samples = pictures.into();
    }

    /// Start a label from a ready-made one, with its first words selected to be written over.
    pub fn use_template(&mut self, template: Template) {
        if self.theme != Theme::Plain {
            self.set_theme(Theme::Plain);
        }
        self.mode = Mode::Text;
        self.placements.clear();
        self.qr.on = false;
        self.lines = template.lines();
        self.desk.turned = template.turned();
        self.desk.length_mm = None;
        self.desk.gallery = Gallery::Closed;
        self.follow_lines();
        // The first words, up to a pictogram or the end of their line.
        let words = |l: &Line| {
            let text = &l.text.text;
            let pill = l.text.pills().map(|(r, _)| r.start).min().unwrap_or(text.len());
            text.find('\n').unwrap_or(text.len()).min(pill)
        };
        let first = self.lines.iter().position(|l| words(l) > 0).unwrap_or(0);
        self.pick_line(first);
        let end = words(&self.lines[first]);
        self.lines[first].text.set_selection(0, end);
        self.touch();
    }

    /// Back from a ready-made ticket, or from something another program printed, to the label being
    /// written.
    pub fn back_to_label(&mut self) {
        self.mode = Mode::Text;
        if self.theme != Theme::Plain {
            self.set_theme(Theme::Plain);
        }
        self.sync_lines();
        self.pick_line(self.line_at);
    }

    /// A label saved before codes could stand in the text has its QR code beside it: it becomes part of
    /// the text.
    pub(super) fn absorb_qr(&mut self) {
        if !self.qr.on || !self.styles_lines() {
            return;
        }
        let Ok(data) = self.qr.encoded() else { return };
        let (place, align, size) = (self.qr_place().unwrap_or_default(), self.qr.align, self.qr.size);
        let caption = self.qr.caption.display().0.trim().to_string();
        let words = format!(":{}:", Object::Qr { data, size }.name());
        let mut code = Line::new(&if caption.is_empty() { words } else { format!("{words}\n{caption}") }, Pen { align, ..Pen::of(&self.text_opts) });
        self.sync_lines();
        let beside = matches!(place, QrPlace::Left | QrPlace::Right) && self.lines.len() == 1;
        match place {
            QrPlace::Left if beside => {
                self.lines[0].beside = true;
                self.lines.insert(0, code);
            }
            QrPlace::Above | QrPlace::Left => self.lines.insert(0, code),
            QrPlace::Below | QrPlace::Right => {
                code.beside = beside;
                self.lines.push(code);
            }
        }
        self.qr.on = false;
        self.follow_lines();
        self.pick_line(0);
    }

    // ---- drawing ------------------------------------------------------------------------------------------

    /// The lines as they are printed, and where each one is as they are read.
    pub(super) fn draw_lines(&self, qr: Option<&QrAttach>) -> Result<(Bitmap, Vec<Spot>), String> {
        let list = self.paragraphs();
        if self.desk.turned && !self.classic {
            if self.words_blank() {
                return Err("nothing to print".into());
            }
            let (read, spots) = rich::along(&list, self.desk.length_mm.map(|mm| mm as usize * render::DOTS_PER_MM))?;
            return Ok((render::rotate_ccw(&read), spots));
        }
        let (out, spots) = rich::paragraphs_with_qr_mapped(&list, qr)?;
        if !self.classic {
            // The window goes on showing it whole, and says why it does not print.
            rich::check_length(out.bitmap.height)?;
        }
        Ok((out.bitmap, spots))
    }

    /// The paper the new window shows: the ticket, or the empty lines while nothing is written, with a
    /// little paper under a short one. `shown` is what is printed, if there is anything.
    pub(super) fn desk_sheet(&mut self, shown: Option<&Bitmap>) -> Option<Bitmap> {
        self.desk.lying = self.desk.turned && self.on_desk();
        let mut sheet = match shown {
            Some(b) => b.clone(),
            None => {
                let list = self.paragraphs();
                let drawn = if self.desk.turned {
                    let long = match (self.desk.length_mm, rich::fixed_length(&list)) {
                        (Some(mm), _) => mm as usize * render::DOTS_PER_MM,
                        (None, 0) => EMPTY_LENGTH,
                        (None, fixed) => fixed,
                    };
                    rich::along(&list, Some(long)).map(|(b, spots)| (render::rotate_ccw(&b), spots))
                } else {
                    rich::sheet(&list)
                };
                let (bitmap, spots) = drawn.ok()?;
                self.desk.spots = spots;
                bitmap
            }
        };
        let (teeth, margin) = (render::TEETH as f32, render::PAPER_MARGIN as f32);
        if self.desk.lying {
            // Read along the paper, its end is on the left, where the blank rows after it are too.
            // A label whose parts are all fixed may be longer than them.
            let least = self.desk.length_mm.map_or(rich::MIN_LENGTH, |mm| mm as usize * render::DOTS_PER_MM);
            let read = self.desk.spots.iter().map(|s| s.0.end).max().unwrap_or(0).max(least);
            self.desk.at = (sheet.height.saturating_sub(read) as f32, margin);
            self.desk.size = (sheet.height as f32 + teeth, render::PREVIEW_WIDTH as f32);
        } else {
            sheet = at_least(sheet, MIN_SHOWN);
            self.desk.at = (margin, teeth);
            self.desk.size = (render::PREVIEW_WIDTH as f32, sheet.height as f32 + teeth);
        }
        Some(sheet)
    }

    /// The picture of the paper, turned to be read when the label goes along it.
    pub(super) fn sheet_rgba(&self, sheet: &Bitmap) -> (u32, u32, Vec<u8>) {
        let (w, h, px) = render::preview_rgba(sheet);
        if self.desk.lying && self.on_desk() { turn_rgba(w, h, &px) } else { (w, h, px) }
    }
}

/// A snapshot draws one frame, so its pictures have to be ready.
fn shown(image: Image) -> Image {
    if rune::is_headless() {
        let _ = image.wait();
    }
    image
}

/// White rows under a short ticket.
fn at_least(b: Bitmap, rows: usize) -> Bitmap {
    let more = rows.saturating_sub(b.height);
    if more == 0 { b } else { render::draw::pad(&b, 0, more) }
}

/// One step of `by` up or down, no lower than nothing.
fn step(from: u8, by: u8, up: bool) -> u8 {
    if up { from.saturating_add(by) } else { from.saturating_sub(by) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desk(text: &str) -> App {
        let mut s = App { classic: false, ..App::default() };
        s.text = TextEdit::new(text);
        s.refresh();
        s.pick_line(0);
        s
    }

    fn words(s: &App) -> Vec<String> {
        s.lines.iter().map(Line::words).collect()
    }

    #[test]
    fn enter_and_backspace_split_and_join_lines_as_in_a_word_processor() {
        let mut s = desk("Bread and butter");
        s.place_caret(0, 6);
        s.break_line();
        assert_eq!(words(&s), ["Bread ", "and butter"]);
        assert_eq!((s.line_at, s.lines[1].text.range()), (1, (0, 0)));
        assert!(s.join_back());
        assert_eq!(words(&s), ["Bread and butter"]);
        assert_eq!(s.lines[0].text.range(), (6, 6), "the caret stays where the lines met");
        // At the very start there is nothing to join.
        s.place_caret(0, 0);
        assert!(!s.join_back());
    }

    fn picture(name: &str) -> PathBuf {
        let file = std::env::temp_dir().join(format!("tronic-{name}-{}.png", std::process::id()));
        image::RgbImage::from_fn(90, 60, |x, y| image::Rgb([(x * 2 + y) as u8; 3])).save(&file).unwrap();
        file
    }

    #[test]
    fn a_picture_has_its_part_for_itself() {
        let file = picture("alone");
        let mut s = desk("");
        s.put_picture(&file);
        s.refresh();
        assert_eq!((s.lines.len(), s.photo().unwrap().1), (1, Wide::Auto));
        let [_, _, w, h] = s.photo_box().unwrap();
        assert_eq!((w, h), (160, 106));
        // What is added after it goes under it, and never in it.
        s.put_icon("heart-fill");
        assert_eq!(s.lines[1].words(), ":heart-fill:");
        s.pick_line(0);
        s.paste_lines("Mel");
        assert_eq!(words(&s)[1..], ["Mel", ":heart-fill:"]);
        s.place_caret(1, 0);
        assert!(s.join_back());
        assert_eq!((s.lines.len(), s.line_at), (3, 0));
        let kept = s.lines[0].words();
        s.lines[0].write("abc");
        s.keep_photo(0, &kept);
        assert_eq!(s.lines[0].words(), kept);
        s.break_line();
        assert!(s.lines[0].photo().is_some() && s.lines[1].text.text.is_empty());
        // Under what is written, which stays. Ctrl+Z takes the picture out, whatever its size.
        let mut s = desk("Mel\nSal");
        s.put_picture(&file);
        s.refresh();
        assert_eq!((words(&s)[0].as_str(), s.line_at, words(&s)[2].as_str()), ("Mel", 1, "Sal"));
        s.step_photo(true);
        assert!(s.put_back());
        assert_eq!(words(&s), ["Mel", "Sal"]);
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn a_picture_changes_its_size_and_keeps_its_proportions() {
        let file = picture("sized");
        let mut s = desk("");
        s.put_picture(&file);
        s.refresh();
        let size = |s: &App| s.photo_box().map(|[_, _, w, h]| (w, h)).unwrap();
        let in_shape = |(w, h): (usize, usize)| (w as f32 / h as f32 - 1.5).abs() < 0.05;
        s.step_photo(true);
        s.refresh();
        assert_eq!(size(&s), (168, 112));
        s.pull_grab((1, 1));
        s.pull_deco(40.0, 0.0);
        s.refresh();
        assert!(size(&s).0 > 200 && in_shape(size(&s)), "{:?}", size(&s));
        s.fit_photo(true);
        s.refresh();
        assert_eq!(size(&s).0, WIDTH_DOTS - rich::PHOTO_SIDE);
        // A part that is not fixed grows, and the others give it room.
        s.fit_photo(false);
        s.divide_line();
        s.refresh();
        s.pick_line(0);
        s.size_photo(280);
        s.refresh();
        assert!((275..=280).contains(&size(&s).0), "{:?}", size(&s));
        // A fixed one keeps the picture inside.
        s.fix_width(120);
        s.fix_height(80);
        s.refresh();
        s.size_photo(500);
        s.refresh();
        let [x, y, w, h] = s.photo_box().unwrap();
        let spot = &s.desk.spots[0];
        assert!(x >= spot.0.start && x + w <= spot.0.end && y >= spot.1.start && y + h <= spot.1.end && in_shape((w, h)));
        assert_eq!(s.measured(Measure::Height), Some(80));
        s.remove_photo();
        assert!(s.lines[0].text.text.is_empty() && s.put_back() && s.photo().is_some());
        // Along the paper it goes past the width of the roll.
        let mut s = desk("");
        s.put_picture(&file);
        s.turn_sheet();
        s.fit_photo(true);
        s.refresh();
        assert!(s.composed.is_ok() && size(&s).0 > WIDTH_DOTS && in_shape(size(&s)), "{:?}", s.composed.as_ref().err());
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn a_part_is_copied_cut_and_pasted_whole() {
        let mut s = desk("Mel :heart-fill:\nSal");
        s.restyle(|p| p.bold = true);
        s.decorate(Shape::named("rounded-rectangle"));
        s.set_ink(true);
        s.divide_line();
        s.lines[1].write("1.20");
        s.pick_line(2);
        s.fix_width(160);
        let menu = |s: &mut App, at: usize| s.desk.menu = Some((at, (0.0, 0.0)));
        menu(&mut s, 2);
        s.paste_cell();
        assert_eq!(s.lines[2].words(), "Sal", "nothing was copied yet");
        menu(&mut s, 0);
        s.copy_cell();
        assert!(s.desk.menu.is_none());
        menu(&mut s, 2);
        s.paste_cell();
        s.refresh();
        let (from, to) = (s.lines[0].clone(), s.lines[2].clone());
        assert_eq!((to.words(), to.pen, to.wide, to.beside), (from.words(), from.pen, Some(160), false));
        let (a, b) = (from.deco.unwrap(), to.deco.unwrap());
        assert!(a.id != b.id && a.shape == b.shape && b.filled, "a decoration of its own");
        assert!(s.composed.is_ok());
        assert!(s.put_back());
        assert!(s.lines[2].words() == "Sal" && s.lines[2].deco.is_none() && !s.lines[2].pen.invert);
        // Cut: the part stays, empty.
        let count = s.lines.len();
        menu(&mut s, 0);
        s.cut_cell();
        assert!(s.lines.len() == count && s.lines[0].words().is_empty() && s.lines[0].deco.is_none());
        assert_eq!(s.lines[1].words(), "1.20");
        assert_eq!(s.desk.copied.as_ref().unwrap().words(), "Mel :heart-fill:");
        assert!(s.put_back() && s.lines[0].deco.is_some());
    }

    #[test]
    fn a_decoration_stays_in_the_part_it_was_put_in() {
        // Three parts of a fixed height, a black pentagon in the first, and Enter.
        let mut s = desk("A");
        s.fix_width(88);
        s.fix_height(80);
        s.divide_line();
        s.pick_line(0);
        s.decorate(Shape::named("pentagon"));
        s.set_ink(true);
        s.break_line();
        s.refresh();
        assert_eq!(s.lines.len(), 6);
        assert!(s.lines[0].deco.is_some() && s.lines[1..].iter().all(|l| l.deco.is_none() && !l.pen.invert));
        let [x, y, w, h] = s.desk.spots[0].4.unwrap();
        assert!(x + w <= 88 && y + h <= 80, "inside its part: {x} {y} {w} {h}");
        // "+" and Enter in the middle of the words do not take it along either.
        let mut s = desk("Bread and butter");
        s.decorate(Shape::named("heart"));
        s.divide_line();
        assert!(s.lines[0].deco.is_some() && s.lines[1].deco.is_none());
        let mut s = desk("Bread and butter");
        s.decorate(Shape::named("heart"));
        s.place_caret(0, 6);
        s.break_line();
        assert!(s.lines[0].deco.is_some() && s.lines[1].deco.is_none());
        // Round two lines picked for it, one put between them is inside.
        let mut s = desk("To\nName");
        s.lines.iter_mut().for_each(|l| l.picked = true);
        s.decorate(Shape::named("heart"));
        s.place_caret(0, 2);
        s.break_line();
        assert!(s.lines.len() == 3 && s.lines.iter().all(|l| l.deco.is_some()));
    }

    #[test]
    fn a_divided_line_goes_on_below_until_an_empty_one() {
        let mut s = desk("Coffee");
        s.divide_line();
        assert!(s.lines[1].beside && s.line_at == 1 && s.lines[1].pen.align == Align::Right);
        s.lines[1].text.insert("1.20");
        s.break_line();
        assert_eq!(s.lines.iter().map(|l| l.beside).collect::<Vec<_>>(), [false, true, false, true]);
        assert_eq!(s.line_at, 2, "ready for the next item");
        s.break_line();
        assert_eq!(words(&s), ["Coffee", "1.20", ""], "an empty one becomes a plain line");
        assert_eq!(s.row_of(2), 2..3);
        // The first part goes: the second one starts the row.
        s.place_caret(0, 0);
        s.lines[0].text.replace_text("");
        assert!(s.join_back());
        assert!(!s.lines[0].beside && s.lines[0].words() == "1.20");
        for _ in 0..8 {
            s.divide_line();
        }
        assert_eq!(s.row_of(0).len(), MAX_PARTS);
        assert!(s.error.is_some());
    }

    #[test]
    fn a_press_on_the_paper_puts_the_caret_there() {
        let mut s = desk("Hello world\nsecond");
        assert_eq!(s.desk.spots.len(), 2);
        let stop = s.desk.spots[0].2[6];
        s.press_paper(stop.x + 1.0, stop.y + 4.0, 1, false, false);
        assert_eq!((s.line_at, s.caret_index()), (0, 6));
        assert_eq!(s.caret_stop(), Some(stop));
        s.press_paper(stop.x + 12.0, stop.y + 4.0, 2, false, false);
        assert_eq!(s.lines[0].selected_words(), "world");
        assert_eq!(s.selection_boxes().len(), 1);
        assert!(s.move_caret_line(true));
        assert_eq!(s.line_at, 1);
        assert!(!s.move_caret_line(true) && s.move_caret_line(false));
        assert_eq!(s.line_at, 0);
        // Dragging inside the line selects letters; into the next one, both lines.
        s.press_paper(s.desk.spots[0].2[0].x, stop.y + 4.0, 1, false, false);
        s.drag_paper(stop.x, stop.y + 4.0);
        assert_eq!(s.lines[0].selected_words(), "Hello ");
        s.drag_paper(stop.x, s.desk.spots[1].1.end as f32 - 2.0);
        assert_eq!(s.picked_count(), 2);
    }

    #[test]
    fn a_border_moves_room_from_one_part_to_the_other() {
        let mut s = desk("Item");
        s.divide_line();
        s.refresh();
        s.border_grab(1);
        s.border_move(96.0);
        s.refresh();
        assert_eq!((s.desk.spots[0].0.len(), s.desk.spots[1].0.len()), (288, 96));
        s.border_grab(1);
        s.border_move(5000.0);
        s.refresh();
        assert!(s.desk.spots[1].0.len() >= 28, "a part never disappears");
    }

    fn dots(s: &App) -> Vec<(usize, usize)> {
        s.desk.spots.iter().map(|p| (p.0.len(), p.1.len())).collect()
    }

    fn type_measure(s: &mut App, side: Measure, said: &str) {
        s.start_measuring(side);
        assert!(s.desk.measure_text.focused && s.lines.iter().all(|l| !l.text.focused), "the box has the keys");
        s.desk.measure_text.replace_text(said);
        s.measure_typed();
        assert!(s.desk.measuring.is_none() && s.lines[s.line_at].text.focused);
        s.refresh();
    }

    #[test]
    fn fixing_a_width_makes_a_part_with_the_rest_of_the_paper() {
        let mut s = desk("Canela");
        assert_eq!(s.measure_label(Measure::Width), "48 mm");
        type_measure(&mut s, Measure::Width, "30");
        assert_eq!(dots(&s).iter().map(|d| d.0).collect::<Vec<_>>(), [240, 144]);
        assert!(s.is_fixed(Measure::Width) && s.line_at == 0);
        type_measure(&mut s, Measure::Width, "12,5 mm");
        assert_eq!((s.lines.len(), dots(&s)[0].0, s.measure_label(Measure::Width)), (2, 100, "12.5 mm".into()));
        type_measure(&mut s, Measure::Width, "nothing");
        assert_eq!(dots(&s)[0].0, 100, "what is not a number changes nothing");
        // It is saved with the label, and goes with the padlock while it is empty.
        s.save_preset("mine");
        s.unfix(Measure::Width);
        assert_eq!((s.lines.len(), s.lines[0].wide), (1, None));
        s.apply_preset("mine");
        s.unfix(Measure::Width);
        assert_eq!(s.lines.len(), 1);
        // With something in it, it stays.
        type_measure(&mut s, Measure::Width, "30");
        s.lines[1].text.insert("2 kg");
        s.unfix(Measure::Width);
        assert_eq!(words(&s), ["Canela", "2 kg"]);
        // A line that is divided gets no other part: the ones without a padlock share the rest.
        s.divide_line();
        s.place_caret(0, 0);
        type_measure(&mut s, Measure::Width, "20");
        assert_eq!(dots(&s).iter().map(|d| d.0).collect::<Vec<_>>(), [160, 112, 112]);
        type_measure(&mut s, Measure::Width, "90");
        assert_eq!(dots(&s)[0].0, 336);
        assert!(s.error.as_ref().is_some_and(|e| e.contains("42 mm")), "{:?}", s.error);
        s.border_grab(1);
        s.border_move(-136.0);
        s.refresh();
        assert_eq!(dots(&s)[0].0, 200, "the border moves the fixed width");
    }

    #[test]
    fn along_the_paper_a_fixed_width_makes_the_label_longer_up_to_the_longest() {
        let mut s = desk("Canela");
        type_measure(&mut s, Measure::Width, "30");
        s.turn_sheet();
        s.refresh();
        assert_eq!((s.lines.len(), s.composed.as_ref().unwrap().height), (1, 240), "no part beside it");
        type_measure(&mut s, Measure::Width, "60");
        assert_eq!((s.lines.len(), s.composed.as_ref().unwrap().height), (1, 480));
        type_measure(&mut s, Measure::Width, "400");
        assert_eq!(s.composed.as_ref().unwrap().height, 1200);
        assert!(s.error.as_ref().is_some_and(|e| e.contains("150 mm")));
        s.turn_sheet();
        s.refresh();
        assert_eq!(dots(&s)[0].0, WIDTH_DOTS);
    }

    #[test]
    fn letters_fill_a_fixed_height_until_a_size_is_chosen() {
        let mut s = desk("Sal");
        type_measure(&mut s, Measure::Height, "25");
        assert_eq!((dots(&s)[0].1, s.size_label()), (200, "Auto".into()));
        let auto = s.desk.spots[0].3;
        assert!(auto > 100.0, "{auto}");
        s.step_size(false);
        s.refresh();
        assert_ne!(s.size_label(), "Auto");
        assert!(s.desk.spots[0].3 < auto && s.desk.spots[0].3 > auto * 0.8, "one step from the size it had");
        assert_eq!(dots(&s)[0].1, 200, "the height stays");
        s.save_preset("mine");
        s.unfix(Measure::Height);
        s.refresh();
        assert!(!s.is_fixed(Measure::Height) && dots(&s)[0].1 != 200);
        s.apply_preset("mine");
        s.refresh();
        assert_eq!(dots(&s)[0].1, 200);
    }

    #[test]
    fn a_label_past_the_longest_is_shown_whole_and_not_printed() {
        let mut s = desk("a\nb");
        for line in 0..2 {
            s.pick_line(line);
            s.fix_height(80 * render::DOTS_PER_MM);
        }
        s.refresh();
        assert!(s.composed.as_ref().is_err_and(|e| e.contains("160 mm") && e.contains("150 mm")), "{:?}", s.composed.as_ref().err());
        assert_eq!(dots(&s), [(384, 640), (384, 640)]);
        s.fix_height(60 * render::DOTS_PER_MM);
        s.refresh();
        assert!(s.composed.is_ok() && s.near_longest(), "140 mm");
        s.fix_height(40 * render::DOTS_PER_MM);
        s.refresh();
        assert!(!s.near_longest(), "120 mm");
    }

    #[test]
    fn one_decoration_goes_round_the_picked_lines() {
        let mut s = desk("For\nMary\nfrom Ana");
        s.press_line(1, true, false);
        s.decorate(Shape::named("cookie"));
        let id = s.lines[0].deco.unwrap().id;
        assert_eq!(s.lines[1].deco.unwrap().id, id);
        assert!(s.lines[2].deco.is_none());
        // From one of its lines the whole shape changes.
        s.pick_line(1);
        s.decorate(Shape::named("shield"));
        s.set_ink(true);
        s.thicken_deco(true);
        let d = s.lines[0].deco.unwrap();
        assert_eq!((d.id, d.shape, d.filled, d.thick), (id, Shape::named("shield"), true, shape::USUAL_THICK + 1));
        assert!(s.lines[0].pen.invert && s.lines[1].pen.invert && !s.lines[2].pen.invert, "the whole shape turns black");
        s.undecorate();
        assert!(s.lines.iter().all(|l| l.deco.is_none()));
    }

    #[test]
    fn one_shape_goes_from_a_rectangle_to_a_star() {
        let mut s = desk("Mel");
        s.decorate(Shape::named("rectangle"));
        s.refresh();
        assert_eq!(s.deco_box().unwrap()[2], WIDTH_DOTS, "a rectangle fills its part");
        s.sides_deco(true);
        s.refresh();
        assert_eq!((s.deco().unwrap().shape, s.deco().unwrap().size), (Shape::named("pentagon"), Size::Auto));
        for _ in 0..8 {
            s.deepen_deco(true);
        }
        assert_eq!(s.deco().unwrap().shape, Shape::named("star"));
        for _ in 0..40 {
            s.round_deco(true);
            s.deepen_deco(true);
            s.sides_deco(true);
        }
        assert_eq!(s.deco().unwrap().shape, Shape::Made(Form { sides: 24, radius: Form::ROUND, depth: 80 }));
        s.round_deco(false);
        assert!(matches!(s.deco().unwrap().shape, Shape::Made(Form { radius: Form::MOST_RADIUS, .. })));
        s.refresh();
        assert!(s.composed.is_ok());
    }

    #[test]
    fn a_shape_is_pulled_bigger_and_stays_in_a_fixed_part() {
        let mut s = desk("Mel");
        s.decorate(Shape::named("shield"));
        s.refresh();
        let [_, _, w, h] = s.deco_box().unwrap();
        s.pull_grab((1, 1));
        s.pull_deco(40.0, 0.0);
        s.refresh();
        let [_, _, wide, tall] = s.deco_box().unwrap();
        assert_eq!(wide, w + 80);
        assert!((wide as f32 / tall as f32 - w as f32 / h as f32).abs() < 0.03, "whole: {w}x{h}, {wide}x{tall}");
        s.step_deco(1, 1);
        s.refresh();
        assert_eq!(s.deco_box().unwrap()[2] % render::DOTS_PER_MM, 0, "whole millimetres");
        s.pull_deco(5000.0, 0.0);
        s.refresh();
        assert_eq!(s.deco_box().unwrap()[2], WIDTH_DOTS);
        s.fix_width(154);
        s.fix_height(240);
        s.pull_deco(5000.0, 5000.0);
        s.refresh();
        assert_eq!((s.deco_box().unwrap()[2], dots(&s)[0]), (154, (154, 240)));
        s.fit_deco(false);
        s.refresh();
        assert!(s.deco_box().unwrap()[2] <= 154);
    }

    #[test]
    fn a_part_gets_wider_with_its_shape() {
        let mut s = desk("Mel");
        s.divide_line();
        s.pick_line(0);
        s.decorate(Shape::named("circle"));
        s.refresh();
        s.size_deco(280, 280);
        s.refresh();
        assert_eq!((s.deco_box().unwrap()[2], dots(&s)[0].0), (280, 280));
    }

    #[test]
    fn codes_go_where_the_caret_is_and_grow_with_the_size_buttons() {
        let mut s = desk("Menu here");
        s.place_caret(0, 5);
        s.qr.data = TextEdit::new("example.com");
        s.put_qr();
        assert!(s.lines[0].words().starts_with("Menu :qr=medium="), "{}", s.lines[0].words());
        assert!(s.lines[0].words().ends_with(":here"));
        s.refresh();
        let stop = s.desk.spots[0].2[5];
        s.press_paper(stop.x + 40.0, stop.y + 4.0, 1, false, false);
        assert_eq!(s.size_label(), "Medium");
        s.step_size(true);
        assert_eq!(s.size_label(), "Large");
        s.step_size(false);
        s.refresh();
        // Two clicks open it, and adding again changes that one.
        s.press_paper(stop.x + 40.0, stop.y + 4.0, 2, false, false);
        assert_eq!(s.desk.open, Panel::Qr);
        assert_eq!(s.qr.data.display().0, "https://example.com");
        s.qr.data = TextEdit::new("example.org");
        s.put_qr();
        assert_eq!(s.lines[0].text.pills().count(), 1);
        assert!(s.lines[0].words().contains("example.org"));
        // What cannot be a code is refused, and the panel says why.
        s.toggle_panel(Panel::Barcode);
        s.desk.bars = CodeKind::Ean13;
        s.desk.barcode = TextEdit::new("abc");
        s.put_barcode();
        assert!(s.desk.refused.is_some() && s.desk.open == Panel::Barcode);
    }

    #[test]
    fn a_divider_has_a_line_of_its_own() {
        let mut s = desk("Shop");
        s.put_divider();
        assert_eq!(words(&s), ["Shop", ":divider:", ""]);
        assert_eq!(s.line_at, 2);
    }

    #[test]
    fn a_turned_sheet_prints_along_the_paper() {
        let mut s = desk("Oregano");
        let across = s.composed.clone().unwrap();
        s.turn_sheet();
        s.refresh();
        let along = s.composed.clone().unwrap();
        assert_eq!(along.width, WIDTH_DOTS);
        assert!(along.height > across.height);
        assert_eq!(s.desk.size, (along.height as f32 + render::TEETH as f32, render::PREVIEW_WIDTH as f32));
        s.desk.length_text = TextEdit::new("4,5");
        s.fix_length(true);
        s.refresh();
        assert_eq!(s.composed.as_ref().unwrap().height, 45 * render::DOTS_PER_MM);
        s.save_preset("jar");
        s.use_template(Template::Blank);
        s.refresh();
        assert!(!s.desk.turned && !s.can_print());
        assert_eq!(s.desk.spots.len(), 1, "the empty line has its place on the paper");
        s.apply_preset("jar");
        assert_eq!((s.desk.turned, s.desk.length_mm), (true, Some(45)));
        assert_eq!(words(&s), ["Oregano"]);
    }

    #[test]
    fn every_ready_made_label_prints_and_comes_back_from_a_preset() {
        for t in Template::ALL {
            let mut s = desk("before");
            s.use_template(t);
            s.refresh();
            assert_eq!(s.desk.turned, t.turned());
            let first = ["Your shop", "To", "Spice", ""][Template::ALL.iter().position(|a| *a == t).unwrap()];
            assert_eq!(s.lines[s.line_at].selected_words(), first, "ready to be written over");
            if t == Template::Blank {
                continue;
            }
            let drawn = s.composed.clone().unwrap_or_else(|e| panic!("{}: {e}", t.name()));
            s.save_preset("mine");
            s.use_template(Template::Blank);
            s.apply_preset("mine");
            s.refresh();
            assert_eq!(s.composed.as_ref().unwrap(), &drawn, "{}", t.name());
        }
    }

    #[test]
    fn an_old_label_with_a_code_beside_it_keeps_the_code() {
        let mut s = desk("Tools");
        s.qr.on = true;
        s.qr.data = TextEdit::new("example.com");
        s.qr.place = QrPlace::Right;
        s.absorb_qr();
        assert!(!s.qr.on);
        assert!(s.lines.len() == 2 && s.lines[1].beside && s.lines[1].words().starts_with(":qr="));
        s.refresh();
        assert!(s.composed.is_ok());
    }

    #[test]
    fn rows_move_whole() {
        let mut s = desk("a\nb\nc");
        s.divide_line();
        s.place_caret(0, 0);
        s.move_row(false);
        assert_eq!(words(&s), ["b", "a", "", "c"]);
        assert_eq!((s.line_at, s.row_of(1)), (1, 1..3));
        s.move_row(true);
        assert_eq!(words(&s), ["a", "", "b", "c"]);
        s.press_line(1, true, false);
        s.remove_picked();
        assert_eq!(words(&s), ["b", "c"]);
    }

    #[test]
    fn minus_takes_out_a_part_or_the_line_and_ctrl_z_brings_it_back() {
        let mut s = desk("Coffee\nTea");
        s.place_caret(0, 0);
        s.divide_line();
        s.lines[1].text.insert("1.20");
        s.remove_part();
        assert_eq!((words(&s), s.line_at), (vec!["Coffee".to_string(), "Tea".into()], 0), "only the part");
        s.remove_part();
        assert_eq!(words(&s), ["Tea"], "a line with one part goes whole");
        assert!(s.can_remove());
        s.remove_part();
        assert_eq!(words(&s), [""]);
        assert!(!s.can_remove());
        assert!(s.put_back() && s.put_back());
        // What was written since is undone first, by the text box.
        s.lines[0].text.insert("x");
        assert!(!s.put_back());
        s.lines[0].text.undo();
        assert!(s.put_back());
        assert_eq!(words(&s), ["Coffee", "1.20", "Tea"]);
        assert!(s.lines[1].beside && s.line_at == 1);
        assert!(!s.put_back());
        // The first part goes: the other one starts the row, and has the caret.
        s.place_caret(0, 0);
        s.remove_part();
        assert_eq!((words(&s), s.line_at, s.lines[0].beside), (vec!["1.20".to_string(), "Tea".into()], 0, false));
    }

    #[test]
    fn a_typeface_that_is_not_here_keeps_its_name_in_a_saved_label() {
        let mut s = desk("Hello");
        s.restyle(|p| p.font = render::FontChoice::saved("No, Such Letters"));
        s.save_preset("mine");
        s.use_template(Template::Blank);
        s.apply_preset("mine");
        assert_eq!(s.lines[0].pen.font.id().replace("  ", " "), "No Such Letters");
        s.refresh();
        assert!(s.composed.is_ok());
    }

    #[test]
    fn a_picture_is_turned_a_quarter() {
        let px: Vec<u8> = (0..6u8).flat_map(|n| [n, 0, 0, 255]).collect();
        let (w, h, out) = turn_rgba(3, 2, &px);
        let reds: Vec<u8> = out.chunks(4).map(|p| p[0]).collect();
        assert_eq!((w, h, reds), (2, 3, vec![3, 0, 4, 1, 5, 2]));
        assert_eq!(word_at("one two", 5), 4..7);
        assert_eq!(word_at("one two", 3), 0..3);
    }
}
