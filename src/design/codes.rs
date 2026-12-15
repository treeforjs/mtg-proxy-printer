//! QR codes and barcodes, as shapes. A QR code's dark squares are joined into outlines where
//! they touch, so a code cuts as a few shapes rather than hundreds of squares. Printed, a
//! code is one piece made as Flatten makes one: its squares or bars print black and only
//! the clear border round it, which a reader needs, is cut. Cut from vinyl, the squares or
//! bars are what's cut, to weed round.

use qrcode::{EcLevel, QrCode};

use super::games::{self, Pages, Sheet};
use super::geom::{self, El, Point};
use super::text::{Text, TextAlign};
use super::{Kind, Shape};

/// How many squares of clear space a QR code needs round it.
pub const QR_QUIET: usize = 4;
/// Squares smaller than this, in millimetres, are hard to weed out of vinyl.
pub const CUT_SQUARE_MM: f64 = 3.0;
/// The narrowest bar (a barcode's module) that cuts cleanly from vinyl.
pub const CUT_BAR_MM: f64 = 1.0;
/// The smallest squares, and the narrowest bars, worth printing to scan.
pub const PRINTED_MIN_MM: (f64, f64) = (0.4, 0.25);
/// The smallest squares, and the narrowest bars, that can be cut at all.
pub const CUT_MIN_MM: (f64, f64) = (1.0, 0.5);
/// The most letters a Code 128 barcode can have here.
pub const MOST_LETTERS: usize = 48;
/// Black, for what prints.
const INK: [u8; 3] = [0, 0, 0];
/// What a printed code's clear border prints: nothing.
const PAPER: [u8; 3] = [0xFF, 0xFF, 0xFF];

/// How much of a QR code can be lost and still read: more makes more, smaller squares.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Correction {
    Low,
    #[default]
    Medium,
    Quartile,
    High,
}

impl Correction {
    pub const ALL: [Correction; 4] = [Correction::Low, Correction::Medium, Correction::Quartile, Correction::High];

    pub fn label(self) -> &'static str {
        match self {
            Correction::Low => "7%",
            Correction::Medium => "15%",
            Correction::Quartile => "25%",
            Correction::High => "30%",
        }
    }

    fn level(self) -> EcLevel {
        match self {
            Correction::Low => EcLevel::L,
            Correction::Medium => EcLevel::M,
            Correction::Quartile => EcLevel::Q,
            Correction::High => EcLevel::H,
        }
    }
}

/// The kinds of barcode there are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Symbology {
    /// Any text, in Code 128's code set B.
    #[default]
    Code128,
    /// 13 digits, as on things in shops.
    Ean13,
}

impl Symbology {
    pub const ALL: [Symbology; 2] = [Symbology::Code128, Symbology::Ean13];

    pub fn label(self) -> &'static str {
        match self {
            Symbology::Code128 => "Code 128",
            Symbology::Ean13 => "EAN-13",
        }
    }
}

/// Whether a code prints and is cut round, or is cut from vinyl.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Finish {
    #[default]
    Print,
    Cut,
}

impl Finish {
    pub const ALL: [Finish; 2] = [Finish::Print, Finish::Cut];

    pub fn label(self) -> &'static str {
        match self {
            Finish::Print => "Print, then cut",
            Finish::Cut => "Cut from vinyl",
        }
    }
}

/// A QR code or barcode's settings. Lengths in millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct Codes {
    /// What the QR code says: text, or a link.
    pub qr: String,
    pub correction: Correction,
    /// How wide the QR code is, without its clear border.
    pub qr_size: f64,
    pub symbology: Symbology,
    /// What a Code 128 barcode says, and an EAN-13's number.
    pub barcode: String,
    pub ean: String,
    /// How wide the bars are all together, without their clear border, and how tall.
    pub bars: (f64, f64),
    /// The barcode's words under it.
    pub words: bool,
    pub finish: Finish,
    /// How many to print, and which page of them to add (from 0) when they take more than one.
    pub copies: u32,
    pub page: usize,
}

/// The most of a code printed at once.
pub const MOST_COPIES: u32 = 200;

impl Default for Codes {
    fn default() -> Self {
        Self {
            qr: "https://example.com".into(),
            correction: Correction::Medium,
            qr_size: 40.0,
            symbology: Symbology::Code128,
            barcode: "MagicCraft".into(),
            ean: "590123412345".into(),
            bars: (60.0, 20.0),
            words: true,
            finish: Finish::Print,
            copies: 1,
            page: 0,
        }
    }
}

/// A grid of squares, `w` across, each dark or not, row after row.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub w: usize,
    pub dark: Vec<bool>,
}

impl Grid {
    pub fn h(&self) -> usize {
        self.dark.len().checked_div(self.w).unwrap_or(0)
    }

    pub fn at(&self, x: usize, y: usize) -> bool {
        x < self.w && self.dark.get(y * self.w + x).copied().unwrap_or(false)
    }

    pub fn count(&self) -> usize {
        self.dark.iter().filter(|d| **d).count()
    }
}

/// The QR code for `text`, its squares without the clear border.
pub fn qr(text: &str, correction: Correction) -> Result<Grid, String> {
    if text.is_empty() {
        return Err("Type the text or link for the QR code.".into());
    }
    let code = QrCode::with_error_correction_level(text.as_bytes(), correction.level())
        .map_err(|_| "That's too long for a QR code. Shorten it, or choose less correction.".to_owned())?;
    Ok(Grid { w: code.width(), dark: code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect() })
}

/// Code 128's bars and spaces, symbol by symbol, by value: each three bars and three spaces,
/// eleven modules in all, the widths of the bar, space, bar, space, bar and space in turn.
/// From the standard's table; 103, 104 and 105 start code sets A, B and C.
const CODE128: [&str; 106] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212", "221213", "221312", "231212", "112232", "122132",
    "122231", "113222", "123122", "123221", "223211", "221132", "221231", "213212", "223112", "312131", "311222", "321122", "321221", "312212",
    "322112", "322211", "212123", "212321", "232121", "111323", "131123", "131321", "112313", "132113", "132311", "211313", "231113", "231311",
    "112133", "112331", "132131", "113123", "113321", "133121", "313121", "211331", "231131", "213113", "213311", "213131", "311123", "311321",
    "331121", "312113", "312311", "332111", "314111", "221411", "431111", "111224", "111422", "121124", "121421", "141122", "141221", "112214",
    "112412", "122114", "122411", "142112", "142211", "241211", "221114", "413111", "241112", "134111", "111242", "121142", "121241", "114212",
    "124112", "124211", "411212", "421112", "421211", "212141", "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113",
    "411311", "113141", "114131", "311141", "411131", "211412", "211214", "211232",
];
/// The stop symbol: four bars, thirteen modules.
const CODE128_STOP: &str = "2331112";
/// Code set B's start symbol.
const START_B: usize = 104;
/// How many modules of clear space a Code 128 barcode needs each side.
const CODE128_QUIET: usize = 10;

/// The values of `text` in code set B, with the check value after them.
pub fn code128_values(text: &str) -> Result<Vec<usize>, String> {
    if text.is_empty() {
        return Err("Type what the barcode says.".into());
    }
    if text.chars().count() > MOST_LETTERS {
        return Err(format!("A barcode here can have up to {MOST_LETTERS} letters."));
    }
    let mut values = Vec::new();
    for c in text.chars() {
        match u32::from(c) {
            v @ 32..=127 => values.push(v as usize - 32),
            _ => return Err(format!("Code 128 takes letters, digits, spaces and everyday punctuation, without accents: not {c}.")),
        }
    }
    let check = (START_B + values.iter().enumerate().map(|(i, v)| (i + 1) * v).sum::<usize>()) % 103;
    values.push(check);
    Ok(values)
}

/// Bars from their widths, bar first: each a run of dark modules, each space a run of light.
fn modules(widths: &str, out: &mut Vec<bool>) {
    for (i, c) in widths.chars().enumerate() {
        let n = c.to_digit(10).unwrap_or(0) as usize;
        out.extend(std::iter::repeat_n(i % 2 == 0, n));
    }
}

/// A Code 128 barcode's modules: the start, the text, its check and the stop.
pub fn code128(text: &str) -> Result<Vec<bool>, String> {
    let values = code128_values(text)?;
    let mut out = Vec::new();
    for v in std::iter::once(START_B).chain(values) {
        modules(CODE128.get(v).copied().unwrap_or_default(), &mut out);
    }
    modules(CODE128_STOP, &mut out);
    Ok(out)
}

/// EAN-13's digits on the left of the middle, as seven modules each, dark where the bit is 1:
/// the L set. The R set on the right is the same turned light for dark, and the G set (on
/// the left, as the first digit says) is R backwards.
const EAN_L: [u8; 10] = [0b000_1101, 0b001_1001, 0b001_0011, 0b011_1101, 0b010_0011, 0b011_0001, 0b010_1111, 0b011_1011, 0b011_0111, 0b000_1011];
/// Which of the six digits left of the middle are in the G set, the first of them the
/// highest bit, by the first digit (which isn't drawn as bars of its own).
const EAN_PARITY: [u8; 10] = [0b00_0000, 0b00_1011, 0b00_1101, 0b00_1110, 0b01_0011, 0b01_1001, 0b01_1100, 0b01_0101, 0b01_0110, 0b01_1010];
/// How many modules of clear space EAN-13 needs on the left (where the first digit goes) and
/// on the right.
const EAN_QUIET: (usize, usize) = (11, 7);

/// The check digit of an EAN-13's first twelve digits.
pub fn ean_check(digits: &[u8]) -> u8 {
    let sum: u32 = digits.iter().take(12).enumerate().map(|(i, d)| u32::from(*d) * if i % 2 == 0 { 1 } else { 3 }).sum();
    ((10 - sum % 10) % 10) as u8
}

/// The 13 digits of an EAN-13 typed as 12 (its check digit worked out) or 13 (checked),
/// spaces and dashes left out.
pub fn ean_digits(typed: &str) -> Result<Vec<u8>, String> {
    let kept: String = typed.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
    let mut digits: Vec<u8> = Vec::new();
    for c in kept.chars() {
        match c.to_digit(10) {
            Some(d) => digits.push(d as u8),
            None => return Err("An EAN-13 is digits only: 12 of them, or 13 with the check digit.".into()),
        }
    }
    match digits.len() {
        12 => {
            digits.push(ean_check(&digits));
            Ok(digits)
        }
        13 => {
            let want = ean_check(&digits);
            if digits.last() != Some(&want) {
                return Err(format!("The last digit is the check digit, and should be {want}. Check the number, or type the first 12 digits."));
            }
            Ok(digits)
        }
        _ => Err("An EAN-13 is digits only: 12 of them, or 13 with the check digit.".into()),
    }
}

/// An EAN-13 barcode's 95 modules.
pub fn ean13(digits: &[u8]) -> Vec<bool> {
    let bits = |code: u8, out: &mut Vec<bool>| out.extend((0..7).rev().map(|b| code >> b & 1 == 1));
    let mut out = vec![true, false, true];
    let first = digits.first().map_or(0, |d| usize::from(*d));
    let parity = EAN_PARITY.get(first).copied().unwrap_or(0);
    for (i, d) in digits.iter().skip(1).take(6).enumerate() {
        let l = EAN_L.get(usize::from(*d)).copied().unwrap_or(0);
        let r = !l & 0x7F;
        let g = r.reverse_bits() >> 1;
        bits(if parity >> (5 - i) & 1 == 1 { g } else { l }, &mut out);
    }
    out.extend([false, true, false, true, false]);
    for d in digits.iter().skip(7).take(6) {
        bits(!EAN_L.get(usize::from(*d)).copied().unwrap_or(0) & 0x7F, &mut out);
    }
    out.extend([true, false, true]);
    out
}

/// The outlines round the dark squares of a grid, joined where they share a side: each
/// outer outline clockwise on the mat and each hole the other way round, so they fill
/// either way. The grid's lines across are at `xs`, and down at `ys` (one more of each than
/// there are squares). Squares that meet only at a corner are kept apart.
pub fn outline(grid: &Grid, xs: &[f64], ys: &[f64]) -> Vec<El> {
    let (w, h) = (grid.w, grid.h());
    let at = |x: isize, y: isize| x >= 0 && y >= 0 && grid.at(x as usize, y as usize);
    // Each side between a dark square and a light one, going round the dark one clockwise,
    // from the corner it starts at: east, south, west or north (bits 0 to 3 at each corner).
    let step = |dir: u8| match dir {
        0 => (1, 0),
        1 => (0, 1),
        2 => (-1, 0),
        _ => (0, -1),
    };
    let has = |bits: u8, dir: u8| bits >> dir & 1 == 1;
    let corner = |x: isize, y: isize| (y * (w as isize + 1) + x) as usize;
    let mut out_of = vec![0_u8; (w + 1) * (h + 1)];
    let mut sides = 0;
    for y in 0..h as isize {
        for x in 0..w as isize {
            if !at(x, y) {
                continue;
            }
            let each =
                [(!at(x, y - 1), (x, y), 0), (!at(x + 1, y), (x + 1, y), 1), (!at(x, y + 1), (x + 1, y + 1), 2), (!at(x - 1, y), (x, y + 1), 3)];
            for (open, (cx, cy), dir) in each {
                if open && let Some(o) = out_of.get_mut(corner(cx, cy)) {
                    *o |= 1 << dir;
                    sides += 1;
                }
            }
        }
    }
    let px = |x: isize, y: isize| -> Point { (xs.get(x as usize).copied().unwrap_or(0.0), ys.get(y as usize).copied().unwrap_or(0.0)) };
    let mut done = vec![0_u8; out_of.len()];
    let mut d = Vec::new();
    for y in 0..=h as isize {
        for x in 0..=w as isize {
            for first in 0..4 {
                let here = corner(x, y);
                let open = out_of.get(here).copied().unwrap_or(0) & !done.get(here).copied().unwrap_or(0);
                if !has(open, first) {
                    continue;
                }
                // Round the outline, turning right where two meet at a corner so squares that
                // only touch there stay apart, until the side it began with comes round again.
                let (mut cx, mut cy, mut dir) = (x, y, first);
                let mut pts = Vec::new();
                for _ in 0..sides {
                    if let Some(o) = done.get_mut(corner(cx, cy)) {
                        *o |= 1 << dir;
                    }
                    let (dx, dy) = step(dir);
                    (cx, cy) = (cx + dx, cy + dy);
                    let bits = out_of.get(corner(cx, cy)).copied().unwrap_or(0);
                    let Some(next) = [(dir + 1) % 4, dir, (dir + 3) % 4].into_iter().find(|n| has(bits, *n)) else { break };
                    if next != dir {
                        pts.push(px(cx, cy));
                    }
                    if (cx, cy, next) == (x, y, first) {
                        break;
                    }
                    dir = next;
                }
                // The corner it began at, where it turned last, starts it.
                if let Some((&p0, rest)) = pts.split_last() {
                    d.push(El::Move(p0));
                    d.extend(rest.iter().map(|&p| El::Line(p)));
                    d.push(El::Close);
                }
            }
        }
    }
    d
}

/// Lines `n` + 1 of them, `step` apart from `from`.
fn lines(n: usize, from: f64, step: f64) -> Vec<f64> {
    (0..=n).map(|i| from + step * i as f64).collect()
}

/// What a code is made of, placed from the top-left corner of its clear border: the squares
/// or bars as one outline, any words under them, and the clear border round them all.
struct Made {
    marks: Shape,
    words: Vec<Shape>,
    border: (f64, f64),
}

impl Made {
    /// Printed: one piece, its clear border cut and everything in it printed black.
    fn printed(self, name: &str) -> Shape {
        let (w, h) = self.border;
        let (cx, cy) = (w / 2.0, h / 2.0);
        let here = |s: Shape| Shape { x: s.x - cx, y: s.y - cy, ..s };
        let mut piece = Shape { name: name.to_owned(), ..Shape::new(Kind::Rect { w, h, corner: 0.0 }, (cx, cy)) };
        let mut parts = vec![Shape { colour: PAPER, ..Shape::new(Kind::Rect { w, h, corner: 0.0 }, (0.0, 0.0)) }];
        parts.push(here(Shape { colour: INK, ..self.marks }));
        parts.extend(self.words.into_iter().map(|s| here(Shape { colour: INK, ..s })));
        piece.parts = parts;
        piece.colour = INK;
        piece.print = true;
        piece
    }

    /// Cut: the squares or bars, and the words, each a shape to cut.
    fn cut(self) -> Vec<Shape> {
        std::iter::once(self.marks).chain(self.words).collect()
    }
}

/// Words with digits `height` tall, centred on `at`, in the font every design has.
fn words(s: &str, height: f64, at: Point) -> Option<Shape> {
    let digit = Text::new("0");
    let tall = digit.laid().size.1;
    if s.trim().is_empty() || tall.is_nan() || tall <= 0.0 {
        return None;
    }
    let t = Text { align: TextAlign::Centre, size: digit.size * height / tall, ..Text::new(s) };
    Some(Shape::new(Kind::Text(t), at))
}

/// The smallest a square or bar can be to print and scan, or to cut, and which it is.
fn smallest(finish: Finish, (printed, cut): (f64, f64)) -> (f64, &'static str) {
    match finish {
        Finish::Print => (printed, "print and scan"),
        Finish::Cut => (cut, "cut"),
    }
}

/// A QR code's squares, `size` across, with its clear border round them; and how big each
/// square is.
fn make_qr(c: &Codes) -> Result<(Made, f64), String> {
    let grid = qr(&c.qr, c.correction)?;
    let m = c.qr_size / grid.w as f64;
    let (min, what) = smallest(c.finish, (PRINTED_MIN_MM.0, CUT_MIN_MM.0));
    if m.is_nan() || m < min {
        return Err(format!("Each square would be {} mm, too small to {what}. Make the code bigger.", geom::short(m)));
    }
    let q = QR_QUIET as f64 * m;
    let marks = Shape::from_path(&outline(&grid, &lines(grid.w, q, m), &lines(grid.h(), q, m)), "QR code");
    let side = c.qr_size + 2.0 * q;
    Ok((Made { marks, words: Vec::new(), border: (side, side) }, m))
}

/// A barcode's bars, `bars` wide and tall, with its words under them if it has them, and
/// its clear border round them; and how wide the narrowest bar is.
fn make_barcode(c: &Codes) -> Result<(Made, f64), String> {
    let (bars, said, quiet) = match c.symbology {
        Symbology::Code128 => (code128(&c.barcode)?, vec![c.barcode.clone()], (CODE128_QUIET, CODE128_QUIET)),
        Symbology::Ean13 => {
            let digits = ean_digits(&c.ean)?;
            let text: String = digits.iter().map(|d| char::from(b'0' + d)).collect();
            let groups = [text.get(..1), text.get(1..7), text.get(7..)].map(|g| g.unwrap_or_default().to_owned());
            (ean13(&digits), groups.to_vec(), EAN_QUIET)
        }
    };
    let (bw, bh) = c.bars;
    let x = bw / bars.len() as f64;
    let (min, what) = smallest(c.finish, (PRINTED_MIN_MM.1, CUT_MIN_MM.1));
    if x.is_nan() || x < min {
        return Err(format!("The narrowest bars would be {} mm, too thin to {what}. Make the barcode wider.", geom::short(x)));
    }
    if bh.is_nan() || bh < 5.0 {
        return Err("The bars need to be at least 5 mm tall.".into());
    }
    // The words' digits a sixth as tall as the bars, from 2 to 6 mm, and smaller if that's
    // too wide: no wider than the bars, or than each half of an EAN-13's.
    let mut tall = (bh / 6.0).clamp(2.0, 6.0);
    let (widest, room) = match c.symbology {
        Symbology::Code128 => (said.first(), bw),
        Symbology::Ean13 => (said.get(1), 40.0 * x),
    };
    if let Some(wide) = widest.and_then(|s| words(s, tall, (0.0, 0.0))).map(|s| s.kind.natural_size().0)
        && wide > room
    {
        tall *= room / wide;
    }
    // A clear border above and below too, and the words in it under the bars, a gap below.
    let margin = (2.0 * x).max(1.0);
    let gap = tall * 0.35;
    let left = quiet.0 as f64 * x;
    let foot = margin + bh;
    let mut grid = Grid { w: bars.len(), dark: bars.clone() };
    let mut ys = vec![margin, foot];
    let mut said_shapes = Vec::new();
    if c.words {
        let centres = match c.symbology {
            Symbology::Code128 => vec![left + bw / 2.0],
            Symbology::Ean13 => {
                // The guard bars reach down beside the digits, which go under each half,
                // and the first in the clear space on the left.
                grid.dark.extend(bars.iter().enumerate().map(|(i, b)| *b && matches!(i, 0..=2 | 45..=49 | 92..=94)));
                ys.push(foot + gap + tall * 0.6);
                vec![left - 4.5 * x, left + 24.0 * x, left + 71.0 * x]
            }
        };
        said_shapes = said.iter().zip(centres).filter_map(|(s, cx)| words(s, tall, (cx, foot + gap + tall / 2.0))).collect();
    }
    let marks = Shape::from_path(&outline(&grid, &lines(bars.len(), left, x), &ys), "Barcode");
    let below = if c.words { gap + tall } else { 0.0 };
    let border = (left + bw + quiet.1 as f64 * x, foot + below + margin);
    Ok((Made { marks, words: said_shapes, border }, x))
}

/// Whether a QR code (or else a barcode) is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    Qr,
    Bar,
}

impl Code {
    fn name(self) -> &'static str {
        match self {
            Code::Qr => "QR code",
            Code::Bar => "Barcode",
        }
    }

    fn made(self, c: &Codes) -> Result<(Made, f64), String> {
        match self {
            Code::Qr => make_qr(c),
            Code::Bar => make_barcode(c),
        }
    }
}

/// The code as the settings have it: printed, one piece to print and cut round; cut, its
/// squares or bars (and words) as shapes to cut. Placed from the top-left of its clear
/// border.
pub fn make(c: &Codes, code: Code) -> Result<Vec<Shape>, String> {
    let (made, _) = code.made(c)?;
    Ok(match c.finish {
        Finish::Print => vec![made.printed(code.name())],
        Finish::Cut => made.cut(),
    })
}

/// As many of the code as asked for, printed, in rows on the sheet: the page of them asked
/// for.
pub fn on_sheet(c: &Codes, code: Code, sheet: &Sheet) -> Result<Pages, String> {
    let (made, _) = code.made(c)?;
    let one = made.printed(code.name());
    let what = match code {
        Code::Qr => "A QR code",
        Code::Bar => "A barcode",
    };
    games::lay_out(vec![one; c.copies.clamp(1, MOST_COPIES) as usize], sheet, games::PRINTED_GAP_MM, c.page, what)
}

/// How big the code's squares, or its narrowest bars, come out; the clear space it needs
/// round it; and a word when they're on the small side to weed out of vinyl.
pub fn advice(c: &Codes, code: Code) -> Option<(f64, f64, Option<String>)> {
    let (made, m) = code.made(c).ok()?;
    let quiet = match code {
        Code::Qr => QR_QUIET as f64 * m,
        Code::Bar => made.marks.bounds().map_or(0.0, |b| b.x0),
    };
    let small = match (c.finish, code) {
        (Finish::Cut, Code::Qr) if m < CUT_SQUARE_MM => Some(format!(
            "Squares under {CUT_SQUARE_MM} mm are fiddly to weed out of vinyl. Make the code bigger, or choose less correction for fewer, bigger squares."
        )),
        (Finish::Cut, Code::Bar) if m < CUT_BAR_MM => {
            Some(format!("Bars under {CUT_BAR_MM} mm wide are fiddly to weed out of vinyl. Make the barcode wider, or have it say less."))
        }
        _ => None,
    };
    Some((m, quiet, small))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::design::geom::Bounds;
    use crate::design::render::{self, Placement};
    use crate::design::template::{Templates, Which};
    use crate::design::{Design, Material, Op, boolean, cut, print};
    use crate::layout::LayoutSettings;

    /// What a shape covers, its holes taken away, by the way round its outlines go.
    fn signed_area(s: &Shape) -> f64 {
        s.polys().iter().map(|p| p.pts.iter().zip(p.pts.iter().cycle().skip(1)).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum::<f64>() / 2.0).sum()
    }

    fn loops(d: &[El]) -> usize {
        d.iter().filter(|e| matches!(e, El::Move(_))).count()
    }

    /// What a reader makes of the shapes drawn black on white, `scale` pixels to the
    /// millimetre, with a white margin.
    fn read(shapes: &[Shape], scale: f64) -> Vec<String> {
        let b = geom::union_all(shapes.iter().filter_map(Shape::bounds)).unwrap();
        let margin = 40.0;
        let (w, h) = ((b.w() * scale + 2.0 * margin).ceil() as u32, (b.h() * scale + 2.0 * margin).ceil() as u32);
        let mut px = tiny_skia::Pixmap::new(w, h).unwrap();
        px.fill(tiny_skia::Color::WHITE);
        let at = Placement { scale, origin: (margin - b.x0 * scale, margin - b.y0 * scale) };
        for s in shapes {
            render::draw_shape(&mut px, s, &at, 1.0);
        }
        let grey = |x: usize, y: usize| {
            px.pixel(x as u32, y as u32).map_or(255, |p| ((u16::from(p.red()) + u16::from(p.green()) + u16::from(p.blue())) / 3) as u8)
        };
        let mut img = rqrr::PreparedImage::prepare_from_greyscale(w as usize, h as usize, grey);
        img.detect_grids().into_iter().filter_map(|g| g.decode().ok()).map(|(_, said)| said).collect()
    }

    #[test]
    fn a_qr_code_reads_back_as_what_it_says_printed_or_cut() {
        for (said, correction) in [
            ("https://example.com", Correction::Low),
            ("https://example.com/a/longer/link?with=more&in=it", Correction::Medium),
            ("Table 7", Correction::Quartile),
            ("MagicCraft", Correction::High),
        ] {
            let c = Codes { qr: said.into(), correction, qr_size: 50.0, ..Codes::default() };
            // Printed: the piece, its clear border white and its squares black.
            let printed = make(&c, Code::Qr).unwrap();
            assert_eq!(read(&printed, 8.0), vec![said.to_owned()], "{correction:?}");
            // Cut: the squares, joined into a few outlines.
            let cut = make(&Codes { finish: Finish::Cut, ..c }, Code::Qr).unwrap();
            let [marks] = cut.as_slice() else { panic!("{cut:?}") };
            let marks = Shape { colour: INK, ..marks.clone() };
            assert_eq!(read(&[marks], 8.0), vec![said.to_owned()]);
        }
    }

    #[test]
    fn the_squares_are_joined_into_outlines_covering_just_them() {
        for correction in Correction::ALL {
            let grid = qr("https://example.com", correction).unwrap();
            let c = Codes { correction, qr_size: 50.0, finish: Finish::Cut, ..Codes::default() };
            let m = c.qr_size / grid.w as f64;
            let shapes = make(&c, Code::Qr).unwrap();
            let [marks] = shapes.as_slice() else { panic!() };
            let Kind::Path { d } = &marks.kind else { panic!() };
            let want = grid.count() as f64 * m * m;
            assert!((signed_area(marks).abs() - want).abs() < 1e-6, "{correction:?}: {} for {want}", signed_area(marks));
            assert!((boolean::size(&boolean::area(marks)) - want).abs() < 0.01);
            // Far fewer outlines than squares, each with a corner where it turns and nowhere else.
            assert!(loops(d) * 4 < grid.count(), "{} outlines for {} squares", loops(d), grid.count());
            for p in marks.polys() {
                let n = p.pts.len();
                for i in 0..n {
                    let (a, b, c) = (p.pts[i], p.pts[(i + 1) % n], p.pts[(i + 2) % n]);
                    let cross = (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0);
                    assert!(cross.abs() > 1e-9, "a corner that doesn't turn at {b:?}");
                }
            }
        }
        // Squares that only touch at a corner stay apart; a ring keeps its hole.
        let unit = |n: usize| lines(n, 0.0, 1.0);
        let apart = outline(&Grid { w: 2, dark: vec![true, false, false, true] }, &unit(2), &unit(2));
        assert_eq!((loops(&apart), apart.len()), (2, 2 * 5), "{apart:?}");
        let checks = outline(&Grid { w: 3, dark: vec![true, false, true, false, true, false, true, false, true] }, &unit(3), &unit(3));
        assert_eq!(loops(&checks), 5);
        let ring =
            Shape::from_path(&outline(&Grid { w: 3, dark: vec![true, true, true, true, false, true, true, true, true] }, &unit(3), &unit(3)), "Ring");
        assert_eq!(ring.polys().len(), 2);
        assert!((signed_area(&ring).abs() - 8.0).abs() < 1e-9);
        assert!((boolean::size(&boolean::area(&ring)) - 8.0).abs() < 1e-6);
    }

    #[test]
    fn a_printed_code_keeps_its_clear_border_and_is_cut_round_it() {
        let c = Codes { qr_size: 30.0, ..Codes::default() };
        let grid = qr(&c.qr, c.correction).unwrap();
        let m = c.qr_size / grid.w as f64;
        let made = make(&c, Code::Qr).unwrap();
        let [piece] = made.as_slice() else { panic!() };
        assert!(piece.print && piece.op == Op::Cut && piece.name == "QR code");
        let Kind::Rect { w, h, corner } = piece.kind else { panic!("{:?}", piece.kind) };
        let side = c.qr_size + 2.0 * QR_QUIET as f64 * m;
        assert!((w - side).abs() < 1e-9 && (h - side).abs() < 1e-9 && corner == 0.0);
        // White paper the size of the piece, then the squares in black, 4 squares in from
        // its edge all round: the code's corners are its finder squares, which are dark.
        let [paper, marks] = piece.parts.as_slice() else { panic!() };
        assert_eq!((paper.colour, marks.colour), (PAPER, INK));
        let pb = paper.bounds().unwrap();
        let mb = marks.bounds().unwrap();
        let q = QR_QUIET as f64 * m;
        for (edge, inner) in [(pb.x0, mb.x0 - q), (pb.y0, mb.y0 - q), (pb.x1, mb.x1 + q), (pb.y1, mb.y1 + q)] {
            assert!((edge - inner).abs() < 1e-6, "{pb:?} {mb:?}");
        }
        assert!((mb.w() - c.qr_size).abs() < 1e-6);
    }

    #[test]
    fn printed_codes_go_on_a_page_to_print_then_cut() {
        let layout = LayoutSettings::default();
        let letter = Design { material: Material { w: 215.9, h: 279.4 }, ..Design::default() };
        let sheet = Sheet::for_design(&letter, &layout).unwrap();
        for which in [Which::QrCode, Which::Barcode] {
            let t = Templates { which, codes: Codes { copies: 12, ..Codes::default() }, ..Templates::default() };
            assert!(t.prints());
            let pages = t.make_on(&sheet).unwrap();
            assert_eq!((pages.total, pages.pieces.len()), (12, 12));
            let mut d = letter.clone();
            d.add_printed(pages.pieces, &sheet);
            assert!(print::check(&d, &layout).is_ok(), "{which:?}");
            assert_eq!(cut::pieces(&d).len(), 12, "each cut round once");
            // Cut from vinyl instead, it's the squares or bars to cut, nothing printed.
            let vinyl = Templates { codes: Codes { finish: Finish::Cut, qr_size: 80.0, bars: (150.0, 40.0), ..t.codes.clone() }, ..t };
            assert!(!vinyl.prints());
            let parts = vinyl.make(304.8).unwrap();
            assert!(parts.iter().flatten().all(|s| !s.print && s.op == Op::Cut && s.parts.is_empty()));
        }
    }

    #[test]
    fn small_squares_cut_from_vinyl_are_warned_about() {
        let c = Codes { finish: Finish::Cut, qr_size: 40.0, ..Codes::default() };
        let (m, quiet, small) = advice(&c, Code::Qr).unwrap();
        assert!(m < CUT_SQUARE_MM && small.is_some());
        assert!((quiet - 4.0 * m).abs() < 1e-9);
        let (m, _, small) = advice(&Codes { qr_size: 120.0, ..c.clone() }, Code::Qr).unwrap();
        assert!(m >= CUT_SQUARE_MM && small.is_none());
        // Printed, small squares are fine.
        assert!(advice(&Codes { finish: Finish::Print, ..c.clone() }, Code::Qr).unwrap().2.is_none());
        // Too small to cut at all, or too much to fit in a QR code.
        assert!(make(&Codes { qr_size: 10.0, ..c.clone() }, Code::Qr).is_err());
        assert!(make(&Codes { qr: "x".repeat(4000), ..c.clone() }, Code::Qr).is_err());
        assert!(make(&Codes { qr: String::new(), ..c }, Code::Qr).is_err());
    }

    #[test]
    fn code_128_is_drawn_from_the_standard_table_with_its_check_symbol() {
        // Every symbol three bars and three spaces over 11 modules, the bars an even number
        // of them; the stop four bars over 13; and no two the same.
        for (v, w) in CODE128.iter().enumerate() {
            let widths: Vec<u32> = w.chars().map(|c| c.to_digit(10).unwrap()).collect();
            assert_eq!((widths.len(), widths.iter().sum::<u32>()), (6, 11), "{v}");
            assert_eq!(widths.iter().step_by(2).sum::<u32>() % 2, 0, "{v}");
        }
        let all: BTreeSet<&str> = CODE128.iter().copied().collect();
        assert_eq!(all.len(), 106);
        assert_eq!(CODE128_STOP.chars().map(|c| c.to_digit(10).unwrap()).sum::<u32>(), 13);
        // "A": its value 33, and its check (104 + 1 × 33) mod 103 = 34.
        assert_eq!(code128_values("A").unwrap(), vec![33, 34]);
        let mut want = Vec::new();
        for w in ["211214", "111323", "131123", "2331112"] {
            modules(w, &mut want);
        }
        assert_eq!(code128("A").unwrap(), want);
        // The check weighs each symbol by where it is.
        assert_eq!(code128_values("AB").unwrap(), vec![33, 34, (104 + 33 + 2 * 34) % 103]);
        assert_eq!(code128_values("Wikipedia").unwrap().last(), Some(&88));
        let bars = code128("MagicCraft").unwrap();
        assert_eq!(bars.len(), 11 * (10 + 2) + 13);
        assert!(bars[0] && *bars.last().unwrap(), "it starts and ends with a bar");
        assert!(code128("café").is_err() && code128("").is_err());
    }

    #[test]
    fn ean_13_has_its_check_digit_and_its_halves() {
        assert_eq!(ean_check(&[4, 0, 0, 6, 3, 8, 1, 3, 3, 3, 9, 3]), 1);
        assert_eq!(ean_check(&[5, 9, 0, 1, 2, 3, 4, 1, 2, 3, 4, 5]), 7);
        assert_eq!(ean_digits("590123412345").unwrap(), vec![5, 9, 0, 1, 2, 3, 4, 1, 2, 3, 4, 5, 7]);
        assert_eq!(ean_digits("5 901234 123457").unwrap().len(), 13);
        assert!(ean_digits("5901234123458").unwrap_err().contains("should be 7"));
        assert!(ean_digits("59012341234").is_err() && ean_digits("59012341234x").is_err());
        let bars = ean13(&ean_digits("5901234123457").unwrap());
        let bits = |s: &str| s.chars().map(|c| c == '1').collect::<Vec<_>>();
        assert_eq!(bars.len(), 95);
        assert_eq!(bars[..3], bits("101"));
        assert_eq!(bars[45..50], bits("01010"));
        assert_eq!(bars[92..], bits("101"));
        // A first digit 5 sets the left half L G G L L G: a 9 from the L set, then a 0
        // from the G set; on the right, a 1 from the R set.
        assert_eq!(bars[3..10], bits("0001011"));
        assert_eq!(bars[10..17], bits("0100111"));
        assert_eq!(bars[50..57], bits("1100110"));
    }

    #[test]
    fn a_barcode_has_its_words_under_it_inside_its_clear_border() {
        for (symbology, quiet) in [(Symbology::Code128, (CODE128_QUIET, CODE128_QUIET)), (Symbology::Ean13, EAN_QUIET)] {
            let c = Codes { symbology, ..Codes::default() };
            let made = make(&c, Code::Bar).unwrap();
            let [piece] = made.as_slice() else { panic!() };
            let border = piece.bounds().unwrap();
            let local = Bounds::new(border.x0 - piece.x, border.y0 - piece.y, border.x1 - piece.x, border.y1 - piece.y);
            let [_, marks, words @ ..] = piece.parts.as_slice() else { panic!() };
            let mb = marks.bounds().unwrap();
            let n = match symbology {
                Symbology::Code128 => code128(&c.barcode).unwrap().len(),
                Symbology::Ean13 => 95,
            };
            let x = c.bars.0 / n as f64;
            assert!((mb.w() - c.bars.0).abs() < 1e-6);
            assert!((mb.x0 - local.x0 - quiet.0 as f64 * x).abs() < 1e-6);
            assert!((local.x1 - mb.x1 - quiet.1 as f64 * x).abs() < 1e-6);
            assert_eq!(words.len(), if symbology == Symbology::Ean13 { 3 } else { 1 });
            for w in words {
                let wb = w.bounds().unwrap();
                assert!(local.contains_bounds(&wb), "{wb:?} in {local:?}");
                assert!(wb.y0 > mb.y0 + c.bars.1 - 1e-6, "under the bars");
            }
            // Without its words it's shorter, and no wider.
            let bare = make(&Codes { words: false, ..c.clone() }, Code::Bar).unwrap();
            let bb = bare[0].bounds().unwrap();
            assert!(bb.h() < border.h() && (bb.w() - border.w()).abs() < 1e-6);
        }
        // Long words are made smaller to fit under the bars.
        let long = Codes { barcode: "WWWWWWWWWWWWWWWWWWWW".into(), bars: (80.0, 20.0), ..Codes::default() };
        let made = make(&long, Code::Bar).unwrap();
        let wb = made[0].parts[2].bounds().unwrap();
        assert!(wb.w() <= long.bars.0 + 1e-6, "{}", wb.w());
    }
}
