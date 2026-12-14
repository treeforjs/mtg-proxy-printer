//! Weeding: extra cuts in the waste round a design, for vinyl and the like, so the waste
//! peels away easily. A box round the design, a margin out, frees the part to weed from the
//! rest of the material; lines from the box to the design, and between its pieces, split the
//! waste inside into strips small enough to peel. The lines stop short of every outline, so
//! they never cut into the design.

use serde::{Deserialize, Serialize};

use super::cut::{self, Piece};
use super::geom::{Bounds, Point, Poly};
use super::tile;
use super::{Design, Op};

pub const DEFAULT_MARGIN_MM: f64 = 5.0;
pub const DEFAULT_SPACING_MM: f64 = 40.0;
/// How far short of the design the lines stop: far enough that the blade never touches it,
/// close enough that the waste still tears off there.
pub const CLEARANCE_MM: f64 = 0.5;
/// The least space between lines that can be set, so there aren't hundreds of them.
pub const CLOSEST_MM: f64 = 5.0;
/// Shorter stretches of line than this aren't worth cutting.
const SHORTEST_MM: f64 = 2.0;

/// The weeding cuts, kept with the design.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Weeding {
    /// Cut a box round the design.
    #[serde(rename = "box")]
    pub boxed: bool,
    /// How far out the box is from the design, in millimetres.
    pub margin: f64,
    /// Cut lines through the waste.
    pub lines: bool,
    /// The most space between the lines, in millimetres.
    pub spacing: f64,
}

impl Default for Weeding {
    fn default() -> Self {
        Self { boxed: false, margin: DEFAULT_MARGIN_MM, lines: false, spacing: DEFAULT_SPACING_MM }
    }
}

impl Weeding {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn on(&self) -> bool {
        self.boxed || self.lines
    }
}

/// The waste that's weeded, for a design cutting `pieces`: the box round them, a margin out,
/// kept on the material (or, cut in tiles, right and below the mat's corner).
fn region(design: &Design, pieces: &[Piece]) -> Option<Bounds> {
    if !design.weeding.on() {
        return None;
    }
    let b = Bounds::of_points(pieces.iter().filter(|p| p.shape != 0).flat_map(|p| p.poly.pts.iter()))?.expand(design.weeding.margin.max(0.0));
    let (x1, y1) = if design.tiling.on {
        (b.x1, b.y1)
    } else {
        let (mw, mh) = design.mat_size();
        (b.x1.min(design.material.w.min(mw)), b.y1.min(design.material.h.min(mh)))
    };
    let (x0, y0) = (b.x0.max(0.0), b.y0.max(0.0));
    (x1 - x0 > 1e-6 && y1 - y0 > 1e-6).then(|| Bounds::new(x0, y0, x1, y1))
}

/// The waste that's weeded: the box round the design's cuts, a margin out. None when
/// there's no weeding.
pub fn area(design: &Design) -> Option<Bounds> {
    region(design, &cut::pieces(design))
}

/// The weeding cuts for a design whose own cuts are `pieces`, after them in the order
/// they're cut: the lines, then the box.
pub fn cuts(design: &Design, pieces: &[Piece]) -> Vec<Piece> {
    let Some(r) = region(design, pieces) else { return Vec::new() };
    let mut out = if design.weeding.lines { cut::order(lines(design, pieces, &r)) } else { Vec::new() };
    if design.weeding.boxed {
        out.push(Piece { poly: Poly::closed(vec![(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)]), shape: 0, op: Op::Cut });
    }
    out
}

/// Where lines go one way, between `lo` and `hi` (the box's edges): through each gap between
/// the pieces, which are `extents` that way, and then evenly wherever lines would otherwise
/// be further apart than `spacing`.
fn positions(mut extents: Vec<(f64, f64)>, lo: f64, hi: f64, spacing: f64) -> Vec<f64> {
    extents.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (a, b) in extents {
        match merged.last_mut() {
            Some(last) if a <= last.1 + 2.0 * CLEARANCE_MM => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    let gaps = merged.windows(2).filter_map(|w| if let [a, b] = w { Some((a.1 + b.0) / 2.0) } else { None });
    let mut stops: Vec<f64> = std::iter::once(lo).chain(gaps.filter(|g| *g > lo && *g < hi)).chain(std::iter::once(hi)).collect();
    let spacing = spacing.max(CLOSEST_MM);
    let mut more = Vec::new();
    for w in stops.windows(2) {
        if let [a, b] = w
            && b - a > spacing
        {
            let n = ((b - a) / spacing).ceil();
            more.extend((1..n as usize).map(|k| a + (b - a) * k as f64 / n));
        }
    }
    stops.extend(more);
    stops.retain(|s| *s > lo && *s < hi);
    stops.sort_by(f64::total_cmp);
    stops
}

/// The segments of a piece's outline, a loop's back to its start.
fn segments(poly: &Poly) -> Vec<(Point, Point)> {
    if poly.closed {
        poly.edges().collect()
    } else {
        poly.pts.windows(2).filter_map(|w| if let [a, b] = w { Some((*a, *b)) } else { None }).collect()
    }
}

/// Where the line `y = at` (or, not `across`, `x = at`) comes within `clr` of the segment
/// from `a` to `b`: the stretch of it, if any.
fn near(a: Point, b: Point, across: bool, at: f64, clr: f64) -> Option<(f64, f64)> {
    // In the line's own terms: `u` along it, `v` across it.
    let ((au, av), (bu, bv)) = if across { (a, b) } else { ((a.1, a.0), (b.1, b.0)) };
    let (t0, t1) = if (bv - av).abs() < 1e-12 {
        if (av - at).abs() > clr {
            return None;
        }
        (0.0, 1.0)
    } else {
        let (p, q) = ((at - clr - av) / (bv - av), (at + clr - av) / (bv - av));
        (p.min(q).max(0.0), p.max(q).min(1.0))
    };
    if t0 > t1 {
        return None;
    }
    let (u0, u1) = (au + (bu - au) * t0, au + (bu - au) * t1);
    Some((u0.min(u1) - clr, u0.max(u1) + clr))
}

/// The weeding lines: across and down the waste in `r`, each cut only where it stays clear of
/// the design. The stretches inside any outline are left out, holes and the insides of
/// letters too, as are those near an outline.
fn lines(design: &Design, pieces: &[Piece], r: &Bounds) -> Vec<Piece> {
    let design_pieces: Vec<&Piece> = pieces.iter().filter(|p| p.shape != 0).collect();
    // Each shape's box, for the gaps between shapes.
    let mut boxes: Vec<(u64, Bounds)> = Vec::new();
    for p in &design_pieces {
        let Some(b) = Bounds::of_points(&p.poly.pts) else { continue };
        match boxes.iter_mut().find(|(id, _)| *id == p.shape) {
            Some((_, all)) => *all = all.union(&b),
            None => boxes.push((p.shape, b)),
        }
    }
    let loops: Vec<&Poly> = design_pieces.iter().map(|p| &p.poly).filter(|p| p.closed).collect();
    let segs: Vec<(Point, Point)> = design_pieces.iter().flat_map(|p| segments(&p.poly)).collect();
    let spacing = design.weeding.spacing;
    let mut out = Vec::new();
    for across in [true, false] {
        let (extents, lo, hi, from, to) = if across {
            (boxes.iter().map(|(_, b)| (b.y0, b.y1)).collect(), r.y0, r.y1, r.x0, r.x1)
        } else {
            (boxes.iter().map(|(_, b)| (b.x0, b.x1)).collect(), r.x0, r.x1, r.y0, r.y1)
        };
        for at in positions(extents, lo, hi, spacing) {
            let mut blocked: Vec<(f64, f64)> = loops.iter().flat_map(|l| tile::spans(std::slice::from_ref(*l), false, across, at)).collect();
            blocked.extend(segs.iter().filter_map(|(a, b)| near(*a, *b, across, at, CLEARANCE_MM)));
            blocked.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut free_from = from;
            let mut stretches = Vec::new();
            for (a, b) in blocked {
                if a > free_from {
                    stretches.push((free_from, a.min(to)));
                }
                free_from = free_from.max(b);
            }
            stretches.push((free_from, to));
            for (a, b) in stretches.into_iter().filter(|(a, b)| b - a >= SHORTEST_MM) {
                let pts = if across { vec![(a, at), (b, at)] } else { vec![(at, a), (at, b)] };
                out.push(Piece { poly: Poly::open(pts), shape: 0, op: Op::Cut });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::geom;
    use crate::design::{Basic, Kind, Material, Shape};

    fn weeded(lines: bool, boxed: bool) -> Design {
        let mut d = Design { material: Material { w: 250.0, h: 200.0 }, ..Design::default() };
        d.weeding = Weeding { boxed, margin: 6.0, lines, spacing: 20.0 };
        let mut add = |kind: Kind, at: Point, turn: f64| {
            let mut s = Shape::new(kind, at);
            s.rotation = turn;
            d.add(s);
        };
        add(Basic::Star.kind(), (40.0, 40.0), 10.0);
        add(Basic::Heart.kind(), (110.0, 50.0), -20.0);
        add(Kind::Ellipse { w: 70.0, h: 70.0 }, (60.0, 120.0), 0.0);
        // A circle in a circle, as a hole in it.
        add(Kind::Ellipse { w: 20.0, h: 20.0 }, (60.0, 120.0), 0.0);
        add(Kind::Polygon { w: 50.0, h: 50.0, sides: 6 }, (160.0, 130.0), 15.0);
        add(Kind::Line { length: 60.0 }, (150.0, 175.0), 30.0);
        d
    }

    /// Whether the segments from `a` to `b` and `c` to `d` cross or touch.
    fn crosses(a: Point, b: Point, c: Point, d: Point) -> bool {
        let side = |p: Point, q: Point, r: Point| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
        let (d1, d2, d3, d4) = (side(c, d, a), side(c, d, b), side(a, b, c), side(a, b, d));
        ((d1 > 0.0) != (d2 > 0.0)) && ((d3 > 0.0) != (d4 > 0.0))
    }

    #[test]
    fn weeding_lines_never_cross_the_design() {
        let d = weeded(true, false);
        let pieces = cut::pieces(&d);
        let lines = cuts(&d, &pieces);
        assert!(lines.len() > 20, "{} lines", lines.len());
        let outlines: Vec<Poly> = pieces.iter().map(|p| p.poly.clone()).collect();
        for line in &lines {
            assert!(!line.poly.closed && line.shape == 0);
            for (a, b) in segments(&line.poly) {
                for p in &pieces {
                    for (c, e) in segments(&p.poly) {
                        assert!(!crosses(a, b, c, e), "{a:?}–{b:?} crosses {} at {c:?}–{e:?}", p.shape);
                    }
                }
                // Clear of every outline all along, and never inside one, even in a hole.
                let n = (geom::dist(a, b) / 0.05).ceil() as usize;
                for k in 0..=n {
                    let t = k as f64 / n as f64;
                    let q = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                    assert!(geom::distance_to(&outlines, q) >= CLEARANCE_MM - 1e-6, "{q:?} is {} from the design", geom::distance_to(&outlines, q));
                    for p in pieces.iter().filter(|p| p.poly.closed) {
                        assert!(!geom::inside(std::slice::from_ref(&p.poly), q), "{q:?} is inside shape {}", p.shape);
                    }
                }
            }
        }
    }

    #[test]
    fn lines_split_the_waste_from_the_box_to_the_design_and_between_pieces() {
        let mut d = Design { material: Material { w: 200.0, h: 200.0 }, ..Design::default() };
        d.weeding = Weeding { boxed: true, margin: 5.0, lines: true, spacing: 30.0 };
        d.add(Shape::new(Kind::Rect { w: 40.0, h: 40.0, corner: 0.0 }, (50.0, 50.0)));
        d.add(Shape::new(Kind::Rect { w: 40.0, h: 40.0, corner: 0.0 }, (110.0, 50.0)));
        let pieces = cut::pieces(&d);
        let weeding = cuts(&d, &pieces);
        // The box last, the margin out from the design.
        let last = weeding.last().unwrap();
        assert!(last.poly.closed);
        assert_eq!(Bounds::of_points(&last.poly.pts), Some(Bounds::new(25.0, 25.0, 135.0, 75.0)));
        let lines: Vec<&Poly> = weeding.iter().filter(|p| !p.poly.closed).map(|p| &p.poly).collect();
        let has = |a: Point, b: Point| lines.iter().any(|l| l.pts == [a, b] || l.pts == [b, a]);
        // Down the middle of the gap between the squares, from the box's top to its bottom.
        assert!(has((80.0, 25.0), (80.0, 75.0)), "{lines:?}");
        // From the box to the squares' sides, stopping short of them.
        assert!(has((25.0, 50.0), (30.0 - CLEARANCE_MM, 50.0)), "{lines:?}");
        // No two lines either way further apart than the spacing.
        for across in [true, false] {
            let mut at: Vec<f64> =
                lines.iter().filter(|l| (l.pts[0].1 == l.pts[1].1) == across).map(|l| if across { l.pts[0].1 } else { l.pts[0].0 }).collect();
            let (lo, hi) = if across { (25.0, 75.0) } else { (25.0, 135.0) };
            at.extend([lo, hi]);
            at.sort_by(f64::total_cmp);
            at.dedup();
            assert!(at.windows(2).all(|w| w[1] - w[0] <= 30.0 + 1e-9), "{at:?}");
        }
    }

    #[test]
    fn the_box_stays_on_the_material_unless_cut_in_tiles() {
        let mut d = weeded(false, true);
        d.material = Material { w: 120.0, h: 100.0 };
        let b = area(&d).unwrap();
        assert!(b.x0 >= 0.0 && b.y0 >= 0.0 && b.x1 == 120.0 && b.y1 == 100.0, "{b:?}");
        d.tiling.on = true;
        let all = Bounds::of_points(cut::pieces(&d).iter().flat_map(|p| p.poly.pts.iter())).unwrap();
        assert_eq!(area(&d), Some(all.expand(6.0)));
        d.weeding = Weeding::default();
        assert_eq!(area(&d), None);
        assert!(cuts(&d, &cut::pieces(&d)).is_empty());
    }

    #[test]
    fn weeding_is_cut_after_the_design() {
        let d = weeded(true, true);
        let plan = cut::plan(&d);
        let first = plan.iter().position(|p| p.shape == 0).unwrap();
        assert!(plan[..first].iter().all(|p| p.shape != 0) && plan[first..].iter().all(|p| p.shape == 0));
        assert_eq!(first, cut::pieces(&d).len());
        assert!(plan.last().unwrap().poly.closed, "the box last");
        let settings = crate::cutter::gpgl::CutSettings { passes: 1, ..Default::default() };
        assert_eq!(cut::job(&d, &settings).unwrap()[0].job.paths.len(), plan.len());
        // Cut in tiles, every tile's weeding stays clear of its marks.
        let mut t = d.clone();
        t.material = Material { w: 120.0, h: 120.0 };
        t.tiling.on = true;
        let l = tile::layout(&t);
        assert!(!l.marks.is_empty());
        let marks: Vec<&Poly> = l.marks.iter().flat_map(|m| &m.polys).collect();
        let boxes: Vec<Bounds> = l.marks.iter().map(|m| Bounds::of_polys(&m.polys).unwrap()).collect();
        let mut weeding = 0;
        for tile in &l.tiles {
            for p in l.cuts(tile.number).iter().filter(|p| p.shape == 0 && !marks.contains(&&p.poly)) {
                weeding += 1;
                for (a, b) in segments(&p.poly) {
                    let n = (geom::dist(a, b) / 0.1).ceil() as usize;
                    for k in 0..=n {
                        let q = (a.0 + (b.0 - a.0) * k as f64 / n as f64, a.1 + (b.1 - a.1) * k as f64 / n as f64);
                        assert!(!boxes.iter().any(|m| m.contains(q)), "weeding at {q:?} runs into a mark");
                    }
                }
            }
        }
        assert!(weeding > 20, "{weeding}");
    }

    #[test]
    fn weeding_saves_with_the_design() {
        let d = Design::default();
        assert!(!serde_json::to_string(&d).unwrap().contains("weeding"));
        let d = Design { weeding: Weeding { boxed: true, margin: 3.0, lines: true, spacing: 25.0 }, ..Design::default() };
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains(r#""weeding":{"box":true,"margin":3.0,"lines":true,"spacing":25.0}"#), "{json}");
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back.weeding, d.weeding);
        let partial: Weeding = serde_json::from_str(r#"{"lines":true}"#).unwrap();
        assert_eq!(partial, Weeding { lines: true, ..Weeding::default() });
    }
}
