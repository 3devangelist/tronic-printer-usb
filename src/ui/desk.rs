//! The window that works on the paper itself: what is typed, divided, decorated and measured is on the
//! sheet, and the controls round it change what is picked there. The first window, with its columns of
//! settings, is `ui::view` with `TP_CLASSIC=1`.

use std::f32::consts::FRAC_PI_2;

use rune::tok::type_;
use rune::{Color, Cursor, Cx, Drag, El, FileDialogOptions, Icon, Phase, ScrollSpec, SurfaceFit, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Placement, ScrollBar, TextInput, glyphs, popover};

use crate::app::desk::{Gallery, Measure, Panel, Template};
use crate::app::sticker::{QrKind, sentence};
use crate::app::{App, LINE_DOTS, Link, Mode};
use crate::jobs::clamp_copies;
use crate::render::attach::{QrSize, WifiSecurity};
use crate::render::shape::{Form, Line, Shape, Size};
use crate::render::pictures::Kind;
use crate::render::inline::Wide;
use crate::render::rich::Valign;
use crate::render::{self, Align, CodeKind, Family, FontChoice, Theme};
use crate::style::{self, coral, dim, ink, on_accent, panel, paper, paper_ink};
use crate::version;
use crate::voice;

use super::*;

/// Under this the settings go from a column on the right to bars over and under the sheet.
const WIDE: f32 = 1040.0;
const TALL: f32 = 700.0;
/// The column of settings.
const SIDE_W: f32 = 320.0;
const CONTROL_H: f32 = 36.0;
const GAP: f32 = 10.0;
/// The front of the printer's case under the slit: what the paper stands on.
const FRONT: f32 = MACHINE_H - SLIT_FRONT;
/// The smallest the printer and its paper are drawn; past that the paper scrolls.
const LEAST: f32 = 0.56;
/// Room kept beside the paper for the "+" and the "−", and for the measures.
const BESIDE: f32 = 112.0;
/// The boxes with the measures of the part being typed.
const TAG_W: f32 = 100.0;
const TAG_H: f32 = 28.0;
const PLUS: f32 = 30.0;

const HEAD: TextStyle = TextStyle::new(11.0, 600.0);
const STRONG: TextStyle = TextStyle::new(13.0, 600.0);
const TITLE: TextStyle = TextStyle::new(20.0, 700.0);

static SMILE: Icon = Icon { name: "desk-smile", view: 16.0, body: r#"<circle cx="8" cy="8" r="6.2" stroke="currentColor" stroke-width="1.3"/><path d="M5.3 9.6C6.6 11.4 9.4 11.4 10.7 9.6" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/><circle cx="6" cy="6.4" r="0.9" fill="currentColor"/><circle cx="10" cy="6.4" r="0.9" fill="currentColor"/>"# };
static QR: Icon = Icon { name: "desk-qr", view: 16.0, body: r#"<path d="M2.2 2.2H6.4V6.4H2.2ZM9.6 2.2H13.8V6.4H9.6ZM2.2 9.6H6.4V13.8H2.2Z" stroke="currentColor" stroke-width="1.3"/><path d="M9.2 9.2H11V11H9.2ZM12.4 9.2H14.2V11H12.4ZM10.8 10.8H12.6V12.6H10.8ZM9.2 12.4H11V14.2H9.2ZM12.4 12.4H14.2V14.2H12.4Z" fill="currentColor"/>"# };
static BARS: Icon = Icon { name: "desk-bars", view: 16.0, body: r#"<path d="M2 3H3.4V13H2ZM4.4 3H5V13H4.4ZM6.2 3H8V13H6.2ZM9 3H9.6V13H9ZM10.8 3H12V13H10.8ZM13 3H14V13H13Z" fill="currentColor"/>"# };
static PICTURE: Icon = Icon { name: "desk-picture", view: 16.0, body: r#"<path d="M2 3.2H14V12.8H2Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/><circle cx="5.4" cy="6.4" r="1.1" fill="currentColor"/><path d="M3 12L7 8.6L9.2 10.4L11.4 7.8L14 10.6" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/>"# };
static HEART: Icon = Icon { name: "desk-heart", view: 16.0, body: r#"<path d="M8 13.4C3.4 10.2 2 8 2 5.8C2 4 3.4 2.8 5 2.8C6.3 2.8 7.4 3.5 8 4.7C8.6 3.5 9.7 2.8 11 2.8C12.6 2.8 14 4 14 5.8C14 8 12.6 10.2 8 13.4Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/>"# };
static DASHES: Icon = Icon { name: "desk-dashes", view: 16.0, body: r#"<path d="M2 8H4.8M6.6 8H9.4M11.2 8H14" stroke="currentColor" stroke-width="1.5"/>"# };
static GRID: Icon = Icon { name: "desk-grid", view: 16.0, body: r#"<path d="M2.4 2.4H7V8.4H2.4ZM9 2.4H13.6V5.6H9ZM9 7.6H13.6V13.6H9ZM2.4 10.4H7V13.6H2.4Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>"# };
static TURN: Icon = Icon { name: "desk-turn", view: 16.0, body: r#"<path d="M3.4 5.2A5.4 5.4 0 1 1 2.8 9.6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/><path d="M3 2.2V5.6H6.4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"# };
static LEFT: Icon = Icon { name: "desk-left", view: 16.0, body: r#"<path d="M3 4H13M3 8H9M3 12H11" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"# };
static CENTER: Icon = Icon { name: "desk-center", view: 16.0, body: r#"<path d="M3 4H13M5 8H11M4 12H12" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"# };
static RIGHT: Icon = Icon { name: "desk-right", view: 16.0, body: r#"<path d="M3 4H13M7 8H13M5 12H13" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"# };
static TOP: Icon = Icon { name: "desk-top", view: 16.0, body: r#"<path d="M2.6 2.8H13.4M5 6H11M5 9H11" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"# };
static MIDDLE: Icon = Icon { name: "desk-middle", view: 16.0, body: r#"<path d="M2.6 2.8H13.4M5 6.5H11M5 9.5H11M2.6 13.2H13.4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"# };
static BOTTOM: Icon = Icon { name: "desk-bottom", view: 16.0, body: r#"<path d="M5 7H11M5 10H11M2.6 13.2H13.4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"# };
static ACROSS: Icon = Icon { name: "desk-across", view: 16.0, body: r#"<path d="M1.8 8H14.2M4.6 5L1.8 8L4.6 11M11.4 5L14.2 8L11.4 11" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"# };
static DOWN: Icon = Icon { name: "desk-down", view: 16.0, body: r#"<path d="M8 1.8V14.2M5 4.6L8 1.8L11 4.6M5 11.4L8 14.2L11 11.4" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"# };
static PADLOCK: Icon = Icon { name: "desk-padlock", view: 16.0, body: r#"<path d="M3.4 7.2H12.6V13.6H3.4Z" fill="currentColor"/><path d="M5.2 7.2V5.2A2.8 2.8 0 0 1 10.8 5.2V7.2" stroke="currentColor" stroke-width="1.5"/>"# };
static MINUS_SIGN: Icon = Icon { name: "desk-minus", view: 16.0, body: r#"<path d="M3.5 8H12.5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>"# };
static PLUS_SIGN: Icon = Icon { name: "desk-plus", view: 16.0, body: r#"<path d="M8 3.5V12.5M3.5 8H12.5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>"# };

/// How the paper stands on the screen, with the printer it comes out of.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    /// Up out of the printer, as it is printed.
    Up,
    /// Out to the right, for a label written along the paper.
    Right,
    /// Out to the left, for the few ready-made tickets that are drawn lying down.
    Left,
}

// ---- small parts -------------------------------------------------------------------------------------

fn well() -> Color {
    Color::BLACK.alpha(0.32)
}

fn edge() -> Color {
    Color::WHITE.alpha(0.14)
}

/// A control: dark on its card, yellow while what it says is on.
fn control(key: &str, name: &str, on: bool, press: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    control_in(row().gap(8.0), key, name, on, press)
}

fn control_in(base: El, key: &str, name: &str, on: bool, press: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    base.key(key.to_string())
        .role("button")
        .label(name.to_string())
        .focusable(true)
        .preserve_focus_on_press(true)
        .h(CONTROL_H)
        .center()
        .radius(10.0)
        .fill(if on { coral() } else { well() })
        .border(1.0, if on { coral() } else { edge() })
        .hover(Color::WHITE.alpha(0.08))
        .on_press_tx(move |s: &mut App, tx: &mut Tx| press(s, tx))
}

fn inked(on: bool) -> Color {
    if on { on_accent() } else { ink() }
}

fn words(what: impl Into<String>, on: bool) -> El {
    text(what.into()).font(STRONG).color(inked(on))
}

fn small(what: impl Into<String>) -> El {
    text(what.into()).font(type_::LABEL).color(dim()).wrap()
}

fn head(what: &str) -> El {
    text(what.to_uppercase()).font(HEAD).color(dim())
}

/// A group of settings, with what it is about over it.
fn group(title: &str) -> El {
    let c = col().w_full().padding(14.0).gap(GAP).radius(12.0).fill(panel()).border(1.0, Color::WHITE.alpha(0.08));
    if title.is_empty() { c } else { c.child(head(title)) }
}

/// Choices side by side, one of them on.
fn choices(key: &str, items: Vec<(El, &str)>, on: usize, pick: fn(&mut App, usize)) -> El {
    let mut out = row().key(key.to_string()).role("radiogroup").h(CONTROL_H).radius(10.0).fill(well()).border(1.0, edge()).clip_rounded(10.0);
    for (i, (face, name)) in items.into_iter().enumerate() {
        out = out.child(
            row()
                .key(format!("{key}-{i}"))
                .role("radio")
                .label(name.to_string())
                .focusable(true)
                .focus_selected(i == on)
                .preserve_focus_on_press(true)
                .grow(1.0)
                .h_full()
                .px(11.0)
                .center()
                .fill(if i == on { coral() } else { Color::TRANSPARENT })
                .hover(Color::WHITE.alpha(0.08))
                .on_press(move |s: &mut App| pick(s, i))
                .child(face),
        );
    }
    out
}

fn worded(key: &str, names: &[&'static str], on: usize, pick: fn(&mut App, usize)) -> El {
    choices(key, names.iter().enumerate().map(|(i, n)| (words(*n, i == on), *n)).collect(), on, pick)
}

/// A square control with a sign in it.
fn square(key: &str, name: &str, sign: El, on: bool, press: fn(&mut App)) -> El {
    control(key, name, on, move |s, _| press(s)).w(CONTROL_H).child(sign).help(name.to_string())
}

fn stepper(key: &str, value: String, less: (&str, fn(&mut App)), more: (&str, fn(&mut App)), w: f32) -> El {
    row()
        .gap(4.0)
        .center_y()
        .child(square(&format!("{key}-less"), less.0, words("−", false), false, less.1))
        .child(text(value).key(format!("{key}-value")).font(STRONG).color(ink()).w(w).align(rune::Align::Center))
        .child(square(&format!("{key}-more"), more.0, words("+", false), false, more.1))
}

// ---- what is added, and how a line looks ------------------------------------------------------------------

fn choose_picture(_: &mut App, tx: &mut Tx) {
    let dialog = FileDialogOptions { title: "Choose a picture".into(), ..Default::default() }.filter("Pictures", &["png", "jpg", "jpeg", "bmp", "gif", "webp"]);
    tx.open_file(dialog, |s: &mut App, result, _| match result {
        Ok(Some(path)) => s.put_picture(&path),
        Ok(None) => s.focus_line(),
        Err(e) => {
            let why = e.to_string();
            if !is_busy_dialog(&why) {
                s.error = Some(why);
            }
        }
    });
}

/// The six things that go into a line: a sign over a word in the column, beside it in the bar.
fn add_buttons(s: &App, wide: bool) -> Vec<El> {
    let one = |key: &str, name: &'static str, short: &'static str, sign: &'static Icon, on: bool, press: fn(&mut App, &mut Tx)| {
        let b = control_in(if wide { col().gap(4.0) } else { row().gap(8.0) }, key, name, on, press).child(icon(sign, 17.0).color(inked(on)).a11y_hidden());
        if wide {
            b.h(54.0).w(90.0).child(words(name, on))
        } else {
            b.px(11.0).child(words(short, on))
        }
    };
    vec![
        one("add-icon", "Icon", "Icon", &SMILE, s.desk.open == Panel::Icons, |s, _| s.toggle_panel(Panel::Icons)),
        one("add-qr", "QR code", "QR", &QR, s.desk.open == Panel::Qr, |s, _| s.toggle_panel(Panel::Qr)),
        one("add-barcode", "Barcode", "Barcode", &BARS, s.desk.open == Panel::Barcode, |s, _| s.toggle_panel(Panel::Barcode)),
        one("add-picture", "Picture", "Picture", &PICTURE, s.desk.open == Panel::Picture, |s, tx| {
            if s.photo().is_some() { s.toggle_panel(Panel::Picture) } else { choose_picture(s, tx) }
        }),
        one("add-shape", "Shape", "Shape", &HEART, s.desk.open == Panel::Shapes, |s, _| s.toggle_panel(Panel::Shapes)),
        one("add-divider", "Divider", "Divider", &DASHES, false, |s, _| s.put_divider()),
    ]
}

fn size_control(s: &App, w: f32) -> El {
    stepper("size", s.size_label(), ("Smaller", |s| s.step_size(false)), ("Bigger", |s| s.step_size(true)), w)
}

fn bold_control(s: &App) -> El {
    let bold = s.pen().bold;
    square("bold", "Bold", text("B".to_string()).font(TextStyle::new(14.0, 800.0)).color(inked(bold)), bold, |s| {
        let bold = !s.pen().bold;
        s.restyle(|p| p.bold = bold);
    })
}

const ALIGNS: [Align; 3] = [Align::Left, Align::Center, Align::Right];

fn align_control(s: &App) -> El {
    let on = ALIGNS.iter().position(|a| *a == s.pen().align).unwrap_or(0);
    let signs = [(&LEFT, "Left"), (&CENTER, "Center"), (&RIGHT, "Right")];
    let faces = signs.iter().enumerate().map(|(i, (sign, name))| (icon(sign, 16.0).color(inked(i == on)), *name)).collect();
    choices("align", faces, on, |s, i| s.restyle(|p| p.align = ALIGNS[i]))
}

static VALIGNS: [(&Icon, &str); 3] = [(&TOP, "Top"), (&MIDDLE, "Middle"), (&BOTTOM, "Bottom")];

/// The same in one button for the narrow bar: each press goes to the next place.
fn valign_button(s: &App) -> El {
    let (sign, name) = VALIGNS[s.pen().valign as usize];
    square("valign", &format!("Up or down in the line: {name}"), icon(sign, 16.0).color(ink()).a11y_hidden(), false, |s| {
        let next = Valign::ALL[(s.pen().valign as usize + 1) % 3];
        s.restyle(|p| p.valign = next);
    })
}

/// What an empty label says.
const HINT: &str = "Write here";

/// The size of the hint in a line `tall` with `room` beside the caret, or none where nobody could read it.
fn hint_size(tall: f32, room: f32) -> Option<f32> {
    /// How wide the hint is for each point of its size, with a little over.
    const WIDE: f32 = 5.0;
    let size = (tall * 0.72).clamp(11.0, 40.0).min(room / WIDE);
    (size >= 8.0).then_some(size)
}

fn valign_control(s: &App) -> El {
    let on = s.pen().valign as usize;
    let faces = VALIGNS.iter().enumerate().map(|(i, (sign, name))| (icon(sign, 16.0).color(inked(i == on)), *name)).collect();
    choices("valign", faces, on, |s, i| s.restyle(|p| p.valign = Valign::ALL[i]))
}

fn ink_choice(s: &App, names: &[&'static str; 2]) -> El {
    worded("ink", names, usize::from(s.white_ink()), |s, i| s.set_ink(i == 1))
}

fn font_control(s: &App) -> El {
    let family = s.pen().font.family();
    control("font", "Font", false, move |s, tx| {
        s.toggle_panel(Panel::Fonts);
        tx.scroll_into_view(format!("font-{family}"));
    })
        .px(12.0)
        .child(words(family, false).truncate().grow(1.0).min_w(0.0))
        .child(icon(&glyphs::CHEVRON_DOWN, 16.0).color(ink()).a11y_hidden())
}

fn density_control(s: &App) -> El {
    worded("density", &["Light", "Medium", "Dark"], s.density.min(2), |s, i| {
        s.density = i;
        s.touch();
    })
}

fn copies_control(s: &App) -> El {
    row().w_full().center_y().child(words("Copies", false).grow(1.0)).child(stepper(
        "copies",
        s.copies.to_string(),
        ("One copy less", |s| {
            s.copies = clamp_copies(s.copies.saturating_sub(1));
            s.touch();
        }),
        ("One copy more", |s| {
            s.copies = clamp_copies(s.copies + 1);
            s.touch();
        }),
        32.0,
    ))
}

/// What the card of the line is called: the line, and its part when it is divided.
fn line_title(s: &App) -> String {
    if s.picked_count() > 1 {
        return s.picked_label();
    }
    let row = s.row_of(s.line_at);
    let number = s.lines.iter().take(row.start + 1).filter(|l| !l.beside).count().max(1);
    if row.len() > 1 { format!("line {number}, part {} of {}", s.line_at - row.start + 1, row.len()) } else { format!("line {number}") }
}

fn line_group(s: &App) -> El {
    let sign = |key: &str, name: &str, sign: &'static Icon, press: fn(&mut App)| {
        control(key, name, false, move |s, _| press(s)).size(24.0, 24.0).radius(6.0).child(icon(sign, 14.0).color(dim())).help(name.to_string())
    };
    let c = group("")
        .child(
            row()
                .w_full()
                .gap(4.0)
                .center_y()
                .child(head(&line_title(s)).key("line-title").grow(1.0))
                .child(sign("line-up", "Move this line up (Alt+Up)", &glyphs::CHEVRON_UP, |s| s.move_row(true)))
                .child(sign("line-down", "Move this line down (Alt+Down)", &glyphs::CHEVRON_DOWN, |s| s.move_row(false)))
                .child(sign("line-remove", "Take it out", &glyphs::CLOSE, |s| s.remove_picked())),
        );
    let places = row().w_full().gap(8.0).child(align_control(s).grow(1.0)).child(valign_control(s).grow(1.0));
    // A picture has no letters to change.
    if photo_alone(s) {
        return c.child(places);
    }
    c.child(row().w_full().center_y().child(size_control(s, 110.0)).child(row().grow(1.0)).child(bold_control(s)))
        .child(places)
        .child(ink_choice(s, &["Black ink", "White ink"]))
        .child(font_control(s))
}

/// What is being changed is one picture, and nothing written.
fn photo_alone(s: &App) -> bool {
    s.picked_count() <= 1 && s.photo().is_some()
}

/// The picture of the part, small, with its name and `more` beside it.
fn picture_row(s: &App, (w, h): (f32, f32), more: El) -> El {
    let path = s.photo().map(|p| p.0).unwrap_or_default();
    let mut face = el().size(w, h).a11y_hidden();
    if let Some(Some(image)) = s.desk.thumbs.get(&path) {
        face = face.pixels_fit(image.pixels(), SurfaceFit::Fit);
    }
    let file = std::path::Path::new(&path);
    // A pasted one is kept under a number.
    let pasted = file.parent().and_then(|p| p.file_name()).is_some_and(|d| d == "pasted");
    let name = if pasted { "Pasted picture".into() } else { file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() };
    let said = col().grow(1.0).shrink().min_w(0.0).gap(6.0).child(text(name).font(STRONG).color(ink()).truncate()).child(more);
    row().w_full().gap(GAP).center_y().child(face).child(said)
}

fn picture_size(s: &App) -> String {
    let tenth = |dots: usize| (dots as f32 / crate::render::DOTS_PER_MM as f32 * 10.0).round() / 10.0;
    let [_, _, w, h] = s.photo_box().unwrap_or_default();
    format!("{} x {} mm", tenth(w), tenth(h))
}

/// The picture of the part in short. Its settings are in the panel that "Edit" opens.
fn picture_group(s: &App) -> El {
    group("Picture").key("picture").child(picture_row(s, (82.0, 55.0), small(picture_size(s)))).child(
        row()
            .w_full()
            .gap(8.0)
            .child(control("edit-picture", "Edit the picture", false, |s, _| s.toggle_panel(Panel::Picture)).grow(1.0).child(words("Edit", false)))
            .child(control("remove-picture", "Remove the picture", false, |s, _| s.remove_photo()).grow(1.0).child(words("Remove", false))),
    )
}

fn picture_panel(s: &App) -> El {
    let on = match s.photo() {
        Some((_, Wide::Auto)) => 0,
        Some((_, Wide::Largest)) => 1,
        _ => usize::MAX,
    };
    let change = control("change-picture", "Change picture", false, choose_picture).w_full().child(words("Change picture", false));
    let size = stepper("picture-size", picture_size(s), ("Smaller", |s| s.step_photo(false)), ("Bigger", |s| s.step_photo(true)), 126.0);
    col()
        .w_full()
        .gap(GAP)
        .child(head("Picture"))
        .child(picture_row(s, (102.0, 68.0), change))
        .child(row().w_full().center_y().child(words("Size", false).grow(1.0)).child(size))
        .child(worded("picture-fit", &["Automatic", "Largest"], on, |s, i| s.fit_photo(i == 1)))
}

fn shapes_grid(s: &App) -> El {
    let on = s.deco().map(|d| d.shape.nearest());
    let mut grid = row().key("shapes").w_full().flex_wrap().gap(8.0);
    for (i, shape) in Shape::all().enumerate() {
        let mut face = el().size(66.0, 34.0).a11y_hidden();
        if let Some(image) = s.desk.shapes.get(i) {
            face = face.pixels_fit(image.pixels(), SurfaceFit::Fit);
        }
        grid = grid.child(
            control(&format!("shape-{}", shape.id()), shape.label(), false, move |s, _| s.decorate(shape))
                .size(90.0, 46.0)
                .fill(paper())
                .border(if on == Some(shape) { 3.0 } else { 1.0 }, if on == Some(shape) { coral() } else { Color::BLACK.alpha(0.2) })
                .child(face)
                .help(shape.label().to_string()),
        );
    }
    grid
}

/// The decoration of the line in short. Its settings are in the panel that "Edit" opens.
fn deco_group(s: &App) -> El {
    let c = group("Decoration").key("decoration");
    let open = |key: &str, name: &'static str| control(key, name, false, |s: &mut App, _| s.toggle_panel(Panel::Shapes)).child(words(name, false));
    let Some(d) = s.deco() else {
        return c.child(open("edit-shape", "Choose a shape").w_full());
    };
    let mut face = el().size(66.0, 34.0).a11y_hidden();
    if let Some(image) = Shape::all().position(|o| o == d.shape.nearest()).and_then(|i| s.desk.shapes.get(i)) {
        face = face.pixels_fit(image.pixels(), SurfaceFit::Fit);
    }
    let look = match d.line {
        _ if d.shape.is_frame() => "",
        _ if d.filled => ", black",
        Line::Solid => "",
        Line::Dashed => ", dashed",
        Line::DashDot => ", dash-dot",
        Line::None => ", no line",
    };
    let tenth = |dots: usize| (dots as f32 / crate::render::DOTS_PER_MM as f32 * 10.0).round() / 10.0;
    let [_, _, w, h] = s.deco_box().unwrap_or_default();
    let named = col()
        .grow(1.0)
        .shrink()
        .gap(2.0)
        .child(text(format!("{}{look}", d.shape.nearest().label())).font(STRONG).color(ink()).wrap())
        .child(small(format!("{} x {} mm", tenth(w), tenth(h))));
    let summary = row().w_full().gap(GAP).center_y().child(row().size(82.0, 46.0).center().radius(10.0).fill(paper()).child(face)).child(named);
    c.child(summary).child(
        row()
            .w_full()
            .gap(8.0)
            .child(open("edit-shape", "Edit").grow(1.0))
            .child(control("undecorate", "Remove decoration", false, |s, _| s.undecorate()).grow(1.0).child(words("Remove", false))),
    )
}

/// The shapes in a box of their own, and under them the settings of the one that is on.
fn shapes_panel(s: &App) -> El {
    let c = col().w_full().gap(GAP);
    let Some(look) = deco_style(s) else {
        return c.child(small("It goes round the line you are on. Shift and a click on the paper pick more lines first.")).child(shapes_grid(s));
    };
    let shapes = col().key("shapes-box").w_full().h(126.0).scroll(ScrollSpec { stick_bottom: false }).child(shapes_grid(s)).scroll_bar(kit());
    c.child(shapes).child(look)
}

/// The menu of the part under the right button.
fn cell_menu(s: &App) -> Vec<El> {
    let Some((_, (x, y))) = s.desk.menu else { return Vec::new() };
    let item = |key: &str, name: &'static str, press: fn(&mut App)| {
        row()
            .key(key.to_string())
            .role("menuitem")
            .label(name.to_string())
            .focusable(true)
            .w_full()
            .h(CONTROL_H)
            .px(12.0)
            .center_y()
            .radius(8.0)
            .hover(Color::WHITE.alpha(0.12))
            .on_press(move |s: &mut App| press(s))
            .child(words(name, false))
    };
    let mut paste = item("cell-paste", "Paste cell", App::paste_cell);
    if s.desk.copied.is_none() {
        paste = paste.focusable(false).disabled(true).dim(0.4);
    }
    let rows = col().key("cell-menu").role("menu").w(170.0).padding(6.0).fill(panel()).child(item("cell-cut", "Cut cell", App::cut_cell)).child(item("cell-copy", "Copy cell", App::copy_cell)).child(paste);
    let surface = popover::raised(kit(), rows, 12.0).fill(panel()).modal(true, |s: &mut App| s.close_menu());
    vec![el().key("cell-point").absolute(x, y).size(0.0, 0.0), popover::anchored(kit(), surface, "cell-point", Placement::BottomStart, 0.0)]
}

/// The settings of the shape round the line: what it is made of, its line, and its size.
fn deco_style(s: &App) -> Option<El> {
    let d = s.deco()?;
    let set = |name: &'static str, with: El| row().w_full().center_y().child(words(name, false).grow(1.0)).child(with);
    let mm = |dots: f32| format!("{} mm", dots / crate::render::DOTS_PER_MM as f32);
    let mut c = col().w_full().gap(GAP);
    if let Shape::Made(f) = d.shape {
        let radius = if f.radius == Form::ROUND { "Round".into() } else { format!("{} mm", f32::from(f.radius) / 2.0) };
        c = c
            .child(set("Sides", stepper("sides", f.sides.to_string(), ("Fewer sides", |s| s.sides_deco(false)), ("More sides", |s| s.sides_deco(true)), 74.0)))
            .child(set("Corner radius", stepper("radius", radius, ("Sharper corners", |s| s.round_deco(false)), ("Rounder corners", |s| s.round_deco(true)), 74.0)))
            .child(set("Depth", stepper("depth", format!("{}%", f.depth), ("Less of a star", |s| s.deepen_deco(false)), ("More of a star", |s| s.deepen_deco(true)), 74.0)));
    }
    // A finished frame has no line of its own, and a black shape is black to the edge.
    if !d.shape.is_frame() && !d.filled {
        c = c.child(worded("deco-line", &Line::ALL.map(Line::label), d.line as usize, |s, i| s.line_deco(Line::ALL[i])));
        if d.line != Line::None {
            c = c.child(set("Thickness", stepper("thick", mm(f32::from(d.thick)), ("Thinner line", |s| s.thicken_deco(false)), ("Thicker line", |s| s.thicken_deco(true)), 74.0)));
        }
        if matches!(d.line, Line::Dashed | Line::DashDot) {
            c = c.child(set("Dash scale", stepper("scale", format!("{}%", d.scale), ("Shorter dashes", |s| s.scale_deco(false)), ("Longer dashes", |s| s.scale_deco(true)), 74.0)));
        }
    }
    let [_, _, w, h] = s.deco_box().unwrap_or_default();
    let tenth = |dots: usize| (dots as f32 / crate::render::DOTS_PER_MM as f32 * 10.0).round() / 10.0;
    if d.shape.is_box() {
        c = c
            .child(set("Width", stepper("deco-w", format!("{} mm", tenth(w)), ("Narrower", |s| s.step_deco(-1, 0)), ("Wider", |s| s.step_deco(1, 0)), 74.0)))
            .child(set("Height", stepper("deco-h", format!("{} mm", tenth(h)), ("Lower", |s| s.step_deco(0, -1)), ("Taller", |s| s.step_deco(0, 1)), 74.0)));
    } else {
        c = c.child(set("Size", stepper("deco-size", format!("{} x {} mm", tenth(w), tenth(h)), ("Smaller", |s| s.step_deco(-1, -1)), ("Bigger", |s| s.step_deco(1, 1)), 126.0)));
    }
    let on = match d.size {
        Size::Auto => 0,
        Size::Largest => 1,
        Size::Fixed(..) => usize::MAX,
    };
    Some(c.child(worded("deco-fit", &["Automatic", "Largest"], on, |s, i| s.fit_deco(i == 1))))
}

fn length_control(s: &App) -> El {
    let fixed = s.desk.length_mm.is_some();
    let c = col().w_full().gap(GAP).child(worded("length", &["Automatic", "Fixed"], usize::from(fixed), |s, i| s.fix_length(i == 1)));
    if !fixed {
        return c.child(small("As long as the text."));
    }
    c.child(
        row()
            .gap(8.0)
            .center_y()
            .child(
                TextInput::new(&s.desk.length_text)
                    .label("Length in centimetres")
                    .width(None)
                    .on_key(print_key)
                    .on_edit(|s: &mut App| &mut s.desk.length_text)
                    .on_change(|s: &mut App, _: &mut Tx| s.length_typed())
                    .build(kit())
                    .key("length-box")
                    .w(80.0),
            )
            .child(small("cm. The text shrinks to fit.")),
    )
}

// ---- panels ------------------------------------------------------------------------------------------------

/// The box a panel is looked through with.
fn search_box(key: &str, label: &str, hint: &str, edit: &rune::TextEdit, of: fn(&mut App) -> &mut rune::TextEdit) -> El {
    TextInput::new(edit)
        .label(label.to_string())
        .placeholder(hint.to_string())
        .width(None)
        .on_key(search_key)
        .on_edit(of)
        .on_change(|s: &mut App, _: &mut Tx| s.panel_changed())
        .build(kit())
        .key(key.to_string())
}

/// The panels where several things are chosen one after the other, until "OK".
fn stays(panel: Panel) -> bool {
    matches!(panel, Panel::Icons | Panel::Shapes | Panel::Picture)
}

/// Escape in the search of the icons takes back the ones put in; elsewhere it only closes the panel.
fn search_key(s: &mut App, e: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if matches!(e.key, rune::Key::Escape) && s.desk.open == Panel::Icons {
        s.cancel_panel();
        return true;
    }
    print_key(s, e, tx)
}

/// What stays at the bottom of those panels.
fn accept_bar(s: &App) -> El {
    let button = |key: &str, name: &'static str, on: bool, press: fn(&mut App)| control(key, name, on, move |s, _| press(s)).w(84.0).child(words(name, on));
    let remove = match s.desk.open {
        Panel::Shapes if s.deco().is_some() => Some(button("undecorate-here", "Remove", false, App::undecorate)),
        Panel::Picture => Some(button("remove-picture-here", "Remove", false, App::remove_photo)),
        _ => None,
    };
    row().w_full().gap(8.0).children(remove).child(el().grow(1.0)).child(button("panel-cancel", "Cancel", false, App::cancel_panel)).child(button("panel-ok", "OK", true, App::close_panel))
}

/// What stays at the top of the icons while they scroll: the search and the pages.
fn icons_head(s: &App) -> El {
    let searching = !s.desk.icon_search.display().0.trim().is_empty();
    let mut pages = row().w_full().gap(6.0).flex_wrap();
    for kind in Kind::ALL {
        let on = !searching && kind == s.desk.kind;
        let page = control(&format!("icons-{}", kind.label()), kind.label(), on, move |s, _| {
            s.desk.kind = kind;
            s.desk.icon_search.replace_text("");
            s.panel_changed();
        });
        pages = pages.child(page.h(28.0).px(9.0).radius(8.0).child(text(kind.label().to_string()).font(type_::LABEL).color(inked(on))));
    }
    col().w_full().gap(GAP).child(search_box("icon-search", "Search the icons", "Search, in English or Portuguese", &s.desk.icon_search, |s| &mut s.desk.icon_search)).child(pages)
}

fn icons_panel(s: &App) -> El {
    /// The most a search shows: past this, another letter finds it sooner.
    const MOST: usize = 270;
    let list = s.icons_listed();
    if list.is_empty() {
        return small("No icon has those words.");
    }
    let mut tiles = row().w_full().gap(6.0).flex_wrap();
    for &(name, label) in list.iter().take(MOST) {
        let mut tile = control(&format!("icon-{name}"), label, false, move |s, _| s.drop_icon(name))
        .size(40.0, 40.0)
        .fill(paper())
        .help(label.to_string());
        if let Some(Some(image)) = s.desk.tiles.get(name) {
            tile = tile.child(el().size(30.0, 30.0).pixels_fit(image.pixels(), SurfaceFit::Fit));
        }
        tiles = tiles.child(tile);
    }
    tiles
}

/// Every typeface of the computer, one under the other, each name in its own letters.
fn fonts_panel(s: &App) -> El {
    let list = s.fonts_listed();
    if list.is_empty() {
        return small("No typeface of this computer has that name.");
    }
    let used = s.pen().font.family();
    let mut rows = col().key("fonts").w_full().gap(2.0);
    for face in list {
        let (family, on) = (face.family, face.family == used);
        let picture = s.desk.names.get(&(family, on));
        let shown = match picture {
            Some(Some((image, w, h))) => row().child(el().size(*w, *h).pixels_fit(image.pixels(), SurfaceFit::Fit).a11y_hidden()),
            // One of symbols has no letters to write its name with.
            Some(None) => row().gap(8.0).center_y().child(words(family, on)).child(text("symbols".to_string()).font(type_::LABEL).color(if on { on_accent() } else { dim() })),
            None => row().child(words(family, on)),
        };
        rows = rows.child(
            row()
                .key(format!("font-{family}"))
                .role("button")
                .label(family.to_string())
                .focusable(true)
                .focus_selected(on)
                .preserve_focus_on_press(true)
                .w_full()
                .h(38.0)
                .px(10.0)
                .center_y()
                .radius(8.0)
                .fill(if on { coral() } else { Color::TRANSPARENT })
                .hover(Color::WHITE.alpha(0.08))
                .on_press(move |s: &mut App| {
                    s.restyle(|p| p.font = FontChoice::by_id(family).unwrap_or(p.font));
                    s.panel_changed();
                })
                .child(shown),
        );
    }
    rows
}

fn refused(s: &App) -> Option<El> {
    let why = s.desk.refused.as_ref()?;
    Some(text(sentence(why)).key("refused").font(type_::LABEL).color(coral()).wrap())
}

fn add_label(s: &App) -> &'static str {
    if s.desk.replaces.is_some() { "Change it" } else { "Add to the line" }
}

fn qr_form(s: &App) -> El {
    let q = &s.qr;
    let kind = QrKind::ALL.iter().position(|k| *k == q.kind).unwrap_or(0);
    let mut out = col().w_full().gap(GAP).child(worded("qr-kind", &["Text", "Link", "Wi-Fi"], kind, |s, i| s.qr.kind = QrKind::ALL[i]));
    out = match q.kind {
        QrKind::Text => out.child(qr::qr_field("qr-data", "Text", "What the code says", |q| &mut q.data, &q.data, false)),
        QrKind::Link => out.child(qr::qr_field("qr-data", "Link", "example.com", |q| &mut q.data, &q.data, false)),
        QrKind::Wifi => {
            let on = WifiSecurity::ALL.iter().position(|w| *w == q.security).unwrap_or(0);
            let mut boxes = out.child(qr::qr_field("qr-ssid", "Network name", "The name of the Wi-Fi", |q| &mut q.ssid, &q.ssid, false));
            if q.security != WifiSecurity::Open {
                boxes = boxes.child(qr::qr_field("qr-password", "Password", "The Wi-Fi password", |q| &mut q.password, &q.password, false));
            }
            boxes
                .child(worded("qr-security", &["WPA", "WEP", "None"], on, |s, i| s.qr.security = WifiSecurity::ALL[i]))
                .child(small("Anyone who scans it can join. A saved label keeps the password as plain text on this computer."))
        }
    };
    let size = QrSize::ALL.iter().position(|z| *z == q.size).unwrap_or(1);
    out.child(worded("qr-size", &["Small", "Medium", "Large"], size, |s, i| s.qr.size = QrSize::ALL[i]))
        .children(refused(s))
        .child(control("qr-add", add_label(s), true, |s, _| s.put_qr()).w_full().child(words(add_label(s), true)))
}

const BARCODES: [CodeKind; 3] = [CodeKind::Code128, CodeKind::Code39, CodeKind::Ean13];

fn barcode_form(s: &App) -> El {
    let on = BARCODES.iter().position(|k| *k == s.desk.bars).unwrap_or(0);
    col()
        .w_full()
        .gap(GAP)
        .child(worded("bars-kind", &["Code 128", "Code 39", "EAN-13"], on, |s, i| s.desk.bars = BARCODES[i]))
        .child(
            TextInput::new(&s.desk.barcode)
                .label("What the barcode says")
                .placeholder(if s.desk.bars == CodeKind::Ean13 { "12 or 13 digits" } else { "Letters and digits" })
                .width(None)
                .on_key(print_key)
                .on_submit(|s: &mut App, _: &mut Tx| s.put_barcode())
                .on_edit(|s: &mut App| &mut s.desk.barcode)
                .build(kit())
                .key("bars-data"),
        )
        .children(refused(s))
        .child(control("bars-add", add_label(s), true, |s, _| s.put_barcode()).w_full().child(words(add_label(s), true)))
}

/// The panel that is open, beside the button that opened it.
fn open_panel(s: &App, wide: bool) -> Option<El> {
    let (anchor, w, body) = match s.desk.open {
        Panel::None => return None,
        Panel::Icons => ("add-icon", 440.0, icons_panel(s)),
        Panel::Qr => ("add-qr", 300.0, qr_form(s)),
        Panel::Barcode => ("add-barcode", 300.0, barcode_form(s)),
        // Several parts picked: the buttons that add to one line are not there.
        Panel::Shapes => (if wide && s.picked_count() > 1 { "edit-shape" } else { "add-shape" }, 314.0, shapes_panel(s)),
        Panel::Picture => ("add-picture", 326.0, picture_panel(s)),
        Panel::Fonts => ("font", 340.0, fonts_panel(s)),
        Panel::Print => ("print-options", 290.0, col().w_full().gap(GAP).child(density_control(s)).child(copies_control(s))),
        Panel::Ticket => ("ticket-options", 340.0, ticket_settings(s)),
        Panel::About => ("about", 380.0, about(s)),
    };
    let under = matches!(s.desk.open, Panel::Icons | Panel::Qr | Panel::Barcode | Panel::Shapes | Panel::Picture | Panel::About);
    let place = match (wide, under) {
        (true, _) | (false, true) => Placement::BottomStart,
        (false, false) => Placement::TopStart,
    };
    let body = col().w_full().shrink().min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(body);
    let top = match s.desk.open {
        Panel::Icons => Some(icons_head(s)),
        Panel::Fonts => Some(search_box("font-search", "Search the typefaces", "Search", &s.desk.font_search, |s| &mut s.desk.font_search)),
        _ => None,
    };
    let surface = popover::raised(kit(), col().key("panel").w(w).min_h(0.0).padding(14.0).gap(GAP).fill(panel()).children(top).child(body).children(stays(s.desk.open).then(|| accept_bar(s))), 12.0)
        .fill(panel())
        .on_key(|s: &mut App, e: &rune::KeyEvent, _: &mut Tx| {
            let back = matches!(e.key, rune::Key::Escape) && stays(s.desk.open);
            if back {
                s.cancel_panel();
            }
            back
        })
        .modal(true, |s: &mut App| s.close_panel());
    Some(popover::anchored(kit(), surface, anchor, place, 8.0))
}

/// Behind the name: which build this is, and how an assistant prints with it.
fn about(s: &App) -> El {
    col().w_full().gap(GAP).child(text(version::long()).font(type_::LABEL).color(dim()).wrap()).children(s.update.as_ref().map(update_banner)).child(mcp_section(s)).child(head("Drawings")).child(small(CREDITS))
}

/// The licences of the drawings ask for this. The whole list is in the files beside the app.
const CREDITS: &str = "Emoji: Noto Emoji by Google (SIL OFL 1.1), words by emojibase (MIT). Spices: Icons by Food Icon Pack (foodiconpack.com, CC BY 4.0); coffee beans by Boxicons (MIT). Basic icons: Bootstrap Icons (MIT). Shapes: Material Design by Google (Apache 2.0), Beer CSS, Phosphor and Material Design Icons, and works in the public domain from Openclipart and Wikimedia Commons.";

/// A ready-made ticket keeps the settings it always had.
fn ticket_settings(s: &App) -> El {
    let mut c = col().w_full().gap(GAP);
    if s.mode == Mode::Text {
        c = c.child(text_settings(s)).children(form_switches(s)).children(frame_picker(s)).child(pictogram_section(s));
        c = c.child(row().w_full().center_y().child(words("QR code", false).grow(1.0)).child(qr::qr_switch(s)));
        if s.qr.on {
            c = c.child(qr::qr_panel(s));
        }
        c.child(control("reset", "Clear what is written", false, |s, _| s.reset_writing()).w_full().child(words("Clear what is written", false)))
    } else if s.mode == Mode::Image {
        c.child(image_settings(s))
    } else if s.mode == Mode::Codes {
        c.child(code_settings(s))
    } else {
        c.child(terminal_settings(s))
    }
}

// ---- the sheet ---------------------------------------------------------------------------------------------

/// The keys typed on the paper that are not letters. The text box itself sees the rest.
fn sheet_key(s: &mut App, e: &rune::KeyEvent, tx: &mut Tx) -> bool {
    use rune::Key;
    let m = &e.mods;
    let plain = !(m.shift || m.alt || m.ctrl || m.cmd);
    let only_shift = m.shift && !(m.alt || m.ctrl || m.cmd);
    let only_alt = m.alt && !(m.shift || m.ctrl || m.cmd);
    let several = s.picked_count() > 1;
    if several && (e.is_command('c') || e.is_command('x')) {
        tx.copy(s.lines.iter().filter(|l| l.picked).map(|l| l.words()).collect::<Vec<_>>().join("\n"));
        if e.is_command('x') {
            s.remove_picked();
        }
        return true;
    }
    if e.is_command('a') && s.lines.get(s.line_at).is_some_and(|l| l.text.range() == (0, l.text.text.len())) {
        s.pick_all_lines();
        return true;
    }
    if e.is_command('z') && !m.shift && s.put_back() {
        tx.scroll_into_view("sheet-caret");
        return true;
    }
    if plain && matches!(e.key, Key::Backspace | Key::Delete) && photo_alone(s) {
        s.remove_photo();
        return true;
    }
    let done = match &e.key {
        Key::Enter if plain => {
            s.break_line();
            true
        }
        Key::Tab if plain => s.next_part(true, true),
        Key::Tab if only_shift => s.next_part(false, true),
        Key::Up if only_alt => {
            s.move_row(true);
            true
        }
        Key::Down if only_alt => {
            s.move_row(false);
            true
        }
        Key::Up if plain => {
            s.move_caret_line(false);
            true
        }
        Key::Down if plain => {
            s.move_caret_line(true);
            true
        }
        Key::Left if plain => s.leave_part(false),
        Key::Right if plain => s.leave_part(true),
        Key::Backspace | Key::Delete if several && plain => {
            s.remove_picked();
            true
        }
        Key::Backspace if plain => s.join_back(),
        Key::Escape if several => {
            s.pick_line(s.line_at);
            true
        }
        _ => return rich::line_key(s, e, tx),
    };
    if done {
        tx.scroll_into_view("sheet-caret");
    }
    done
}

fn measure_key(s: &mut App, e: &rune::KeyEvent, _: &mut Tx) -> bool {
    if matches!(e.key, rune::Key::Escape) {
        s.leave_measure();
        return true;
    }
    s.key_shortcut(e)
}

/// The width or the height of the part being typed. A press opens it to write another, which stays fixed
/// until its padlock is pressed.
fn measure_tag(s: &App, side: Measure, x: f32, y: f32) -> El {
    let (key, name, sign) = match side {
        Measure::Width => ("measure-width", "Width of this part", &ACROSS),
        Measure::Height => ("measure-height", "Height of this line", &DOWN),
    };
    let (x, y) = (x.max(0.0), y.max(0.0));
    if s.desk.measuring == Some(side) {
        return TextInput::new(&s.desk.measure_text)
            .label(format!("{name}, in millimetres"))
            .width(None)
            .height(TAG_H)
            .on_key(measure_key)
            .on_submit(|s: &mut App, _: &mut Tx| s.measure_typed())
            .on_edit(|s: &mut App| &mut s.desk.measure_text)
            .build(kit())
            .key(format!("{key}-box"))
            .absolute(x, y)
            .w(TAG_W);
    }
    let fixed = s.is_fixed(side);
    let label = s.measure_label(side);
    let face = row()
        .key(key.to_string())
        .role("button")
        .label(format!("{name}: {label}"))
        .help(if fixed { "Fixed. Press to change it" } else { "Press to fix it" })
        .focusable(true)
        .preserve_focus_on_press(true)
        .grow(1.0)
        .h_full()
        .gap(5.0)
        .center()
        .on_press(move |s: &mut App| s.start_measuring(side))
        .child(icon(sign, 13.0).color(if fixed { on_accent() } else { dim() }).a11y_hidden())
        .child(text(label).font(STRONG).color(inked(fixed)));
    let tag = row()
        .key(format!("{key}-tag"))
        .absolute(x, y)
        .size(TAG_W, TAG_H)
        .radius(8.0)
        .fill(if fixed { coral() } else { panel() })
        .border(1.0, if fixed { coral() } else { edge() })
        .child(face);
    if !fixed {
        return tag;
    }
    tag.child(
        row()
            .key(format!("{key}-lock"))
            .role("button")
            .label("Automatic again".to_string())
            .help("Automatic again")
            .focusable(true)
            .preserve_focus_on_press(true)
            .w(24.0)
            .h_full()
            .center()
            .on_press(move |s: &mut App| s.unfix(side))
            .child(icon(&PADLOCK, 13.0).color(on_accent()).a11y_hidden()),
    )
}

/// What is drawn over the paper while it is written on: the frames of the picked parts, the selection,
/// the caret, and the layer that takes the presses. `z` is the scale of the paper, whose corner is at
/// `x0`, `y0`.
fn writing(s: &App, x0: f32, y0: f32, z: f32) -> Vec<El> {
    let (ox, oy) = s.desk.at;
    let at = move |x: f32, y: f32| (x0 + (x + ox) * z, y0 + (y + oy) * z);
    let mut out = Vec::new();
    let spots = || s.lines.iter().zip(&s.desk.spots);
    let several = s.picked_count() > 1;

    // The box that has the keys is not seen: the letters are the ones that will be printed. Rune gives
    // no keys to a box with no opacity at all, so it keeps a trace of it.
    //
    // It is one box for every line, and it is there before a new line has been drawn: a box of its own
    // for each would lose the letters typed between Enter and the next drawing.
    if let Some(line) = s.lines.get(s.line_at) {
        let nowhere = (0..1, 0..1);
        let spot = s.desk.spots.get(s.line_at).or(s.desk.spots.last()).map_or(nowhere, |spot| (spot.0.clone(), spot.1.clone()));
        let (x, y) = at(spot.0.start as f32, spot.1.start as f32);
        let photo = line.photo().map(|_| (s.line_at, line.words()));
        let input = rune::text_input(&line.text, type_::BODY)
            .key("sheet-line")
            .label(format!("Line {}", s.line_at + 1))
            .color(Color::TRANSPARENT)
            .caret(Color::TRANSPARENT, Color::TRANSPARENT)
            .on_input_key(sheet_key)
            .on_submit(|s: &mut App, _: &mut Tx| s.break_line())
            .on_edit(|s: &mut App| s.line_edit_mut(s.line_at))
            .on_input_change(move |s: &mut App, tx: &mut Tx| {
                if let Some((at, words)) = &photo {
                    s.keep_photo(*at, words);
                }
                s.touch();
                tx.scroll_into_view("sheet-caret");
            });
        out.push(el().absolute(x, y).size((spot.0.len() as f32 * z).max(20.0), (spot.1.len() as f32 * z).max(16.0)).clip_rounded(0.0).opacity(0.002).child(input.w_full()));
    }

    for (i, (line, spot)) in spots().enumerate().filter(|(i, (l, _))| l.picked || *i == s.line_at) {
        let (x, y) = at(spot.0.start as f32, spot.1.start as f32);
        let (w, h) = (spot.0.len() as f32 * z, spot.1.len() as f32 * z);
        let frame = el().key(format!("picked-{i}")).absolute(x - 2.0, y - 1.0).size(w + 4.0, h + 2.0).radius(5.0).border(2.0, coral());
        out.push(if several && line.picked { frame.fill(coral().alpha(0.18)) } else { frame }.a11y_hidden().inert());
    }
    for (x, y, w, h) in s.selection_boxes() {
        let (x, y) = at(x, y);
        out.push(el().absolute(x, y).size(w * z, h * z).fill(coral().alpha(0.45)).a11y_hidden().inert());
    }
    if let (Some(stop), false) = (s.caret_stop(), several) {
        let dark = s.lines.get(s.line_at).is_some_and(|l| l.deco.map_or(l.pen.invert, |d| d.dark()));
        let (x, y) = at(stop.x, stop.y);
        out.push(el().key("sheet-caret").absolute(x - 1.0, y).size(2.0, (stop.h * z).max(8.0)).fill(if s.photo().is_some() { Color::TRANSPARENT } else if dark { paper() } else { paper_ink() }).a11y_hidden().inert());
        if s.lines.iter().all(|l| l.text.text.is_empty()) {
            // As the letters would, it gets smaller in a thin part, clear of a shape round it.
            let spot = s.desk.spots.get(s.line_at).map_or(0..0, |spot| spot.0.clone());
            let room = (spot.end as f32 - stop.x - (stop.x - spot.start as f32).max(0.0)) * z - 5.0;
            if let Some(size) = hint_size(stop.h * z, room) {
                let y = y + ((stop.h * z).min(40.0 / 0.72) - size / 0.72) / 2.0;
                out.push(text(HINT.to_string()).key("write-here").font(TextStyle::new(size, 400.0)).color(paper_ink().alpha(0.38)).absolute(x + 5.0, y).a11y_hidden().inert());
            }
        }
    }

    let (w, h) = (s.desk.size.0 * z, s.desk.size.1 * z);
    out.push(
        el().key("sheet")
            .label("The label: press to write on it".to_string())
            .absolute(x0, y0)
            .size(w, h)
            .cursor(Cursor::Text)
            .preserve_focus_on_press(true)
            .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| {
                let (x, y) = (d.x / z - ox, d.y / z - oy);
                match d.phase {
                    Phase::Down => {
                        let m = tx.mods();
                        s.press_paper(x, y, d.clicks, m.shift, m.cmd || m.ctrl);
                    }
                    Phase::Move if d.dx != 0.0 || d.dy != 0.0 => s.drag_paper(x, y),
                    Phase::Move => {}
                    Phase::Up => s.desk.pressed = None,
                }
            })
            .on_secondary_press_local(move |s: &mut App, p, _: &mut Tx| s.open_menu(p.x / z - ox, p.y / z - oy, (p.window_x, p.window_y))),
    );

    // The handles of the picture or the shape: the corners, and the sides of a rectangle, which stretches.
    if let Some([bx, by, bw, bh]) = s.grip_box() {
        const GRIP: f32 = 11.0;
        let photo = s.photo().is_some();
        let stretches = !photo && s.deco().is_some_and(|d| d.shape.is_box());
        let help = if photo { "Drag to change the size of the picture" } else { "Drag to change the size of the shape" };
        let sides = [(0, -1), (0, 1), (-1, 0), (1, 0)];
        let corners = [(-1, -1), (1, -1), (-1, 1), (1, 1)];
        for way in corners.into_iter().chain(sides.into_iter().filter(|_| stretches)) {
            let along = |from: usize, long: usize, way: i8| from as f32 + long as f32 * (f32::from(way) + 1.0) / 2.0;
            let (x, y) = at(along(bx, bw, way.0), along(by, bh, way.1));
            out.push(
                el().key(format!("pull-{}-{}", way.0, way.1))
                    .role("slider")
                    .label(help.to_string())
                    .help(help)
                    .absolute(x - GRIP / 2.0, y - GRIP / 2.0)
                    .size(GRIP, GRIP)
                    .radius(if way.0 == 0 || way.1 == 0 { GRIP / 2.0 } else { 2.5 })
                    .fill(coral())
                    .border(1.5, on_accent())
                    .cursor(Cursor::Move)
                    .preserve_focus_on_press(true)
                    .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| match d.phase {
                        Phase::Down => s.pull_grab(way),
                        Phase::Move if d.dx != 0.0 || d.dy != 0.0 => {
                            s.pull_deco(d.dx / z, d.dy / z);
                            tx.instant();
                        }
                        Phase::Move => {}
                        Phase::Up => s.desk.pulling = None,
                    }),
            );
        }
    }

    let row = s.row_of(s.line_at);
    // The borders between the parts of this line, to be dragged.
    for i in row.clone().skip(1).filter(|_| !several) {
        let Some(spot) = s.desk.spots.get(i) else { continue };
        let (x, y) = at(spot.0.start as f32, (spot.1.start + spot.1.end) as f32 / 2.0);
        let h = (spot.1.len() as f32 * z * 0.7).clamp(18.0, 48.0);
        out.push(
            el().key(format!("border-{i}"))
                .role("slider")
                .label("Drag to give a part more room".to_string())
                .help("Drag to give a part more room")
                .absolute(x - 5.0, y - h / 2.0)
                .size(10.0, h)
                .radius(5.0)
                .fill(coral())
                .border(1.5, on_accent())
                .cursor(Cursor::ResizeColumn)
                .preserve_focus_on_press(true)
                .on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| match d.phase {
                    Phase::Down => s.border_grab(i),
                    Phase::Move if d.dx != 0.0 => {
                        s.border_move(d.dx / z);
                        tx.instant();
                    }
                    Phase::Move => {}
                    Phase::Up => s.desk.border = None,
                }),
        );
    }
    // The measures of the part, on the other side of the paper.
    if let (Some(spot), false) = (s.desk.spots.get(s.line_at), several) {
        let (a, b) = if s.desk.lying {
            let (x, y) = (at(spot.0.start as f32, 0.0).0, y0 + h + 6.0);
            ((x, y), (x + TAG_W + 6.0, y))
        } else {
            let (x, y) = (x0 - TAG_W - 10.0, at(0.0, (spot.1.start + spot.1.end) as f32 / 2.0).1);
            ((x, y - TAG_H - 2.0), (x, y + 2.0))
        };
        out.push(measure_tag(s, Measure::Width, a.0, a.1));
        out.push(measure_tag(s, Measure::Height, b.0, b.1));
    }
    // "+" and "−" beside the line, off the paper so that they cover nothing.
    if let (Some(spot), false) = (s.desk.spots.get(row.end.saturating_sub(1)), several) {
        const APART: f32 = PLUS + 8.0;
        let (x, y) = if s.desk.lying {
            (at(spot.0.end as f32, 0.0).0 - PLUS - APART, y0 - PLUS - 6.0)
        } else {
            (x0 + w + 12.0, at(0.0, (spot.1.start + spot.1.end) as f32 / 2.0).1 - PLUS / 2.0)
        };
        let round = |key: &str, name: &str, x: f32, sign: &'static Icon, press: fn(&mut App)| {
            el().key(key.to_string())
                .role("button")
                .label(name.to_string())
                .help(name.to_string())
                .focusable(true)
                .preserve_focus_on_press(true)
                .absolute(x.max(0.0), y.max(0.0))
                .size(PLUS, PLUS)
                .radius(PLUS / 2.0)
                .center()
                .fill(coral())
                .border(2.0, on_accent())
                .on_press(press)
                .child(icon(sign, 16.0).color(on_accent()))
        };
        if row.len() < crate::app::desk::MAX_PARTS {
            out.push(round("divide", "Another part on this line", x, &PLUS_SIGN, |s| s.divide_line()));
        }
        if s.can_remove() {
            let name = if row.len() > 1 { "Take this part out (Ctrl+Z brings it back)" } else { "Take this line out (Ctrl+Z brings it back)" };
            out.push(round("remove-part", name, x + APART, &MINUS_SIGN, |s| s.remove_part()));
        }
    }
    out
}

/// How much smaller than life the printer and its paper are drawn to fit the room, and whether the
/// paper still has to scroll. `long` is the paper out of the slit.
fn fit(room: (f32, f32), side: Side, long: f32) -> (f32, bool) {
    let (across, along) = if side == Side::Up { (room.0 - 2.0 * BESIDE, room.1 - 6.0) } else { (room.1 - 2.0 * (PLUS + 8.0), room.0 - 6.0) };
    let z = (along / (FRONT + long)).min(across / (MACHINE_W - 60.0)).min(1.0);
    (z.max(LEAST), z < LEAST)
}

/// The printer with its paper.
fn stage(s: &App, room: (f32, f32)) -> El {
    let (w, h) = room;
    let turned_ticket = s.preview_turned();
    let side = match (s.on_desk() && s.desk.lying, turned_ticket) {
        (true, _) => Side::Right,
        (_, true) => Side::Left,
        _ => Side::Up,
    };
    let full = if s.on_desk() {
        if side == Side::Up { s.desk.size.1 } else { s.desk.size.0 }
    } else {
        s.ticket_height()
    };
    let (z, scrolls) = fit(room, side, full);
    let wide = render::PREVIEW_WIDTH as f32;
    let (case_w, case_h) = (MACHINE_W, MACHINE_H);
    let front = FRONT * z;

    // The case, turned about its middle when the paper goes to a side.
    let mut out = col().key("desk-group").absolute(0.0, 0.0).size(w, h).clip_rounded(0.0);
    let used = (front + full * z).min(w);
    let (cx, cy, angle) = match side {
        Side::Up => (w / 2.0, h - case_h * z / 2.0, 0.0),
        Side::Right => ((w - used) / 2.0 + case_h * z / 2.0, h / 2.0, FRAC_PI_2),
        Side::Left => ((w + used) / 2.0 - case_h * z / 2.0, h / 2.0, -FRAC_PI_2),
    };
    let coach = coach_layer(s, 1.0, -angle).map(|c| el().absolute(0.0, 0.0).size(case_w, case_h).child(c));
    let case = |inner: El| el().absolute(cx - case_w / 2.0, cy - case_h / 2.0).size(case_w, case_h).scale(z).rotate(angle).child(inner);
    out = out.child(case(printer_body(s, false, 0.0)));

    // The paper, up to the slit. A long one scrolls behind it.
    let printed = if s.printing.is_busy() && s.fx_on { (full * s.printing.progress().clamp(0.02, 1.0)).max(24.0).min(full) } else { full };
    let (area, x0, y0) = match side {
        Side::Up => {
            let open = h - front;
            let tall = (full * z).max(open);
            ((0.0, 0.0, w, open, w, tall), (w - wide * z) / 2.0, tall - printed * z)
        }
        Side::Right => {
            let from = cx - case_h * z / 2.0 + front;
            ((from, 0.0, w - from, h, (full * z).max(w - from), h), 0.0, cy - wide * z / 2.0)
        }
        Side::Left => {
            let to = cx + case_h * z / 2.0 - front;
            ((0.0, 0.0, to, h, (full * z).max(to), h), (full * z).max(to) - full * z, cy - wide * z / 2.0)
        }
    };
    let (ax, ay, aw, ah, iw, ih) = area;
    let mut sheet = el().size(iw, ih);
    if let Some(image) = &s.preview {
        let (pw, ph) = if side == Side::Right { (full, wide) } else { (wide, full) };
        let mut picture = el().key("paper").size(pw, ph).pixels(image.pixels());
        if !s.on_desk() && s.mode == Mode::Text && !s.printing.is_busy() {
            picture = picture.child(write_layer(s, full, side == Side::Left)).child(icon_layer(s, full, z));
        }
        sheet = sheet.child(match side {
            Side::Left => picture.absolute(x0 + full * z / 2.0 - pw / 2.0, y0 + wide * z / 2.0 - ph / 2.0).scale(z).rotate(-FRAC_PI_2),
            _ => picture.absolute(x0, y0).scale(z).origin(0.0, 0.0),
        });
    }
    if s.on_desk() && !s.printing.is_busy() {
        sheet = sheet.children(writing(s, x0, y0, z));
    }
    let window = el().key("paper-window").absolute(ax, ay).size(aw, ah);
    out = out.child(match (scrolls, side) {
        (false, _) => window.clip_rounded(0.0).child(sheet.absolute(0.0, 0.0)),
        (true, Side::Up) => window.scroll(ScrollSpec { stick_bottom: false }).child(sheet),
        (true, _) => window.scroll_x().child(sheet),
    });
    if let Some(coach) = coach {
        out = out.child(case(coach).inert());
    }
    out
}

// ---- the page ----------------------------------------------------------------------------------------------

fn long(s: &App) -> String {
    let cm = s.composed.as_ref().map(render::length_cm).ok().filter(|_| !s.shows_blank_sheet());
    let most = if s.near_longest() { format!(", max {} mm", crate::app::desk::LONGEST_MM) } else { String::new() };
    cm.map(|cm| format!("{cm:.1} cm long{most}")).unwrap_or_default()
}

fn header(s: &App) -> El {
    let mark = match &s.logo {
        Some(image) => el().size(36.0, 36.0).radius(9.0).pixels(image.pixels()),
        None => el().size(36.0, 36.0).radius(9.0).gradient(coral(), pink()),
    };
    row()
        .key("top-bar")
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            row()
                .key("about")
                .role("button")
                .label("About, and printing from an AI assistant".to_string())
                .help("About, and printing from an AI assistant")
                .focusable(true)
                .gap(12.0)
                .center_y()
                .radius(9.0)
                .on_press(|s: &mut App| s.toggle_panel(Panel::About))
                .child(mark)
                .child(text(crate::app::APP_NAME.to_string()).font(type_::TITLE).color(coral())),
        )
        .child(row().grow(1.0))
        .child(status_pill(s))
}

fn templates_button() -> El {
    control("templates", "Templates", false, |s, _| s.open_gallery()).px(12.0).child(icon(&GRID, 16.0).color(ink()).a11y_hidden()).child(words("Templates", false))
}

fn turn_button(s: &App, wide: bool) -> El {
    let on = s.desk.turned;
    let b = control("turn", "Rotate 90°", on, |s, _| s.turn_sheet()).child(icon(&TURN, 16.0).color(inked(on)).a11y_hidden()).help("Print along the paper, for long labels");
    if wide { b.px(12.0).child(words("Rotate 90°", on)) } else { b.w(CONTROL_H) }
}

fn back_button(s: &App) -> El {
    let name = if s.mode == Mode::Text { "Back to my label" } else { "Write a label" };
    control("back", name, false, |s, _| s.back_to_label()).px(12.0).child(words(name, false))
}

/// What went wrong, or how to switch the printer on, under the sheet.
fn notes(s: &App, wide: bool) -> Option<El> {
    let why = s.error.clone().or_else(|| s.composed.as_ref().err().cloned().filter(|_| s.on_desk() && !s.shows_blank_sheet()).map(|e| sentence(&e)));
    if let Some(why) = why {
        return Some(row().w_full().key("trouble").focusable(true).on_press(|s: &mut App| {
            s.error = None;
            s.trouble = None;
            s.touch();
        }).child(error_banner(s, why)));
    }
    let coach = s.coach()?;
    let mut steps = col().key("waiting-steps").w_full().gap(2.0);
    for (n, line) in (1u8..).zip(voice::WAITING_STEPS).filter(|(n, _)| wide || coach.step == *n) {
        steps = steps.child(text(line.to_string()).font(type_::LABEL).color(if coach.step == n || !s.fx_on { ink() } else { dim() }).wrap());
    }
    if wide {
        let note = if s.went_away { voice::WENT_AWAY_NOTE } else { voice::WAITING_NOTE };
        steps = steps.child(small(note));
    }
    Some(steps)
}

fn feed_key(s: &App) -> El {
    let on = s.can_feed();
    let color = if on { ink() } else { style::dim_soft() };
    let mm = LINE_DOTS as usize / render::DOTS_PER_MM;
    let b = row()
        .key("feed")
        .role("button")
        .label(format!("Feed {mm} mm"))
        .focusable(true)
        .preserve_focus_on_press(true)
        .h(PRINT_H)
        .px(18.0)
        .gap(8.0)
        .center()
        .radius(PRINT_H / 2.0)
        .fill(well())
        .border(1.0, edge())
        .child(feed_glyph(color))
        .child(text(format!("Feed {mm} mm")).font(STRONG).color(color))
        .help(if matches!(s.link, Link::Online(_)) { "Move the paper on, without printing" } else { voice::no_printer() });
    if on {
        b.hover(Color::WHITE.alpha(0.08)).on_press(|s: &mut App| {
            s.feed_line();
            s.touch();
        })
    } else {
        b
    }
}

fn footer(s: &App, left: El) -> El {
    let label = if s.printing.is_busy() { "Printing." } else { "Print" };
    row().key("stage-footer").w_full().gap(GAP).center_y().child(left.grow(1.0).min_w(0.0)).child(feed_key(s)).child(hero_button(s, label.to_string(), false))
}

/// The settings beside the sheet on a big window.
fn side(s: &App) -> El {
    let mut c = col().w_full().gap(12.0);
    if s.on_desk() {
        let several = s.picked_count() > 1;
        if several {
            let title = text(format!("{} parts picked", s.picked_count())).font(type_::TITLE).color(ink());
            c = c.child(group("").key("several").child(title).child(small("Shift and a click pick more. One decoration goes around them all.")));
        }
        if s.desk.turned {
            c = c.child(group("Label length").child(length_control(s)));
        }
        if !several {
            c = c.child(group("Add to this line").child(row().w_full().flex_wrap().gap(8.0).children(add_buttons(s, true))));
        }
        if !several {
            // The words come first: the shape round them seldom changes.
            c = c.child(line_group(s));
        }
        if photo_alone(s) {
            c = c.child(picture_group(s));
        }
        if several || s.deco().is_some() {
            c = c.child(deco_group(s));
        }
        if several {
            c = c.child(line_group(s));
        }
    } else {
        let name = if s.mode == Mode::Text { s.theme.name() } else { s.mode.label() };
        c = c.child(group(name).child(ticket_settings(s)));
    }
    c = c.child(group("Print").child(density_control(s)).child(copies_control(s)));
    col().key("side").w(SIDE_W).h_full().min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(c).scroll_bar(kit())
}

fn print_button(s: &App) -> El {
    let density = ["Light", "Medium", "Dark"][s.density.min(2)];
    let label = format!("{density}, {} {}", s.copies, if s.copies == 1 { "copy" } else { "copies" });
    control("print-options", "Print settings", false, |s, _| s.toggle_panel(Panel::Print))
        .px(12.0)
        .child(words(label, false))
        .child(icon(&glyphs::CHEVRON_DOWN, 16.0).color(ink()).a11y_hidden())
}

/// The bar over the sheet on a small window.
fn upper_bar(s: &App) -> El {
    let bar = row().key("upper-bar").w_full().gap(8.0).center_y();
    if s.on_desk() {
        bar.children(add_buttons(s, false)).child(row().grow(1.0)).child(templates_button()).child(turn_button(s, false))
    } else {
        bar.child(back_button(s)).child(row().grow(1.0)).child(templates_button())
    }
}

/// The bar under it.
fn lower_bar(s: &App) -> El {
    let bar = row().key("lower-bar").w_full().gap(8.0).center_y();
    if s.on_desk() {
        if photo_alone(s) {
            return bar.child(align_control(s)).child(valign_button(s)).child(row().grow(1.0)).child(print_button(s));
        }
        bar.child(size_control(s, 56.0))
            .child(bold_control(s))
            .child(align_control(s))
            .child(valign_button(s))
            .child(ink_choice(s, &["Black", "White"]))
            .child(font_control(s).w(124.0))
            .child(row().grow(1.0))
            .child(print_button(s))
    } else {
        bar.child(control("ticket-options", "Settings of this ticket", false, |s, _| s.toggle_panel(Panel::Ticket)).px(12.0).child(words("Settings of this ticket", false)))
            .child(row().grow(1.0))
            .child(print_button(s))
    }
}

/// The page of ready-made labels, in the place of the sheet.
fn gallery(s: &App) -> El {
    let title = row()
        .w_full()
        .gap(14.0)
        .center_y()
        .child(text("Templates".to_string()).font(TITLE).color(ink()))
        .child(small("Pick one and fill it in. Every part can still be changed.").grow(1.0).min_w(0.0))
        .child(control("templates-close", "Close", false, |s, _| s.desk.gallery = Gallery::Closed).px(12.0).child(icon(&glyphs::CLOSE, 16.0).color(ink()).a11y_hidden()).child(words("Close", false)));
    let mut cards = row().w_full().gap(14.0).equal_columns(Template::ALL.len());
    for (i, t) in Template::ALL.into_iter().enumerate() {
        let mut picture = el().w_full().h(190.0);
        if let Some(image) = s.desk.samples.get(i) {
            picture = picture.pixels_fit(image.pixels(), SurfaceFit::Fit);
        }
        cards = cards.child(
            col()
                .key(format!("template-{i}"))
                .role("button")
                .label(t.name().to_string())
                .focusable(true)
                .grid_cell(i)
                .padding(14.0)
                .gap(4.0)
                .radius(12.0)
                .fill(panel())
                .border(1.0, Color::WHITE.alpha(0.1))
                .hover(Color::WHITE.alpha(0.06))
                .on_press(move |s: &mut App| s.use_template(t))
                .child(picture)
                .child(text(t.name().to_string()).font(type_::TITLE).color(ink()).pt(8.0))
                .child(small(t.about())),
        );
    }
    let mut chips = row().w_full().flex_wrap().gap(8.0);
    for family in Family::ALL.into_iter().filter(|f| *f != Family::Labels) {
        let on = s.desk.gallery == Gallery::Family(family);
        chips = chips.child(control(&format!("family-{}", family.label()), family.label(), on, move |s, _| s.desk.gallery = if on { Gallery::Open } else { Gallery::Family(family) }).px(12.0).child(words(family.label(), on)));
    }
    let mut page = col().w_full().gap(14.0).child(cards).child(group("").child(preset_section(s))).child(head("Ready-made tickets")).child(chips);
    if let Gallery::Family(family) = s.desk.gallery {
        let mut tiles = row().w_full().flex_wrap().gap(GAP);
        for theme in render::themes_for(render::Target::Pocket).into_iter().filter(|t| t.family() == Some(family) && *t != Theme::Plain) {
            tiles = tiles.child(theme_tile(s, theme, "page-"));
        }
        page = page.child(tiles);
        if family == Family::Mine {
            page = page.child(small("Your own themes are files in the app's themes folder."));
        }
    }
    let page = col().key("gallery").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(page).scroll_bar(kit());
    col().w_full().grow(1.0).min_h(0.0).gap(14.0).child(title).child(page)
}

pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    let wide = cx.layout_with("window", |r| r[2] >= WIDE && r[3] >= TALL).unwrap_or(true);
    let step = |v: f32| (v / 4.0).floor() as i32;
    let room = cx.layout_with("stage", move |r| (step(r[2]), step(r[3]))).map_or((700.0, 600.0), |(w, h)| (w as f32 * 4.0, h as f32 * 4.0));
    let (pad, gap) = if wide { (24.0, 14.0) } else { (14.0, 8.0) };
    let mut body = col().key("window").w_full().h_full().padding(pad).gap(gap).gradient(style::bg_top(), style::bg_bottom()).child(header(s));
    let paper = || col().key("stage").w_full().grow(1.0).min_h(0.0).min_w(0.0).child(stage(s, room));
    if s.desk.gallery != Gallery::Closed {
        body = body.child(gallery(s));
    } else if wide {
        let mut tools = row().w_full().gap(8.0).center_y();
        tools = if s.on_desk() { tools.child(templates_button()).child(turn_button(s, true)) } else { tools.child(back_button(s)).child(templates_button()) };
        let length = if s.desk.lying && s.on_desk() && s.desk.length_mm.is_none() && !s.shows_blank_sheet() && !s.near_longest() { format!("{}, grows with the text", long(s)) } else { long(s) };
        tools = tools.child(row().grow(1.0)).child(text(length).key("length").font(STRONG).color(if s.near_longest() { coral() } else { dim() }));
        let hint = if s.on_desk() { "Everything you add goes where the cursor is" } else { "" };
        let sheet = col().grow(1.0).min_w(0.0).h_full().gap(gap).child(tools).child(paper()).children(notes(s, true)).child(footer(s, small(hint)));
        body = body.child(row().w_full().grow(1.0).min_h(0.0).gap(20.0).child(sheet).child(side(s)));
    } else {
        body = body.child(upper_bar(s)).child(paper()).children(notes(s, false)).child(lower_bar(s));
        let left = if s.on_desk() && s.desk.turned {
            let fixed = usize::from(s.desk.length_mm.is_some());
            let mut l = row().gap(8.0).center_y().child(worded("length", &["Automatic", "Fixed"], fixed, |s, i| s.fix_length(i == 1)));
            if fixed == 1 {
                l = l.child(
                    TextInput::new(&s.desk.length_text)
                        .label("Length in centimetres")
                        .width(None)
                        .on_key(print_key)
                        .on_edit(|s: &mut App| &mut s.desk.length_text)
                        .on_change(|s: &mut App, _: &mut Tx| s.length_typed())
                        .build(kit())
                        .key("length-box")
                        .w(60.0),
                );
            }
            l.child(small(long(s)))
        } else {
            row().child(small(long(s)).key("length"))
        };
        body = body.child(footer(s, left));
    }
    body = body
        .on_drop_files(|s: &mut App, files, _| s.drop_files(files))
        .on_pointer_move(|s: &mut App, p| s.pointer_at = Some((p.x, p.y)));
    if let Some(ghost) = drag_ghost(s) {
        body = body.child(ghost);
    }
    rune_kit::root(body, open_panel(s, wide).into_iter().chain(cell_menu(s))).on_paste_content(|s: &mut App, content: &rune::ClipboardContent, _tx: &mut Tx| {
        if let Some(image) = content.image() {
            s.paste_picture(image.png());
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(size: (f32, f32), pose: impl FnOnce(&mut App)) -> rune::Runtime<App> {
        let mut app = App { classic: false, ..App::default() };
        let waker: rune::Waker = std::sync::Arc::new(|| {});
        app.images = Some(rune::ImageCache::new(waker));
        app.pick_line(0);
        pose(&mut app);
        app.refresh();
        let mut rt = rune::Runtime::new(app, view, size, rune::Env::new(false, 1.0));
        for _ in 0..4 {
            rt.invalidate();
            rt.frame(1.0 / 60.0);
        }
        rt
    }

    fn rect(rt: &rune::Runtime<App>, key: &str) -> [f32; 4] {
        rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no {key} in the window")).rect
    }

    #[test]
    fn everything_fits_on_a_small_screen_and_on_a_big_one() {
        for size in [(1180.0, 820.0), (1920.0, 1000.0), (868.0, 629.0), (800.0, 560.0)] {
            for t in Template::ALL {
                let rt = window(size, |s| s.use_template(t));
                let wide = size.0 >= WIDE && size.1 >= TALL;
                let bars = if wide { ["templates", "turn", "side"] } else { ["add-divider", "turn", "print-options"] };
                for key in bars.into_iter().chain(["status-pill", "feed", "sheet", "divide", "stage-footer"]) {
                    if key == "sheet" || (key == "divide" && t == Template::Receipt) {
                        // A long ticket scrolls.
                        continue;
                    }
                    let [x, y, w, h] = rect(&rt, key);
                    assert!(x >= 0.0 && y >= 0.0 && x + w <= size.0 + 0.5 && y + h <= size.1 + 0.5, "{key} of {} at {size:?}: {:?}", t.name(), [x, y, w, h]);
                }
            }
        }
    }

    #[test]
    fn the_paper_is_as_big_as_its_picture_and_a_press_writes_there() {
        let rt = window((1180.0, 820.0), |s| {
            s.lines[0].write("Hello");
            s.touch();
        });
        let (sheet, shown) = (rect(&rt, "sheet"), rect(&rt, "paper"));
        assert!(sheet.iter().zip(shown).all(|(a, b)| (a - b).abs() < 1.0), "{sheet:?} {shown:?}");
        let caret = rect(&rt, "sheet-caret");
        assert!(caret[0] > sheet[0] && caret[0] < sheet[0] + sheet[2] && caret[1] > sheet[1]);
    }

    #[test]
    fn a_new_window_writes_without_a_click() {
        let mut app = App { classic: false, ..App::default() };
        let waker: rune::Waker = std::sync::Arc::new(|| {});
        app.images = Some(rune::ImageCache::new(waker));
        app.open_desk();
        // As at a real start: the first pictures come before the paper is drawn.
        let mut rt = rune::Runtime::new(app, view, (868.0, 629.0), rune::Env::new(false, 1.0));
        rt.window_focus(true);
        rt.frame(1.0 / 60.0);
        rt.state.touch();
        rt.state.refresh();
        for _ in 0..3 {
            rt.invalidate();
            rt.frame(1.0 / 60.0);
        }
        rt.key(rune::KeyEvent { key: rune::Key::Text("H".into()), mods: rune::Mods::default() });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.lines[0].words(), "H");
    }

    #[test]
    fn no_letter_is_lost_after_enter_however_fast_the_typing() {
        let said = "um dois\ntres quatro\ncinco\nseis\nsete\noito";
        // How many keys come between two frames, and how many frames between two drawings.
        for (keys, frames) in [(1, 1), (1, 2), (1, 5), (3, 1), (3, 3), (100, 1)] {
            let mut rt = window((868.0, 629.0), |_| {});
            for (n, c) in said.chars().enumerate() {
                let key = match c {
                    '\n' => rune::Key::Enter,
                    c => rune::Key::Text(c.to_string().into()),
                };
                rt.key(rune::KeyEvent { key, mods: rune::Mods::default() });
                if n % keys == keys - 1 {
                    rt.invalidate();
                    rt.frame(1.0 / 60.0);
                }
                if n % (keys * frames) == keys * frames - 1 {
                    rt.state.refresh();
                }
            }
            rt.frame(1.0 / 60.0);
            let lines = rt.state.lines.iter().map(|l| l.words()).collect::<Vec<_>>().join("\n");
            assert_eq!(lines, said, "{keys} keys a frame, a drawing every {frames} frames");
        }
    }

    #[test]
    fn the_indicator_says_that_a_label_came_out() {
        let mut app = App { classic: false, link: crate::app::Link::Online("Tronic".into()), ..App::default() };
        let said = |app: &App| indicator_lines(app, &app.printer_view()).1;
        assert!(!said(&app).contains("Printed"));
        app.printing = crate::app::Printing::Running { progress: 0.4 };
        assert!(indicator_lines(&app, &app.printer_view()).0.contains("40%"));
        app.printing = crate::app::Printing::Done { at: 1.0 };
        assert!(said(&app).contains("Printed"));
    }

    #[test]
    fn a_click_puts_the_caret_and_the_keys_write_there() {
        let mut rt = window((1180.0, 820.0), |s| {
            s.lines[0].write("Hello");
            s.touch();
        });
        let sheet = rect(&rt, "sheet");
        let press = |rt: &mut rune::Runtime<App>, x: f32, y: f32| {
            rt.pointer_down(x, y);
            rt.frame(1.0 / 60.0);
            rt.pointer_up(x, y);
            rt.frame(1.0 / 60.0);
        };
        let key = |rt: &mut rune::Runtime<App>, key: rune::Key| {
            rt.key(rune::KeyEvent { key, mods: rune::Mods::default() });
            rt.state.refresh();
            rt.invalidate();
            rt.frame(1.0 / 60.0);
        };
        // By the left edge of the paper: before the first letter.
        press(&mut rt, sheet[0] + 20.0, sheet[1] + 40.0);
        key(&mut rt, rune::Key::Text("O".into()));
        assert_eq!(rt.state.lines[0].words(), "OHello");
        key(&mut rt, rune::Key::Enter);
        assert_eq!(rt.state.lines.iter().map(|l| l.words()).collect::<Vec<_>>(), ["O", "Hello"]);
        key(&mut rt, rune::Key::Text("x".into()));
        assert_eq!(rt.state.lines[1].words(), "xHello", "the new line has the keys");
        key(&mut rt, rune::Key::Up);
        key(&mut rt, rune::Key::End);
        key(&mut rt, rune::Key::Text("K".into()));
        assert_eq!(rt.state.lines[0].words(), "OK");
        // "+" divides the line, and the keys go to the new part.
        let [x, y, w, h] = rect(&rt, "divide");
        press(&mut rt, x + w / 2.0, y + h / 2.0);
        key(&mut rt, rune::Key::Text("2".into()));
        assert!(rt.state.lines[1].beside && rt.state.lines[1].words() == "2", "{:?}", rt.state.lines[1].words());
        // A pictogram from its panel goes after it, and writing goes on.
        let [x, y, w, h] = rect(&rt, "add-icon");
        press(&mut rt, x + w / 2.0, y + h / 2.0);
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        // The panel stays for another one, and what is typed goes on being its search.
        let settle = |rt: &mut rune::Runtime<App>| (0..30).for_each(|_| { rt.frame(1.0 / 60.0); });
        for _ in 0..2 {
            let [x, y, w, h] = rect(&rt, "icon-balloon-fill");
            press(&mut rt, x + w / 2.0, y + h / 2.0);
            settle(&mut rt);
        }
        assert_eq!(rt.state.desk.open, Panel::Icons);
        key(&mut rt, rune::Key::Text("b".into()));
        assert_eq!(rt.state.desk.icon_search.display().0, "b");
        let [x, y, w, h] = rect(&rt, "panel-ok");
        press(&mut rt, x + w / 2.0, y + h / 2.0);
        settle(&mut rt);
        key(&mut rt, rune::Key::Text("!".into()));
        assert_eq!(rt.state.lines[1].words(), "2:balloon-fill::balloon-fill:!");
        // Escape and "Cancel" take back only the ones of this time.
        for by_key in [true, false] {
            rt.state.toggle_panel(Panel::Icons);
            rt.invalidate();
            settle(&mut rt);
            let [x, y, w, h] = rect(&rt, "icon-balloon-fill");
            press(&mut rt, x + w / 2.0, y + h / 2.0);
            settle(&mut rt);
            assert_eq!(rt.state.lines[1].words(), "2:balloon-fill::balloon-fill:!:balloon-fill:");
            if by_key {
                key(&mut rt, rune::Key::Escape);
            } else {
                let [x, y, w, h] = rect(&rt, "panel-cancel");
                press(&mut rt, x + w / 2.0, y + h / 2.0);
            }
            settle(&mut rt);
            assert_eq!(rt.state.desk.open, Panel::None);
            assert_eq!(rt.state.lines[1].words(), "2:balloon-fill::balloon-fill:!");
        }
        key(&mut rt, rune::Key::Text("?".into()));
        assert_eq!(rt.state.lines[1].words(), "2:balloon-fill::balloon-fill:!?", "the keys are back on the paper");
    }

    #[test]
    fn minus_is_beside_the_plus_only_while_there_is_something_to_take_out() {
        let shown = |rt: &rune::Runtime<App>| rt.elements().iter().any(|e| e.key.as_deref() == Some("remove-part"));
        assert!(!shown(&window((1180.0, 820.0), |_| {})));
        for turned in [false, true] {
            let mut rt = window((868.0, 629.0), |s| {
                s.lines[0].write("Coffee");
                s.divide_line();
                s.lines[1].write("1.20");
                s.desk.turned = turned;
                s.touch();
            });
            let (plus, [x, y, w, h]) = (rect(&rt, "divide"), rect(&rt, "remove-part"));
            assert!(x >= plus[0] + plus[2] && y == plus[1] && x + w <= 868.0 && y + h <= 629.0, "{plus:?} {x} {y}");
            rt.pointer_down(x + w / 2.0, y + h / 2.0);
            rt.frame(1.0 / 60.0);
            rt.pointer_up(x + w / 2.0, y + h / 2.0);
            rt.frame(1.0 / 60.0);
            assert_eq!(rt.state.lines.len(), 1);
            rt.key(rune::KeyEvent { key: rune::Key::Command('z'), mods: rune::Mods::default() });
            rt.frame(1.0 / 60.0);
            assert_eq!(rt.state.lines.iter().map(|l| l.words()).collect::<Vec<_>>(), ["Coffee", "1.20"]);
        }
    }

    #[test]
    fn the_icons_and_the_typefaces_are_looked_through_by_typing() {
        let has = |rt: &rune::Runtime<App>, key: &str| rt.elements().iter().any(|e| e.key.as_deref() == Some(key));
        let typed = |rt: &mut rune::Runtime<App>, word: &str| {
            for c in word.chars() {
                rt.key(rune::KeyEvent { key: rune::Key::Text(c.to_string().into()), mods: rune::Mods::default() });
                rt.invalidate();
                rt.frame(1.0 / 60.0);
            }
        };
        let mut rt = window((1180.0, 820.0), |s| s.toggle_panel(Panel::Icons));
        assert!(!has(&rt, "icon-cinnamon"));
        typed(&mut rt, "canela");
        // The window draws them a few at a time, frame by frame.
        while rt.state.tick_panel().is_some() {}
        assert!(has(&rt, "icon-cinnamon") && rt.state.desk.tiles.contains_key("cinnamon"));
        assert_eq!(rt.state.lines[0].words(), "", "nothing goes to the paper");
        let family = crate::render::faces::all()[0].family;
        let mut rt = window((1180.0, 820.0), |s| s.toggle_panel(Panel::Fonts));
        typed(&mut rt, family);
        let [x, y, w, h] = rect(&rt, &format!("font-{family}"));
        rt.pointer_down(x + w / 2.0, y + h / 2.0);
        rt.frame(1.0 / 60.0);
        rt.pointer_up(x + w / 2.0, y + h / 2.0);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.lines[0].pen.font.family(), family);
    }

    #[test]
    fn the_old_column_and_the_settings_of_the_app_are_gone() {
        for size in [(1180.0, 820.0), (868.0, 629.0)] {
            let rt = window(size, |_| {});
            assert!(!rt.elements().iter().any(|e| matches!(e.text.as_deref(), Some("App settings" | "APP SETTINGS"))));
            assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("Feed 3 mm")));
        }
    }

    #[test]
    fn a_picture_takes_no_letters_and_has_its_own_panel() {
        let file = std::env::temp_dir().join(format!("tronic-window-{}.png", std::process::id()));
        image::RgbImage::from_pixel(90, 60, image::Rgb([90, 90, 90])).save(&file).unwrap();
        for size in [(1180.0, 820.0), (868.0, 629.0)] {
            let mut rt = window(size, |s| s.put_picture(&file));
            let settle = |rt: &mut rune::Runtime<App>| (0..30).for_each(|_| { rt.frame(1.0 / 60.0); });
            let key = |rt: &mut rune::Runtime<App>, key: rune::Key| {
                rt.key(rune::KeyEvent { key, mods: rune::Mods::default() });
                settle(rt);
            };
            let press = |rt: &mut rune::Runtime<App>, key: &str| {
                let [x, y, w, h] = rect(rt, key);
                rt.pointer_down(x + w / 2.0, y + h / 2.0);
                rt.frame(1.0 / 60.0);
                rt.pointer_up(x + w / 2.0, y + h / 2.0);
                settle(rt);
            };
            settle(&mut rt);
            assert!(rt.elements().iter().all(|e| !matches!(e.key.as_deref(), Some("bold" | "font" | "ink"))), "no letters to change");
            key(&mut rt, rune::Key::Text("a".into()));
            assert!(rt.state.photo().is_some(), "{:?}", rt.state.lines[0].words());
            rect(&rt, "pull-1-1");
            press(&mut rt, "add-picture");
            assert_eq!(rt.state.desk.open, Panel::Picture);
            let [x, y, w, h] = rect(&rt, "panel");
            assert!(x >= 0.0 && y >= 0.0 && x + w <= size.0 && y + h <= size.1);
            press(&mut rt, "picture-size-more");
            assert_eq!(rt.state.photo().unwrap().1, Wide::Dots(168));
            press(&mut rt, "panel-cancel");
            assert_eq!((rt.state.desk.open, rt.state.photo().unwrap().1), (Panel::None, Wide::Auto));
            key(&mut rt, rune::Key::Enter);
            key(&mut rt, rune::Key::Text("b".into()));
            assert!(rt.state.lines[0].photo().is_some() && rt.state.lines[1].words() == "b");
            rt.state.pick_line(0);
            settle(&mut rt);
            key(&mut rt, rune::Key::Backspace);
            assert!(rt.state.lines[0].text.text.is_empty() && rt.state.lines.len() == 2);
        }
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn the_shapes_are_accepted_or_taken_back() {
        for (size, way) in [((1180.0, 820.0), "panel-ok"), ((868.0, 629.0), "panel-cancel"), ((1180.0, 820.0), "escape")] {
            let mut rt = window(size, |s| {
                s.lines[0].write("Mel");
                s.decorate(Shape::named("heart"));
                s.toggle_panel(Panel::Shapes);
            });
            let settle = |rt: &mut rune::Runtime<App>| (0..30).for_each(|_| { rt.frame(1.0 / 60.0); });
            let press = |rt: &mut rune::Runtime<App>, key: &str| {
                let [x, y, w, h] = rect(rt, key);
                rt.pointer_down(x + w / 2.0, y + h / 2.0);
                rt.frame(1.0 / 60.0);
                rt.pointer_up(x + w / 2.0, y + h / 2.0);
                settle(rt);
            };
            settle(&mut rt);
            press(&mut rt, "shape-pentagon");
            assert_eq!((rt.state.desk.open, rt.state.deco().unwrap().shape), (Panel::Shapes, Shape::named("pentagon")));
            let ([_, y, _, h], [_, top, _, tall]) = (rect(&rt, "panel-ok"), rect(&rt, "panel"));
            assert!(y + h <= top + tall && top + tall <= size.1, "always in sight");
            if way == "escape" {
                rt.key(rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() });
                settle(&mut rt);
            } else {
                press(&mut rt, way);
            }
            let kept = if way == "panel-ok" { "pentagon" } else { "heart" };
            assert_eq!((rt.state.desk.open, rt.state.deco().unwrap().shape), (Panel::None, Shape::named(kept)), "{way}");
        }
    }

    #[test]
    fn the_right_button_copies_a_part_and_pastes_it() {
        let mut rt = window((1180.0, 820.0), |s| {
            s.lines[0].write("Mel");
            s.divide_line();
            s.lines[1].write("Sal");
        });
        let settle = |rt: &mut rune::Runtime<App>| (0..30).for_each(|_| { rt.frame(1.0 / 60.0); });
        settle(&mut rt);
        let ask = |rt: &mut rune::Runtime<App>, part: f32| {
            let [x, y, w, h] = rect(rt, "sheet");
            rt.secondary_down(x + w * part, y + h / 2.0);
            rt.frame(1.0 / 60.0);
            rt.secondary_up(x + w * part, y + h / 2.0);
            settle(rt);
        };
        let choose = |rt: &mut rune::Runtime<App>, key: &str| {
            let [x, y, w, h] = rect(rt, key);
            rt.pointer_down(x + w / 2.0, y + h / 2.0);
            rt.frame(1.0 / 60.0);
            rt.pointer_up(x + w / 2.0, y + h / 2.0);
            settle(rt);
        };
        ask(&mut rt, 0.25);
        choose(&mut rt, "cell-copy");
        ask(&mut rt, 0.75);
        choose(&mut rt, "cell-paste");
        assert_eq!(rt.state.lines.iter().map(|l| l.words()).collect::<Vec<_>>(), ["Mel", "Mel"]);
        assert!(rt.state.desk.menu.is_none());
        rt.key(rune::KeyEvent { key: rune::Key::Command('z'), mods: rune::Mods::default() });
        settle(&mut rt);
        assert_eq!(rt.state.lines[1].words(), "Sal");
    }

    #[test]
    fn every_panel_opens_inside_the_window() {
        for size in [(1180.0, 820.0), (868.0, 629.0)] {
            for panel in [Panel::Icons, Panel::Qr, Panel::Barcode, Panel::Shapes, Panel::Fonts, Panel::About] {
                let rt = window(size, |s| s.toggle_panel(panel));
                let [x, y, w, h] = rect(&rt, "panel");
                assert!(x >= 0.0 && y >= 0.0 && x + w <= size.0 + 0.5 && y + h <= size.1 + 0.5, "{panel:?} at {size:?}: {:?}", [x, y, w, h]);
            }
        }
    }

    #[test]
    fn the_hint_stays_in_a_thin_part() {
        assert_eq!(hint_size(60.0, 600.0), Some(40.0));
        assert_eq!(hint_size(60.0, 100.0), Some(20.0));
        assert_eq!(hint_size(60.0, 20.0), None);
    }

    #[test]
    fn a_printer_and_its_paper_shrink_together() {
        assert_eq!(fit((900.0, 900.0), Side::Up, 200.0), (1.0, false));
        let (z, scrolls) = fit((900.0, 500.0), Side::Up, 400.0);
        assert!(z < 0.9 && !scrolls);
        assert_eq!(fit((900.0, 300.0), Side::Up, 2000.0), (LEAST, true));
    }
}
