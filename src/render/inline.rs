//! Things other than letters that stand in a line like a character of the text: a QR code, a
//! barcode, a picture, a divider. In a text each is written as a name between colons, the way a
//! pictogram is, so a line stays one string that can be saved, copied and sent as it is.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use image::GenericImageView;
use image::imageops::FilterType;

use super::attach::{MIN_MODULE, QUIET_MODULES, QrSize};
use super::codes::{self, CodeKind, EcLevel};
use super::dither::{self, Dither};
use super::picture::{self, DOTS_PER_MM};
use super::text::{self, Align, TextOpts};
use super::draw;
use crate::protocol::Bitmap;

/// A code narrower than this (17 mm, its white border included) is hard to scan off a small ticket.
pub const MIN_QR_DOTS: usize = 136;
/// The widths a picture in a line may be asked for, in millimetres.
pub const MAX_PICTURE_MM: u8 = 120;
/// How wide a picture is when nobody chose, where there is room for it.
const AUTO_PICTURE_MM: usize = 20;

/// How wide a picture prints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wide {
    Auto,
    /// All the room there is.
    Largest,
    Dots(u16),
}

impl Wide {
    /// The most dots it takes, with room for them.
    pub fn dots(self) -> usize {
        match self {
            Wide::Auto => AUTO_PICTURE_MM * DOTS_PER_MM,
            Wide::Largest => MAX_PICTURE_MM as usize * DOTS_PER_MM,
            Wide::Dots(dots) => dots as usize,
        }
    }

    fn said(self) -> String {
        match self {
            Wide::Auto => "auto".into(),
            Wide::Largest => "largest".into(),
            Wide::Dots(dots) => (f32::from(dots) / DOTS_PER_MM as f32).to_string(),
        }
    }

    fn read(said: &str) -> Option<Wide> {
        match said {
            "auto" => Some(Wide::Auto),
            "largest" => Some(Wide::Largest),
            _ => {
                let mm = said.parse::<f32>().ok().filter(|mm| (1.0..=f32::from(MAX_PICTURE_MM)).contains(mm))?;
                Some(Wide::Dots((mm * DOTS_PER_MM as f32).round() as u16))
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Object {
    Qr { data: String, size: QrSize },
    Barcode { data: String, kind: CodeKind },
    /// A picture file, and how wide it prints.
    Picture { path: String, wide: Wide },
    /// A dashed line across the part it stands in.
    Divider,
}

/// An object as dots. Its whole box keeps black on white, whatever is printed behind it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn(pub Bitmap);

/// Colons end a name and line ends end a line, so neither may stand in one as itself.
fn pack(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '%' | ':' | '\n' | '\r' => out.push_str(&format!("%{:02X}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn unpack(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let code = rest.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()).filter(u8::is_ascii);
        if let Some(code) = code {
            out.push(code as char);
            rest = &rest[i + 3..];
        } else {
            out.push('%');
            rest = &rest[i + 1..];
        }
    }
    out.push_str(rest);
    out
}

const BARCODES: [(&str, CodeKind); 3] = [("code128", CodeKind::Code128), ("code39", CodeKind::Code39), ("ean13", CodeKind::Ean13)];

impl Object {
    /// What stands between the colons.
    pub fn name(&self) -> String {
        match self {
            Object::Qr { data, size } => format!("qr={}={}", size.id(), pack(data)),
            Object::Barcode { data, kind } => {
                let id = BARCODES.iter().find(|(_, k)| k == kind).map_or("code128", |(id, _)| id);
                format!("barcode={id}={}", pack(data))
            }
            Object::Picture { path, wide } => format!("picture={}={}", wide.said(), pack(path)),
            Object::Divider => "divider".into(),
        }
    }

    /// The object a name between colons stands for, or `None` when it is just words.
    pub fn parse(name: &str) -> Option<Object> {
        if name == "divider" {
            return Some(Object::Divider);
        }
        let mut parts = name.splitn(3, '=');
        let (what, how, data) = (parts.next()?, parts.next()?, unpack(parts.next()?));
        if data.trim().is_empty() {
            return None;
        }
        Some(match what {
            "qr" => Object::Qr { data, size: QrSize::by_id(how)? },
            "barcode" => Object::Barcode { data, kind: BARCODES.iter().find(|(id, _)| *id == how)?.1 },
            "picture" => Object::Picture { path: data, wide: Wide::read(how)? },
            _ => return None,
        })
    }

    /// Draw it in a part of the ticket `room` dots wide and at most `tall` dots high.
    pub fn draw(&self, room: usize, tall: usize) -> Result<Drawn, String> {
        match self {
            Object::Qr { data, size } => qr(data, *size, room.min(tall)),
            Object::Barcode { data, kind } => barcode(data, *kind, room),
            Object::Picture { path, wide } => photo(path, *wide, room, tall),
            Object::Divider => {
                let mut b = Bitmap::blank_at(room.max(8), 9);
                let right = b.width - 1;
                draw::hline(&mut b, 3, 0, right, 3, (10, 6));
                Ok(Drawn(b))
            }
        }
    }
}

fn qr(data: &str, size: QrSize, room: usize) -> Result<Drawn, String> {
    if room < MIN_QR_DOTS {
        return Err("a QR code needs 17 mm to be scanned: give it a wider part".into());
    }
    let long = || String::from("too much text for a QR code of this width: shorten it, or give it a wider part");
    let (n, dark) = codes::qr_modules(data, EcLevel::Medium).map_err(|_| long())?;
    let across = n + 2 * QUIET_MODULES;
    // A module is a whole number of dots: as many as the size asks for, but never too fine to scan.
    let module = (size.max_dots().min(room) / across).max(MIN_MODULE);
    if across * module > room {
        return Err(long());
    }
    let side = (across * module).max(MIN_QR_DOTS);
    let at = (side - n * module) / 2;
    let mut out = Bitmap::blank_at(side, side);
    for (i, _) in dark.iter().enumerate().filter(|(_, on)| **on) {
        let (x, y) = (at + i % n * module, at + i / n * module);
        draw::fill_rect(&mut out, x, y, x + module - 1, y + module - 1);
    }
    Ok(Drawn(out))
}

fn barcode(data: &str, kind: CodeKind, room: usize) -> Result<Drawn, String> {
    const TALL: usize = 72;
    let modules = codes::bar_modules(data, kind)?;
    // Ten blank modules on each side, as the standards ask.
    let mut quiet = 10;
    let mut wide = (room / (modules.len() + 2 * quiet)).min(3);
    if wide < 2 {
        // Across the whole roll, the paper beside the print makes up for what is missing.
        (quiet, wide) = (2, 2);
        if (modules.len() + 2 * quiet) * wide > room {
            return Err("this barcode is too long for its part: shorten it, or make the part wider".into());
        }
    }
    let mut bars = Bitmap::blank_at((modules.len() + 2 * quiet) * wide, TALL + 6);
    for (i, _) in modules.iter().enumerate().filter(|(_, m)| **m == 1) {
        let x = (quiet + i) * wide;
        draw::fill_rect(&mut bars, x, 6, x + wide - 1, TALL + 5);
    }
    let words = text::text_at(bars.width, data, TextOpts { px: 20.0, align: Align::Center, break_anywhere: true, margin_y: 2.0, ..TextOpts::default() })?;
    let mut out = Bitmap::blank_at(bars.width, bars.height + words.height);
    draw::or_at(&mut out, &bars, 0, 0);
    draw::or_at(&mut out, &words, 0, bars.height as i32);
    Ok(Drawn(out))
}

type PhotoKey = (String, Option<SystemTime>, usize, usize);

/// The picture dithered to dots. The ticket is drawn again on every key typed, so the last few
/// pictures are kept; a file saved again is read again.
fn photo(path: &str, wide: Wide, room: usize, tall: usize) -> Result<Drawn, String> {
    static KEPT: OnceLock<Mutex<HashMap<PhotoKey, Drawn>>> = OnceLock::new();
    let changed = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let key = (path.to_string(), changed, room.min(wide.dots()), tall);
    let kept = KEPT.get_or_init(Default::default);
    if let Some(d) = kept.lock().unwrap().get(&key) {
        return Ok(d.clone());
    }
    let source = picture::load_picture(Path::new(path))?;
    let (w, h) = source.dimensions();
    let (mut wide, mut high) = (key.2.max(8), 0);
    for _ in 0..2 {
        high = (wide * h as usize / w as usize).max(1);
        if high > tall {
            wide = (tall * w as usize / h as usize).max(1);
        }
    }
    let high = high.min(tall);
    let scaled = source.image().resize_exact(wide as u32, high as u32, FilterType::Triangle);
    let mut gray: Vec<f32> = scaled
        .pixels()
        .map(|(_, _, p)| {
            let on_white = |c: u8| f32::from(c) * f32::from(p[3]) / 255.0 + 255.0 - f32::from(p[3]);
            0.299 * on_white(p[0]) + 0.587 * on_white(p[1]) + 0.114 * on_white(p[2])
        })
        .collect();
    let drawn = Drawn(dither::apply_width(&mut gray, wide, high, Dither::FloydSteinberg));
    let mut kept = kept.lock().unwrap();
    if kept.len() >= 16 {
        kept.clear();
    }
    kept.insert(key, drawn.clone());
    Ok(drawn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_brings_back_the_same_object() {
        for o in [
            Object::Qr { data: "https://example.com/a?b=50%&c=:x:".into(), size: QrSize::Large },
            Object::Barcode { data: "ABC=12".into(), kind: CodeKind::Code39 },
            Object::Picture { path: r"C:\Fotos\café 100%.png".into(), wide: Wide::Dots(156) },
            Object::Picture { path: "a.png".into(), wide: Wide::Auto },
            Object::Picture { path: "a.png".into(), wide: Wide::Largest },
            Object::Divider,
        ] {
            let name = o.name();
            assert!(!name.contains(':') && !name.contains('\n'), "{name}");
            assert_eq!(Object::parse(&name), Some(o), "{name}");
        }
        assert_eq!(Object::parse("picture=20=a.png"), Some(Object::Picture { path: "a.png".into(), wide: Wide::Dots(160) }), "as labels were saved before");
        for words in ["", "30", "qr", "qr=", "qr=huge=x", "qr=small=", "picture=0=a.png", "note=a=b"] {
            assert_eq!(Object::parse(words), None, "{words}");
        }
    }

    #[test]
    fn a_code_is_never_smaller_than_a_phone_can_read() {
        for size in QrSize::ALL {
            let Drawn(b) = Object::Qr { data: "https://example.com".into(), size }.draw(384, 1000).unwrap();
            assert!(b.width == b.height && b.width >= MIN_QR_DOTS, "{size:?} is {} dots", b.width);
            let quiet = QUIET_MODULES * MIN_MODULE;
            assert!((0..b.width).all(|k| (0..quiet).all(|q| !b.get(k, q) && !b.get(q, k))), "{size:?}: white border");
        }
        let code = Object::Qr { data: "hi".into(), size: QrSize::Small };
        assert!(code.draw(MIN_QR_DOTS - 1, 1000).unwrap_err().contains("17 mm"));
        assert!(Object::Qr { data: "a".repeat(400), size: QrSize::Small }.draw(160, 1000).unwrap_err().contains("too much"));
    }

    #[test]
    fn a_barcode_fits_its_part_or_says_why_not() {
        let code = Object::Barcode { data: "5601234567890".into(), kind: CodeKind::Code128 };
        assert!(code.draw(384, 1000).unwrap().0.width <= 384);
        assert!(code.draw(120, 1000).unwrap_err().contains("wider"));
        assert!(Object::Barcode { data: "abc".into(), kind: CodeKind::Ean13 }.draw(384, 1000).is_err());
    }

    #[test]
    fn a_picture_keeps_its_shape() {
        let file = std::env::temp_dir().join(format!("tronic-inline-{}.png", std::process::id()));
        image::RgbImage::from_pixel(80, 40, image::Rgb([0, 0, 0])).save(&file).unwrap();
        let path = file.to_string_lossy().into_owned();
        let o = Object::Picture { path: path.clone(), wide: Wide::Dots(160) };
        let largest = Object::Picture { path, wide: Wide::Largest }.draw(300, 1000).unwrap().0;
        assert_eq!((largest.width, largest.height), (300, 150));
        let size = |room, tall| o.draw(room, tall).map(|Drawn(b)| (b.width, b.height)).unwrap();
        assert_eq!(size(384, 1000), (160, 80));
        assert_eq!(size(100, 1000), (100, 50), "never wider than its part");
        assert_eq!(size(384, 40), (80, 40), "nor taller than the paper");
        std::fs::remove_file(&file).unwrap();
        assert!(Object::Picture { path: "no such file.png".into(), wide: Wide::Auto }.draw(384, 1000).is_err());
    }
}
