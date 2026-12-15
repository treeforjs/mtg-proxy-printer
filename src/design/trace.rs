//! Outlines traced from pixels: shapes filled in, perhaps grown wider, as a picture fine
//! enough for a blade, then followed round where the picture is half covered. Working out
//! the outline round several overlapping curves exactly is a lot of geometry; a picture at
//! a twelfth of a millimetre a pixel gets within a hair of it, and growing a shape is only
//! a thicker pen round its edge.

use std::collections::BTreeMap;

use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Pixmap, Stroke, Transform};

use super::Shape;
use super::geom::{self, Point, Poly};
use super::render::{self, Placement};

/// Pixels to the millimetre when there's room: finer than the blade can follow.
const PX_PER_MM: f64 = 12.0;
/// The most pixels across or down, so a whole mat of shapes stays quick to trace.
const MAX_PX: f64 = 3000.0;

/// The shapes with an inside, filled, and grown by `grow` millimetres all round, as a
/// picture: coverage in its alpha. Lines have no inside, so they're left out.
pub fn mask(shapes: &[&Shape], grow: f64) -> Option<(Pixmap, Placement)> {
    let closed: Vec<&Shape> = shapes.iter().copied().filter(|s| s.is_closed()).collect();
    let b = geom::union_all(closed.iter().filter_map(|s| s.bounds()))?.expand(grow.max(0.0) + 0.5);
    let scale = PX_PER_MM.min(MAX_PX / b.w().max(b.h()).max(1e-9));
    let at = Placement { scale, origin: (-b.x0 * scale, -b.y0 * scale) };
    let (w, h) = ((b.w() * scale).ceil() as u32 + 1, (b.h() * scale).ceil() as u32 + 1);
    let mut pixmap = Pixmap::new(w, h)?;
    let mut paint = Paint::default();
    paint.set_color_rgba8(0, 0, 0, 255);
    paint.anti_alias = true;
    let pen = Stroke { width: (2.0 * grow * scale) as f32, line_join: LineJoin::Round, line_cap: LineCap::Round, ..Stroke::default() };
    for s in closed {
        let Some(path) = render::skia_path(&s.world(), &at.matrix()) else { continue };
        let rule = if matches!(s.kind, super::Kind::Text(_)) { FillRule::Winding } else { FillRule::EvenOdd };
        pixmap.fill_path(&path, &paint, rule, Transform::identity(), None);
        if grow > 0.0 {
            pixmap.stroke_path(&path, &paint, &pen, Transform::identity(), None);
        }
    }
    Some((pixmap, at))
}

/// The outline round the shapes (grown by `grow`), traced from a picture of them: each
/// piece's outside, and each hole right through it. Specks smaller than a pixel or two
/// are left out.
pub fn outline(shapes: &[&Shape], grow: f64) -> Vec<Poly> {
    let Some((pixmap, at)) = mask(shapes, grow) else { return Vec::new() };
    let px = 1.0 / at.scale;
    trace(&pixmap, &at, (px / 2.0).max(0.01), (2.0 * px) * (2.0 * px))
}

/// One sample of the picture: how covered the middle of pixel (x, y) is, 0 to 1. Outside the
/// picture nothing is, so every outline closes.
fn sample(pixmap: &Pixmap, x: i64, y: i64) -> f64 {
    if x < 0 || y < 0 {
        return 0.0;
    }
    pixmap.pixel(x as u32, y as u32).map_or(0.0, |p| f64::from(p.alpha()) / 255.0)
}

/// An edge between two neighbouring samples, the one with the smaller x (across) or y
/// (down) named.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Edge {
    Across(i64, i64),
    Down(i64, i64),
}

impl Edge {
    fn ends(self) -> ((i64, i64), (i64, i64)) {
        match self {
            Edge::Across(x, y) => ((x, y), (x + 1, y)),
            Edge::Down(x, y) => ((x, y), (x, y + 1)),
        }
    }
}

/// Where the picture is half covered along the edge, in pixels.
fn crossing(pixmap: &Pixmap, e: Edge) -> Point {
    let ((x0, y0), (x1, y1)) = e.ends();
    let (a, b) = (sample(pixmap, x0, y0), sample(pixmap, x1, y1));
    let t = if (b - a).abs() < 1e-12 { 0.5 } else { ((0.5 - a) / (b - a)).clamp(0.0, 1.0) };
    let lerp = |p: i64, q: i64| p as f64 + 0.5 + t * (q - p) as f64;
    (lerp(x0, x1), lerp(y0, y1))
}

/// The loops where the picture is half covered (marching squares), in millimetres through
/// `at`, simplified to within `tolerance` and without loops smaller than `min_area`.
/// Outsides go clockwise on the mat and holes the other way.
pub fn trace(pixmap: &Pixmap, at: &Placement, tolerance: f64, min_area: f64) -> Vec<Poly> {
    let (w, h) = (i64::from(pixmap.width()), i64::from(pixmap.height()));
    let inside = |x: i64, y: i64| sample(pixmap, x, y) >= 0.5;
    // Each piece of outline crosses a square of four samples from one edge to another, with
    // the inside on the same hand every time; so the pieces join end to end into loops. In
    // order, so each loop starts at the same place every time it's traced.
    let mut next: BTreeMap<Edge, Edge> = BTreeMap::new();
    for y in -1..h {
        for x in -1..w {
            // The corners clockwise from the top left, and the edges after each.
            let corners = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)];
            let ins = corners.map(|(cx, cy)| inside(cx, cy));
            if ins.iter().all(|&i| i) || ins.iter().all(|&i| !i) {
                continue;
            }
            let edges = [Edge::Across(x, y), Edge::Down(x + 1, y), Edge::Across(x, y + 1), Edge::Down(x, y)];
            // Going round, out of the inside and into it.
            let mut outs = Vec::with_capacity(2);
            let mut intos = Vec::with_capacity(2);
            for (k, e) in edges.iter().enumerate() {
                let (here, there) = (ins.get(k).copied().unwrap_or(false), ins.get((k + 1) % 4).copied().unwrap_or(false));
                if here && !there {
                    outs.push((k, *e));
                } else if !here && there {
                    intos.push((k, *e));
                }
            }
            // Where two corners across from each other are in, the middle decides whether
            // they're joined through it.
            let middle = corners.iter().map(|&(cx, cy)| sample(pixmap, cx, cy)).sum::<f64>() / 4.0 >= 0.5;
            for &(k, out) in &outs {
                let into = if middle { intos.iter().min_by_key(|(j, _)| (j + 4 - k) % 4) } else { intos.iter().min_by_key(|(j, _)| (k + 4 - j) % 4) };
                if let Some(&(_, into)) = into {
                    next.insert(out, into);
                }
            }
        }
    }
    let to_mm = |(px, py): Point| ((px - at.origin.0) / at.scale, (py - at.origin.1) / at.scale);
    let mut loops = Vec::new();
    while let Some((&start, _)) = next.first_key_value() {
        let mut pts = Vec::new();
        let mut e = start;
        while let Some(n) = next.remove(&e) {
            pts.push(to_mm(crossing(pixmap, e)));
            e = n;
        }
        if pts.len() < 3 {
            continue;
        }
        let pts = simplify_loop(&pts, tolerance);
        if pts.len() >= 3 && area(&pts).abs() >= min_area {
            loops.push(Poly::closed(pts));
        }
    }
    // Biggest first, so the same picture always traces the same way.
    loops.sort_by(|a, b| area(&b.pts).abs().total_cmp(&area(&a.pts).abs()));
    loops
}

/// The area inside a loop, positive when it goes clockwise on the mat (y down).
pub fn area(pts: &[Point]) -> f64 {
    let n = pts.len();
    (0..n).filter_map(|i| Some((pts.get(i)?, pts.get((i + 1) % n)?))).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum::<f64>() / 2.0
}

/// Fewer points, none of the outline moving more than `tolerance` (Douglas–Peucker): the
/// loop split at its first point and the point farthest from it, each half simplified.
fn simplify_loop(pts: &[Point], tolerance: f64) -> Vec<Point> {
    let Some(&first) = pts.first() else { return Vec::new() };
    let far = (0..pts.len())
        .max_by(|&a, &b| geom::dist(first, pts.get(a).copied().unwrap_or(first)).total_cmp(&geom::dist(first, pts.get(b).copied().unwrap_or(first))));
    let Some(far) = far.filter(|&f| f > 0) else { return pts.to_vec() };
    let (Some(a), Some(b)) = (pts.get(..=far), pts.get(far..)) else { return pts.to_vec() };
    let mut back: Vec<Point> = b.to_vec();
    back.push(first);
    let mut out = simplify(a, tolerance);
    out.pop();
    out.extend(simplify(&back, tolerance));
    out.pop();
    out
}

/// Douglas–Peucker on an open run of points, keeping both ends.
fn simplify(pts: &[Point], tolerance: f64) -> Vec<Point> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![false; n];
    if let Some(k) = keep.first_mut() {
        *k = true;
    }
    if let Some(k) = keep.last_mut() {
        *k = true;
    }
    let mut stack = vec![(0, n - 1)];
    while let Some((i, j)) = stack.pop() {
        let (Some(&a), Some(&b)) = (pts.get(i), pts.get(j)) else { continue };
        let worst = (i + 1..j).map(|k| (k, pts.get(k).map_or(0.0, |&p| geom::segment_distance(p, a, b)))).max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((k, d)) = worst
            && d > tolerance
        {
            if let Some(f) = keep.get_mut(k) {
                *f = true;
            }
            stack.push((i, k));
            stack.push((k, j));
        }
    }
    pts.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::Kind;
    use crate::design::geom::Bounds;

    fn bounds(polys: &[Poly]) -> Option<Bounds> {
        Bounds::of_polys(polys)
    }

    fn square(at: Point, size: f64) -> Shape {
        Shape::new(Kind::Rect { w: size, h: size, corner: 0.0 }, at)
    }

    #[test]
    fn a_square_traces_as_its_four_corners() {
        let s = square((20.0, 30.0), 10.0);
        let loops = outline(&[&s], 0.0);
        assert_eq!(loops.len(), 1);
        let p = &loops[0];
        assert!(p.closed);
        assert!(p.pts.len() <= 8, "simplified to about its corners: {:?}", p.pts);
        let b = bounds(&loops).unwrap();
        for (got, want) in [(b.x0, 15.0), (b.y0, 25.0), (b.x1, 25.0), (b.y1, 35.0)] {
            assert!((got - want).abs() < 0.1, "{b:?}");
        }
        assert!((area(&p.pts) - 100.0).abs() < 2.0, "clockwise, about 100 mm²: {}", area(&p.pts));
    }

    #[test]
    fn overlapping_shapes_trace_as_one_outline_round_both() {
        let a = square((20.0, 20.0), 10.0);
        let b = Shape::new(Kind::Ellipse { w: 10.0, h: 10.0 }, (25.0, 25.0));
        let loops = outline(&[&a, &b], 0.0);
        assert_eq!(loops.len(), 1, "one piece");
        let want = 100.0 + std::f64::consts::PI * 25.0 * 0.75;
        assert!((area(&loops[0].pts) - want).abs() < 2.0, "{} vs {want}", area(&loops[0].pts));
        // Apart, they're two.
        let far = Shape::new(Kind::Ellipse { w: 10.0, h: 10.0 }, (60.0, 20.0));
        assert_eq!(outline(&[&a, &far], 0.0).len(), 2);
    }

    #[test]
    fn a_hole_right_through_traces_the_other_way_round() {
        let mut ring = geom::ellipse(40.0, 40.0);
        ring.extend(geom::ellipse(20.0, 20.0));
        let s = Shape::new(Kind::Path { d: ring }, (50.0, 50.0));
        let loops = outline(&[&s], 0.0);
        assert_eq!(loops.len(), 2);
        let (outer, hole) = (area(&loops[0].pts), area(&loops[1].pts));
        assert!(outer > 0.0 && hole < 0.0, "{outer} {hole}");
        assert!((outer - std::f64::consts::PI * 400.0).abs() < 4.0, "{outer}");
        assert!((hole + std::f64::consts::PI * 100.0).abs() < 3.0, "{hole}");
        for p in &loops[1].pts {
            assert!((geom::dist(*p, (50.0, 50.0)) - 10.0).abs() < 0.1, "on the hole's edge: {p:?}");
        }
    }

    #[test]
    fn growing_a_shape_moves_its_outline_out_and_rounds_its_corners() {
        let s = square((50.0, 50.0), 20.0);
        let loops = outline(&[&s], 3.0);
        assert_eq!(loops.len(), 1);
        let b = bounds(&loops).unwrap();
        assert!((b.x0 - 37.0).abs() < 0.1 && (b.y1 - 63.0).abs() < 0.1, "{b:?}");
        // Round corners: 3 mm from the square's corner, not the box's.
        for p in &loops[0].pts {
            let (dx, dy) = ((p.0 - 50.0).abs() - 10.0, (p.1 - 50.0).abs() - 10.0);
            let d = if dx > 0.0 && dy > 0.0 { dx.hypot(dy) } else { dx.max(dy) };
            assert!((d - 3.0).abs() < 0.1, "{p:?} is {d} from the square");
        }
        // Grown enough, two shapes become one.
        let other = square((75.0, 50.0), 20.0);
        assert_eq!(outline(&[&s, &other], 0.0).len(), 2);
        assert_eq!(outline(&[&s, &other], 3.0).len(), 1);
    }

    #[test]
    fn a_shape_traces_the_same_every_time() {
        // Copies of a sticker share their border, however often it's traced again.
        let s = Shape::new(Kind::Star { w: 30.0, h: 30.0, points: 5, inner: 0.5 }, (40.0, 40.0));
        let first = outline(&[&s], 2.5);
        for _ in 0..5 {
            assert_eq!(outline(&[&s], 2.5), first);
        }
    }

    #[test]
    fn lines_and_nothing_trace_as_nothing() {
        let line = Shape::new(Kind::Line { length: 20.0 }, (10.0, 10.0));
        assert!(outline(&[&line], 0.0).is_empty());
        assert!(outline(&[], 2.0).is_empty());
    }

    #[test]
    fn a_whole_mat_of_shapes_stays_within_the_pixels_allowed() {
        let a = square((5.0, 5.0), 10.0);
        let b = square((600.0, 300.0), 10.0);
        let (pixmap, at) = mask(&[&a, &b], 0.0).unwrap();
        assert!(pixmap.width() <= MAX_PX as u32 + 2 && at.scale < PX_PER_MM);
        assert_eq!(outline(&[&a, &b], 0.0).len(), 2);
    }
}
