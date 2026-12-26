//! The QR Code card of the settings column: what the code says, where it goes and how big it is.

use rune::{El, col, text};
use rune::tok::type_;
use rune_kit::{Switch, TextInput};

use crate::app::App;
use crate::app::sticker::{QrCard, QrKind, sentence};
use crate::render::Align;
use crate::render::attach::{QrPlace, QrSize, WifiSecurity, places_for};
use crate::style::{coral, dim};

use super::{ROW_GAP, choice_fit, kit, print_key, strip_item, strip_switch};

/// The switch in the card's head: it turns the code on without opening the card first.
pub(super) fn qr_switch(s: &App) -> El {
    Switch::new(s.qr.on).label("QR code").hide_label().on_toggle(|s: &mut App| s.toggle_qr()).build(kit())
}

/// One box of the card, with its name over it.
pub(super) fn qr_field(key: &str, title: &str, hint: &str, pick: fn(&mut QrCard) -> &mut rune::TextEdit, edit: &rune::TextEdit, wrong: bool) -> El {
    strip_item(
        title,
        TextInput::new(edit)
            .label(title)
            .placeholder(hint)
            .width(None)
            .invalid(wrong)
            .on_key(print_key)
            .on_edit(move |s: &mut App| pick(&mut s.qr))
            .on_change(|s: &mut App, _| s.touch())
            .build(kit())
            .key(key.to_string()),
        true,
    )
}

fn note(words: &str) -> El {
    text(words.to_string()).font(type_::LABEL).color(dim()).wrap()
}

fn place_name(place: QrPlace) -> &'static str {
    match place {
        QrPlace::Below => "Below",
        QrPlace::Above => "Above",
        QrPlace::Left => "Left",
        QrPlace::Right => "Right",
    }
}

/// The body of the card. What is wrong with the code is said right under the box it is typed in.
pub(super) fn qr_panel(s: &App) -> El {
    let out = col().w_full().gap(ROW_GAP);
    let q = &s.qr;
    let Some(place) = s.qr_place() else {
        return out.child(note("Labels of this kind have no room for a QR code."));
    };
    if !q.on {
        return out.child(note("Switch it on to join a QR code to this ticket: a link, some text or your Wi-Fi."));
    }

    let kind_ix = QrKind::ALL.iter().position(|k| *k == q.kind);
    let mut out = out.child(choice_fit(&["Text", "Link", "Wi-Fi"], kind_ix, |s, i| {
        s.qr.kind = QrKind::ALL[i];
        s.touch();
    }));
    // An empty box is only waiting to be filled in; anything else that stops the code is wrong.
    let wrong = s.qr_error.is_some() && !q.is_blank();
    out = match q.kind {
        QrKind::Text => out.child(qr_field("qr-data", "Text", "What the code says", |q| &mut q.data, &q.data, wrong)),
        QrKind::Link => out.child(qr_field("qr-data", "Link", "example.com", |q| &mut q.data, &q.data, wrong)),
        QrKind::Wifi => {
            let mut boxes = col().w_full().gap(ROW_GAP).child(qr_field("qr-ssid", "Network name", "The name of the Wi-Fi", |q| &mut q.ssid, &q.ssid, false));
            if q.security != WifiSecurity::Open {
                boxes = boxes.child(qr_field("qr-password", "Password", "The Wi-Fi password", |q| &mut q.password, &q.password, wrong));
            }
            out.child(boxes)
        }
    };
    if let Some(e) = &s.qr_error {
        out = out.child(text(sentence(e)).key("qr-error").font(type_::LABEL).color(if wrong { coral() } else { dim() }).wrap());
    }
    if q.kind == QrKind::Wifi {
        let security_ix = WifiSecurity::ALL.iter().position(|w| *w == q.security);
        out = out
            .child(strip_item(
                "Security",
                choice_fit(&["WPA", "WEP", "None"], security_ix, |s, i| {
                    s.qr.security = WifiSecurity::ALL[i];
                    s.touch();
                }),
                true,
            ))
            .child(strip_switch("Hidden network", q.hidden, |s: &mut App| {
                s.qr.hidden = !s.qr.hidden;
                s.touch();
            }))
            .child(note("Anyone who scans it can join. A preset keeps the password as plain text on this computer."));
    }

    let places = places_for(s.theme);
    let names: Vec<&str> = places.iter().map(|p| place_name(*p)).collect();
    let size_ix = QrSize::ALL.iter().position(|z| *z == q.size);
    out = out
        .child(strip_item(
            "Position",
            choice_fit(&names, places.iter().position(|p| *p == place), |s, i| {
                if let Some(place) = places_for(s.theme).get(i) {
                    s.qr.place = *place;
                    s.touch();
                }
            }),
            true,
        ))
        .child(strip_item(
            "Size",
            choice_fit(&["S", "M", "L"], size_ix, |s, i| {
                s.qr.size = QrSize::ALL[i];
                s.touch();
            }),
            true,
        ));
    // Beside the text the code is centred on its height: there is nothing to align.
    if !place.is_beside() {
        let align_ix = Align::ALL.iter().position(|a| *a == q.align);
        out = out.child(strip_item(
            "Align",
            choice_fit(&["Left", "Center", "Right"], align_ix, |s, i| {
                s.qr.align = Align::ALL[i];
                s.touch();
            }),
            true,
        ));
    }
    out.child(qr_field("qr-caption", "Text under the code", "Optional", |q| &mut q.caption, &q.caption, false))
}
