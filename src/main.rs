//! Tronic Printer USB: print text, pictures and codes on the Lidl Tronic / Silvercrest 5890
//! "Mini Pocket Printer" over its USB cable. UI by Rune.
#![cfg_attr(windows, windows_subsystem = "windows")]
// The list of tools for assistants is one long json!.
#![recursion_limit = "256"]

mod ansi;
mod app;
mod chrome;
mod client;
mod egg;
mod fx;
mod gallery;
mod ipc;
mod jobs;
mod jobspec;
mod mcp;
mod mcp_http;
mod mcp_setup;
mod protocol;
mod render;
mod settings;
mod style;
mod term;
mod ui;
mod update;
mod usb;
mod version;
mod voice;

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use rune::{AppSpec, ImageCache, KeyEvent, Tx, Waker};

use crate::app::desk::{Gallery, Panel, Template};
use crate::app::{App, RightSection};

const TITLE: &str = app::APP_NAME;

/// The value of a `--flag value` pair in the process arguments, for the snapshot tries Rune leaves
/// to the app (`--palette`, say). Rune's own flags are read by Rune itself.
fn arg_after(flag: &str) -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == flag {
            return args.next();
        }
    }
    None
}

/// The moment `main` started, for dating startup phases that no `Instant` in `setup` can see
/// (the window and GPU coming up happens inside Rune, before `setup` runs).
static PROCESS_START: OnceLock<Instant> = OnceLock::new();

/// The text `profile` prints, as a pure function so the format is tested without stderr.
fn profile_line(phase: &str, ms: f64) -> String {
    format!("tp-profile: {phase}: {ms:.0} ms")
}

/// One startup timing line, and only when `TP_PROFILE` is set: a normal run writes nothing.
/// `started` is the `Instant` the phase was entered at, so a phase costs no measurable time when
/// the variable is unset, beyond the `Instant::now()` that marks it. Rune writes its own
/// `rune:` line, which covers its window and GPU work either way.
fn profile(phase: &str, started: Instant) {
    if std::env::var_os("TP_PROFILE").is_some() {
        eprintln!("{}", profile_line(phase, started.elapsed().as_secs_f64() * 1000.0));
    }
}

/// Same line, dated from `main`'s start rather than from the phase's own entry: for the first
/// poll, which says how long the window took to ask for its first frame.
fn profile_from_start(phase: &str) {
    if let Some(start) = PROCESS_START.get() {
        profile(phase, *start);
    }
}

/// Set by the first poll, so the first-poll line is written once whatever `clock` is: a real
/// window's first poll does not come with `clock == 0.0` (Rune's clock has already stepped).
static FIRST_POLL: AtomicBool = AtomicBool::new(false);

fn note_first_poll() {
    if FIRST_POLL.swap(true, Ordering::Relaxed) == false {
        profile_from_start("first-poll");
    }
}

fn setup(s: &mut App, waker: Waker) {
    // Marked once, then re-marked before each phase: with `TP_PROFILE` unset this is all the
    // instrumentation costs.
    let mut t = Instant::now();
    let images = ImageCache::new(waker.clone());
    s.logo = Some(images.svg(&include_bytes!("../assets/icon.svg")[..], 36.0, 3.0));
    // The printer body is drawn as an SVG, rasterized sharp for high-DPI screens.
    s.printer_art = Some(images.svg(&include_bytes!("../assets/printer.svg")[..], 600.0, 3.0));
    s.cable_art = Some(images.svg(&include_bytes!("../assets/cable.svg")[..], 108.0, 3.0));
    s.finger_art = Some(images.svg(&include_bytes!("../assets/finger.svg")[..], 230.0, 3.0));
    s.images = Some(images);
    profile("art", t);
    t = Instant::now();
    s.reload_themes();
    profile("themes", t);
    // A snapshot draws one frame, so it needs every theme's picture now. A real window leaves
    // them to `tick_theme_thumbs`, which spreads the 93 of them over the first frames.
    if rune::is_headless() {
        t = Instant::now();
        s.make_theme_thumbs(true);
        profile("thumbs", t);
    }
    t = Instant::now();
    let review = std::env::args().any(|a| a == "--review");
    let headless = std::env::args().any(|a| a.starts_with("--snap") || a.starts_with("--tree"));
    if review {
        // Safety gate for an automated agent clicking the real window: no USB worker, no
        // IPC/MCP server and no update check are started at all, so no thread exists that could
        // reach a printer. The saved look is still loaded so the window is the familiar one.
        s.review_mode = true;
        // Guard persistence here as well: view code can call `settings::save` directly (the
        // "restore defaults" buttons), and none of those writes may survive the session.
        settings::set_review_mode(true);
        s.cmd = None;
        s.events = None;
        s.ipc = None;
        s.update_rx = None;
        // The watched folder would only queue pictures nothing may print.
        s.gallery.auto = false;
        // `error` is what makes the footer line and the banner name the mode: without it the
        // footer falls back to the rotating tagline (see `brand` and `error_banner` in the view).
        s.status = app::REVIEW_STATUS.into();
        s.error = Some(app::REVIEW_STATUS.into());
        let saved = settings::load();
        s.fx_on = saved.effects.unwrap_or_else(chrome::animations_enabled);
        if let Some(dir) = saved.gallery {
            s.gallery.set_dir(dir);
        }
        s.fav_themes = saved.fav_themes;
        s.space_after = saved.space_after;
        s.gallery.favorites = saved.fav_pictures;
        s.palette = style::PaletteId::from_id(&saved.palette).unwrap_or_default();
        style::set_palette(s.palette);
    } else {
        s.ipc = Some(ipc::spawn(waker.clone()));
        // Snapshots render one frame and must not go looking for a printer.
        if !headless {
            let (tx, rx) = usb::spawn(waker.clone());
            s.cmd = Some(tx);
            s.events = Some(rx);
            // Effects follow the last choice, or Windows' "Show animations" when there is none yet.
            let saved = settings::load();
            s.fx_on = saved.effects.unwrap_or_else(chrome::animations_enabled);
            if let Some(dir) = saved.gallery {
                s.gallery.set_dir(dir);
            }
            s.gallery.auto = saved.auto_print;
            s.fav_themes = saved.fav_themes;
            s.space_after = saved.space_after;
            s.gallery.favorites = saved.fav_pictures;
            s.palette = style::PaletteId::from_id(&saved.palette).unwrap_or_default();
            style::set_palette(s.palette);
            s.update_rx = Some(update::spawn(waker));
        }
    }
    profile("settings", t);
    t = Instant::now();
    // For snapshots (and tries): `TRONIC_PALETTE=matrix` wears that palette whatever was saved.
    if let Some(id) = std::env::var("TRONIC_PALETTE").ok().and_then(|v| style::PaletteId::from_id(&v)) {
        s.palette = id;
        style::set_palette(id);
    }
    // `--palette night`, next to `--snap` and `--scene`: the same ids as the chips, and the last
    // word over what the saved settings or TRONIC_PALETTE say.
    if let Some(id) = arg_after("--palette").and_then(|v| style::PaletteId::from_id(&v)) {
        s.palette = id;
        style::set_palette(id);
    }
    if !s.classic {
        s.open_desk();
        if s.desk.gallery != Gallery::Closed {
            s.make_samples();
        }
        // A scene drew its ticket before there was anywhere to keep the picture.
        s.touch();
    }
    profile("palette", t);
    t = Instant::now();
    // The frame thread paints the palette it finds when the window appears; this covers a frame
    // that already existed while the saved palette, `TRONIC_PALETTE` or `--palette` overrode it.
    chrome::repaint();
    profile("setup-done", *PROCESS_START.get().unwrap_or(&t));
}

/// The Konami code, typed anywhere a text field does not have the keys.
fn on_key(s: &mut App, e: &KeyEvent, _: &mut Tx) -> bool {
    if s.key_shortcut(e) {
        return true;
    }
    match egg::pad_of(&e.key) {
        Some(pad) if s.konami.feed(pad) => {
            s.egg_fire();
            true
        }
        _ => false,
    }
}

/// Ask to be polled again in `every`, unless a timer that fires that soon is already out: every
/// poll used to start a timer of its own, and the timers piled up into a redraw storm.
fn schedule(s: &mut App, clock: f64, tx: &mut Tx, every: std::time::Duration) {
    let due = clock + every.as_secs_f64();
    if s.wake_pending.is_some_and(|d| d > clock && d <= due + 0.001) {
        return;
    }
    s.wake_pending = Some(due);
    tx.wake_after(every);
}

fn poll(s: &mut App, clock: f64, tx: &mut Tx) -> bool {
    // Once per process, at the first poll whatever its clock: how long from `main` to the window
    // asking for its first frame.
    note_first_poll();
    s.clock = clock;
    if s.wake_pending.is_some_and(|d| d <= clock) {
        s.wake_pending = None;
    }
    let now = Instant::now();
    let events: Vec<usb::Event> = s.events.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
    let messages: Vec<ipc::IpcMsg> = s.ipc.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
    let mut changed = !events.is_empty() || !messages.is_empty();
    if let Some(found) = s.update_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
        s.update = Some(found);
        changed = true;
    }
    for e in events {
        s.apply(e);
    }
    for m in messages {
        s.handle_ipc(m, now);
    }
    let (was_busy, was_link) = (s.printing.is_busy(), s.link.clone());
    for again in [s.tick_terminal(now), s.tick_gallery(now), s.tick_custom_themes(now)].into_iter().flatten() {
        schedule(s, clock, tx, again);
    }
    // A small picture was drawn: the view must show it, but the ticket itself did not change.
    if let Some(again) = s.tick_theme_thumbs() {
        changed = true;
        schedule(s, clock, tx, again);
    }
    if let Some(again) = s.tick_panel() {
        changed = true;
        schedule(s, clock, tx, again);
    }
    changed |= s.printing.is_busy() != was_busy || s.link != was_link;
    // Flames fading, an error shaking: the view moves with the clock for now.
    if let Some(every) = s.tick_interval() {
        changed = true;
        schedule(s, clock, tx, every);
    }
    // The line under the wordmark changes every minute, and types itself out only then.
    if s.tick_tagline(clock) {
        changed = true;
    }
    schedule(s, clock, tx, std::time::Duration::from_secs_f64(app::TAGLINE_TURN - clock % app::TAGLINE_TURN + 0.05));
    // The ghost drifts to another spot round the ticket every half minute, and only then is the
    // view redrawn for the move (the slow bob redraws it in between).
    if s.tick_ghost(clock) {
        changed = true;
    }
    if s.fx_on {
        let wait = (app::GHOST_MOVE - (clock - s.ghost_moved_at)).max(0.05);
        schedule(s, clock, tx, std::time::Duration::from_secs_f64(wait));
    }
    // The lean a drag gives the ghost fades on its own: a few frames of sway, then it rests. It
    // answers the hand, so it fades with effects off too.
    if let Some(every) = s.tick_ghost_swing(clock) {
        changed = true;
        schedule(s, clock, tx, every);
    }
    // The ghost says something else every quarter of an hour, and only then is the view redrawn.
    if s.composed.is_err() {
        let turn = (clock / app::GHOST_TURN) as u64;
        if turn != s.ghost_turn {
            s.ghost_turn = turn;
            changed = true;
        }
        schedule(s, clock, tx, std::time::Duration::from_secs_f64(app::GHOST_TURN - clock % app::GHOST_TURN + 0.05));
    }
    // A click may have cleared `error` (the ghost bubble) or overwritten `status` on the way
    // through a refused print. Keep naming the mode, but leave genuine later errors alone.
    s.reaffirm_review_banner();
    let title = s.window_title();
    if title != s.title_shown {
        tx.set_title(title.clone());
        s.title_shown = title;
    }
    if s.dirty {
        s.refresh();
        changed = true;
    }
    changed
}

/// Named states for headless snapshots: `--snap out.png --scene text`.
fn scene_text(s: &mut App) {
    s.drawer_open = false;
    s.text = rune::TextEdit::new("Hello from Windows!\nGroceries:\n- bread\n- coffee\n- more coffee");
}

/// Same Text state, but the right column is open on App settings so the gallery controls can be
/// checked in a snapshot. `scene_text` already folds the left drawer.
fn scene_app_settings(s: &mut App) {
    scene_text(s);
    s.right_open = Some(RightSection::App);
}

/// A name badge written line by line: three lines on one black band, each with its own typeface and
/// size, and the name picked in the list of lines.
fn scene_label_lines(s: &mut App) {
    use render::FontChoice::{Impact, Sans, Script};
    scene_online(s);
    s.set_theme(render::Theme::Plain);
    s.text = rune::TextEdit::new("HELLO WORLD\nmy name is\nAlex");
    for (i, (font, points)) in [(Impact, 26.0), (Sans, 13.0), (Script, 44.0)].into_iter().enumerate() {
        s.pick_line(i);
        s.restyle(|p| {
            p.font = font;
            p.px = render::rich::points_to_dots(points);
            p.align = render::Align::Center;
            p.invert = true;
        });
    }
    s.refresh();
}

/// A label with a QR code beside its text, and the QR card open.
fn scene_label_qr(s: &mut App) {
    scene_online(s);
    s.set_theme(render::Theme::Plain);
    s.text = rune::TextEdit::new("Tools\nShelf 4\nBox 12");
    s.toggle_qr();
    s.qr.data = rune::TextEdit::new("example.com/box/12");
    s.qr.place = render::attach::QrPlace::Right;
    s.qr.caption = rune::TextEdit::new("What is inside");
    s.refresh();
}

/// Pictograms written among the letters of a plain sheet, with every line picked: they follow the
/// size, the alignment and the black band of their line.
fn scene_icon(s: &mut App) {
    scene_online(s);
    s.set_theme(render::Theme::Plain);
    s.text = rune::TextEdit::new("Coffee :cup-hot-fill:\nI :heart-fill: Lisboa\n:star-fill: :star-fill: :star-fill:");
    s.pick_line(2);
    s.restyle(|p| p.invert = true);
    s.pick_all_lines();
    s.restyle(|p| {
        p.px = render::rich::points_to_dots(22.0);
        p.align = render::Align::Center;
    });
}

/// The new window on a ready-made label, with the printer there.
fn sample(s: &mut App, template: Template) {
    scene_online(s);
    s.use_template(template);
    s.refresh();
}

/// A receipt: lines divided into an item and its price.
fn scene_divided(s: &mut App) {
    sample(s, Template::Receipt);
    s.place_caret(4, 99);
}

/// A part with both its measures fixed, and the one that takes the rest of the paper.
fn scene_measures(s: &mut App) {
    sample(s, Template::Blank);
    s.lines[0].write("Canela");
    s.fix_width(240);
    s.fix_height(120);
    s.refresh();
}

/// The same along the paper, with a measure being typed.
fn scene_measures_along(s: &mut App) {
    sample(s, Template::Blank);
    s.lines[0].write("Canela");
    s.turn_sheet();
    s.fix_width(720);
    s.fix_height(320);
    s.refresh();
    s.start_measuring(app::desk::Measure::Width);
    s.refresh();
}

/// The shape with its own settings, dashed, in a fixed part.
fn scene_polygon(s: &mut App) {
    sample(s, Template::Blank);
    s.lines[0].write("Mel");
    s.fix_width(200);
    s.fix_height(240);
    s.restyle(|p| p.align = render::Align::Center);
    s.decorate(render::shape::Shape::named("hexagon"));
    s.line_deco(render::shape::Line::Dashed);
    s.refresh();
}

/// Four of them, one of each kind.
fn scene_polygons(s: &mut App) {
    use render::shape::{Line, Shape};
    sample(s, Template::Blank);
    s.text = rune::TextEdit::new("Chá\nMel\nSal\nCafé");
    for (i, (shape, line, white)) in [("rounded-rectangle", Line::DashDot, false), ("star", Line::Solid, true), ("wavy-seal", Line::Solid, false), ("pentagon", Line::Dashed, false)].into_iter().enumerate() {
        s.pick_line(i);
        s.restyle(|p| p.align = render::Align::Center);
        s.decorate(Shape::named(shape));
        s.line_deco(line);
        s.set_ink(white);
    }
    s.refresh();
}

/// A frame round two lines, both picked.
fn scene_decoration(s: &mut App) {
    sample(s, Template::Gift);
    s.pick_line(0);
    s.press_line(1, true, false);
}

/// The emoji and spices, looked through by a word.
fn scene_icons(s: &mut App) {
    sample(s, Template::Spice);
    s.toggle_panel(Panel::Icons);
    s.desk.kind = render::pictures::Kind::Spices;
    s.panel_changed();
}

fn scene_emoji(s: &mut App) {
    sample(s, Template::Receipt);
    s.toggle_panel(Panel::Icons);
    s.desk.icon_search.replace_text("gato");
    s.panel_changed();
}

/// The typefaces of this computer.
fn scene_fonts(s: &mut App) {
    sample(s, Template::Receipt);
    s.toggle_panel(Panel::Fonts);
}

fn scene_shapes(s: &mut App) {
    sample(s, Template::Blank);
    s.lines[0].write("Maria :heavy-black-heart:");
    s.decorate(render::shape::Shape::named("cookie"));
    s.refresh();
    s.toggle_panel(Panel::Shapes);
}

/// A made-up landscape in a part of its own.
fn scene_photo(s: &mut App) {
    let hills = |x: f32, at: f32, by: f32| at + by * (x / 70.0).sin() + by * 0.5 * (x / 31.0 + 1.0).sin();
    let landscape = image::RgbImage::from_fn(480, 320, |x, y| {
        let (x, y) = (x as f32, y as f32);
        let shade = if (x - 360.0).hypot(y - 70.0) < 32.0 {
            255.0
        } else if y > hills(x + 90.0, 220.0, 16.0) {
            50.0 + (y * 0.9).sin() * 25.0
        } else if y > hills(x, 165.0, 26.0) {
            120.0
        } else {
            175.0 + y * 0.35
        };
        image::Rgb([shade as u8; 3])
    });
    let file = std::env::temp_dir().join("landscape.png");
    if landscape.save(&file).is_err() {
        return;
    }
    sample(s, Template::Blank);
    s.fix_width(200);
    s.fix_height(240);
    s.restyle(|p| p.align = render::Align::Center);
    s.put_picture(&file);
    s.refresh();
}

fn scene_photo_panel(s: &mut App) {
    scene_photo(s);
    s.toggle_panel(Panel::Picture);
}

/// The menu of a part.
fn scene_cell_menu(s: &mut App) {
    scene_divided(s);
    s.desk.copied = s.lines.first().cloned();
    s.desk.menu = Some((s.line_at, (430.0, 330.0)));
}

/// A jar label along the paper.
fn scene_lengthwise(s: &mut App) {
    sample(s, Template::Spice);
}

fn scene_templates(s: &mut App) {
    scene_online(s);
    s.open_gallery();
}

/// A code in the text, with its panel open.
fn scene_code(s: &mut App) {
    sample(s, Template::Blank);
    s.lines[0].write("Box 12");
    s.break_line();
    s.qr.data = rune::TextEdit::new("https://example.com/box/12");
    s.put_qr();
    s.refresh();
    s.toggle_panel(Panel::Qr);
}

fn scene_theme(s: &mut App) {
    scene_online(s);
    s.text = rune::TextEdit::new("");
    s.set_theme(render::Theme::Receipt);
    s.fav_themes = vec![render::Theme::Receipt.id().into(), render::Theme::Fortune.id().into()];
}

/// A receipt whose own pictogram slot is filled, so the composed ticket carries the icon drawn
/// at `RECEIPT_ICON_X/Y` in `render/theme.rs`. The icon row is added in `refresh`, which a single
/// headless frame may skip, so it is called explicitly here.
fn scene_receipt_icon(s: &mut App) {
    scene_online(s);
    s.text = rune::TextEdit::new("");
    s.set_theme(render::Theme::Receipt);
    s.add_icon("heart-fill");
    s.refresh();
}

/// A silly form with its parts outlined, ready to be written on. The drawer is open: the theme
/// gallery is where a different form is picked.
fn scene_form(s: &mut App) {
    scene_online(s);
    s.drawer_open = true;
    s.text = rune::TextEdit::new("");
    s.set_theme(render::Theme::Complaint);
    s.text = rune::TextEdit::new("The coffee machine ate my coin and gave me nothing.");
    s.edit_for("name").replace_text("Alex");
    s.touch();
}

/// A long form whose whole ticket has to fit on the stage.
fn scene_butthurt(s: &mut App) {
    scene_online(s);
    s.set_theme(render::Theme::Butthurt);
    s.text = rune::TextEdit::new(render::Theme::Butthurt.sample());
    s.edit_for("user").replace_text("u/xX_prompt_Xx");
    s.edit_for("provider").replace_text("OpenCode");
    s.edit_for("model").replace_text("DeepSeek v4.1 Flash");
    s.touch();
}

/// The tweet: avatar placeholder, name, handle, text and numbers.
fn scene_tweet(s: &mut App) {
    scene_online(s);
    s.set_theme(render::Theme::Tweet);
    s.text = rune::TextEdit::new(render::Theme::Tweet.sample());
    s.edit_for("name").replace_text("Alex");
    s.edit_for("handle").replace_text("@alex");
    s.edit_for("stats").replace_text("1.2K likes · 348 reposts · 92 quotes");
    s.edit_for("footer").replace_text("printed, not posted");
    s.touch();
}

/// A fine: the amount box, its caption and the UNPAID stamp over the total.
fn scene_fine(s: &mut App) {
    scene_online(s);
    s.set_theme(render::Theme::Fine);
    s.text = rune::TextEdit::new(render::Theme::Fine.sample());
    s.edit_for("offender").replace_text("Citizen");
    s.edit_for("amount").replace_text("42.00");
    s.edit_for("number").replace_text("000123");
    s.touch();
}

/// Big lines in different typefaces.
fn scene_salad(s: &mut App) {
    scene_online(s);
    s.set_theme(render::Theme::FontSalad);
    s.text = rune::TextEdit::new(render::Theme::FontSalad.sample());
    s.touch();
}

/// The same form with the message being typed on the paper.
fn scene_write(s: &mut App) {
    scene_form(s);
    s.refresh();
    s.edit_region("body");
}

/// A theme with one part being written on (or, for a theme that cannot be read, in the bar).
fn writing(s: &mut App, theme: render::Theme, key: &str) {
    scene_online(s);
    s.set_theme(theme);
    s.text = rune::TextEdit::new(theme.sample());
    s.refresh();
    s.edit_region(key);
}

fn scene_write_receipt(s: &mut App) {
    writing(s, render::Theme::Receipt, "store");
}

fn scene_write_parchment(s: &mut App) {
    writing(s, render::Theme::Parchment, "body");
}

fn scene_write_diploma(s: &mut App) {
    writing(s, render::Theme::Diploma, "name");
}

fn scene_write_flight(s: &mut App) {
    writing(s, render::Theme::Flight, "from");
}

fn scene_write_banner(s: &mut App) {
    writing(s, render::Theme::Banner, "body");
    s.text = rune::TextEdit::new("lolol");
}

fn scene_write_wanted(s: &mut App) {
    writing(s, render::Theme::Wanted, "reward");
}

fn scene_online(s: &mut App) {
    scene_text(s);
    s.link = app::Link::Online(usb::NAME.into());
    s.battery = Some(87);
    s.info = usb::DeviceInfo { model: Some("A2Y".into()), firmware: Some("V1.06LY".into()), battery: Some(87), state: protocol::PrinterState::parse(&[0]) };
    s.status = voice::DETECTED.into();
}

/// The right column's Print section: density, copies and paper.
fn scene_print(s: &mut App) {
    scene_online(s);
    s.right_open = Some(RightSection::Print);
}

fn scene_printing(s: &mut App) {
    scene_online(s);
    s.fx_on = true;
    s.printing = app::Printing::Running { progress: 0.45 };
    s.status = voice::printing(0.45).into();
}

fn scene_ghost(s: &mut App) {
    s.drawer_open = false;
    s.fx_on = true;
}

/// The ghost looking toward the top-left, for checking that the eyes follow the pointer.
fn scene_look(s: &mut App) {
    scene_ghost_online(s);
    s.pointer_at = Some((120.0, 120.0));
}

fn scene_ghost_online(s: &mut App) {
    s.fx_on = true;
    s.link = app::Link::Online(usb::NAME.into());
    s.text = rune::TextEdit::new("");
}

/// No printer on the cable: the grey indicator and how to wake it.
fn scene_waiting(s: &mut App) {
    scene_text(s);
    s.link = app::Link::Offline;
    s.coach_at = Some(app::coach::HALF_WAY);
}

/// It was there and left: asleep, or unplugged.
fn scene_waiting_asleep(s: &mut App) {
    scene_waiting(s);
    s.went_away = true;
}

/// The step before: the cable just went in and the light blinks red.
fn scene_waiting_cable(s: &mut App) {
    scene_waiting(s);
    s.coach_at = Some(app::coach::CABLE_IN);
}

fn scene_done(s: &mut App) {
    scene_online(s);
    s.fx_on = true;
    s.printing = app::Printing::Done { at: 0.0 };
    s.press_at = Some(0.0);
}

fn scene_drag(s: &mut App) {
    scene_gallery(s);
    s.drag = Some(app::ThumbDrag { path: s.gallery.selected.clone().unwrap_or_default(), theme: None, travel: 120.0 });
    s.pointer = Some((1180.0, 640.0));
    s.over_stage = true;
}

fn scene_egg(s: &mut App) {
    scene_online(s);
    s.fx_on = true;
    s.egg_fire();
}

/// The printer is there, but the last print did not work out.
fn scene_error(s: &mut App) {
    scene_online(s);
    s.apply(usb::Event::Error("The printer is out of paper.".into()));
}

/// A folder of made-up pictures, so the gallery can be photographed without anyone's memes.
fn scene_gallery(s: &mut App) {
    use image::{Rgba, RgbaImage};
    let dir = std::env::temp_dir().join("tronic-scene-gallery");
    let _ = std::fs::create_dir_all(&dir);
    for i in 0..10u32 {
        let img = RgbaImage::from_fn(160, 160, |x, y| {
            let (fx, fy) = (x as f32 / 160.0, y as f32 / 160.0);
            let hue = (i as f32 * 0.11 + fx * 0.3) % 1.0;
            let ring = (((fx - 0.5).powi(2) + (fy - 0.5).powi(2)).sqrt() * (6.0 + i as f32)).sin() * 0.5 + 0.5;
            let v = (0.25 + 0.75 * ring) * (0.6 + 0.4 * fy);
            Rgba([(255.0 * v * (0.5 + 0.5 * hue)) as u8, (255.0 * v * (1.0 - hue)) as u8, (255.0 * v * (0.3 + 0.7 * fx)) as u8, 255])
        });
        let _ = img.save(dir.join(format!("meme-{i:02}.png")));
    }
    scene_online(s);
    s.switch_mode(app::Mode::Image);
    s.drawer_open = true;
    s.gallery.set_dir(dir.clone());
    s.gallery.auto = true;
    s.gallery.selected = Some(dir.join("meme-03.png"));
    s.gallery.favorites = vec![dir.join("meme-07.png"), dir.join("meme-02.png")];
    s.fx_on = true;
}

fn scene_qr(s: &mut App) {
    s.switch_mode(app::Mode::Codes);
    s.code_text = rune::TextEdit::new("https://github.com/dimer47/PocketPrinter5890");
}

fn scene_image(s: &mut App) {
    use image::{DynamicImage, Rgba, RgbaImage};
    let gradient = RgbaImage::from_fn(256, 160, |x, y| {
        let v = ((x as f32 / 255.0) * 200.0 + (y as f32 / 160.0) * 55.0) as u8;
        Rgba([v, v, v, 255])
    });
    s.switch_mode(app::Mode::Image);
    s.source = Some(render::Source::from_image("gradient.png", DynamicImage::ImageRgba8(gradient)));
}

fn scene_terminal(s: &mut App) {
    s.switch_mode(app::Mode::Terminal);
    s.drawer_open = true;
    s.term.live = true;
    let now = Instant::now();
    // The crate version, so the fake build never advertises a release we shipped without.
    for line in [
        "$ cargo build",
        concat!("   Compiling tronic-printer v", env!("CARGO_PKG_VERSION")),
        "warning: unused variable `x`",
        "    Finished `dev` profile in 3.2s",
    ] {
        s.term.push(line, now);
    }
}

fn main() {
    let _ = PROCESS_START.set(Instant::now());
    // The desktop finds the window's name and icon by this: it is the name of the `.desktop` file.
    #[cfg(target_os = "linux")]
    rune::set_app_id("tronic-printer-usb");
    // Only a real window has a frame to paint; headless snapshots skip it.
    if !std::env::args().any(|a| a.starts_with("--snap") || a.starts_with("--tree")) {
        chrome::dress_when_ready(TITLE);
    }
    let spec = AppSpec::<App> {
        scenes: &[("text", scene_text), ("divided", scene_divided), ("measures", scene_measures), ("polygon", scene_polygon), ("polygons", scene_polygons), ("measures-along", scene_measures_along), ("decoration", scene_decoration), ("lengthwise", scene_lengthwise), ("templates", scene_templates), ("code", scene_code), ("icons", scene_icons), ("emoji", scene_emoji), ("fonts", scene_fonts), ("shapes", scene_shapes), ("cell-menu", scene_cell_menu), ("photo", scene_photo), ("photo-panel", scene_photo_panel), ("app-settings", scene_app_settings), ("icon", scene_icon), ("label-lines", scene_label_lines), ("label-qr", scene_label_qr), ("online", scene_online), ("print", scene_print), ("gallery", scene_gallery), ("drag", scene_drag), ("printing", scene_printing), ("ghost", scene_ghost), ("ghost-online", scene_ghost_online), ("look", scene_look), ("waiting", scene_waiting), ("waiting-cable", scene_waiting_cable), ("waiting-asleep", scene_waiting_asleep), ("done", scene_done), ("egg", scene_egg), ("error", scene_error), ("qr", scene_qr), ("image", scene_image), ("terminal", scene_terminal), ("theme", scene_theme), ("receipt-icon", scene_receipt_icon), ("form", scene_form), ("butthurt", scene_butthurt), ("tweet", scene_tweet), ("fine", scene_fine), ("salad", scene_salad), ("write", scene_write), ("write-receipt", scene_write_receipt), ("write-parchment", scene_write_parchment), ("write-diploma", scene_write_diploma), ("write-flight", scene_write_flight), ("write-wanted", scene_write_wanted), ("write-banner", scene_write_banner)],
        min_size: Some((800.0, 560.0)),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new(TITLE, (1180.0, 820.0), App::default, ui::view)
    };
    // The compositor draws the frame, adding GPU effects at the view's effect slots.
    rune::App::new(spec).compositor(fx::Gfx::default()).run();
}

#[cfg(test)]
mod tests {
    use super::{profile_line, scene_error};
    use crate::app::{App, PrinterView};

    #[test]
    fn the_profiler_writes_one_line_of_whole_milliseconds() {
        // The line is `tp-profile: <phase>: <ms> ms`, a whole number of milliseconds, so a run can
        // be read with a grep and the numbers compared between passes.
        assert_eq!(profile_line("art", 0.0), "tp-profile: art: 0 ms");
        assert_eq!(profile_line("themes", 1.4), "tp-profile: themes: 1 ms");
        assert_eq!(profile_line("first-poll", 1165.0), "tp-profile: first-poll: 1165 ms");
        assert_eq!(profile_line("setup-done", 79.6), "tp-profile: setup-done: 80 ms", "rounded, not truncated");
        // Whole milliseconds, so the decimal point never appears between the phase and `ms`.
        let line = profile_line("thumbs", 3540.9);
        assert_eq!(line.matches(':').count(), 2, "{line}");
        assert!(line.ends_with(" ms") && !line.contains('.'), "{line}");
    }

    #[test]
    fn the_error_snapshot_shows_the_printer_there_with_its_reason() {
        let mut s = App::default();
        scene_error(&mut s);
        assert_eq!(s.printer_view(), PrinterView::Trouble("The printer is out of paper.".into()));
        assert_eq!(s.window_title(), "Tronic Printer USB · Something needs attention");
    }
}
