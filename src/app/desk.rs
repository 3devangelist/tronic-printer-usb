//! The sheet as the new window works on it: the caret on the paper, lines divided into parts,
//! decorations round them, codes and pictures inside the text, the sheet turned along the paper, and
//! the ready-made labels. State and rules only: `ui::desk` draws it, `render::rich` prints it.

use std::ops::Range;
use std::path::{Path, PathBuf};

use rune::{Image, TextEdit};

use super::sticker::{ICON_LABEL, Line, Pen, QrCard};
use super::{App, Mode};
use crate::protocol::{Bitmap, WIDTH_DOTS};
use crate::render::attach::{QrAttach, QrPlace, QrSize};
use crate::render::inline::{MAX_PICTURE_MM, Object};
use crate::render::rich::{self, Spot, Stop};
use crate::render::shape::{self, Deco, Shape};
use crate::render::{self, Align, CodeKind, Family, TextOpts, Theme};

/// The most parts a line is divided into: a sixth would be 8 mm wide.
pub const MAX_PARTS: usize = 5;
/// The least paper shown while there is little on it, in dots.
const MIN_SHOWN: usize = 150;
/// How long an empty sheet turned along the paper is shown, in dots: 5 cm.
const EMPTY_LENGTH: usize = 400;
/// How wide a picture goes in, in millimetres.
const PICTURE_MM: u8 = 20;

/// What is open over the sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Panel {
    #[default]
    None,
    Icons,
    Qr,
    Barcode,
    Shapes,
    Fonts,
    Print,
    /// The settings of a ready-made ticket, on a small screen.
    Ticket,
    About,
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
            Template::Gift => "To and from, in a heart",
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
                let deco = Some(Deco { id: 1, shape: Shape::Heart, filled: false, thick: shape::USUAL_THICK });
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
    /// The code being typed for a barcode, and its kind.
    pub barcode: TextEdit,
    pub bars: CodeKind,
    /// Why the last code or picture could not be added.
    pub refused: Option<String>,
    /// The characters the code being changed takes, when the panel was opened on one.
    pub replaces: Option<Range<usize>>,
    /// Small pictures of the ready-made labels, drawn the first time the page is opened.
    pub samples: Vec<Image>,
    /// The shapes of the decorations, for their buttons, in the order of `Shape::ALL`.
    pub shapes: Vec<Image>,
}

impl Default for Desk {
    fn default() -> Self {
        Desk {
            open: Panel::None,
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
            barcode: TextEdit::new(""),
            bars: CodeKind::Code128,
            refused: None,
            replaces: None,
            samples: Vec::new(),
            shapes: Vec::new(),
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
        if a != b || a != if forward { line.text.text.len() } else { 0 } {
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
                self.lines[first].share = 1.0;
                self.pick_line(first);
                return;
            }
            if !self.room_for(row.len()) {
                return;
            }
            let new: Vec<Line> = row.clone().map(|i| Line { text: TextEdit::new(""), ..self.lines[i].like() }).collect();
            self.lines.splice(row.end..row.end, new);
            self.pick_line(row.end);
            return;
        }
        if !self.room_for(1) {
            return;
        }
        let line = &mut self.lines[at];
        let (a, b) = line.text.range();
        let after = line.words_in(b, line.text.text.len());
        if b < line.text.text.len() || a != b {
            line.text.set_selection(a, line.text.text.len());
            line.text.insert("");
        }
        let new = Line { text: Line::new(&after, line.pen).text, ..line.like() };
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
        } else if whole(self.row_of(at)) && whole(self.row_of(at - 1)) {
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
        self.drop_lines(|i| picked[i]);
        self.pick_line(first.saturating_sub(1).min(self.lines.len() - 1));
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
        let mut new = Line { text: TextEdit::new(""), beside: true, ..self.lines[at].like() };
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
        let left = (left + by).clamp(30.0, both - 30.0) / both;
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
            self.redecorate(|d| *d = d.map(|d| Deco { shape, ..d }));
            return;
        }
        let id = self.lines.iter().filter_map(|l| l.deco).map(|d| d.id).max().unwrap_or(0) + 1;
        let look = self.deco().unwrap_or(Deco { id, shape, filled: false, thick: shape::USUAL_THICK });
        self.lines.iter_mut().filter(|l| l.picked).for_each(|l| l.deco = Some(Deco { id, shape, ..look }));
        self.touch();
    }

    pub fn undecorate(&mut self) {
        self.redecorate(|d| *d = None);
    }

    pub fn fill_deco(&mut self, filled: bool) {
        self.redecorate(|d| *d = d.map(|d| Deco { filled, ..d }));
    }

    pub fn thicken_deco(&mut self, up: bool) {
        self.redecorate(|d| {
            *d = d.map(|d| Deco { thick: if up { d.thick + 1 } else { d.thick.saturating_sub(1) }.clamp(shape::MIN_THICK, shape::MAX_THICK), ..d });
        });
    }

    // ---- codes and pictures in the text --------------------------------------------------------------

    /// Put a code, a picture or a divider where the caret is, or in place of the one being changed.
    pub fn put_object(&mut self, object: &Object) {
        self.sync_lines();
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

    pub fn put_picture(&mut self, path: &Path) {
        if let Err(e) = render::load_picture(path) {
            self.error = Some(e);
            self.touch();
            return;
        }
        self.error = None;
        self.put_object(&Object::Picture { path: path.to_string_lossy().into_owned(), mm: PICTURE_MM });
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
            Some((range, Object::Picture { path, mm })) => {
                let mm = if up { mm.saturating_add(2) } else { mm.saturating_sub(2) }.clamp(4, MAX_PICTURE_MM);
                Some((range, Object::Picture { path, mm }))
            }
            Some((range, Object::Qr { data, size })) => {
                let at = QrSize::ALL.iter().position(|s| *s == size).unwrap_or(0);
                let to = if up { at + 1 } else { at.saturating_sub(1) }.min(QrSize::ALL.len() - 1);
                Some((range, Object::Qr { data, size: QrSize::ALL[to] }))
            }
            _ => None,
        };
        let Some((range, object)) = bigger else {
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
            Some((_, Object::Picture { mm, .. })) => format!("{mm} mm"),
            Some((_, Object::Qr { size, .. })) => match size {
                QrSize::Small => "Small".into(),
                QrSize::Medium => "Medium".into(),
                QrSize::Large => "Large".into(),
            },
            _ => format!("{} pt", self.pen().points()),
        }
    }

    // ---- panels ----------------------------------------------------------------------------------

    /// Open a panel, or close it when it is the one open.
    pub fn toggle_panel(&mut self, panel: Panel) {
        if self.desk.open == panel {
            self.close_panel();
            return;
        }
        self.desk.open = panel;
        self.desk.replaces = None;
        self.desk.refused = None;
        if panel == Panel::Icons {
            self.make_icon_thumbs();
        }
        self.touch();
    }

    pub fn close_panel(&mut self) {
        self.desk.open = Panel::None;
        self.desk.replaces = None;
        self.desk.refused = None;
        self.focus_line();
        self.touch();
    }

    // ---- the sheet along the paper --------------------------------------------------------------------

    pub fn turn_sheet(&mut self) {
        self.desk.turned = !self.desk.turned;
        self.touch();
    }

    /// The fixed length typed in the box, or as long as the text.
    pub fn fix_length(&mut self, fixed: bool) {
        self.desk.length_mm = fixed.then(|| self.typed_length().unwrap_or(60));
        self.touch();
    }

    fn typed_length(&self) -> Option<u16> {
        let cm: f32 = self.desk.length_text.display().0.trim().trim_end_matches("cm").trim().replace(',', ".").parse().ok()?;
        (1.0..=30.0).contains(&cm).then(|| (cm * 10.0).round() as u16)
    }

    /// The box of the length changed. What is not a length between 1 and 30 cm waits to be finished.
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
        let pictures = Shape::ALL.map(|s| {
            let w = if matches!(s, Shape::Heart | Shape::Star | Shape::Seal) { 80 } else { 120 };
            let b = shape::draw(s, w, 80, false, 4).unwrap_or_else(|_| Bitmap::blank(80));
            let (w, h, px) = render::icon_rgba(&b);
            let image = cache.rgba(w, h, px);
            if rune::is_headless() {
                let _ = image.wait();
            }
            image
        });
        self.desk.shapes = pictures.into();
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
                    let long = self.desk.length_mm.map_or(EMPTY_LENGTH, |mm| mm as usize * render::DOTS_PER_MM);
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
            let read = self.desk.spots.iter().map(|s| s.0.end).max().unwrap_or(0);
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

/// White rows under a short ticket.
fn at_least(b: Bitmap, rows: usize) -> Bitmap {
    let more = rows.saturating_sub(b.height);
    if more == 0 { b } else { render::draw::pad(&b, 0, more) }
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

    #[test]
    fn one_decoration_goes_round_the_picked_lines() {
        let mut s = desk("For\nMary\nfrom Ana");
        s.press_line(1, true, false);
        s.decorate(Shape::Heart);
        let id = s.lines[0].deco.unwrap().id;
        assert_eq!(s.lines[1].deco.unwrap().id, id);
        assert!(s.lines[2].deco.is_none());
        // From one of its lines the whole shape changes.
        s.pick_line(1);
        s.decorate(Shape::Star);
        s.fill_deco(true);
        s.thicken_deco(true);
        let d = s.lines[0].deco.unwrap();
        assert_eq!((d.id, d.shape, d.filled, d.thick), (id, Shape::Star, true, shape::USUAL_THICK + 1));
        s.undecorate();
        assert!(s.lines.iter().all(|l| l.deco.is_none()));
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
    fn a_picture_is_turned_a_quarter() {
        let px: Vec<u8> = (0..6u8).flat_map(|n| [n, 0, 0, 255]).collect();
        let (w, h, out) = turn_rgba(3, 2, &px);
        let reds: Vec<u8> = out.chunks(4).map(|p| p[0]).collect();
        assert_eq!((w, h, reds), (2, 3, vec![3, 0, 4, 1, 5, 2]));
        assert_eq!(word_at("one two", 5), 4..7);
        assert_eq!(word_at("one two", 3), 0..3);
    }
}
