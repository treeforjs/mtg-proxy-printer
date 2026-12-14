//! The Hershey fonts: single-line ("engraving") fonts, each letter a few strokes for a pen
//! to draw, not an outline to cut round. Dr. A. V. Hershey drew them at the U.S. National
//! Bureau of Standards; the data is in James Hurt's format, and the acknowledgement that has
//! to go with it is in `assets/fonts/hershey/hershey.txt`.
//!
//! Each font file has a line for each character from space to `~`: a number, the count of
//! coordinate pairs, the letter's left and right edges as a pair, then its strokes as pairs.
//! Every coordinate is a character, its distance from `R`; ` R` lifts the pen. Down is more,
//! as on the page, and the baseline is at 9.

use std::sync::OnceLock;

use super::{Laid, Letter, Text, arrange};
use crate::design::geom::El;

/// The families, as the font picker lists them.
pub const FAMILIES: [&str; 3] = ["Hershey Sans", "Hershey Script", "Hershey Serif"];

/// Each face: its family, whether it's bold and italic, and its data.
const FACES: [(&str, bool, bool, &str); 8] = [
    ("Hershey Sans", false, false, include_str!("../../../assets/fonts/hershey/futural.jhf")),
    ("Hershey Sans", true, false, include_str!("../../../assets/fonts/hershey/futuram.jhf")),
    ("Hershey Serif", false, false, include_str!("../../../assets/fonts/hershey/timesr.jhf")),
    ("Hershey Serif", true, false, include_str!("../../../assets/fonts/hershey/timesrb.jhf")),
    ("Hershey Serif", false, true, include_str!("../../../assets/fonts/hershey/timesi.jhf")),
    ("Hershey Serif", true, true, include_str!("../../../assets/fonts/hershey/timesib.jhf")),
    ("Hershey Script", false, false, include_str!("../../../assets/fonts/hershey/scripts.jhf")),
    ("Hershey Script", true, false, include_str!("../../../assets/fonts/hershey/scriptc.jhf")),
];

/// The font's em, in its own units: capitals are 21 tall, about two thirds of it, as in most
/// fonts.
const EM: f64 = 32.0;
/// Where the letters sit, in the font's units.
const BASELINE: f64 = 9.0;
/// From one line's baseline to the next, in the font's units: a little more than the em, as
/// fonts usually have.
const LINE: f64 = 40.0;

/// One character: where it starts and ends across, and its strokes.
#[derive(Clone, Debug, Default, PartialEq)]
struct Glyph {
    left: f64,
    right: f64,
    strokes: Vec<Vec<(f64, f64)>>,
}

/// A font's characters, from space on.
fn parse(data: &str) -> Vec<Glyph> {
    data.lines().map(|line| glyph(line.as_bytes()).unwrap_or_default()).collect()
}

fn glyph(line: &[u8]) -> Option<Glyph> {
    let count: usize = std::str::from_utf8(line.get(5..8)?).ok()?.trim().parse().ok()?;
    let at = |b: u8| f64::from(b) - f64::from(b'R');
    let (left, right) = (at(*line.get(8)?), at(*line.get(9)?));
    let mut strokes = Vec::new();
    let mut stroke: Vec<(f64, f64)> = Vec::new();
    for &[x, y] in line.get(10..10 + 2 * count.saturating_sub(1))?.as_chunks::<2>().0 {
        if x == b' ' && y == b'R' {
            strokes.push(std::mem::take(&mut stroke));
        } else {
            stroke.push((at(x), at(y)));
        }
    }
    strokes.push(stroke);
    strokes.retain(|s| !s.is_empty());
    Some(Glyph { left, right, strokes })
}

/// Every face, read the first time it's needed.
fn faces() -> &'static [Vec<Glyph>] {
    static FONTS: OnceLock<Vec<Vec<Glyph>>> = OnceLock::new();
    FONTS.get_or_init(|| FACES.iter().map(|(_, _, _, data)| parse(data)).collect())
}

/// Whether the family has a bold face, and an italic one; nothing if it isn't a Hershey font.
pub fn styles(family: &str) -> Option<(bool, bool)> {
    let faces: Vec<_> = FACES.iter().filter(|f| f.0 == family).collect();
    (!faces.is_empty()).then(|| (faces.iter().any(|f| f.1), faces.iter().any(|f| f.2)))
}

/// The face nearest the style asked for, as with installed fonts: italic goes first, then bold.
fn face(family: &str, bold: bool, italic: bool) -> Option<&'static [Glyph]> {
    let i = [(bold, italic), (bold, false), (false, italic), (false, false)]
        .into_iter()
        .find_map(|(b, it)| FACES.iter().position(|f| f.0 == family && f.1 == b && f.2 == it))?;
    faces().get(i).map(Vec::as_slice)
}

/// The character a font without it draws instead: the plain one for typographers' quotes and
/// dashes, and a question mark for the rest.
fn plain(c: char) -> char {
    match c {
        ' '..='~' => c,
        '‘' | '’' | '‚' | '′' => '\'',
        '“' | '”' | '„' | '″' => '"',
        '–' | '—' | '−' | '‐' => '-',
        '\u{a0}' | '\t' => ' ',
        _ => '?',
    }
}

/// The text laid out in a Hershey font, if it's in one: letters as open strokes, spaced,
/// lined up and bent as text in any font is.
pub fn lay(t: &Text) -> Option<Laid> {
    let glyphs = face(&t.font, t.bold, t.italic)?;
    let k = t.size / EM;
    let line_step = LINE * k * t.line;
    let mut lines = Vec::new();
    for (n, line) in t.text.split('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let baseline = n as f64 * line_step;
        let mut letters = Vec::new();
        let mut pen = 0.0;
        let mut width: f64 = 0.0;
        for c in line.chars() {
            // The font's lines start at the space; `plain` keeps to what it has.
            let Some(g) = glyphs.get((u32::from(plain(c)) - u32::from(' ')) as usize) else { continue };
            let at = |(x, y): (f64, f64)| (pen + (x - g.left) * k, baseline + (y - BASELINE) * k);
            let mut outline = Vec::new();
            for stroke in &g.strokes {
                for (i, &p) in stroke.iter().enumerate() {
                    outline.push(if i == 0 { El::Move(at(p)) } else { El::Line(at(p)) });
                }
            }
            if !outline.is_empty() {
                letters.push(Letter { text: c.to_string(), outline });
            }
            let advance = (g.right - g.left) * k;
            pen += advance;
            width = width.max(pen);
            if advance != 0.0 {
                pen += t.letter;
            }
        }
        lines.push((letters, width));
    }
    Some(Laid { single_line: true, ..arrange(t, lines) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::geom::{self, Bounds};
    use crate::design::text::TextAlign;

    fn text(s: &str) -> Text {
        Text { font: "Hershey Sans".into(), ..Text::new(s) }
    }

    fn bounds(outline: &[El]) -> Bounds {
        Bounds::of_polys(&geom::flatten(outline, geom::TOLERANCE_MM)).unwrap()
    }

    #[test]
    fn every_face_has_every_character() {
        for (face, (name, ..)) in faces().iter().zip(FACES) {
            assert_eq!(face.len(), 96, "{name}: a line for each character from space on");
            let a = &face[usize::from(b'A' - b' ')];
            assert!(a.right > a.left && !a.strokes.is_empty(), "{name}: {a:?}");
            assert!(face[0].strokes.is_empty(), "{name}: the space is blank");
        }
        // The simplex A: up one side, down the other, and the bar across.
        let a = &faces()[0][usize::from(b'A' - b' ')];
        assert_eq!((a.left, a.right), (-9.0, 9.0));
        assert_eq!(a.strokes, [vec![(0.0, -12.0), (-8.0, 9.0)], vec![(0.0, -12.0), (8.0, 9.0)], vec![(-5.0, 2.0), (5.0, 2.0)]]);
    }

    #[test]
    fn letters_are_open_strokes_on_the_baseline() {
        let l = text("A").laid();
        assert!(l.single_line && !l.missing);
        let outline = l.outline();
        assert!(!outline.contains(&El::Close), "nothing closes: {outline:?}");
        let polys = geom::flatten(&outline, geom::TOLERANCE_MM);
        assert_eq!(polys.len(), 3);
        assert!(polys.iter().all(|p| !p.closed));
        // 21 units tall at 20 mm to 32 units.
        assert!((l.size.1 - 21.0 * 20.0 / 32.0).abs() < 1e-9, "{:?}", l.size);
        assert!((l.size.0 - 16.0 * 20.0 / 32.0).abs() < 1e-9, "{:?}", l.size);
    }

    #[test]
    fn spacing_alignment_and_curve_apply_as_to_any_font() {
        let plain = text("HHHH").laid().size;
        let spaced = Text { letter: 2.0, ..text("HHHH") }.laid().size;
        assert!((spaced.0 - plain.0 - 6.0).abs() < 1e-9, "three gaps of 2 mm: {spaced:?} {plain:?}");
        let left_of = |align| {
            let l = Text { align, ..text("HHHH\nH") }.laid();
            bounds(&l.letters[4].outline).x0
        };
        let (l, c, r) = (left_of(TextAlign::Left), left_of(TextAlign::Centre), left_of(TextAlign::Right));
        assert!(l < c && c < r, "{l} {c} {r}");
        let two = Text { line: 2.0, ..text("H\nH") }.laid().size;
        assert!((two.1 - text("H\nH").laid().size.1 - 25.0).abs() < 1e-9, "a line further apart: {two:?}");
        let curved = Text { curve: 90.0, ..text("HHHHHHHH") }.laid();
        let (first, middle) = (bounds(&curved.letters[0].outline), bounds(&curved.letters[4].outline));
        assert!(first.y0 - middle.y0 > 5.0, "the ends drop: {first:?} {middle:?}");
        assert!(curved.single_line);
    }

    #[test]
    fn faces_and_characters_fall_back_sensibly() {
        assert_eq!(styles("Hershey Serif"), Some((true, true)));
        assert_eq!(styles("Hershey Sans"), Some((true, false)));
        assert_eq!(styles("Inter"), None);
        assert!(lay(&Text::new("Hi")).is_none(), "Inter isn't a Hershey font");
        // No italic sans: the upright one stands in.
        assert_eq!(Text { italic: true, ..text("Hi") }.laid().outline(), text("Hi").laid().outline());
        assert_ne!(Text { bold: true, ..text("Hi") }.laid().outline(), text("Hi").laid().outline());
        // Curly quotes are drawn straight; what the font hasn't got is a question mark.
        let l = text("’é").laid();
        assert_eq!(l.letters.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["’", "é"]);
        assert_eq!(l.letters[0].outline.len(), text("'").laid().letters[0].outline.len());
        assert_eq!(l.letters[1].outline.len(), text("?").laid().letters[0].outline.len());
        assert!(super::super::families().iter().any(|f| f == "Hershey Script"));
    }

    #[test]
    fn single_line_text_saves_and_loads() {
        let t = Text { bold: true, ..Text { font: "Hershey Serif".into(), ..Text::new("Hi") } };
        let json = serde_json::to_string(&t).unwrap();
        assert_eq!(json, r#"{"text":"Hi","font":"Hershey Serif","size":20.0,"bold":true}"#);
        let back: Text = serde_json::from_str(&json).unwrap();
        assert_eq!(back.laid().outline(), t.laid().outline());
    }
}
