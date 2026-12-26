//! QR codes and barcodes.

use barcoders::sym::code39::Code39;
use barcoders::sym::code128::Code128;
use barcoders::sym::ean13::EAN13;
use qrcode::{Color, EcLevel as QrLevel, QrCode};

use super::attach::{MIN_MODULE, QUIET_MODULES};
use super::text::{self, Align, TextOpts};
use crate::protocol::{Bitmap, WIDTH_DOTS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeKind {
    Qr,
    Code128,
    Code39,
    Ean13,
}

impl CodeKind {
    pub const ALL: [CodeKind; 4] = [CodeKind::Qr, CodeKind::Code128, CodeKind::Code39, CodeKind::Ean13];

    pub fn label(self) -> &'static str {
        match self {
            CodeKind::Qr => "QR",
            CodeKind::Code128 => "Code 128",
            CodeKind::Code39 => "Code 39",
            CodeKind::Ean13 => "EAN-13",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EcLevel {
    Low,
    Medium,
    Quartile,
    High,
}

impl EcLevel {
    pub const ALL: [EcLevel; 4] = [EcLevel::Low, EcLevel::Medium, EcLevel::Quartile, EcLevel::High];

    pub fn label(self) -> &'static str {
        match self {
            EcLevel::Low => "L",
            EcLevel::Medium => "M",
            EcLevel::Quartile => "Q",
            EcLevel::High => "H",
        }
    }

    fn qr(self) -> QrLevel {
        match self {
            EcLevel::Low => QrLevel::L,
            EcLevel::Medium => QrLevel::M,
            EcLevel::Quartile => QrLevel::Q,
            EcLevel::High => QrLevel::H,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodeOpts {
    pub kind: CodeKind,
    pub ec: EcLevel,
    /// Print the encoded text under the code.
    pub caption: bool,
}

impl Default for CodeOpts {
    fn default() -> Self {
        CodeOpts { kind: CodeKind::Qr, ec: EcLevel::Medium, caption: true }
    }
}

const QUIET: usize = 24;

pub fn code(data: &str, opts: CodeOpts) -> Result<Bitmap, String> {
    if data.is_empty() {
        return Err("nothing to encode".into());
    }
    let body = match opts.kind {
        CodeKind::Qr => qr(data, opts.ec)?,
        kind => bars(&bar_modules(data, kind)?, if kind == CodeKind::Code39 { 2 } else { 3 }, 120),
    };
    if !opts.caption {
        return Ok(body);
    }
    let label = text::text(data, TextOpts { px: 22.0, align: Align::Center, break_anywhere: true, ..TextOpts::default() })?;
    Ok(super::stack(&[body, label], 0))
}

/// The bars of a Code 128 barcode for `data` (1 is a bar, 0 a space), for tickets that draw their own.
pub fn code128_modules(data: &str) -> Result<Vec<u8>, String> {
    Ok(Code128::new(format!("\u{0181}{data}")).map_err(|e| format!("Code 128: {e}"))?.encode())
}

/// The bars of a barcode (1 is a bar, 0 a space), or what is wrong with its data.
pub(super) fn bar_modules(data: &str, kind: CodeKind) -> Result<Vec<u8>, String> {
    match kind {
        CodeKind::Qr => Err("a QR code has no bars".into()),
        CodeKind::Code128 => code128_modules(data),
        CodeKind::Code39 => Ok(Code39::new(data.to_uppercase()).map_err(|e| format!("Code 39: {e}"))?.encode()),
        CodeKind::Ean13 => Ok(EAN13::new(data).map_err(|e| format!("EAN-13 wants 12 or 13 digits: {e}"))?.encode()),
    }
}

/// The symbol itself: how many modules across, and which are dark, row by row.
pub(super) fn qr_modules(data: &str, ec: EcLevel) -> Result<(usize, Vec<bool>), String> {
    let code = QrCode::with_error_correction_level(data.as_bytes(), ec.qr()).map_err(|e| format!("QR: {e}"))?;
    Ok((code.width(), code.to_colors().into_iter().map(|c| c == Color::Dark).collect()))
}

/// Dots per module and blank dots round a symbol `n` modules across on its own ticket, or `None`
/// when only modules too fine to scan would fit. The border shrinks to the quiet zone a scanner
/// needs before the code is given up.
fn qr_fit(n: usize) -> Option<(usize, usize)> {
    let scale = (WIDTH_DOTS - 2 * QUIET) / n;
    if scale >= MIN_MODULE {
        return Some((scale, QUIET));
    }
    let quiet = QUIET_MODULES * MIN_MODULE;
    (n * MIN_MODULE + 2 * quiet <= WIDTH_DOTS).then_some((MIN_MODULE, quiet))
}

/// Thin modules smear on thermal paper and no phone reads them: better an error than a wasted ticket.
fn too_dense(data: &str, ec: EcLevel) -> String {
    // A lower correction level may still make a code of the same text that fits.
    let lower = EcLevel::ALL
        .into_iter()
        .rev()
        .skip_while(|l| *l != ec)
        .skip(1)
        .find(|l| qr_modules(data, *l).is_ok_and(|(n, _)| qr_fit(n).is_some()));
    match lower {
        Some(l) => format!("too much text for a QR code that can be scanned: shorten it, or use correction {}", l.label()),
        None => "too much text for a QR code that can be scanned: shorten it".into(),
    }
}

fn qr(data: &str, ec: EcLevel) -> Result<Bitmap, String> {
    // The library refuses only what no QR code can hold; both limits say the same to the user.
    let Ok((n, dark)) = qr_modules(data, ec) else { return Err(too_dense(data, ec)) };
    let (scale, quiet) = qr_fit(n).ok_or_else(|| too_dense(data, ec))?;
    let side = n * scale;
    let height = side + 2 * quiet;
    let left = (WIDTH_DOTS.saturating_sub(side)) / 2;
    let mut out = Bitmap::blank(height);
    for (i, on) in dark.into_iter().enumerate() {
        if on {
            let (mx, my) = (i % n, i / n);
            for dy in 0..scale {
                for dx in 0..scale {
                    out.set(left + mx * scale + dx, quiet + my * scale + dy);
                }
            }
        }
    }
    Ok(out)
}

fn bars(modules: &[u8], module_w: usize, height: usize) -> Bitmap {
    let mut w = module_w;
    while modules.len() * w > WIDTH_DOTS - 2 * 8 && w > 1 {
        w -= 1;
    }
    let width = modules.len() * w;
    let left = WIDTH_DOTS.saturating_sub(width) / 2;
    let mut out = Bitmap::blank(height + 2 * QUIET / 2);
    for (i, m) in modules.iter().enumerate() {
        if *m == 1 {
            for dx in 0..w {
                for y in 0..height {
                    out.set(left + i * w + dx, QUIET / 2 + y);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_qr_code_is_square_inside_a_quiet_zone() {
        let b = code("https://example.com", CodeOpts { caption: false, ..CodeOpts::default() }).unwrap();
        assert!(b.height > 100 && b.height < WIDTH_DOTS);
        assert!(b.data.iter().any(|x| *x != 0));
        assert!(!b.get(0, 0) && !b.get(WIDTH_DOTS - 1, 0), "the quiet zone stays white");
    }

    #[test]
    fn a_qr_module_is_never_thinner_than_three_dots() {
        // The narrowest run of ink on any row is one module (or more): measure it, do not trust it.
        let thinnest = |b: &Bitmap| {
            let (mut least, mut run) = (usize::MAX, 0);
            for y in 0..b.height {
                for x in 0..=b.width {
                    if x < b.width && b.get(x, y) {
                        run += 1;
                    } else if run > 0 {
                        least = least.min(run);
                        run = 0;
                    }
                }
            }
            least
        };
        let mut refused = 0;
        for ec in EcLevel::ALL {
            for len in [1, 60, 200, 400, 520, 700, 1000, 2000, 5000] {
                match code(&"a".repeat(len), CodeOpts { ec, caption: false, ..CodeOpts::default() }) {
                    Ok(b) => assert!(thinnest(&b) >= MIN_MODULE, "{len} letters at {}: {} dots", ec.label(), thinnest(&b)),
                    Err(e) => {
                        refused += 1;
                        assert!(e.contains("shorten"), "{e}");
                    }
                }
            }
        }
        assert!(refused > 0, "the longest texts are refused");
        // The advice is true: the level it names does make the code.
        let long = "a".repeat(600);
        let e = code(&long, CodeOpts { ec: EcLevel::High, ..CodeOpts::default() }).unwrap_err();
        let level = EcLevel::ALL.into_iter().find(|l| e.ends_with(&format!("correction {}", l.label()))).unwrap_or_else(|| panic!("{e}"));
        assert!(code(&long, CodeOpts { ec: level, ..CodeOpts::default() }).is_ok());
    }

    #[test]
    fn barcodes_fit_the_paper_and_bad_input_is_explained() {
        let b = code("HELLO123", CodeOpts { kind: CodeKind::Code128, caption: false, ..CodeOpts::default() }).unwrap();
        assert!(b.data.iter().any(|x| *x != 0));
        assert!(code("12", CodeOpts { kind: CodeKind::Ean13, caption: false, ..CodeOpts::default() }).is_err());
        assert!(code("", CodeOpts::default()).is_err());
    }

    #[test]
    fn a_caption_makes_the_ticket_taller() {
        let plain = code("hi", CodeOpts { caption: false, ..CodeOpts::default() }).unwrap();
        let captioned = code("hi", CodeOpts::default()).unwrap();
        assert!(captioned.height > plain.height);
    }
}
