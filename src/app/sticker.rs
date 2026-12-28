//! The plain sheet of the Text tab, written in lines that each have their own look, and a QR code joined to any
//! ticket. Only state and its rules live here; `render::rich` and `render::attach` do the drawing.

use rune::TextEdit;

use super::App;
use crate::render::inline::{Object, Wide};
use crate::render::attach::{self, QrAttach, QrData, QrPlace, QrSize, WifiSecurity};
use crate::render::rich::{self, Paragraph, Spot, Valign};
use crate::render::shape::Deco;
use crate::render::svg::{self, Piece};
use crate::render::{Align, Fields, FontChoice, Region, TextOpts, Theme, themed_mapped};
use crate::protocol::{Bitmap, WIDTH_DOTS};
use crate::settings::{PresetCell, PresetLine, PresetPart, PresetQr};

/// How the letters of a line look: what the type controls of the window show and change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    pub font: FontChoice,
    /// Letter size in dots, like `TextOpts::px`.
    pub px: f32,
    pub bold: bool,
    pub align: Align,
    /// White on black.
    pub invert: bool,
    /// Where it stands in a part taller than it.
    pub valign: Valign,
    /// On a line of a fixed height, letters as big as it takes: nobody chose their size.
    pub fit: bool,
}

impl Pen {
    /// The look a fresh line takes from the settings of the sheet.
    pub fn of(o: &TextOpts) -> Pen {
        Pen { font: o.font, px: o.px, bold: false, align: o.align, invert: o.invert, valign: Valign::default(), fit: false }
    }

    /// The letter size in whole points, as the window says it.
    pub fn points(&self) -> f32 {
        rich::dots_to_points(self.px).round()
    }

    /// One press of "+" or "−": a point at a time for small letters, bigger steps for big ones.
    pub fn step(&mut self, up: bool) {
        let now = self.points();
        // Going down from 20 lands on 19, as going up from 19 landed on 20.
        let from = if up { now } else { now - 1.0 };
        let by = if from < 20.0 {
            1.0
        } else if from < 48.0 {
            2.0
        } else {
            4.0
        };
        self.px = rich::points_to_dots(if up { now + by } else { now - by });
    }
}

/// One line of the plain sheet.
#[derive(Clone)]
pub struct Line {
    pub text: TextEdit,
    pub pen: Pen,
    /// The type controls change this line. The line being typed always is.
    pub picked: bool,
    /// Beside the line before it, as another part of the same row.
    pub beside: bool,
    /// How much of its row it takes, next to the other parts.
    pub share: f32,
    /// The decoration round it, and round the others with the same number.
    pub deco: Option<Deco>,
    /// Its fixed width and the fixed height of its row, in dots.
    pub wide: Option<u16>,
    pub tall: Option<u16>,
    /// It came with the fixed width of the part beside it, to take the rest of the paper.
    pub filler: bool,
}

/// What stands for a pictogram in a line's box: the window draws the picture before it.
pub const ICON_LABEL: &str = "\u{a0}";

impl Line {
    /// A line from its words, with pictograms by name (`:heart-fill:`).
    pub fn new(words: &str, pen: Pen) -> Line {
        let mut text = TextEdit::new("");
        write_words(&mut text, words);
        text.clear_history();
        Line { text, pen, picked: false, beside: false, share: 1.0, deco: None, wide: None, tall: None, filler: false }
    }

    /// What is written, with pictograms by name.
    pub fn words(&self) -> String {
        if self.text.pills().next().is_none() {
            return self.text.display().0.to_string();
        }
        self.words_in(0, self.text.text.len())
    }

    /// The picture, when the line is that and nothing else: then it takes no text.
    pub fn photo(&self) -> Option<(String, Wide)> {
        let (range, name) = self.text.pills().next()?;
        if range.start > 0 || range.end < self.text.text.len() {
            return None;
        }
        match Object::parse(name)? {
            Object::Picture { path, wide } => Some((path, wide)),
            _ => None,
        }
    }

    /// What is selected in the box, with pictograms by name.
    pub fn selected_words(&self) -> String {
        let (a, b) = self.text.range();
        self.words_in(a, b)
    }

    /// An empty line that looks the same and has the same place in its row.
    pub fn like(&self) -> Line {
        Line { text: TextEdit::new(""), pen: self.pen, picked: false, beside: self.beside, share: self.share, deco: self.deco, wide: self.wide, tall: self.tall, filler: self.filler }
    }

    /// Something about its measures was chosen, and has to be saved.
    fn is_measured(&self) -> bool {
        self.wide.is_some() || self.tall.is_some() || self.filler || self.pen.valign != Valign::default()
    }

    /// Type words at the caret, with pictograms by name.
    pub fn write(&mut self, words: &str) {
        write_words(&mut self.text, words);
    }

    pub fn words_in(&self, start: usize, end: usize) -> String {
        let all = &self.text.text;
        let mut pills: Vec<_> = self.text.pills().filter(|(r, _)| r.start >= start && r.end <= end).collect();
        pills.sort_by_key(|(r, _)| r.start);
        let (mut out, mut at) = (String::new(), start);
        for (r, name) in pills {
            out.push_str(&all[at..r.start]);
            out.push_str(&svg::icon_token(name));
            at = r.end;
        }
        out.push_str(&all[at..end]);
        out
    }

    pub fn paragraph(&self) -> Paragraph {
        Paragraph { beside: self.beside, share: self.share, deco: self.deco, wide: self.wide.map(usize::from), tall: self.tall.map(usize::from), ..paragraph(self.words(), self.pen) }
    }
}

/// Type words at the caret: each pictogram goes in as one character, deleted with one Backspace.
fn write_words(edit: &mut TextEdit, words: &str) {
    for piece in svg::pieces(words) {
        match piece {
            Piece::Text(t) => edit.insert(t),
            Piece::Icon(name) | Piece::Object(name) => edit.insert_pill(name, ICON_LABEL),
        }
    }
}

fn paragraph(text: String, pen: Pen) -> Paragraph {
    let Pen { font, px, bold, align, invert, valign, fit } = pen;
    Paragraph { text, font, px, bold, align, invert, valign, fit, ..Paragraph::default() }
}

/// A text as the lines of the sheet: always at least one, and never more than a ticket takes. The
/// last one keeps whatever is over, so nothing of a long text is lost.
fn split_lines(text: &str) -> Vec<String> {
    let mut out: Vec<String> = text.lines().map(String::from).collect();
    if out.is_empty() {
        out.push(String::new());
    }
    if out.len() > rich::MAX_PARAGRAPHS {
        let rest = out.split_off(rich::MAX_PARAGRAPHS - 1).join("\n");
        out.push(rest);
    }
    out
}

/// What the code of the QR card says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QrKind {
    Text,
    #[default]
    Link,
    Wifi,
}

impl QrKind {
    pub const ALL: [QrKind; 3] = [QrKind::Text, QrKind::Link, QrKind::Wifi];

    pub fn id(self) -> &'static str {
        match self {
            QrKind::Text => "text",
            QrKind::Link => "link",
            QrKind::Wifi => "wifi",
        }
    }

    fn by_id(id: &str) -> Option<QrKind> {
        QrKind::ALL.into_iter().find(|k| k.id() == id)
    }
}

/// The QR card: what is written in it stays there while the switch is off.
pub struct QrCard {
    pub on: bool,
    pub kind: QrKind,
    /// The text or the link.
    pub data: TextEdit,
    pub ssid: TextEdit,
    pub password: TextEdit,
    pub security: WifiSecurity,
    pub hidden: bool,
    /// Where the user wants the code; a theme with no room there moves it (see [`App::qr_place`]).
    pub place: QrPlace,
    pub size: QrSize,
    pub align: Align,
    pub caption: TextEdit,
}

impl Default for QrCard {
    fn default() -> Self {
        QrCard {
            on: false,
            kind: QrKind::default(),
            data: TextEdit::new(""),
            ssid: TextEdit::new(""),
            password: TextEdit::new(""),
            security: WifiSecurity::default(),
            hidden: false,
            place: QrPlace::default(),
            size: QrSize::default(),
            align: Align::Center,
            caption: TextEdit::new(""),
        }
    }
}

impl QrCard {
    /// Nothing written yet in the box the code is made from: a hint is enough, not an alarm.
    pub fn is_blank(&self) -> bool {
        let edit = if self.kind == QrKind::Wifi { &self.ssid } else { &self.data };
        edit.display().0.trim().is_empty()
    }

    /// A card that says this.
    pub fn saying(data: &str) -> QrCard {
        let kind = if data.contains("://") { QrKind::Link } else { QrKind::Text };
        QrCard { kind, data: TextEdit::new(data), ..QrCard::default() }
    }

    /// What the code holds, or what is missing.
    pub fn encoded(&self) -> Result<String, String> {
        self.data().encode()
    }

    fn data(&self) -> QrData {
        let data = self.data.display().0.to_string();
        match self.kind {
            QrKind::Text => QrData::Text(data),
            QrKind::Link => QrData::Link(data),
            QrKind::Wifi => QrData::Wifi {
                ssid: self.ssid.display().0.to_string(),
                password: self.password.display().0.to_string(),
                security: self.security,
                hidden: self.hidden,
            },
        }
    }

    pub(super) fn to_preset(&self) -> Option<PresetQr> {
        self.on.then(|| PresetQr {
            kind: self.kind.id().into(),
            data: self.data.display().0.to_string(),
            ssid: self.ssid.display().0.to_string(),
            password: self.password.display().0.to_string(),
            security: self.security.id().into(),
            hidden: self.hidden,
            place: self.place.id().into(),
            size: self.size.id().into(),
            align: self.align.id().into(),
            caption: self.caption.display().0.to_string(),
        })
    }

    /// The card a preset puts back. An unknown name takes its default, like a font nobody has.
    pub(super) fn from_preset(preset: Option<&PresetQr>) -> QrCard {
        let Some(p) = preset else { return QrCard::default() };
        QrCard {
            on: true,
            kind: QrKind::by_id(&p.kind).unwrap_or_default(),
            data: TextEdit::new(&p.data),
            ssid: TextEdit::new(&p.ssid),
            password: TextEdit::new(&p.password),
            security: WifiSecurity::by_id(&p.security).unwrap_or_default(),
            hidden: p.hidden,
            place: QrPlace::by_id(&p.place).unwrap_or_default(),
            size: QrSize::by_id(&p.size).unwrap_or_default(),
            align: Align::by_id(&p.align).unwrap_or(Align::Center),
            caption: TextEdit::new(&p.caption),
        }
    }
}

/// A message of the renderer as the window shows it: a sentence starts with a capital.
pub fn sentence(e: &str) -> String {
    let mut chars = e.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

impl App {
    // ---- lines ----------------------------------------------------------------------------------

    /// The plain sheet is written line by line, each with its own look. A theme draws its own type.
    pub fn styles_lines(&self) -> bool {
        self.theme == Theme::Plain
    }

    /// The words of all the lines, as one text.
    fn lines_text(&self) -> String {
        self.lines.iter().map(Line::words).collect::<Vec<_>>().join("\n")
    }

    /// The sheet's text was replaced as a whole (a preset, another theme, an example) since the lines
    /// were last read from it: the lines have to follow it. Otherwise it follows them.
    fn text_leads(&self) -> bool {
        self.lines.is_empty() || (self.text.display().0 != self.lines_seen && self.lines_text() == self.lines_seen)
    }

    /// Make the lines and the sheet's text say the same. Words that came from elsewhere take the look
    /// of the sheet; lines that only changed theme and came back keep theirs.
    pub fn sync_lines(&mut self) {
        if !self.styles_lines() {
            return;
        }
        if self.text_leads() {
            let pen = Pen::of(&self.text_opts);
            self.lines = split_lines(&self.text.display().0).iter().map(|l| Line::new(l, pen)).collect();
            self.line_at = 0;
            self.lines[0].picked = true;
        }
        self.follow_lines();
    }

    /// The sheet's text says what the lines say.
    pub(super) fn follow_lines(&mut self) {
        let words = self.lines_text();
        if self.text.display().0 != words {
            self.text = TextEdit::new(&words);
        }
        self.lines_seen = words;
    }

    pub(super) fn paragraphs(&self) -> Vec<Paragraph> {
        if self.text_leads() {
            let pen = Pen::of(&self.text_opts);
            split_lines(&self.text.display().0).into_iter().map(|l| paragraph(l, pen)).collect()
        } else {
            self.lines.iter().map(Line::paragraph).collect()
        }
    }

    /// Choose a line: its text can be typed and the type controls show and change its look.
    pub fn pick_line(&mut self, index: usize) {
        self.sync_lines();
        self.stop_measuring();
        self.line_at = index.min(self.lines.len().saturating_sub(1));
        for (i, line) in self.lines.iter_mut().enumerate() {
            line.picked = i == self.line_at;
            line.text.focused = line.picked;
            if line.picked {
                let end = line.text.text.len();
                line.text.set_caret(end);
            }
        }
        self.touch();
    }

    /// A press on a line: alone it picks that line, with Shift every line up to it, and with Ctrl it
    /// adds the line to the picked ones or takes it out.
    pub fn press_line(&mut self, index: usize, shift: bool, ctrl: bool) {
        self.sync_lines();
        if index >= self.lines.len() || !(shift || ctrl) {
            self.pick_line(index);
        } else if shift {
            self.pick_range(self.line_at.min(index), self.line_at.max(index));
        } else if index != self.line_at {
            self.lines[index].picked = !self.lines[index].picked;
            self.touch();
        }
    }

    pub(super) fn pick_range(&mut self, first: usize, last: usize) {
        for (i, line) in self.lines.iter_mut().enumerate() {
            line.picked = (first..=last).contains(&i);
        }
        self.touch();
    }

    /// Shift with Up or Down in a line: one line more on that side, or one less on the other.
    pub fn grow_pick(&mut self, down: bool) {
        self.sync_lines();
        let at = self.line_at;
        let first = self.lines.iter().position(|l| l.picked).unwrap_or(at).min(at);
        let last = self.lines.iter().rposition(|l| l.picked).unwrap_or(at).max(at);
        let (first, last) = match down {
            true if first < at => (first + 1, last),
            true => (first, (last + 1).min(self.lines.len() - 1)),
            false if last > at => (first, last - 1),
            false => (first.saturating_sub(1), last),
        };
        self.pick_range(first, last);
    }

    /// Every line at once, or only the one being typed when they all are.
    pub fn pick_all_lines(&mut self) {
        self.sync_lines();
        if self.all_lines_picked() {
            self.pick_range(self.line_at, self.line_at);
        } else {
            self.pick_range(0, self.lines.len() - 1);
        }
    }

    pub fn all_lines_picked(&self) -> bool {
        self.lines.iter().all(|l| l.picked)
    }

    /// Which lines the type controls change, in words.
    pub fn picked_label(&self) -> String {
        let picked: Vec<usize> = (0..self.lines.len()).filter(|i| self.lines[*i].picked).map(|i| i + 1).collect();
        match picked[..] {
            [] => format!("line {}", self.line_at + 1),
            [one] => format!("line {one}"),
            [first, .., last] if picked.len() == self.lines.len() => format!("all the lines, {first} to {last}"),
            [first, .., last] if last - first + 1 == picked.len() => format!("lines {first} to {last}"),
            _ => format!("lines {}", picked.iter().map(usize::to_string).collect::<Vec<_>>().join(", ")),
        }
    }

    /// Paste into the line being typed. Each line of the pasted text becomes a line of the sheet.
    pub fn paste_lines(&mut self, text: &str) {
        self.sync_lines();
        if !self.past_photo() {
            return;
        }
        let clean = |l: &str| l.chars().map(|c| if c == '\t' { ' ' } else { c }).filter(|c| !c.is_control()).collect::<String>();
        let mut new = text.lines().map(clean);
        let (Some(first), Some(line)) = (new.next(), self.lines.get_mut(self.line_at)) else { return };
        write_words(&mut line.text, &first);
        let pen = line.pen;
        let room = rich::MAX_PARAGRAPHS.saturating_sub(self.lines.len());
        let rest: Vec<Line> = new.map(|l| Line::new(&l, pen)).collect();
        if rest.len() > room {
            self.error = Some(format!("A ticket takes at most {} lines: the last ones were left out.", rich::MAX_PARAGRAPHS));
        }
        let (at, more) = (self.line_at + 1, rest.len().min(room));
        self.lines.splice(at..at, rest.into_iter().take(room));
        if more > 0 {
            self.pick_line(self.line_at + more);
        }
        self.touch();
    }

    /// A press on a pictogram. On the plain sheet it goes into the line being typed, at the caret,
    /// like any other character; on a theme it is pinned to the ticket and can be dragged.
    pub fn put_icon(&mut self, name: &str) {
        if !self.styles_lines() {
            self.add_icon(name);
            return;
        }
        self.sync_lines();
        if svg::icon_named(name).is_none() || !self.past_photo() {
            return;
        }
        let at = self.line_at.min(self.lines.len() - 1);
        for (i, line) in self.lines.iter_mut().enumerate() {
            line.text.focused = i == at;
        }
        self.lines[at].text.insert_pill(name, ICON_LABEL);
        self.touch();
    }

    /// Take every pictogram off the ticket, pinned or written.
    pub fn clear_icons(&mut self) {
        self.placements.clear();
        self.set_icon("");
        if !self.styles_lines() {
            return;
        }
        self.sync_lines();
        for line in &mut self.lines {
            let words = line.words();
            let pieces = svg::pieces(&words);
            if pieces.iter().any(|p| matches!(p, Piece::Icon(_))) {
                let kept: String = pieces.iter().filter_map(|p| if let Piece::Text(t) = p { Some(*t) } else { None }).collect();
                line.text.replace_text(kept);
            }
        }
        self.touch();
    }

    /// There is a pictogram on the ticket, pinned or written.
    pub fn has_icons(&self) -> bool {
        !self.placements.is_empty() || (self.styles_lines() && self.lines.iter().any(|l| l.text.pills().next().is_some()))
    }

    /// A new line under the picked one, looking the same, ready to be typed.
    pub fn add_line(&mut self) {
        self.sync_lines();
        if self.lines.len() >= rich::MAX_PARAGRAPHS {
            self.error = Some(format!("A ticket takes at most {} lines.", rich::MAX_PARAGRAPHS));
            self.touch();
            return;
        }
        let at = (self.line_at + 1).min(self.lines.len());
        let pen = self.pen();
        self.lines.insert(at, Line::new("", pen));
        self.pick_line(at);
    }

    /// Take the picked line out. The last one is only emptied: there is always a line to write on.
    pub fn remove_line(&mut self) {
        self.sync_lines();
        if self.lines.len() <= 1 {
            if let Some(line) = self.lines.first_mut() {
                line.text = TextEdit::new("");
            }
            self.pick_line(0);
            return;
        }
        let at = self.line_at.min(self.lines.len() - 1);
        let gone = self.lines.remove(at);
        // The part after it starts the row now.
        if let Some(next) = self.lines.get_mut(at).filter(|_| !gone.beside) {
            next.beside = false;
        }
        self.pick_line(at.saturating_sub(1));
    }

    /// Swap the picked line with the one above or below it, and keep it picked.
    pub fn move_line(&mut self, up: bool) {
        self.sync_lines();
        let from = self.line_at;
        let to = if up { from.checked_sub(1) } else { Some(from + 1) };
        if let Some(to) = to.filter(|to| *to < self.lines.len()) {
            self.lines.swap(from, to);
            self.pick_line(to);
        }
    }

    /// The box of a line. The window may still hold the box of a line that has just gone: the sheet's
    /// own text stands in for it, unseen, until the next frame.
    pub fn line_edit_mut(&mut self, index: usize) -> &mut TextEdit {
        if index < self.lines.len() { &mut self.lines[index].text } else { &mut self.text }
    }

    pub(super) fn lines_to_preset(&self) -> Vec<PresetLine> {
        if !self.styles_lines() {
            return Vec::new();
        }
        self.lines
            .iter()
            .map(|l| PresetLine {
                text: l.words(),
                // A comma would end the name in the file.
                font: l.pen.font.id().replace(',', " "),
                px: l.pen.px.to_bits(),
                bold: l.pen.bold,
                align: l.pen.align.id().into(),
                invert: l.pen.invert,
                part: (l.beside || l.share != 1.0 || l.deco.is_some() || l.is_measured()).then(|| PresetPart {
                    beside: l.beside,
                    share: l.share.to_bits(),
                    deco: l.deco.map(|d| (d.id, d.code(), d.filled, d.thick)),
                    cell: l.is_measured().then(|| PresetCell {
                        wide: l.wide.unwrap_or(0),
                        tall: l.tall.unwrap_or(0),
                        fit: l.pen.fit,
                        valign: l.pen.valign.id().into(),
                        filler: l.filler,
                    }),
                }),
            })
            .collect()
    }

    pub(super) fn lines_from_preset(&mut self, saved: &[PresetLine]) {
        self.lines = saved
            .iter()
            .take(rich::MAX_PARAGRAPHS)
            .map(|p| {
                let part = p.part.clone().unwrap_or(PresetPart { share: 1.0_f32.to_bits(), ..PresetPart::default() });
                let cell = part.cell.unwrap_or_default();
                let measure = |dots: u16| (dots > 0).then(|| dots.clamp(rich::LEAST as u16, rich::MAX_LENGTH as u16));
                let pen = Pen {
                    font: FontChoice::saved(&p.font),
                    px: Some(f32::from_bits(p.px)).filter(|px| px.is_finite()).unwrap_or(self.text_opts.px),
                    bold: p.bold,
                    align: Align::by_id(&p.align).unwrap_or(Align::Left),
                    invert: p.invert,
                    valign: Valign::by_id(&cell.valign).unwrap_or_default(),
                    fit: cell.fit,
                };
                Line {
                    beside: part.beside,
                    share: Some(f32::from_bits(part.share)).filter(|s| s.is_finite() && *s > 0.0).unwrap_or(1.0),
                    deco: part.deco.and_then(|(id, shape, filled, thick)| Deco::read(id, &shape, filled, thick)),
                    wide: measure(cell.wide),
                    tall: measure(cell.tall),
                    filler: cell.filler,
                    ..Line::new(&p.text, pen)
                }
            })
            .collect();
        self.line_at = 0;
        if let Some(first) = self.lines.first_mut() {
            first.picked = true;
            first.beside = false;
            self.lines_seen = self.lines_text();
            self.text = TextEdit::new(&self.lines_seen);
        }
    }

    // ---- the look of the letters ------------------------------------------------------------------

    /// The look the type controls show: the one of the line being typed.
    pub fn pen(&self) -> Pen {
        match self.lines.get(self.line_at) {
            Some(line) if !self.text_leads() => line.pen,
            _ => Pen::of(&self.text_opts),
        }
    }

    /// Change the look of the picked lines. When that is the whole sheet, the words that replace it
    /// later look the same.
    pub fn restyle(&mut self, change: impl Fn(&mut Pen)) {
        self.sync_lines();
        self.lines.iter_mut().filter(|l| l.picked).for_each(|l| change(&mut l.pen));
        if self.all_lines_picked() {
            let pen = self.pen();
            let o = &mut self.text_opts;
            (o.font, o.px, o.align, o.invert) = (pen.font, pen.px, pen.align, pen.invert);
        }
        self.touch();
    }

    // ---- the QR code ------------------------------------------------------------------------------

    /// The switch of the QR card. Turning it on opens the card, so the box to fill in is in sight.
    pub fn toggle_qr(&mut self) {
        self.qr.on = !self.qr.on;
        if self.qr.on {
            self.right_open = Some(super::RightSection::Qr);
        }
        self.touch();
    }

    /// Where the code goes on this theme: where the user put it, or the first place the theme has
    /// room for. `None` on a theme that takes no code.
    pub fn qr_place(&self) -> Option<QrPlace> {
        let places = attach::places_for(self.theme);
        places.iter().copied().find(|p| *p == self.qr.place).or_else(|| places.first().copied())
    }

    /// The code to join to the ticket, `None` for none, or why the card cannot make one.
    pub(super) fn qr_state(&self) -> Result<Option<QrAttach>, String> {
        let Some(place) = self.qr_place().filter(|_| self.qr.on) else { return Ok(None) };
        let caption = self.qr.caption.display().0.trim().to_string();
        let qr = QrAttach {
            place,
            size: self.qr.size,
            align: self.qr.align,
            caption: Some(caption).filter(|c| !c.is_empty()),
            ..QrAttach::new(self.qr.data().encode()?)
        };
        attach::check(&qr)?;
        Ok(Some(qr))
    }

    // ---- the ticket -------------------------------------------------------------------------------

    /// Nothing is written on the ticket. A QR code may still be there.
    pub(super) fn words_blank(&self) -> bool {
        if self.styles_lines() {
            self.paragraphs().iter().all(|p| p.text.trim().is_empty())
        } else {
            self.text.display().0.trim().is_empty()
        }
    }

    /// The lines of the plain sheet as parts that can be pressed.
    pub(super) fn line_regions(&self, spots: &[Spot], height: usize) -> Vec<Region> {
        if spots.is_empty() {
            // A code alone: there is no line to press yet, so the whole sheet is the place to write.
            return vec![Region { key: format!("{LINE_KEY}{}", self.line_at), x0: 0, x1: WIDTH_DOTS, y0: 0, y1: height }];
        }
        let region = |(i, (x, y, ..)): (usize, &Spot)| Region { key: format!("{LINE_KEY}{i}"), x0: x.start, x1: x.end, y0: y.start, y1: y.end };
        spots.iter().enumerate().map(region).collect()
    }

    /// The Text tab's ticket: the words in their theme, or the lines of the plain sheet, with the code joined to
    /// them, and the parts that can be written on. The preview and the print both come from here.
    pub(super) fn draw_ticket(&self, fields: &Fields, qr: Option<&QrAttach>) -> Result<(Bitmap, Vec<Region>), String> {
        if self.styles_lines() {
            let (bitmap, spots) = self.draw_lines(qr)?;
            let regions = self.line_regions(&spots, bitmap.height);
            return Ok((bitmap, regions));
        }
        let body = self.text.display().0;
        let Some(qr) = qr else { return themed_mapped(self.theme, &body, fields, self.text_opts) };
        let (out, regions) = attach::themed_with_qr(self.theme, &body, fields, self.text_opts, qr)?;
        Ok((out.bitmap, regions))
    }
}

/// The parts of a ticket written line by line are called this and the number of the line.
pub const LINE_KEY: &str = "line-";

/// The line a part of the ticket belongs to, by the part's key.
pub fn line_of(key: &str) -> Option<usize> {
    key.strip_prefix(LINE_KEY)?.parse().ok()
}
