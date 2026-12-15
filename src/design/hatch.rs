//! Fills for pens: a shape's inside shaded with pen lines (hatching), for a pen or the Heat
//! Pen to draw as well as its outline. The lines run parallel across the inside, holes and
//! the middles of letters left empty, and are drawn back and forth; one line runs on into the
//! next along the outline wherever that's short, so the pen is lifted as little as it can be.

use std::ops::Not;

use serde::{Deserialize, Serialize};

use super::cut::Piece;
use super::geom::{Point, Poly, dist};
use super::{Design, Kind, Op, Shape, boolean};

/// How far apart the lines are to start with, in millimetres: about as wide as a fine pen
/// draws, so they shade the inside evenly.
pub const SPACING_MM: f64 = 0.6;
/// The closest the lines can be, in millimetres.
pub const MIN_SPACING_MM: f64 = 0.2;
/// The furthest apart they can be, in millimetres.
pub const MAX_SPACING_MM: f64 = 20.0;
/// The furthest the pen goes along the outline from the end of one line to the start of the
/// next without lifting, in spacings. Further than that, it lifts and moves.
const JOIN_SPACINGS: f64 = 4.0;
/// The most lines in one set, so a huge shape filled very finely can't run away.
const MAX_LINES: usize = 20_000;

/// How a shape set to Draw has its inside filled with pen lines.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hatch {
    /// From one line to the next, in millimetres.
    pub spacing: f64,
    /// Which way the lines run, in degrees anticlockwise from straight across the mat.
    pub angle: f64,
    /// A second set of lines at right angles to the first.
    #[serde(skip_serializing_if = "Not::not")]
    pub crosshatch: bool,
    /// The outline is drawn as well as the lines.
    pub outline: bool,
}

impl Default for Hatch {
    fn default() -> Self {
        Self { spacing: SPACING_MM, angle: 45.0, crosshatch: false, outline: true }
    }
}

impl Shape {
    /// How the shape's inside is filled with pen lines, if it is: only a shape drawn with a
    /// pen, with an inside to fill.
    pub fn pen_fill(&self) -> Option<&Hatch> {
        self.hatch.as_ref().filter(|_| self.op == Op::Draw && self.is_closed() && !matches!(self.kind, Kind::Image(_)))
    }

    /// Whether the job goes along the shape's outline: always, unless it's filled with pen
    /// lines and only those are drawn.
    pub fn goes_round(&self) -> bool {
        self.pen_fill().is_none_or(|h| h.outline)
    }
}

/// The lines that fill the shape's inside, where they are on the mat, in the order they're
/// drawn; none when it isn't filled.
pub fn lines(shape: &Shape) -> Vec<Vec<Point>> {
    let Some(h) = shape.pen_fill() else { return Vec::new() };
    // What the shape covers, the way it's drawn: text by winding, the rest by counting
    // crossings, as loops that fill alike either way.
    let loops: Vec<Vec<Point>> = boolean::area(shape).into_iter().map(|c| c.into_iter().map(|[x, y]| (x, y)).collect()).collect();
    fill(&loops, h)
}

/// Every line filling the shapes shown, for the job to draw.
pub fn pieces(design: &Design) -> Vec<Piece> {
    design
        .shapes
        .iter()
        .filter(|s| !s.hidden)
        .flat_map(|s| lines(s).into_iter().map(move |pts| Piece { poly: Poly::open(pts), shape: s.id, op: Op::Draw }))
        .collect()
}

/// Whether a piece of the job is one of the lines filling a shape, rather than its outline. A
/// filled shape's outline is all loops, and its lines never are.
pub fn is_fill(design: &Design, piece: &Piece) -> bool {
    !piece.poly.closed && design.get(piece.shape).is_some_and(|s| s.pen_fill().is_some())
}

/// The lines filling the inside of `loops` (by counting crossings, so holes stay empty), a set
/// for each direction, in the order they're drawn.
pub fn fill(loops: &[Vec<Point>], h: &Hatch) -> Vec<Vec<Point>> {
    let spacing = h.spacing.clamp(MIN_SPACING_MM, MAX_SPACING_MM);
    let mut out = set(loops, spacing, h.angle);
    if h.crosshatch {
        out.extend(set(loops, spacing, h.angle + 90.0));
    }
    out
}

/// Where one line meets the outline: `u` along the line, which is `line` of the set, at `v`
/// across; on side `edge` of `ring`, `t` of the way along it; and its neighbours along the
/// ring.
#[derive(Clone, Copy, Debug)]
struct Hit {
    u: f64,
    v: f64,
    line: usize,
    ring: usize,
    edge: usize,
    t: f64,
    next: usize,
    prev: usize,
    /// The stretch of line it ends, and whether it's that stretch's far (right-hand) end.
    end: Option<(usize, bool)>,
}

/// A stretch of a line inside the shape, from one hit to another.
#[derive(Clone, Copy, Debug)]
struct Stretch {
    left: usize,
    right: usize,
}

/// One set of parallel lines `spacing` apart at `angle`, across the inside of `loops`, joined
/// back and forth.
fn set(loops: &[Vec<Point>], spacing: f64, angle: f64) -> Vec<Vec<Point>> {
    // Turned so the lines run straight across: u along them, v from one to the next.
    let (sin, cos) = angle.to_radians().sin_cos();
    let to = |(x, y): Point| (x * cos - y * sin, x * sin + y * cos);
    let back = |(u, v): Point| (u * cos + v * sin, v * cos - u * sin);
    let rings: Vec<Vec<Point>> = loops.iter().map(|l| l.iter().map(|&p| to(p)).collect::<Vec<Point>>()).filter(|r| r.len() >= 3).collect();
    let (lo, hi) = rings.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.1), hi.max(p.1)));
    if hi <= lo || !(hi - lo).is_finite() || !spacing.is_finite() || spacing <= 0.0 {
        return Vec::new();
    }
    // As many lines as fit, centred, so there's at least half a spacing clear at each side.
    let n = ((hi - lo) / spacing).floor().clamp(1.0, MAX_LINES as f64) as usize;
    let first = (lo + hi) / 2.0 - (n as f64 - 1.0) / 2.0 * spacing;
    let line_v = |k: usize| first + k as f64 * spacing;

    // Where each line crosses each side, a side counting from its first end up to (but not
    // including) its second, so a line through a corner crosses once.
    let mut hits: Vec<Hit> = Vec::new();
    let mut on_line: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (r, ring) in rings.iter().enumerate() {
        for (e, (a, b)) in ring.iter().copied().zip(ring.iter().copied().cycle().skip(1)).enumerate() {
            let (vlo, vhi) = (a.1.min(b.1), a.1.max(b.1));
            if vhi <= vlo {
                continue;
            }
            let mut k = ((vlo - first) / spacing).floor().max(0.0) as usize;
            while k < n && line_v(k) < vhi {
                let v = line_v(k);
                if (a.1 > v) != (b.1 > v) {
                    let t = (v - a.1) / (b.1 - a.1);
                    if let Some(on) = on_line.get_mut(k) {
                        on.push(hits.len());
                    }
                    hits.push(Hit { u: a.0 + t * (b.0 - a.0), v, line: k, ring: r, edge: e, t, next: 0, prev: 0, end: None });
                }
                k += 1;
            }
        }
    }

    // Each ring's hits in order round it, to find the next one along the outline either way.
    let mut round: Vec<Vec<usize>> = vec![Vec::new(); rings.len()];
    for (i, h) in hits.iter().enumerate() {
        if let Some(r) = round.get_mut(h.ring) {
            r.push(i);
        }
    }
    for r in &mut round {
        r.sort_by(|&i, &j| {
            let (a, b) = (hits.get(i), hits.get(j));
            let key = |h: Option<&Hit>| h.map_or((0, 0.0), |h| (h.edge, h.t));
            let (ka, kb) = (key(a), key(b));
            ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
        });
        let len = r.len();
        for (p, &i) in r.iter().enumerate() {
            let (next, prev) = (r.get((p + 1) % len).copied().unwrap_or(i), r.get((p + len - 1) % len).copied().unwrap_or(i));
            if let Some(h) = hits.get_mut(i) {
                (h.next, h.prev) = (next, prev);
            }
        }
    }

    // Along each line, inside between the first crossing and the second, the third and the
    // fourth, and so on.
    let mut stretches: Vec<Stretch> = Vec::new();
    for on in &mut on_line {
        on.sort_by(|&i, &j| hits.get(i).map_or(0.0, |h| h.u).total_cmp(&hits.get(j).map_or(0.0, |h| h.u)));
        for &[left, right] in on.as_chunks::<2>().0 {
            let (Some(l), Some(r)) = (hits.get(left), hits.get(right)) else { continue };
            if r.u - l.u <= 1e-9 {
                continue;
            }
            let s = stretches.len();
            stretches.push(Stretch { left, right });
            for (i, far) in [(left, false), (right, true)] {
                if let Some(h) = hits.get_mut(i) {
                    h.end = Some((s, far));
                }
            }
        }
    }

    // Back and forth: from the left of the first stretch not yet drawn to its right, along the
    // outline to the right end of a stretch on the next line, back to its left, and on, for as
    // long as the way along the outline is short.
    let at = |i: usize| hits.get(i).map(|h| (h.u, h.v));
    let mut used = vec![false; stretches.len()];
    let mut out = Vec::new();
    for start in 0..stretches.len() {
        if used.get(start).copied().unwrap_or(true) {
            continue;
        }
        let Some(first) = stretches.get(start) else { continue };
        let mut pts: Vec<Point> = [at(first.left), at(first.right)].into_iter().flatten().collect();
        if let Some(u) = used.get_mut(start) {
            *u = true;
        }
        let (mut here, mut far) = (start, true);
        while let Some(s) = stretches.get(here) {
            let end = if far { s.right } else { s.left };
            let Some(h) = hits.get(end) else { break };
            let next = [(h.next, true), (h.prev, false)]
                .into_iter()
                .filter_map(|(o, forward)| {
                    let other = hits.get(o)?;
                    let (s, is_far) = other.end?;
                    if other.line != h.line + 1 || is_far != far || used.get(s).copied().unwrap_or(true) {
                        return None;
                    }
                    let ring = rings.get(h.ring)?;
                    let way = along(ring, h, other, forward);
                    let length = std::iter::once((h.u, h.v)).chain(way.iter().copied()).chain(std::iter::once((other.u, other.v)));
                    let length: f64 = length.clone().zip(length.skip(1)).map(|(a, b)| dist(a, b)).sum();
                    (length <= JOIN_SPACINGS * spacing).then_some((s, way, length))
                })
                .min_by(|a, b| a.2.total_cmp(&b.2));
            let Some((s, way, _)) = next else { break };
            let Some(st) = stretches.get(s) else { break };
            if let Some(u) = used.get_mut(s) {
                *u = true;
            }
            pts.extend(way);
            let (near, other_end) = if far { (st.right, st.left) } else { (st.left, st.right) };
            pts.extend([at(near), at(other_end)].into_iter().flatten());
            (here, far) = (s, !far);
        }
        out.push(pts.into_iter().map(back).collect());
    }
    out
}

/// The corners of `ring` passed going from hit `a` to hit `b`, forwards round it or back.
fn along(ring: &[Point], a: &Hit, b: &Hit, forward: bool) -> Vec<Point> {
    let n = ring.len();
    if n == 0 {
        return Vec::new();
    }
    if forward {
        let mut count = (b.edge + n - a.edge) % n;
        if count == 0 && b.t < a.t {
            count = n;
        }
        (1..=count).filter_map(|s| ring.get((a.edge + s) % n).copied()).collect()
    } else {
        let mut count = (a.edge + n - b.edge) % n;
        if count == 0 && b.t > a.t {
            count = n;
        }
        (0..count).filter_map(|s| ring.get((a.edge + n - s) % n).copied()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::geom::{self, distance_to, inside};
    use crate::design::render::{self, Placement};

    fn filled(kind: Kind, h: Hatch) -> Shape {
        Shape { op: Op::Draw, hatch: Some(h), ..Shape::new(kind, (100.0, 100.0)) }
    }

    fn square(spacing: f64, angle: f64, crosshatch: bool) -> Shape {
        filled(Kind::Rect { w: 20.0, h: 20.0, corner: 0.0 }, Hatch { spacing, angle, crosshatch, outline: true })
    }

    fn ring() -> Shape {
        let mut d = geom::ellipse(40.0, 40.0);
        d.extend(geom::ellipse(20.0, 20.0));
        filled(Kind::Path { d }, Hatch { spacing: 1.0, angle: 0.0, ..Hatch::default() })
    }

    /// The pieces of the strokes that run along the lines at `angle`, each from where the pen
    /// starts it to where it ends it.
    fn runs(strokes: &[Vec<Point>], angle: f64) -> Vec<(Point, Point)> {
        let (dx, dy) = (angle.to_radians().cos(), -angle.to_radians().sin());
        strokes
            .iter()
            .flat_map(|s| s.windows(2).map(|w| (w[0], w[1])))
            .filter(|&(a, b)| {
                let (ex, ey) = (b.0 - a.0, b.1 - a.1);
                let len = ex.hypot(ey);
                len > 1e-6 && (ex * dy - ey * dx).abs() < 1e-6 * len
            })
            .collect()
    }

    /// How far across the lines at `angle` the point is.
    fn across(p: Point, angle: f64) -> f64 {
        let (s, c) = angle.to_radians().sin_cos();
        p.0 * s + p.1 * c
    }

    fn gaps(runs: &[(Point, Point)], angle: f64) -> Vec<f64> {
        let mut at: Vec<f64> = runs.iter().map(|r| across(r.0, angle)).collect();
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        at.windows(2).map(|w| w[1] - w[0]).collect()
    }

    #[test]
    fn lines_stay_inside_and_skip_holes() {
        let s = ring();
        let polys = s.polys();
        let strokes = lines(&s);
        assert!(!strokes.is_empty());
        for stroke in &strokes {
            for w in stroke.windows(2) {
                for f in [0.0, 0.25, 0.5, 0.75, 1.0] {
                    let p = (w[0].0 + (w[1].0 - w[0].0) * f, w[0].1 + (w[1].1 - w[0].1) * f);
                    assert!(inside(&polys, p) || distance_to(&polys, p) < 1e-6, "{p:?} is outside");
                    // At most along the hole's edge, as finely as curves are followed.
                    assert!(geom::dist(p, (100.0, 100.0)) > 10.0 - geom::TOLERANCE_MM, "{p:?} is in the hole");
                }
            }
        }
        // Lines pass either side of the hole, and above and below it.
        let r = runs(&strokes, 0.0);
        assert!(r.iter().any(|(a, b)| a.0.max(b.0) < 90.1 && (a.1 - 100.0).abs() < 1.0));
        assert!(r.iter().any(|(a, b)| a.0.min(b.0) > 109.9 && (a.1 - 100.0).abs() < 1.0));
        assert!(r.iter().any(|(a, b)| a.0.min(b.0) < 90.0 && a.0.max(b.0) > 110.0), "right across, clear of the hole");
        // Letters keep their middles empty too.
        let o = filled(Kind::Text(crate::design::text::Text { size: 40.0, ..crate::design::text::Text::new("O") }), Hatch::default());
        let polys = o.polys();
        let b = o.bounds().unwrap();
        assert!(!inside(&polys, b.center()), "the middle of the O is a hole");
        for stroke in lines(&o) {
            for p in &stroke {
                assert!(geom::dist(*p, b.center()) > 3.0, "{p:?}");
            }
        }
    }

    #[test]
    fn lines_are_the_spacing_apart_at_the_angle() {
        // 20 mm across in 1 mm spacings: 20 lines, half a spacing clear of each side.
        let strokes = lines(&square(1.0, 0.0, false));
        let r = runs(&strokes, 0.0);
        let long: Vec<&(Point, Point)> = r.iter().filter(|(a, b)| geom::dist(*a, *b) > 1.5).collect();
        assert_eq!(long.len(), 20);
        assert!(long.iter().all(|(a, b)| (geom::dist(*a, *b) - 20.0).abs() < 1e-9), "right across");
        let g = gaps(&r, 0.0);
        assert_eq!(g.len(), 19);
        assert!(g.iter().all(|g| (g - 1.0).abs() < 1e-9), "{g:?}");
        let ys: Vec<f64> = long.iter().map(|(a, _)| a.1).collect();
        assert!(ys.iter().any(|y| (y - 90.5).abs() < 1e-9) && ys.iter().any(|y| (y - 109.5).abs() < 1e-9), "{ys:?}");
        // At 30°, still a millimetre apart, measured square to the lines.
        for angle in [30.0, 90.0, 135.0] {
            let strokes = lines(&square(1.0, angle, false));
            let r = runs(&strokes, angle);
            let g = gaps(&r, angle);
            assert!(g.len() >= 19 && g.iter().all(|g| (g - 1.0).abs() < 1e-9), "{angle}: {g:?}");
            let (dx, dy) = (r[0].1.0 - r[0].0.0, r[0].1.1 - r[0].0.1);
            let turned = (-dy).atan2(dx).to_degrees().rem_euclid(180.0);
            assert!((turned - angle.rem_euclid(180.0)).abs() < 1e-6, "{angle}: {turned}");
        }
        // Spacing is kept to what a pen can draw.
        let fine = lines(&square(0.01, 0.0, false));
        assert_eq!(runs(&fine, 0.0).iter().filter(|(a, b)| geom::dist(*a, *b) > 1.0).count(), 100);
    }

    #[test]
    fn crosshatching_adds_a_set_across_the_first() {
        let one = runs(&lines(&square(1.0, 0.0, false)), 0.0).len();
        let both = lines(&square(1.0, 0.0, true));
        assert_eq!(runs(&both, 0.0).iter().filter(|(a, b)| geom::dist(*a, *b) > 1.5).count(), 20);
        assert_eq!(runs(&both, 90.0).iter().filter(|(a, b)| geom::dist(*a, *b) > 1.5).count(), 20);
        assert_eq!(runs(&both, 0.0).len() + runs(&both, 90.0).len(), 2 * one + 2 * (one - 1), "each set and its joins");
        let down: Vec<(Point, Point)> = runs(&both, 90.0).into_iter().filter(|(a, b)| geom::dist(*a, *b) > 1.5).collect();
        let g = gaps(&down, 90.0);
        assert!(g.len() == 19 && g.iter().all(|g| (g - 1.0).abs() < 1e-9), "{g:?}");
    }

    #[test]
    fn lines_go_back_and_forth_joined_along_the_outline() {
        // A circle is one stroke, each line drawn the other way from the last.
        let circle = filled(Kind::Ellipse { w: 30.0, h: 30.0 }, Hatch { spacing: 0.8, angle: 0.0, ..Hatch::default() });
        let strokes = lines(&circle);
        assert_eq!(strokes.len(), 1, "joined into one");
        let r: Vec<(Point, Point)> = runs(&strokes, 0.0).into_iter().filter(|(a, b)| (a.1 - b.1).abs() < 1e-9 && geom::dist(*a, *b) > 2.0).collect();
        assert!(r.len() > 30);
        for w in r.windows(2) {
            assert!((w[0].1.0 - w[0].0.0).signum() != (w[1].1.0 - w[1].0.0).signum(), "{w:?}");
            assert!(w[1].0.1 > w[0].0.1, "down the circle");
        }
        // Round a hole, they go down one side and then the other, still back and forth.
        let strokes = lines(&ring());
        assert!(strokes.len() <= 3, "{} strokes", strokes.len());
        for stroke in &strokes {
            let r: Vec<(Point, Point)> = runs(std::slice::from_ref(stroke), 0.0).into_iter().filter(|(a, b)| (a.1 - b.1).abs() < 1e-9).collect();
            for w in r.windows(2) {
                assert!((w[0].1.0 - w[0].0.0).signum() != (w[1].1.0 - w[1].0.0).signum(), "{w:?}");
            }
        }
        // Where the outline between two lines is long, the pen lifts rather than drawing it.
        let wide = filled(Kind::Rect { w: 40.0, h: 4.0, corner: 0.0 }, Hatch { spacing: 1.0, angle: 5.0, ..Hatch::default() });
        assert!(lines(&wide).len() > 1);
    }

    #[test]
    fn only_shapes_drawn_with_a_pen_are_filled() {
        let mut s = square(1.0, 0.0, false);
        assert!(s.pen_fill().is_some() && s.goes_round());
        s.op = Op::Cut;
        assert!(s.pen_fill().is_none() && lines(&s).is_empty(), "kept, but only for drawing");
        s.op = Op::Draw;
        s.hatch = Some(Hatch { outline: false, ..Hatch::default() });
        assert!(!s.goes_round());
        // A line has no inside: there's nothing to fill, so it's drawn as it is.
        let line = filled(Kind::Line { length: 20.0 }, Hatch { outline: false, ..Hatch::default() });
        assert!(line.pen_fill().is_none() && line.goes_round());
    }

    #[test]
    fn the_job_draws_the_lines_with_the_pen_before_anything_is_cut() {
        use crate::cutter::gpgl::CutSettings;
        use crate::cutter::tools::{ToolKind, Tools};
        use crate::cutter::{DryRunTransport, run_stages};
        use crate::design::cut::{self, Step};
        let mut d = Design::default();
        let card = d.add(Shape::new(Kind::Rect { w: 100.0, h: 80.0, corner: 0.0 }, (100.0, 100.0)));
        let heart = d.add(filled(Kind::Heart { w: 40.0, h: 36.0 }, Hatch { spacing: 1.0, ..Hatch::default() }));
        let fill = lines(d.get(heart).unwrap());
        assert!(!fill.is_empty());
        let steps = cut::steps(&d);
        assert_eq!(steps.iter().map(|(s, _)| *s).collect::<Vec<_>>(), [Step::Draw, Step::Cut]);
        let draw = &steps[0].1;
        assert_eq!(draw.len(), fill.len() + 1, "the lines, then the outline");
        assert!(draw[..fill.len()].iter().all(|p| p.shape == heart && Step::of(p.op) == Some(Step::Draw) && is_fill(&d, p)));
        assert!(draw.last().is_some_and(|p| p.poly.closed && !is_fill(&d, p)));
        assert_eq!(cut::describe(&d), "Draws 1 line and fills 1 shape, then cuts 1 outline");
        let stages = cut::job(&d, &CutSettings::default()).unwrap();
        assert_eq!(stages.iter().map(|s| (s.tool, s.doing.as_str())).collect::<Vec<_>>(), [(ToolKind::Pen, "Drawing"), (ToolKind::Blade, "Cutting")]);
        let drawn = &stages[0].job;
        assert_eq!((drawn.paths.len(), drawn.settings.passes), (fill.len() + 1, 1), "each line once");
        let length = |paths: &[Vec<Point>]| crate::cutpaths::paths_length(paths);
        let outline = d.get(heart).unwrap().polys()[0].length();
        assert!((length(&drawn.paths) - length(&fill) - outline).abs() < 1e-6, "every line, as it is");
        // The Heat Pen draws the very same lines.
        let heat = CutSettings { tools: Tools { other_holder: ToolKind::HeatPen, ..Tools::default() }, ..CutSettings::default() };
        let hot = cut::job(&d, &heat).unwrap();
        assert_eq!(hot[0].tool, ToolKind::HeatPen);
        assert_eq!(hot[0].job.paths, drawn.paths);
        // Only the lines, without the outline.
        d.get_mut(heart).unwrap().hatch = Some(Hatch { spacing: 1.0, outline: false, ..Hatch::default() });
        assert_eq!(cut::describe(&d), "Fills 1 shape with pen lines, then cuts 1 outline");
        let stages = cut::job(&d, &CutSettings::default()).unwrap();
        assert_eq!(stages[0].job.paths.len(), fill.len());
        assert!(stages[0].job.paths.iter().all(|p| p.first() != p.last()), "no loop round it");
        // Sent as the pen's moves and lines, nothing else: the pen lifted between lines.
        let mut t = DryRunTransport::new();
        run_stages(&mut t, &stages, &std::sync::atomic::AtomicBool::new(false), |_| {}).unwrap();
        let sent = String::from_utf8_lossy(&t.sent).into_owned();
        let paths: usize = stages.iter().map(|s| s.job.paths.len()).sum();
        assert_eq!(sent.matches("\u{3}M").count() - sent.matches("\u{3}M0,0\u{3}").count(), paths, "{sent}");
        // Lines alone are something to do.
        d.delete(&[card]);
        assert!(cut::check(&d).is_ok());
        assert_eq!(cut::describe(&d), "Fills 1 shape with pen lines");
    }

    #[test]
    fn designs_without_fills_read_and_save_as_they_did() {
        let old = r#"{"shapes":[{"id":1,"name":"Heart","type":"heart","w":50.0,"h":45.0,"x":60.0,"y":40.0,"colour":[0,0,0],"op":"draw"}]}"#;
        let d: Design = serde_json::from_str(old).unwrap();
        assert_eq!(d.shapes[0].hatch, None);
        assert!(!serde_json::to_string(&d).unwrap().contains("hatch"));
        let mut d = d;
        d.shapes[0].hatch = Some(Hatch::default());
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains(r#""hatch":{"spacing":0.6,"angle":45.0,"outline":true}"#), "{json}");
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back, d);
        let partial: Hatch = serde_json::from_str(r#"{"crosshatch":true}"#).unwrap();
        assert_eq!(partial, Hatch { crosshatch: true, ..Hatch::default() });
    }

    #[test]
    fn the_canvas_shows_the_lines_as_they_are_drawn() {
        let mut d = Design::default();
        let id = d.add(filled(Kind::Rect { w: 20.0, h: 20.0, corner: 0.0 }, Hatch { spacing: 2.0, angle: 0.0, ..Hatch::default() }));
        // Lines 2 mm apart from 91 mm down to 109 mm, drawn at 4 pixels a millimetre.
        let at = Placement { scale: 4.0, origin: (0.0, 0.0) };
        let px = render::render(&d, 500, 500, &at, 2.0).unwrap();
        let alpha = |x: f64, y: f64| px.pixel((x * 4.0) as u32, (y * 4.0) as u32).map_or(0, |p| p.alpha());
        assert!(alpha(100.0, 91.0) > 0 && alpha(100.0, 99.0) > 0 && alpha(100.0, 109.0) > 0);
        assert_eq!(alpha(100.0, 92.0), 0, "between the lines");
        assert!(alpha(90.0, 100.0) > 0, "the outline");
        d.get_mut(id).unwrap().hatch = Some(Hatch { spacing: 2.0, angle: 0.0, outline: false, ..Hatch::default() });
        let px = render::render(&d, 500, 500, &at, 2.0).unwrap();
        let side: Vec<u8> = (4 * 91..4 * 109).map(|y| px.pixel(360, y).map_or(0, |p| p.alpha())).collect();
        assert!(side.contains(&0), "the outline isn't drawn all the way round: only where one line runs on into the next");
        assert!(px.pixel(400, 4 * 91).is_some_and(|p| p.alpha() > 0), "the lines are");
    }
}
