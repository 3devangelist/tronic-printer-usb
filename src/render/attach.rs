//! A QR code joined to any ticket: under it, over it, or beside text that can be set narrower.
//!
//! A code nobody can scan is wasted paper, so the symbol is never resampled. One module is a whole
//! number of dots, [`MIN_MODULE`] at least, and the symbol always sits in its own white box with
//! the quiet zone the standard asks for ([`QUIET_MODULES`]), whatever is printed next to it.
//! Data that does not fit the size asked for is an error that says what to do, never a finer code.

use super::codes::{self, EcLevel};
use super::draw;
use super::text::{self, Align, FontChoice, TextOpts};
use super::theme::{self, Fields, Region, Target, Theme};
use crate::jobspec::QrSpec;
use crate::protocol::{Bitmap, WIDTH_DOTS};

/// White modules kept on each side of the symbol (ISO/IEC 18004 asks for four).
pub const QUIET_MODULES: usize = 4;
/// The smallest module, in dots: 3 dots are 0.375 mm, which a phone still reads off thermal paper.
pub const MIN_MODULE: usize = 3;

/// Where the code goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QrPlace {
    #[default]
    Below,
    Above,
    Left,
    Right,
}

impl QrPlace {
    pub const ALL: [QrPlace; 4] = [QrPlace::Below, QrPlace::Above, QrPlace::Left, QrPlace::Right];

    pub fn id(self) -> &'static str {
        match self {
            QrPlace::Below => "below",
            QrPlace::Above => "above",
            QrPlace::Left => "left",
            QrPlace::Right => "right",
        }
    }

    pub fn by_id(id: &str) -> Option<QrPlace> {
        let id = id.trim().to_ascii_lowercase();
        QrPlace::ALL.into_iter().find(|p| p.id() == id)
    }

    /// Beside the content, which then has less than the full width.
    pub fn is_beside(self) -> bool {
        matches!(self, QrPlace::Left | QrPlace::Right)
    }
}

/// How much paper the code may take, its white border included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QrSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl QrSize {
    pub const ALL: [QrSize; 3] = [QrSize::Small, QrSize::Medium, QrSize::Large];

    pub fn id(self) -> &'static str {
        match self {
            QrSize::Small => "small",
            QrSize::Medium => "medium",
            QrSize::Large => "large",
        }
    }

    pub fn by_id(id: &str) -> Option<QrSize> {
        let id = id.trim().to_ascii_lowercase();
        QrSize::ALL.into_iter().find(|s| s.id() == id)
    }

    /// The largest side of the box, in dots: 17, 25 and 36 mm. The box is usually a little
    /// smaller, because a module is a whole number of dots. The largest still leaves 12 mm for
    /// text beside it.
    pub fn max_dots(self) -> usize {
        match self {
            QrSize::Small => 136,
            QrSize::Medium => 200,
            QrSize::Large => 288,
        }
    }

    /// Dots per module for a symbol `modules` across, or `None` when they would be too fine.
    fn module_for(self, modules: usize) -> Option<usize> {
        let dots = self.max_dots() / (modules + 2 * QUIET_MODULES);
        (dots >= MIN_MODULE).then_some(dots)
    }
}

/// A code to join to a ticket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrAttach {
    /// Exactly what is encoded; [`QrData::encode`] makes it from a link or a Wi-Fi network.
    pub data: String,
    pub place: QrPlace,
    pub size: QrSize,
    /// Across the paper, for a code above or below. A code beside the text is centred on its height.
    pub align: Align,
    /// A line printed under the code.
    pub caption: Option<String>,
}

impl QrAttach {
    pub fn new(data: impl Into<String>) -> QrAttach {
        QrAttach { data: data.into(), place: QrPlace::default(), size: QrSize::default(), align: Align::Center, caption: None }
    }

    /// The code a job asks for. Settings left out take their default; an unknown one is an error.
    pub fn from_spec(spec: &QrSpec) -> Result<QrAttach, String> {
        let kind = spec.kind.trim().to_ascii_lowercase();
        let data = match kind.as_str() {
            // A network name says what it is, even when the type was left out.
            "" if !spec.ssid.is_empty() => wifi_of(spec)?,
            "" | "text" => QrData::Text(spec.data.clone()),
            "link" | "url" => QrData::Link(spec.data.clone()),
            "wifi" | "wi-fi" => wifi_of(spec)?,
            _ => return Err(format!("unknown qr type '{}' (use text, link or wifi)", spec.kind.trim())),
        };
        let mut qr = QrAttach::new(data.encode()?);
        if !spec.position.trim().is_empty() {
            qr.place = QrPlace::by_id(&spec.position).ok_or_else(|| format!("unknown qr position '{}' (use below, above, left or right)", spec.position.trim()))?;
        }
        if !spec.size.trim().is_empty() {
            qr.size = QrSize::by_id(&spec.size).ok_or_else(|| format!("unknown qr size '{}' (use small, medium or large)", spec.size.trim()))?;
        }
        if !spec.align.trim().is_empty() {
            qr.align = Align::by_id(&spec.align).ok_or_else(|| format!("unknown qr align '{}' (use left, center or right)", spec.align.trim()))?;
        }
        qr.caption = Some(spec.caption.clone()).filter(|c| !c.trim().is_empty());
        Ok(qr)
    }
}

fn wifi_of(spec: &QrSpec) -> Result<QrData, String> {
    let security = match spec.security.trim() {
        "" if spec.password.is_empty() => WifiSecurity::Open,
        "" => WifiSecurity::Wpa,
        other => WifiSecurity::by_id(other).ok_or_else(|| format!("unknown Wi-Fi security '{other}' (use wpa, wep or open)"))?,
    };
    Ok(QrData::Wifi { ssid: spec.ssid.clone(), password: spec.password.clone(), security, hidden: spec.hidden })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WifiSecurity {
    /// WPA, WPA2 and WPA3: phones take the same word for all of them.
    #[default]
    Wpa,
    Wep,
    Open,
}

impl WifiSecurity {
    pub const ALL: [WifiSecurity; 3] = [WifiSecurity::Wpa, WifiSecurity::Wep, WifiSecurity::Open];

    pub fn id(self) -> &'static str {
        match self {
            WifiSecurity::Wpa => "wpa",
            WifiSecurity::Wep => "wep",
            WifiSecurity::Open => "open",
        }
    }

    pub fn by_id(id: &str) -> Option<WifiSecurity> {
        Some(match id.trim().to_ascii_lowercase().as_str() {
            "wpa" | "wpa2" | "wpa3" => WifiSecurity::Wpa,
            "wep" => WifiSecurity::Wep,
            "open" | "none" | "nopass" => WifiSecurity::Open,
            _ => return None,
        })
    }
}

/// What a code says, before it is turned into the string to encode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QrData {
    Text(String),
    Link(String),
    Wifi { ssid: String, password: String, security: WifiSecurity, hidden: bool },
}

impl QrData {
    /// The string to encode, or why there is none.
    pub fn encode(&self) -> Result<String, String> {
        match self {
            QrData::Text(t) if t.trim().is_empty() => Err("the QR code has nothing to encode".into()),
            QrData::Text(t) => Ok(t.clone()),
            QrData::Link(l) => link(l),
            QrData::Wifi { ssid, password, security, hidden } => {
                if ssid.is_empty() {
                    return Err("the Wi-Fi code needs the name of the network".into());
                }
                let kind = match security {
                    WifiSecurity::Wpa => "WPA",
                    WifiSecurity::Wep => "WEP",
                    WifiSecurity::Open => "nopass",
                };
                let mut out = format!("WIFI:T:{kind};S:{};", wifi_escape(ssid));
                if *security != WifiSecurity::Open {
                    if password.is_empty() {
                        return Err("the Wi-Fi code needs the password (or choose an open network)".into());
                    }
                    out.push_str(&format!("P:{};", wifi_escape(password)));
                }
                if *hidden {
                    out.push_str("H:true;");
                }
                out.push(';');
                Ok(out)
            }
        }
    }
}

/// A link as a phone wants it: with its scheme, or it would only show the text.
fn link(raw: &str) -> Result<String, String> {
    let l = raw.trim();
    if l.is_empty() {
        return Err("the QR code has no link".into());
    }
    if l.chars().any(char::is_whitespace) {
        return Err("a link cannot contain spaces".into());
    }
    let lower = l.to_ascii_lowercase();
    let whole = lower.contains("://") || ["mailto:", "tel:", "sms:", "geo:"].iter().any(|s| lower.starts_with(s));
    Ok(if whole { l.to_string() } else { format!("https://{l}") })
}

/// The characters the `WIFI:` format uses itself take a backslash.
fn wifi_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | ';' | ',' | ':' | '"') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Where the white box of the code landed on the ticket, in dots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QrSpot {
    pub x: usize,
    pub y: usize,
    /// Side of the box, quiet zone included.
    pub side: usize,
    /// Dots per module.
    pub module: usize,
}

/// A finished ticket, always 384 dots wide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attached {
    pub bitmap: Bitmap,
    /// Where the top left corner of the ticket given ended up: what was at (0, 0) is here now.
    pub content: (usize, usize),
    /// The code, or `None` for a ticket without one.
    pub qr: Option<QrSpot>,
}

/// The code in its white box, with the caption under it.
struct Block {
    bitmap: Bitmap,
    spot: QrSpot,
}

fn too_much(size: QrSize, modules: Option<usize>) -> String {
    let larger = modules.and_then(|n| QrSize::ALL.into_iter().find(|s| s.module_for(n).is_some()));
    match larger {
        Some(l) => format!("too much data for a {} QR code: use the {} size, or shorten it", size.id(), l.id()),
        None => "too much data for a QR code that can still be scanned: shorten it (about 500 characters at most)".into(),
    }
}

fn block(qr: &QrAttach) -> Result<Block, String> {
    if qr.data.trim().is_empty() {
        return Err("the QR code has nothing to encode".into());
    }
    let Ok((modules, dark)) = codes::qr_modules(&qr.data, EcLevel::Medium) else { return Err(too_much(qr.size, None)) };
    let module = qr.size.module_for(modules).ok_or_else(|| too_much(qr.size, Some(modules)))?;
    let side = (modules + 2 * QUIET_MODULES) * module;
    let quiet = QUIET_MODULES * module;

    let beside = qr.place.is_beside();
    let width = if beside { side } else { WIDTH_DOTS };
    let x = match qr.align {
        _ if beside => 0,
        Align::Left => 0,
        Align::Center => (width - side) / 2,
        Align::Right => width - side,
    };
    let caption = match qr.caption.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        None => None,
        Some(c) => {
            // Under a code on its own row the caption lines up with the symbol, not with its border.
            let (px, align, margin_x) = if beside { (18.0, Align::Center, 2.0) } else { (22.0, qr.align, quiet as f32) };
            Some(text::text_at(width, c, TextOpts { px, font: FontChoice::Sans, align, margin_x, margin_y: 4.0, ..TextOpts::default() })?)
        }
    };

    let mut bitmap = Bitmap::blank_at(width, side + caption.as_ref().map_or(0, |c| c.height));
    for (i, _) in dark.iter().enumerate().filter(|(_, on)| **on) {
        let (mx, my) = (x + quiet + (i % modules) * module, quiet + (i / modules) * module);
        draw::fill_rect(&mut bitmap, mx, my, mx + module - 1, my + module - 1);
    }
    if let Some(c) = &caption {
        draw::or_at(&mut bitmap, c, 0, side as i32);
    }
    Ok(Block { bitmap, spot: QrSpot { x, y: 0, side, module } })
}

/// Whether the code can be made, without the ticket it goes on: what the window says under the box
/// where its text is typed.
pub fn check(qr: &QrAttach) -> Result<(), String> {
    block(qr).map(|_| ())
}

/// The width the content must be composed at: all of the paper, or what a code beside it leaves.
pub fn content_width(qr: Option<&QrAttach>) -> Result<usize, String> {
    match qr {
        Some(qr) if qr.place.is_beside() => Ok(WIDTH_DOTS - block(qr)?.bitmap.width),
        _ => Ok(WIDTH_DOTS),
    }
}

/// `content` with the code joined to it. The content must be as wide as [`content_width`] says:
/// a picture or a theme drawn across the whole paper only takes a code above or below.
pub fn attach_qr(content: &Bitmap, qr: &QrAttach) -> Result<Attached, String> {
    let block = block(qr)?;
    let room = if qr.place.is_beside() { WIDTH_DOTS - block.bitmap.width } else { WIDTH_DOTS };
    if content.width > room {
        return Err(NO_ROOM_BESIDE.into());
    }
    if !qr.place.is_beside() && content.width != WIDTH_DOTS {
        return Err("only a ticket for the 48 mm paper can carry a QR code".into());
    }
    let (ch, bh) = (content.height, block.bitmap.height);
    let (height, at, code_at) = match qr.place {
        QrPlace::Below => (ch + bh, (0, 0), (0, ch)),
        QrPlace::Above => (ch + bh, (0, bh), (0, 0)),
        QrPlace::Left | QrPlace::Right => {
            let height = ch.max(bh);
            let (cy, by) = ((height - ch) / 2, (height - bh) / 2);
            if qr.place == QrPlace::Left { (height, (block.bitmap.width, cy), (0, by)) } else { (height, (0, cy), (WIDTH_DOTS - block.bitmap.width, by)) }
        }
    };
    let mut bitmap = Bitmap::blank(height);
    draw::or_at(&mut bitmap, content, at.0 as i32, at.1 as i32);
    draw::or_at(&mut bitmap, &block.bitmap, code_at.0 as i32, code_at.1 as i32);
    let spot = QrSpot { x: block.spot.x + code_at.0, y: block.spot.y + code_at.1, ..block.spot };
    Ok(Attached { bitmap, content: at, qr: Some(spot) })
}

const NO_ROOM_BESIDE: &str = "this ticket uses the whole width of the paper: put the QR code above or below it";

/// Where a code can go on a ticket of this theme. Only plain text can be set narrower to leave room
/// beside it: every other theme is drawn for the full 384 dots. The tag printer's labels take none.
pub fn places_for(theme: Theme) -> &'static [QrPlace] {
    match (theme.target(), theme) {
        (Target::Label, _) => &[],
        (Target::Pocket, Theme::Plain) => &QrPlace::ALL,
        (Target::Pocket, _) => &[QrPlace::Below, QrPlace::Above],
    }
}

/// [`theme::render_mapped`] with a code joined to the ticket; the writable parts are moved along
/// with it. A plain ticket with no text prints the code alone.
pub fn themed_with_qr(theme: Theme, body: &str, fields: &Fields, base: TextOpts, qr: &QrAttach) -> Result<(Attached, Vec<Region>), String> {
    let places = places_for(theme);
    if places.is_empty() {
        return Err("the labels of the tag printer have no room for a QR code".into());
    }
    if !places.contains(&qr.place) {
        return Err(NO_ROOM_BESIDE.into());
    }
    let (content, mut regions) = if theme == Theme::Plain {
        let width = content_width(Some(qr))?;
        let content = if body.trim().is_empty() { Bitmap::blank_at(width, 0) } else { text::text_at(width, body, base)? };
        let whole = Region { key: "body".into(), x0: 0, x1: width, y0: 0, y1: content.height };
        (content, vec![whole])
    } else {
        theme::render_mapped(theme, body, fields, base)?
    };
    let out = attach_qr(&content, qr)?;
    let (dx, dy) = out.content;
    for r in &mut regions {
        r.x0 += dx;
        r.x1 += dx;
        r.y0 += dy;
        r.y1 += dy;
    }
    Ok((out, regions))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "https://example.com/abc";

    fn black(width: usize, height: usize) -> Bitmap {
        let mut b = Bitmap::blank_at(width, height);
        draw::fill_rect(&mut b, 0, 0, width - 1, height - 1);
        b
    }

    /// The code on the paper is the code that was made: every module is one solid square of whole
    /// dots, and the quiet zone round them is white.
    fn check_symbol(out: &Attached, data: &str) {
        assert_eq!(out.bitmap.width, WIDTH_DOTS);
        let s = out.qr.expect("a code");
        assert!(s.module >= MIN_MODULE, "modules of {} dots", s.module);
        let (n, dark) = codes::qr_modules(data, EcLevel::Medium).unwrap();
        assert_eq!(s.side, (n + 8) * s.module);
        assert!(s.x + s.side <= WIDTH_DOTS && s.y + s.side <= out.bitmap.height, "the box is on the paper");
        for y in 0..s.side {
            for x in 0..s.side {
                let (mx, my) = (x / s.module, y / s.module);
                let inside = (4..n + 4).contains(&mx) && (4..n + 4).contains(&my);
                let want = inside && dark[(my - 4) * n + (mx - 4)];
                assert_eq!(out.bitmap.get(s.x + x, s.y + y), want, "dot ({x}, {y}) of the box");
            }
        }
    }

    #[test]
    fn a_code_is_whole_modules_in_a_white_box_wherever_it_goes_even_beside_black() {
        for place in QrPlace::ALL {
            for size in QrSize::ALL {
                for align in [Align::Left, Align::Center, Align::Right] {
                    let qr = QrAttach { place, size, align, ..QrAttach::new(LINK) };
                    // Solid black content, taller than any code: the worst neighbour there is.
                    let content = black(content_width(Some(&qr)).unwrap(), 400);
                    let out = attach_qr(&content, &qr).unwrap();
                    check_symbol(&out, LINK);
                    assert!(out.qr.unwrap().side <= size.max_dots());
                    let ink: u32 = out.bitmap.data.iter().map(|b| b.count_ones()).sum();
                    let code: u32 = block(&qr).unwrap().bitmap.data.iter().map(|b| b.count_ones()).sum();
                    assert_eq!(ink as usize, content.width * 400 + code as usize, "{place:?}: nothing overlaps and nothing is lost");
                }
            }
        }
    }

    #[test]
    fn the_code_goes_where_it_was_asked_to() {
        let at = |place, align| {
            let qr = QrAttach { place, align, ..QrAttach::new(LINK) };
            let out = attach_qr(&black(content_width(Some(&qr)).unwrap(), 40), &qr).unwrap();
            (out.qr.unwrap(), out.content, out.bitmap.height)
        };
        let (s, content, height) = at(QrPlace::Below, Align::Center);
        assert_eq!((s.y, content, height), (40, (0, 0), 40 + s.side));
        assert_eq!(s.x, (WIDTH_DOTS - s.side) / 2);
        let (s, content, _) = at(QrPlace::Above, Align::Left);
        assert_eq!((s.x, s.y, content), (0, 0, (0, s.side)));
        assert_eq!(at(QrPlace::Below, Align::Right).0.x, WIDTH_DOTS - s.side);
        let (s, content, height) = at(QrPlace::Left, Align::Center);
        assert_eq!((s.x, s.y, content, height), (0, 0, (s.side, (s.side - 40) / 2), s.side), "short text is centred on the code");
        let (s, content, _) = at(QrPlace::Right, Align::Center);
        assert_eq!((s.x + s.side, content.0), (WIDTH_DOTS, 0));
    }

    #[test]
    fn a_larger_size_never_gives_smaller_modules() {
        let module = |size| attach_qr(&Bitmap::blank(1), &QrAttach { size, ..QrAttach::new(LINK) }).unwrap().qr.unwrap().module;
        assert!(module(QrSize::Small) < module(QrSize::Medium) && module(QrSize::Medium) < module(QrSize::Large));
    }

    #[test]
    fn too_much_data_is_refused_with_what_to_do() {
        let try_it = |n: usize, size| attach_qr(&Bitmap::blank(1), &QrAttach { size, ..QrAttach::new("a".repeat(n)) });
        assert!(try_it(84, QrSize::Small).is_ok());
        let e = try_it(200, QrSize::Small).unwrap_err();
        assert!(e.contains("medium"), "{e}");
        assert!(try_it(200, QrSize::Medium).is_ok());
        assert!(try_it(500, QrSize::Large).is_ok());
        for n in [1000, 5000] {
            let e = try_it(n, QrSize::Large).unwrap_err();
            assert!(e.contains("shorten"), "{e}");
        }
        assert!(try_it(0, QrSize::Large).unwrap_err().contains("nothing to encode"));
    }

    #[test]
    fn a_caption_adds_rows_under_the_code_and_leaves_it_alone() {
        for place in QrPlace::ALL {
            let bare = QrAttach { place, ..QrAttach::new(LINK) };
            let qr = QrAttach { caption: Some("Scan me".into()), ..bare.clone() };
            let content = Bitmap::blank_at(content_width(Some(&qr)).unwrap(), 1);
            let out = attach_qr(&content, &qr).unwrap();
            check_symbol(&out, LINK);
            assert!(out.bitmap.height > attach_qr(&content, &bare).unwrap().bitmap.height, "{place:?}");
            let s = out.qr.unwrap();
            let caption_ink = (s.y + s.side..out.bitmap.height).any(|y| (s.x..s.x + s.side).any(|x| out.bitmap.get(x, y)));
            assert!(caption_ink, "{place:?}: the caption is under the code");
        }
    }

    #[test]
    fn every_pocket_theme_takes_a_code_and_keeps_its_own_drawing() {
        let (fields, base) = (Fields::new(), TextOpts::default());
        for theme in Theme::BUILTIN {
            let qr = QrAttach::new(LINK);
            let got = themed_with_qr(theme, theme.sample(), &fields, base, &qr);
            if theme.target() == Target::Label {
                assert!(got.is_err(), "{}: a tag has no room", theme.id());
                continue;
            }
            let (plain, parts) = theme::render_mapped(theme, theme.sample(), &fields, base).unwrap();
            let (out, regions) = got.unwrap_or_else(|e| panic!("{}: {e}", theme.id()));
            assert_eq!(draw::slice(&out.bitmap, 0, plain.height), plain, "{}: the ticket is unchanged", theme.id());
            assert_eq!(regions, parts, "{}: the writable parts stay put", theme.id());
            let beside = QrAttach { place: QrPlace::Left, ..qr.clone() };
            assert_eq!(themed_with_qr(theme, theme.sample(), &fields, base, &beside).is_ok(), theme == Theme::Plain, "{}", theme.id());
        }
        // Above, the parts move down with the ticket.
        let above = QrAttach { place: QrPlace::Above, ..QrAttach::new(LINK) };
        let (_, parts) = theme::render_mapped(Theme::Receipt, "Tea 1.00", &fields, base).unwrap();
        let (out, moved) = themed_with_qr(Theme::Receipt, "Tea 1.00", &fields, base, &above).unwrap();
        assert_eq!(moved.len(), parts.len());
        assert!(moved.iter().zip(&parts).all(|(m, p)| m.y0 == p.y0 + out.content.1 && m.x0 == p.x0));
    }

    #[test]
    fn plain_text_wraps_beside_the_code_and_may_be_empty() {
        let (fields, base) = (Fields::new(), TextOpts { invert: true, ..TextOpts::default() });
        let qr = QrAttach { place: QrPlace::Right, ..QrAttach::new(LINK) };
        let (out, _) = themed_with_qr(Theme::Plain, &"word ".repeat(40), &fields, base, &qr).unwrap();
        check_symbol(&out, LINK);
        assert!(out.bitmap.height > text::text(&"word ".repeat(40), base).unwrap().height, "narrower text is taller");
        let (alone, _) = themed_with_qr(Theme::Plain, " ", &fields, base, &qr).unwrap();
        check_symbol(&alone, LINK);
        assert_eq!(alone.bitmap.height, alone.qr.unwrap().side);
    }

    #[test]
    fn links_and_networks_become_what_phones_read() {
        let link = |s: &str| QrData::Link(s.into()).encode();
        assert_eq!(link(" example.com/a ").unwrap(), "https://example.com/a");
        assert_eq!(link("HTTP://example.com").unwrap(), "HTTP://example.com");
        assert_eq!(link("example.com:8080").unwrap(), "https://example.com:8080");
        assert_eq!(link("mailto:a@example.com").unwrap(), "mailto:a@example.com");
        assert!(link("").is_err() && link("two words").is_err());
        let wifi = |ssid: &str, password: &str, security, hidden| QrData::Wifi { ssid: ssid.into(), password: password.into(), security, hidden }.encode();
        assert_eq!(wifi("Home", "secret12", WifiSecurity::Wpa, false).unwrap(), "WIFI:T:WPA;S:Home;P:secret12;;");
        assert_eq!(wifi(r#"a;b,c:d"e\f"#, "p;w", WifiSecurity::Wep, true).unwrap(), r#"WIFI:T:WEP;S:a\;b\,c\:d\"e\\f;P:p\;w;H:true;;"#);
        assert_eq!(wifi("Cafe", "", WifiSecurity::Open, false).unwrap(), "WIFI:T:nopass;S:Cafe;;");
        assert!(wifi("", "x", WifiSecurity::Wpa, false).is_err() && wifi("Home", "", WifiSecurity::Wpa, false).is_err());
    }
}
