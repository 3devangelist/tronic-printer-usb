//! What a job from outside (the MCP server, scripts) asks for beyond a theme: paragraphs with their
//! own fonts, and a QR code joined to the ticket. A job with neither draws exactly what it always did.

use super::attach::{self, QrAttach};
use super::rich::{self, Paragraph};
use super::text::TextOpts;
use super::theme::{self, Fields, Theme};
use crate::jobspec::Job;
use crate::protocol::Bitmap;

fn qr_of(job: &Job) -> Result<Option<QrAttach>, String> {
    job.qr().map(|spec| QrAttach::from_spec(&spec)).transpose()
}

/// The ticket of a text job. `body` is the text already cleaned; it and the paragraphs are two ways
/// to say the same thing, so a job uses one or the other.
pub fn text_job(job: &Job, theme: Theme, body: &str, fields: &Fields, base: TextOpts) -> Result<Bitmap, String> {
    let qr = qr_of(job)?;
    let specs = job.paragraphs();
    if !specs.is_empty() {
        if theme != Theme::Plain {
            return Err("paragraphs have their own look: leave the theme out".into());
        }
        if !body.trim().is_empty() {
            return Err("give either text or paragraphs, not both".into());
        }
        let list = Paragraph::list_from_specs(&specs)?;
        if let Some(length) = job.lengthwise()? {
            if qr.is_some() {
                return Err("on a label printed lengthwise the code goes in the text, as :qr=small=example.com:".into());
            }
            if list.iter().all(|p| p.text.trim().is_empty()) {
                return Err("nothing to print".into());
            }
            let dots = length.map(|mm| mm as usize * super::DOTS_PER_MM);
            return Ok(super::rotate_ccw(&rich::along(&list, dots)?.0));
        }
        let out = rich::paragraphs_with_qr(&list, qr.as_ref())?.bitmap;
        rich::check_length(out.height)?;
        return Ok(out);
    }
    if job.lengthwise()?.is_some() {
        return Err("only paragraphs print lengthwise".into());
    }
    match qr {
        None => theme::render(theme, body, fields, base),
        Some(qr) => Ok(attach::themed_with_qr(theme, body, fields, base, &qr)?.0.bitmap),
    }
}

/// A picture or a barcode, with the code the job joins to it, if any.
pub fn attach_job(job: &Job, drawn: Bitmap) -> Result<Bitmap, String> {
    match qr_of(job)? {
        None => Ok(drawn),
        Some(qr) => Ok(attach::attach_qr(&drawn, &qr)?.bitmap),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobspec::{ParagraphSpec, QrSpec};
    use crate::protocol::WIDTH_DOTS;

    fn para(text: &str, font: &str, size: &str) -> ParagraphSpec {
        ParagraphSpec { text: text.into(), font: font.into(), size: size.into(), ..ParagraphSpec::default() }
    }

    fn draw(job: &Job, theme: Theme) -> Result<Bitmap, String> {
        // Through the wire and back, as the app gets it.
        let job = Job::parse(&job.encode()).unwrap();
        text_job(&job, theme, &job.body, &job.fields(), TextOpts::default())
    }

    #[test]
    fn a_job_with_none_of_the_new_settings_draws_the_same_ticket() {
        for theme in [Theme::Plain, Theme::Receipt, Theme::NameTag, Theme::Codes] {
            let job = Job::new("text").param("theme", theme.id()).param("store", "SHOP").body("Tea 1.00");
            assert_eq!(draw(&job, theme), theme::render(theme, "Tea 1.00", &job.fields(), TextOpts::default()), "{}", theme.id());
        }
        let picture = Bitmap::blank(20);
        assert_eq!(attach_job(&Job::new("image"), picture.clone()), Ok(picture));
    }

    #[test]
    fn a_job_divides_decorates_and_turns() {
        let row = Job::new("text")
            .paragraph(&ParagraphSpec { share: "3".into(), decoration: "heart".into(), ..para("Para a", "", "") })
            .paragraph(&ParagraphSpec { beside: true, ..para(":gift-fill:", "", "") })
            .paragraph(&ParagraphSpec { decoration: "same".into(), ..para("Maria", "", "") });
        let across = draw(&row, Theme::Plain).unwrap();
        let turned = draw(&row.clone().param("lengthwise", true), Theme::Plain).unwrap();
        let fixed = draw(&row.clone().param("lengthwise", true).param("length_mm", 60), Theme::Plain).unwrap();
        assert_eq!((across.width, turned.width, fixed.width, fixed.height), (WIDTH_DOTS, WIDTH_DOTS, WIDTH_DOTS, 480));
        assert_ne!(across, turned);
        for (bad, why) in [
            (Job::new("text").paragraph(&ParagraphSpec { decoration: "same".into(), ..para("a", "", "") }), "no decoration before"),
            (Job::new("text").paragraph(&ParagraphSpec { decoration: "banana".into(), ..para("a", "", "") }), "unknown decoration"),
            (Job::new("text").paragraph(&ParagraphSpec { share: "wide".into(), ..para("a", "", "") }), "share"),
            (row.clone().param("lengthwise", true).param("length_mm", 9000), "length_mm"),
            (Job::new("text").param("lengthwise", true).body("a"), "only paragraphs"),
        ] {
            let e = draw(&bad, Theme::Plain).unwrap_err();
            assert!(e.contains(why), "{e}");
        }
    }

    #[test]
    fn three_fonts_and_a_code_make_one_label() {
        let job = Job::new("text")
            .paragraph(&ParagraphSpec { invert: true, align: "center".into(), ..para("HELLO WORLD", "impact", "24") })
            .paragraph(&para("my name is", "serif", "12"))
            .paragraph(&ParagraphSpec { bold: true, ..para("Ana", "script", "40") });
        let text = draw(&job, Theme::Plain).unwrap();
        let with = draw(&job.clone().qr_code(&QrSpec { kind: "link".into(), data: "example.com".into(), ..QrSpec::default() }), Theme::Plain).unwrap();
        assert_eq!(with.width, WIDTH_DOTS);
        assert_eq!(super::super::draw::slice(&with, 0, text.height), text, "the code goes under the text");
        assert!(with.height > text.height + 80);
    }

    #[test]
    fn a_theme_and_a_picture_take_a_code_but_not_beside_them() {
        let qr = |position: &str| QrSpec { data: "hello".into(), position: position.into(), ..QrSpec::default() };
        let receipt = Job::new("text").body("Tea 1.00");
        assert!(draw(&receipt.clone().qr_code(&qr("above")), Theme::Receipt).is_ok());
        assert!(draw(&receipt.qr_code(&qr("left")), Theme::Receipt).unwrap_err().contains("above or below"));
        assert!(attach_job(&Job::new("image").qr_code(&qr("")), Bitmap::blank(50)).unwrap().height > 50);
        assert!(attach_job(&Job::new("image").qr_code(&qr("right")), Bitmap::blank(50)).unwrap_err().contains("above or below"));
    }

    #[test]
    fn mistakes_are_explained() {
        let refused = |job: Job, theme: Theme, says: &str| {
            let e = draw(&job, theme).unwrap_err();
            assert!(e.contains(says), "{e}");
        };
        let text = Job::new("text");
        refused(text.clone().paragraph(&para("a", "", "")).paragraph(&para("b", "comic", "")), Theme::Plain, "paragraph 2: unknown font 'comic'");
        refused(text.clone().paragraph(&para("a", "", "500")), Theme::Plain, "unknown size '500'");
        refused(text.clone().paragraph(&para("a", "", "")), Theme::Receipt, "leave the theme out");
        refused(text.clone().paragraph(&para("a", "", "")).body("b"), Theme::Plain, "not both");
        refused(text.clone().qr_code(&QrSpec { position: "middle".into(), data: "x".into(), ..QrSpec::default() }), Theme::Plain, "unknown qr position");
        refused(text.clone().qr_code(&QrSpec { position: "left".into(), ..QrSpec::default() }), Theme::Plain, "nothing to encode");
        refused(text.qr_code(&QrSpec { kind: "wifi".into(), ..QrSpec::default() }), Theme::Plain, "name of the network");
    }
}
