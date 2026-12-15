//! Freehand lines: a stroke drawn with the mouse, hundreds of points with a wobble in them,
//! made into a few smooth curves that stay close to it. Where the stroke turns sharply it
//! keeps a corner; elsewhere the curves meet smoothly. The curves are fitted as in Philip
//! Schneider's "An Algorithm for Automatically Fitting Digitized Curves" (Graphics Gems,
//! 1990): one curve for the whole stretch, split where it strays furthest until every
//! point is close enough.

use super::geom::{self, Point};
use super::points::{Node, Piece, add, dot, scale, sub, unit};

/// Where the stroke turns by more than this (in degrees), over a short way either side, it
/// keeps a corner.
const CORNER_DEGREES: f64 = 60.0;

/// The stroke as smooth curves no further than about `tol` from it (in its units), and a
/// loop when it ends within `close` of where it started. None when there's too little of it.
pub fn fit(stroke: &[Point], tol: f64, close: f64) -> Option<Piece> {
    let tol = tol.max(1e-6);
    // Points closer together than this add only the wobble.
    let mut pts: Vec<Point> = Vec::new();
    for &p in stroke {
        if pts.last().is_none_or(|&q| geom::dist(p, q) >= tol / 4.0) {
            pts.push(p);
        }
    }
    if let (Some(&last), Some(&end)) = (pts.last(), stroke.last())
        && last != end
    {
        pts.push(end);
    }
    let (&first, &last) = (pts.first()?, pts.last()?);
    if pts.len() < 2 {
        return None;
    }
    let long = pts.windows(2).map(|w| if let [a, b] = w { geom::dist(*a, *b) } else { 0.0 }).sum::<f64>();
    let closed = pts.len() > 3 && geom::dist(first, last) <= close && long > 3.0 * close;
    // How far either side of a point the way it's going is measured, past the wobble.
    let reach = 4.0 * tol;
    let curves = if closed {
        // The loop goes back round to its start by itself.
        if geom::dist(first, last) < tol / 4.0 {
            pts.pop();
        }
        fit_loop(&pts, tol, reach)
    } else {
        fit_line(&pts, tol, reach)
    };
    Some(piece(&curves, closed)).filter(Piece::draws)
}

type Cubic = [Point; 4];

/// The point `w` further along the points from `i` (back, when `back`), going round a loop;
/// as far as the points go otherwise.
fn along(pts: &[Point], i: usize, w: f64, back: bool, looped: bool) -> Point {
    let n = pts.len();
    let Some(&start) = pts.get(i) else { return (0.0, 0.0) };
    let mut j = i;
    let mut went = 0.0;
    for _ in 0..n {
        let next = match (back, looped) {
            (false, _) if j + 1 < n => j + 1,
            (false, true) => 0,
            (true, _) if j > 0 => j - 1,
            (true, true) => n - 1,
            _ => break,
        };
        let (Some(&a), Some(&b)) = (pts.get(j), pts.get(next)) else { break };
        went += geom::dist(a, b);
        j = next;
        if went >= w || j == i {
            break;
        }
    }
    pts.get(j).copied().unwrap_or(start)
}

/// The way the stroke goes at point `i`, from a little before it to a little after.
fn heading(pts: &[Point], i: usize, w: f64, looped: bool) -> (Option<Point>, Option<Point>) {
    let p = pts.get(i).copied().unwrap_or_default();
    (unit(sub(p, along(pts, i, w, true, looped))), unit(sub(along(pts, i, w, false, looped), p)))
}

/// Where the stroke keeps corners: the points Ramer–Douglas–Peucker keeps that it turns
/// sharply at.
fn corners(pts: &[Point], tol: f64, reach: f64, looped: bool) -> Vec<usize> {
    let n = pts.len();
    let mut keep = vec![false; n];
    let mut stack = vec![(0, n.saturating_sub(1))];
    if looped && n > 2 {
        // A loop is two lines, out to its far side and back.
        let start = pts.first().copied().unwrap_or_default();
        let off = |i: usize| geom::dist(start, pts.get(i).copied().unwrap_or(start));
        let far = (1..n).max_by(|&a, &b| off(a).total_cmp(&off(b))).unwrap_or(n / 2);
        stack = vec![(0, far), (far, n - 1)];
        for i in [0, far] {
            if let Some(k) = keep.get_mut(i) {
                *k = true;
            }
        }
    }
    while let Some((a, b)) = stack.pop() {
        let (Some(&pa), Some(&pb)) = (pts.get(a), pts.get(b)) else { continue };
        let worst = (a + 1..b).map(|i| (i, geom::segment_distance(pts.get(i).copied().unwrap_or(pa), pa, pb))).max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((i, d)) = worst
            && d > tol
        {
            if let Some(k) = keep.get_mut(i) {
                *k = true;
            }
            stack.push((a, i));
            stack.push((i, b));
        }
    }
    let sharp = CORNER_DEGREES.to_radians().cos();
    (0..n)
        .filter(|&i| keep.get(i).copied().unwrap_or(false) && (looped || (i > 0 && i + 1 < n)))
        .filter(|&i| match heading(pts, i, reach, looped) {
            (Some(a), Some(b)) => dot(a, b) < sharp,
            _ => false,
        })
        .collect()
}

/// A line: curves from end to end, with corners where it turns sharply.
fn fit_line(pts: &[Point], tol: f64, reach: f64) -> Vec<Cubic> {
    let mut cuts = vec![0];
    cuts.extend(corners(pts, 2.0 * tol, reach, false));
    cuts.push(pts.len() - 1);
    let mut out = Vec::new();
    for w in cuts.windows(2) {
        if let [a, b] = *w {
            let part = smoothed(pts.get(a..=b).unwrap_or_default(), reach, false);
            section(&part, None, None, tol, reach, &mut out);
        }
    }
    out
}

/// A loop: smooth all the way round, or from corner to corner.
fn fit_loop(pts: &[Point], tol: f64, reach: f64) -> Vec<Cubic> {
    let n = pts.len();
    let found = corners(pts, 2.0 * tol, reach, true);
    let mut out = Vec::new();
    match found.first() {
        None => {
            // Smooth where it closes too: the way round there, from before to after.
            let pts = smoothed(pts, reach, true);
            let pts = pts.as_slice();
            let (into, from) = heading(pts, 0, reach, true);
            let way = unit(add(into.unwrap_or_default(), from.unwrap_or_default())).or(from);
            let round: Vec<Point> = pts.iter().copied().chain(pts.first().copied()).collect();
            section(&round, way, way.map(|w| scale(w, -1.0)), tol, reach, &mut out);
        }
        Some(&c0) => {
            // From each corner to the next, the last back round to the first.
            let round: Vec<Point> = pts.iter().skip(c0).chain(pts.iter().take(c0 + 1)).copied().collect();
            let mut cuts: Vec<usize> = found.iter().map(|&c| (c + n - c0) % n).collect();
            cuts.sort_unstable();
            cuts.push(n);
            let mut from = 0;
            for c in cuts.into_iter().filter(|&c| c > 0) {
                let part = smoothed(round.get(from..=c).unwrap_or_default(), reach, false);
                section(&part, None, None, tol, reach, &mut out);
                from = c;
            }
        }
    }
    out
}

/// The points with the wobble of the hand taken out: each the average of the points within
/// `w` of it along the way, the nearer counting more. A line's ends stay where they are.
fn smoothed(pts: &[Point], w: f64, looped: bool) -> Vec<Point> {
    let n = pts.len();
    let step = |j: usize, back: bool| match (back, looped) {
        (false, _) if j + 1 < n => Some(j + 1),
        (false, true) => Some(0),
        (true, _) if j > 0 => Some(j - 1),
        (true, true) => Some(n - 1),
        _ => None,
    };
    let mut out = Vec::with_capacity(n);
    for (i, &p) in pts.iter().enumerate() {
        if !looped && (i == 0 || i + 1 == n) {
            out.push(p);
            continue;
        }
        let (mut sum, mut weight) = (p, 1.0);
        for back in [false, true] {
            let (mut j, mut went) = (i, 0.0);
            while let Some(k) = step(j, back).filter(|&k| k != i) {
                let (Some(&a), Some(&b)) = (pts.get(j), pts.get(k)) else { break };
                went += geom::dist(a, b);
                if went >= w {
                    break;
                }
                let f = 1.0 - went / w;
                sum = add(sum, scale(b, f));
                weight += f;
                j = k;
            }
        }
        out.push(scale(sum, 1.0 / weight));
    }
    out
}

/// Fit one stretch, from end to end, leaving its start going `start` and its end coming in
/// from `end` (pointing back along it): the way the stroke goes there when None.
fn section(d: &[Point], start: Option<Point>, end: Option<Point>, tol: f64, reach: f64, out: &mut Vec<Cubic>) {
    let (Some(&first), Some(&last)) = (d.first(), d.last()) else { return };
    if d.len() < 2 {
        return;
    }
    let chord = unit(sub(last, first)).unwrap_or((1.0, 0.0));
    let t1 = start.or_else(|| unit(sub(along(d, 0, reach, false, false), first))).unwrap_or(chord);
    let t2 = end.or_else(|| unit(sub(along(d, d.len() - 1, reach, true, false), last))).unwrap_or(scale(chord, -1.0));
    cubics(d, t1, t2, tol, out);
}

fn bezier(c: &Cubic, t: f64) -> Point {
    let [p0, p1, p2, p3] = *c;
    let s = 1.0 - t;
    add(add(scale(p0, s * s * s), scale(p1, 3.0 * s * s * t)), add(scale(p2, 3.0 * s * t * t), scale(p3, t * t * t)))
}

/// Curves through the points, splitting where one strays furthest until each is within
/// `tol`. `t1` is the way out of the first point; `t2` points back into the last.
fn cubics(d: &[Point], t1: Point, t2: Point, tol: f64, out: &mut Vec<Cubic>) {
    // Stretches still to fit, the first on top: (from, to, way out, way back in).
    let mut todo = vec![(0, d.len().saturating_sub(1), t1, t2)];
    while let Some((a, b, t1, t2)) = todo.pop() {
        let Some(part) = d.get(a..=b) else { continue };
        match one_curve(part, t1, t2, tol) {
            Ok(c) => out.push(c),
            // Two curves, meeting smoothly where it strayed furthest.
            Err((split, back)) => {
                todo.push((a + split, b, scale(back, -1.0), t2));
                todo.push((a, a + split, t1, back));
            }
        }
    }
}

/// One curve within `tol` of the points; or, when there isn't one, the point to split them
/// at and the way back from it.
fn one_curve(d: &[Point], t1: Point, t2: Point, tol: f64) -> Result<Cubic, (usize, Point)> {
    let (first, last) = (d.first().copied().unwrap_or_default(), d.last().copied().unwrap_or_default());
    if d.len() <= 2 {
        let l = geom::dist(first, last) / 3.0;
        return Ok([first, add(first, scale(t1, l)), add(last, scale(t2, l)), last]);
    }
    let mut u = chord_lengths(d);
    let mut c = best_curve(d, &u, t1, t2);
    let (mut err, mut split) = worst(d, &c, &u);
    // Close: the points may only be matched to the wrong places along the curve.
    let mut tries = if err <= 4.0 * tol { 4 } else { 0 };
    while err > tol && tries > 0 {
        u = d.iter().zip(&u).map(|(&p, &t)| closer(&c, p, t)).collect();
        c = best_curve(d, &u, t1, t2);
        (err, split) = worst(d, &c, &u);
        tries -= 1;
    }
    if err <= tol {
        return Ok(c);
    }
    let at = |i: usize| d.get(i).copied().unwrap_or_default();
    let (before, here, after) = (at(split - 1), at(split), at(split + 1));
    let back = unit(add(sub(before, here), sub(here, after))).or_else(|| unit(sub(before, here))).unwrap_or(t2);
    Err((split, back))
}

/// How far along (0–1) each point is, by the distance between them.
fn chord_lengths(d: &[Point]) -> Vec<f64> {
    let mut u = vec![0.0];
    let mut total = 0.0;
    for w in d.windows(2) {
        if let [a, b] = w {
            total += geom::dist(*a, *b);
        }
        u.push(total);
    }
    let n = (d.len().max(2) - 1) as f64;
    u.iter().enumerate().map(|(i, &x)| if total > 0.0 { x / total } else { i as f64 / n }).collect()
}

/// The curve from the first point to the last, leaving and arriving the ways given, that
/// passes closest to the points (least squares, for how long its handles are).
fn best_curve(d: &[Point], u: &[f64], t1: Point, t2: Point) -> Cubic {
    let (first, last) = (d.first().copied().unwrap_or_default(), d.last().copied().unwrap_or_default());
    let (mut c00, mut c01, mut c11, mut x0, mut x1) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (&p, &t) in d.iter().zip(u) {
        let s = 1.0 - t;
        let (b0, b1, b2, b3) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
        let (a1, a2) = (scale(t1, b1), scale(t2, b2));
        c00 += dot(a1, a1);
        c01 += dot(a1, a2);
        c11 += dot(a2, a2);
        let rest = sub(p, add(scale(first, b0 + b1), scale(last, b2 + b3)));
        x0 += dot(a1, rest);
        x1 += dot(a2, rest);
    }
    let det = c00 * c11 - c01 * c01;
    let (mut l1, mut l2) = if det.abs() > 1e-12 { ((x0 * c11 - x1 * c01) / det, (c00 * x1 - c01 * x0) / det) } else { (0.0, 0.0) };
    let chord = geom::dist(first, last);
    // Handles that point backwards, or have no length, make a poor curve: a third of the way
    // does better.
    if l1 < 1e-6 * chord || l2 < 1e-6 * chord {
        (l1, l2) = (chord / 3.0, chord / 3.0);
    }
    [first, add(first, scale(t1, l1)), add(last, scale(t2, l2)), last]
}

/// The furthest a point is from where it's matched on the curve, and which point.
fn worst(d: &[Point], c: &Cubic, u: &[f64]) -> (f64, usize) {
    let mut out = (0.0, d.len() / 2);
    for (i, (&p, &t)) in d.iter().zip(u).enumerate().skip(1).take(d.len().saturating_sub(2)) {
        let e = geom::dist(bezier(c, t), p);
        if e >= out.0 {
            out = (e, i);
        }
    }
    out
}

/// A better place along the curve for `p` than `t`, a step of Newton's method closer.
fn closer(c: &Cubic, p: Point, t: f64) -> f64 {
    let [p0, p1, p2, p3] = *c;
    let s = 1.0 - t;
    let q = bezier(c, t);
    let (d0, d1, d2) = (scale(sub(p1, p0), 3.0), scale(sub(p2, p1), 3.0), scale(sub(p3, p2), 3.0));
    let q1 = add(add(scale(d0, s * s), scale(d1, 2.0 * s * t)), scale(d2, t * t));
    let q2 = add(scale(sub(d1, d0), 2.0 * s), scale(sub(d2, d1), 2.0 * t));
    let off = sub(q, p);
    let den = dot(q1, q1) + dot(off, q2);
    if den.abs() < 1e-12 { t } else { (t - dot(off, q1) / den).clamp(0.0, 1.0) }
}

/// The curves as a piece of outline, each point a corner or smooth as the curves meet.
fn piece(curves: &[Cubic], closed: bool) -> Piece {
    let mut nodes: Vec<Node> = Vec::new();
    for &[p0, c1, c2, p3] in curves {
        match nodes.last_mut() {
            Some(n) => n.after = Some(c1),
            None => nodes.push(Node { after: Some(c1), ..Node::corner(p0) }),
        }
        nodes.push(Node { before: Some(c2), ..Node::corner(p3) });
    }
    if closed
        && nodes.len() > 1
        && let Some(end) = nodes.pop()
        && let Some(start) = nodes.first_mut()
    {
        start.before = end.before;
    }
    for n in &mut nodes {
        n.smooth = n.in_line();
    }
    Piece { nodes, closed }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::geom::{El, Poly, flatten};

    /// How far the fitted outline strays from the stroke, either way.
    fn strays(stroke: &[Point], fitted: &[El], closed: bool) -> (f64, f64) {
        let line = vec![Poly { pts: stroke.to_vec(), closed }];
        let drawn = flatten(fitted, 0.005);
        let to_curve = stroke.iter().map(|&p| geom::distance_to(&drawn, p)).fold(0.0, f64::max);
        let to_stroke = drawn.iter().flat_map(|p| p.pts.iter()).map(|&p| geom::distance_to(&line, p)).fold(0.0, f64::max);
        (to_curve, to_stroke)
    }

    /// A wobbly hand: up to `amount` off, in a pattern that doesn't repeat soon.
    fn wobble(i: usize, amount: f64) -> Point {
        let x = i as f64;
        (amount * (x * 1.7).sin() * (x * 0.31).cos(), amount * (x * 2.3).cos() * (x * 0.17).sin())
    }

    #[test]
    fn a_stroke_becomes_a_few_curves_close_to_it() {
        // A wave 100 mm long, a point every half a millimetre, wobbling by 0.1 mm.
        let stroke: Vec<Point> = (0..=200)
            .map(|i| {
                let x = i as f64 * 0.5;
                add((x, 15.0 * (x / 12.0).sin()), wobble(i, 0.1))
            })
            .collect();
        let tol = 0.4;
        let piece = fit(&stroke, tol, 3.0).unwrap();
        assert!(!piece.closed);
        assert!(piece.nodes.len() <= 12, "{} points", piece.nodes.len());
        let (to_curve, to_stroke) = strays(&stroke, &piece.to_els(), false);
        assert!(to_curve <= tol + 0.01, "{to_curve}");
        assert!(to_stroke <= tol + 0.2, "{to_stroke}");
        // It goes from the first point to the last, smoothly through the rest.
        assert_eq!(piece.nodes.first().map(|n| n.at), stroke.first().copied());
        assert_eq!(piece.nodes.last().map(|n| n.at), stroke.last().copied());
        assert!(piece.nodes.iter().skip(1).take(piece.nodes.len() - 2).all(|n| n.smooth));
    }

    #[test]
    fn a_stroke_that_ends_where_it_started_is_a_loop() {
        // Round a circle of radius 30, ending 2 mm short of the start.
        let stroke: Vec<Point> = (0..=355).map(|d| f64::from(d).to_radians()).map(|a| (30.0 * a.cos(), 30.0 * a.sin())).collect();
        let tol = 0.3;
        let piece = fit(&stroke, tol, 4.0).unwrap();
        assert!(piece.closed);
        assert!(piece.nodes.len() <= 8 && piece.nodes.iter().all(|n| n.smooth), "{:?}", piece.nodes);
        let path = piece.to_els();
        assert_eq!(path.last(), Some(&El::Close));
        for p in flatten(&path, 0.01).iter().flat_map(|p| p.pts.iter()) {
            assert!((p.0.hypot(p.1) - 30.0).abs() < 0.5, "{p:?}");
        }
        // Not closed when it ends further off.
        assert!(!fit(&stroke, tol, 1.0).unwrap().closed);
    }

    #[test]
    fn sharp_turns_stay_corners() {
        // Round a triangle, by hand.
        let corners = [(0.0, 0.0), (60.0, 0.0), (30.0, 50.0), (0.0, 0.0)];
        let mut stroke = Vec::new();
        for w in corners.windows(2) {
            let (a, b) = (w[0], w[1]);
            for i in 0..100 {
                let t = f64::from(i) / 100.0;
                stroke.push(add((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t), wobble(stroke.len(), 0.05)));
            }
        }
        stroke.push((0.5, 0.3));
        let tol = 0.4;
        let piece = fit(&stroke, tol, 3.0).unwrap();
        assert!(piece.closed);
        for c in &corners[..3] {
            let n = piece.nodes.iter().find(|n| geom::dist(n.at, *c) < 1.5);
            assert!(n.is_some_and(|n| !n.smooth), "no corner at {c:?}: {:?}", piece.nodes);
        }
        assert!(piece.nodes.len() <= 9, "{} points", piece.nodes.len());
        let (to_curve, _) = strays(&stroke, &piece.to_els(), true);
        assert!(to_curve <= tol + 0.01, "{to_curve}");
        // Too little to draw.
        assert!(fit(&[(1.0, 1.0)], tol, 3.0).is_none());
    }
}
