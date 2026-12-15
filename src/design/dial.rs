//! A spin-down life counter: a dial printed on two discs, then cut out, joined through their
//! middles with a brad (a paper fastener). The back disc has the numbers round its edge,
//! evenly spaced; the front disc, smaller so the back one's edge shows to turn it by, has a
//! window that shows one number at a time, and a pointer to it. From 0 to 99 takes two back
//! discs, the tens and the units, side by side under a front plate with a window for each.
//!
//! Each number is turned so it reads the right way up when it's in the window, and the window
//! is at the side of the disc, so the numbers lie along the radius there, where there's most
//! room for them.

use std::f64::consts::PI;

use super::boolean::{self, Area};
use super::games::{self, Pages, Sheet};
use super::geom::{self, Bounds, El, Point, Poly};
use super::offset::{self, Corners};
use super::render::fold_colour;
use super::text::{self, Text, TextAlign};
use super::{Kind, Shape};

/// The smallest and biggest back disc, across, in millimetres.
pub const SIZE_RANGE: (f64, f64) = (60.0, 250.0);
/// The most numbers on one wheel.
pub const MOST_NUMBERS: u32 = 60;
/// The hole in the middle of each disc for the brad: an eighth of an inch, as hole punches
/// for brads make.
pub const BRAD_HOLE_MM: f64 = 3.2;
/// How tall a number has to be, at the least, to read.
const SMALLEST_NUMBER_MM: f64 = 2.5;
/// The front's edge round each window.
const BORDER_MM: f64 = 3.0;
/// The room round a number in its window.
const PAD_MM: f64 = 1.0;
/// The room between two wheels side by side, so they turn without rubbing.
const WHEEL_GAP_MM: f64 = 2.0;
/// The room between the pieces on the page.
const PIECE_GAP_MM: f64 = 4.0;

/// The numbers on the dial.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Range {
    #[default]
    To20,
    To40,
    /// Two wheels, tens and units.
    To99,
    /// From one number to another, on one wheel.
    Own,
}

impl Range {
    pub const ALL: [Range; 4] = [Range::To20, Range::To40, Range::To99, Range::Own];

    pub fn label(self) -> &'static str {
        match self {
            Range::To20 => "1–20",
            Range::To40 => "1–40",
            Range::To99 => "0–99",
            Range::Own => "Your own",
        }
    }
}

/// A life counter's numbers, size and colours.
#[derive(Clone, Debug, PartialEq)]
pub struct Dial {
    pub range: Range,
    /// The numbers of a range of your own, from and to.
    pub from: u32,
    pub to: u32,
    /// How big the back disc is across, in millimetres.
    pub size: f64,
    /// The back disc's colour, and the front's; the numbers and the pointer print in black or
    /// white, whichever shows.
    pub back: [u8; 3],
    pub front: [u8; 3],
    /// A picture of your own for the front, if there's one.
    pub picture: Option<Shape>,
}

impl Default for Dial {
    fn default() -> Self {
        Self { range: Range::To20, from: 0, to: 30, size: 100.0, back: [0xF5, 0xEF, 0xE0], front: [0x2C, 0x4A, 0x70], picture: None }
    }
}

impl Dial {
    /// The numbers on each wheel: one wheel, or the tens and the units.
    pub fn wheels(&self) -> Vec<Vec<String>> {
        let numbers = |from: u32, to: u32| (from..=to).map(|n| n.to_string()).collect::<Vec<_>>();
        match self.range {
            Range::To20 => vec![numbers(1, 20)],
            Range::To40 => vec![numbers(1, 40)],
            Range::To99 => vec![numbers(0, 9), numbers(0, 9)],
            Range::Own => vec![numbers(self.from.min(self.to), self.from.max(self.to))],
        }
    }

    /// How far out the back disc goes, and the front: a little less, so the back one's edge
    /// shows all round to turn it by.
    pub fn radii(&self) -> (f64, f64) {
        let back = self.size / 2.0;
        (back, back - (back * 0.12).clamp(6.0, 15.0))
    }
}

/// One wheel: its numbers placed about its middle, and the window in the front that shows
/// them.
#[derive(Clone, Debug)]
pub struct Wheel {
    pub numbers: Vec<Shape>,
    pub window: Vec<Point>,
    /// The way from the middle to the window, in degrees clockwise from straight across to
    /// the right; how far apart the numbers are, in degrees; and how far out their middles
    /// are.
    pub at: f64,
    pub pitch: f64,
    pub radius: f64,
}

fn polar(r: f64, degrees: f64) -> Point {
    let a = degrees.to_radians();
    (r * a.cos(), r * a.sin())
}

/// Turned clockwise about the origin.
fn turned(p: Point, degrees: f64) -> Point {
    let (s, c) = degrees.to_radians().sin_cos();
    (p.0 * c - p.1 * s, p.0 * s + p.1 * c)
}

/// A number in the face the dial uses, its middle at the origin.
fn number(label: &str, size: f64) -> Shape {
    let t = Text { size, bold: text::styles(text::FALLBACK).0, align: TextAlign::Centre, ..Text::new(label) };
    Shape::new(Kind::Text(t), (0.0, 0.0))
}

/// The points of an arc round the origin from `a0` to `a1` degrees, a step every degree or so.
fn arc(r: f64, a0: f64, a1: f64) -> Vec<Point> {
    let steps = ((a1 - a0).abs().ceil() as usize).max(2);
    (0..=steps).map(|i| polar(r, a0 + (a1 - a0) * i as f64 / steps as f64)).collect()
}

/// The wheel for `labels`, on a back disc `back` out with a front `front` out over it, the
/// window `at` degrees round (0 or 180, so the numbers lie along the radius there). The
/// numbers are as big as the window lets them be while it shows only one: each no taller
/// than half the room between them, and no longer than a third of the front's radius.
pub fn wheel(labels: &[String], back: f64, front: f64, at: f64, ink: [u8; 3]) -> Result<Wheel, String> {
    let n = labels.len();
    if n < 2 {
        return Err("A dial needs two numbers at the least.".into());
    }
    if n > MOST_NUMBERS as usize {
        return Err(format!("A dial takes up to {MOST_NUMBERS} numbers."));
    }
    let pitch = 360.0 / n as f64;
    // The widest and tallest number at a size of 1.
    let (w1, h1) = labels.iter().filter_map(|l| number(l, 10.0).bounds()).fold((0.0_f64, 0.0_f64), |(w, h), b| (w.max(b.w()), h.max(b.h())));
    let (w1, h1) = (w1 / 10.0, h1 / 10.0);
    if w1 <= 0.0 || h1 <= 0.0 {
        return Err("The numbers can't be drawn.".into());
    }
    let outer = front - BORDER_MM - PAD_MM;
    let half = (pitch / 2.0).to_radians().sin();
    // Tall as half the chord between two numbers' inner ends, at the most.
    let size = (0.32 * front / w1).min(1.1 * outer * half / (h1 + 1.1 * w1 * half)).min(0.4 * front / h1);
    if size * h1 < SMALLEST_NUMBER_MM {
        return Err(format!("With {n} numbers on it, a dial this size has them too small to read. Make it bigger, or use fewer numbers."));
    }
    let w = size * w1;
    let radius = outer - w / 2.0;
    if radius - w / 2.0 - PAD_MM < back * 0.25 {
        return Err("The numbers don't fit round the dial. Make it bigger.".into());
    }
    let (r0, r1) = (radius - w / 2.0 - PAD_MM, outer + PAD_MM);
    let mut window = arc(r1, at - pitch / 2.0, at + pitch / 2.0);
    window.extend(arc(r0, at + pitch / 2.0, at - pitch / 2.0));
    let numbers = labels
        .iter()
        .enumerate()
        .filter_map(|(k, label)| {
            let mut s = number(label, size);
            let b = s.bounds()?;
            // Its middle where it goes, turned to read the right way up in the window.
            let off = b.center();
            let turn = k as f64 * pitch;
            let at = polar(radius, at + turn);
            let off = turned(off, turn);
            s.x = at.0 - off.0;
            s.y = at.1 - off.1;
            s.rotation = turn.rem_euclid(360.0);
            s.colour = ink;
            Some(s)
        })
        .collect();
    Ok(Wheel { numbers, window, at, pitch, radius })
}

impl Wheel {
    /// How far in the window goes, from the middle.
    fn inner(&self) -> f64 {
        self.window.iter().map(|p| p.0.hypot(p.1)).fold(f64::INFINITY, f64::min)
    }

    /// Half the window's height, square to the way to it.
    fn half_height(&self) -> f64 {
        self.window.iter().map(|p| turned(*p, -self.at).1.abs()).fold(0.0, f64::max)
    }
}

fn loop_of(pts: &[Point]) -> Vec<El> {
    geom::from_polys(&[Poly::closed(pts.to_vec())])
}

fn moved(pts: &[Point], by: Point) -> Vec<Point> {
    pts.iter().map(|p| (p.0 + by.0, p.1 + by.1)).collect()
}

fn hole(at: Point) -> Vec<El> {
    geom::transform(&geom::ellipse(BRAD_HOLE_MM, BRAD_HOLE_MM), &geom::Affine::translate(at.0, at.1))
}

fn area_of(pts: &[Point]) -> Area {
    vec![pts.iter().map(|&(x, y)| [x, y]).collect()]
}

/// A thin frame round a window, printed.
fn frame(window: &[Point], ink: [u8; 3]) -> Shape {
    let a = area_of(window);
    let ring = boolean::difference(&offset::grown(&a, 1.2, Corners::Sharp), &a);
    Shape { colour: ink, ..Shape::from_path(&boolean::path(&ring), "Window frame") }
}

/// A printed piece cut round `outline` (placed where it is, about the origin), its background
/// in `colour` with `on` printed over it.
fn printed(outline: &[El], name: &str, colour: [u8; 3], on: Vec<Shape>) -> Shape {
    let piece = Shape { colour, ..Shape::from_path(outline, name) };
    let (cx, cy) = (piece.x, piece.y);
    let here = |s: Shape| Shape { x: s.x - cx, y: s.y - cy, ..s };
    let mut parts = vec![here(Shape { name: "Background".into(), ..piece.clone() })];
    parts.extend(on.into_iter().map(here));
    Shape { parts, print: true, ..piece }
}

/// The picture, as big as fits in `room`, keeping its shape, in the middle of it.
fn fitted(picture: &Shape, room: Bounds) -> Option<Shape> {
    if !matches!(picture.kind, Kind::Image(_)) || room.w() < 5.0 || room.h() < 5.0 {
        return None;
    }
    let mut p = picture.clone();
    p.rotation = 0.0;
    let (w, h) = p.size();
    let k = (room.w() / w.max(1e-9)).min(room.h() / h.max(1e-9));
    p.set_size(w * k, h * k);
    (p.x, p.y) = room.center();
    Some(Shape { id: 0, group: None, hidden: false, locked: false, ..p })
}

/// The back disc: the wheel's numbers round its edge, and grip lines on the edge that shows.
fn back_disc(w: &Wheel, d: &Dial, name: &str) -> Shape {
    let (back, front) = d.radii();
    let mut outline = geom::ellipse(2.0 * back, 2.0 * back);
    outline.extend(hole((0.0, 0.0)));
    let lines = ((2.0 * PI * back / 3.0).round() as usize).max(12);
    let grip: Vec<El> = (0..lines)
        .flat_map(|i| {
            let a = 360.0 * i as f64 / lines as f64;
            let half = (0.4 / back).to_degrees();
            loop_of(&[polar(front + 1.0, a - half), polar(back - 1.2, a - half), polar(back - 1.2, a + half), polar(front + 1.0, a + half)])
        })
        .collect();
    let mut on = vec![Shape { colour: fold_colour(d.back), ..Shape::from_path(&grip, "Grip") }];
    on.extend(w.numbers.iter().cloned());
    printed(&outline, name, d.back, on)
}

/// The pointer: a triangle just inside the window, pointing out at it.
fn pointer(w: &Wheel, at: Point, length: f64, ink: [u8; 3]) -> Shape {
    let tip = w.inner() - 1.6;
    let pts: Vec<Point> = [
        polar(tip, w.at),
        polar(tip - length, w.at - (length * 0.55 / tip).to_degrees()),
        polar(tip - length, w.at + (length * 0.55 / tip).to_degrees()),
    ]
    .iter()
    .map(|p| (p.0 + at.0, p.1 + at.1))
    .collect();
    Shape { colour: ink, ..Shape::from_path(&loop_of(&pts), "Pointer") }
}

/// The front disc over one wheel: its window and the brad's hole cut through it, the window
/// framed and pointed to, and the picture, if there's one, in the middle.
fn front_disc(w: &Wheel, d: &Dial) -> Shape {
    let (_, front) = d.radii();
    let ink = games::lettering(d.front);
    let mut outline = geom::ellipse(2.0 * front, 2.0 * front);
    outline.extend(loop_of(&w.window));
    outline.extend(hole((0.0, 0.0)));
    let length = (front * 0.12).clamp(4.0, 10.0);
    let mut on = vec![frame(&w.window, ink), pointer(w, (0.0, 0.0), length, ink)];
    // In the circle inside the pointer, its corners on the circle.
    let r = w.inner() - length - 3.5;
    if let Some(p) = &d.picture {
        let (pw, ph) = p.size();
        let k = 2.0 * r / pw.hypot(ph).max(1e-9);
        if let Some(p) = fitted(p, Bounds::new(-pw * k / 2.0, -ph * k / 2.0, pw * k / 2.0, ph * k / 2.0)) {
            on.insert(0, p);
        }
    }
    printed(&outline, "Front disc", d.front, on)
}

/// The front over two wheels side by side, their middles `apart`: a window over each, at the
/// sides that face each other, on a band joining them, and a brad's hole for each.
fn front_plate(tens: &Wheel, units: &Wheel, apart: f64, d: &Dial) -> Shape {
    let (_, front) = d.radii();
    let ink = games::lettering(d.front);
    let (left, right) = ((-apart / 2.0, 0.0), (apart / 2.0, 0.0));
    let mut edge = moved(&arc(front, 90.0, 270.0), left);
    edge.extend(moved(&arc(front, -90.0, 90.0), right));
    let (wl, wr) = (moved(&tens.window, left), moved(&units.window, right));
    let mut outline = loop_of(&edge);
    outline.extend(loop_of(&wl));
    outline.extend(loop_of(&wr));
    outline.extend(hole(left));
    outline.extend(hole(right));
    let band_half = tens.half_height().max(units.half_height()) + 2.5;
    let band_x = left.0 + tens.inner() - 2.5;
    let band = loop_of(&[(band_x, -band_half), (-band_x, -band_half), (-band_x, band_half), (band_x, band_half)]);
    let mut on = vec![Shape { colour: fold_colour(d.front), ..Shape::from_path(&band, "Band") }, frame(&wl, ink), frame(&wr, ink)];
    let room = Bounds::new(left.0 * 0.8, -front + 4.0, right.0 * 0.8, -band_half - 4.0);
    if let Some(p) = d.picture.as_ref().and_then(|p| fitted(p, room)) {
        on.insert(0, p);
    }
    printed(&outline, "Front", d.front, on)
}

/// The dial's pieces, each about its own middle: the back disc (or the tens' and the units')
/// and the front.
pub fn pieces(d: &Dial) -> Result<Vec<Shape>, String> {
    let (lo, hi) = SIZE_RANGE;
    if !(lo..=hi).contains(&d.size) {
        return Err(format!("Make the dial between {lo} and {hi} mm across."));
    }
    let (back, front) = d.radii();
    let ink = games::lettering(d.back);
    let wheels = d.wheels();
    match wheels.as_slice() {
        [one] => {
            let w = wheel(one, back, front, 0.0, ink)?;
            Ok(vec![back_disc(&w, d, "Back disc"), front_disc(&w, d)])
        }
        [tens, units] => {
            let (t, u) = (wheel(tens, back, front, 0.0, ink)?, wheel(units, back, front, 180.0, ink)?);
            Ok(vec![back_disc(&t, d, "Tens"), back_disc(&u, d, "Units"), front_plate(&t, &u, 2.0 * back + WHEEL_GAP_MM, d)])
        }
        _ => Err("A dial has one wheel or two.".into()),
    }
}

/// The dial's pieces laid out on the sheet, page after page if they must be, each printed and
/// then cut out.
pub fn on_sheet(d: &Dial, sheet: &Sheet) -> Result<Pages, String> {
    let pieces = pieces(d)?;
    let sizes: Vec<(f64, f64)> = pieces.iter().map(|p| p.bounds().map_or((0.0, 0.0), |b| (b.w(), b.h()))).collect();
    // The tallest first, or the widest (a front plate over two wheels, above them),
    // whichever takes fewer pages.
    let size = |i: usize| sizes.get(i).copied().unwrap_or_default();
    let mut widest: Vec<usize> = (0..sizes.len()).collect();
    widest.sort_by(|&i, &j| size(j).0.total_cmp(&size(i).0).then(i.cmp(&j)));
    let pages_of = |spots: &[(usize, Point)]| spots.iter().map(|s| s.0).max().unwrap_or(0);
    let spots = match (super::papercraft::pack(&sizes, sheet, PIECE_GAP_MM), super::papercraft::pack_in(&sizes, widest, sheet, PIECE_GAP_MM)) {
        (Ok(a), Ok(b)) if pages_of(&b) < pages_of(&a) => Ok(b),
        (Err(_), Ok(b)) => Ok(b),
        (a, _) => a,
    }
    .map_err(|i| {
        let (w, h) = sizes.get(i).copied().unwrap_or_default();
        let inside = if sheet.page.is_some() { " inside the registration marks" } else { "" };
        format!("The dial's pieces come out up to {w:.0} × {h:.0} mm, too big for {}{inside}. Make it smaller.", sheet.label)
    })?;
    let count = spots.iter().map(|s| s.0 + 1).max().unwrap_or(0);
    let mut pages: Vec<Vec<Shape>> = vec![Vec::new(); count];
    for (piece, (page, at)) in pieces.iter().zip(&spots) {
        let Some(b) = piece.bounds() else { continue };
        if let Some(list) = pages.get_mut(*page) {
            list.push(Shape { x: piece.x + at.0 - b.x0, y: piece.y + at.1 - b.y0, ..piece.clone() });
        }
    }
    let per_page = (0..count).map(|k| spots.iter().filter(|s| s.0 == k).count()).max().unwrap_or(0);
    let wheels = d.wheels();
    let note = match wheels.as_slice() {
        [one] => format!(
            "{} numbers, {}° apart. Push a brad through the middle of the front, then the back, and open its legs behind.",
            one.len(),
            geom::short(360.0 / one.len() as f64)
        ),
        _ => "A wheel for the tens and one for the units, 0 to 9 each, and the front with a window for each. Push a brad through each of the front's holes, then the middle of its wheel, and open its legs behind.".into(),
    };
    Ok(Pages { pages, per_page, total: pieces.len(), note: Some(note) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::boolean::size;
    use crate::design::{Design, Material, print};
    use crate::layout::LayoutSettings;

    fn near(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() < tol
    }

    /// The number turned back to where it was made, upright in the window: its box.
    fn upright(s: &Shape, k: usize, pitch: f64) -> Bounds {
        let polys: Vec<Poly> =
            s.polys().into_iter().map(|p| Poly { pts: p.pts.iter().map(|q| turned(*q, -(k as f64) * pitch)).collect(), ..p }).collect();
        Bounds::of_polys(&polys).unwrap()
    }

    fn dials() -> Vec<Dial> {
        vec![
            Dial::default(),
            Dial { range: Range::To40, size: 140.0, ..Dial::default() },
            Dial { range: Range::To99, ..Dial::default() },
            Dial { range: Range::Own, from: 5, to: 50, size: 160.0, ..Dial::default() },
            Dial { range: Range::Own, from: 0, to: 2, size: 60.0, ..Dial::default() },
        ]
    }

    fn wheels_of(d: &Dial) -> Vec<Wheel> {
        let (back, front) = d.radii();
        d.wheels().iter().enumerate().map(|(i, labels)| wheel(labels, back, front, 180.0 * i as f64, [0; 3]).unwrap()).collect()
    }

    #[test]
    fn the_numbers_are_evenly_spaced_round_the_wheel() {
        for d in dials() {
            for w in wheels_of(&d) {
                let n = w.numbers.len();
                assert!(near(w.pitch * n as f64, 360.0, 1e-9));
                let window = polar(w.radius, w.at);
                for (k, s) in w.numbers.iter().enumerate() {
                    // Turned back by its place round the wheel, every number is in the
                    // window, the right way up.
                    let b = upright(s, k, w.pitch);
                    let c = b.center();
                    assert!(near(c.0, window.0, 1e-6) && near(c.1, window.1, 1e-6), "{:?} number {k}: {c:?} not {window:?}", d.range);
                    let flat = number(if let Kind::Text(t) = &s.kind { &t.text } else { "" }, if let Kind::Text(t) = &s.kind { t.size } else { 0.0 })
                        .bounds()
                        .unwrap();
                    assert!(near(b.w(), flat.w(), 1e-6) && near(b.h(), flat.h(), 1e-6), "upright");
                    // And where it is, it's that many steps round.
                    assert!(near(s.rotation, (k as f64 * w.pitch).rem_euclid(360.0), 1e-9));
                }
            }
        }
    }

    #[test]
    fn the_window_shows_exactly_one_number() {
        for d in dials() {
            for w in wheels_of(&d) {
                let window = area_of(&w.window);
                let n = w.numbers.len();
                // The wheel turned to each number in turn.
                for at in 0..n {
                    let turn = -(at as f64) * w.pitch;
                    let mut shown = Vec::new();
                    for (k, s) in w.numbers.iter().enumerate() {
                        let glyph: Area = boolean::area(s)
                            .into_iter()
                            .map(|c| {
                                c.into_iter()
                                    .map(|p| {
                                        let q = turned((p[0], p[1]), turn);
                                        [q.0, q.1]
                                    })
                                    .collect()
                            })
                            .collect();
                        let seen = size(&boolean::intersection(&glyph, &window));
                        if seen > 1e-6 {
                            shown.push(k);
                            assert!(near(seen, size(&glyph), 1e-3), "{:?}: number {k} is all in the window, not cut off", d.range);
                        }
                    }
                    assert_eq!(shown, vec![at], "{:?}, turned to {at}", d.range);
                }
            }
        }
    }

    #[test]
    fn the_discs_print_and_cut_with_a_hole_for_the_brad() {
        let layout = LayoutSettings::default();
        let letter = Design { material: Material { w: 215.9, h: 279.4 }, ..Design::default() };
        let sheet = Sheet::for_design(&letter, &layout).unwrap();
        for d in [Dial::default(), Dial { range: Range::To99, size: 90.0, ..Dial::default() }] {
            let pages = on_sheet(&d, &sheet).unwrap();
            assert_eq!(pages.count(), 1, "on one page");
            let mut design = letter.clone();
            design.add_printed(pages.pages.clone(), &sheet);
            assert!(print::check(&design, &layout).is_ok());
            let pieces = pieces(&d).unwrap();
            let (back, front) = d.radii();
            for p in &pieces {
                assert!(p.print);
                let loops = boolean::area(p).len();
                let holes = if p.name.starts_with("Front") { 2 * d.wheels().len() } else { 1 };
                assert_eq!(loops, 1 + holes, "{}: its edge, a window and a hole for each wheel", p.name);
            }
            let disc = &pieces[0];
            let b = disc.bounds().unwrap();
            assert!(near(b.w(), 2.0 * back, 1e-6));
            let edge = pieces.last().unwrap().bounds().unwrap();
            assert!(near(edge.h(), 2.0 * front, 1e-3), "the front is smaller, so the back shows");
            assert!(front < back - 5.9);
        }
        assert_eq!(
            on_sheet(&Dial::default(), &sheet).unwrap().note.unwrap(),
            "20 numbers, 18° apart. Push a brad through the middle of the front, then the back, and open its legs behind."
        );
    }

    #[test]
    fn a_picture_of_your_own_goes_on_the_front() {
        let img = image::RgbaImage::from_pixel(10, 20, image::Rgba([200, 30, 30, 255]));
        let px = crate::design::picture::Picture::from_bytes(crate::design::picture::tests::png(&img, None)).unwrap();
        let pic = Shape::new(Kind::Image(px), (300.0, 300.0));
        let d = Dial { picture: Some(pic), ..Dial::default() };
        let pieces = pieces(&d).unwrap();
        let front = pieces.last().unwrap();
        let image = front.parts.iter().find(|s| matches!(s.kind, Kind::Image(_))).unwrap();
        let w = wheels_of(&d).remove(0);
        let b = image.bounds().unwrap();
        let corner = b.x1.hypot(b.y1).max(b.x0.hypot(b.y0));
        assert!(corner < w.inner() - 4.0, "inside the numbers' window");
        assert!(near(b.h() / b.w(), 2.0, 1e-3), "keeping its shape");
    }

    #[test]
    fn too_many_numbers_for_the_size_says_so() {
        let d = Dial { range: Range::Own, from: 0, to: 59, size: 60.0, ..Dial::default() };
        assert!(pieces(&d).unwrap_err().contains("too small"));
        let d = Dial { range: Range::Own, from: 0, to: 99, ..Dial::default() };
        assert!(pieces(&d).unwrap_err().contains("up to 60"));
        assert!(pieces(&Dial { size: 20.0, ..Dial::default() }).unwrap_err().contains("between"));
    }
}
