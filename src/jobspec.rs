//! A print job as other programs describe it (the MCP server, scripts): a kind, a few named
//! settings and a body. It travels over the named pipe as plain text, so both sides need only
//! the standard library:
//!
//! ```text
//! kind=text
//! font=mono
//! size=large
//!
//! The text to print…
//! ```
//!
//! Settings are `key=value` lines up to the first blank line; the rest is the body.
//!
//! A text job may carry paragraphs with their own look instead of a body, and any job that prints
//! may carry a QR code to join to the ticket. Both are ordinary settings, numbered from 1:
//!
//! ```text
//! kind=text
//! para.1.text=HELLO WORLD
//! para.1.font=impact
//! para.1.size=24
//! para.1.invert=true
//! para.2.text=Ana
//! qr_type=link
//! qr_data=example.com
//! qr_position=below
//! ```
//!
//! In the texts of these settings a new line is written `\n` and a backslash `\\`, because a setting
//! is one line. [`Job::paragraph`] and [`Job::qr_code`] write them, [`Job::paragraphs`] and
//! [`Job::qr`] read them back. This file is
//! shared by the app (which parses jobs) and the `tronic-mcp` / `tronic-print` programs (which
//! encode them), so it uses nothing but `std`.

// Each program uses a different half (the app parses, the clients encode).
#![allow(dead_code)]

use std::collections::BTreeMap;

/// The writing themes as the clients see them: (id, comma-separated field keys, what it is).
/// The app's `Theme` is the source of truth; a test keeps this list in step with it.
pub const THEMES: &[(&str, &str, &str)] = &[
("plain", "", "Your text, your font"),
    ("receipt", "store,address,date", "A shop receipt: one item per line, with the price at the end"),
    ("diner", "place,table,server", "A greasy-spoon guest check with a tip line"),
    ("pharmacy", "patient,doctor,refills", "A prescription label with a barcode"),
    ("coupon", "offer,code,expires", "A cut-out discount coupon"),
    ("fine", "offender,amount,number", "An official penalty notice"),
    ("parchment", "title,signed", "An aged scroll with an ornate border and a wax seal"),
    ("decree", "title,signed", "A royal decree under a crown"),
    ("wanted", "name,reward", "A wanted poster with a reward"),
    ("treasure", "place", "A treasure map with a dotted trail and an X"),
    ("boarding", "from,to,name,seat,flight,date,gate,class", "A boarding pass with a stub and barcode"),
    ("flight", "from,to,name,seat,flight,date,gate,class", "A boarding pass lying sideways, with a tear-off stub"),
    ("train-old", "from,to,date,seat,operator,train,price,class", "The classic card train ticket with its magnetic strip"),
    ("train", "from,to,date,seat,operator,train,price,class", "A modern train e-ticket with a QR code"),
    ("movie", "room,seat,time", "A cinema ticket with notches"),
    ("fortune", "", "A fortune-cookie slip with lucky numbers"),
    ("diploma", "name,award,signed", "A certificate with a seal"),
    ("horoscope", "sign,symbol", "Your sign and a reading"),
    ("fridge", "", "A handwritten note held by a magnet"),
    ("checklist", "title", "A to-do list with boxes to tick"),
    ("ransom", "", "Every letter in a different font, cut from a magazine"),
    ("name-tag", "", "HELLO my name is…"),
    ("font-salad", "", "Big lines, every one in a different typeface"),
    ("tweet", "name,handle,avatar,stats,footer", "A post on paper, avatar and all"),
    ("banner", "font", "Big letters printed sideways along the length of the paper"),
    ("greentext", "board,name,no,date", "A thread that never ends"),
    ("terminal", "prompt", "Command-line output with a prompt and a cursor"),
    ("dot-matrix", "title", "A continuous-paper report with sprocket holes"),
    ("label", "", "White-on-black embossed label strips"),
    ("telegram", "to", "ALL CAPS and STOP"),
    ("punch-card", "", "Your text as holes on a punch card"),
    ("poster", "", "Every line as big as the paper allows"),
    ("codes", "caption", "Text, with a QR code or a barcode on any line that asks for one"),
    ("while-out", "to,from,time,boxes,footer", "A message slip with ticked boxes and a note"),
    ("permission", "name,by,boxes,footer", "A signed permission slip, granted"),
    ("incident", "by,place,date,boxes,footer", "An incident report with a severity meter"),
    ("passive", "to,from,footer", "A friendly note that is not that friendly"),
    ("pep", "name,footer", "A pep talk with five stars, no refills"),
    ("excuse", "who,by,boxes,footer", "An excuse note with the reasons ticked"),
    ("complaint", "name,dept,boxes,footer", "A complaint form with an outrage meter"),
    ("apology", "to,from,boxes,footer", "An official apology with a sincerity level"),
    ("iou", "from,to,due,boxes,footer", "An I.O.U. payable in coffee, hugs or pizza"),
    ("review", "name,period,boxes,footer", "Star ratings from lines like 'Cooking 4'"),
    ("butthurt", "user,provider,model,boxes,footer", "A butthurt report: your model was surely quantized"),
    ("cerfa", "name,service,model,date", "A French administrative form to declare your use of an AI"),
    ("label-address", "to,line1,line2", "A 14×30 mm address tag"),
    ("label-gift", "to,from,message", "A gift tag"),
    ("label-shelf", "name,date", "A shelf or jar label"),
    ("label-name", "name,note", "A name badge for the day"),
    ("label-parcel", "to,address,note", "A parcel tag with room to shout FRAGILE"),
    ("label-freezer", "name,date", "What is in the freezer, and when it went in"),
    ("label-plant", "name,care", "A plant tag: its name and how often it drinks"),
    ("label-stamp", "value,note", "A postage-stamp tag"),
    ("label-ticket", "event,seat,serial", "A vintage admit-one ticket"),
    ("label-jar", "name,date", "A jar label: the contents in a black band, the date below"),
    ("label-danger", "note", "A hazard-striped tag that shouts FRAGILE"),
    ("label-price", "price,note", "A price tag with a punched hole and the price set big"),
    ("label-exlibris", "name", "A bookplate: EX LIBRIS, and the owner in big letters"),
    ("label-financial", "title,note", "A financial line: the amount big, an arrow, the note in a band"),
    ("label-soy", "name,date", "A soy sauce bottle tag with a printed corner ornament"),
    ("label-salt", "name,date", "A salt label in a dashed frame, the date in a band"),
    ("label-frozen", "name,date", "An oval frozen-food tag: the name big, the date under it"),
    ("label-opened", "name,date,icon", "What you opened and when, with a pictogram, for the fridge"),
    ("label-spice", "name,note", "An octagonal spice-jar plaque: the spice big, the origin under it"),
    ("label-cable", "device,spec", "A cable flag with a bolt: which device it feeds, and the voltage"),
    ("label-luggage", "code,owner", "A luggage tag with a strap slot: the city code big, the owner under"),
    ("label-meeting", "when,with", "An appointment reminder with a clock: the day and time, and who with"),
];

/// The font ids as the clients see them. The app's `FontChoice` is the source of truth; a test keeps
/// this list in step with it.
pub const FONTS: [&str; 15] = [
    "sans", "bold", "mono", "serif", "script", "old-english", "stencil", "impact", "playbill", "typewriter", "chancery", "papyrus", "ocr", "marker", "symbols",
];
/// The shapes that go round a paragraph (the same list as `render::shape`; a test keeps them in step).
pub const SHAPES: [&str; 52] = [
    "rectangle", "rounded-rectangle", "circle", "triangle", "pentagon", "hexagon", "star", "wavy-seal",
    "cookie", "puffy-flower", "burst", "sun", "postage-stamp", "ticket",
    "tag", "chevron", "shield", "clover", "quatrefoil", "scroll-label",
    "leafy-oval", "baroque-rosette", "baroque-medallion", "arabesque", "classic-frieze-frame", "art-nouveau",
    "floral-medallion", "braided-oval", "rope-oval", "lace-star", "lace-square", "fan-corners",
    "diamonds", "dotted-oval", "circle-and-band", "seal", "folded-ribbon", "loose-ribbon",
    "leaf-frame", "barcelona", "lilies-1901", "german-art-nouveau", "cleland-cartouche", "cleland-scrolls",
    "leaves-and-beads", "leaf-tile", "shield-1912", "viennese-1909", "roycroft-round", "roycroft-tall",
    "roycroft-roses", "columns-black",
];
/// The pictograms a paragraph may hold, written `:name:` (the same list as `render::svg::ICONS`).
/// The emoji and the spices are drawings of `render::pictures`: too many to list here.
pub const PICTOGRAMS: [&str; 42] = [
    "airplane-fill", "arrow-right-circle", "balloon-fill", "book-half", "bug-fill", "cake2",
    "camera-fill", "check-circle", "clock", "controller", "cookie", "cup-hot-fill",
    "cup-straw", "dice-5", "egg-fried", "emoji-dizzy", "emoji-heart-eyes", "emoji-laughing",
    "emoji-smile", "emoji-sunglasses", "envelope-fill", "exclamation-triangle-fill", "fire", "flower1",
    "gift-fill", "hand-thumbs-up-fill", "headphones", "heart-fill", "house-fill", "lightning-charge-fill",
    "moon-fill", "music-note-beamed", "piggy-bank-fill", "robot", "rocket-takeoff-fill", "scissors",
    "snow", "star-fill", "sun-fill", "tag-fill", "trash-fill", "x-circle",
];

/// What a job asks for: print one kind of thing, or ask about the printer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JobKind {
    #[default]
    Text,
    Code,
    Image,
    /// A question about the printer, answered without printing (`printer_status`).
    Status,
}

impl JobKind {
    pub const ALL: [JobKind; 4] = [JobKind::Text, JobKind::Code, JobKind::Image, JobKind::Status];

    /// The id used on the wire and in the tool list.
    pub fn id(self) -> &'static str {
        match self {
            JobKind::Text => "text",
            JobKind::Code => "code",
            JobKind::Image => "image",
            JobKind::Status => "status",
        }
    }

    /// The ids, for an error that tells the caller what it may use instead.
    pub fn list() -> String {
        JobKind::ALL.iter().map(|k| k.id()).collect::<Vec<_>>().join(", ")
    }

    /// Case and surrounding spaces do not matter: `Status` and `status ` are status.
    pub fn parse(text: &str) -> Option<JobKind> {
        Some(match text.trim().to_ascii_lowercase().as_str() {
            "text" => JobKind::Text,
            "code" => JobKind::Code,
            "image" => JobKind::Image,
            "status" => JobKind::Status,
            _ => return None,
        })
    }
}

impl std::fmt::Display for JobKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.id())
    }
}

/// Settings the app reads itself. A theme `fields` map may not use these names: `kind` would
/// rewrite the job type on the way to the app, the others would change the print behind the
/// caller's back. `font` is not here: the banner theme reads it as one of its own fields, and a
/// typeface cannot change what kind of job this is.
const RESERVED: [&str; 10] = ["kind", "body", "theme", "size", "align", "invert", "copies", "density", "lengthwise", "length_mm"];

/// The settings of the paragraphs and of the joined QR code start with these. A theme never sees them.
const PARAGRAPH_PREFIX: &str = "para.";
const QR_PREFIX: &str = "qr_";

pub fn is_reserved(key: &str) -> bool {
    let key = key.trim();
    RESERVED.contains(&key) || key.starts_with(PARAGRAPH_PREFIX) || key.starts_with(QR_PREFIX)
}

/// One paragraph of a text job, as the caller wrote it: the app checks the values. An empty string
/// means "not said".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParagraphSpec {
    /// May hold several lines. Empty, it leaves a blank line.
    pub text: String,
    /// A font id: sans (default), bold, mono, serif, script, old-english, stencil, impact…
    pub font: String,
    /// Points, 5 to 96, or small, medium (default), large, xl.
    pub size: String,
    /// left (default), center or right.
    pub align: String,
    pub bold: bool,
    /// White on a black band.
    pub invert: bool,
    /// Beside the paragraph before it, on the same row, instead of under it.
    pub beside: bool,
    /// How much of its row it takes, next to the others on that row; 1 when not said.
    pub share: String,
    /// The shape drawn round it, or "same" to be inside the one of the paragraph before.
    pub decoration: String,
    /// The shape is black, with the text in white. So is one round a paragraph that is `invert`.
    pub filled: bool,
    /// Its measures and its line, as `key=value` with `;` between: see `render::shape::Deco::apply`.
    pub shape: String,
    /// Its width and the height of its row, in millimetres. Not said, they are as big as it takes.
    pub width_mm: String,
    pub height_mm: String,
    /// top, middle (default) or bottom, in a part taller than the text.
    pub valign: String,
}

/// A QR code to join to the ticket, as the caller wrote it. An empty string means "not said".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QrSpec {
    /// text (default), link or wifi.
    pub kind: String,
    /// The text or the link.
    pub data: String,
    /// For wifi: the network, its password and wpa (default), wep or open.
    pub ssid: String,
    pub password: String,
    pub security: String,
    pub hidden: bool,
    /// below (default), above, left or right. Beside only plain text and paragraphs.
    pub position: String,
    /// small, medium (default) or large.
    pub size: String,
    /// left, center (default) or right, for a code above or below.
    pub align: String,
    /// A line printed under the code.
    pub caption: String,
}

/// A text as one setting line.
fn escape(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n").replace('\\', "\\\\").replace('\n', "\\n")
}

/// The text [`escape`] was given. A backslash before anything else stands for itself.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Job {
    pub kind: JobKind,
    pub params: BTreeMap<String, String>,
    pub body: String,
}

impl Job {
    /// A job of a known kind. A typo here is a bug in one of our own programs, not user input, so
    /// it panics: `Job::parse` is the fallible door for what arrives from outside.
    pub fn new(kind: &str) -> Job {
        Job { kind: JobKind::parse(kind).unwrap_or_else(|| panic!("unknown job kind '{kind}'")), ..Job::default() }
    }

    pub fn param(mut self, key: &str, value: impl ToString) -> Job {
        self.params.insert(key.into(), value.to_string().replace(['\r', '\n'], " "));
        self
    }

    pub fn body(mut self, body: impl Into<String>) -> Job {
        self.body = body.into();
        self
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.params.get(key).map(String::as_str).filter(|v| !v.is_empty())
    }

    /// "1", "true", "yes" and "on" are true; anything else, or nothing, is false.
    pub fn flag(&self, key: &str) -> bool {
        self.get(key).is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
    }

    pub fn number(&self, key: &str) -> Option<f32> {
        self.get(key)?.trim().parse().ok()
    }

    /// The theme fields of the job: every setting that is not one of the app's own.
    pub fn fields(&self) -> BTreeMap<String, String> {
        self.params.iter().filter(|(k, _)| !is_reserved(k)).map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    /// A text setting that is only written when it says something.
    fn text_setting(self, key: String, value: &str) -> Job {
        if value.is_empty() { self } else { self.param(&key, escape(value)) }
    }

    fn flag_setting(self, key: String, on: bool) -> Job {
        if on { self.param(&key, true) } else { self }
    }

    fn text_of(&self, key: &str) -> String {
        self.get(key).map(unescape).unwrap_or_default()
    }

    /// How many paragraphs the job has: they are numbered from 1 with no hole.
    fn paragraph_count(&self) -> usize {
        (1..).take_while(|n| self.has_prefix(&format!("{PARAGRAPH_PREFIX}{n}."))).count()
    }

    fn has_prefix(&self, prefix: &str) -> bool {
        self.params.keys().any(|k| k.starts_with(prefix))
    }

    /// Add a paragraph after the ones already there.
    pub fn paragraph(self, p: &ParagraphSpec) -> Job {
        let at = format!("{PARAGRAPH_PREFIX}{}.", self.paragraph_count() + 1);
        // The text is written even when empty: it is what makes a blank paragraph exist.
        self.param(&format!("{at}text"), escape(&p.text))
            .text_setting(format!("{at}font"), &p.font)
            .text_setting(format!("{at}size"), &p.size)
            .text_setting(format!("{at}align"), &p.align)
            .flag_setting(format!("{at}bold"), p.bold)
            .flag_setting(format!("{at}invert"), p.invert)
            .flag_setting(format!("{at}beside"), p.beside)
            .text_setting(format!("{at}share"), &p.share)
            .text_setting(format!("{at}decoration"), &p.decoration)
            .flag_setting(format!("{at}filled"), p.filled)
            .text_setting(format!("{at}shape"), &p.shape)
            .text_setting(format!("{at}width_mm"), &p.width_mm)
            .text_setting(format!("{at}height_mm"), &p.height_mm)
            .text_setting(format!("{at}valign"), &p.valign)
    }

    /// The paragraphs, in order; none for a job whose text is its body.
    pub fn paragraphs(&self) -> Vec<ParagraphSpec> {
        (1..=self.paragraph_count())
            .map(|n| {
                let key = |name: &str| format!("{PARAGRAPH_PREFIX}{n}.{name}");
                ParagraphSpec {
                    text: self.text_of(&key("text")),
                    font: self.text_of(&key("font")),
                    size: self.text_of(&key("size")),
                    align: self.text_of(&key("align")),
                    bold: self.flag(&key("bold")),
                    invert: self.flag(&key("invert")),
                    beside: self.flag(&key("beside")),
                    share: self.text_of(&key("share")),
                    decoration: self.text_of(&key("decoration")),
                    filled: self.flag(&key("filled")),
                    shape: self.text_of(&key("shape")),
                    width_mm: self.text_of(&key("width_mm")),
                    height_mm: self.text_of(&key("height_mm")),
                    valign: self.text_of(&key("valign")),
                }
            })
            .collect()
    }

    /// Set along the paper instead of across it: `Some(None)` as long as its text, `Some(Some(mm))`
    /// a fixed length.
    pub fn lengthwise(&self) -> Result<Option<Option<u16>>, String> {
        if !self.flag("lengthwise") {
            return Ok(None);
        }
        let Some(said) = self.get("length_mm") else { return Ok(Some(None)) };
        let mm = said.parse::<f32>().ok().filter(|mm| (10.0..=150.0).contains(mm)).ok_or("'length_mm' goes from 10 to 150")?;
        Ok(Some(Some(mm.round() as u16)))
    }

    /// Join a QR code to the ticket. (A job that only prints a code is the `code` kind.)
    pub fn qr_code(self, qr: &QrSpec) -> Job {
        let key = |name: &str| format!("{QR_PREFIX}{name}");
        // Written even when empty, so that a code with nothing in it is refused and not forgotten.
        self.param(&key("data"), escape(&qr.data))
            .text_setting(key("type"), &qr.kind)
            .text_setting(key("ssid"), &qr.ssid)
            .text_setting(key("password"), &qr.password)
            .text_setting(key("security"), &qr.security)
            .flag_setting(key("hidden"), qr.hidden)
            .text_setting(key("position"), &qr.position)
            .text_setting(key("size"), &qr.size)
            .text_setting(key("align"), &qr.align)
            .text_setting(key("caption"), &qr.caption)
    }

    /// The code to join to the ticket, when the job has one.
    pub fn qr(&self) -> Option<QrSpec> {
        if !self.has_prefix(QR_PREFIX) {
            return None;
        }
        let text = |name: &str| self.text_of(&format!("{QR_PREFIX}{name}"));
        Some(QrSpec {
            kind: text("type"),
            data: text("data"),
            ssid: text("ssid"),
            password: text("password"),
            security: text("security"),
            hidden: self.flag(&format!("{QR_PREFIX}hidden")),
            position: text("position"),
            size: text("size"),
            align: text("align"),
            caption: text("caption"),
        })
    }

    pub fn encode(&self) -> String {
        let mut out = format!("kind={}\n", self.kind.id());
        for (k, v) in &self.params {
            out.push_str(&format!("{k}={v}\n"));
        }
        out.push('\n');
        out.push_str(&self.body);
        out
    }

    pub fn parse(payload: &str) -> Result<Job, String> {
        let (head, body) = match payload.split_once("\n\n") {
            Some((h, b)) => (h, b),
            None => (payload.trim_end_matches('\n'), ""),
        };
        let mut kind = None;
        let mut params = BTreeMap::new();
        for line in head.lines() {
            let line = line.trim_end_matches('\r');
            if line.is_empty() {
                continue;
            }
            let (k, v) = line.split_once('=').ok_or_else(|| format!("bad setting line: {line}"))?;
            if k.trim() == "kind" {
                // The first kind wins: a `kind` smuggled in through the settings (a theme field
                // map, say) must not turn a text job into something else.
                if kind.is_none() {
                    let raw = v.trim();
                    kind = Some(JobKind::parse(raw).ok_or_else(|| format!("unknown job kind '{raw}' (use {})", JobKind::list()))?);
                }
            } else {
                params.insert(k.trim().to_string(), v.to_string());
            }
        }
        let Some(kind) = kind else { return Err("the job has no kind".into()) };
        Ok(Job { kind, params, body: body.to_string() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_survives_the_trip_with_its_settings_and_a_multiline_body() {
        let job = Job::new("text").param("font", "mono").param("invert", true).body("line one\n\nline three = 3\n");
        let back = Job::parse(&job.encode()).unwrap();
        assert_eq!(back, job);
        assert_eq!(back.get("font"), Some("mono"));
        assert!(back.flag("invert") && !back.flag("missing"));
    }

    #[test]
    fn settings_cannot_smuggle_a_new_line_and_numbers_are_read() {
        let job = Job::new("image").param("path", "a\nb").param("brightness", "0.25").param("contrast", "x");
        assert_eq!(job.get("path"), Some("a b"));
        assert_eq!(job.number("brightness"), Some(0.25));
        assert_eq!(job.number("contrast"), None);
    }

    #[test]
    fn bad_payloads_are_refused_with_a_reason() {
        assert!(Job::parse("font=mono\n\nhi").unwrap_err().contains("no kind"));
        assert!(Job::parse("kind=text\nnot a setting\n\nhi").unwrap_err().contains("bad setting"));
        let status = Job::parse("kind=status").unwrap();
        assert_eq!((status.kind.id(), status.body.as_str()), ("status", ""));
        let err = Job::parse("kind=hologram").unwrap_err();
        assert!(err.contains("unknown job kind 'hologram'"), "{err}");
        for id in ["text", "code", "image", "status"] {
            assert!(err.contains(id), "the error lists {id}: {err}");
        }
    }

    #[test]
    fn a_kind_is_read_whatever_its_case_and_spaces() {
        for text in ["Status", " STATUS ", "status"] {
            assert_eq!(Job::parse(&format!("kind={text}")).unwrap().kind, JobKind::Status, "{text}");
        }
        assert_eq!(JobKind::parse("Text"), Some(JobKind::Text));
        assert_eq!(JobKind::parse(" image\n"), Some(JobKind::Image));
        assert_eq!(JobKind::parse("code "), Some(JobKind::Code));
        assert_eq!(JobKind::parse(""), None);
        assert_eq!(JobKind::parse("hologram"), None);
    }

    #[test]
    fn a_kind_hidden_in_the_settings_cannot_rewrite_the_job() {
        // A theme field map lands in `params`; encoding then parsing it back must keep the type.
        let job = Job::new("text").param("kind", "hologram").body("hello");
        assert_eq!(Job::parse(&job.encode()).unwrap().kind, JobKind::Text);
        // The field is not offered to the theme either.
        assert_eq!(job.fields().get("kind"), None);
        let fields = Job::new("text").param("theme", "receipt").param("store", "SHOP").param("copies", 2).fields();
        assert_eq!(fields.get("store").map(String::as_str), Some("SHOP"));
        assert!(fields.get("theme").is_none() && fields.get("copies").is_none());
        // The banner theme picks its typeface from a field called `font`: it must survive.
        assert_eq!(Job::new("text").param("font", "mono").fields().get("font").map(String::as_str), Some("mono"));
    }

    #[test]
    fn paragraphs_and_a_code_survive_the_trip() {
        let list = vec![
            ParagraphSpec { text: "HELLO\nWORLD".into(), font: "impact".into(), size: "24".into(), align: "center".into(), invert: true, beside: true, share: "2.5".into(), decoration: "heart".into(), filled: true, shape: "sides=5;line=dashed".into(), width_mm: "30".into(), height_mm: "12.5".into(), valign: "top".into(), ..ParagraphSpec::default() },
            ParagraphSpec::default(),
            ParagraphSpec { text: r"C:\new = \\nas\n".into(), bold: true, ..ParagraphSpec::default() },
        ];
        let qr = QrSpec { kind: "wifi".into(), ssid: "Home; 2".into(), password: r"a\nb=c ".into(), hidden: true, position: "left".into(), ..QrSpec::default() };
        let mut job = Job::new("text").param("copies", 2);
        for p in &list {
            job = job.paragraph(p);
        }
        let back = Job::parse(&job.qr_code(&qr).encode()).unwrap();
        assert_eq!(back.paragraphs(), list);
        assert_eq!(back.qr(), Some(qr));
        assert_eq!((back.get("copies"), back.body.as_str()), (Some("2"), ""));
        assert!(back.fields().is_empty(), "none of it is offered to a theme");
    }

    #[test]
    fn paragraphs_stay_in_order_past_nine_and_an_old_job_has_none() {
        let mut job = Job::new("text");
        for n in 1..=12 {
            job = job.paragraph(&ParagraphSpec { text: n.to_string(), ..ParagraphSpec::default() });
        }
        let read: Vec<String> = Job::parse(&job.encode()).unwrap().paragraphs().into_iter().map(|p| p.text).collect();
        assert_eq!(read, (1..=12).map(|n| n.to_string()).collect::<Vec<_>>());
        let old = Job::parse("kind=text\nfont=mono\nstore=SHOP\n\nhi").unwrap();
        assert!(old.paragraphs().is_empty() && old.qr().is_none());
        assert_eq!(old.fields().len(), 2);
    }
}
