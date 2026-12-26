//! Text to bitmap, with the fonts the system ships.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use fontdue::layout::{CoordinateSystem, HorizontalAlign, Layout, LayoutSettings, TextStyle, WrapStyle};
use fontdue::{Font, FontSettings};

use super::faces;
use super::inline::Drawn;
use super::svg;
use crate::protocol::{Bitmap, WIDTH_DOTS};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontChoice {
    Sans,
    Bold,
    Mono,
    Serif,
    Script,
    /// Fonts the themes use; each falls back to a plainer family when Windows lacks it.
    OldEnglish,
    Stencil,
    Impact,
    Playbill,
    Typewriter,
    Chancery,
    Papyrus,
    Ocr,
    Marker,
    /// Windows' symbol font: ✂ ✈ ★ ♈ …
    Symbols,
    /// A family of this computer, by its name. One it does not have prints in the closest letters.
    Installed(&'static str),
    /// The bold file of such a family. It is what "Bold" prints with, never what a label asks for.
    InstalledBold(&'static str),
}

impl FontChoice {
    /// Every kind of face the tickets ask for, whatever the computer, in display order. The first entry is the default of
    /// `TextOpts`; keep it there so a fresh install still prints the same ticket.
    pub const ALL: [FontChoice; 15] = [
        FontChoice::Sans,
        FontChoice::Bold,
        FontChoice::Mono,
        FontChoice::Serif,
        FontChoice::Script,
        FontChoice::OldEnglish,
        FontChoice::Stencil,
        FontChoice::Impact,
        FontChoice::Playbill,
        FontChoice::Typewriter,
        FontChoice::Chancery,
        FontChoice::Papyrus,
        FontChoice::Ocr,
        FontChoice::Marker,
        FontChoice::Symbols,
    ];

    /// Stable machine id. The first five are the slugs the CLI already accepts; the others keep
    /// the same lowercase/hyphen shape. Never rename one: ids are saved and typed by people.
    pub fn id(self) -> &'static str {
        match self {
            FontChoice::Sans => "sans",
            FontChoice::Bold => "bold",
            FontChoice::Mono => "mono",
            FontChoice::Serif => "serif",
            FontChoice::Script => "script",
            FontChoice::OldEnglish => "old-english",
            FontChoice::Stencil => "stencil",
            FontChoice::Impact => "impact",
            FontChoice::Playbill => "playbill",
            FontChoice::Typewriter => "typewriter",
            FontChoice::Chancery => "chancery",
            FontChoice::Papyrus => "papyrus",
            FontChoice::Ocr => "ocr",
            FontChoice::Marker => "marker",
            FontChoice::Symbols => "symbols",
            FontChoice::Installed(name) | FontChoice::InstalledBold(name) => name,
        }
    }

    /// Look up by id. The two aliases the CLI has always accepted stay accepted.
    pub fn by_id(id: &str) -> Option<Self> {
        Some(match id {
            "sans" => FontChoice::Sans,
            "bold" => FontChoice::Bold,
            "mono" | "monospace" => FontChoice::Mono,
            "serif" => FontChoice::Serif,
            "script" | "handwriting" => FontChoice::Script,
            "old-english" => FontChoice::OldEnglish,
            "stencil" => FontChoice::Stencil,
            "impact" => FontChoice::Impact,
            "playbill" => FontChoice::Playbill,
            "typewriter" => FontChoice::Typewriter,
            "chancery" => FontChoice::Chancery,
            "papyrus" => FontChoice::Papyrus,
            "ocr" => FontChoice::Ocr,
            "marker" => FontChoice::Marker,
            "symbols" => FontChoice::Symbols,
            name => FontChoice::Installed(faces::by_name(name)?.family),
        })
    }

    /// The typeface of a saved label. One that this computer does not have keeps its name, for the
    /// computer that has it.
    pub fn saved(id: &str) -> Self {
        let name = id.trim();
        FontChoice::by_id(name).unwrap_or(if name.is_empty() { FontChoice::Sans } else { FontChoice::Installed(faces::intern(name)) })
    }

    /// The bold file of this face, when it has one.
    pub(super) fn heavier(self) -> Option<Self> {
        match self {
            FontChoice::Sans => Some(FontChoice::Bold),
            FontChoice::Installed(name) => faces::by_name(name).filter(|f| f.has_bold()).map(|_| FontChoice::InstalledBold(name)),
            _ => None,
        }
    }

    /// The family of this computer it prints with, as the list of typefaces calls it.
    pub fn family(self) -> &'static str {
        static KNOWN: OnceLock<Mutex<HashMap<FontChoice, &'static str>>> = OnceLock::new();
        if let FontChoice::Installed(name) | FontChoice::InstalledBold(name) = self {
            return name;
        }
        let known = KNOWN.get_or_init(Default::default);
        if let Some(name) = known.lock().unwrap().get(&self) {
            return *name;
        }
        let name = load(self).ok().and_then(|f| faces::family_of_file(&f.face)).unwrap_or(self.display_name());
        known.lock().unwrap().insert(self, name);
        name
    }

    /// The name on a chip: plain words, not enum spellings. `label()` is deliberately left alone —
    /// it is the string presets have saved for years, so changing it would orphan them.
    pub fn display_name(self) -> &'static str {
        match self {
            FontChoice::Sans => "Sans",
            FontChoice::Bold => "Bold",
            FontChoice::Mono => "Monospaced",
            FontChoice::Serif => "Serif",
            FontChoice::Script => "Handwriting",
            FontChoice::OldEnglish => "Old English",
            FontChoice::Stencil => "Stencil",
            FontChoice::Impact => "Impact",
            FontChoice::Playbill => "Newspaper",
            FontChoice::Typewriter => "Typewriter",
            FontChoice::Chancery => "Chancery",
            FontChoice::Papyrus => "Papyrus",
            FontChoice::Ocr => "OCR",
            FontChoice::Marker => "Marker",
            FontChoice::Symbols => "Symbols",
            FontChoice::Installed(name) | FontChoice::InstalledBold(name) => name,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FontChoice::Sans => "Sans",
            FontChoice::Bold => "Bold",
            FontChoice::Mono => "Mono",
            FontChoice::Serif => "Serif",
            FontChoice::Script => "Script",
            FontChoice::OldEnglish => "Old English",
            FontChoice::Stencil => "Stencil",
            FontChoice::Impact => "Impact",
            FontChoice::Playbill => "Playbill",
            FontChoice::Typewriter => "Typewriter",
            FontChoice::Chancery => "Chancery",
            FontChoice::Papyrus => "Papyrus",
            FontChoice::Ocr => "OCR",
            FontChoice::Marker => "Marker",
            FontChoice::Symbols => "Symbols",
            FontChoice::Installed(name) | FontChoice::InstalledBold(name) => name,
        }
    }

    fn files(self) -> &'static [&'static str] {
        match self {
            FontChoice::Sans => &["segoeui.ttf", "arial.ttf", "calibri.ttf", "tahoma.ttf"],
            FontChoice::Bold => &["segoeuib.ttf", "arialbd.ttf", "calibrib.ttf", "tahomabd.ttf"],
            FontChoice::Mono => &["consola.ttf", "cour.ttf", "lucon.ttf"],
            FontChoice::Serif => &["georgia.ttf", "times.ttf", "cambria.ttc"],
            FontChoice::Script => &["segoepr.ttf", "comic.ttf", "ink free.ttf", "inkfree.ttf"],
            FontChoice::OldEnglish => &["OLDENGL.TTF", "georgiab.ttf", "timesbd.ttf", "arialbd.ttf"],
            FontChoice::Stencil => &["STENCIL.TTF", "impact.ttf", "arialbd.ttf"],
            FontChoice::Impact => &["impact.ttf", "ariblk.ttf", "arialbd.ttf"],
            FontChoice::Playbill => &["PLAYBILL.TTF", "impact.ttf", "arialbd.ttf"],
            FontChoice::Typewriter => &["cour.ttf", "couri.ttf", "consola.ttf"],
            FontChoice::Chancery => &["LCALLIG.TTF", "MTCORSVA.TTF", "FRSCRIPT.TTF", "segoepr.ttf", "georgiai.ttf"],
            FontChoice::Papyrus => &["PAPYRUS.TTF", "GARA.TTF", "georgia.ttf", "times.ttf"],
            FontChoice::Ocr => &["OCRAEXT.TTF", "consola.ttf", "cour.ttf"],
            FontChoice::Marker => &["MAGNETOB.TTF", "segoepr.ttf", "comic.ttf", "arialbd.ttf"],
            FontChoice::Symbols => &["seguisym.ttf", "segoeui.ttf", "arial.ttf"],
            FontChoice::Installed(_) | FontChoice::InstalledBold(_) => &[],
        }
    }

    /// Faces the other systems ship, tried after [`FontChoice::files`]. macOS keeps its extra
    /// faces in `Fonts/Supplemental`; Linux has DejaVu and Liberation, which are what a stock
    /// Ubuntu image carries (and what `ci.yml` installs). Every choice ends on a plain sans, so
    /// text always draws somewhere.
    fn others(self) -> &'static [&'static str] {
        match self {
            FontChoice::Sans => &["arial.ttf", "helvetica.ttc", "dejavusans.ttf", "liberationsans-regular.ttf"],
            FontChoice::Bold => &["arial bold.ttf", "dejavusans-bold.ttf", "liberationsans-bold.ttf"],
            FontChoice::Mono => &["courier new.ttf", "menlo.ttc", "dejavusansmono.ttf", "liberationmono-regular.ttf"],
            FontChoice::Serif => &["times new roman.ttf", "georgia.ttf", "dejavuserif.ttf", "liberationserif-regular.ttf"],
            FontChoice::Script => &["comic sans ms.ttf", "dejavusans-oblique.ttf", "dejavusans.ttf"],
            FontChoice::OldEnglish => &["arial bold.ttf", "dejavusans-bold.ttf", "dejavusans.ttf"],
            FontChoice::Stencil => &["stencil.ttf", "arial bold.ttf", "dejavusans-bold.ttf"],
            FontChoice::Impact => &["impact.ttf", "arial bold.ttf", "dejavusans-bold.ttf"],
            FontChoice::Playbill => &["impact.ttf", "arial bold.ttf", "dejavusans-bold.ttf"],
            FontChoice::Typewriter => &["courier new.ttf", "menlo.ttc", "dejavusansmono.ttf"],
            FontChoice::Chancery => &["comic sans ms.ttf", "dejavusans-oblique.ttf", "dejavusans.ttf"],
            FontChoice::Papyrus => &["papyrus.ttf", "georgia.ttf", "dejavuserif.ttf"],
            FontChoice::Ocr => &["courier new.ttf", "dejavusansmono.ttf"],
            FontChoice::Marker => &["comic sans ms.ttf", "arial bold.ttf", "dejavusans-bold.ttf"],
            FontChoice::Symbols => &["arial unicode.ttf", "dejavusans.ttf"],
            FontChoice::Installed(_) | FontChoice::InstalledBold(_) => &[],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

impl Align {
    pub const ALL: [Align; 3] = [Align::Left, Align::Center, Align::Right];

    pub fn id(self) -> &'static str {
        match self {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
        }
    }

    /// By the name a job uses.
    pub fn by_id(id: &str) -> Option<Align> {
        Some(match id.trim().to_ascii_lowercase().as_str() {
            "left" => Align::Left,
            "center" | "centre" => Align::Center,
            "right" => Align::Right,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextOpts {
    /// Glyph height in dots (203 dpi: 32 dots is about 4 mm).
    pub px: f32,
    pub font: FontChoice,
    pub align: Align,
    /// White on black.
    pub invert: bool,
    /// Break anywhere instead of at spaces; for terminal output and fixed columns.
    pub break_anywhere: bool,
    /// Extra dots between lines.
    pub line_gap: f32,
    /// Blank dots above and below the text.
    pub margin_y: f32,
    /// Blank dots left and right of the text.
    pub margin_x: f32,
}

impl Default for TextOpts {
    fn default() -> Self {
        TextOpts { px: 32.0, font: FontChoice::Sans, align: Align::Left, invert: false, break_anywhere: false, line_gap: 0.0, margin_y: MARGIN, margin_x: MARGIN }
    }
}

const MARGIN: f32 = 8.0;

/// The directories searched for fonts, in order. Windows keeps `WINDIR\Fonts`, which is where the
/// app has always looked; macOS and Linux have their stock places. `TRONIC_FONT_DIR` replaces the
/// list, for a test that wants a known set of faces.
fn font_dirs() -> Vec<PathBuf> {
    if let Some(d) = std::env::var_os("TRONIC_FONT_DIR") {
        return vec![PathBuf::from(d)];
    }
    if cfg!(windows) {
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
        vec![PathBuf::from(windir).join("Fonts")]
    } else if cfg!(target_os = "macos") {
        let mut dirs = vec![PathBuf::from("/System/Library/Fonts"), PathBuf::from("/System/Library/Fonts/Supplemental"), PathBuf::from("/Library/Fonts")];
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join("Library/Fonts"));
        }
        dirs
    } else {
        vec![PathBuf::from("/usr/share/fonts"), PathBuf::from("/usr/local/share/fonts")]
    }
}

/// Every font file under those directories, by lower-case name, so a list can ask for
/// "segoepr.ttf" on Windows and "dejavusans.ttf" on Linux without caring which exists.
fn font_index() -> &'static HashMap<String, PathBuf> {
    static INDEX: OnceLock<HashMap<String, PathBuf>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut map = HashMap::new();
        for dir in font_dirs() {
            collect(&dir, 0, &mut map);
        }
        map
    })
}

fn collect(dir: &Path, depth: usize, map: &mut HashMap<String, PathBuf>) {
    // Three levels is enough for the distro layouts (`truetype/dejavu/DejaVuSans.ttf`); the cap
    // also stops a symlink loop from running away.
    if depth > 3 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, depth + 1, map);
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        let name = name.to_ascii_lowercase();
        if [".ttf", ".ttc", ".otf"].iter().any(|e| name.ends_with(e)) {
            map.entry(name).or_insert(path);
        }
    }
}

/// Tried by every choice after its own list, so text draws as soon as the system has one plain
/// sans: a name tag set in Arial is the wrong face, which is better than no ticket.
const LAST_RESORT: &[&str] = &["arial.ttf", "segoeui.ttf", "helvetica.ttc", "dejavusans.ttf", "liberationsans-regular.ttf"];

/// A face and the file it came from. Printing needs only the face; the chooser also shows the
/// file, so a missing "Old English" never masquerades as the real thing.
struct LoadedFont {
    font: Arc<Font>,
    face: String,
}

fn load(choice: FontChoice) -> Result<Arc<LoadedFont>, String> {
    static CACHE: OnceLock<Mutex<HashMap<FontChoice, Arc<LoadedFont>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(f) = cache.lock().unwrap().get(&choice) {
        return Ok(f.clone());
    }
    if let FontChoice::Installed(name) | FontChoice::InstalledBold(name) = choice {
        let own = faces::by_name(name).and_then(|f| f.file(matches!(choice, FontChoice::InstalledBold(_))));
        let own = own.and_then(|(bytes, index)| Font::from_bytes(bytes, FontSettings { collection_index: index, ..FontSettings::default() }).ok());
        let loaded = match own {
            Some(font) => Arc::new(LoadedFont { font: Arc::new(font), face: name.to_string() }),
            None => load(faces::closest(name))?,
        };
        cache.lock().unwrap().insert(choice, loaded.clone());
        return Ok(loaded);
    }
    let index = font_index();
    for name in choice.files().iter().chain(choice.others()).chain(LAST_RESORT.iter()) {
        let Some(path) = index.get(&name.to_ascii_lowercase()) else { continue };
        let Ok(bytes) = std::fs::read(path) else { continue };
        if let Ok(f) = Font::from_bytes(bytes, FontSettings::default()) {
            let face = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| name.to_string());
            let loaded = Arc::new(LoadedFont { font: Arc::new(f), face });
            cache.lock().unwrap().insert(choice, loaded.clone());
            return Ok(loaded);
        }
    }
    let dirs: Vec<String> = font_dirs().iter().map(|d| d.display().to_string()).collect();
    Err(format!("no {} font found in {}", choice.label(), dirs.join(", ")))
}

fn font(choice: FontChoice) -> Result<Arc<Font>, String> {
    Ok(load(choice)?.font.clone())
}

/// The chip caption for the face fontdue actually opened. A stand-in is marked `(fallback)`
/// so a machine without the advertised face never pretends it has it.
fn face_caption(face: &str, original: bool) -> String {
    if original { face.to_string() } else { format!("{face} (fallback)") }
}

impl FontChoice {
    /// True only when the file fontdue opened is the face this choice advertises. The later names
    /// in files() are replacements (Old English -> georgiab.ttf, Stencil -> impact.ttf, ...),
    /// so matching any of them would hide a missing face instead of flagging the fallback.
    fn is_original_face(self, loaded_face: &str) -> bool {
        self.files().first().is_some_and(|n| n.eq_ignore_ascii_case(loaded_face))
    }

    /// The file fontdue really loaded, with a marker when it came from a fallback list instead of
    /// the face's own files. Shown under the chips: "Arial (fallback)" tells the truth about a
    /// machine that lacks the advertised face.
    pub fn resolved_face(self) -> String {
        match load(self) {
            Ok(loaded) => face_caption(&loaded.face, loaded.face == self.id() || self.is_original_face(&loaded.face)),
            Err(_) => "unavailable".into(),
        }
    }

    /// A tiny "Aa" rasterized by the very same face and threshold as a printed ticket, for the
    /// chooser's chip. It never records drawn strings, so themed tickets keep their own field
    /// attribution. Cached: a view rebuild asks for all fifteen on every frame.
    pub fn sample_bitmap(self) -> Result<Bitmap, String> {
        static CACHE: OnceLock<Mutex<HashMap<FontChoice, Bitmap>>> = OnceLock::new();
        let cache = CACHE.get_or_init(Default::default);
        if let Some(b) = cache.lock().unwrap().get(&self) {
            return Ok(b.clone());
        }
        let loaded = load(self)?;
        let (w, h, margin, px) = (48usize, 30usize, 2.0f32, 22.0f32);
        let mut layout = Layout::new(CoordinateSystem::PositiveYDown);
        layout.reset(&LayoutSettings {
            max_width: Some((w as f32 - 2.0 * margin).max(8.0)),
            horizontal_align: HorizontalAlign::Center,
            line_height: 1.0,
            ..LayoutSettings::default()
        });
        layout.append(&[&*loaded.font], &TextStyle::new("Aa", px, 0));
        let mut gray = vec![255u8; w * h];
        for glyph in layout.glyphs() {
            if glyph.width == 0 || glyph.height == 0 { continue }
            let (metrics, coverage) = loaded.font.rasterize_config(glyph.key);
            for gy in 0..metrics.height {
                for gx in 0..metrics.width {
                    let x = (glyph.x + margin) as i64 + gx as i64;
                    let y = (glyph.y + margin) as i64 + gy as i64;
                    if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 { continue }
                    let cell = &mut gray[y as usize * w + x as usize];
                    *cell = (*cell).min(255 - coverage[gy * metrics.width + gx]);
                }
            }
        }
        let mut bitmap = Bitmap::blank_at(w, h);
        for y in 0..h {
            for x in 0..w {
                if gray[y * w + x] < 128 { bitmap.set(x, y); }
            }
        }
        cache.lock().unwrap().insert(self, bitmap.clone());
        Ok(bitmap)
    }
}

/// The columns between which a bitmap has ink, or `None` when it is blank.
pub fn ink_span(b: &Bitmap) -> Option<(usize, usize)> {
    let mut span: Option<(usize, usize)> = None;
    for y in 0..b.height {
        for x in 0..WIDTH_DOTS {
            if b.get(x, y) {
                span = Some(match span {
                    None => (x, x),
                    Some((a, z)) => (a.min(x), z.max(x)),
                });
            }
        }
    }
    span
}

thread_local! {
    /// The strings drawn since the last [`take_drawn`], while [`record_drawn`] is on: how a themed
    /// ticket finds which part of itself (a field, the text) each element shows.
    static DRAWN: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
}

/// Start (or stop) remembering the strings that are drawn.
pub fn record_drawn(on: bool) {
    DRAWN.with(|d| *d.borrow_mut() = on.then(Vec::new));
}

/// The strings drawn since the last call.
pub fn take_drawn() -> Vec<String> {
    DRAWN.with(|d| d.borrow_mut().as_mut().map(std::mem::take).unwrap_or_default())
}

/// A typeface of symbols may keep its signs apart from the letters that type them, 0xF000 further on.
fn in_symbols(font: &Font, c: char) -> char {
    let there = |c: char| font.lookup_glyph_index(c) != 0;
    if !(' '..='\u{ff}').contains(&c) || there(c) {
        return c;
    }
    char::from_u32(0xF000 + c as u32).filter(|s| there(*s)).unwrap_or(c)
}

/// The text as this typeface can draw it.
fn typed<'a>(font: &Font, text: &'a str) -> Cow<'a, str> {
    // One look at a letter is enough for almost every typeface.
    if font.lookup_glyph_index('a') != 0 { Cow::Borrowed(text) } else { Cow::Owned(text.chars().map(|c| in_symbols(font, c)).collect()) }
}

/// A letter or a pictogram in its place, inside the margins of its text.
struct Mark {
    x: f32,
    y: f32,
    width: usize,
    height: usize,
    /// 0 is paper, 255 is ink.
    coverage: Vec<u8>,
}

/// The side of a pictogram among letters of this size: a little taller than a capital, as emoji are.
fn icon_side(px: f32) -> f32 {
    (px * 0.9).round().max(8.0)
}

/// Blank dots left and right of a code or a picture in a line, and above and below it.
pub(super) const OBJECT_GAP: usize = 4;

fn object_of(c: char, objects: &[Drawn]) -> Option<&Bitmap> {
    objects.get(svg::object_of_char(c)?).map(|d| &d.0)
}

/// The room a character takes on its line, a pictogram or an object included.
fn advance(font: &Font, c: char, px: f32, objects: &[Drawn]) -> f32 {
    if let Some(o) = object_of(c, objects) {
        (o.width + 2 * OBJECT_GAP) as f32
    } else if svg::icon_of_char(c).is_some() {
        icon_side(px) + (px * 0.1).ceil()
    } else {
        font.metrics(c, px).advance_width.ceil()
    }
}

/// Letters only: their height, and where each one goes.
fn lay(font: &Font, text: &str, opts: &TextOpts, room: f32) -> (f32, Vec<Mark>) {
    let mut layout = Layout::new(CoordinateSystem::PositiveYDown);
    layout.reset(&LayoutSettings {
        max_width: Some(room),
        wrap_style: if opts.break_anywhere { WrapStyle::Letter } else { WrapStyle::Word },
        horizontal_align: match opts.align {
            Align::Left => HorizontalAlign::Left,
            Align::Center => HorizontalAlign::Center,
            Align::Right => HorizontalAlign::Right,
        },
        line_height: 1.0 + opts.line_gap / opts.px.max(1.0),
        ..LayoutSettings::default()
    });
    layout.append(&[font], &TextStyle::new(text, opts.px, 0));
    let marks = layout
        .glyphs()
        .iter()
        .filter(|g| g.width > 0 && g.height > 0)
        .map(|g| {
            let (metrics, coverage) = font.rasterize_config(g.key);
            Mark { x: g.x, y: g.y, width: metrics.width, height: metrics.height, coverage }
        })
        .collect();
    (layout.height(), marks)
}

/// The box of an object on its ticket: left, top, width, height.
pub(super) type ObjectBox = (usize, usize, usize, usize);

/// A place the caret can stand: its column, and the top and height of its line, in dots. Also how wide
/// the character after it is, and how far a tall code or picture makes the line go over and under.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stop {
    pub x: f32,
    pub y: f32,
    pub h: f32,
    pub w: f32,
    pub over: f32,
}

/// What [`lay_with_icons`] sets out: the height, the ink, the boxes of the objects, and a stop before
/// each character and at the end of each line of the text.
struct Laid {
    tall: f32,
    marks: Vec<Mark>,
    boxes: Vec<ObjectBox>,
    stops: Vec<Stop>,
}

/// Letters, pictograms and objects. A line is as tall as its tallest object. fontdue only places the glyphs of a font, so the lines are broken here,
/// at spaces and inside a word longer than a line, with the measures fontdue uses.
fn lay_with_icons(font: &Font, text: &str, opts: &TextOpts, room: f32, objects: &[Drawn]) -> Result<Laid, String> {
    let px = opts.px;
    let metrics = font.horizontal_line_metrics(px).ok_or("this typeface has no line height")?;
    let step = metrics.new_line_size.ceil() * (1.0 + opts.line_gap / px.max(1.0));
    // Each line, and whether the text itself ends it there.
    let mut lines: Vec<(Vec<char>, bool)> = Vec::new();
    for hard in text.split('\n') {
        let (mut line, mut at) = (Vec::new(), 0.0);
        for word in hard.split_inclusive(' ') {
            let ink: f32 = word.trim_end().chars().map(|c| advance(font, c, px, objects)).sum();
            if !line.is_empty() && at + ink > room {
                lines.push((std::mem::take(&mut line), false));
                at = 0.0;
            }
            for c in word.chars().filter(|c| !c.is_control()) {
                let wide = advance(font, c, px, objects);
                if c != ' ' && !line.is_empty() && at + wide > room {
                    lines.push((std::mem::take(&mut line), false));
                    at = 0.0;
                }
                line.push(c);
                at += wide;
            }
        }
        lines.push((line, true));
    }
    let (mut marks, mut boxes, mut stops, mut top) = (Vec::new(), Vec::new(), Vec::new(), 0.0_f32);
    let mut last = Stop::default();
    for (line, ends) in &lines {
        let tallest = line.iter().filter_map(|c| object_of(*c, objects)).map(|o| o.height + 2 * OBJECT_GAP).max().unwrap_or(0);
        let tall = step.max(tallest as f32);
        let end = line.iter().rposition(|c| *c != ' ').map_or(0, |k| k + 1);
        let wide: f32 = line[..end].iter().map(|c| advance(font, *c, px, objects)).sum();
        let mut x = match opts.align {
            Align::Left => 0.0,
            Align::Center => ((room - wide) / 2.0).floor(),
            Align::Right => room - wide,
        };
        let baseline = metrics.ascent.ceil() + (top + (tall - step) / 2.0).round();
        for (k, &c) in line.iter().enumerate() {
            let wide = advance(font, c, px, objects);
            last = Stop { x: x.min(room), y: top + (tall - step) / 2.0, h: step, w: 0.0, over: (tall - step) / 2.0 };
            stops.push(Stop { w: wide.min((room - x).max(0.0)), ..last });
            last.x = (x + wide).min(room);
            // The spaces a line ends with are not drawn, but the caret walks through them.
            if k >= end {
                x += wide;
                continue;
            }
            if let Some(o) = object_of(c, objects) {
                let (left, y) = (x.max(0.0).round() + OBJECT_GAP as f32, (top + (tall - o.height as f32) / 2.0).round());
                let coverage = (0..o.height).flat_map(|y| (0..o.width).map(move |x| (x, y))).map(|(x, y)| if o.get(x, y) { 255 } else { 0 }).collect();
                marks.push(Mark { x: left, y, width: o.width, height: o.height, coverage });
                boxes.push((left as usize, y as usize, o.width, o.height));
            } else if let Some(name) = svg::icon_of_char(c) {
                let side = icon_side(px);
                let icon = svg::icon_at(name, side as u32)?;
                let coverage = (0..icon.height).flat_map(|y| (0..icon.width).map(move |x| (x, y))).map(|(x, y)| if icon.get(x, y) { 255 } else { 0 }).collect();
                // It hangs a little under the baseline, so its middle is the middle of the capitals.
                let y = baseline - side + (px * 0.1).round();
                marks.push(Mark { x: x + ((wide - side) / 2.0).floor(), y, width: icon.width, height: icon.height, coverage });
            } else {
                let (m, coverage) = font.rasterize(c, px);
                if m.width > 0 && m.height > 0 {
                    marks.push(Mark { x: x + m.xmin as f32, y: baseline - m.height as f32 - m.ymin as f32, width: m.width, height: m.height, coverage });
                }
            }
            x += wide;
        }
        if line.is_empty() {
            last = Stop { x: x.min(room), y: top + (tall - step) / 2.0, h: step, w: 0.0, over: (tall - step) / 2.0 };
        }
        if *ends {
            stops.push(last);
        }
        top += tall;
    }
    Ok(Laid { tall: top, marks, boxes, stops })
}

/// How wide the longest word of `text` is set, in dots, counted the way the layout does (each
/// letter takes a whole number of dots).
pub(super) fn widest_word(text: &str, choice: FontChoice, px: f32, objects: &[Drawn]) -> Result<f32, String> {
    let font = font(choice)?;
    let text = typed(&font, text);
    let text = &*text;
    let width = |word: &str| word.chars().map(|c| advance(&font, c, px, objects)).sum::<f32>();
    Ok(text.split_whitespace().map(width).fold(0.0, f32::max))
}

/// How wide the longest line of `text` is when nothing makes it wrap, in dots.
pub(super) fn widest_line(text: &str, choice: FontChoice, px: f32, objects: &[Drawn]) -> Result<f32, String> {
    let font = font(choice)?;
    let text = typed(&font, text);
    let text = &*text;
    let width = |line: &str| line.trim_end().chars().map(|c| advance(&font, c, px, objects)).sum::<f32>();
    Ok(text.lines().map(width).fold(0.0, f32::max))
}

/// Text wrapped to `width` dots. An empty string is an error so the UI can say so.
///
/// The pocket rolls are 384 dots wide; a label is 112, so the paper width has to be given.
pub fn text_at(width: usize, text: &str, opts: TextOpts) -> Result<Bitmap, String> {
    Ok(flow(width, text, opts, &[])?.0)
}

/// [`text_at`], with codes and pictures standing in the text, and where each of them landed.
pub(super) fn flow(width: usize, text: &str, opts: TextOpts, objects: &[Drawn]) -> Result<(Bitmap, Vec<ObjectBox>), String> {
    if text.trim().is_empty() {
        return Err("nothing to print".into());
    }
    DRAWN.with(|d| {
        if let Some(v) = d.borrow_mut().as_mut() {
            v.push(text.to_string());
        }
    });
    let font = font(opts.font)?;
    let text = typed(&font, text);
    let text = &*text;
    let room = (width as f32 - 2.0 * opts.margin_x).max(8.0);
    let (tall, marks, mut boxes) = if text.chars().any(|c| svg::icon_of_char(c).is_some() || object_of(c, objects).is_some()) {
        let laid = lay_with_icons(&font, text, &opts, room, objects)?;
        (laid.tall, laid.marks, laid.boxes)
    } else {
        let (tall, marks) = lay(&font, text, &opts, room);
        (tall, marks, Vec::new())
    };
    for b in &mut boxes {
        b.0 += opts.margin_x as usize;
        b.1 += opts.margin_y as usize;
    }

    let height = tall.ceil() as usize + 2 * opts.margin_y as usize;
    let mut gray = vec![255u8; width * height];
    for mark in marks {
        for gy in 0..mark.height {
            for gx in 0..mark.width {
                let x = (mark.x + opts.margin_x) as i64 + gx as i64;
                let y = (mark.y + opts.margin_y) as i64 + gy as i64;
                if x < 0 || y < 0 || x >= width as i64 || y >= height as i64 {
                    continue;
                }
                let cell = &mut gray[y as usize * width + x as usize];
                *cell = (*cell).min(255 - mark.coverage[gy * mark.width + gx]);
            }
        }
    }
    let mut bitmap = Bitmap::blank_at(width, height);
    for y in 0..height {
        for x in 0..width {
            if (gray[y * width + x] < 128) != opts.invert {
                bitmap.set(x, y);
            }
        }
    }
    Ok((bitmap, boxes))
}

/// Where the caret can stand in this text as [`flow`] draws it: before each character, in the order
/// of the text, and after the last one.
pub(super) fn stops(width: usize, text: &str, opts: TextOpts, objects: &[Drawn]) -> Result<Vec<Stop>, String> {
    let font = font(opts.font)?;
    let text = typed(&font, text);
    let text = &*text;
    let room = (width as f32 - 2.0 * opts.margin_x).max(8.0);
    let laid = lay_with_icons(&font, text, &opts, room, objects)?;
    let mut set = laid.stops.into_iter().map(|s| Stop { x: s.x + opts.margin_x, y: s.y + opts.margin_y, ..s });
    let mut out = Vec::with_capacity(text.len() + 1);
    let mut last = Stop::default();
    // Control characters take no room, and no stop of their own in the layout.
    for c in text.chars() {
        if !c.is_control() || c == '\n' {
            last = set.next().unwrap_or(last);
        }
        out.push(last);
    }
    out.push(set.next().unwrap_or(last));
    Ok(out)
}

/// Text wrapped to the pocket roll ([`WIDTH_DOTS`]). An empty string is an error so the UI can
/// say so.
pub fn text(text: &str, opts: TextOpts) -> Result<Bitmap, String> {
    text_at(WIDTH_DOTS, text, opts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_text_is_refused() {
        assert!(text("   ", TextOpts::default()).is_err());
    }

    #[test]
    fn text_prints_something_and_inverting_flips_the_paper() {
        let normal = text("Hello", TextOpts::default()).unwrap();
        let inverted = text("Hello", TextOpts { invert: true, ..TextOpts::default() }).unwrap();
        let ink = |b: &Bitmap| b.data.iter().map(|x| x.count_ones()).sum::<u32>();
        assert!(ink(&normal) > 0);
        assert!(ink(&inverted) > ink(&normal), "white on black covers more of the paper");
    }

    #[test]
    fn the_vertical_margin_is_adjustable_so_live_batches_can_join() {
        let loose = text("a", TextOpts::default()).unwrap();
        let tight = text("a", TextOpts { margin_y: 0.0, ..TextOpts::default() }).unwrap();
        assert_eq!(loose.height - tight.height, 16);
    }

    #[test]
    fn long_text_wraps_into_a_taller_ticket() {
        let short = text("one line", TextOpts::default()).unwrap();
        let long = text(&"word ".repeat(60), TextOpts::default()).unwrap();
        assert!(long.height > short.height * 3);
    }

    #[test]
    fn text_at_112_renders_a_112_dot_bitmap() {
        let opts = TextOpts { px: 18.0, margin_x: 6.0, margin_y: 0.0, ..TextOpts::default() };
        let short = text_at(112, "Hello label", opts).unwrap();
        assert_eq!((short.width, short.width_bytes()), (112, 14), "112 dots is 14 whole bytes");
        assert!(short.height > 0);
        assert!(short.data.iter().any(|b| *b != 0), "the text draws ink");
        // A line far longer than the label wraps instead of running off the paper or panicking.
        let long = text_at(112, &"word ".repeat(80), opts).unwrap();
        assert_eq!(long.width, 112);
        assert!(long.height > short.height * 3);
        assert!(text_at(112, "", opts).is_err(), "an empty label line is still refused");
    }

    #[test]
    fn every_font_has_a_stable_id_and_a_readable_name() {
        assert_eq!(FontChoice::ALL.len(), 15);
        let mut ids = std::collections::HashSet::new();
        let mut names = std::collections::HashSet::new();
        for f in FontChoice::ALL {
            assert!(ids.insert(f.id()), "{}: id repeated", f.id());
            assert!(names.insert(f.display_name()), "{}: name repeated", f.display_name());
            assert_eq!(FontChoice::by_id(f.id()), Some(f), "{} does not round-trip", f.id());
            assert!(!f.label().is_empty(), "the saved preset label must stay usable");
        }
        // The labels presets already hold are untouched, even where the chip says something
        // friendlier ("Handwriting", "Newspaper").
        assert_eq!(FontChoice::Script.label(), "Script");
        assert_eq!(FontChoice::Playbill.label(), "Playbill");
        assert_eq!(FontChoice::Ocr.label(), "OCR");
        assert_eq!(FontChoice::by_id("handwriting"), Some(FontChoice::Script));
        assert_eq!(FontChoice::by_id("monospace"), Some(FontChoice::Mono));
        assert_eq!(FontChoice::by_id("no-such-font"), None);
        assert_eq!(FontChoice::ALL[0], FontChoice::Sans, "the default face stays first");
    }

    #[test]
    fn a_font_sample_is_drawn_by_the_same_resolver_and_is_repeatable() {
        for f in FontChoice::ALL {
            let a = f.sample_bitmap().unwrap_or_else(|e| panic!("{}: {e}", f.id()));
            let b = f.sample_bitmap().unwrap();
            assert_eq!(a, b, "{}: the same face gave two different samples", f.id());
            assert_eq!((a.width, a.height), (48, 30));
            assert!(a.data.iter().any(|byte| *byte != 0), "{}: the sample is blank", f.id());
            // The name shown under the chips is the file fontdue really opened, not a wish.
            assert!(!f.resolved_face().is_empty());
        }
    }

    #[test]
    fn a_stand_in_face_is_marked_as_a_fallback() {
        // Pure decision logic: no font installed on this machine is needed. Only the FIRST name
        // in files() is the advertised face; the later ones are replacements and must be marked.
        assert!(FontChoice::Impact.is_original_face("impact.ttf"));
        assert!(FontChoice::Impact.is_original_face("IMPACT.TTF"), "face names are case-insensitive");
        assert!(FontChoice::OldEnglish.is_original_face("OLDENGL.TTF"));
        // georgiab.ttf is listed in files(), but it is a stand-in for Old English. The old
        // any() check took it for the real face and hid the fallback.
        assert!(!FontChoice::OldEnglish.is_original_face("georgiab.ttf"));
        assert!(!FontChoice::Stencil.is_original_face("impact.ttf"));
        assert!(!FontChoice::Symbols.is_original_face("segoeui.ttf"));
        // The marker lives in the caption, and only a stand-in gets it.
        assert_eq!(face_caption("impact.ttf", FontChoice::Impact.is_original_face("impact.ttf")), "impact.ttf");
        assert_eq!(
            face_caption("georgiab.ttf", FontChoice::OldEnglish.is_original_face("georgiab.ttf")),
            "georgiab.ttf (fallback)"
        );
    }
}
