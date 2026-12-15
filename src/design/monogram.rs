//! Monograms: one to three initials in a font of your choosing. Three letters side by side,
//! the middle one (the surname's) bigger; the letters in a frame; or one big letter split
//! across its middle by a band with a name in it. Welded into one piece to cut, or kept as
//! separate letters.

use super::Shape;
use super::boolean::{self, Area};
use super::figure::{Figure, Form};
use super::geom::{self, Affine, Bounds, El, Poly};
use super::text::{self, Text};

/// How tall the letters either side of the middle one are, against it.
pub const SIDE_LETTERS: f64 = 0.7;
/// The most initials a monogram has.
pub const MOST_INITIALS: usize = 3;
/// How tall a split letter's band is, against the letter.
pub const BAND: f64 = 0.3;
/// How many scallops round a scalloped frame, and how deep they go.
const SCALLOPS: (u32, f64) = (18, 0.6);

/// The ways a monogram is laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Classic,
    Framed,
    Split,
}

impl Style {
    pub const ALL: [Style; 3] = [Style::Classic, Style::Framed, Style::Split];

    pub fn label(self) -> &'static str {
        match self {
            Style::Classic => "Letters",
            Style::Framed => "In a frame",
            Style::Split => "Split letter",
        }
    }
}

/// The frames round a monogram.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Frame {
    #[default]
    Circle,
    Square,
    Diamond,
    Scallop,
}

impl Frame {
    pub const ALL: [Frame; 4] = [Frame::Circle, Frame::Square, Frame::Diamond, Frame::Scallop];

    pub fn label(self) -> &'static str {
        match self {
            Frame::Circle => "Circle",
            Frame::Square => "Square",
            Frame::Diamond => "Diamond",
            Frame::Scallop => "Scalloped",
        }
    }
}

/// A monogram's settings. Lengths in millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct Monogram {
    /// The initials, first name, surname and middle name; a split letter takes the first.
    pub initials: String,
    pub font: String,
    pub style: Style,
    pub frame: Frame,
    /// How big it is: the frame's outside, or the capitals of the biggest letter.
    pub size: f64,
    /// The space between letters where they come closest; less than 0 overlaps them.
    pub spacing: f64,
    /// How thick the frame is, or a split letter's bars.
    pub thickness: f64,
    /// The space between the letters and the frame, or the word and the bars; less than 0
    /// runs them into it.
    pub gap: f64,
    /// The word across a split letter.
    pub word: String,
    /// Welded into one piece, or kept as letters (and a frame) of their own.
    pub welded: bool,
}

impl Default for Monogram {
    fn default() -> Self {
        Self {
            initials: "AMS".into(),
            font: text::FALLBACK.into(),
            style: Style::Classic,
            frame: Frame::Circle,
            size: 60.0,
            spacing: -1.5,
            thickness: 3.0,
            gap: -1.0,
            word: "Smith".into(),
            welded: true,
        }
    }
}

/// What an outline covers, filled by winding: fonts mark their holes by the way round they
/// go, and some draw a letter in strokes that overlap.
fn area_of(d: &[El]) -> Area {
    let loops: Area = polys(d).into_iter().filter(|p| p.closed).map(|p| p.pts.into_iter().map(|(x, y)| [x, y]).collect()).collect();
    boolean::union(&[loops])
}

fn polys(d: &[El]) -> Vec<Poly> {
    geom::flatten(d, geom::TOLERANCE_MM)
}

fn ink(d: &[El]) -> Option<Bounds> {
    Bounds::of_polys(&polys(d))
}

fn moved(d: &[El], dx: f64, dy: f64) -> Vec<El> {
    geom::transform(d, &Affine::translate(dx, dy))
}

/// Text in the font, laid out after a capital H, which says where its capitals stand:
/// the H's outline, then the text's letters.
fn after_h(s: &str, font: &str) -> Result<(Vec<El>, Vec<El>), String> {
    let t = Text { font: font.to_owned(), bold: text::styles(font).0, ..Text::new(&format!("H{s}")) };
    let laid = t.laid();
    if laid.single_line {
        return Err(format!("{font} is a single-line font, for drawing with a pen. Choose one with letters to cut round."));
    }
    let (h, rest) = laid.letters.split_first().ok_or_else(|| format!("{font} has no letters to lay out."))?;
    Ok((h.outline.clone(), rest.iter().flat_map(|l| l.outline.iter().copied()).collect()))
}

/// `s` with its capitals `cap` tall, the middle of the capitals at y = 0 and its ink centred
/// across.
fn capitals(s: &str, font: &str, cap: f64) -> Result<Vec<El>, String> {
    let (h, letters) = after_h(s, font)?;
    let (Some(hb), Some(lb)) = (ink(&h), ink(&letters)) else { return Err(format!("{font} has no {s} to cut.")) };
    if hb.h() <= 0.0 {
        return Err(format!("{font} has no letters to cut."));
    }
    let k = cap / hb.h();
    Ok(geom::transform(&letters, &Affine::translate(-lb.center().0, -hb.center().1).then(&Affine::scale(k, k))))
}

/// Where the outlines cross the line across at `y`.
fn crossings(polys: &[Poly], y: f64) -> impl Iterator<Item = f64> + '_ {
    polys.iter().flat_map(move |p| {
        let n = p.pts.len();
        (0..n).filter_map(move |i| {
            let (a, b) = (p.pts.get(i)?, p.pts.get((i + 1) % n)?);
            let crosses = (a.1 <= y && y < b.1) || (b.1 <= y && y < a.1);
            crosses.then(|| a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1))
        })
    })
}

/// How far right `b` has to go for its ink to come `space` from `a`'s where they come
/// closest, row by row (overlapping there when `space` is less than 0).
fn clearance(a: &[Poly], b: &[Poly], space: f64) -> f64 {
    let (Some(ab), Some(bb)) = (Bounds::of_polys(a), Bounds::of_polys(b)) else { return 0.0 };
    let (y0, y1) = (ab.y0.max(bb.y0), ab.y1.min(bb.y1));
    let rows = 400;
    let mut need = f64::NEG_INFINITY;
    for i in 0..=rows {
        let y = y0 + (y1 - y0) * f64::from(i) / f64::from(rows);
        let right = crossings(a, y).fold(f64::NEG_INFINITY, f64::max);
        let left = crossings(b, y).fold(f64::INFINITY, f64::min);
        if right.is_finite() && left.is_finite() {
            need = need.max(right - left);
        }
    }
    if !need.is_finite() {
        need = ab.x1 - bb.x0;
    }
    need + space
}

/// The initials asked for, in capitals.
fn initials(m: &Monogram) -> Result<Vec<char>, String> {
    let letters: Vec<char> = m.initials.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_uppercase).collect();
    match letters.len() {
        0 => Err("Type one to three initials.".into()),
        n if n > MOST_INITIALS => Err(format!("A monogram has up to {MOST_INITIALS} initials.")),
        _ => Ok(letters),
    }
}

/// The letters side by side, `space` apart where they come closest, the biggest with
/// capitals `cap` tall and the middle of three bigger than the others, all centred on the
/// origin. Each letter's outline, left to right.
fn side_by_side(letters: &[char], font: &str, cap: f64, space: f64) -> Result<Vec<Vec<El>>, String> {
    let three = letters.len() == 3;
    let mut placed: Vec<Vec<El>> = Vec::new();
    for (i, c) in letters.iter().enumerate() {
        let size = if three && i != 1 { cap * SIDE_LETTERS } else { cap };
        let mut d = capitals(&c.to_string(), font, size)?;
        if !placed.is_empty() {
            let before: Vec<El> = placed.iter().flatten().copied().collect();
            d = moved(&d, clearance(&polys(&before), &polys(&d), space), 0.0);
        }
        placed.push(d);
    }
    let all: Vec<El> = placed.iter().flatten().copied().collect();
    let b = ink(&all).ok_or("There's nothing to cut in those initials.")?;
    Ok(placed.iter().map(|d| moved(d, -b.center().0, -b.center().1)).collect())
}

/// A frame `size` across: its outline, what's inside it, and how far each point of the
/// letters reaches by the frame's measure (from the middle for a circle; across or down for
/// a square; both together for a diamond) against how far they may.
struct Framing {
    outer: Vec<El>,
    inner: Vec<El>,
    reach: fn((f64, f64)) -> f64,
    room: f64,
}

fn framing(m: &Monogram) -> Framing {
    let (d, t) = (m.size, m.thickness);
    let round: fn((f64, f64)) -> f64 = |(x, y)| x.hypot(y);
    match m.frame {
        Frame::Circle => Framing { outer: geom::ellipse(d, d), inner: geom::ellipse(d - 2.0 * t, d - 2.0 * t), reach: round, room: d / 2.0 - t },
        Frame::Square => Framing {
            outer: geom::rect(d, d, 0.0),
            inner: geom::rect(d - 2.0 * t, d - 2.0 * t, 0.0),
            reach: |(x, y)| x.abs().max(y.abs()),
            room: d / 2.0 - t,
        },
        Frame::Diamond => {
            // Measured square to its sides: a point's reach is how far its side is from the
            // middle where the point is on it.
            use std::f64::consts::SQRT_2;
            let a = d / 2.0 - t * SQRT_2;
            Framing {
                outer: geom::polygon(d, d, 4),
                inner: geom::polygon(2.0 * a, 2.0 * a, 4),
                reach: |(x, y)| (x.abs() + y.abs()) / SQRT_2,
                room: a / SQRT_2,
            }
        }
        Frame::Scallop => {
            let outer = Figure { form: Form::Scallop, w: d, h: d, amount: SCALLOPS.1, number: SCALLOPS.0 }.outline();
            // Inside the scallops where they dip in furthest.
            let dip = polys(&outer).iter().flat_map(|p| p.pts.iter().map(|&q| round(q))).fold(d / 2.0, f64::min);
            let r = dip - t;
            Framing { outer, inner: geom::ellipse(2.0 * r, 2.0 * r), reach: round, room: r }
        }
    }
}

/// The parts of a monogram, before they're welded: each with a name.
fn parts(m: &Monogram) -> Result<Vec<(String, Area)>, String> {
    if m.size.is_nan() || m.size < 15.0 {
        return Err("A monogram needs to be at least 15 mm.".into());
    }
    let letters = initials(m)?;
    let named = |c: &char, d: &[El]| (c.to_string(), area_of(d));
    match m.style {
        Style::Classic => {
            let placed = side_by_side(&letters, &m.font, m.size, m.spacing)?;
            Ok(letters.iter().zip(&placed).map(|(c, d)| named(c, d)).collect())
        }
        Style::Framed => {
            if !(m.thickness >= 0.5 && m.thickness * 4.0 < m.size) {
                return Err("The frame needs to be at least 0.5 mm thick, and less than a quarter of its size.".into());
            }
            let f = framing(m);
            let room = f.room - m.gap.max(-m.thickness);
            if room <= m.size * 0.1 {
                return Err("There's no room for the letters inside the frame. Make the gap smaller.".into());
            }
            // The letters as big as the room inside lets them be, their spacing kept as asked
            // whatever size that turns out.
            let mut scale = 1.0;
            let mut placed = Vec::new();
            for _ in 0..4 {
                let nominal = side_by_side(&letters, &m.font, 10.0, m.spacing / scale)?;
                let far = nominal.iter().flat_map(|d| polys(d)).flat_map(|p| p.pts).map(f.reach).fold(0.0, f64::max);
                if far <= 0.0 {
                    return Err("There's nothing to cut in those initials.".into());
                }
                scale = room / far;
                placed = nominal;
            }
            let k = Affine::scale(scale, scale);
            let ring = boolean::difference(&area_of(&f.outer), &area_of(&f.inner));
            let mut out = vec![("Frame".to_owned(), ring)];
            out.extend(letters.iter().zip(&placed).map(|(c, d)| named(c, &geom::transform(d, &k))));
            Ok(out)
        }
        Style::Split => split(m, letters.first().copied().unwrap_or('A')),
    }
}

/// One letter split across its middle by a band, the band edged by bars that hold the two
/// halves together, and the word between the bars.
fn split(m: &Monogram, letter: char) -> Result<Vec<(String, Area)>, String> {
    let word = m.word.split_whitespace().collect::<Vec<_>>().join(" ");
    if word.is_empty() {
        return Err("Type the word to go across the letter.".into());
    }
    let band = m.size * BAND;
    let t = m.thickness.clamp(0.5, band / 4.0);
    let d = capitals(&letter.to_string(), &m.font, m.size)?;
    let lb = ink(&d).ok_or("There's nothing to cut in that letter.")?;
    // The letter with the band taken out of it, all but where the bars go over it.
    let strip = area_of(&geom::rect(lb.w() + 2.0, band - t, 0.0));
    let halves = boolean::difference(&area_of(&d), &strip);
    let bar = |y: f64| area_of(&moved(&geom::rect(lb.w(), t, 0.0), lb.center().0, y));
    let (top, bottom) = (bar(-(band - t) / 2.0), bar((band - t) / 2.0));
    // The word between the bars: sitting on the bottom one, its tallest letters up to the
    // top one, and no wider than the bars, a little in from their ends.
    let (h, letters) = after_h(&word, &m.font)?;
    let (Some(hb), Some(wb)) = (ink(&h), ink(&letters)) else { return Err("There's nothing to cut in that word.".into()) };
    let base = hb.y1;
    let above = base - wb.y0;
    let gap = m.gap.max(-t);
    let high = band - 2.0 * t - 2.0 * gap;
    let wide = lb.w() - 2.0 * t.max(gap);
    if above <= 0.0 || high <= 0.0 || wide <= 0.0 {
        return Err("There's no room for the word in the band. Make the monogram bigger, or the bars thinner.".into());
    }
    let k = (high / above).min(wide / wb.w());
    let sit = band / 2.0 - t - gap;
    let word_d =
        geom::transform(&letters, &Affine::translate(-wb.center().0, -base).then(&Affine::scale(k, k)).then(&Affine::translate(lb.center().0, sit)));
    Ok(vec![(letter.to_string(), halves), ("Bars".to_owned(), boolean::union(&[top, bottom])), (word, area_of(&word_d))])
}

/// The monogram as set: one shape, welded, or the letters (and the frame, or the bars and
/// the word) as shapes of their own. Centred on the origin.
pub fn make(m: &Monogram) -> Result<Vec<Shape>, String> {
    let parts = parts(m)?;
    if m.welded {
        let all: Vec<Area> = parts.into_iter().map(|(_, a)| a).collect();
        let welded = boolean::union(&all);
        if welded.is_empty() {
            return Err("There's nothing to cut in those initials.".into());
        }
        return Ok(vec![Shape::from_path(&boolean::path(&welded), "Monogram")]);
    }
    Ok(parts.into_iter().filter(|(_, a)| !a.is_empty()).map(|(name, a)| Shape::from_path(&boolean::path(&a), &name)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::template::loose_pieces;

    fn named<'a>(shapes: &'a [Shape], name: &str) -> &'a Shape {
        shapes.iter().find(|s| s.name == name).unwrap()
    }

    fn points(s: &Shape) -> Vec<(f64, f64)> {
        s.polys().into_iter().flat_map(|p| p.pts).collect()
    }

    #[test]
    fn the_middle_of_three_letters_is_bigger_and_they_sit_as_far_apart_as_asked() {
        for spacing in [2.0, 0.0, -1.5] {
            let m = Monogram { initials: "hih".into(), spacing, welded: false, ..Monogram::default() };
            let shapes = make(&m).unwrap();
            let [a, b, c] = shapes.as_slice() else { panic!("{shapes:?}") };
            assert_eq!((a.name.as_str(), b.name.as_str(), c.name.as_str()), ("H", "I", "H"), "in capitals");
            let (ab, bb, cb) = (a.bounds().unwrap(), b.bounds().unwrap(), c.bounds().unwrap());
            // Capitals as tall as the size in the middle, and the others 70% of that, all
            // centred on the same line.
            assert!((bb.h() - m.size).abs() < 0.05, "{}", bb.h());
            for side in [ab, cb] {
                assert!((side.h() - m.size * SIDE_LETTERS).abs() < 0.05, "{}", side.h());
                assert!((side.center().1 - bb.center().1).abs() < 0.05);
            }
            // Straight-sided letters: the space between them is the space asked for.
            assert!((bb.x0 - ab.x1 - spacing).abs() < 0.05, "{spacing}: {}", bb.x0 - ab.x1);
            assert!((cb.x0 - bb.x1 - spacing).abs() < 0.05);
        }
        // Two letters, or one, the same size.
        let two = make(&Monogram { initials: "HH".into(), welded: false, ..Monogram::default() }).unwrap();
        assert!((two[0].bounds().unwrap().h() - two[1].bounds().unwrap().h()).abs() < 0.05);
        assert!(make(&Monogram { initials: "ABCD".into(), ..Monogram::default() }).is_err());
        assert!(make(&Monogram { initials: " ".into(), ..Monogram::default() }).is_err());
    }

    #[test]
    fn the_frame_surrounds_the_letters_with_the_gap() {
        for frame in Frame::ALL {
            for gap in [3.0, 1.0] {
                let m = Monogram { style: Style::Framed, frame, gap, welded: false, ..Monogram::default() };
                let shapes = make(&m).unwrap();
                let ring = named(&shapes, "Frame");
                let rb = ring.bounds().unwrap();
                assert!((rb.w() - m.size).abs() < 0.05 && (rb.h() - m.size).abs() < 0.05, "{frame:?}: {rb:?}");
                let edge = ring.polys();
                let letters: Vec<(f64, f64)> = shapes.iter().filter(|s| s.name != "Frame").flat_map(points).collect();
                assert_eq!(shapes.len(), 4);
                // Every point of the letters in the hole: inside the frame's outline, not on the
                // ring; and where they come nearest, the gap from it.
                let size = |p: &Poly| Bounds::of_points(&p.pts).map_or(0.0, |b| b.w() * b.h());
                let outer = edge.iter().max_by(|a, b| size(a).total_cmp(&size(b))).unwrap().clone();
                assert!(letters.iter().all(|&p| geom::inside(std::slice::from_ref(&outer), p) && !geom::inside(&edge, p)));
                let nearest = letters.iter().map(|&p| geom::distance_to(&edge, p)).fold(f64::INFINITY, f64::min);
                assert!((nearest - gap).abs() < 0.05, "{frame:?} {gap}: {nearest}");
            }
        }
    }

    #[test]
    fn a_split_letter_has_a_band_with_the_word_inside_it() {
        let m = Monogram { style: Style::Split, initials: "m".into(), welded: false, ..Monogram::default() };
        let shapes = make(&m).unwrap();
        let [letter, bars, word] = shapes.as_slice() else { panic!("{shapes:?}") };
        assert_eq!((letter.name.as_str(), bars.name.as_str(), word.name.as_str()), ("M", "Bars", "Smith"));
        let (lb, bb, wb) = (letter.bounds().unwrap(), bars.bounds().unwrap(), word.bounds().unwrap());
        let band = m.size * BAND;
        let mid = lb.center().1;
        // The letter's cut through across its middle, but for where the bars go over it.
        let open = (band - m.thickness) / 2.0;
        assert!(points(letter).iter().all(|p| (p.1 - mid).abs() >= open - 1e-6));
        assert!((lb.h() - m.size).abs() < 0.05, "the letter is as big as it was");
        // The bars edge the band, as wide as the letter; the word is between them, sitting on
        // the bottom one and reaching up into the top one, and no wider than they are.
        assert!((bb.h() - band).abs() < 1e-6 && (bb.w() - lb.w()).abs() < 1e-6);
        assert!(wb.x0 > bb.x0 && wb.x1 < bb.x1, "{wb:?} in {bb:?}");
        assert!(wb.y0 > bb.y0 && wb.y0 < bb.y0 + m.thickness, "reaching into the top bar");
        // With a gap, it keeps clear of them.
        let clear = make(&Monogram { gap: 1.0, ..m.clone() }).unwrap();
        let (cb, cw) = (clear[1].bounds().unwrap(), clear[2].bounds().unwrap());
        assert!(cw.y0 >= cb.y0 + m.thickness + 1.0 - 1e-6 && cw.y1 <= cb.y1 - m.thickness - 1.0 + 0.5);
        assert!(make(&Monogram { word: " ".into(), ..m }).is_err());
    }

    #[test]
    fn welded_it_is_one_piece() {
        let mut all = vec![Monogram::default(), Monogram { style: Style::Split, ..Monogram::default() }];
        all.extend(Frame::ALL.map(|frame| Monogram { style: Style::Framed, frame, ..Monogram::default() }));
        for m in all {
            let welded = make(&m).unwrap();
            let [one] = welded.as_slice() else { panic!("{:?}: {welded:?}", m.style) };
            assert_eq!(one.name, "Monogram");
            assert_eq!(loose_pieces(one), 0, "{:?} {:?}", m.style, m.frame);
            // Kept apart, it's its letters (and frame, or bars and word) as shapes of their own,
            // covering as much as the one piece where they don't overlap.
            let apart = make(&Monogram { welded: false, ..m.clone() }).unwrap();
            assert!(apart.len() >= 3);
            let joined = boolean::size(&boolean::area(one));
            let each: f64 = apart.iter().map(|s| boolean::size(&boolean::area(s))).sum();
            assert!(each >= joined - 0.01 && joined > 0.0);
        }
        // Letters set apart don't make one piece, and say so.
        let apart = make(&Monogram { spacing: 3.0, ..Monogram::default() }).unwrap();
        assert_eq!(loose_pieces(&apart[0]), 2);
    }
}
