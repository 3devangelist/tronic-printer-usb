//! What the Text tab adds to plain typing: lines with their own look, and a QR code joined to any
//! ticket. Only state and its rules live here; `render::rich` and `render::attach` do the drawing.

use rune::TextEdit;

use super::App;
use crate::render::attach::{self, QrAttach, QrData, QrPlace, QrSize, WifiSecurity};
use crate::render::rich::{self, Paragraph};
use crate::render::{Align, Fields, FontChoice, Region, Theme, themed_mapped};
use crate::protocol::{Bitmap, WIDTH_DOTS};
use crate::settings::{PresetLine, PresetQr};

/// How letters look: what the type controls of the window show and change. They work on the picked
/// line when the lines are styled one by one, and on the whole sheet otherwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    pub font: FontChoice,
    /// Letter size in dots, like `TextOpts::px`.
    pub px: f32,
    /// Lines only: a whole sheet picks the Bold typeface instead.
    pub bold: bool,
    pub align: Align,
    /// White on black.
    pub invert: bool,
}

impl Pen {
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

/// One line of a ticket written line by line.
pub struct Line {
    pub text: TextEdit,
    pub pen: Pen,
}

impl Line {
    pub fn new(text: &str, pen: Pen) -> Line {
        Line { text: TextEdit::new(text), pen }
    }

    fn paragraph(&self) -> Paragraph {
        let Pen { font, px, bold, align, invert } = self.pen;
        Paragraph { text: self.text.display().0.to_string(), font, px, bold, align, invert }
    }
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

    /// The plain sheet is being written line by line, each with its own look.
    pub fn styles_lines(&self) -> bool {
        self.lines_on && self.theme == Theme::Plain
    }

    /// The text of all the lines, as the plain box would hold it.
    fn lines_text(&self) -> String {
        self.lines.iter().map(|l| l.text.display().0.to_string()).collect::<Vec<_>>().join("\n")
    }

    /// Go from typing everything at once to styling each line, or back. The words stay, and so do
    /// the looks when the same words come back to the lines.
    pub fn toggle_lines(&mut self) {
        self.stop_editing();
        if self.lines_on {
            self.lines_on = false;
            self.text = TextEdit::new(self.lines_text());
        } else {
            let text = self.text.display().0.to_string();
            if self.lines.is_empty() || self.lines_text() != text {
                if text.lines().count() > rich::MAX_PARAGRAPHS {
                    self.error = Some(format!("At most {} lines can have their own look.", rich::MAX_PARAGRAPHS));
                    self.touch();
                    return;
                }
                let pen = self.sheet_pen();
                self.lines = text.lines().map(|l| Line::new(l, pen)).collect();
                if self.lines.is_empty() {
                    self.lines.push(Line::new("", pen));
                }
            }
            self.lines_on = true;
            self.pick_line(0);
        }
        self.touch();
    }

    /// Choose a line: its text can be typed and the type controls show and change its look.
    pub fn pick_line(&mut self, index: usize) {
        self.line_at = index.min(self.lines.len().saturating_sub(1));
        for (i, line) in self.lines.iter_mut().enumerate() {
            line.text.focused = i == self.line_at;
            if line.text.focused {
                let end = line.text.display().0.len();
                line.text.set_caret(end);
            }
        }
        self.touch();
    }

    /// A new line under the picked one, looking the same, ready to be typed.
    pub fn add_line(&mut self) {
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
        if self.lines.len() <= 1 {
            if let Some(line) = self.lines.first_mut() {
                line.text = TextEdit::new("");
            }
            self.pick_line(0);
            return;
        }
        let at = self.line_at.min(self.lines.len() - 1);
        self.lines.remove(at);
        self.pick_line(at.saturating_sub(1));
    }

    /// Swap the picked line with the one above or below it, and keep it picked.
    pub fn move_line(&mut self, up: bool) {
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
                text: l.text.display().0.to_string(),
                font: l.pen.font.id().into(),
                px: l.pen.px.to_bits(),
                bold: l.pen.bold,
                align: l.pen.align.id().into(),
                invert: l.pen.invert,
            })
            .collect()
    }

    pub(super) fn lines_from_preset(&mut self, saved: &[PresetLine]) {
        self.lines = saved
            .iter()
            .take(rich::MAX_PARAGRAPHS)
            .map(|p| {
                let pen = Pen {
                    font: FontChoice::by_id(&p.font).unwrap_or(FontChoice::Sans),
                    px: Some(f32::from_bits(p.px)).filter(|px| px.is_finite()).unwrap_or(self.text_opts.px),
                    bold: p.bold,
                    align: Align::by_id(&p.align).unwrap_or(Align::Left),
                    invert: p.invert,
                };
                Line::new(&p.text, pen)
            })
            .collect();
        self.lines_on = !self.lines.is_empty();
        self.line_at = 0;
    }

    // ---- the look of the letters ------------------------------------------------------------------

    fn sheet_pen(&self) -> Pen {
        let o = self.text_opts;
        Pen { font: o.font, px: o.px, bold: false, align: o.align, invert: o.invert }
    }

    /// The look the type controls show.
    pub fn pen(&self) -> Pen {
        match self.lines.get(self.line_at) {
            Some(line) if self.styles_lines() => line.pen,
            _ => self.sheet_pen(),
        }
    }

    /// Change that look: of the picked line, or of the whole sheet.
    pub fn restyle(&mut self, change: impl FnOnce(&mut Pen)) {
        let mut pen = self.pen();
        change(&mut pen);
        if self.styles_lines() {
            if let Some(line) = self.lines.get_mut(self.line_at) {
                line.pen = pen;
            }
        } else {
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
            self.lines.iter().all(|l| l.text.display().0.trim().is_empty())
        } else {
            self.text.display().0.trim().is_empty()
        }
    }

    /// The Text tab's ticket: the words in their theme, or line by line, with the code joined to
    /// them, and the parts that can be written on. The preview and the print both come from here.
    pub(super) fn draw_ticket(&self, fields: &Fields, qr: Option<&QrAttach>) -> Result<(Bitmap, Vec<Region>), String> {
        if self.styles_lines() {
            let list: Vec<Paragraph> = self.lines.iter().map(Line::paragraph).collect();
            let (out, spots) = rich::paragraphs_with_qr_mapped(&list, qr)?;
            let regions = spots
                .into_iter()
                .enumerate()
                .map(|(i, (x, y))| Region { key: format!("{LINE_KEY}{i}"), x0: x.start, x1: x.end, y0: y.start, y1: y.end })
                .collect();
            return Ok((out.bitmap, regions));
        }
        let body = self.text.display().0;
        let Some(qr) = qr else { return themed_mapped(self.theme, &body, fields, self.text_opts) };
        let (out, mut regions) = attach::themed_with_qr(self.theme, &body, fields, self.text_opts, qr)?;
        if self.theme == Theme::Plain && body.trim().is_empty() {
            // A code alone: there is no line to press yet, so the whole sheet is the place to write.
            regions = vec![Region { key: "body".into(), x0: 0, x1: WIDTH_DOTS, y0: 0, y1: out.bitmap.height }];
        }
        Ok((out.bitmap, regions))
    }
}

/// The parts of a ticket written line by line are called this and the number of the line.
pub const LINE_KEY: &str = "line-";

/// The line a part of the ticket belongs to, by the part's key.
pub fn line_of(key: &str) -> Option<usize> {
    key.strip_prefix(LINE_KEY)?.parse().ok()
}
