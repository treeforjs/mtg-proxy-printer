//! Gift boxes, each cut in one piece with its folds scored and a tab to glue down the side.
//!
//! A pillow box is a flattened tube: two faces side by side, joined by a fold, with the glue
//! tab down the other side. Each end closes with a curved flap on each face, folded in along
//! a scored arc, and the faces bow out between their side folds as the flaps go in. The
//! arcs follow from the box's width and depth (see [`pillow_face`]), so the two flaps at each
//! end meet in the middle of it.

use std::f64::consts::SQRT_2;

use super::geom::{self, El, Point};
use super::template;
use super::{Op, Shape, length_text};

/// A pillow box's size closed, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pillow {
    /// How wide it is, from one side fold to the other.
    pub w: f64,
    /// How long it is from end to end, at its corners.
    pub l: f64,
    /// How deep it is in the middle, where it's deepest.
    pub d: f64,
}

impl Default for Pillow {
    fn default() -> Self {
        Self { w: 80.0, l: 140.0, d: 30.0 }
    }
}

/// One face of a pillow box laid flat: `a` wide between its corners, with an arc at each end
/// through the corners, of radius `r`, dipping `h` into the face in the middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PillowFace {
    pub a: f64,
    pub r: f64,
    pub h: f64,
}

impl PillowFace {
    fn new(a: f64, h: f64) -> Self {
        Self { a, r: (a * a / 4.0 + h * h) / (2.0 * h), h }
    }

    /// The narrowest a face can be for arcs dipping `h`: narrower, and the arcs would meet the
    /// side folds steeper than 45°.
    fn steepest(h: f64) -> Self {
        Self::new(2.0 * h * (SQRT_2 + 1.0), h)
    }

    /// How far the arc dips into the face, `u` from its middle.
    pub fn dip(&self, u: f64) -> f64 {
        (self.r * self.r - u * u).max(0.0).sqrt() - (self.r * self.r - self.a * self.a / 4.0).max(0.0).sqrt()
    }

    /// How wide the box is folded: the width across the face, bent so that it stands as far
    /// out from the middle of the box at each point as the arc dips into it there.
    pub fn span(&self) -> f64 {
        const STEPS: u32 = 4000;
        let du = self.a / 2.0 / f64::from(STEPS);
        let half: f64 = (0..STEPS)
            .map(|i| {
                let u = (f64::from(i) + 0.5) * du;
                let slope = u / (self.r * self.r - u * u).sqrt();
                (1.0 - slope * slope).max(0.0).sqrt() * du
            })
            .sum();
        2.0 * half
    }
}

/// A pillow box's face, worked out from its size.
///
/// How the ends close. Lay a face flat, the line between its two corners at an end along x,
/// and let the scored arc dip c(u) into the face at u along that line: h in the middle and
/// nothing at the corners. Folded, a face is the side of a tube, straight along the box (the
/// folds down its sides are straight) and bent across it, so each line along it stays
/// straight and keeps its length. Fold the flap in along the arc until the arc lies in the
/// plane through the two corners at 45° to the box's length: the flap is then the face's
/// mirror image in that plane, so the lines along the face carry on into the flap square
/// across the box, closing the end. The arc in that plane stands as far out from the middle
/// of the box (the plane the side folds are in) as it is in from the corners' line, so at u
/// the face stands c(u) out: the face's shape across the box is c(u) out at u along it. The
/// box is then 2h deep in the middle and as wide as that shape spans, the integral of
/// √(1 − c′(u)²); and each flap reaches the middle of the box at the corners' line, as far
/// out as the arc dips in. The flap is cut as the arc's mirror image across that line, so
/// it reaches as far again past the middle, and the two faces' flaps meet and overlap there,
/// one over the other.
///
/// So the arcs dip in half the box's depth, each a circle through the face's corners, and
/// the face is made as wide between its corners as takes the box to the width asked. A face
/// can't stand out faster than it goes across, so the arc can't meet the side folds steeper
/// than 45°: that's what limits how deep a box can be for its width, about half as deep as
/// it's wide.
pub fn pillow_face(p: &Pillow) -> Result<PillowFace, String> {
    template::too_small("A pillow box", &[p.w, p.l, p.d])?;
    if p.l - p.d < template::MIN_MM {
        return Err(format!(
            "A pillow box needs to be at least {} longer than it's deep, for room between its ends.",
            length_text(template::MIN_MM, false)
        ));
    }
    let h = p.d / 2.0;
    let steepest = PillowFace::steepest(h);
    if steepest.span() > p.w {
        let deepest = p.d * p.w / steepest.span();
        return Err(format!(
            "A pillow box {} wide can be at most {} deep: the arcs at its ends would be too steep to fold.",
            length_text(p.w, false),
            length_text((deepest * 10.0).floor() / 10.0, false)
        ));
    }
    // The wider the face, the flatter its arcs and the wider the box: find the width that
    // makes it as wide as asked.
    let (mut lo, mut hi) = (steepest.a, steepest.a.max(p.w));
    while PillowFace::new(hi, h).span() < p.w {
        hi *= 1.5;
    }
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if PillowFace::new(mid, h).span() < p.w {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Ok(PillowFace::new((lo + hi) / 2.0, h))
}

/// An arc of radius `r` from `from` to `to`, bowing out to the left of the way it goes, as
/// the mat is seen (y down), or to the right.
fn bow(from: Point, to: Point, r: f64, left: bool) -> Vec<El> {
    geom::arc(from, r, r, 0.0, false, left, to)
}

/// A pillow box laid flat: its two faces side by side, a curved flap at each end of each, and
/// the glue tab down the left. Its outline, and its folds, scored: the arcs, the fold between
/// the faces and the glue tab's.
pub fn pillow_box(p: &Pillow) -> Result<Vec<Shape>, String> {
    let f = pillow_face(p)?;
    let (a, r, l) = (f.a, f.r, p.l);
    let tab = (a * 0.15).clamp(8.0, 15.0);
    let taper = (tab * 0.8).min(l / 4.0);
    // Round the outside, the flaps bowing out past the ends' corners as far as the arcs dip
    // in.
    let mut outline = vec![El::Move((0.0, 0.0))];
    outline.extend(bow((0.0, 0.0), (a, 0.0), r, true));
    outline.extend(bow((a, 0.0), (2.0 * a, 0.0), r, true));
    outline.push(El::Line((2.0 * a, l)));
    outline.extend(bow((2.0 * a, l), (a, l), r, true));
    outline.extend(bow((a, l), (0.0, l), r, true));
    outline.extend([El::Line((-tab, l - taper)), El::Line((-tab, taper)), El::Close]);
    let mut folds = Vec::new();
    for x in [0.0, a] {
        folds.push(El::Move((x, 0.0)));
        folds.extend(bow((x, 0.0), (x + a, 0.0), r, false));
        folds.push(El::Move((x, l)));
        folds.extend(bow((x, l), (x + a, l), r, true));
        folds.extend([El::Move((x, 0.0)), El::Line((x, l))]);
    }
    Ok(vec![Shape::from_path(&outline, "Pillow box"), Shape { op: Op::Score, ..Shape::from_path(&folds, "Pillow box folds") }])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::geom::{Bounds, Poly, dist};

    fn near(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() < tol
    }

    fn length(pts: &[Point]) -> f64 {
        pts.windows(2).map(|w| dist(w[0], w[1])).sum()
    }

    /// Whether two edges cross each other, rather than only touching.
    fn cross(a: Point, b: Point, c: Point, d: Point) -> bool {
        let side = |p: Point, q: Point, r: Point| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
        let eps = 1e-9;
        let (d1, d2, d3, d4) = (side(a, b, c), side(a, b, d), side(c, d, a), side(c, d, b));
        ((d1 > eps && d2 < -eps) || (d1 < -eps && d2 > eps)) && ((d3 > eps && d4 < -eps) || (d3 < -eps && d4 > eps))
    }

    /// Edges of a loop that cross one another.
    fn crossings(loop_: &Poly) -> usize {
        let mut pts = loop_.pts.clone();
        pts.dedup_by(|a, b| dist(*a, *b) < 1e-9);
        if pts.len() > 1 && dist(pts[0], pts[pts.len() - 1]) < 1e-9 {
            pts.pop();
        }
        let n = pts.len();
        let mut count = 0;
        for i in 0..n {
            for j in i + 2..n {
                if (j + 1) % n == i {
                    continue;
                }
                if cross(pts[i], pts[(i + 1) % n], pts[j], pts[(j + 1) % n]) {
                    count += 1;
                }
            }
        }
        count
    }

    /// Whether every point of the folds is inside the outline or on it, and no fold crosses
    /// another.
    fn folds_inside(outline: &[Poly], folds: &[Poly]) {
        for f in folds {
            for w in f.pts.windows(2) {
                let mid = ((w[0].0 + w[1].0) / 2.0, (w[0].1 + w[1].1) / 2.0);
                assert!(geom::inside(outline, mid) || geom::distance_to(outline, mid) < 0.05, "a fold outside at {mid:?}");
            }
        }
        for (i, f) in folds.iter().enumerate() {
            for g in folds.iter().skip(i + 1) {
                for a in f.pts.windows(2) {
                    for b in g.pts.windows(2) {
                        assert!(!cross(a[0], a[1], b[0], b[1]), "folds cross at {:?}", a[0]);
                    }
                }
            }
        }
    }

    fn pillow(p: &Pillow) -> (Shape, Shape) {
        let [outline, folds] = <[Shape; 2]>::try_from(pillow_box(p).unwrap()).unwrap();
        (outline, folds)
    }

    #[test]
    fn a_pillow_box_is_two_faces_and_a_glue_tab_with_its_ends_on_scored_arcs() {
        let p = Pillow::default();
        let f = pillow_face(&p).unwrap();
        let (outline, folds) = pillow(&p);
        assert_eq!((outline.op, folds.op), (Op::Cut, Op::Score));
        assert!(outline.is_closed());
        // Two faces and the tab across; the faces' length and a flap at each end, as deep as
        // the box is in the middle between them.
        let b = outline.bounds().unwrap();
        let tab = (f.a * 0.15).clamp(8.0, 15.0);
        assert!(near(b.w(), 2.0 * f.a + tab, 0.01), "{b:?}");
        assert!(near(b.h(), p.l + p.d, 0.05), "{b:?}");
        assert!(f.a > p.w, "laid flat, a face is wider than the box: {}", f.a);
        // Four arcs, each through its face's corners and dipping half the depth into it, and
        // two straight folds as long as the box: between the faces and at the tab.
        let lines = folds.polys();
        assert_eq!(lines.len(), 6);
        assert!(lines.iter().all(|l| !l.closed));
        let (arcs, straight): (Vec<&Poly>, Vec<&Poly>) = lines.iter().partition(|l| l.pts.len() > 2);
        assert_eq!((arcs.len(), straight.len()), (4, 2));
        for s in &straight {
            assert!(near(length(&s.pts), p.l, 1e-9) && near(s.pts[0].0, s.pts[1].0, 1e-9));
        }
        let xs: Vec<f64> = straight.iter().map(|s| s.pts[0].0).collect();
        assert!(near(xs[0], 0.0, 1e-9) && near(xs[1], f.a, 1e-9), "{xs:?}");
        for arc in &arcs {
            let ab = Bounds::of_points(&arc.pts).unwrap();
            let (first, last) = (arc.pts[0], arc.pts[arc.pts.len() - 1]);
            assert!(near(dist(first, last), f.a, 1e-6) && near(first.1, last.1, 1e-9));
            assert!(near(ab.h(), p.d / 2.0, 0.02), "{ab:?}");
            // Into the face, not out over the flap.
            assert!(ab.y0 > -1e-6 && ab.y1 < p.l + 1e-6, "{ab:?}");
            for pt in &arc.pts {
                let r = dist(*pt, ((first.0 + last.0) / 2.0, if first.1 < 1.0 { first.1 + f.h - f.r } else { first.1 - f.h + f.r }));
                assert!(near(r, f.r, 0.05), "a circle of radius {}: {r}", f.r);
            }
        }
        // Every pair of edges that meet when it's folded are as long as each other: the tab
        // and the free edge it's glued under, and the two faces' arcs at each end.
        let right = Poly { pts: vec![(2.0 * f.a, 0.0), (2.0 * f.a, p.l)], closed: false };
        assert!(near(length(&right.pts), length(&straight[0].pts), 1e-9));
        let mut by_end: Vec<f64> = arcs.iter().map(|a| length(&a.pts)).collect();
        by_end.sort_by(f64::total_cmp);
        assert!(near(by_end[0], by_end[3], 0.01), "{by_end:?}");
    }

    #[test]
    fn a_pillow_box_s_arcs_meet_when_it_s_folded() {
        for p in [Pillow::default(), Pillow { w: 60.0, l: 90.0, d: 15.0 }, Pillow { w: 100.0, l: 200.0, d: 45.0 }] {
            let f = pillow_face(&p).unwrap();
            let (outline, folds) = pillow(&p);
            // The top arc of the left face, and the outline over it.
            let arc = folds.polys().into_iter().find(|l| l.pts.len() > 2 && l.pts[0] == (0.0, 0.0)).unwrap();
            let cut = &outline.polys()[0];
            // Folded, the face stands as far out from the middle of the box at each point
            // across it as the arc dips in there: each step across the face laid flat goes out
            // as far as the arc goes in over it, and across the box the rest of the way. It
            // spans the box's width and stands out half its depth, and it can bend that way:
            // the arc never goes in faster than it goes across.
            let (mut across, mut out) = (0.0, 0.0_f64);
            for w in arc.pts.windows(2) {
                let step = (w[1].0 - w[0].0).abs();
                let dip = (w[1].1 - w[0].1).abs();
                assert!(dip <= step + 1e-9, "too steep at {:?}", w[0]);
                across += (step * step - dip * dip).sqrt();
                out = out.max(w[1].1);
            }
            assert!(near(across, p.w, p.w * 0.002), "{p:?}: {across}");
            assert!(near(out, p.d / 2.0, 0.02), "{p:?}: {out}");
            // Each flap goes square across the end from its arc, as far as it's cut beyond
            // it, and reaches the middle of the box where it crosses the corners' line: the
            // outline beyond each point of the arc is past that line, so the flap reaches the
            // middle and the other face's flap, which reaches it the same way, meets it there.
            for &(x, y) in arc.pts.iter().filter(|(x, _)| *x > 0.5 && *x < f.a - 0.5) {
                let beyond = cut
                    .pts
                    .windows(2)
                    .filter(|w| (w[0].0 - x) * (w[1].0 - x) <= 0.0 && w[0].1 < 0.5 && w[1].1 < 0.5 && w[0].0 < f.a + 1e-9 && w[1].0 < f.a + 1e-9)
                    .map(|w| {
                        let t = if (w[1].0 - w[0].0).abs() < 1e-12 { 0.0 } else { (x - w[0].0) / (w[1].0 - w[0].0) };
                        w[0].1 + t * (w[1].1 - w[0].1)
                    })
                    .fold(f64::INFINITY, f64::min);
                assert!(near(y, f.dip(x - f.a / 2.0), 0.02), "the arc at {x}: {y}");
                assert!(beyond <= 1e-6, "the flap at {x} stops short of the middle: {beyond}");
                // As far past it as the arc dips in, give or take a curve's flattening.
                assert!(near(-beyond, y, 0.05), "at {x}: {beyond} {y}");
            }
        }
    }

    #[test]
    fn nothing_in_a_pillow_box_overlaps() {
        for p in [Pillow::default(), Pillow { w: 40.0, l: 40.0, d: 18.0 }, Pillow { w: 150.0, l: 60.0, d: 15.0 }] {
            let (outline, folds) = pillow(&p);
            let loops = outline.polys();
            assert_eq!(loops.len(), 1);
            assert_eq!(crossings(&loops[0]), 0, "{p:?}");
            folds_inside(&loops, &folds.polys());
        }
    }

    #[test]
    fn a_pillow_box_too_deep_or_too_short_says_why() {
        // About half as deep as it's wide, at most.
        let err = pillow_face(&Pillow { w: 60.0, l: 140.0, d: 40.0 }).unwrap_err();
        assert!(err.contains("can be at most 29.3 mm deep"), "{err}");
        let deepest = pillow_face(&Pillow { w: 60.0, l: 140.0, d: 29.3 }).unwrap();
        assert!(near(deepest.span(), 60.0, 0.01));
        assert!(pillow_face(&Pillow { w: 60.0, l: 140.0, d: 29.4 }).is_err());
        assert!(pillow_face(&Pillow { w: 60.0, l: 40.0, d: 30.0 }).unwrap_err().contains("longer than it's deep"));
        assert!(pillow_face(&Pillow { w: 60.0, l: 140.0, d: 10.0 }).unwrap_err().contains("at least 15 mm"));
        assert!(pillow_face(&Pillow { w: f64::NAN, l: 140.0, d: 30.0 }).is_err());
    }
}
