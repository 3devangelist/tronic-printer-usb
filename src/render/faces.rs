//! The typefaces installed on this computer, by family, as a word processor lists them. None comes with
//! the app.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use resvg::tiny_skia;
use resvg::usvg::fontdb::{self, Style};

use super::svg;
use super::text::FontChoice;

pub struct Face {
    pub family: &'static str,
    regular: fontdb::ID,
    /// The heavier file of the same family, when there is one.
    bold: Option<fontdb::ID>,
}

/// A name that lives as long as the program: typefaces are named by the lines of a label, which are
/// copied about. The same name is kept once.
pub fn intern(name: &str) -> &'static str {
    static NAMES: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut names = NAMES.get_or_init(Default::default).lock().unwrap();
    if let Some(known) = names.get(name) {
        return *known;
    }
    let kept: &'static str = Box::leak(name.to_string().into_boxed_str());
    names.insert(kept);
    kept
}

/// Names are compared by their letters and digits: a saved label cannot hold a comma in one.
fn key(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// How far a face is from an upright one of this weight.
fn far(f: &fontdb::FaceInfo, weight: u16) -> (bool, bool, u16) {
    (f.style != Style::Normal, f.stretch != fontdb::Stretch::Normal, f.weight.0.abs_diff(weight))
}

/// Every family, by name.
pub fn all() -> &'static [Face] {
    static ALL: OnceLock<Vec<Face>> = OnceLock::new();
    ALL.get_or_init(|| {
        let db = svg::fonts();
        let (mut files, mut found) = (HashSet::new(), HashMap::<String, (String, Vec<&fontdb::FaceInfo>)>::new());
        for info in db.faces() {
            // The stand-ins of the templates are faces entered a second time under another name.
            if !info.post_script_name.is_empty() && !files.insert(info.post_script_name.clone()) {
                continue;
            }
            let english = info.families.iter().find(|(_, l)| *l == fontdb::Language::English_UnitedStates);
            let Some((name, _)) = english.or(info.families.first()) else { continue };
            let name: String = name.chars().filter(|c| !c.is_control()).collect();
            // Names that start with a dot are the system's own.
            if name.trim().is_empty() || name.starts_with(['.', '@']) {
                continue;
            }
            found.entry(key(&name)).or_insert_with(|| (name.trim().to_string(), Vec::new())).1.push(info);
        }
        let mut out: Vec<Face> = found
            .into_values()
            .filter_map(|(name, faces)| {
                let regular = faces.iter().copied().min_by_key(|f| far(f, 400))?;
                let heavier = faces.iter().copied().filter(|f| f.weight.0 >= 600 && f.weight.0 > regular.weight.0 && f.style == regular.style);
                let bold = heavier.min_by_key(|f| far(f, 700)).map(|f| f.id);
                Some(Face { family: intern(&name), regular: regular.id, bold })
            })
            .collect();
        out.sort_by_key(|f| f.family.to_lowercase());
        out
    })
}

pub fn by_name(name: &str) -> Option<&'static Face> {
    static NAMES: OnceLock<HashMap<String, usize>> = OnceLock::new();
    let at = NAMES.get_or_init(|| all().iter().enumerate().map(|(i, f)| (key(f.family), i)).collect()).get(&key(name))?;
    all().get(*at)
}

impl Face {
    pub fn has_bold(&self) -> bool {
        self.bold.is_some()
    }

    /// The bytes of its file, and which of the faces in it this is.
    pub(super) fn file(&self, bold: bool) -> Option<(Vec<u8>, u32)> {
        svg::fonts().with_face_data(self.bold.filter(|_| bold).unwrap_or(self.regular), |data, index| (data.to_vec(), index))
    }
}

/// The family a font file belongs to.
pub(super) fn family_of_file(name: &str) -> Option<&'static str> {
    let db = svg::fonts();
    let info = db.faces().find(|f| match &f.source {
        fontdb::Source::File(path) => path.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name)),
        _ => false,
    })?;
    info.families.iter().find_map(|(name, _)| by_name(name)).map(|f| f.family)
}

/// What to print with when a label asks for a typeface this computer does not have.
pub(super) fn closest(name: &str) -> FontChoice {
    // The same letter widths first, then the same kind of letter.
    const TWINS: [(&str, &str); 6] = [
        ("arial", "Liberation Sans"),
        ("timesnewroman", "Liberation Serif"),
        ("couriernew", "Liberation Mono"),
        ("calibri", "Carlito"),
        ("cambria", "Caladea"),
        ("georgia", "Gelasio"),
    ];
    let name = key(name);
    if let Some(twin) = TWINS.iter().find(|(n, _)| *n == name).and_then(|(_, twin)| by_name(twin)) {
        return FontChoice::Installed(twin.family);
    }
    let like = |names: &[&str]| names.iter().any(|n| name.contains(n));
    if like(&["impact", "black", "heavy"]) {
        FontChoice::Impact
    } else if like(&["mono", "consol", "courier", "code", "typewriter", "ocr", "terminal"]) {
        FontChoice::Mono
    } else if like(&["script", "print", "hand", "comic", "ink", "brush", "chancery", "calligraphy", "corsiva"]) {
        FontChoice::Script
    } else if like(&["times", "georgia", "cambria", "garamond", "bookman", "bookantiqua", "palatino", "century", "constantia", "baskerville", "bodoni", "serif", "roman"]) && !like(&["sansserif"]) {
        FontChoice::Serif
    } else {
        FontChoice::Sans
    }
}

/// The outlines of a word, one letter after the other.
struct Outline {
    path: tiny_skia::PathBuilder,
    x: f32,
}

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.x + x, -y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.x + x, -y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.path.quad_to(self.x + x1, -y1, self.x + x, -y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.path.cubic_to(self.x + x1, -y1, self.x + x2, -y2, self.x + x, -y);
    }

    fn close(&mut self) {
        self.path.close();
    }
}

/// A picture of the name of a family written in its own letters, `wide` by `tall` at most. `None` when
/// it has no letters to write it with: a typeface of symbols.
pub fn name_picture(face: &Face, (wide, tall): (u32, u32), px: f32, shade: u8) -> Option<(u32, u32, Vec<u8>)> {
    const EDGE: f32 = 2.0;
    let (path, units) = svg::fonts().with_face_data(face.regular, |data, index| {
        let font = ttf_parser::Face::parse(data, index).ok()?;
        let mut out = Outline { path: tiny_skia::PathBuilder::new(), x: 0.0 };
        for c in face.family.chars() {
            let glyph = font.glyph_index(c);
            if c != ' ' {
                font.outline_glyph(glyph?, &mut out)?;
            }
            out.x += glyph.and_then(|g| font.glyph_hor_advance(g)).map_or(f32::from(font.units_per_em()) * 0.3, f32::from);
        }
        Some((out.path.finish()?, f32::from(font.units_per_em())))
    })??;
    let b = path.bounds();
    let k = (px / units).min((wide as f32 - 2.0 * EDGE) / b.width().max(1.0)).min((tall as f32 - 2.0 * EDGE) / b.height().max(1.0));
    let w = ((b.width() * k + 2.0 * EDGE).ceil() as u32).clamp(1, wide);
    // Its capitals in the middle, moved only as far as its longest strokes need.
    let base = (tall as f32 / 2.0 + units * k * 0.35).min(tall as f32 - EDGE - b.bottom() * k).max(EDGE - b.top() * k);
    let mut pixmap = tiny_skia::Pixmap::new(w, tall)?;
    let mut paint = tiny_skia::Paint { anti_alias: true, ..Default::default() };
    paint.set_color_rgba8(shade, shade, shade, 255);
    let place = tiny_skia::Transform::from_row(k, 0.0, 0.0, k, EDGE - b.left() * k, base);
    pixmap.fill_path(&path, &paint, tiny_skia::FillRule::Winding, place, None);
    Some(svg::straight(&pixmap))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_typefaces_of_the_computer_are_listed_once_each_by_name() {
        assert!(!all().is_empty());
        assert!(all().windows(2).all(|w| w[0].family.to_lowercase() <= w[1].family.to_lowercase()));
        let names: HashSet<String> = all().iter().map(|f| key(f.family)).collect();
        assert_eq!(names.len(), all().len());
        for f in all() {
            assert_eq!(FontChoice::by_id(f.family).map(FontChoice::id).map(key), Some(key(f.family)));
            assert!(f.file(false).is_some(), "{}", f.family);
        }
    }

    #[test]
    fn a_name_is_drawn_in_its_own_letters_inside_its_row() {
        let mut drawn = 0;
        for f in all() {
            let Some((w, h, px)) = name_picture(f, (500, 72), 40.0, 255) else { continue };
            assert!(w <= 500 && h == 72 && px.len() == (w * h * 4) as usize, "{}", f.family);
            assert!(px.chunks(4).any(|p| p[3] > 200), "{} is blank", f.family);
            drawn += 1;
        }
        assert!(drawn > 0);
    }

    #[test]
    fn a_label_from_another_computer_prints_in_the_closest_letters() {
        assert_eq!(closest("Courier Something"), FontChoice::Mono);
        assert_eq!(closest("Segoe Print"), FontChoice::Script);
        assert_eq!(closest("MS Sans Serif"), FontChoice::Sans);
        let gone = FontChoice::saved("No Such Letters");
        assert_eq!(gone, FontChoice::Installed("No Such Letters"));
        let opts = super::super::TextOpts { font: gone, ..Default::default() };
        assert!(super::super::text("Hello", opts).is_ok());
    }
}
