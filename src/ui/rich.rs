//! Styling a plain ticket line by line: the list of its lines and the size stepper. The type
//! controls under the list are the ones the whole sheet uses; they follow the picked line.

use rune::tok::type_;
use rune::{Color, El, Icon, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, TextInput, glyphs};

use crate::app::App;
use crate::app::sticker::Line;
use crate::style::{coral, dim, ink};

use super::{kit, print_key, strip_item, strip_switch};

const ROW_H: f32 = 34.0;
/// A small button at the end of the picked line.
const TOOL_W: f32 = 22.0;

/// The keys of a line's box: Up and Down go to the line above and below, and Backspace in an empty
/// line takes it out, as in any editor.
fn line_key(s: &mut App, e: &rune::KeyEvent, tx: &mut Tx) -> bool {
    let plain = !(e.mods.shift || e.mods.alt || e.mods.ctrl || e.mods.cmd);
    let last = s.lines.len().saturating_sub(1);
    match &e.key {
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
    let picked = i == s.line_at;
    let words = line.text.display().0.to_string();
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
        .border(2.0, if picked { coral() } else { Color::WHITE.alpha(0.08) });
    if picked {
        return out
            .child(
                TextInput::new(&line.text)
                    .label(format!("Line {}", i + 1))
                    .placeholder("Write this line")
                    .width(None)
                    .plain()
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
        .on_press(move |s: &mut App| s.pick_line(i))
        .child(
            text(if blank { "(empty line)".to_string() } else { words })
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

/// The switch between typing everything at once and giving each line its own look, and the lines.
pub(super) fn lines_section(s: &App) -> El {
    let mut out = col().w_full().gap(6.0).child(strip_switch("Style each line", s.lines_on, |s: &mut App| s.toggle_lines()));
    if !s.styles_lines() {
        return out;
    }
    for (i, line) in s.lines.iter().enumerate() {
        out = out.child(line_row(s, i, line));
    }
    out.child(
        row().child(Button::new("+ Add line").variant(ButtonVariant::Ghost).help("Enter in a line does the same").on_press(|s: &mut App| s.add_line()).build(kit()).key("line-add")),
    )
    .child(text(format!("The settings below change line {}.", s.line_at + 1)).key("line-hint").font(type_::LABEL).color(coral()).wrap())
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
