//! Warp: bending a shape's outline into an arch, a bulge, a wave and the like, by an amount
//! that can be changed or taken off again. It bends the whole outline as one, so text warps
//! as a word rather than letter by letter. Long straight sides are cut into short steps first,
//! so they bend smoothly rather than staying straight between their corners.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use super::Shape;
use super::contour;
use super::geom::{self, Bounds, El, Point, TOLERANCE_MM};

/// The ways a shape can be bent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// Bowed up in the middle, or down with a bend of less than nothing.
    #[default]
    Arch,
    /// Taller in the middle, top and bottom bowing out.
    Bulge,
    /// Narrower across the middle, its sides drawn in.
    Pinch,
    /// Up and down in one wave from side to side.
    Wave,
    /// Rippling like a flag, held still on the left.
    Flag,
    /// Low on the left, rising to the right.
    Rise,
}

impl Style {
    pub const ALL: [Style; 6] = [Style::Arch, Style::Bulge, Style::Pinch, Style::Wave, Style::Flag, Style::Rise];

    pub fn label(self) -> &'static str {
        match self {
            Style::Arch => "Arch",
            Style::Bulge => "Bulge",
            Style::Pinch => "Pinch",
            Style::Wave => "Wave",
            Style::Flag => "Flag",
            Style::Rise => "Rise",
        }
    }

    /// What a bend of more than nothing does, and what less does.
    pub fn tip(self) -> &'static str {
        match self {
            Style::Arch => "Arches up in the middle; less than nothing arches down",
            Style::Bulge => "Swells out top and bottom in the middle; less than nothing squeezes it in",
            Style::Pinch => "Draws the sides in across the middle; less than nothing swells them out",
            Style::Wave => "One wave from side to side; less than nothing waves the other way",
            Style::Flag => "Ripples more and more from the left, like a flag on a pole",
            Style::Rise => "Rises from left to right; less than nothing falls",
        }
    }
}

/// How a shape is bent.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Warp {
    pub style: Style,
    /// How far, as a percentage from -100 to 100.
    pub amount: f64,
}

impl Default for Warp {
    fn default() -> Self {
        Self { style: Style::Arch, amount: 50.0 }
    }
}

/// The furthest a warp bends, either way, in percent.
pub const MAX_AMOUNT: f64 = 100.0;

impl Warp {
    /// Whether it bends the shape at all.
    pub fn bends(&self) -> bool {
        self.amount != 0.0 && self.amount.is_finite()
    }

    /// Where a point of an outline inside `b` goes.
    fn apply(&self, b: &Bounds, (x, y): Point) -> Point {
        let a = (self.amount / MAX_AMOUNT).clamp(-1.0, 1.0);
        let (cx, cy) = b.center();
        let (w, h) = (b.w(), b.h());
        // Across and down from the middle, -1 to 1 from one side to the other.
        let u = if w > 1e-9 { ((x - cx) / (w / 2.0)).clamp(-1.0, 1.0) } else { 0.0 };
        let v = if h > 1e-9 { ((y - cy) / (h / 2.0)).clamp(-1.0, 1.0) } else { 1.0 };
        // Waves are as deep as the shape is tall, but no shallower than a quarter of its
        // width, so a line or a long word waves too.
        let depth = h.max(w / 4.0) / 2.0;
        match self.style {
            Style::Arch => (x, y - a * w / 4.0 * (1.0 - u * u)),
            Style::Bulge => (x, cy + (y - cy) * (1.0 + 0.75 * a * (1.0 - u * u))),
            Style::Pinch => (cx + (x - cx) * (1.0 - 0.75 * a * (1.0 - v * v)), y),
            Style::Wave => (x, y - a * depth * (PI * u).sin()),
            Style::Flag => (x, y - a * depth * (u + 1.0) / 2.0 * (1.5 * PI * (u + 1.0)).sin()),
            Style::Rise => (x, y - a * w / 8.0 * (PI * u / 2.0).sin()),
        }
    }
}

/// The points along a flattened outline, no further apart than `step`.
fn subdivided(pts: &[Point], closed: bool, step: f64) -> Vec<Point> {
    let mut out = Vec::with_capacity(pts.len());
    let next = pts.iter().skip(1).chain(if closed { pts.first() } else { None });
    for (&a, &b) in pts.iter().zip(next) {
        out.push(a);
        let n = (geom::dist(a, b) / step).ceil().min(10_000.0) as usize;
        for i in 1..n {
            let t = i as f64 / n as f64;
            out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
    }
    if !closed && let Some(&last) = pts.last() {
        out.push(last);
    }
    out
}

/// The outline bent by `warp` and centred on the origin again, drawn in straight steps. It's
/// drawn in the same pieces as before, in the same order, so the pieces Contour leaves out
/// stay the same.
pub fn warped(outline: Vec<El>, warp: Option<&Warp>) -> Vec<El> {
    let Some(warp) = warp.filter(|w| w.bends()) else { return outline };
    // Finer than usual, so it's still smooth when the shape is made a few times bigger.
    let tol = TOLERANCE_MM / 4.0;
    let Some(b) = Bounds::of_polys(&geom::flatten(&outline, tol)) else { return outline };
    let step = (b.w().max(b.h()) / 100.0).clamp(0.05, 2.0);
    let mut out = Vec::new();
    for piece in contour::pieces(&outline) {
        let polys = geom::flatten(piece, tol);
        if polys.is_empty() {
            // Nothing to draw, but it's still a piece, so the count stays the same.
            if let Some(El::Move(p)) = piece.first() {
                out.push(El::Move(warp.apply(&b, *p)));
            }
            continue;
        }
        for (k, poly) in polys.iter().enumerate() {
            let pts: Vec<Point> = subdivided(&poly.pts, poly.closed, step).into_iter().map(|p| warp.apply(&b, p)).collect();
            for (i, p) in pts.into_iter().enumerate() {
                match (i, k) {
                    (0, 0) => out.push(El::Move(p)),
                    // A loop drawn after another closes, with no move between, starts where
                    // the first did: carry on from there rather than starting a new piece.
                    (0, _) => {}
                    _ => out.push(El::Line(p)),
                }
            }
            if poly.closed {
                out.push(El::Close);
            }
        }
    }
    let (centred, _) = geom::centred(&out);
    centred
}

impl Shape {
    /// The width and height before it's stretched, as it's drawn, warp and all.
    pub fn natural_size(&self) -> (f64, f64) {
        if !self.warp.is_some_and(|w| w.bends()) {
            return self.kind.natural_size();
        }
        Bounds::of_polys(&geom::flatten(&self.full_outline(), TOLERANCE_MM)).map_or((0.0, 0.0), |b| (b.w(), b.h()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::boolean;
    use crate::design::text::Text;
    use crate::design::{Design, Kind};

    fn square(d: &mut Design, size: f64) -> u64 {
        d.add(Shape::new(Kind::Rect { w: size, h: size, corner: 0.0 }, (100.0, 100.0)))
    }

    fn warp(d: &mut Design, id: u64, style: Style, amount: f64) {
        d.get_mut(id).unwrap().warp = Some(Warp { style, amount });
    }

    fn area(d: &Design, id: u64) -> f64 {
        boolean::size(&boolean::area(d.get(id).unwrap()))
    }

    /// The highest point on the outline (the least y) from `x0` to `x1` across, on the mat.
    fn top_in(s: &Shape, x0: f64, x1: f64) -> f64 {
        let pts: Vec<f64> = s.polys().iter().flat_map(|p| p.pts.clone()).filter(|p| p.0 >= x0 && p.0 <= x1).map(|p| p.1).collect();
        assert!(!pts.is_empty(), "no points from {x0} to {x1}");
        pts.into_iter().fold(f64::INFINITY, f64::min)
    }

    fn top_at(s: &Shape, x: f64) -> f64 {
        top_in(s, x - 0.3, x + 0.3)
    }

    #[test]
    fn nothing_bends_with_no_warp_or_none_of_it() {
        let mut d = Design::default();
        let id = square(&mut d, 40.0);
        let plain = d.get(id).unwrap().world();
        warp(&mut d, id, Style::Wave, 0.0);
        assert_eq!(d.get(id).unwrap().world(), plain);
        assert_eq!(d.get(id).unwrap().natural_size(), (40.0, 40.0));
    }

    #[test]
    fn an_arch_bends_up_and_down_and_straight_sides_bend_with_it() {
        let mut d = Design::default();
        let id = square(&mut d, 40.0);
        warp(&mut d, id, Style::Arch, 100.0);
        let s = d.get(id).unwrap().clone();
        // The top's middle is a quarter of the width above its corners.
        let (middle, corner) = (top_at(&s, 100.0), top_at(&s, 80.0));
        assert!((corner - middle - 10.0).abs() < 1e-6, "{middle} {corner}");
        assert!(s.polys()[0].pts.len() > 40, "the sides are cut into steps to bend");
        // The box is round the bent shape, and the shape is in the middle of it.
        let (w, h) = s.size();
        assert!((w - 40.0).abs() < 1e-6 && (h - 50.0).abs() < 1e-6, "{w} × {h}");
        let b = s.bounds().unwrap();
        assert!((b.center().0 - 100.0).abs() < 1e-6 && (b.center().1 - 100.0).abs() < 1e-6);
        // It bends but keeps its area: each upright strip only moves up.
        assert!((area(&d, id) - 1600.0).abs() < 1.0, "{}", area(&d, id));
        warp(&mut d, id, Style::Arch, -100.0);
        let s = d.get(id).unwrap();
        assert!((top_at(s, 100.0) - top_at(s, 80.0) - 10.0).abs() < 1e-6, "down");
    }

    #[test]
    fn each_style_bends_its_own_way() {
        let mut d = Design::default();
        let id = square(&mut d, 40.0);
        let mut sizes = Vec::new();
        for style in Style::ALL {
            warp(&mut d, id, style, 60.0);
            let s = d.get(id).unwrap();
            assert!(s.is_closed() && s.polys().len() == 1, "{style:?}");
            let a = area(&d, id);
            assert!(a > 100.0, "{style:?}: {a}");
            sizes.push((style, s.size(), a));
        }
        let size = |st: Style| sizes.iter().find(|(s, ..)| *s == st).unwrap().1;
        let area_of = |st: Style| sizes.iter().find(|(s, ..)| *s == st).unwrap().2;
        assert!(size(Style::Bulge).1 > 50.0 && area_of(Style::Bulge) > 1700.0, "taller in the middle");
        let (pw, ph) = size(Style::Pinch);
        assert!((pw - 40.0).abs() < 1e-6 && (ph - 40.0).abs() < 1e-6, "the corners stay put");
        assert!(area_of(Style::Pinch) < 1500.0, "drawn in: {}", area_of(Style::Pinch));
        for st in [Style::Wave, Style::Flag, Style::Rise] {
            assert!((area_of(st) - 1600.0).abs() < 1.0, "{st:?} only moves strips up and down");
            assert!(size(st).1 > 44.0, "{st:?} {:?}", size(st));
        }
        // A flag is held still at the pole.
        warp(&mut d, id, Style::Flag, 100.0);
        let s = d.get(id).unwrap();
        let b = s.bounds().unwrap();
        let left: Vec<f64> = s.polys()[0].pts.iter().filter(|p| (p.0 - b.x0).abs() < 1e-6).map(|p| p.1).collect();
        let (lo, hi) = left.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), y| (lo.min(*y), hi.max(*y)));
        assert!((hi - lo - 40.0).abs() < 1e-6, "the left side stays straight and 40 tall");
    }

    #[test]
    fn pieces_stay_the_same_however_the_outline_draws_them() {
        // A loop drawn straight after another closes, with no move between; a move that draws
        // nothing; and a loop of its own.
        let d = vec![
            El::Move((0.0, 0.0)),
            El::Line((10.0, 0.0)),
            El::Line((10.0, 10.0)),
            El::Close,
            El::Line((-10.0, 0.0)),
            El::Line((-10.0, -10.0)),
            El::Close,
            El::Move((5.0, 5.0)),
            El::Move((20.0, 20.0)),
            El::Line((30.0, 20.0)),
            El::Line((30.0, 30.0)),
            El::Close,
        ];
        let w = warped(d.clone(), Some(&Warp { style: Style::Wave, amount: 40.0 }));
        assert_eq!(contour::count(&w), contour::count(&d));
        assert_eq!(geom::flatten(&w, TOLERANCE_MM).len(), geom::flatten(&d, TOLERANCE_MM).len());
        assert!(warped(Vec::new(), Some(&Warp::default())).is_empty());
    }

    #[test]
    fn lines_bend_too() {
        let mut d = Design::default();
        let id = d.add(Shape::new(Kind::Line { length: 100.0 }, (100.0, 100.0)));
        warp(&mut d, id, Style::Wave, 100.0);
        let s = d.get(id).unwrap();
        assert!(!s.is_closed());
        let (w, h) = s.size();
        assert!((w - 100.0).abs() < 1e-6 && (h - 25.0).abs() < 0.1, "{w} × {h}");
    }

    #[test]
    fn a_warped_shape_sizes_and_flips_as_drawn() {
        let mut d = Design::default();
        let id = square(&mut d, 40.0);
        warp(&mut d, id, Style::Bulge, 100.0);
        let s = d.get_mut(id).unwrap();
        let (w, h) = s.size();
        s.set_size(w * 2.0, h);
        let (w2, h2) = s.size();
        assert!((w2 - 2.0 * w).abs() < 1e-6 && (h2 - h).abs() < 1e-6, "{w} × {h} to {w2} × {h2}");
        assert!(matches!(s.kind, Kind::Rect { w, h, .. } if w == 40.0 && h == 40.0), "the warp is of the square, stretched");
        let b = s.bounds().unwrap();
        assert!((b.w() - w2).abs() < 0.05 && (b.h() - h2).abs() < 0.05, "{b:?}");
        let before = d.get(id).unwrap().bounds().unwrap();
        d.flip(&[id], false);
        let after = d.get(id).unwrap().bounds().unwrap();
        assert!((before.w() - after.w()).abs() < 1e-6 && (before.h() - after.h()).abs() < 1e-6);
    }

    #[test]
    fn text_warps_as_a_word_and_keeps_its_holes() {
        let mut d = Design::default();
        let id = d.add(Shape::new(Kind::Text(Text { size: 30.0, ..Text::new("HOHO") }), (150.0, 100.0)));
        let pieces = d.get(id).unwrap().piece_count();
        let flat = area(&d, id);
        warp(&mut d, id, Style::Arch, 80.0);
        let s = d.get(id).unwrap().clone();
        assert_eq!(s.piece_count(), pieces, "drawn in the same pieces, so Contour still works");
        assert!(matches!(s.kind, Kind::Text(_)), "still text, to type in");
        assert!((area(&d, id) - flat).abs() < flat * 0.01, "{} {flat}", area(&d, id));
        // The middle of the word is higher than its ends.
        let b = s.bounds().unwrap();
        let (left, mid) = (top_in(&s, b.x0, b.x0 + 0.1 * b.w()), top_in(&s, b.center().0 - 0.1 * b.w(), b.center().0 + 0.1 * b.w()));
        assert!(mid < left - 5.0, "{mid} {left}");
        // Text is hit anywhere in its box, which is round the arch.
        let s = d.get(id).unwrap();
        assert!(s.hit((b.center().0, b.y0 + 1.0), 0.0));
        // Into one shape, it looks the same and stays warped; into letters, each letter keeps
        // its place in the arch, bent for good.
        let mut one = d.clone();
        one.text_to_shapes(&[id]);
        assert!(one.get(id).unwrap().warp.is_some());
        let same = |a: &Shape, b: &Shape| {
            let (x, y) = (a.bounds().unwrap(), b.bounds().unwrap());
            (x.x0 - y.x0).abs() < 0.05 && (x.y0 - y.y0).abs() < 0.05 && (x.x1 - y.x1).abs() < 0.05 && (x.y1 - y.y1).abs() < 0.05
        };
        assert!(same(one.get(id).unwrap(), d.get(id).unwrap()));
        let letters = d.text_to_letters(&[id]);
        assert_eq!(letters.len(), 4);
        assert!(letters.iter().all(|l| d.get(*l).unwrap().warp.is_none()));
        let all = d.bounds(&letters).unwrap();
        assert!((all.w() - b.w()).abs() < 0.05 && (all.h() - b.h()).abs() < 0.05, "{all:?} {b:?}");
        let each: f64 = letters.iter().map(|l| area(&d, *l)).sum();
        assert!((each - flat).abs() < flat * 0.01);
    }

    #[test]
    fn warps_combine_as_drawn_and_come_apart_bent() {
        let mut d = Design::default();
        let a = square(&mut d, 40.0);
        warp(&mut d, a, Style::Bulge, 100.0);
        d.get_mut(a).unwrap().rotation = 30.0;
        let bulged = area(&d, a);
        let b = d.add(Shape::new(Kind::Rect { w: 10.0, h: 10.0, corner: 0.0 }, (200.0, 100.0)));
        let both = d.combine(&[a, b], boolean::Combine::Unite).unwrap();
        assert!((area(&d, both) - bulged - 100.0).abs() < 0.5);
        let s = d.get_mut(both).unwrap();
        s.sx = 2.0;
        s.rotation = 30.0;
        let back = d.uncombine(&[both]);
        let a2 = back.iter().filter_map(|i| d.get(*i)).find(|s| s.name.starts_with("Square") && area(&d, s.id) > 1000.0).unwrap();
        assert!(a2.warp.is_none() && matches!(a2.kind, Kind::Path { .. }), "stretched askew, it's bent for good");
        assert!((area(&d, a2.id) - 2.0 * bulged).abs() < 2.0, "{} {}", area(&d, a2.id), 2.0 * bulged);
    }

    #[test]
    fn warps_save_and_read_back() {
        let mut d = Design::default();
        let id = square(&mut d, 40.0);
        assert!(!serde_json::to_string(&d).unwrap().contains("warp"));
        warp(&mut d, id, Style::Rise, -35.0);
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains(r#""warp":{"style":"rise","amount":-35.0}"#), "{json}");
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back.get(id).unwrap().warp, Some(Warp { style: Style::Rise, amount: -35.0 }));
        assert_eq!(back.get(id).unwrap().world(), d.get(id).unwrap().world());
    }
}
