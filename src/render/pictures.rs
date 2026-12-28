//! The drawings that can go in a text besides the first pictograms: single-colour emoji and spices.
//! They are vectors, one per line of a file: name, label, words to look for it by, group, side of the
//! page, drawing. The words are in Portuguese and folded, see [`fold`]. Where they come from is in
//! `assets/pictures/CREDITS.md`.

use std::collections::HashMap;
use std::sync::OnceLock;

use super::svg;

const SPICES: &str = include_str!("../../assets/pictures/spices.tsv");
const EMOJI: &str = include_str!("../../assets/pictures/emoji.tsv");

/// The pages of the picker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Basic,
    Spices,
    Smileys,
    People,
    Nature,
    Food,
    Travel,
    Activities,
    Objects,
    Symbols,
    Flags,
}

impl Kind {
    pub const ALL: [Kind; 11] = [
        Kind::Basic,
        Kind::Spices,
        Kind::Smileys,
        Kind::People,
        Kind::Nature,
        Kind::Food,
        Kind::Travel,
        Kind::Activities,
        Kind::Objects,
        Kind::Symbols,
        Kind::Flags,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Basic => "Basic",
            Kind::Spices => "Spices",
            Kind::Smileys => "Smileys",
            Kind::People => "People",
            Kind::Nature => "Nature",
            Kind::Food => "Food",
            Kind::Travel => "Travel",
            Kind::Activities => "Activities",
            Kind::Objects => "Objects",
            Kind::Symbols => "Symbols",
            Kind::Flags => "Flags",
        }
    }
}

#[derive(Debug)]
pub struct Picture {
    /// What stands between the colons in a text. Labels are saved with it: never change one.
    pub name: &'static str,
    pub label: &'static str,
    words: &'static str,
    pub kind: Kind,
    /// The side of the square page it is drawn on.
    view: &'static str,
    /// The outline of an emoji, or the elements of a spice.
    body: &'static str,
}

impl Picture {
    /// The drawing as an SVG `side` dots wide.
    pub fn source(&self, side: u32) -> String {
        let (view, body) = (self.view, self.body);
        let open = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{side}\" height=\"{side}\" viewBox=\"0 0 {view} {view}\">");
        if self.kind == Kind::Spices { format!("{open}{body}</svg>") } else { format!("{open}<path d=\"{body}\"/></svg>") }
    }
}

pub fn all() -> &'static [Picture] {
    static ALL: OnceLock<Vec<Picture>> = OnceLock::new();
    ALL.get_or_init(|| {
        SPICES
            .lines()
            .chain(EMOJI.lines())
            .filter_map(|line| {
                let mut part = line.split('\t');
                let (name, label, words, kind, view, body) = (part.next()?, part.next()?, part.next()?, part.next()?, part.next()?, part.next()?);
                let kind = Kind::ALL.into_iter().find(|k| k.label().eq_ignore_ascii_case(kind))?;
                Some(Picture { name, label, words, kind, view, body })
            })
            .collect()
    })
}

/// The place of a drawing in [`all`].
pub fn index_of(name: &str) -> Option<usize> {
    static NAMES: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();
    NAMES.get_or_init(|| all().iter().enumerate().map(|(i, p)| (p.name, i)).collect()).get(name).copied()
}

pub fn by_name(name: &str) -> Option<&'static Picture> {
    all().get(index_of(name)?)
}

/// Lower case without accents, so that "Limão" finds "limao".
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// Every word asked for starts one of the words there are.
fn found(asked: &str, label: &str, words: &str) -> bool {
    let label = fold(label);
    let mut there = label.split([' ', '-']).chain(words.split(' ')).collect::<Vec<_>>();
    there.retain(|w| !w.is_empty());
    asked.split_whitespace().all(|a| there.iter().any(|w| w.starts_with(a)))
}

/// What the picker shows, by name and label: one page, or whatever matches the words typed.
pub fn listed(kind: Kind, search: &str) -> Vec<(&'static str, &'static str)> {
    let asked = fold(search);
    let asked = asked.trim();
    let basic = svg::ICONS.iter().map(|(name, _)| (Kind::Basic, *name, *name, ""));
    let more = all().iter().map(|p| (p.kind, p.name, p.label, p.words));
    basic
        .chain(more)
        .filter(|(k, _, label, words)| if asked.is_empty() { *k == kind } else { found(asked, label, words) })
        .map(|(_, name, label, _)| (name, label))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_drawing_has_its_own_name_and_prints() {
        assert_eq!(all().len(), SPICES.lines().count() + EMOJI.lines().count(), "every line is read");
        let spices: Vec<&str> = all().iter().filter(|p| p.kind == Kind::Spices).map(|p| p.name).collect();
        assert_eq!(spices.len(), 42);
        assert_eq!(spices.join(", "), crate::mcp::SPICES);
        for name in ["grinning-face", "dog-face", "heavy-black-heart", "flag-pt"] {
            assert!(index_of(name).is_some(), "{name} is what the assistants are told");
        }
        let mut names: std::collections::HashSet<&str> = svg::ICONS.iter().map(|(n, _)| *n).collect();
        for p in all() {
            assert!(names.insert(p.name), "{} twice", p.name);
            assert!(!p.name.contains([':', '=', ' ']), "{}", p.name);
            let b = svg::icon_at(p.name, 48).unwrap_or_else(|e| panic!("{}: {e}", p.name));
            let ink: u32 = b.data.iter().map(|x| x.count_ones()).sum();
            assert!((20..48 * 48).contains(&ink), "{}: {ink} dots", p.name);
        }
    }

    #[test]
    fn a_drawing_is_found_by_words_in_either_language() {
        let names = |s: &str| listed(Kind::Basic, s).into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        assert!(names("canela").contains(&"cinnamon"));
        assert!(names("Cinna").contains(&"cinnamon"));
        assert!(names("limão").contains(&"lemon"));
        assert!(names("comboio").len() > 2, "European words too");
        assert!(names("bandeira portugal").contains(&"flag-pt"), "{:?}", names("bandeira portugal"));
        assert!(names("no such thing").is_empty());
        assert_eq!(names(" ").len(), svg::ICONS.len());
        for kind in Kind::ALL {
            assert!(listed(kind, "").len() >= 42, "{kind:?}");
        }
    }
}
