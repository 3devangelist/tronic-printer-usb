//! The plain ticket, line by line: the list of its lines and the size stepper. The type controls
//! under the list change the picked lines, one or several.

use std::sync::OnceLock;

use rune::tok::type_;
use rune::{Color, El, Icon, PillStyle, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, TextInput, glyphs};

use crate::app::App;
use crate::app::sticker::{ICON_LABEL, Line};
use crate::render::svg::{self, Piece};
use crate::style::{coral, dim, ink};

use super::{kit, print_key, strip_item};

const ROW_H: f32 = 34.0;
/// A small button at the end of the picked line.
const TOOL_W: f32 = 22.0;

/// A pictogram as the window draws it among letters.
fn glyph(name: &str) -> Option<&'static Icon> {
    static GLYPHS: OnceLock<Vec<Icon>> = OnceLock::new();
    let all = GLYPHS.get_or_init(|| svg::ICONS.iter().map(|&(name, body)| Icon { name, view: 16.0, body }).collect());
    all.iter().find(|i| i.name == name)
}

/// The words of a line that is not being typed, with its pictograms drawn.
fn shown_words(words: &str) -> El {
    let (mut out, mut pills) = (String::new(), Vec::new());
    for piece in svg::pieces(words) {
        match piece {
            Piece::Text(t) => out.push_str(t),
            Piece::Icon(name) | Piece::Object(name) => {
                let start = out.len();
                out.push_str(ICON_LABEL);
                let style = PillStyle::new().bg(Color::TRANSPARENT).fg(ink());
                pills.push((start..out.len(), glyph(name).map_or(style, |g| style.icon(g))));
            }
        }
    }
    text(out).pills(pills)
}

/// The keys of a line's box: Up and Down go to the line above and below (with Shift they pick more
/// lines), and Backspace in an empty line takes it out, as in any editor. Copy and paste go through
/// here so that pictograms survive them and a pasted list becomes lines.
pub(super) fn line_key(s: &mut App, e: &rune::KeyEvent, tx: &mut Tx) -> bool {
    let plain = !(e.mods.shift || e.mods.alt || e.mods.ctrl || e.mods.cmd);
    let last = s.lines.len().saturating_sub(1);
    let only_shift = e.mods.shift && !(e.mods.alt || e.mods.ctrl || e.mods.cmd);
    if e.is_command('v') {
        tx.read_clipboard(|s: &mut App, content: &rune::ClipboardContent, _: &mut Tx| {
            // Only a picture was copied: on the new sheet it goes in the text too.
            match content.image().filter(|_| s.on_desk() && content.text().is_empty()) {
                Some(image) => s.paste_picture(image.png()),
                None => s.paste_lines(content.text()),
            }
        });
        return true;
    }
    if let Some(line) = s.lines.get_mut(s.line_at).filter(|_| e.is_command('c') || e.is_command('x')) {
        let words = line.selected_words();
        if words.is_empty() {
            return false;
        }
        tx.copy(words);
        if e.is_command('x') {
            line.text.insert("");
            s.touch();
        }
        return true;
    }
    match &e.key {
        rune::Key::Up if only_shift => s.grow_pick(false),
        rune::Key::Down if only_shift => s.grow_pick(true),
        rune::Key::Up if plain && s.line_at > 0 => s.pick_line(s.line_at - 1),
        rune::Key::Down if plain && s.line_at < last => s.pick_line(s.line_at + 1),
        rune::Key::Backspace if plain && last > 0 && s.line_edit_mut(s.line_at).display().0.is_empty() => s.remove_line(),
        _ => return print_key(s, e, tx),
    }
    true
}

fn tool(key: &str, label: &str, glyph: &'static Icon, on: bool, press: fn(&mut App)) -> El {
    let b = row()
        .key(key.to_string())
        .role("button")
        .label(label.to_string())
        .help(label.to_string())
        .size(TOOL_W, ROW_H - 6.0)
        .center()
        .radius(6.0)
        .child(icon(glyph, 14.0).color(if on { ink() } else { dim().alpha(0.35) }).a11y_hidden());
    if on { b.focusable(true).hover(Color::WHITE.alpha(0.08)).on_press(press) } else { b.disabled(true) }
}

fn line_row(s: &App, i: usize, line: &Line) -> El {
    let typed = i == s.line_at;
    let words = line.words();
    let size = text(format!("{} pt", line.pen.points())).font(type_::LABEL).color(dim());
    // The border keeps its width, so picking a line moves nothing.
    let out = row()
        .key(format!("text-line-{i}"))
        .w_full()
        .h(ROW_H)
        .px(4.0)
        .gap(2.0)
        .center_y()
        .radius(8.0)
        .border(2.0, if line.picked { coral() } else { Color::WHITE.alpha(0.08) });
    if typed {
        return out
            .child(
                TextInput::new(&line.text)
                    .label(format!("Line {}", i + 1))
                    .placeholder("Write this line")
                    .width(None)
                    .plain()
                    .pill_colors(Color::TRANSPARENT, Some(ink()))
                    .pill_icon(glyph)
                    .on_key(line_key)
                    .on_submit(|s: &mut App, _: &mut Tx| s.add_line())
                    .on_edit(move |s: &mut App| s.line_edit_mut(i))
                    .on_change(|s: &mut App, _: &mut Tx| s.touch())
                    .build(kit())
                    .grow(1.0)
                    .min_w(0.0),
            )
            .child(tool("line-up", "Move this line up", &glyphs::CHEVRON_UP, i > 0, |s| s.move_line(true)))
            .child(tool("line-down", "Move this line down", &glyphs::CHEVRON_DOWN, i + 1 < s.lines.len(), |s| s.move_line(false)))
            .child(tool("line-remove", "Delete this line", &glyphs::CLOSE, true, |s| s.remove_line()));
    }
    let blank = words.trim().is_empty();
    out.role("button")
        .label(format!("Line {}: {words}", i + 1))
        .focusable(true)
        .hover(Color::WHITE.alpha(0.05))
        .on_press_tx(move |s: &mut App, tx: &mut Tx| {
            let m = tx.mods();
            s.press_line(i, m.shift, m.cmd || m.ctrl);
        })
        .child(
            if blank { text("(empty line)".to_string()) } else { shown_words(&words) }
                .font(type_::BODY)
                .color(if blank { dim() } else { ink() })
                .pl(6.0)
                .truncate()
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden(),
        )
        .child(size.pr(6.0).a11y_hidden())
}

/// The lines of the sheet, and what the controls under them change.
pub(super) fn lines_section(s: &App) -> El {
    let k = kit();
    let mut out = col().w_full().gap(6.0);
    for (i, line) in s.lines.iter().enumerate() {
        out = out.child(line_row(s, i, line));
    }
    let mut buttons = row()
        .gap(6.0)
        .center_y()
        .child(Button::new("+ Add line").variant(ButtonVariant::Ghost).help("Enter in a line does the same").on_press(|s: &mut App| s.add_line()).build(k).key("line-add"));
    let mut hint = format!("The settings below change {}.", s.picked_label());
    if s.lines.len() > 1 {
        let label = if s.all_lines_picked() { "One line" } else { "All lines" };
        buttons = buttons.child(Button::new(label).variant(ButtonVariant::Ghost).help("Change every line at once, or only one").on_press(|s: &mut App| s.pick_all_lines()).build(k).key("line-all"));
        hint.push_str(" Shift or Ctrl and a click pick more.");
    }
    out.child(buttons).child(text(hint).key("line-hint").font(type_::LABEL).color(coral()).wrap())
}

/// The letter size in points, as a word processor counts it.
pub(super) fn size_stepper(s: &App) -> El {
    let k = kit();
    strip_item(
        "Size",
        row()
            .gap(6.0)
            .center_y()
            .child(Button::new("−").help("Smaller").on_press(|s: &mut App| s.restyle(|p| p.step(false))).build(k).key("size-down"))
            .child(text(format!("{} pt", s.pen().points())).key("size-points").font(type_::BODY).color(ink()).w(48.0).align(rune::Align::Center))
            .child(Button::new("+").help("Bigger").on_press(|s: &mut App| s.restyle(|p| p.step(true))).build(k).key("size-up")),
        false,
    )
}
