//! Wire protocol of the Lidl Tronic / Silvercrest 5890 "Mini Pocket Printer" (firmware `V1.06LY`,
//! model `A2Y`), as it is spoken over the USB cable. The command set follows the community write-up
//! in github.com/dimer47/PocketPrinter5890 (`docs/PROTOCOL_SPEC.md`); the sequence of a job is the
//! one that was proven on paper over USB.
//!
//! A job is an activation, a wake-up, the darkness, raster bands (`GS v 0`), a paper advance and a
//! stop command. Without the activation the printer takes everything and prints nothing.

/// Printable width in dots (58 mm paper at 203 dpi).
pub const WIDTH_DOTS: usize = 384;
/// Bytes per raster line.
pub const WIDTH_BYTES: usize = WIDTH_DOTS / 8;
/// Raster lines per `GS v 0` command. One large command is dropped by the printer.
pub const BAND_LINES: usize = 24;

pub const ENABLE: [u8; 4] = [0x10, 0xFF, 0xF1, 0x03];
const WAKE: [u8; 12] = [0; 12];
const STOP: [u8; 4] = [0x10, 0xFF, 0xF1, 0x45];

/// Print darkness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Density {
    Light,
    Medium,
    Dark,
}

impl Density {
    fn command(self) -> [u8; 5] {
        let n = match self {
            Density::Light => 0,
            Density::Medium => 1,
            Density::Dark => 2,
        };
        [0x10, 0xFF, 0x10, 0x00, n]
    }
}

/// A 1-bit image as the printer wants it: MSB first, a set bit is a black dot. Width is in
/// dots; rows are padded to whole bytes on the right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Bitmap {
    /// Bytes per raster line for this bitmap (width rounded up to a multiple of 8).
    pub fn width_bytes(&self) -> usize {
        self.width.div_ceil(8)
    }

    /// A blank 384-dot-wide bitmap (the pocket printer), kept for compatibility.
    pub fn blank(height: usize) -> Bitmap {
        Bitmap::blank_at(WIDTH_DOTS, height)
    }

    /// A blank bitmap of the given width in dots. The width is rounded up to a multiple of 8 for
    /// storage so rows stay byte-aligned.
    pub fn blank_at(width: usize, height: usize) -> Bitmap {
        let width_bytes = width.div_ceil(8);
        Bitmap { width, height, data: vec![0; height * width_bytes] }
    }

    pub fn set(&mut self, x: usize, y: usize) {
        if x < self.width && y < self.height {
            let wb = self.width_bytes();
            self.data[y * wb + x / 8] |= 0x80 >> (x % 8);
        }
    }

    pub fn get(&self, x: usize, y: usize) -> bool {
        if x < self.width && y < self.height {
            let wb = self.width_bytes();
            self.data[y * wb + x / 8] & (0x80 >> (x % 8)) != 0
        } else {
            false
        }
    }
}

/// The commands of one print job, in order. Each entry goes to the printer as one write, at the pace
/// set by `usb.rs`.
#[cfg(test)]
pub fn job(bitmap: &Bitmap, density: Density) -> Vec<Vec<u8>> {
    job_with_feed(bitmap, density, TEAR_OFF_DOTS)
}

/// Paper pushed out after a normal print so the ticket clears the tear bar (96 dots, about 12 mm).
/// 60 was tried and tore the last rows of a ticket off inside the printer; 80 left a QR code almost on the bar.
pub const TEAR_OFF_DOTS: u8 = 96;

/// Blank dots kept above and below the ink of a ticket (about 0.5 mm).
pub const EDGE_DOTS: usize = 4;

impl Bitmap {
    /// The bitmap without the blank rows at its top and bottom beyond `keep` of each, so a ticket
    /// does not burn paper on white. A wholly blank bitmap is left as it is.
    pub fn trimmed(&self, keep: usize) -> Bitmap {
        let wb = self.width_bytes();
        let blank = |y: usize| self.data[y * wb..(y + 1) * wb].iter().all(|b| *b == 0);
        let Some(first) = (0..self.height).find(|y| !blank(*y)) else { return self.clone() };
        let last = (0..self.height).rev().find(|y| !blank(*y)).unwrap_or(first);
        let (y0, y1) = (first.saturating_sub(keep), (last + 1 + keep).min(self.height));
        Bitmap { width: self.width, height: y1 - y0, data: self.data[y0 * wb..y1 * wb].to_vec() }
    }
}

/// Only advance the paper, as the end of a stream of live batches.
pub fn feed_only(dots: u8) -> Vec<Vec<u8>> {
    vec![ENABLE.to_vec(), WAKE.to_vec(), vec![0x1B, 0x4A, dots], STOP.to_vec()]
}

/// Like [`job`], but with the paper advance after the picture set by the caller; `0` adds none,
/// so consecutive batches join without a white gap.
pub fn job_with_feed(bitmap: &Bitmap, density: Density, feed_dots: u8) -> Vec<Vec<u8>> {
    let mut out = vec![ENABLE.to_vec(), WAKE.to_vec(), density.command().to_vec()];
    let wb = bitmap.width_bytes();
    for start in (0..bitmap.height).step_by(BAND_LINES) {
        let lines = BAND_LINES.min(bitmap.height - start);
        let mut band = vec![0x1D, 0x76, 0x30, 0x00, wb as u8, 0x00, (lines & 0xFF) as u8, (lines >> 8) as u8];
        band.extend_from_slice(&bitmap.data[start * wb..(start + lines) * wb]);
        out.push(band);
    }
    if feed_dots > 0 {
        out.push(vec![0x1B, 0x4A, feed_dots]);
    }
    out.push(STOP.to_vec());
    out
}

/// Bytes before the picture data of a raster band.
pub const BAND_HEADER: usize = 8;

/// Whether a command is a raster band.
pub fn is_band(cmd: &[u8]) -> bool {
    cmd.len() > BAND_HEADER && cmd.starts_with(&[0x1D, 0x76, 0x30, 0x00])
}

/// How many lines a raster band has: what the pace is counted in, as a narrow picture takes as long
/// to burn as a wide one.
pub fn band_lines(band: &[u8]) -> usize {
    usize::from(band[6]) + 256 * usize::from(band[7])
}

/// The commands this app may send, and no others: the printer also knows some that change its
/// firmware or its factory settings. Checked once more right before a job goes out.
pub fn is_allowed(cmd: &[u8]) -> bool {
    match cmd {
        [0x1D, 0x76, 0x30, 0x00, w, 0x00, low, high, data @ ..] => data.len() == usize::from(*w) * (usize::from(*low) + 256 * usize::from(*high)),
        [0x1B, 0x4A, _] => true,
        [0x10, 0xFF, 0x10, 0x00, n] => *n <= 2,
        _ => {
            let known: [&[u8]; 7] = [&ENABLE, &WAKE, &STOP, &QUERY_STATE, &QUERY_MODEL, &QUERY_FIRMWARE, &QUERY_BATTERY];
            known.contains(&cmd)
        }
    }
}

/// Read-only queries. Each is sent inside the activation sequence and answered with a few bytes.
pub const QUERY_MODEL: [u8; 4] = [0x10, 0xFF, 0x20, 0xF0];
pub const QUERY_FIRMWARE: [u8; 4] = [0x10, 0xFF, 0x20, 0xF1];
pub const QUERY_BATTERY: [u8; 4] = [0x10, 0xFF, 0x50, 0xF1];
/// Answered with one byte, see [`PrinterState`].
pub const QUERY_STATE: [u8; 3] = [0x10, 0xFF, 0x40];

/// A query wrapped the way the printer wants it: activation, wake-up, the query, stop.
pub fn query_job(query: &[u8]) -> Vec<Vec<u8>> {
    vec![ENABLE.to_vec(), WAKE.to_vec(), query.to_vec(), STOP.to_vec()]
}

/// An ASCII reply such as the model `A2Y` or the firmware `V1.06LY`.
pub fn parse_text(reply: &[u8]) -> Option<String> {
    let text: String = reply.iter().filter(|b| (0x20..0x7f).contains(*b)).map(|b| *b as char).collect();
    let text = text.trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

/// The battery reply `00 nn`, `nn` being a percentage.
pub fn parse_battery(reply: &[u8]) -> Option<u8> {
    match reply {
        [0x00, n] if *n <= 100 => Some(*n),
        _ => None,
    }
}

/// The one-byte answer to [`QUERY_STATE`]: a bit per condition, 0 when all is well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrinterState(pub u8);

impl PrinterState {
    /// `None` when the answer is not one byte with a meaning (a late answer to something else, say).
    pub fn parse(reply: &[u8]) -> Option<PrinterState> {
        match reply {
            [b] if b & 0x80 == 0 => Some(PrinterState(*b)),
            _ => None,
        }
    }

    pub fn printing(self) -> bool {
        self.0 & 0x01 != 0
    }

    pub fn lid_open(self) -> bool {
        self.0 & 0x02 != 0
    }

    pub fn out_of_paper(self) -> bool {
        self.0 & 0x04 != 0
    }

    pub fn battery_low(self) -> bool {
        self.0 & 0x08 != 0
    }

    pub fn too_hot(self) -> bool {
        self.0 & 0x50 != 0
    }

    pub fn charging(self) -> bool {
        self.0 & 0x20 != 0
    }

    /// Why the printer cannot print now, if it cannot.
    pub fn trouble(self) -> Option<&'static str> {
        if self.lid_open() {
            Some("The printer's lid is open: close it and try again.")
        } else if self.out_of_paper() {
            Some("The printer is out of paper.")
        } else if self.too_hot() {
            Some("The printer is too hot: give it a few minutes to cool down.")
        } else {
            None
        }
    }

    /// The state in a word or two.
    pub fn summary(self) -> &'static str {
        if self.lid_open() {
            "lid open"
        } else if self.out_of_paper() {
            "no paper"
        } else if self.too_hot() {
            "too hot"
        } else if self.battery_low() {
            "low battery"
        } else if self.charging() {
            "charging"
        } else {
            "ready"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_starts_with_the_activation_and_ends_with_stop() {
        let cmds = job(&Bitmap::blank(10), Density::Medium);
        assert_eq!(cmds[0], [0x10, 0xFF, 0xF1, 0x03]);
        assert_eq!(cmds[1], [0u8; 12], "the wake-up is its own write");
        assert_eq!(cmds[2], [0x10, 0xFF, 0x10, 0x00, 0x01]);
        assert!(!cmds.iter().any(|c| c.as_slice() == [0x1B, 0x40]), "the job proven over USB has no reset");
        assert_eq!(cmds[cmds.len() - 2], [0x1B, 0x4A, TEAR_OFF_DOTS]);
        assert_eq!(cmds[cmds.len() - 1], [0x10, 0xFF, 0xF1, 0x45]);
    }

    #[test]
    fn live_batches_can_skip_the_paper_advance_and_feed_once_at_the_end() {
        let tight = job_with_feed(&Bitmap::blank(10), Density::Medium, 0);
        assert!(!tight.iter().any(|c| c.as_slice() == [0x1B, 0x4A, TEAR_OFF_DOTS]));
        assert_eq!(tight.last().unwrap().as_slice(), [0x10, 0xFF, 0xF1, 0x45]);
        let feed = feed_only(TEAR_OFF_DOTS);
        assert_eq!(feed[2], [0x1B, 0x4A, TEAR_OFF_DOTS]);
        assert_eq!(feed[0], [0x10, 0xFF, 0xF1, 0x03], "even a feed needs the activation");
    }

    #[test]
    fn the_raster_goes_out_in_bands_of_24_lines() {
        let cmds = job(&Bitmap::blank(60), Density::Dark);
        let bands: Vec<_> = cmds.iter().filter(|c| c.starts_with(&[0x1D, 0x76, 0x30])).collect();
        assert_eq!(bands.len(), 3);
        assert_eq!(&bands[0][..8], &[0x1D, 0x76, 0x30, 0x00, 0x30, 0x00, 24, 0]);
        assert_eq!(bands[0].len(), 8 + 24 * WIDTH_BYTES);
        assert_eq!(&bands[2][6..8], &[12, 0], "the last band carries the remainder");
    }

    #[test]
    fn bits_are_msb_first_and_set_means_black() {
        let mut b = Bitmap::blank(1);
        b.set(0, 0);
        b.set(9, 0);
        assert_eq!(b.data[0], 0x80);
        assert_eq!(b.data[1], 0x40);
        assert!(b.get(0, 0) && b.get(9, 0) && !b.get(1, 0));
    }

    #[test]
    fn query_replies_are_decoded() {
        assert_eq!(parse_text(b"A2Y"), Some("A2Y".into()));
        assert_eq!(parse_text(&[0x00, b'V', b'1', b'.', b'0', b'6', b'L', b'Y', 0x0D]), Some("V1.06LY".into()));
        assert_eq!(parse_text(&[0x00, 0x01]), None);
        assert_eq!(parse_battery(&[0x00, 0x62]), Some(98));
        assert_eq!(parse_battery(&[0x01, 0x04]), None);
        assert_eq!(parse_battery(&[0x00, 0xFF]), None);
        let q = query_job(&QUERY_BATTERY);
        assert_eq!(q.first().unwrap().as_slice(), [0x10, 0xFF, 0xF1, 0x03]);
        assert_eq!(q[2], QUERY_BATTERY);
        assert_eq!(q.last().unwrap().as_slice(), [0x10, 0xFF, 0xF1, 0x45]);
    }

    #[test]
    fn the_job_is_exactly_the_one_proven_on_paper() {
        // What `usb_teste.py` sent, with the "Light" darkness.
        let mut b = Bitmap::blank(30);
        b.set(0, 0);
        b.set(383, 29);
        let mut expected = vec![vec![0x10, 0xFF, 0xF1, 0x03], vec![0; 12], vec![0x10, 0xFF, 0x10, 0x00, 0x00]];
        for (y, n) in [(0usize, 24usize), (24, 6)] {
            let mut band = vec![0x1D, 0x76, 0x30, 0x00, 0x30, 0x00, n as u8, 0x00];
            band.extend_from_slice(&b.data[y * 48..(y + n) * 48]);
            expected.push(band);
        }
        expected.push(vec![0x1B, 0x4A, 0x50]);
        expected.push(vec![0x10, 0xFF, 0xF1, 0x45]);
        // That job fed 80 dots; the app feeds `TEAR_OFF_DOTS`, and nothing else may differ.
        assert_eq!(job_with_feed(&b, Density::Light, 80), expected);
        *expected.iter_mut().rev().nth(1).unwrap() = vec![0x1B, 0x4A, TEAR_OFF_DOTS];
        assert_eq!(job(&b, Density::Light), expected);
    }

    #[test]
    fn every_state_bit_is_read() {
        let s = |b: u8| PrinterState::parse(&[b]).unwrap();
        assert_eq!((s(0).trouble(), s(0).printing(), s(0).summary()), (None, false, "ready"));
        assert!(s(0x01).printing() && s(0x01).trouble().is_none());
        assert!(s(0x02).lid_open() && s(0x02).trouble().unwrap().contains("lid"));
        assert!(s(0x04).out_of_paper() && s(0x04).trouble().unwrap().contains("paper"));
        assert!(s(0x08).battery_low() && s(0x08).trouble().is_none());
        assert!(s(0x10).too_hot() && s(0x40).too_hot() && s(0x10).trouble().unwrap().contains("hot"));
        assert!(s(0x20).charging() && s(0x20).trouble().is_none());
        assert!(!s(0x20).printing() && !s(0x20).too_hot() && !s(0x20).lid_open());
        let junk: [&[u8]; 4] = [&[], b"OK", &[0xAA], &[0, 0]];
        for reply in junk {
            assert_eq!(PrinterState::parse(reply), None, "{reply:02X?}");
        }
    }

    #[test]
    fn everything_the_app_sends_is_allowed_and_the_dangerous_commands_are_not() {
        for density in [Density::Light, Density::Medium, Density::Dark] {
            assert!(job(&Bitmap::blank(50), density).iter().all(|c| is_allowed(c)));
        }
        assert!(feed_only(80).iter().all(|c| is_allowed(c)));
        let queries: [&[u8]; 4] = [&QUERY_MODEL, &QUERY_FIRMWARE, &QUERY_BATTERY, &QUERY_STATE];
        for query in queries {
            assert!(query_job(query).iter().all(|c| is_allowed(c)));
        }
        // Reset, firmware and power-off settings, and anything nobody has heard of.
        let bad: [&[u8]; 9] = [
            &[0x10, 0xFF, 0x04],
            &[0x10, 0xFF, 0xE0],
            &[0x10, 0xFF, 0xE0, 0x01, 0x02],
            &[0x10, 0xFF, 0x12],
            &[0x10, 0xFF, 0x12, 0x00, 0x05],
            &[0x10, 0xFF, 0x10, 0x00, 0x03],
            &[0x1B, 0x40],
            &[],
            &[0x1D, 0x76, 0x30, 0x00, 0x30, 0x00, 24, 0, 0xFF],
        ];
        for cmd in bad {
            assert!(!is_allowed(cmd), "{cmd:02X?}");
        }
    }

    #[test]
    fn trimming_keeps_a_thin_edge_around_the_ink() {
        let mut b = Bitmap::blank(100);
        b.set(5, 40);
        b.set(5, 60);
        let t = b.trimmed(8);
        assert_eq!(t.height, 21 + 16);
        assert!(t.get(5, 8) && t.get(5, 28));
        assert_eq!(Bitmap::blank(30).trimmed(8).height, 30, "blank stays as it is");
        assert_eq!(b.trimmed(500), b, "never grows");
    }

    #[test]
    fn a_label_bitmap_is_112_dots_wide_with_14_byte_lines() {
        let b = Bitmap::blank_at(112, 240);
        assert_eq!(b.width, 112);
        assert_eq!(b.width_bytes(), 14);
        assert_eq!(b.data.len(), 240 * 14);
    }

    #[test]
    fn a_pocket_bitmap_still_uses_384_dots() {
        let b = Bitmap::blank(10);
        assert_eq!(b.width, WIDTH_DOTS);
        assert_eq!(b.width_bytes(), WIDTH_BYTES);
        assert_eq!(b.data.len(), 10 * WIDTH_BYTES);
    }

    #[test]
    fn blank_at_keeps_rows_aligned() {
        let b = Bitmap::blank_at(113, 3);
        assert_eq!(b.width, 113);
        assert_eq!(b.width_bytes(), 15, "113 dots round up to 15 bytes");
        assert_eq!(b.data.len(), 3 * 15);
    }
}
