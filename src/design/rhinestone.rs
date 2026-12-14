//! Rhinestone templates: holes for stones, evenly spaced along a shape's outline or in rows
//! across its inside, to cut or punch in template material. The stones are brushed into the
//! holes, then lifted out together on transfer tape.

use super::geom::{self, Affine, Bounds, El, Point, Poly};
use super::{Design, Kind, Op, Shape};

/// Rhinestone sizes as they're sold, by their SS number, and their width in millimetres.
pub const SIZES: [(&str, f64); 5] = [("SS6", 2.0), ("SS10", 2.8), ("SS16", 4.0), ("SS20", 4.8), ("SS30", 6.4)];

/// How much wider a hole is than its stone, so the stone drops in.
pub const CLEARANCE_MM: f64 = 0.2;

/// The stones to make holes for, and where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stones {
    /// The stone's width, in millimetres.
    pub size: f64,
    /// The space between one hole and the next, in millimetres.
    pub gap: f64,
    /// Rows across the inside, rather than a line along the outline.
    pub fill: bool,
}

impl Default for Stones {
    fn default() -> Self {
        Self { size: 2.8, gap: 1.0, fill: false }
    }
}

impl Stones {
    /// The width of each hole.
    pub fn hole(&self) -> f64 {
        self.size.max(0.5) + CLEARANCE_MM
    }

    /// From one hole's middle to the next.
    fn pitch(&self) -> f64 {
        self.hole() + self.gap.max(0.0)
    }
}

/// Where the stones go, on the outlines given (in the same coordinates).
pub fn centres(polys: &[Poly], stones: &Stones) -> Vec<Point> {
    if stones.fill {
        return fill(polys, stones);
    }
    // Either side of a sharp point, or where outlines come close, stones a step apart along
    // the line can still be too close across it: those are left out.
    let pitch = stones.pitch();
    let mut out: Vec<Point> = Vec::new();
    for p in polys.iter().flat_map(|p| along(p, pitch)) {
        if out.iter().all(|&q| geom::dist(p, q) >= pitch - 1e-6) {
            out.push(p);
        }
    }
    out
}

/// Evenly along one outline, each stone no closer than `pitch` to the last, measured straight
/// across so they don't crowd round corners: all the way round a loop, and from end to end of
/// a line. As many as fit at `pitch`, then spread out to fill the whole way.
fn along(poly: &Poly, pitch: f64) -> Vec<Point> {
    let pts = poly.cut_points();
    let stones = |step: f64| walk(&pts, step, poly.closed);
    let n = stones(pitch).len();
    if n < 2 {
        return stones(pitch);
    }
    // The widest spacing that still fits as many: the last stone then lands at the end of a
    // line, or a step from the first round a loop.
    let (mut lo, mut hi) = (pitch, pitch * 2.0);
    if stones(hi).len() >= n {
        return stones(hi);
    }
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if stones(mid).len() >= n { lo = mid } else { hi = mid }
    }
    stones(lo)
}

/// Stones from the start of the points, each `step` straight across from the last, as far as
/// they go; round a loop, none within `step` of the first.
fn walk(pts: &[Point], step: f64, closed: bool) -> Vec<Point> {
    let Some(&first) = pts.first() else { return Vec::new() };
    let mut out = vec![first];
    let (mut seg, mut t, mut at) = (0, 0.0, first);
    while let Some((s, u)) = next_stone(pts, seg, t, at, step) {
        let (a, b) = (pts.get(s).copied().unwrap_or(at), pts.get(s + 1).copied().unwrap_or(at));
        at = (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
        (seg, t) = (s, u);
        out.push(at);
    }
    if closed {
        while out.len() > 1 && out.last().is_some_and(|&p| geom::dist(p, first) < step - 1e-9) {
            out.pop();
        }
    }
    out
}

/// Where along the points, from segment `seg` at `t`, the line first gets `step` away from
/// `c`: the segment and how far along it.
fn next_stone(pts: &[Point], seg: usize, t: f64, c: Point, step: f64) -> Option<(usize, f64)> {
    for (k, w) in pts.windows(2).enumerate().skip(seg) {
        let [a, b] = w else { continue };
        let t0 = if k == seg { t } else { 0.0 };
        let p0 = (a.0 + (b.0 - a.0) * t0, a.1 + (b.1 - a.1) * t0);
        if k != seg && geom::dist(p0, c) >= step {
            return Some((k, t0));
        }
        // Where the segment leaves the circle of radius `step` round `c`.
        let (dx, dy, fx, fy) = (b.0 - a.0, b.1 - a.1, a.0 - c.0, a.1 - c.1);
        let qa = dx * dx + dy * dy;
        if qa <= 0.0 {
            continue;
        }
        let qb = 2.0 * (dx * fx + dy * fy);
        let qc = fx * fx + fy * fy - step * step;
        let disc = qb * qb - 4.0 * qa * qc;
        if disc < 0.0 {
            continue;
        }
        let out = (-qb + disc.sqrt()) / (2.0 * qa);
        if out >= t0 && out <= 1.0 {
            return Some((k, out));
        }
    }
    None
}

/// In staggered rows across the inside, each hole whole inside with half a gap to spare, the
/// rows centred on the shape.
fn fill(polys: &[Poly], stones: &Stones) -> Vec<Point> {
    let Some(b) = Bounds::of_polys(polys) else { return Vec::new() };
    let pitch = stones.pitch();
    let row = pitch * 3f64.sqrt() / 2.0;
    let margin = stones.hole() / 2.0 + stones.gap.max(0.0) / 2.0;
    let (cols, rows) = ((b.w() / pitch).floor(), (b.h() / row).floor());
    let (x0, y0) = (b.x0 + (b.w() - cols * pitch) / 2.0, b.y0 + (b.h() - rows * row) / 2.0);
    let mut out = Vec::new();
    for r in 0..=rows as usize {
        let y = y0 + r as f64 * row;
        let shift = if r % 2 == 1 { pitch / 2.0 } else { 0.0 };
        for c in 0..=cols as usize {
            let p = (x0 + shift + c as f64 * pitch, y);
            if geom::inside(polys, p) && geom::distance_to(polys, p) >= margin - 1e-9 {
                out.push(p);
            }
        }
    }
    out
}

/// Make a template of each shape: a shape of holes where it was, on top, to cut. The shapes
/// themselves are hidden, so only the holes are cut. Returns the templates' ids.
pub fn template(design: &mut Design, ids: &[u64], stones: &Stones) -> Vec<u64> {
    let sources: Vec<Shape> = design.shapes.iter().filter(|s| ids.contains(&s.id) && !s.hidden).cloned().collect();
    let mut out = Vec::new();
    for s in sources {
        let holes = centres(&s.polys(), stones);
        if holes.is_empty() {
            continue;
        }
        let circle = geom::ellipse(stones.hole(), stones.hole());
        let d: Vec<El> = holes.iter().flat_map(|&(x, y)| geom::transform(&circle, &Affine::translate(x, y))).collect();
        let (d, at) = geom::centred(&d);
        let name = format!("{} rhinestones", holes.len());
        let id = design.add(Shape { name, op: Op::Cut, colour: s.colour, group: s.group, ..Shape::new(Kind::Path { d }, at) });
        if let Some(src) = design.get_mut(s.id) {
            src.hidden = true;
        }
        out.push(id);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(d: &mut Design, w: f64) -> u64 {
        d.add(Shape::new(Kind::Rect { w, h: w, corner: 0.0 }, (100.0, 100.0)))
    }

    #[test]
    fn stones_go_evenly_round_an_outline_no_closer_than_they_should() {
        let mut d = Design::default();
        let id = square(&mut d, 40.0);
        let stones = Stones { size: 2.8, gap: 1.0, fill: false };
        // 160 mm round at 4 mm from middle to middle: 40 stones, exactly 4 mm apart.
        let pts = centres(&d.get(id).unwrap().polys(), &stones);
        assert_eq!(pts.len(), 40);
        for w in pts.windows(2) {
            assert!((geom::dist(w[0], w[1]) - 4.0).abs() < 1e-9, "{w:?}");
        }
        // A little bigger, and they spread out evenly rather than crowd in, round the corners
        // and where the loop closes too.
        d.get_mut(id).unwrap().sx = 41.5 / 40.0;
        d.get_mut(id).unwrap().sy = 41.5 / 40.0;
        let mut pts = centres(&d.get(id).unwrap().polys(), &stones);
        assert!((38..=41).contains(&pts.len()), "{}", pts.len());
        pts.push(pts[0]);
        let gaps: Vec<f64> = pts.windows(2).map(|w| geom::dist(w[0], w[1])).collect();
        let (least, most) = (gaps.iter().copied().fold(f64::MAX, f64::min), gaps.iter().copied().fold(0.0, f64::max));
        assert!(least >= 4.0 - 1e-6 && most < 4.3, "{gaps:?}");
        // Round a star's sharp points, no two stones crowd each other.
        let star = d.add(Shape::new(Kind::Star { w: 90.0, h: 85.5, points: 5, inner: 0.45 }, (150.0, 150.0)));
        let pts = centres(&d.get(star).unwrap().polys(), &stones);
        assert!(pts.len() > 50);
        for (i, a) in pts.iter().enumerate() {
            assert!(pts.iter().skip(i + 1).all(|b| geom::dist(*a, *b) >= 4.0 - 1e-6), "{a:?}");
        }
        // A line has a stone at each end.
        let line = d.add(Shape::new(Kind::Line { length: 40.0 }, (100.0, 200.0)));
        let pts = centres(&d.get(line).unwrap().polys(), &stones);
        assert_eq!(pts.len(), 11);
        assert!(geom::dist(pts[0], (80.0, 200.0)) < 1e-6 && geom::dist(pts[10], (120.0, 200.0)) < 1e-6, "{pts:?}");
    }

    #[test]
    fn a_filled_shape_has_rows_of_stones_all_inside() {
        let mut d = Design::default();
        let id = d.add(Shape::new(Kind::Ellipse { w: 40.0, h: 40.0 }, (100.0, 100.0)));
        let polys = d.get(id).unwrap().polys();
        let stones = Stones { size: 2.8, gap: 1.0, fill: true };
        let pts = centres(&polys, &stones);
        // A 40 mm circle holds about π × 18² / (4² × 0.87) stones.
        assert!((70..=95).contains(&pts.len()), "{}", pts.len());
        for p in &pts {
            assert!(geom::dist(*p, (100.0, 100.0)) <= 20.0 - 1.5 - 0.5 + 1e-6, "{p:?} pokes out");
        }
        for (i, a) in pts.iter().enumerate() {
            assert!(pts.iter().skip(i + 1).all(|b| geom::dist(*a, *b) >= 4.0 - 1e-9));
        }
    }

    #[test]
    fn a_template_replaces_the_shape_with_its_holes() {
        let mut d = Design::default();
        let id = square(&mut d, 40.0);
        let made = template(&mut d, &[id], &Stones::default());
        let [t] = made.as_slice() else { panic!("{made:?}") };
        assert!(d.get(id).unwrap().hidden, "the outline itself isn't cut");
        let t = d.get(*t).unwrap();
        assert_eq!(t.name, "40 rhinestones");
        assert_eq!(t.op, Op::Cut);
        let holes = t.polys();
        assert_eq!(holes.len(), 40);
        assert!(holes.iter().all(|h| h.closed));
        let b = Bounds::of_points(&holes[0].pts).unwrap();
        assert!((b.w() - 3.0).abs() < 0.01, "2.8 mm stones in 3 mm holes: {}", b.w());
        // It's cut like any shape, and saves and loads.
        let back: Design = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(crate::design::cut::pieces(&back).len(), 40);
        // A shape with nothing to hold stones makes nothing.
        let mut d = Design::default();
        assert!(template(&mut d, &[99], &Stones::default()).is_empty());
    }
}
