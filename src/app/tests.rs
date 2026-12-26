use super::*;

// The test module used to be inline in `app.rs`, where it saw the parent module's imports.
// `use super::*` only re-exports public items, so the private ones the tests reach for are
// imported here explicitly.
use std::path::PathBuf;
use std::time::Instant;

use rune::{ImageCache, KeyEvent, TextEdit};

use crate::gallery;
use crate::ipc::IpcMsg;
use crate::protocol::{self, Bitmap};
use crate::render::{self, Align, FontChoice, TextOpts, Theme};
use crate::settings;
use crate::term;
use crate::usb::{self, Cmd, DeviceInfo, Event};
use crate::voice;

    use std::sync::atomic::{AtomicUsize, Ordering};

    static PRESET_TEST_FILE: AtomicUsize = AtomicUsize::new(0);

    /// A preset file of our own, so a test never writes into the user's config folder.
    fn preset_app() -> (App, PathBuf) {
        let n = PRESET_TEST_FILE.fetch_add(1, Ordering::Relaxed);
        let file = std::env::temp_dir().join(format!("tronic-preset-app-test-{}-{}.txt", std::process::id(), n));
        let mut app = App { preset_file: Some(file.clone()), ..App::default() };
        app.presets.clear();
        (app, file)
    }

    #[test]
    fn a_saved_plain_ticket_is_reproduced_byte_for_byte_after_everything_changes() {
        let (mut app, file) = preset_app();
        app.text = TextEdit::new("deux lignes\nle héros");
        app.text_opts.px = 24.0;
        app.text_opts.font = FontChoice::Mono;
        app.text_opts.align = Align::Center;
        app.text_opts.invert = true;
        app.density = 2;
        app.copies = 3;
        app.space_after = 7;
        app.add_icon("star-fill");
        app.refresh();
        let before = app.composed.clone().expect("a Plain ticket");
        app.save_preset("jour");
        assert!(app.error.is_none());
        assert_eq!(app.presets().len(), 1);
        assert_eq!(app.presets()[0].name, "jour");

        app.text = TextEdit::new("autre chose");
        app.text_opts.px = 32.0;
        app.text_opts.font = FontChoice::Sans;
        app.text_opts.align = Align::Left;
        app.text_opts.invert = false;
        app.density = 0;
        app.copies = 1;
        app.space_after = 0;
        app.placements.clear();
        app.mode = Mode::Codes;
        app.refresh();
        assert_ne!(app.composed.clone().ok(), Some(before.clone()), "the state really moved on");

        app.apply_preset("jour");
        assert!(app.error.is_none());
        assert_eq!(app.composed.clone().expect("the preset ticket"), before, "the composed bitmap is identical");
        assert_eq!((app.density, app.copies, app.space_after), (2, 3, 7));
        assert_eq!((app.theme, app.mode), (Theme::Plain, Mode::Text));
        assert_eq!(app.placements.len(), 1);
        assert_eq!(app.placements[0].name, "star-fill");
        assert_eq!(app.text_opts.px, 24.0);
        assert_eq!(app.text_opts.font, FontChoice::Mono);
        assert_eq!(app.text_opts.align, Align::Center);
        assert!(app.text_opts.invert);

        // The saved name is on disk, so a new run can find it again.
        let reloaded = App { preset_file: Some(file.clone()), presets: settings::load_presets_from(&file), ..App::default() };
        assert_eq!(reloaded.presets().len(), 1, "the preset survives a restart");
        assert_eq!(reloaded.presets()[0].name, "jour");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn a_saved_themed_ticket_with_a_placement_is_reproduced_byte_for_byte() {
        let (mut app, file) = preset_app();
        app.set_theme(Theme::Receipt);
        *app.edit_for("store") = TextEdit::new("LE SHOP DES RÊVES");
        *app.edit_for("address") = TextEdit::new("12, rue du Café");
        app.add_icon("heart-fill");
        app.move_icon(0, 140, 90);
        app.refresh();
        let before = app.composed.clone().expect("a Receipt ticket with an icon");
        app.save_preset("recu");

        app.set_theme(Theme::Diner);
        app.placements.clear();
        app.refresh();
        assert_ne!(app.composed.clone().ok(), Some(before.clone()), "a different theme draws a different ticket");

        app.apply_preset("recu");
        assert_eq!(app.composed.clone().expect("the preset ticket"), before, "theme, fields and icon all came back");
        assert_eq!(app.theme, Theme::Receipt);
        assert_eq!(app.theme_edits.get("store").unwrap().display().0, "LE SHOP DES RÊVES");
        assert_eq!(app.theme_edits.get("address").unwrap().display().0, "12, rue du Café");
        assert_eq!(app.placements.len(), 1);
        assert_eq!((app.placements[0].name.as_str(), app.placements[0].x, app.placements[0].y), ("heart-fill", 164, 114));
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn two_presets_keep_their_own_theme_and_body() {
        let (mut app, file) = preset_app();
        app.text = TextEdit::new("premier ticket");
        app.save_preset("un");
        app.set_theme(Theme::Receipt);
        *app.edit_for("store") = TextEdit::new("MAGASIN");
        app.save_preset("deux");
        assert_eq!(app.presets().len(), 2);

        app.apply_preset("un");
        assert_eq!((app.theme, app.text.display().0), (Theme::Plain, "premier ticket".to_string()));
        app.apply_preset("deux");
        assert_eq!(app.theme, Theme::Receipt);
        assert_eq!(app.text.display().0, Theme::Receipt.sample());
        assert_eq!(app.theme_edits.get("store").unwrap().display().0, "MAGASIN");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn deleting_a_preset_removes_only_that_name() {
        let (mut app, file) = preset_app();
        app.save_preset("un");
        app.save_preset("deux");
        app.delete_preset("un");
        assert!(app.error.is_none());
        assert_eq!(app.presets().len(), 1);
        assert_eq!(app.presets()[0].name, "deux");
        let on_disk = settings::load_presets_from(&file);
        assert_eq!(on_disk.len(), 1, "the deletion was written out");
        assert_eq!(on_disk[0].name, "deux");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn bad_preset_names_are_reported_and_never_panic() {
        let (mut app, file) = preset_app();
        app.save_preset("   ");
        assert!(app.error.is_some(), "an empty name is refused");
        assert!(app.presets().is_empty());
        app.save_preset("a name with a\nnewline");
        assert!(app.error.is_some());
        assert!(app.presets().is_empty());
        app.save_preset("un");
        app.error = None;
        app.apply_preset("missing");
        assert!(app.error.is_some(), "an unknown name is refused");
        assert_eq!(app.presets().len(), 1, "and nothing was removed");
        app.error = None;
        app.delete_preset("missing");
        assert!(app.error.is_some());
        assert_eq!(app.presets().len(), 1);
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn an_empty_text_cannot_be_printed_even_when_connected() {
        let mut app = App { link: Link::Online("p".into()), ..App::default() };
        app.refresh();
        assert!(!app.can_print());
        app.text = TextEdit::new("hello");
        app.refresh();
        assert!(app.can_print());
    }

    #[test]
    fn an_empty_plain_ticket_is_a_blank_sheet_with_a_body_to_write_in() {
        let mut app = App::default();
        assert_eq!((app.mode, app.theme), (Mode::Text, Theme::Plain), "the startup state");
        let sheet = app.compose().expect("a blank sheet, not an error");
        assert!(sheet.height > render::TEETH, "the paper stands out of the slot");
        app.refresh();
        assert_eq!(app.composed.as_ref().unwrap().height, sheet.height, "the stage shows it");
        let body = app.regions.iter().find(|r| r.key == "line-0").expect("the sheet says where to write");
        assert_eq!((body.x0, body.x1), (0, protocol::WIDTH_DOTS), "the full width is writable");
        assert_eq!((body.y0, body.y1), (0, sheet.height), "and the whole sheet is");
        // Clicking the sheet starts its first line; one character brings the real rendering back.
        app.press_line(0, false, false);
        assert!(app.lines[0].text.focused);
        app.line_edit_mut(0).insert("A");
        app.refresh();
        assert!(!app.shows_blank_sheet() && app.composed.as_ref().unwrap().height < sheet.height);
        assert_eq!(app.text.display().0, "A", "the sheet's text follows its lines");
    }

    /// Count dots that turned black inside a pictogram-sized box: how we tell where an icon landed.
    fn added_ink(before: &Bitmap, after: &Bitmap, x: i32, y: i32) -> usize {
        let (x, y) = (x as usize, y as usize);
        let mut n = 0;
        for row in y..y + ICON_DOTS as usize {
            for col in x..x + ICON_DOTS as usize {
                if after.get(col, row) && !before.get(col, row) {
                    n += 1;
                }
            }
        }
        n
    }

    /// A Plain ticket tall enough for two 40-dot boxes at y = 24.
    fn tall_plain_app() -> App {
        let mut app = App::default();
        app.text = TextEdit::new("one\ntwo\nthree\nfour\nfive\nsix\nseven\neight");
        app
    }

    #[test]
    fn a_short_plain_ticket_still_receives_a_clamped_icon() {
        let mut app = App::default();
        app.text = TextEdit::new("hi");
        let bare = app.compose().expect("a one-line Plain ticket");
        assert!(bare.height < ICON_DEFAULT_Y as usize + ICON_DOTS as usize, "one line is shorter than the old skip threshold");
        app.add_icon("star-fill");
        let with = app.compose().expect("the icon composes on a short ticket");
        assert_eq!(with.height, bare.height, "clamping never adds a row");

        let x = ICON_DEFAULT_X.clamp(0, bare.width.saturating_sub(ICON_DOTS as usize) as i32);
        let y = ICON_DEFAULT_Y.min(bare.height.saturating_sub(ICON_DOTS as usize) as i32);
        assert!(y < ICON_DEFAULT_Y, "the box slid down onto the short paper instead of being dropped");
        assert!(added_ink(&bare, &with, x, y) > 0, "star ink landed at the clamped spot");
        assert!((x as usize + ICON_DOTS as usize) <= with.width, "the box stays on the paper horizontally");
        assert!((y as usize + ICON_DOTS as usize) <= with.height, "and vertically");

        // A body that is barely non-empty still keeps the icon on the paper.
        app.placements.clear();
        app.text = TextEdit::new("A");
        let bare_short = app.compose().unwrap();
        app.add_icon("star-fill");
        let with_short = app.compose().unwrap();
        let y_short = ICON_DEFAULT_Y.min(bare_short.height.saturating_sub(ICON_DOTS as usize) as i32);
        assert!(added_ink(&bare_short, &with_short, x, y_short) > 0, "still drawn on an even shorter body");
        assert!((y_short as usize + ICON_DOTS as usize) <= with_short.height, "box still on paper");
    }

    #[test]
    fn several_placements_are_all_drawn_over_a_pocket_ticket() {
        let mut app = tall_plain_app();
        let bare = app.compose().expect("a Plain ticket");
        assert!(bare.height >= ICON_DEFAULT_Y as usize + ICON_DOTS as usize, "the test paper is tall enough");
        app.add_icon("star-fill");
        app.add_icon("heart-fill");
        assert_eq!(app.placements.len(), 2, "there is no cap on how many may be pinned");
        app.move_icon(1, 176, 0); // 24 -> 200, well inside the 384-dot paper
        let with = app.compose().unwrap();
        assert_eq!(with.height, bare.height, "placements overwrite dots; they never add a row");
        assert!(added_ink(&bare, &with, ICON_DEFAULT_X, ICON_DEFAULT_Y) > 0, "the first icon is drawn");
        assert!(added_ink(&bare, &with, 200, ICON_DEFAULT_Y) > 0, "the second icon is drawn too");
        app.refresh();
        assert_eq!(app.composed.as_ref().unwrap(), &with, "the preview and the print carry both");
    }

    #[test]
    fn removing_one_placement_leaves_the_other_in_place() {
        let mut app = tall_plain_app();
        let bare = app.compose().unwrap();
        app.add_icon("star-fill");
        app.add_icon("heart-fill");
        app.move_icon(1, 176, 0);
        app.dirty = false;
        app.remove_icon(0);
        assert_eq!(app.placements.len(), 1);
        assert_eq!(app.placements[0].name, "heart-fill");
        assert!(app.dirty, "removing asks for a redraw");
        let with = app.compose().unwrap();
        assert_eq!(added_ink(&bare, &with, ICON_DEFAULT_X, ICON_DEFAULT_Y), 0, "the removed icon is gone");
        assert!(added_ink(&bare, &with, 200, ICON_DEFAULT_Y) > 0, "the other one stays");
    }

    #[test]
    fn removing_icons_keeps_the_highlight_on_a_survivor_and_clears_it_at_the_end() {
        let mut app = tall_plain_app();
        app.add_icon("star-fill");
        app.add_icon("heart-fill");
        assert_eq!(app.icon, "heart-fill");
        app.remove_icon(0);
        assert_eq!(app.icon, "heart-fill", "the survivor stays highlighted");
        app.remove_icon(0);
        assert!(app.icon.is_empty(), "nothing left to highlight");
    }

    #[test]
    fn moving_a_placement_moves_its_ink_and_clamps_to_the_paper() {
        let mut app = tall_plain_app();
        let bare = app.compose().unwrap();
        app.add_icon("star-fill");
        let start = app.compose().unwrap();
        assert!(added_ink(&bare, &start, ICON_DEFAULT_X, ICON_DEFAULT_Y) > 0);
        app.dirty = false;
        app.move_icon(0, 100, 0);
        let moved = app.compose().unwrap();
        assert_eq!(added_ink(&bare, &moved, ICON_DEFAULT_X, ICON_DEFAULT_Y), 0, "the old spot is clean again");
        assert!(added_ink(&bare, &moved, ICON_DEFAULT_X + 100, ICON_DEFAULT_Y) > 0, "the ink moved with it");
        assert!(app.dirty, "moving asks for a redraw");
        app.move_icon(0, 10_000, 0);
        assert_eq!(app.placements[0].x, protocol::WIDTH_DOTS as i32 - ICON_DOTS as i32, "x stops at the right edge");
        app.move_icon(0, -10_000, 0);
        assert_eq!(app.placements[0].x, 0, "x stops at the left edge");
        app.move_icon(0, 0, -10_000);
        assert_eq!(app.placements[0].y, 0, "y never goes above the paper");
    }

    #[test]
    fn a_drag_uses_absolute_pointer_travel_so_the_icon_stays_under_the_cursor() {
        let mut app = tall_plain_app();
        app.add_icon("star-fill");
        assert_eq!((app.placements[0].x, app.placements[0].y), (ICON_DEFAULT_X, ICON_DEFAULT_Y));
        app.dirty = false;
        app.begin_icon_drag(0, 0.0, 0.0);
        // Rune reports total travel since the press, so these frames repeat the whole 10/20/30
        // points. An incremental move would land at 24 + 10 + 20 + 30 = 84.
        for travel in [10.0_f32, 20.0, 30.0] {
            app.drag_icon_to(travel, travel, 1.0);
        }
        assert_eq!((app.placements[0].x, app.placements[0].y), (54, 54));
        assert!(app.dirty, "a move asks for a redraw");
        // The same travel again changes nothing: no fresh offset is added on each frame.
        app.drag_icon_to(30.0, 30.0, 1.0);
        assert_eq!((app.placements[0].x, app.placements[0].y), (54, 54));
        // Letting go ends the drag: later travel reports cannot move the icon or touch the app.
        app.end_icon_drag();
        app.dirty = false;
        app.drag_icon_to(100.0, 100.0, 1.0);
        assert_eq!((app.placements[0].x, app.placements[0].y), (54, 54));
        assert!(!app.dirty, "and nothing after the release touches the app");
    }

    #[test]
    fn an_icon_drag_turns_pointer_points_into_paper_dots_at_the_stage_fit() {
        let mut app = tall_plain_app();
        app.add_icon("star-fill");
        let fit = 0.87_f32;
        app.begin_icon_drag(0, 0.0, 0.0);
        for travel in [10.0_f32, 20.0, 30.0] {
            app.drag_icon_to(travel, 0.0, fit);
        }
        // 30 / 0.87 = 34.48..., so the box sits at 24 + 34, not 24 + 30.
        assert_eq!(app.placements[0].x, ICON_DEFAULT_X + (30.0_f32 / fit) as i32);
        assert_eq!(app.placements[0].x, 58);
        app.drag_icon_to(30.0, 0.0, fit);
        assert_eq!(app.placements[0].x, 58, "a repeated travel is still absolute");
        // A press that reports travel already under way subtracts it, so the icon does not jump.
        app.end_icon_drag();
        app.begin_icon_drag(0, 10.0, 0.0);
        app.drag_icon_to(20.0, 0.0, 1.0);
        assert_eq!(app.placements[0].x, 68, "only the travel since the press counts");
        // Clamped the same way as a programmatic move.
        app.drag_icon_to(10_000.0, -10_000.0, 1.0);
        assert_eq!(app.placements[0].x, protocol::WIDTH_DOTS as i32 - ICON_DOTS as i32);
        assert_eq!(app.placements[0].y, 0);
    }

    #[test]
    fn an_unknown_or_empty_name_adds_no_placement() {
        let mut app = tall_plain_app();
        let bare = app.compose().unwrap();
        app.dirty = false;
        app.add_icon("not-an-icon");
        app.add_icon("");
        assert!(app.placements.is_empty(), "only vendored names are pinned");
        assert!(app.icon.is_empty(), "and the chip stays empty");
        assert!(!app.dirty, "nothing changed, so there is nothing to redraw");
        assert_eq!(app.compose().unwrap(), bare, "the ticket is byte-for-byte the same");
    }

    #[test]
    fn a_themed_pocket_ticket_gets_the_placement_once_and_no_slot_is_fed() {
        let mut app = App::default();
        app.set_theme(Theme::Receipt);
        app.text = TextEdit::new("hello");
        let bare = app.compose().unwrap();
        app.add_icon("heart-fill");
        let with = app.compose().unwrap();
        assert!(bare.height >= ICON_DEFAULT_Y as usize + ICON_DOTS as usize, "the receipt is tall enough");
        assert_eq!(with.height, bare.height, "no free row is stacked under the frame");
        assert!(added_ink(&bare, &with, ICON_DEFAULT_X, ICON_DEFAULT_Y) > 0, "the pinned icon is drawn over the theme");
        assert!(!app.theme_fields().contains_key("_icon.receipt"), "the app no longer feeds the slot");
        app.refresh();
        assert_eq!(app.composed.as_ref().unwrap(), &with, "the preview matches the print");
    }

    #[test]
    fn theme_fields_carry_no_icon_slot_keys() {
        for theme in [Theme::Receipt, Theme::Coupon, Theme::Fridge] {
            let mut app = App::default();
            app.set_theme(theme);
            app.add_icon("heart-fill");
            let fields = app.theme_fields();
            assert!(
                fields.keys().all(|k| !k.starts_with("_icon")),
                "{:?} leaked an _icon key: {:?}",
                theme,
                fields.keys().filter(|k| k.starts_with("_icon")).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn placements_only_reach_pocket_text_tickets() {
        let mut app = App::default();
        app.add_icon("star-fill");
        let blank = app.compose().expect("a blank sheet");
        app.placements.clear();
        assert_eq!(app.compose().unwrap(), blank, "the blank sheet has no pictogram");

        app.add_icon("star-fill");
        app.code_text = TextEdit::new("https://example.com");
        app.mode = Mode::Codes;
        let code = app.compose().unwrap();
        app.placements.clear();
        assert_eq!(app.compose().unwrap(), code, "Codes has no pictogram");

        app.mode = Mode::Image;
        let image = app.compose().unwrap();
        app.add_icon("star-fill");
        assert_eq!(app.compose().unwrap(), image, "Image has no pictogram");
    }

    #[test]
    fn the_blank_plain_sheet_is_still_refused_at_print_time() {
        let (mut app, mut rx) = online_app();
        app.refresh();
        assert!(app.composed.is_ok(), "the blank sheet sits on the stage");
        app.print();
        assert_eq!(app.error.as_deref(), Some("nothing to print"));
        assert_eq!(app.printing, Printing::Idle);
        assert!(rx.try_recv().is_err(), "nothing was sent to the printer");
    }

    #[test]
    fn switching_mode_changes_what_is_composed() {
        let mut app = App::default();
        app.code_text = TextEdit::new("abc");
        app.mode = Mode::Codes;
        assert!(app.compose().is_ok());
        app.mode = Mode::Image;
        let sheet = app.compose().expect("no picture chosen: a blank sheet, not an error");
        assert!(sheet.height > render::TEETH, "the paper still stands out of the slot");
    }

    #[test]
    fn an_empty_code_is_a_blank_sheet_with_a_place_to_type_it() {
        let mut app = App { mode: Mode::Codes, ..App::default() };
        let sheet = app.compose().expect("a blank sheet, not an error");
        assert!(sheet.height > render::TEETH, "the paper stands out of the slot");
        app.refresh();
        assert_eq!(app.composed.as_ref().unwrap().height, sheet.height, "the stage shows it");
        let code = app.regions.iter().find(|r| r.key == "_code").expect("the sheet says where the code goes");
        assert_eq!((code.x0, code.x1), (0, protocol::WIDTH_DOTS), "the full width is the code box");
        assert_eq!((code.y0, code.y1), (0, sheet.height), "and the whole sheet is");
        // Clicking the sheet starts the code box; the first character turns it into the real code.
        app.edit_region("_code");
        assert_eq!(app.editing.as_deref(), Some("_code"));
        assert!(app.code_text.focused);
        app.code_text = TextEdit::new("A");
        app.refresh();
        assert_eq!(app.composed.as_ref().unwrap().height, render::code("A", app.code_opts).unwrap().height);
        assert_eq!(app.editing.as_deref(), Some("_code"), "the box stays up while the code is typed");
    }

    #[test]
    fn no_picture_is_a_blank_sheet_with_nothing_to_type_on() {
        let mut app = App { mode: Mode::Image, ..App::default() };
        let sheet = app.compose().expect("a blank sheet, not an error");
        assert!(sheet.height > render::TEETH, "the paper stands out of the slot");
        app.refresh();
        assert!(app.composed.is_ok(), "the stage shows it");
        assert!(app.regions.is_empty(), "the picture comes from the panel, not the paper");
    }

    #[test]
    fn an_empty_terminal_is_a_blank_sheet_with_nothing_to_type_on() {
        let mut app = App { mode: Mode::Terminal, ..App::default() };
        let sheet = app.compose().expect("a blank sheet, not an error");
        assert!(sheet.height > render::TEETH, "the paper stands out of the slot");
        app.refresh();
        assert!(app.composed.is_ok(), "the stage shows it");
        assert!(app.regions.is_empty(), "the lines arrive from the pipe, not the paper");
    }

    #[test]
    fn the_space_after_is_blank_rows_at_the_bottom_and_nothing_at_zero() {
        let content = render::text("hello", TextOpts::default()).unwrap();
        println!("a ticket is {} rows high; with 10 mm of blank paper below it, {} rows", content.height, with_space_after(content.clone(), 10).height);
        assert_eq!(with_space_after(content.clone(), 0), content, "0 mm changes nothing");
        let spaced = with_space_after(content.clone(), 10);
        assert_eq!(spaced.height, content.height + 10 * render::DOTS_PER_MM, "10 mm of paper below");
        assert_eq!(&spaced.data[..content.data.len()], &content.data[..], "the print itself is untouched");
        assert!(spaced.data[content.data.len()..].iter().all(|b| *b == 0), "and the rows below it are blank");
        let capped = with_space_after(content.clone(), 200);
        assert_eq!(capped.height, content.height + render::MAX_SPACE_MM as usize * render::DOTS_PER_MM, "more than the cap is cut to the cap");
    }

    #[test]
    fn the_saved_cap_on_the_blank_paper_is_the_printers_cap() {
        assert_eq!(settings::MAX_SPACE_MM, render::MAX_SPACE_MM, "the settings file cannot ask for more paper than the renderer");
    }

    #[test]
    fn text_and_codes_get_the_blank_paper_below_through_the_preview() {
        let composed = |space: u8, mode: Mode, body: &str| {
            let mut app = App { space_after: space, mode, ..App::default() };
            match mode {
                Mode::Text => app.text = TextEdit::new(body),
                Mode::Codes => app.code_text = TextEdit::new(body),
                _ => {}
            }
            app.refresh();
            app.composed.as_ref().expect("a ticket, not an error").clone()
        };
        for (mode, body) in [(Mode::Text, "hello"), (Mode::Codes, "https://example.com")] {
            let bare = composed(0, mode, body);
            let spaced = composed(10, mode, body);
            assert_eq!(spaced.height, bare.height + 10 * render::DOTS_PER_MM, "{mode:?}: 10 mm of blank paper below");
            let pad = 10 * render::DOTS_PER_MM * protocol::WIDTH_BYTES;
            assert_eq!(&spaced.data[..bare.data.len()], &bare.data[..], "{mode:?}: nothing else moves");
            assert!(spaced.data[bare.data.len()..].iter().all(|b| *b == 0), "{mode:?}: the rows below are blank paper");
            assert_eq!(spaced.data.len() - bare.data.len(), pad, "{mode:?}: and all of it is there");
        }
    }

    #[test]
    fn a_blank_sheet_is_never_padded() {
        for mode in [Mode::Text, Mode::Image, Mode::Codes, Mode::Terminal] {
            let mut app = App { space_after: 20, mode, ..App::default() };
            app.refresh();
            let sheet = app.compose().expect("a blank sheet, not an error");
            assert_eq!(app.composed.as_ref().unwrap().height, sheet.height, "{mode:?}: no job, no blank paper after it");
        }
    }

    #[test]
    fn the_blank_paper_below_a_print_is_sent_too() {
        let sent = |space: u8| {
            let (mut app, mut rx) = online_app();
            app.space_after = space;
            app.text = TextEdit::new("hello");
            app.refresh();
            app.print();
            let Ok(Cmd::Print(packets)) = rx.try_recv() else { panic!("a print") };
            packets.iter().map(Vec::len).sum::<usize>()
        };
        let bare = sent(0);
        let spaced = sent(10);
        assert!(spaced >= bare + 10 * render::DOTS_PER_MM * protocol::WIDTH_BYTES, "the blank rows reach the printer: {bare} then {spaced} bytes");
    }

    #[test]
    fn the_blank_sheets_of_the_other_tabs_are_still_refused_at_print_time() {
        for mode in [Mode::Image, Mode::Codes, Mode::Terminal] {
            let (mut app, mut rx) = online_app();
            app.mode = mode;
            app.refresh();
            assert!(app.composed.is_ok(), "{mode:?}: the sheet sits on the stage");
            assert!(!app.can_print(), "{mode:?}: the button is off");
            app.print();
            assert!(app.error.is_some(), "{mode:?}: the press says why");
            assert_eq!(app.printing, Printing::Idle, "{mode:?}: a refused print leaves the lifecycle alone");
            assert!(rx.try_recv().is_err(), "{mode:?}: nothing was sent to the printer");
        }
    }

    fn online_app() -> (App, tokio::sync::mpsc::UnboundedReceiver<Cmd>) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        (App { cmd: Some(tx), link: Link::Online("p".into()), ..App::default() }, rx)
    }

    #[test]
    fn review_mode_refuses_every_command_at_the_send_gate() {
        let (mut app, mut rx) = online_app();
        app.review_mode = true;
        for cmd in [Cmd::Refresh, Cmd::Print(vec![])] {
            assert!(!app.send(cmd), "the review gate refuses every command");
        }
        assert!(rx.try_recv().is_err(), "not one command reached the worker");
        assert!(app.error.as_deref().is_some_and(|e| e.contains("Review mode")), "{:?}", app.error);
        assert_eq!(app.status, REVIEW_STATUS);
    }

    #[test]
    fn review_mode_silences_every_printing_entry_point() {
        let (mut app, mut rx, dir) = gallery_app("review", true, true);
        app.review_mode = true;
        app.text = TextEdit::new("hello");
        app.refresh();
        let bitmap = app.composed.clone().expect("a real ticket: without the gate this would print");
        app.term.push("a line to print", Instant::now());
        write_png(&dir.join("new.png"));
        app.gallery.queue.push_back(dir.join("new.png"));

        app.print();
        assert!(app.press_at.is_none(), "even the button's press is not recorded");
        app.send_bitmap(&bitmap, 1, protocol::TEAR_OFF_DOTS, 0);
        app.flush_terminal(protocol::TEAR_OFF_DOTS);
        app.drain_gallery_queue();
        app.refresh_info();

        assert!(rx.try_recv().is_err(), "no Refresh or Print reached the worker");
        assert_eq!(app.printing, Printing::Idle, "no job was ever handed over");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn normal_mode_still_sends_a_print_job() {
        let (mut app, mut rx) = online_app();
        assert!(!app.review_mode, "the gate is off in a normal run");
        app.text = TextEdit::new("hello");
        app.refresh();
        app.print();
        assert!(matches!(rx.try_recv(), Ok(Cmd::Print(_))), "a normal click still prints");
        assert_eq!(app.printing, Printing::Sending);
    }

    #[test]
    fn review_mode_skips_the_persistence_closure() {
        let (mut app, _rx) = online_app();
        app.review_mode = true;
        let mut persisted = false;
        app.persist(|_| persisted = true);
        assert!(!persisted, "review mode never runs the write closure");

        app.review_mode = false;
        app.persist(|_| persisted = true);
        assert!(persisted, "a normal run still persists");
    }

    #[test]
    fn review_mode_changes_settings_in_memory_without_arming_the_watcher() {
        let _settings_guard = settings::SETTINGS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut app, _rx) = online_app();
        app.review_mode = true;
        let palette = app.palette;
        let fx = app.fx_on;
        let next = *crate::style::PaletteId::ALL.iter().find(|p| **p != palette).unwrap();
        app.set_palette(next);
        app.set_effects(!fx);
        app.set_auto_print(true);

        assert_ne!(app.palette, palette, "the palette still changes on screen");
        assert_ne!(app.fx_on, fx, "effects still change on screen");
        assert!(app.dirty, "the window is still repainted");
        assert!(!app.gallery.auto, "clicking auto-print never arms the watched folder in review mode");
    }

    #[test]
    fn review_banner_is_reaffirmed_but_keeps_a_later_real_error() {
        let (mut app, _rx) = online_app();
        app.review_mode = true;
        app.error = None;
        reaffirm_and_check(&mut app, Some(REVIEW_STATUS), "the banner is named at startup");

        // A bubble press clears `error` and can scramble `status`; poll reaffirms both.
        app.error = None;
        app.status = "something else".into();
        reaffirm_and_check(&mut app, Some(REVIEW_STATUS), "a cleared banner comes back");

        // A genuine error written afterwards must not be replaced by the mode line.
        app.error = Some("a real problem".into());
        reaffirm_and_check(&mut app, Some("a real problem"), "a later genuine error survives");

        app.review_mode = false;
        app.error = None;
        app.reaffirm_review_banner();
        assert!(app.error.is_none(), "a normal run leaves errors alone");
    }

    fn reaffirm_and_check(app: &mut App, expected: Option<&str>, why: &str) {
        app.reaffirm_review_banner();
        assert_eq!(app.error.as_deref(), expected, "{why}");
        assert_eq!(app.status, REVIEW_STATUS, "the footer still names the mode");
    }

    #[test]
    fn the_printer_shows_up_and_leaves_by_itself_and_its_info_goes_with_it() {
        let mut app = App::default();
        assert_eq!(app.printer_view(), PrinterView::Waiting);
        app.apply(Event::Connected(usb::NAME.into()));
        assert_eq!(app.printer_view(), PrinterView::Detected, "nobody pressed anything");
        assert_eq!(app.status, voice::DETECTED);
        app.apply(Event::Info(DeviceInfo { model: Some("A2Y".into()), battery: Some(98), ..DeviceInfo::default() }));
        assert_eq!((app.battery, app.info.model.as_deref()), (Some(98), Some("A2Y")));
        app.apply(Event::Disconnected);
        assert_eq!((app.battery, app.info.model.as_deref()), (None, None));
        assert_eq!(app.printer_view(), PrinterView::Waiting, "back to waiting by itself");
        assert!(app.error.is_none(), "a printer that is switched off is not an error");
        assert_eq!((app.waiting_title(), app.status.as_str()), (voice::went_away(), voice::went_away()), "it was there: it says it left");
        app.apply(Event::Connected(usb::NAME.into()));
        assert!(!app.went_away, "and forgets it once the printer is back");
    }

    #[test]
    fn a_failed_print_shows_its_reason_until_it_is_read_or_printed_over() {
        let (mut app, mut rx) = online_app();
        app.text = TextEdit::new("hello");
        app.refresh();
        app.print();
        assert_eq!(app.printer_view(), PrinterView::Printing(0.0));
        let why = "The printer is out of paper.";
        app.apply(Event::Error(why.into()));
        assert_eq!(app.printer_view(), PrinterView::Trouble(why.into()));
        app.dismiss_error();
        assert_eq!((app.printer_view(), app.error.as_deref()), (PrinterView::Detected, None));

        app.apply(Event::Error(why.into()));
        app.print();
        assert!(matches!(app.printer_view(), PrinterView::Printing(_)), "the next print puts it away");
        while rx.try_recv().is_ok() {}
        // Unplugged with an error up: grey again, whatever went wrong before.
        app.apply(Event::Disconnected);
        app.apply(Event::Error("The printer went away while printing.".into()));
        assert_eq!(app.printer_view(), PrinterView::Waiting);
        app.apply(Event::Connected(usb::NAME.into()));
        assert_eq!(app.printer_view(), PrinterView::Detected, "a fresh start");
    }

    #[test]
    fn a_print_that_died_with_the_cable_is_not_sent_again() {
        let (mut app, mut rx) = online_app();
        app.text = TextEdit::new("hello");
        app.refresh();
        app.print();
        assert!(matches!(rx.try_recv(), Ok(Cmd::Print(_))));
        app.apply(Event::Disconnected);
        app.apply(Event::Connected(usb::NAME.into()));
        app.tick_terminal(Instant::now());
        assert!(rx.try_recv().is_err(), "only the user prints it again");
    }

    #[test]
    fn a_one_shot_print_from_the_command_line_is_sent_and_answered() {
        let (mut app, mut rx) = online_app();
        let (reply, mut answer) = tokio::sync::oneshot::channel();
        app.handle_ipc(IpcMsg::Once { text: "\x1b[32mhello\x1b[0m\n".into(), force: false, reply }, Instant::now());
        assert!(answer.try_recv().unwrap().starts_with("OK"));
        assert!(matches!(rx.try_recv(), Ok(Cmd::Print(_))));
    }

    #[test]
    fn a_one_shot_print_is_refused_when_offline_busy_or_huge() {
        let ask = |app: &mut App, text: &str, force: bool| {
            let (reply, mut answer) = tokio::sync::oneshot::channel();
            app.handle_ipc(IpcMsg::Once { text: text.into(), force, reply }, Instant::now());
            answer.try_recv().unwrap()
        };
        let mut offline = App::default();
        assert_eq!(ask(&mut offline, "x", false), format!("ERR {}", usb::NOT_THERE));
        let (mut busy, _rx) = online_app();
        busy.printing = Printing::Sending;
        assert!(ask(&mut busy, "x", false).contains("busy"));
        let (mut app, _rx) = online_app();
        let long = "line\n".repeat(400);
        assert!(ask(&mut app, &long, false).contains("--force"));
        assert!(ask(&mut app, &long, true).starts_with("OK"));
    }

    #[test]
    fn a_print_is_refused_while_offline_and_nothing_is_queued() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut app = App { cmd: Some(tx), ..App::default() };
        app.text = TextEdit::new("hello");
        app.refresh();
        app.print();
        assert_eq!(app.printing, Printing::Idle, "a refused print leaves the lifecycle alone");
        assert!(rx.try_recv().is_err(), "offline: no job reaches the worker");
        assert!(app.error.as_deref() == Some(usb::NOT_THERE), "{:?}", app.error);
    }

    #[test]
    fn an_empty_ticket_is_refused_at_print_time_but_a_blank_form_still_prints() {
        let (mut app, mut rx) = online_app();
        app.set_theme(Theme::Receipt);
        app.text = TextEdit::new("");
        app.refresh();
        assert!(app.composed.is_ok(), "an emptied text box keeps the ticket on screen");
        app.print();
        assert_eq!(app.error.as_deref(), Some("nothing to print"));
        assert_eq!(app.printing, Printing::Idle, "a refused print leaves the lifecycle alone");
        assert!(rx.try_recv().is_err(), "an empty ticket sends no job");

        // A silly form prints blank: it is meant to be filled in by hand.
        let (mut form, mut rx) = online_app();
        form.set_theme(Theme::Complaint);
        form.text = TextEdit::new("");
        form.refresh();
        assert!(form.composed.is_ok());
        form.print();
        assert!(matches!(rx.try_recv(), Ok(Cmd::Print(_))), "a blank form prints");
        assert!(form.error.is_none(), "{:?}", form.error);
    }

    #[test]
    fn a_second_print_is_refused_while_one_is_sending_or_running() {
        let (mut app, mut rx) = online_app();
        app.text = TextEdit::new("hello");
        app.refresh();
        app.print();
        assert_eq!(app.printing, Printing::Sending);
        assert!(matches!(rx.try_recv(), Ok(Cmd::Print(_))), "the first job went out");
        app.print();
        assert_eq!(app.printing, Printing::Sending, "the refused press changed nothing");
        assert!(rx.try_recv().is_err(), "no second job queued");
        assert!(app.error.as_deref().is_some_and(|e| e.contains("busy")), "{:?}", app.error);

        app.apply(Event::Progress(0.4));
        assert_eq!(app.printing, Printing::Running { progress: 0.4 });
        app.error = None;
        app.print();
        assert!(rx.try_recv().is_err(), "still running: nothing queued either");
        assert!(app.error.as_deref().is_some_and(|e| e.contains("busy")));

        // The Terminal tab's Print goes through the same guard.
        app.mode = Mode::Terminal;
        app.term.push("line", Instant::now());
        app.error = None;
        app.print();
        assert!(rx.try_recv().is_err(), "a terminal print waits for the running job");
        assert!(app.error.as_deref().is_some_and(|e| e.contains("busy")));
    }

    #[test]
    fn a_press_on_feed_moves_the_paper_one_line_and_prints_nothing() {
        let (mut app, mut rx) = online_app();
        app.feed_line();
        let Ok(Cmd::Print(packets)) = rx.try_recv() else { panic!("a feed") };
        assert_eq!(packets, protocol::feed_only(24));
        assert_eq!(packets.iter().filter(|p| p.starts_with(&[0x1B, 0x4A])).count(), 1, "one advance");
        assert!(!packets.iter().any(|p| p.starts_with(&[0x1D, 0x76])), "and no picture");
        // Impatient presses do not pile up: the next one counts once this one is done.
        app.feed_line();
        app.apply(Event::Progress(0.5));
        app.feed_line();
        assert!(rx.try_recv().is_err(), "still moving");
        app.apply(Event::PrintDone);
        app.feed_line();
        assert!(rx.try_recv().is_ok() && rx.try_recv().is_err(), "one more line");
    }

    #[test]
    fn feed_sends_nothing_while_the_printer_is_awaited() {
        let (mut app, mut rx) = online_app();
        app.link = Link::Offline;
        assert!(!app.can_feed());
        app.feed_line();
        assert!(rx.try_recv().is_err());
        assert_eq!(app.printing, Printing::Idle);
    }

    #[test]
    fn the_demonstration_runs_only_while_the_printer_is_awaited() {
        let mut app = App { clock: 100.0, ..App::default() };
        assert_eq!(app.coach(), Some(coach::Coach::STILL), "no effects: one still picture");
        assert!(!app.coach_moves());
        app.fx_on = true;
        app.waiting_since = 100.0;
        assert!(app.coach_moves());
        assert_eq!(app.coach(), Some(coach::Coach::at(0.0)));
        assert!(app.tick_interval().is_some(), "it needs frames");
        app.coach_at = Some(coach::HALF_WAY);
        assert!(!app.coach_moves(), "held for a snapshot");
        assert_eq!(app.coach(), Some(coach::Coach::at(coach::HALF_WAY)));
        app.coach_at = None;
        app.apply(Event::Connected("p".into()));
        assert_eq!(app.coach(), None, "the finger leaves as soon as the printer is there");
        app.clock = 130.0;
        app.apply(Event::Disconnected);
        assert_eq!(app.coach(), Some(coach::Coach::at(0.0)), "and it starts over when it goes away");
    }

    #[test]
    fn a_print_walks_from_sending_to_running_to_done_with_the_clock_stamp() {
        let (mut app, mut rx) = online_app();
        app.text = TextEdit::new("hello");
        app.refresh();
        app.print();
        assert_eq!(app.printing, Printing::Sending);
        assert!(matches!(rx.try_recv(), Ok(Cmd::Print(_))));
        assert!(app.printing.is_busy());
        app.apply(Event::Progress(0.25));
        assert_eq!(app.printing, Printing::Running { progress: 0.25 });
        assert_eq!(app.printing.progress(), 0.25);
        app.clock = 9.5;
        app.apply(Event::PrintDone);
        assert_eq!(app.printing, Printing::Done { at: 9.5 });
        assert_eq!(app.printing.done_at(), Some(9.5));
        assert!(!app.printing.is_busy(), "the printer is free again");
    }

    #[test]
    fn a_print_that_fails_ends_in_failed() {
        let (mut app, _rx) = online_app();
        app.text = TextEdit::new("hello");
        app.refresh();
        app.print();
        app.clock = 4.0;
        app.apply(Event::Error("paper jam".into()));
        assert_eq!(app.printing, Printing::Failed { at: 4.0 });
        assert!(!app.printing.is_busy() && app.printing.done_at().is_none());
        // An error with no job running leaves the lifecycle alone.
        app.printing = Printing::Idle;
        app.apply(Event::Error("The printer does not answer.".into()));
        assert_eq!(app.printing, Printing::Idle, "and leaves the Print button available");
    }

    #[test]
    fn a_failed_print_does_not_block_the_next_one_once_online() {
        let (mut app, mut rx) = online_app();
        app.text = TextEdit::new("hello");
        app.refresh();
        app.print();
        assert!(matches!(rx.try_recv(), Ok(Cmd::Print(_))));
        app.apply(Event::Error("paper jam".into()));
        assert!(matches!(app.printing, Printing::Failed { .. }));
        assert!(app.can_print(), "a failure does not disable the button");
        app.print();
        assert_eq!(app.printing, Printing::Sending, "the next job goes out");
        assert!(matches!(rx.try_recv(), Ok(Cmd::Print(_))));
    }

    #[test]
    fn a_link_that_drops_mid_print_starts_idle_again_when_it_comes_back() {
        let (mut app, _rx) = online_app();
        app.text = TextEdit::new("hello");
        app.refresh();
        app.print();
        app.apply(Event::Disconnected);
        assert!(matches!(app.printing, Printing::Failed { .. }), "the job died with the link");
        app.apply(Event::Connected("p".into()));
        assert_eq!(app.printing, Printing::Idle, "a fresh link is a fresh start");
        assert!(app.can_print());
        // A finished job keeps its stamp: the effects still die down after it.
        app.printing = Printing::Done { at: 3.0 };
        app.apply(Event::Connected("p".into()));
        assert_eq!(app.printing, Printing::Done { at: 3.0 });
    }

    #[test]
    fn a_print_cannot_start_while_one_is_sending_or_running() {
        let (mut app, mut rx) = online_app();
        app.text = TextEdit::new("hello");
        app.refresh();
        app.print();
        assert_eq!(app.printing, Printing::Sending);
        assert!(matches!(rx.try_recv(), Ok(Cmd::Print(_))));
        assert!(!app.can_print(), "sending: the button is off");
        app.apply(Event::Progress(0.3));
        assert!(!app.can_print(), "running: still off");
        app.print();
        assert!(rx.try_recv().is_err(), "and nothing is queued behind the running job");
    }

    #[test]
    fn a_pocket_printer_still_prints_with_the_pocket_job() {
        let (mut app, mut rx) = online_app();
        app.mode = Mode::Image;
        app.source = Some(render::Source::from_image(
            "t",
            image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(64, 48, image::Rgba([90, 90, 90, 255]))),
        ));
        app.refresh();
        app.print();
        let Ok(Cmd::Print(job)) = rx.try_recv() else { panic!("a pocket print") };
        let bitmap = app.composed.as_ref().unwrap();
        let spaced = with_space_after(bitmap.trimmed(protocol::EDGE_DOTS), app.space_after);
        assert_eq!(job, protocol::job_with_feed(&spaced, app.density_level(), protocol::TEAR_OFF_DOTS));
    }

    #[test]
    fn live_lines_print_after_a_pause_and_only_once() {
        let (mut app, mut rx) = online_app();
        let t0 = Instant::now();
        app.handle_ipc(IpcMsg::Live(true), t0);
        app.handle_ipc(IpcMsg::Line("building…".into()), t0);
        assert!(app.tick_terminal(t0).is_some(), "too early: asks to be called again");
        assert!(rx.try_recv().is_err());
        app.tick_terminal(t0 + term::IDLE);
        assert!(matches!(rx.try_recv(), Ok(Cmd::Print(_))));
        app.printing = Printing::Idle;
        assert!(app.tick_terminal(t0 + term::IDLE * 2).is_none());
        assert!(rx.try_recv().is_err(), "nothing new, nothing printed");
    }

    fn feed_dots(job: &[Vec<u8>]) -> Option<u8> {
        job.iter().find(|c| c.len() == 3 && c[..2] == [0x1B, 0x4A]).map(|c| c[2])
    }

    #[test]
    fn live_batches_join_up_and_the_paper_advances_once_when_the_stream_ends() {
        let (mut app, mut rx) = online_app();
        let t0 = Instant::now();
        app.handle_ipc(IpcMsg::Live(true), t0);
        app.handle_ipc(IpcMsg::Line("one".into()), t0);
        app.tick_terminal(t0 + term::IDLE);
        let Ok(Cmd::Print(first)) = rx.try_recv() else { panic!("no batch") };
        assert_eq!(feed_dots(&first), None, "no white gap between batches");
        app.printing = Printing::Idle;

        app.handle_ipc(IpcMsg::Line("two".into()), t0 + term::IDLE);
        app.tick_terminal(t0 + term::IDLE * 3);
        let Ok(Cmd::Print(second)) = rx.try_recv() else { panic!("no second batch") };
        assert_eq!(feed_dots(&second), None);
        app.printing = Printing::Idle;

        app.handle_ipc(IpcMsg::Live(false), t0 + term::IDLE * 3);
        app.tick_terminal(t0 + term::IDLE * 4);
        let Ok(Cmd::Print(end)) = rx.try_recv() else { panic!("no closing feed") };
        assert_eq!(feed_dots(&end), Some(protocol::TEAR_OFF_DOTS), "one tear-off at the end");
        app.printing = Printing::Idle;
        app.tick_terminal(t0 + term::IDLE * 5);
        assert!(rx.try_recv().is_err(), "and only one");
    }

    #[test]
    fn live_terminal_opts_have_no_vertical_margin() {
        let app = App::default();
        assert_eq!(app.terminal_opts_tight().margin_y, 0.0, "a live batch must join the previous one");
        // Only the margin differs: the size and the monospace breaking stay put.
        assert_eq!(app.terminal_opts_tight(), TextOpts { margin_y: 0.0, ..app.terminal_opts() });
    }

    #[test]
    fn one_shot_terminal_opts_keep_their_margin() {
        let app = App::default();
        assert_eq!(app.terminal_opts().margin_y, 2.0, "a lone buffer gets its tear-off space");
    }

    #[test]
    fn a_tight_batch_stacks_its_lines_without_extra_blank_rows() {
        let app = App::default();
        let tall = render::text("WWWW\nWWWW\nWWWW", app.terminal_opts_tight()).unwrap();
        let one = render::text("WWWW", app.terminal_opts_tight()).unwrap();
        assert_eq!(tall.height, 3 * one.height, "no blank rows between lines or around the batch");
        // The regular opts of the same batch pay exactly the margin dots top and bottom.
        assert_eq!(
            render::text("WWWW\nWWWW\nWWWW", app.terminal_opts()).unwrap().height,
            tall.height + 4
        );
    }

    #[test]
    fn the_window_title_tells_what_the_printer_is_doing() {
        let mut app = App::default();
        assert_eq!(app.window_title(), "Tronic Printer USB · Waiting for the printer");
        app.link = Link::Online("p".into());
        app.battery = Some(87);
        assert_eq!(app.window_title(), "Tronic Printer USB · Tronic detected · 87%");
        app.printing = Printing::Running { progress: 0.426 };
        assert_eq!(app.window_title(), "Tronic Printer USB · Printing 43%");
        app.apply(Event::Error("The printer is out of paper.".into()));
        assert_eq!(app.window_title(), "Tronic Printer USB · Something needs attention");
    }

    #[test]
    fn the_flames_rise_with_the_job_die_down_after_it_and_stay_out_when_effects_are_off() {
        let mut app = App { fx_on: true, printing: Printing::Running { progress: 0.5 }, ..App::default() };
        assert!((app.flame() - 0.65).abs() < 1e-6);
        app.printing = Printing::Done { at: 10.0 };
        app.clock = 10.0;
        assert!(app.flame() > 0.5, "just after the job the flames are still up");
        app.clock = 11.0;
        assert_eq!(app.flame(), 0.0, "and a second later they are out");
        app.fx_on = false;
        app.printing = Printing::Sending;
        assert_eq!(app.flame(), 0.0, "no effects, no flames");
    }

    #[test]
    fn the_konami_flames_burn_then_fade_and_keep_the_view_ticking() {
        let mut app = App { fx_on: true, clock: 5.0, ..App::default() };
        app.egg_fire();
        assert_eq!(app.flame(), 1.0);
        assert_eq!(app.tick_interval(), Some(FRAME_MOVE), "flames follow the clock");
        app.clock = 5.0 + 3.7;
        assert!(app.flame() > 0.0 && app.flame() < 1.0, "fading out");
        app.clock = 5.0 + 4.5;
        assert_eq!(app.flame(), 0.0);
        assert!(app.boo_until.is_some_and(|t| app.clock > t));
    }

    #[test]
    fn each_thing_that_moves_gets_its_own_frame_rate_and_a_still_window_gets_none() {
        assert_eq!(frame_step(false, false, false, true, false), Some(FRAME_DRAG), "a hand on something: 120 a second");
        assert_eq!(frame_step(false, false, false, true, true), Some(FRAME_DRAG), "a drag outranks the bob beside it");
        assert_eq!(frame_step(true, false, false, false, false), Some(FRAME_MOVE), "the tagline coming up: 60");
        assert_eq!(frame_step(false, true, false, false, false), Some(FRAME_MOVE), "flames, smoke, a shake: 60");
        assert_eq!(frame_step(false, false, true, false, false), Some(FRAME_MOVE), "a line typing itself out: 60");
        assert_eq!(frame_step(false, false, false, false, true), Some(FRAME_MOVE), "the ghost bobbing beside a ticket: 60");
        assert_eq!(frame_step(false, false, false, false, false), None, "nothing moving: the window rests");
    }

    #[test]
    fn with_effects_off_the_line_still_rises_and_the_swing_still_settles_but_the_ghost_hangs_still() {
        let mut app = App { fx_on: false, ..App::default() };
        app.clock = 0.0;
        assert_eq!(app.tick_interval(), Some(FRAME_MOVE), "the line under the wordmark comes up anyway");
        app.clock = TAGLINE_RISE;
        assert_eq!(app.tick_interval(), None, "once it is out, nothing moves and the window sleeps");
        // A hand on the ghost is answered with the effects off too: the lean is a gesture, not a
        // decoration. It is also the only thing besides the line that wakes the window here.
        app.ghost_grab((100.0, 100.0));
        app.ghost_drag_to((160.0, 100.0));
        assert_eq!(app.tick_interval(), Some(FRAME_DRAG), "held by the hand: 120 a second");
        app.ghost_release();
        assert_eq!(app.tick_interval(), Some(FRAME_DRAG), "and the lean it left is still falling back");
        assert_eq!(app.tick_ghost_swing(10.0), None, "with the clock running on, it has settled");
        assert_eq!(app.tick_interval(), None, "settled: the window rests again");
        // The bob is an effect: off, the same ticket gets a ghost that hangs still, and no frames.
        assert!(ghost_bobs(true, true), "effects on beside a ticket: it floats");
        assert!(!ghost_bobs(app.fx_on, true), "effects off: no bob, so nothing to draw");
        assert_eq!(frame_step(false, false, false, false, ghost_bobs(app.fx_on, true)), None);
    }

    #[test]
    fn the_ghost_ticks_only_with_effects_on_and_says_boo_after_five_logo_taps() {
        let mut app = App::default();
        // Past the tagline's rise: the line coming up is the only thing that moves with FX off.
        app.clock = TAGLINE_RISE;
        assert_eq!(app.tick_interval(), None, "effects off: the view never ticks on its own");
        app.fx_on = true;
        // Awaited, the printer shows how it is switched on, and that moves.
        app.link = Link::Online("p".into());
        app.refresh();
        assert!(app.composed.is_ok(), "the blank sheet keeps the paper on the stage");
        assert_eq!(app.tick_interval(), None, "no preview picture without a window: nothing floats on its own");
        app.clock = 3.0;
        for _ in 0..4 {
            app.logo_tap();
        }
        assert_ne!(app.ghost_line(), "Boo!");
        app.logo_tap();
        assert_eq!(app.ghost_line(), "Boo!");
        app.clock = 7.0;
        assert_ne!(app.ghost_line(), "Boo!", "and the boo wears off");
    }

    #[test]
    fn the_ghost_drifts_round_the_ticket_only_with_effects_on_and_jumps_at_a_tap() {
        let mut app = App::default();
        assert_eq!(app.ghost_spot, 0, "it starts to the right of the ticket");
        assert!(!app.tick_ghost(10.0) && !app.tick_ghost(30.0), "effects off: it stays put");
        assert_eq!(app.ghost_spot, 0);
        app.fx_on = true;
        app.clock = 31.0;
        assert!(!app.tick_ghost(31.0), "the clock was noted while effects were off: nothing is overdue");
        app.clock = GHOST_MOVE + 31.0;
        assert!(app.tick_ghost(app.clock), "about every half minute it drifts");
        assert_eq!(app.ghost_spot, 1);
        app.clock += 1.0;
        app.ghost_poke();
        assert_eq!(app.ghost_spot, 2, "a tap sends it elsewhere at once");
        assert!(!app.tick_ghost(app.clock + 1.0), "and the drift waits its turn again");
        app.clock = app.ghost_moved_at + GHOST_MOVE;
        assert!(app.tick_ghost(app.clock));
        assert_eq!(app.ghost_spot, 3);
        app.clock = app.ghost_moved_at + GHOST_MOVE;
        assert!(app.tick_ghost(app.clock));
        assert_eq!(app.ghost_spot, 0, "and round again");
    }

    #[test]
    fn a_sideways_drag_leans_the_ghost_behind_the_hand_but_never_past_its_limit() {
        assert_eq!(swing_for(0.0), 0.0, "a hand that does not move it does not lean it");
        assert!(swing_for(20.0) < 0.0, "moving right trails the column left, behind the hand");
        assert!(swing_for(-20.0) > 0.0, "moving left trails it right");
        assert!(swing_for(3.0).abs() < swing_for(10.0).abs(), "a slow drag leans it less than a flick");
        assert_eq!(swing_for(10_000.0), -GHOST_SWING_MAX, "a flick stops at the limit");
        assert_eq!(swing_for(-10_000.0), GHOST_SWING_MAX);
    }

    #[test]
    fn the_lean_the_hand_gave_the_ghost_fades_away_after_it_lets_go() {
        let mut app = App { clock: 10.0, ..App::default() };
        app.ghost_grab((100.0, 100.0));
        app.ghost_drag_to((160.0, 100.0));
        assert_eq!(app.ghost_swing, -GHOST_SWING_MAX, "the quick step leans it hard, trailing left");
        assert_eq!(app.ghost_swing_at, 10.0, "the clock is noted when it was driven");
        app.ghost_release();
        assert_eq!(app.ghost_swing, -GHOST_SWING_MAX, "letting go keeps the lean rather than snapping");
        assert_eq!(app.tick_ghost_swing(10.0), Some(FRAME_DRAG), "it asks for the next frame, at the hand's own rate");
        assert_eq!(app.ghost_swing, -GHOST_SWING_MAX, "no time has passed, so it is no bigger and no smaller");
        assert_eq!(app.tick_ghost_swing(9.0), Some(FRAME_DRAG), "a clock that goes back does not grow it either");
        assert_eq!(app.ghost_swing, -GHOST_SWING_MAX);
        assert!(app.tick_ghost_swing(10.5).is_some(), "half a second on, it is still swaying");
        assert!(app.ghost_swing.abs() < GHOST_SWING_MAX && app.ghost_swing < 0.0, "and smaller, still trailing");
        assert_eq!(app.tick_ghost_swing(11.2), None, "a second later it has settled");
        assert_eq!((app.ghost_swing, app.tick_ghost_swing(12.0)), (0.0, None), "and stays still");
    }

    #[test]
    fn the_ghost_follows_the_hand_and_stays_where_it_is_let_go() {
        let mut app = App { fx_on: true, ..App::default() };
        app.dirty = false;
        assert_eq!((app.ghost_drag, app.ghost_at), (None, None), "it starts on its own spots");
        // A hand on the face does not move the ghost until the pointer moves, but the view is told.
        app.ghost_grab((24.0, 150.0));
        assert_eq!(app.ghost_drag, Some((24.0, 150.0)), "the place it stood at the press is kept");
        assert!(app.dirty, "grabbing it rebuilds the view");
        app.dirty = false;
        app.ghost_drag_to((300.0, 120.0));
        assert_eq!(app.ghost_at, Some((300.0, 120.0)), "the column follows the hand");
        assert!(app.dirty, "moving it rebuilds the view");
        app.dirty = false;
        app.ghost_release();
        assert_eq!(app.ghost_drag, None, "the hand is off");
        assert_eq!(app.ghost_at, Some((300.0, 120.0)), "letting go keeps it where it was put");
        assert!(app.dirty, "letting go rebuilds the view");
        app.dirty = false;
        // A hand that never grabbed it cannot move it.
        app.ghost_drag_to((10.0, 10.0));
        assert_eq!(app.ghost_at, Some((300.0, 120.0)), "nothing moves the ghost but a drag");
        assert!(!app.dirty);
        // The next automatic drift takes it back to its round, so a spot is never lost for good.
        app.clock = app.ghost_moved_at + GHOST_MOVE;
        assert!(app.tick_ghost(app.clock));
        assert_eq!(app.ghost_at, None, "the drift wins again");
    }

    #[test]
    fn the_tagline_rises_each_minute_and_the_ghost_line_prints_out_each_quarter_hour() {
        let mut app = App { fx_on: true, ..App::default() };
        assert_eq!(app.tagline_reveal(), 0.0, "at the minute's edge the line is still inside the printer");
        app.clock = TAGLINE_RISE + 0.05;
        assert_eq!(app.tagline_reveal(), 1.0, "a moment later it is out");
        app.clock = TAGLINE_TURN - 0.5;
        assert_eq!(app.tagline_reveal(), 1.0, "and it stays out for the rest of the minute");
        let first = app.tagline();
        app.clock = TAGLINE_TURN + 0.1;
        assert_ne!(app.tagline(), first, "the next minute brings another line");
        assert!(app.tagline_reveal() < 1.0, "which comes up from below in its turn");
        assert!(app.tick_tagline(app.clock) && !app.tick_tagline(app.clock), "the turn is noticed once");
        // The rise is the app's own face, not an effect: it keeps the window ticking with FX off,
        // then lets it rest until the next minute.
        app.fx_on = false;
        app.clock = 0.0;
        assert_eq!(app.tick_interval(), Some(FRAME_MOVE), "the line coming up keeps the window moving");
        app.clock = TAGLINE_RISE;
        assert_eq!(app.tick_interval(), None, "once it is out, the window rests");
        app.clock = TAGLINE_TURN + 0.2;
        assert_eq!(app.tick_interval(), Some(FRAME_MOVE), "and rises again the next minute");

        let mut ghost = App { fx_on: true, ..App::default() };
        ghost.refresh();
        assert!(!ghost.ghost_line_shown().1, "the first ghost line sits still");
        ghost.clock = GHOST_TURN + 0.2;
        assert!(ghost.ghost_line_shown().1, "a new ghost line prints itself out");
        ghost.clock = GHOST_TURN + 5.0;
        assert!(!ghost.ghost_line_shown().1, "then it stays there for fifteen minutes");
        ghost.ghost_poke();
        assert!(ghost.ghost_line_shown().1, "a tap starts another line at once");
    }

    #[test]
    fn a_new_tab_makes_the_ghost_explain_it() {
        let mut app = App { clock: 40.0, ..App::default() };
        let hints: std::collections::HashSet<&str> = Mode::ALL.iter().map(|m| voice::mode_hint(*m)).collect();
        assert!(!hints.contains(app.ghost_line()), "no switch yet: the window opens on a usual line");
        app.dirty = false;
        app.switch_mode(Mode::Terminal);
        assert_eq!(app.mode, Mode::Terminal);
        assert_eq!(app.ghost_line(), voice::mode_hint(Mode::Terminal), "the new tab says what it is for");
        assert_eq!(app.ghost_said_at, Some(40.0), "and the hint types out from the switch");
        assert!(app.dirty, "switching rebuilds the view");
    }

    #[test]
    fn the_hint_gives_way_to_the_tab_s_usual_lines_after_twelve_seconds() {
        let mut app = App { clock: 5.0, ..App::default() };
        app.switch_mode(Mode::Image);
        assert_eq!(app.ghost_line(), voice::mode_hint(Mode::Image));
        app.clock = 5.0 + GHOST_HINT - 1.0;
        assert_eq!(app.ghost_line(), voice::mode_hint(Mode::Image), "still explaining");
        app.clock = 5.0 + GHOST_HINT;
        let mood = app.ghost_mood();
        let pool: std::collections::HashSet<&str> = (0..120).map(|seed| voice::ghost(Mode::Image, mood, seed)).collect();
        assert!(pool.contains(app.ghost_line()), "now one of the Image tab's own lines");
    }

    #[test]
    fn pressing_the_tab_you_are_on_changes_nothing() {
        let mut app = App { clock: 30.0, ..App::default() };
        app.switch_mode(Mode::Codes);
        app.clock = 33.0;
        let (at, said) = (app.mode_at, app.ghost_said_at);
        app.switch_mode(Mode::Codes);
        assert_eq!(app.mode, Mode::Codes, "the mode stays");
        assert_eq!((app.mode_at, app.ghost_said_at), (at, said), "and the hint is not started over");
    }

    #[test]
    fn a_typed_line_keeps_its_last_frame() {
        let (shown, typing) = reveal("abc", 0.0);
        assert_eq!(shown, "");
        assert!(typing, "the cursor runs before the first character");
        let done = 3.0 / TYPE_CPS;
        let (shown, typing) = reveal("abc", done);
        assert_eq!(shown, "abc");
        assert!(typing, "one last frame shows the whole line with its cursor");
        assert!(!reveal("abc", done + 0.2).1, "then the cursor stops and the window can rest");
    }

    #[test]
    fn picking_a_theme_fills_an_empty_box_resets_the_form_and_changes_the_ticket() {
        let mut app = App::default();
        app.set_theme(Theme::Receipt);
        assert!(app.text.display().0.contains("Coffee"), "an empty box gets the example");
        let plain_h = render::text(&app.text.display().0, app.text_opts).unwrap().height;
        assert!(app.compose().unwrap().height > plain_h + 200);
        app.set_theme(Theme::Diner);
        assert_eq!(app.text.display().0, Theme::Diner.sample(), "an untouched example follows the theme");
        app.set_theme(Theme::Receipt);
        app.edit_for("store").replace_text("MY SHOP");
        assert_eq!(app.theme_fields().get("store").map(String::as_str), Some("MY SHOP"));
        app.text = TextEdit::new("Mine 1.00");
        app.set_theme(Theme::Diner);
        // The new rule: each theme shows its own example (or saved body), not text from another theme.
        assert_eq!(app.text.display().0, Theme::Diner.sample(), "a fresh theme shows its own sample");
        assert_eq!(app.theme_fields().get("place").map(String::as_str), Some(""), "the form starts empty");
        app.set_theme(Theme::Plain);
        // Plain always starts empty; "Mine 1.00" does not ride along.
        assert!(app.text.display().0.is_empty(), "Plain's body is blank");
    }

    #[test]
    fn a_theme_tile_clicked_picks_the_theme_and_pulled_onto_the_printer_prints_with_it() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut app = App { cmd: Some(tx), link: Link::Online("p".into()), ..App::default() };
        app.theme_drag_start(Theme::Fortune);
        app.drag_end(false);
        assert_eq!(app.theme, Theme::Fortune, "a click picks it");
        assert!(rx.try_recv().is_err(), "and prints nothing");
        app.theme_drag_start(Theme::Receipt);
        app.drag_move(80.0, 0.0);
        app.over_stage = true;
        app.drag_end(false);
        assert_eq!(app.theme, Theme::Receipt);
        assert!(matches!(rx.try_recv(), Ok(Cmd::Print(_))), "let go over the printer, it prints");
        app.printing = Printing::Idle;
        app.theme_drag_start(Theme::Diner);
        app.drag_move(80.0, 0.0);
        app.drag_end(false);
        assert_eq!(app.theme, Theme::Receipt, "let go anywhere else, nothing happens");
    }

    #[test]
    fn without_an_image_cache_there_are_no_gallery_pictures_and_no_ticking() {
        let mut app = App::default();
        assert!(app.tick_theme_thumbs().is_none());
        assert!(app.theme_thumbs.is_empty());
        assert!(app.icon_thumbs.is_empty(), "and no pictogram pictures either");
    }

    #[test]
    fn every_vendored_pictogram_gets_a_thumbnail() {
        let waker: rune::Waker = std::sync::Arc::new(|| {});
        let mut app = App { images: Some(ImageCache::new(waker)), ..App::default() };
        assert!(app.icon_thumbs.is_empty());
        app.make_icon_thumbs();
        assert_eq!(app.icon_thumbs.len(), render::svg::ICONS.len(), "one picture per vendored icon");
        for &(name, _) in render::svg::ICONS {
            assert!(app.icon_thumbs.contains_key(name), "{name} has a picture");
        }
        // Built once: a second call leaves the map alone.
        let before = app.icon_thumbs.len();
        app.make_icon_thumbs();
        assert_eq!(app.icon_thumbs.len(), before);
    }

    #[test]
    fn setting_then_clearing_the_icon_leaves_it_empty_and_touches_the_app() {
        let mut app = App::default();
        assert!(app.icon.is_empty());
        app.set_icon("heart-fill");
        assert_eq!(app.icon, "heart-fill");
        app.dirty = false;
        app.set_icon("");
        assert!(app.icon.is_empty(), "the pictogram was removed");
        assert!(app.dirty, "changing it asks for a redraw");
    }

    #[test]
    fn a_silly_form_can_be_shuffled_blanked_and_lose_its_closing_line() {
        let mut app = App::default();
        app.set_theme(Theme::Complaint);
        let first = app.compose().unwrap();
        app.shuffle_form();
        let shuffled = app.compose().unwrap();
        assert_ne!(shuffled, first, "other wording after a shuffle");
        app.closing_line = false;
        assert!(app.compose().unwrap().height < shuffled.height, "no closing line");
        app.blank_form();
        assert!(app.text.display().0.is_empty() && app.compose().is_ok(), "a blank sheet still prints");
        app.set_theme(Theme::Diner);
        assert_eq!(app.form_shuffle, 0);
    }

    #[test]
    fn writing_on_the_preview_edits_the_form_and_never_changes_what_is_printed() {
        let mut app = App::default();
        app.set_theme(Theme::Complaint);
        app.refresh();
        assert!(app.regions.iter().any(|r| r.key == "name"), "the form says where it can be written on");
        let clean = app.composed.clone().unwrap();
        app.edit_region("name");
        app.edit_for("name").replace_text("Alex");
        app.edit_for("name").focused = true;
        app.refresh();
        assert_eq!(app.editing.as_deref(), Some("name"));
        assert_ne!(app.composed.clone().unwrap(), clean, "the typed name is in the ticket");
        let with_name = app.composed.clone().unwrap();
        app.edit_region("body");
        assert!(!app.edit_for("name").focused && app.text.focused, "focus moves with the region");
        app.refresh();
        assert_eq!(app.composed.clone().unwrap(), with_name, "what prints is the real ticket, not the one with a blank part");
        app.stop_editing();
        assert!(app.editing.is_none() && !app.text.focused);
        app.set_theme(Theme::Receipt);
        app.refresh();
        assert!(!app.regions.is_empty() && app.editing.is_none());
    }

    #[test]
    fn writing_freezes_the_ticket_height_until_the_box_closes() {
        let mut app = App::default();
        app.set_theme(Theme::Complaint);
        app.text = TextEdit::new("A short complaint.");
        app.refresh();
        let before = app.ticket_height();
        assert!(before > render::TEETH as f32, "the preview has a ticket to lay out");
        app.edit_region("body");
        assert_eq!(app.edit_room, Some(before), "the box freezes the layout at the ticket it opened on");
        // A much longer message draws a taller ticket: the preview must not follow it while the
        // box is open, or the printer and the sheet's window would move on every keystroke.
        app.text = TextEdit::new("A long complaint, line after line.\n".repeat(20));
        app.refresh();
        assert_eq!(app.editing.as_deref(), Some("body"), "the box stays open");
        assert_eq!(app.ticket_height(), before, "the layout keeps the height it opened at");
        app.stop_editing();
        assert_eq!(app.edit_room, None, "closing the box drops the frozen height");
        app.refresh();
        assert!(app.ticket_height() > before, "the layout follows the grown ticket again");
    }

    #[test]
    fn another_theme_does_not_keep_a_frozen_height() {
        let mut app = App::default();
        app.set_theme(Theme::Complaint);
        app.refresh();
        app.edit_region("body");
        assert!(app.edit_room.is_some());
        app.set_theme(Theme::Receipt);
        assert!(app.edit_room.is_none() && app.editing.is_none(), "a new theme starts a new layout");
    }

    #[test]
    fn every_part_of_every_theme_can_be_written_on_in_the_preview_or_in_the_bar() {
        for theme in Theme::all() {
            // The label themes draw their fields only, never the text box: a tag has room for a
            // few short lines, so `body` is nowhere on the paper. Skip them here.
            // The plain sheet is written in its lines, in the settings column.
            if theme.target() == render::Target::Label || theme == Theme::Plain {
                continue;
            }
            let mut app = App::default();
            app.set_theme(theme);
            app.text = TextEdit::new("First text");
            app.refresh();
            let before = app.composed.clone().unwrap_or_else(|e| panic!("{}: {e}", theme.id()));
            let mut keys: Vec<&str> = vec!["body"];
            keys.extend(theme.fields().iter().map(|f| f.key));
            let unmapped = app.unmapped();
            for key in &keys {
                // A part is written on where it is drawn, or, when the theme cannot say where, in the bar.
                let on_paper = app.regions.iter().any(|r| r.key == *key);
                assert!(on_paper || unmapped.iter().any(|(k, _)| k == key), "{}: {key} has nowhere to be written", theme.id());
                assert!(!(on_paper && unmapped.iter().any(|(k, _)| k == key)), "{}: {key} is in both", theme.id());
                app.edit_region(key);
                assert_eq!(app.editing.as_deref(), Some(*key), "{}", theme.id());
                app.refresh();
                assert_eq!(app.editing.as_deref(), Some(*key), "{}: a refresh keeps the editing open", theme.id());
            }
            app.region_edit_mut("body").replace_text("Second text, a little longer");
            assert_eq!(app.text.display().0, "Second text, a little longer", "{}", theme.id());
            for f in theme.fields() {
                let want: *const TextEdit = app.theme_edits.get(f.key).unwrap_or_else(|| panic!("{}: no box for {}", theme.id(), f.key));
                let got: *const TextEdit = app.region_edit_mut(f.key);
                assert!(std::ptr::eq(want, got), "{}: field {} reaches its own box", theme.id(), f.key);
            }
            app.refresh();
            assert_ne!(app.composed.clone().unwrap(), before, "{}: what is typed changes the ticket", theme.id());
            app.stop_editing();
            assert!(app.editing.is_none(), "{}", theme.id());
        }
    }

    #[test]
    fn writing_on_the_preview_goes_with_the_text_tab_and_the_theme() {
        let mut app = App::default();
        app.set_theme(Theme::Receipt);
        app.refresh();
        assert!(app.regions.iter().any(|r| r.key == "store"), "a receipt says where its store name is");
        app.edit_region("store");
        app.mode = Mode::Codes;
        app.refresh();
        assert!(app.editing.is_none(), "leaving the Text tab ends the writing");
        assert!(!app.regions.iter().any(|r| r.key == "store"), "and drops the form's parts");
        assert!(app.regions.iter().all(|r| r.key == "_code"), "the blank Codes sheet has its own box");
        app.mode = Mode::Text;
        app.edit_region("body");
        app.set_theme(Theme::Fortune);
        assert!(app.editing.is_none(), "so does another theme");
    }

    #[test]
    fn each_field_keeps_its_own_value_when_another_is_written_next() {
        let mut app = App::default();
        app.set_theme(Theme::Receipt);
        app.edit_for("store").replace_text("MY SHOP");
        app.edit_for("address").replace_text("12 Rue du Pain");
        app.refresh();
        app.edit_for("date").replace_text("yesterday");
        let fields = app.theme_fields();
        assert_eq!(fields.get("store").map(String::as_str), Some("MY SHOP"));
        assert_eq!(fields.get("address").map(String::as_str), Some("12 Rue du Pain"));
        assert_eq!(fields.get("date").map(String::as_str), Some("yesterday"));
    }

    #[test]
    fn a_theme_swap_under_the_form_does_not_move_a_value_into_another_key() {
        // `reload_themes` puts another theme under the form without `set_theme` (it assigns
        // `self.theme` when a custom theme was edited or removed). Boxes are keyed, so the store
        // name cannot land in the first box of whatever theme comes back.
        let mut app = App::default();
        app.set_theme(Theme::Receipt);
        app.edit_for("store").replace_text("MY SHOP");
        app.theme = Theme::Diner;
        let fields = app.theme_fields();
        assert_eq!(fields.get("place").map(String::as_str), Some(""), "the new form starts empty");
        assert_eq!(fields.get("table").map(String::as_str), Some(""));
        assert!(!fields.values().any(|v| v == "MY SHOP"), "the value is in no field of the new theme");
        let kept = app.theme_edits.get("store").map(|e| e.display().0.clone()).unwrap_or_default();
        assert_eq!(kept, "MY SHOP", "it stayed on its own key");
        // The old key is not part of the new theme: asking for it starts nothing.
        app.edit_region("store");
        assert!(app.editing.is_none(), "a key the theme no longer has cannot be written on");
        assert!(!app.text.focused, "and it does not take over the text box");
    }

    #[test]
    fn a_new_theme_starts_with_empty_boxes() {
        let mut app = App::default();
        app.set_theme(Theme::Receipt);
        app.edit_for("store").replace_text("MY SHOP");
        app.edit_for("date").replace_text("yesterday");
        app.set_theme(Theme::Receipt);
        for f in Theme::Receipt.fields() {
            assert_eq!(app.theme_fields().get(f.key).map(String::as_str), Some(""), "{} starts empty", f.key);
        }
        assert!(app.theme_edits.values().all(|e| e.display().0.is_empty()), "no box keeps an old value");
    }

    #[test]
    fn a_part_the_theme_no_longer_has_does_not_write_into_the_body() {
        let mut app = App::default();
        app.set_theme(Theme::Receipt);
        app.refresh();
        app.text.replace_text("keep me");
        assert!(!app.regions.iter().any(|r| r.key == "gone"), "not on the paper");
        assert!(!app.unmapped().iter().any(|(k, _)| *k == "gone"), "not in the bar either");
        app.edit_region("gone");
        assert!(app.editing.is_none(), "a key no theme has starts no writing");
        assert!(!app.text.focused && app.text.display().0 == "keep me", "and leaves the body box alone");
    }

    #[test]
    fn an_unchanged_ticket_keeps_its_picture_and_an_idle_window_asks_for_no_redraw() {
        let mut app = App::default();
        // Past the tagline's rise: an idle window then asks for nothing.
        app.clock = TAGLINE_RISE;
        app.set_theme(Theme::Receipt);
        app.refresh();
        let first = app.shown.clone();
        assert!(first.is_some());
        app.touch();
        app.refresh();
        assert_eq!(app.shown, first);
        assert_eq!(app.tick_interval(), None);
    }

    /// `cargo test --release refresh_cost -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn refresh_cost() {
        for theme in [Theme::Plain, Theme::Receipt, Theme::Complaint, Theme::Parchment] {
            let mut app = App::default();
            app.set_theme(theme);
            app.refresh();
            let t = std::time::Instant::now();
            for i in 0..20 {
                app.text = TextEdit::new(format!("Line {i} of the text
and another one"));
                app.refresh();
            }
            println!("{}: {:.1} ms per refresh", theme.id(), t.elapsed().as_secs_f64() * 1000.0 / 20.0);
        }
    }

    #[test]
    fn ctrl_or_cmd_p_is_the_print_button() {
        use rune::{Key, Mods};
        let chord = |c: char, mods: Mods| KeyEvent { key: Key::Command(c), mods };
        let cmd = Mods { cmd: true, ..Mods::default() };
        assert!(App::is_print_shortcut(&chord('p', cmd)));
        assert!(App::is_print_shortcut(&chord('P', cmd)), "either case");
        assert!(!App::is_print_shortcut(&chord('p', Mods { cmd: true, shift: true, ..Mods::default() })), "Shift+Ctrl+P is not Print");
        assert!(!App::is_print_shortcut(&chord('o', cmd)));
        assert!(!App::is_print_shortcut(&KeyEvent { key: Key::Text("p".into()), mods: Mods::default() }), "typing p prints nothing");
        // It does what the button does: offline, the same refusal and no crash.
        let mut app = App::default();
        app.text = TextEdit::new("hello");
        app.refresh();
        assert!(app.key_shortcut(&chord('p', cmd)));
        assert!(app.press_at.is_some(), "the button's own press happened");
        assert!(!app.key_shortcut(&chord('x', cmd)));
    }

    #[test]
    fn drawer_fx_and_escape_controls_all_ask_for_a_redraw() {
        // `poll` rebuilds the view only when `dirty` is set, so a drawer control that just flips
        // the flag is a dead button: opening it changed nothing on screen.
        let mut app = App::default();
        app.dirty = false;
        app.toggle_drawer();
        assert!(app.drawer_open);
        assert!(app.dirty, "opening the drawer must mark the app dirty");
        app.dirty = false;
        app.toggle_drawer();
        assert!(!app.drawer_open);
        assert!(app.dirty, "closing it from the button must mark the app dirty too");

        app.toggle_drawer();
        assert!(app.drawer_open);
        app.dirty = false;
        let esc = KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() };
        assert!(app.key_shortcut(&esc), "Escape is the app's");
        assert!(!app.drawer_open);
        assert!(app.dirty, "Escape must mark the app dirty");

        // The FX switch in the top bar had the same dead-control shape.
        app.dirty = false;
        let fx = app.fx_on;
        app.set_effects_quiet(!fx);
        assert_eq!(app.fx_on, !fx);
        assert!(app.dirty, "flipping FX must mark the app dirty");
    }

    #[test]
    fn the_image_more_fold_is_closed_by_default_and_toggles() {
        let mut app = App::default();
        assert!(!app.image_more_open, "image_more_open starts false");
        app.toggle_image_more();
        assert!(app.image_more_open, "toggle_image_more opens it");
        assert!(app.dirty, "toggling image_more_open must mark the app dirty");
        app.dirty = false;
        app.toggle_image_more();
        assert!(!app.image_more_open, "toggle_image_more closes it");
        assert!(app.dirty, "closing it must mark the app dirty too");
    }

    #[test]
    fn the_right_drawer_defaults_to_theme_and_toggles_one_section_at_a_time() {
        let mut app = App::default();
        assert_eq!(app.right_open, Some(RightSection::Theme), "theme section starts open");

        app.dirty = false;
        app.toggle_right(RightSection::Print);
        assert_eq!(app.right_open, Some(RightSection::Print), "toggle selects Print");
        assert!(app.dirty, "toggling asks for a redraw");

        let mut app = App::default();
        app.right_open = Some(RightSection::Print);
        app.dirty = false;
        app.toggle_right(RightSection::Print);
        assert_eq!(app.right_open, None, "toggling the same section closes it");
        assert!(app.dirty, "closing asks for a redraw");
    }

    #[test]
    fn surprise_me_fills_the_text_box_and_picks_a_fitting_font() {
        let mut app = App::default();
        for _ in 0..24 {
            app.surprise_me();
            assert!(!app.text.display().0.trim().is_empty());
            assert_eq!(app.mode, Mode::Text);
        }
    }

    #[test]
    fn finishing_a_print_and_an_error_stamp_the_clock_for_the_effects() {
        let mut app = App { clock: 12.5, printing: Printing::Running { progress: 0.5 }, ..App::default() };
        app.apply(Event::PrintDone);
        assert_eq!(app.printing.done_at(), Some(12.5));
        app.apply(Event::Error("the printer went away".into()));
        assert_eq!(app.error_at, Some(12.5));
        app.clock = 20.0;
        app.print();
        assert_eq!(app.press_at, Some(20.0));
    }

    fn write_png(path: &std::path::Path) {
        image::RgbaImage::from_pixel(24, 16, image::Rgba([20, 20, 20, 255])).save(path).unwrap();
    }

    /// PNG bytes in memory, the shape a clipboard paste hands us.
    fn png_bytes(image: &image::DynamicImage) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn gallery_settings_are_saved_and_reach_the_gallery() {
        let _settings_guard = settings::SETTINGS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(gallery::DEFAULT_LIMIT, settings::DEFAULT_GALLERY_LIMIT, "the two defaults agree");
        assert_eq!(gallery::MAX_LIMIT, settings::MAX_GALLERY_LIMIT, "the two ceilings agree");

        let original = settings::load();
        let mut app = App::default();
        assert_eq!(app.gallery_limit, original.gallery_limit, "loaded from settings");
        assert_eq!(app.group_by_date, original.group_by_date);
        assert_eq!(app.gallery.limit, original.gallery_limit, "and pushed into the gallery");
        assert_eq!(app.gallery.group_by_date, original.group_by_date);

        app.set_gallery_limit(120);
        assert_eq!(app.gallery_limit, 120);
        assert_eq!(app.gallery.limit, 120);
        assert_eq!(settings::load().gallery_limit, 120, "persisted");

        app.set_gallery_limit(10_000);
        assert_eq!(app.gallery.limit, settings::MAX_GALLERY_LIMIT, "the ceiling is respected");
        assert_eq!(settings::load().gallery_limit, settings::MAX_GALLERY_LIMIT);

        app.set_group_by_date(false);
        assert!(!app.group_by_date);
        assert!(!app.gallery.group_by_date);
        assert!(!settings::load().group_by_date, "persisted");

        settings::save(&original);
    }

    fn gallery_app(tag: &str, auto: bool, online: bool) -> (App, tokio::sync::mpsc::UnboundedReceiver<Cmd>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("tronic-app-gallery-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let mut app = App { cmd: Some(tx), link: if online { Link::Online("p".into()) } else { Link::Offline }, ..App::default() };
        app.gallery.set_dir(dir.clone());
        app.gallery.auto = auto;
        (app, rx, dir)
    }

    #[test]
    fn a_picture_dropped_in_the_watched_folder_prints_by_itself_once_it_has_settled() {
        let (mut app, mut rx, dir) = gallery_app("auto", true, true);
        write_png(&dir.join("old.png"));
        let t0 = Instant::now();
        app.tick_gallery(t0);
        write_png(&dir.join("new.png"));
        app.tick_gallery(t0 + gallery::SCAN_EVERY);
        assert!(rx.try_recv().is_err(), "first sight: not printed yet, it may still be copying");
        app.tick_gallery(t0 + gallery::SCAN_EVERY * 2);
        let Ok(Cmd::Print(job)) = rx.try_recv() else { panic!("the new picture was not printed") };
        assert!(job.len() > 4);
        assert_eq!(app.gallery.auto_printed, 1);
        assert_eq!(app.source.as_ref().map(|s| s.name.as_str()), Some("new.png"));
        assert_eq!(app.mode, Mode::Image);
        assert!(rx.try_recv().is_err(), "and the old one never printed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn arrivals_wait_for_a_free_connected_printer_and_never_print_with_the_watcher_off() {
        let (mut app, mut rx, dir) = gallery_app("wait", true, false);
        let t0 = Instant::now();
        app.tick_gallery(t0);
        write_png(&dir.join("a.png"));
        app.tick_gallery(t0 + gallery::SCAN_EVERY);
        app.tick_gallery(t0 + gallery::SCAN_EVERY * 2);
        assert_eq!(app.gallery.queue.len(), 1, "queued while the printer is offline");
        assert!(rx.try_recv().is_err());
        app.link = Link::Online("p".into());
        app.printing = Printing::Sending;
        app.tick_gallery(t0 + gallery::SCAN_EVERY * 3);
        assert!(rx.try_recv().is_err(), "and while it is busy");
        app.printing = Printing::Idle;
        app.tick_gallery(t0 + gallery::SCAN_EVERY * 4);
        assert!(matches!(rx.try_recv(), Ok(Cmd::Print(_))));
        assert!(app.gallery.queue.is_empty());

        let (mut quiet, mut rx2, dir2) = gallery_app("quiet", false, true);
        quiet.tick_gallery(t0);
        write_png(&dir2.join("b.png"));
        quiet.tick_gallery(t0 + gallery::SCAN_EVERY);
        quiet.tick_gallery(t0 + gallery::SCAN_EVERY * 2);
        assert!(rx2.try_recv().is_err(), "the watcher is off: the folder is left alone");
        assert_eq!(quiet.gallery.entries.len(), 1, "but the gallery still lists it");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[test]
    fn switching_the_watcher_off_forgets_what_was_waiting() {
        let _settings_guard = settings::SETTINGS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut app, _rx, dir) = gallery_app("off", true, false);
        app.gallery.queue.push_back(dir.join("x.png"));
        app.gallery.auto_printed = 3;
        app.set_auto_print(false);
        assert!(app.gallery.queue.is_empty() && app.gallery.auto_printed == 0 && !app.gallery.auto);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_dropped_picture_is_shown_ready_to_print_never_printed_by_itself() {
        let (mut app, mut rx, dir) = gallery_app("drop", false, false);
        let pic = dir.join("dropped.png");
        write_png(&pic);
        app.drop_files(&[dir.join("notes.txt"), pic.clone()]);
        assert_eq!(app.mode, Mode::Image);
        assert_eq!(app.source.as_ref().map(|s| s.name.as_str()), Some("dropped.png"));
        assert!(rx.try_recv().is_err(), "a drop only shows the picture");

        app.drop_files(&[dir.join("only.txt")]);
        assert!(app.error.as_deref().is_some_and(|e| e.contains("not a picture")));

        app.link = Link::Online("p".into());
        app.drop_files(&[pic]);
        assert!(rx.try_recv().is_err(), "even connected, a drop waits for Print");
        assert_eq!(app.source.as_ref().map(|s| s.name.as_str()), Some("dropped.png"));
        assert!(app.status.contains("Print"), "the status says what to do next: {}", app.status);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn flames_burn_while_printing_then_give_way_to_smoke_that_clears() {
        let mut app = App { fx_on: true, printing: Printing::Running { progress: 0.5 }, clock: 10.0, ..App::default() };
        assert!(app.flame() > 0.5 && app.smoke() > 0.0 && app.smoke() < 0.5, "printing: flames and a light haze");
        app.printing = Printing::Done { at: 10.0 };
        app.clock = 10.5;
        assert!(app.flame() > 0.0 && app.smoke() > 0.4, "just finished: the flames are dying and smoke is rising");
        app.clock = 12.0;
        assert_eq!(app.flame(), 0.0);
        assert!(app.smoke() > 0.7, "later: no flames, only smoke");
        app.clock = 15.5;
        assert!(app.smoke() > 0.0 && app.smoke() < 0.15, "the smoke is nearly gone");
        app.clock = 16.5;
        assert_eq!(app.smoke(), 0.0);
        app.composed = Ok(Bitmap::blank(5));
        app.link = Link::Online("p".into());
        assert_eq!(app.tick_interval(), None, "and the window rests again (with a ticket on the paper)");
        app.fx_on = false;
        app.clock = 11.5;
        assert_eq!(app.smoke(), 0.0, "no effects, no smoke");
    }

    #[test]
    fn moving_a_slider_does_not_rescale_the_picture_again() {
        let mut app = App::default();
        app.source = Some(render::Source::from_image("t", image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(64, 48, image::Rgba([90, 90, 90, 255])))));
        app.mode = Mode::Image;
        app.refresh();
        let first = app.prepared.as_ref().map(|(_, _, _, _, p)| p.identity());
        assert!(first.is_some());
        app.pic_opts.brightness = 0.4;
        app.pic_opts.contrast = -0.3;
        app.refresh();
        assert_eq!(app.prepared.as_ref().map(|(_, _, _, _, p)| p.identity()), first, "same scaled picture: only the tone changed");
        app.pic_opts.rotate = 1;
        app.refresh();
        assert_ne!(app.prepared.as_ref().map(|(_, _, _, _, p)| p.identity()), first, "a rotation needs a new one");
    }

    #[test]
    fn pasting_a_png_shows_it_on_the_image_tab_and_draws_a_picture() {
        let img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(64, 48, image::Rgba([30, 60, 90, 255])));
        let png = png_bytes(&img);
        let mut app = App::default();
        app.paste_picture(&png);
        let source = app.source.as_ref().expect("the pasted picture is kept");
        assert_eq!(source.name, "Clipboard");
        assert_eq!(app.mode, Mode::Image);
        assert_eq!(app.error, None);
        let bitmap = app.compose().expect("a picture draws");
        assert_eq!(bitmap.width, protocol::WIDTH_DOTS);
        assert!(bitmap.height > 0);
    }

    #[test]
    fn a_bad_paste_reports_an_error_and_keeps_the_old_picture() {
        let old = render::Source::from_image("old", image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(64, 48, image::Rgba([255, 255, 255, 255]))));
        let id = old.id;
        let mut app = App { source: Some(old), ..App::default() };
        app.paste_picture(b"not a png at all");
        assert!(app.error.is_some(), "the failure is shown");
        assert_eq!(app.source.as_ref().map(|s| s.id), Some(id), "the earlier picture is untouched");
        assert_eq!(app.mode, Mode::Text, "and we stay on the same tab");
    }

    /// A white sheet dithers to no ink, so any ink in the bitmap comes from the pictogram.
    fn blank_picture() -> render::Source {
        render::Source::from_image("t", image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(64, 48, image::Rgba([255, 255, 255, 255]))))
    }

    #[test]
    fn a_pictogram_lands_on_a_pocket_picture_in_both_compose_and_refresh() {
        let mut plain = App { mode: Mode::Image, source: Some(blank_picture()), ..App::default() };
        let composed_plain = plain.compose().expect("a picture draws");
        plain.refresh();
        let refreshed_plain = plain.composed.clone().expect("a picture draws");
        let mut marked = App { mode: Mode::Image, source: Some(blank_picture()), ..App::default() };
        marked.add_icon("star-fill");
        assert_ne!(marked.compose().expect("a picture draws"), composed_plain, "compose carries the pictogram");
        marked.refresh();
        assert_ne!(marked.composed.expect("a picture draws"), refreshed_plain, "refresh and print carry it too");
    }

    #[test]
    fn a_short_press_on_a_thumbnail_picks_it_and_a_pull_onto_the_preview_shows_it() {
        let (mut app, mut rx, dir) = gallery_app("dnd", false, true);
        let pic = dir.join("dog.png");
        write_png(&pic);

        app.drag_start(pic.clone());
        app.drag_move(1.0, 2.0);
        app.drag_end(false);
        assert_eq!(app.gallery.selected.as_deref(), Some(pic.as_path()), "a click picks it");
        assert!(rx.try_recv().is_err(), "and does not print");

        app.drag_start(pic.clone());
        app.drag_move(120.0, 40.0);
        app.over_stage = false;
        app.drag_end(false);
        assert!(rx.try_recv().is_err(), "let go away from the printer: nothing happens");

        app.drag_start(pic.clone());
        app.drag_move(300.0, 10.0);
        app.over_stage = true;
        app.drag_end(true);
        assert!(rx.try_recv().is_err(), "a cancelled drag (Escape) prints nothing");

        app.drag_start(pic.clone());
        app.drag_move(300.0, 10.0);
        app.over_stage = true;
        app.drag_end(false);
        assert!(rx.try_recv().is_err(), "let go over the printer: it is shown, not printed");
        assert_eq!(app.source.as_ref().map(|s| s.name.as_str()), Some("dog.png"));
        assert!(app.status.contains("Print"), "the status says what to do next: {}", app.status);
        assert!(app.drag.is_none() && !app.over_stage && app.pointer.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn printing_repeats_the_job_for_each_copy() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut app = App { cmd: Some(tx), link: Link::Online("p".into()), copies: 3, ..App::default() };
        app.text = TextEdit::new("hi");
        app.refresh();
        app.print();
        let Some(Cmd::Print(job)) = rx.try_recv().ok() else { panic!("no job sent") };
        let activations = job.iter().filter(|c| c.as_slice() == [0x10, 0xFF, 0xF1, 0x03]).count();
        assert_eq!(activations, 3);
        assert!(app.printing.is_busy());
    }

    #[test]
    fn cropped_preview_keeps_clickable_regions() {
        let mut app = App::default();
        app.text = TextEdit::new("line\n".repeat(400));
        app.refresh();
        println!("CROPTEST height={} cropped={} crop={} regions={}", app.composed.as_ref().unwrap().height, app.preview_cropped, app.preview_crop, app.regions.len());
        assert!(app.preview_cropped, "long ticket is cropped for the preview");
        assert!(!app.regions.is_empty(), "cropped tail still has in-place regions");
        for r in &app.regions {
            assert!(r.y1 <= 8000, "region outside the visible tail: {r:?}");
        }
    }

    #[test]
    fn each_theme_keeps_its_own_body_and_nothing_rides_along() {
        let mut app = App::default();
        app.set_theme(Theme::Receipt);
        app.text.replace_text("Coffee 2.50\nCroissant 1.80");
        app.refresh();
        app.set_theme(Theme::Wanted);
        assert_eq!(
            app.text.display().0,
            Theme::Wanted.sample(),
            "Wanted shows its own example, not the receipt's list"
        );
        app.set_theme(Theme::Receipt);
        assert_eq!(
            app.text.display().0,
            "Coffee 2.50\nCroissant 1.80",
            "the receipt keeps what was written on it"
        );
        app.set_theme(Theme::Plain);
        assert_eq!(app.text.display().0, "", "Plain's body is its sample");
    }

    #[test]
    fn reset_writing_closes_the_box_clears_the_form_and_restores_the_sample() {
        let mut app = App::default();
        app.set_theme(Theme::Receipt);
        app.edit_for("store").replace_text("MY SHOP");
        app.text.replace_text("Coffee 2.50");
        app.edit_region("body");
        assert_eq!(app.editing.as_deref(), Some("body"), "a box is open");
        app.reset_writing();
        assert!(app.editing.is_none(), "the open box is closed");
        assert!(app.theme_edits.is_empty(), "every field's box is cleared");
        assert!(
            app.theme_bodies.get(Theme::Receipt.id()).is_none(),
            "nothing is left on this theme"
        );
        assert_eq!(
            app.text.display().0,
            Theme::Receipt.sample(),
            "the body is the theme's example again"
        );
        assert!(app.dirty, "the reset asks for a redraw");
    }

    /// Compose a Plain ticket with a fixed body and the given text settings. No printer is
    /// connected and `space_after` stays at zero, so `composed` is exactly the text bitmap — the
    /// same one the print path sends (see `refresh`, which reads it from the themed drawing).
    fn plain_ticket(body: &str, opts: TextOpts) -> Bitmap {
        let mut app = App::default();
        app.text = TextEdit::new(body);
        app.text_opts = opts;
        app.refresh();
        app.composed.expect("a Plain ticket composes")
    }

    #[test]
    fn text_options_change_the_composed_ticket() {
        const BODY: &str = "Hello, ticket!";
        let base = TextOpts::default(); // px 32, Sans, Left, invert false
        let baseline = plain_ticket(BODY, base);

        // px 32 -> 48 grows the glyphs, so the composed ticket is taller.
        let big = plain_ticket(BODY, TextOpts { px: 48.0, ..base });
        assert!(big.height > baseline.height, "px 48 makes the ticket taller than px 32 ({} > {})", big.height, baseline.height);

        // Sans -> Mono redraws the same words with different pixels.
        let mono = plain_ticket(BODY, TextOpts { font: FontChoice::Mono, ..base });
        assert_ne!(mono.data, baseline.data, "a different font draws a different bitmap");

        // invert swaps ink and paper: every used pixel is complemented, in both halves.
        let inverted = plain_ticket(BODY, TextOpts { invert: true, ..base });
        assert_eq!((inverted.width, inverted.height), (baseline.width, baseline.height));
        for y in 0..baseline.height {
            for x in 0..baseline.width {
                assert_eq!(inverted.get(x, y), !baseline.get(x, y), "invert swaps pixel ({x},{y})");
            }
        }
        let dark = |b: &Bitmap| b.data.iter().map(|byte| byte.count_ones() as usize).sum::<usize>();
        let dark_above_half = |b: &Bitmap| {
            let half = b.height / 2;
            (0..half).flat_map(|y| (0..b.width).map(move |x| (x, y))).filter(|&(x, y)| b.get(x, y)).count()
        };
        let dark_below_half = |b: &Bitmap| {
            let half = b.height / 2;
            (half..b.height).flat_map(|y| (0..b.width).map(move |x| (x, y))).filter(|&(x, y)| b.get(x, y)).count()
        };
        assert!(dark(&inverted) > dark(&baseline), "invert darkens the paper, not just the letters");
        assert!(dark_above_half(&inverted) > dark_above_half(&baseline), "the top half is no longer mostly paper");
        assert!(dark_below_half(&inverted) > dark_below_half(&baseline), "and the bottom half gains ink too");

        // Left -> Center -> Right slides the ink rightwards, measured by its horizontal centroid.
        let centroid = |b: &Bitmap| {
            let (mut sx, mut n) = (0u128, 0u128);
            for y in 0..b.height {
                for x in 0..b.width {
                    if b.get(x, y) {
                        sx += x as u128;
                        n += 1;
                    }
                }
            }
            sx as f64 / n as f64
        };
        let center = plain_ticket(BODY, TextOpts { align: render::Align::Center, ..base });
        let right = plain_ticket(BODY, TextOpts { align: render::Align::Right, ..base });
        assert!(centroid(&baseline) < centroid(&center), "Center is right of Left");
        assert!(centroid(&center) < centroid(&right), "Right is right of Center");
    }

    #[test]
    fn each_theme_draws_its_own_body() {
        const BODY: &str = "Coffee 2.50\nCroissant 1.80\nTotal 4.30";
        let mut app = App::default();
        let mut seen: Vec<(Theme, Bitmap)> = Vec::new();
        for theme in [Theme::Plain, Theme::Receipt, Theme::Fine, Theme::Fridge] {
            app.theme = theme;
            app.text = TextEdit::new(BODY);
            app.refresh();
            let drawn = app.composed.clone().expect("each theme composes");
            for (other, before) in &seen {
                assert_ne!(&drawn, before, "{theme:?} and {other:?} must not draw the same ticket");
            }
            seen.push((theme, drawn));
        }
        // Switching back reproduces the first ticket byte-for-byte: nothing written or drawn on
        // one theme travelled into another.
        app.theme = Theme::Plain;
        app.text = TextEdit::new(BODY);
        app.refresh();
        assert_eq!(app.composed.as_ref().unwrap(), &seen[0].1, "Plain again is bit-identical");
    }

    #[test]
    fn reset_writing_restores_the_sample() {
        const EDITED: &str = "Nothing like the sample 99.99";
        let mut app = App::default();
        app.set_theme(Theme::Receipt);
        app.refresh();
        let baseline = app.composed.clone().expect("Receipt's untouched sample composes");

        app.text = TextEdit::new(EDITED);
        app.edit_for("store").replace_text("AN ALTERED SHOP");
        app.refresh();
        assert_ne!(app.composed.as_ref().unwrap(), &baseline, "editing the body and a field changes the ticket");

        app.reset_writing();
        app.refresh();
        assert_eq!(app.composed.as_ref().unwrap(), &baseline, "reset returns to the sample byte-for-byte");
    }

    #[test]
    fn space_after_adds_blank_rows() {
        let mut app = App::default();
        app.text = TextEdit::new("A short ticket");
        app.refresh();
        let before = app.composed.clone().expect("a real Plain ticket");

        let mm = 3u8;
        let added = mm as usize * render::DOTS_PER_MM;
        assert!(added > 0, "the test asks for some blank paper");
        app.space_after = mm;
        app.refresh();
        let after = app.composed.clone().expect("the ticket with blank paper below");

        assert_eq!(after.height, before.height + added, "exactly mm × DOTS_PER_MM rows are added");
        assert_eq!(after.width, before.width, "the width does not change");
        assert_eq!(&after.data[..before.data.len()], before.data.as_slice(), "the original ticket rows are untouched");
        assert!(after.data[before.data.len()..].iter().all(|b| *b == 0), "the appended rows are blank");
    }

    #[test]
    fn theme_switch_does_not_leak_a_pictogram_placement() {
        // "A label ticket never receives a placement" is covered by its own test above.
        const BODY: &str = "A note for the fridge";
        let mut app = App::default();
        app.text = TextEdit::new(BODY);
        let plain_bare = app.compose().unwrap();
        app.add_icon("star-fill");
        let plain_with = app.compose().unwrap();
        assert!(added_ink(&plain_bare, &plain_with, ICON_DEFAULT_X, ICON_DEFAULT_Y) > 0, "icon drawn on Plain");

        // The placement lives on the app, not on the theme: it survives a switch to Fine.
        app.set_theme(Theme::Fine);
        app.text = TextEdit::new(BODY);
        app.refresh();
        let fine_with = app.composed.clone().unwrap();
        assert_eq!(app.placements.len(), 1, "set_theme does not drop the placement");

        let mut fine_app = App::default();
        fine_app.theme = Theme::Fine;
        fine_app.text = TextEdit::new(BODY);
        fine_app.refresh();
        let fine_bare = fine_app.composed.unwrap();
        assert_ne!(&fine_with, &fine_bare, "the placement is still drawn on the new theme");
        let x = ICON_DEFAULT_X.clamp(0, fine_bare.width.saturating_sub(ICON_DOTS as usize) as i32);
        let y = ICON_DEFAULT_Y.min(fine_bare.height.saturating_sub(ICON_DOTS as usize) as i32);
        assert!(added_ink(&fine_bare, &fine_with, x, y) > 0, "icon ink lands in its box on Fine too");

        // And it is still there on the way back, byte for byte.
        app.set_theme(Theme::Plain);
        app.text = TextEdit::new(BODY);
        app.refresh();
        assert_eq!(app.placements.len(), 1, "and it survives the switch back");
        assert_eq!(app.composed.as_ref().unwrap(), &plain_with, "Plain is bit-identical with the icon");
    }

/// Lines with their own look, and the QR code joined to a ticket (`app::sticker`).
mod sticker_tests {
    use rune::TextEdit;

    use crate::app::App;
    use crate::render::attach::QrPlace;
    use crate::render::{Align, FontChoice, Theme};

    fn badge() -> App {
        let mut app = App::default();
        app.text = TextEdit::new("HELLO\nAlex");
        app.sync_lines();
        app
    }

    fn with_link(link: &str) -> App {
        let mut app = App::default();
        app.qr.on = true;
        app.qr.data = TextEdit::new(link);
        app
    }

    #[test]
    fn each_line_keeps_its_look_while_the_words_and_the_theme_change() {
        let mut app = badge();
        assert_eq!(app.lines.len(), 2);
        app.pick_line(1);
        app.restyle(|p| {
            p.font = FontChoice::Impact;
            p.invert = true;
        });
        assert_eq!(app.lines[0].pen.font, FontChoice::Sans, "only the picked line changes");
        app.line_edit_mut(1).replace_text("Ana");
        app.refresh();
        assert_eq!(app.text.display().0, "HELLO\nAna", "the sheet's text follows its lines");
        app.set_theme(Theme::Receipt);
        app.refresh();
        app.set_theme(Theme::Plain);
        app.refresh();
        assert_eq!((app.lines[1].words(), app.lines[1].pen.font), ("Ana".to_string(), FontChoice::Impact), "and the looks come back from a theme");
        app.text = TextEdit::new("New words");
        app.refresh();
        assert_eq!((app.lines.len(), app.lines[0].pen.font), (1, FontChoice::Sans), "a new text starts plain");
    }

    #[test]
    fn several_lines_change_together() {
        let mut app = App::default();
        app.text = TextEdit::new("a\nb\nc\nd");
        app.pick_line(1);
        app.press_line(3, true, false);
        assert_eq!(app.picked_label(), "lines 2 to 4");
        app.restyle(|p| p.align = Align::Center);
        assert_eq!(app.lines.iter().map(|l| l.pen.align == Align::Center).collect::<Vec<_>>(), [false, true, true, true]);
        app.press_line(2, false, true);
        assert_eq!(app.picked_label(), "lines 2, 4", "Ctrl takes one out");
        app.press_line(0, false, false);
        assert_eq!(app.picked_label(), "line 1", "a plain press picks one again");
        app.grow_pick(true);
        app.grow_pick(true);
        app.grow_pick(false);
        assert_eq!(app.picked_label(), "lines 1 to 2");
        app.pick_all_lines();
        app.restyle(|p| p.step(true));
        assert_eq!(app.text_opts.px, app.lines[0].pen.px, "the whole sheet: later words look the same");
        assert_eq!(app.picked_label(), "all the lines, 1 to 4");
    }

    #[test]
    fn a_pasted_list_becomes_lines_and_nothing_of_a_long_text_is_lost() {
        let mut app = badge();
        app.pick_line(0);
        app.paste_lines(" you\r\n:fire: hot\tsoup");
        let words = |app: &App| app.lines.iter().map(|l| l.words()).collect::<Vec<_>>();
        assert_eq!(words(&app), ["HELLO you", ":fire: hot soup", "Alex"]);
        assert_eq!(app.line_at, 1, "the caret is at the end of what was pasted");
        app.paste_lines(&"x\n".repeat(80));
        assert_eq!(app.lines.len(), crate::render::rich::MAX_PARAGRAPHS);
        assert!(app.error.is_some(), "what does not fit is said");

        let long = (0..90).map(|i| i.to_string()).collect::<Vec<_>>().join("\n");
        app.text = TextEdit::new(&long);
        app.refresh();
        assert_eq!(app.text.display().0, long);
        assert!(app.composed.is_ok());
    }

    #[test]
    fn a_pictogram_is_a_character_of_the_line_being_typed() {
        let mut app = badge();
        app.pick_line(1);
        app.put_icon("heart-fill");
        app.put_icon("no-such-pictogram");
        app.line_edit_mut(1).insert("!");
        app.refresh();
        assert_eq!(app.text.display().0, "HELLO\nAlex:heart-fill:!");
        let with = app.composed.clone().unwrap();
        assert_eq!(app.lines[1].text.text.chars().count(), 6, "one character for the caret");
        let (lines, body) = (app.lines_to_preset(), app.text.display().0.to_string());
        let mut other = App::default();
        other.lines_from_preset(&lines);
        assert_eq!(other.compose().unwrap(), with, "a preset keeps it");
        other.lines_from_preset(&[]);
        other.text = TextEdit::new(&body);
        assert_eq!(other.compose().unwrap(), with, "and so does the plain text");
        app.clear_icons();
        app.refresh();
        assert_eq!(app.text.display().0, "HELLO\nAlex!");
        // On a theme a pictogram is still pinned to the ticket.
        app.set_theme(Theme::Receipt);
        app.put_icon("heart-fill");
        assert_eq!(app.placements.len(), 1);
    }

    #[test]
    fn the_size_steps_come_back_the_way_they_went() {
        let mut app = badge();
        app.restyle(|p| p.px = crate::render::rich::points_to_dots(12.0));
        for _ in 0..12 {
            app.restyle(|p| p.step(true));
        }
        let top = app.pen().points();
        assert!(top > 20.0);
        for _ in 0..12 {
            app.restyle(|p| p.step(false));
        }
        assert_eq!(app.pen().points(), 12.0);
        for _ in 0..200 {
            app.restyle(|p| p.step(false));
        }
        let small = app.pen().points();
        for _ in 0..200 {
            app.restyle(|p| p.step(true));
        }
        assert!(small >= 1.0 && app.pen().points() > small, "the size stops at both ends");
        assert!(app.compose().is_ok());
    }

    #[test]
    fn lines_can_be_added_moved_and_removed_and_one_is_always_left() {
        let mut app = badge();
        app.add_line();
        assert_eq!((app.lines.len(), app.line_at), (3, 1));
        app.line_edit_mut(1).replace_text("I am");
        app.move_line(true);
        assert_eq!((app.line_at, app.lines[0].text.display().0.to_string()), (0, "I am".to_string()));
        app.move_line(true);
        assert_eq!(app.line_at, 0, "the first line has nowhere to go");
        for _ in 0..5 {
            app.remove_line();
        }
        assert_eq!(app.lines.len(), 1);
        // The window may still ask for the box of a line that is gone.
        app.line_edit_mut(9);
    }

    #[test]
    fn the_preview_of_lines_and_a_code_is_what_prints() {
        let mut app = badge();
        app.qr.on = true;
        app.qr.data = TextEdit::new("example.com");
        app.qr.place = QrPlace::Right;
        app.refresh();
        assert_eq!(app.qr_error, None);
        assert_eq!(app.composed.clone().unwrap(), app.compose().unwrap());
        assert!(app.regions.iter().any(|r| r.key == "line-1"));
        assert!(app.unmapped().is_empty());
    }

    #[test]
    fn a_code_joins_any_pocket_theme_and_moves_where_the_theme_has_room() {
        let mut app = with_link("example.com");
        app.qr.place = QrPlace::Left;
        app.text = TextEdit::new("Tea 1.00");
        assert_eq!(app.qr_place(), Some(QrPlace::Left));
        app.set_theme(Theme::Receipt);
        assert_eq!(app.qr_place(), Some(QrPlace::Below), "a receipt has no room beside it");
        let with = app.compose().unwrap();
        app.qr.on = false;
        assert!(with.height > app.compose().unwrap().height);
        app.set_theme(Theme::Plain);
        assert_eq!(app.qr_place(), Some(QrPlace::Left), "the choice comes back with the plain sheet");
    }

    #[test]
    fn a_code_alone_is_a_ticket_and_a_broken_one_is_refused_with_its_reason() {
        let mut app = with_link("example.com");
        app.refresh();
        assert!(!app.shows_blank_sheet());
        assert!(app.regions.iter().any(|r| r.key == "line-0"), "the sheet can still be written on");

        let mut app = with_link("");
        app.text = TextEdit::new("hello");
        app.refresh();
        assert!(app.composed.is_ok(), "the ticket is still shown");
        assert!(app.qr_error.is_some());
        app.print();
        assert!(app.error.is_some(), "nothing goes missing on paper in silence");
        assert!(!app.printing.is_busy());
    }

    #[test]
    fn a_preset_brings_back_the_lines_and_the_code() {
        let mut app = badge();
        app.pick_line(1);
        app.restyle(|p| {
            p.font = FontChoice::Script;
            p.align = Align::Right;
            p.bold = true;
        });
        app.qr.on = true;
        app.qr.data = TextEdit::new("example.com");
        app.qr.place = QrPlace::Above;
        let before = app.compose().unwrap();
        let (lines, qr) = (app.lines_to_preset(), app.qr.to_preset());

        let mut other = App::default();
        other.lines_from_preset(&lines);
        other.qr = crate::app::sticker::QrCard::from_preset(qr.as_ref());
        assert_eq!(other.compose().unwrap(), before);

        // A preset saved before there were lines and codes has neither.
        other.lines_from_preset(&[]);
        other.qr = crate::app::sticker::QrCard::from_preset(None);
        other.text = TextEdit::new("Old");
        other.sync_lines();
        assert!(other.lines.len() == 1 && !other.qr.on);
    }
}
