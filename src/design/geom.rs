//! Outlines for designs: lines and curves in millimetres, moved and turned, and flattened to
//! points for drawing and cutting. Saved as SVG path data, which reads and writes the same.

use std::f64::consts::PI;
use std::fmt::Write as _;

pub type Point = (f64, f64);

/// How far flattened curves may stray from the true curve, in millimetres: well under what
/// a blade can follow.
pub const TOLERANCE_MM: f64 = 0.02;

/// One step of an outline. Curves are Bézier curves, as in SVG.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum El {
    Move(Point),
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
    Close,
}

/// A piece of a flattened outline: a loop, or a line with two ends.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Poly {
    pub pts: Vec<Point>,
    pub closed: bool,
}

impl Poly {
    pub fn closed(pts: Vec<Point>) -> Self {
        Self { pts, closed: true }
    }

    pub fn open(pts: Vec<Point>) -> Self {
        Self { pts, closed: false }
    }

    /// The points as they're cut: a loop comes back to where it started.
    pub fn cut_points(&self) -> Vec<Point> {
        let mut pts = self.pts.clone();
        if self.closed
            && let (Some(&first), Some(&last)) = (pts.first(), pts.last())
            && first != last
        {
            pts.push(first);
        }
        pts
    }

    pub fn length(&self) -> f64 {
        self.cut_points().windows(2).map(|w| if let [a, b] = w { dist(*a, *b) } else { 0.0 }).sum()
    }

    /// Each side of the loop, the last back to the first.
    pub fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        self.pts.iter().copied().zip(self.pts.iter().copied().cycle().skip(1))
    }

    /// Twice the signed area: positive when the loop runs clockwise on screen (y down).
    pub fn area2(&self) -> f64 {
        self.edges().map(|((x0, y0), (x1, y1))| x0 * y1 - x1 * y0).sum()
    }
}

/// An affine transform `[a, b, c, d, e, f]`, as in SVG: x' = a·x + c·y + e, y' = b·x + d·y + f.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine(pub [f64; 6]);

impl Default for Affine {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Affine {
    pub const IDENTITY: Affine = Affine([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    pub fn translate(x: f64, y: f64) -> Self {
        Affine([1.0, 0.0, 0.0, 1.0, x, y])
    }

    pub fn scale(sx: f64, sy: f64) -> Self {
        Affine([sx, 0.0, 0.0, sy, 0.0, 0.0])
    }

    /// Turn clockwise on screen (y down) by `degrees`.
    pub fn rotate(degrees: f64) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        Affine([c, s, -s, c, 0.0, 0.0])
    }

    /// This transform, then `next`.
    pub fn then(&self, next: &Affine) -> Affine {
        let [a, b, c, d, e, f] = self.0;
        let [na, nb, nc, nd, ne, nf] = next.0;
        Affine([na * a + nc * b, nb * a + nd * b, na * c + nc * d, nb * c + nd * d, na * e + nc * f + ne, nb * e + nd * f + nf])
    }

    pub fn apply(&self, (x, y): Point) -> Point {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }

    /// The transform that undoes this one, if it can be undone.
    pub fn invert(&self) -> Option<Affine> {
        let [a, b, c, d, e, f] = self.0;
        let det = a * d - b * c;
        if det.abs() < 1e-12 {
            return None;
        }
        let (ia, ib, ic, id) = (d / det, -b / det, -c / det, a / det);
        Some(Affine([ia, ib, ic, id, -(ia * e + ic * f), -(ib * e + id * f)]))
    }

    /// How much longer lines get, on average: to keep tolerances in millimetres.
    pub fn scale_factor(&self) -> f64 {
        let [a, b, c, d, _, _] = self.0;
        (a * d - b * c).abs().sqrt()
    }
}

pub fn dist(a: Point, b: Point) -> f64 {
    (b.0 - a.0).hypot(b.1 - a.1)
}

pub fn transform(path: &[El], m: &Affine) -> Vec<El> {
    path.iter()
        .map(|el| match *el {
            El::Move(p) => El::Move(m.apply(p)),
            El::Line(p) => El::Line(m.apply(p)),
            El::Quad(c, p) => El::Quad(m.apply(c), m.apply(p)),
            El::Cubic(c1, c2, p) => El::Cubic(m.apply(c1), m.apply(c2), m.apply(p)),
            El::Close => El::Close,
        })
        .collect()
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// Segments enough for a curve whose control points bend by `bend` to stay within `tol`.
fn segments(bend: f64, tol: f64) -> usize {
    ((bend / tol).sqrt().ceil() as usize).clamp(1, 1000)
}

/// The outline as points, each curve split into lines no further than `tol` from it.
pub fn flatten(path: &[El], tol: f64) -> Vec<Poly> {
    let tol = tol.max(1e-6);
    let mut out = Vec::new();
    let mut cur: Vec<Point> = Vec::new();
    let mut start = (0.0, 0.0);
    let mut at = (0.0, 0.0);
    let finish = |cur: &mut Vec<Point>, closed: bool, out: &mut Vec<Poly>| {
        let mut pts = std::mem::take(cur);
        if closed && pts.len() > 1 && pts.first() == pts.last() {
            pts.pop();
        }
        if pts.len() > 1 {
            out.push(Poly { pts, closed });
        }
    };
    for el in path {
        match *el {
            El::Move(p) => {
                finish(&mut cur, false, &mut out);
                cur.push(p);
                (start, at) = (p, p);
            }
            El::Line(p) => {
                if cur.is_empty() {
                    cur.push(at);
                }
                cur.push(p);
                at = p;
            }
            El::Quad(c, p) => {
                if cur.is_empty() {
                    cur.push(at);
                }
                let bend = dist((0.0, 0.0), (at.0 - 2.0 * c.0 + p.0, at.1 - 2.0 * c.1 + p.1));
                let n = segments(bend / 4.0, tol);
                for i in 1..=n {
                    let t = i as f64 / n as f64;
                    cur.push(lerp(lerp(at, c, t), lerp(c, p, t), t));
                }
                at = p;
            }
            El::Cubic(c1, c2, p) => {
                if cur.is_empty() {
                    cur.push(at);
                }
                let b1 = dist((0.0, 0.0), (at.0 - 2.0 * c1.0 + c2.0, at.1 - 2.0 * c1.1 + c2.1));
                let b2 = dist((0.0, 0.0), (c1.0 - 2.0 * c2.0 + p.0, c1.1 - 2.0 * c2.1 + p.1));
                let n = segments(b1.max(b2) * 0.75, tol);
                for i in 1..=n {
                    let t = i as f64 / n as f64;
                    let (a, b, c) = (lerp(at, c1, t), lerp(c1, c2, t), lerp(c2, p, t));
                    cur.push(lerp(lerp(a, b, t), lerp(b, c, t), t));
                }
                at = p;
            }
            El::Close => {
                finish(&mut cur, true, &mut out);
                at = start;
            }
        }
    }
    finish(&mut cur, false, &mut out);
    out
}

/// Polylines back into an outline of straight lines.
pub fn from_polys(polys: &[Poly]) -> Vec<El> {
    let mut out = Vec::new();
    for p in polys {
        let mut it = p.pts.iter();
        let Some(&first) = it.next() else { continue };
        out.push(El::Move(first));
        out.extend(it.map(|&q| El::Line(q)));
        if p.closed {
            out.push(El::Close);
        }
    }
    out
}

/// An axis-aligned box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Bounds {
    pub fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        Self { x0: x0.min(x1), y0: y0.min(y1), x1: x0.max(x1), y1: y0.max(y1) }
    }

    pub fn of_points<'a>(pts: impl IntoIterator<Item = &'a Point>) -> Option<Self> {
        let mut it = pts.into_iter();
        let &(x, y) = it.next()?;
        let mut b = Bounds { x0: x, y0: y, x1: x, y1: y };
        for &(x, y) in it {
            b.x0 = b.x0.min(x);
            b.y0 = b.y0.min(y);
            b.x1 = b.x1.max(x);
            b.y1 = b.y1.max(y);
        }
        Some(b)
    }

    pub fn of_polys(polys: &[Poly]) -> Option<Self> {
        Self::of_points(polys.iter().flat_map(|p| p.pts.iter()))
    }

    pub fn w(&self) -> f64 {
        self.x1 - self.x0
    }

    pub fn h(&self) -> f64 {
        self.y1 - self.y0
    }

    pub fn center(&self) -> Point {
        ((self.x0 + self.x1) / 2.0, (self.y0 + self.y1) / 2.0)
    }

    pub fn union(&self, o: &Bounds) -> Bounds {
        Bounds { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }

    pub fn contains(&self, (x, y): Point) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }

    pub fn contains_bounds(&self, o: &Bounds) -> bool {
        o.x0 >= self.x0 && o.x1 <= self.x1 && o.y0 >= self.y0 && o.y1 <= self.y1
    }

    pub fn intersects(&self, o: &Bounds) -> bool {
        self.x0 <= o.x1 && o.x0 <= self.x1 && self.y0 <= o.y1 && o.y0 <= self.y1
    }

    pub fn expand(&self, d: f64) -> Bounds {
        Bounds { x0: self.x0 - d, y0: self.y0 - d, x1: self.x1 + d, y1: self.y1 + d }
    }
}

pub fn union_all(bounds: impl IntoIterator<Item = Bounds>) -> Option<Bounds> {
    bounds.into_iter().reduce(|a, b| a.union(&b))
}

/// Whether the point is inside the loops, counting crossings (even-odd, as holes are drawn).
pub fn inside(polys: &[Poly], (x, y): Point) -> bool {
    let mut odd = false;
    for p in polys.iter().filter(|p| p.closed) {
        for ((x0, y0), (x1, y1)) in p.edges() {
            if (y0 > y) != (y1 > y) && x < x0 + (y - y0) / (y1 - y0) * (x1 - x0) {
                odd = !odd;
            }
        }
    }
    odd
}

/// The shortest distance from the point to the lines.
pub fn distance_to(polys: &[Poly], p: Point) -> f64 {
    let mut best = f64::INFINITY;
    for poly in polys {
        for w in poly.cut_points().windows(2) {
            if let [a, b] = w {
                best = best.min(segment_distance(p, *a, *b));
            }
        }
    }
    best
}

pub fn segment_distance(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    if len2 <= 0.0 {
        return dist(p, a);
    }
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0);
    dist(p, (a.0 + dx * t, a.1 + dy * t))
}

/// The magic number for a quarter circle as one cubic.
const KAPPA: f64 = 0.552_284_749_830_793_4;

/// A rectangle `w` × `h` centred on the origin, its corners rounded by `r`, clockwise from
/// the middle of the top edge (where a blade's seam hides best).
pub fn rect(w: f64, h: f64, r: f64) -> Vec<El> {
    let (hw, hh) = (w / 2.0, h / 2.0);
    let r = r.clamp(0.0, hw.min(hh));
    let k = r * (1.0 - KAPPA);
    let mut p = vec![El::Move((0.0, -hh)), El::Line((hw - r, -hh))];
    if r > 0.0 {
        p.push(El::Cubic((hw - k, -hh), (hw, -hh + k), (hw, -hh + r)));
    }
    p.push(El::Line((hw, hh - r)));
    if r > 0.0 {
        p.push(El::Cubic((hw, hh - k), (hw - k, hh), (hw - r, hh)));
    }
    p.push(El::Line((-hw + r, hh)));
    if r > 0.0 {
        p.push(El::Cubic((-hw + k, hh), (-hw, hh - k), (-hw, hh - r)));
    }
    p.push(El::Line((-hw, -hh + r)));
    if r > 0.0 {
        p.push(El::Cubic((-hw, -hh + k), (-hw + k, -hh), (-hw + r, -hh)));
    }
    p.push(El::Close);
    p
}

/// An ellipse filling `w` × `h`, centred on the origin, clockwise from the top.
pub fn ellipse(w: f64, h: f64) -> Vec<El> {
    let (rx, ry) = (w / 2.0, h / 2.0);
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    vec![
        El::Move((0.0, -ry)),
        El::Cubic((kx, -ry), (rx, -ky), (rx, 0.0)),
        El::Cubic((rx, ky), (kx, ry), (0.0, ry)),
        El::Cubic((-kx, ry), (-rx, ky), (-rx, 0.0)),
        El::Cubic((-rx, -ky), (-kx, -ry), (0.0, -ry)),
        El::Close,
    ]
}

/// Points stretched to fill `w` × `h` exactly, centred on the origin, as a loop.
fn fill_box(pts: &[Point], w: f64, h: f64) -> Vec<El> {
    let Some(b) = Bounds::of_points(pts) else { return Vec::new() };
    let (sx, sy) = (if b.w() > 0.0 { w / b.w() } else { 1.0 }, if b.h() > 0.0 { h / b.h() } else { 1.0 });
    let (cx, cy) = b.center();
    let mut it = pts.iter().map(|&(x, y)| ((x - cx) * sx, (y - cy) * sy));
    let Some(first) = it.next() else { return Vec::new() };
    let mut out = vec![El::Move(first)];
    out.extend(it.map(El::Line));
    out.push(El::Close);
    out
}

/// A regular polygon with `sides` sides, a point at the top, stretched to fill `w` × `h`.
pub fn polygon(w: f64, h: f64, sides: u32) -> Vec<El> {
    let n = sides.max(3);
    let pts: Vec<Point> = (0..n)
        .map(|i| {
            let a = -PI / 2.0 + 2.0 * PI * f64::from(i) / f64::from(n);
            (a.cos(), a.sin())
        })
        .collect();
    fill_box(&pts, w, h)
}

/// A star with `points` points, its inner corners at `inner` (0–1) of the way out, stretched to
/// fill `w` × `h`.
pub fn star(w: f64, h: f64, points: u32, inner: f64) -> Vec<El> {
    let n = points.max(3);
    let inner = inner.clamp(0.05, 1.0);
    let pts: Vec<Point> = (0..2 * n)
        .map(|i| {
            let a = -PI / 2.0 + PI * f64::from(i) / f64::from(n);
            let r = if i % 2 == 0 { 1.0 } else { inner };
            (r * a.cos(), r * a.sin())
        })
        .collect();
    fill_box(&pts, w, h)
}

/// A heart filling `w` × `h`, centred on the origin.
pub fn heart(w: f64, h: f64) -> Vec<El> {
    // Drawn in a 2 × 2 box, then stretched.
    let unit = [
        El::Move((0.0, -0.5)),
        El::Cubic((0.25, -1.1), (1.0, -1.0), (1.0, -0.35)),
        El::Cubic((1.0, 0.25), (0.35, 0.55), (0.0, 1.0)),
        El::Cubic((-0.35, 0.55), (-1.0, 0.25), (-1.0, -0.35)),
        El::Cubic((-1.0, -1.0), (-0.25, -1.1), (0.0, -0.5)),
        El::Close,
    ];
    fit(&unit, w, h)
}

/// The outline moved and stretched to fill `w` × `h` exactly, centred on the origin.
pub fn fit(path: &[El], w: f64, h: f64) -> Vec<El> {
    let Some(b) = Bounds::of_polys(&flatten(path, TOLERANCE_MM / 10.0)) else { return path.to_vec() };
    let sx = if b.w() > 1e-9 { w / b.w() } else { 1.0 };
    let sy = if b.h() > 1e-9 { h / b.h() } else { 1.0 };
    let (cx, cy) = b.center();
    transform(path, &Affine::translate(-cx, -cy).then(&Affine::scale(sx, sy)))
}

/// The outline moved so the middle of its box is on the origin, and where that middle was.
pub fn centred(path: &[El]) -> (Vec<El>, Point) {
    let Some(b) = Bounds::of_polys(&flatten(path, TOLERANCE_MM)) else { return (path.to_vec(), (0.0, 0.0)) };
    let (cx, cy) = b.center();
    (transform(path, &Affine::translate(-cx, -cy)), (cx, cy))
}

fn num(out: &mut String, v: f64) {
    let v = if v.abs() < 5e-5 { 0.0 } else { v };
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if !out.is_empty() && !out.ends_with(|c: char| c.is_ascii_alphabetic()) && !s.starts_with('-') {
        out.push(' ');
    }
    out.push_str(s);
}

/// The outline as SVG path data, in absolute commands.
pub fn to_svg(path: &[El]) -> String {
    let mut out = String::new();
    let pt = |out: &mut String, (x, y): Point| {
        num(out, x);
        num(out, y);
    };
    for el in path {
        match *el {
            El::Move(p) => {
                out.push('M');
                pt(&mut out, p);
            }
            El::Line(p) => {
                out.push('L');
                pt(&mut out, p);
            }
            El::Quad(c, p) => {
                out.push('Q');
                pt(&mut out, c);
                pt(&mut out, p);
            }
            El::Cubic(c1, c2, p) => {
                out.push('C');
                pt(&mut out, c1);
                pt(&mut out, c2);
                pt(&mut out, p);
            }
            El::Close => out.push('Z'),
        }
    }
    out
}

struct Reader<'a> {
    s: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn skip(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') {
            self.i += 1;
        }
    }

    fn command(&mut self) -> Option<u8> {
        self.skip();
        let c = *self.s.get(self.i)?;
        if c.is_ascii_alphabetic() {
            self.i += 1;
            Some(c)
        } else {
            None
        }
    }

    fn at_number(&mut self) -> bool {
        self.skip();
        self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.'))
    }

    fn number(&mut self) -> Result<f64, String> {
        self.skip();
        let start = self.i;
        let mut seen_dot = false;
        let mut seen_e = false;
        if self.s.get(self.i).is_some_and(|c| matches!(c, b'-' | b'+')) {
            self.i += 1;
        }
        while let Some(&c) = self.s.get(self.i) {
            match c {
                b'0'..=b'9' => {}
                b'.' if !seen_dot && !seen_e => seen_dot = true,
                b'e' | b'E' if !seen_e => {
                    seen_e = true;
                    if self.s.get(self.i + 1).is_some_and(|c| matches!(c, b'-' | b'+')) {
                        self.i += 1;
                    }
                }
                _ => break,
            }
            self.i += 1;
        }
        std::str::from_utf8(self.s.get(start..self.i).unwrap_or_default())
            .ok()
            .and_then(|t| t.parse().ok())
            .ok_or_else(|| format!("expected a number at {start}"))
    }

    fn flag(&mut self) -> Result<bool, String> {
        self.skip();
        let c = self.s.get(self.i).copied();
        self.i += 1;
        match c {
            Some(b'0') => Ok(false),
            Some(b'1') => Ok(true),
            _ => Err(format!("expected a flag at {}", self.i - 1)),
        }
    }

    fn point(&mut self) -> Result<Point, String> {
        Ok((self.number()?, self.number()?))
    }
}

/// Read SVG path data: every command, relative or absolute, arcs included.
pub fn parse_svg(d: &str) -> Result<Vec<El>, String> {
    let mut r = Reader { s: d.as_bytes(), i: 0 };
    let mut out = Vec::new();
    let (mut at, mut start) = ((0.0, 0.0), (0.0, 0.0));
    // The last control point, to mirror for S and T.
    let mut last_cubic: Option<Point> = None;
    let mut last_quad: Option<Point> = None;
    let mut cmd = match r.command() {
        Some(c) => c,
        None if r.s.iter().all(|c| c.is_ascii_whitespace()) => return Ok(out),
        None => return Err("path data must start with a command".into()),
    };
    loop {
        let rel = cmd.is_ascii_lowercase();
        let off = |p: Point, at: Point| if rel { (p.0 + at.0, p.1 + at.1) } else { p };
        let mut next_cubic = None;
        let mut next_quad = None;
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let p = off(r.point()?, at);
                out.push(El::Move(p));
                (at, start) = (p, p);
                // Further pairs are lines.
                cmd = if rel { b'l' } else { b'L' };
                if !r.at_number() {
                    match r.command() {
                        Some(c) => cmd = c,
                        None => break,
                    }
                }
                last_cubic = None;
                last_quad = None;
                continue;
            }
            b'L' => {
                at = off(r.point()?, at);
                out.push(El::Line(at));
            }
            b'H' => {
                let x = r.number()?;
                at = (if rel { at.0 + x } else { x }, at.1);
                out.push(El::Line(at));
            }
            b'V' => {
                let y = r.number()?;
                at = (at.0, if rel { at.1 + y } else { y });
                out.push(El::Line(at));
            }
            b'C' => {
                let (c1, c2, p) = (off(r.point()?, at), off(r.point()?, at), off(r.point()?, at));
                out.push(El::Cubic(c1, c2, p));
                next_cubic = Some(c2);
                at = p;
            }
            b'S' => {
                let c1 = last_cubic.map_or(at, |c| (2.0 * at.0 - c.0, 2.0 * at.1 - c.1));
                let (c2, p) = (off(r.point()?, at), off(r.point()?, at));
                out.push(El::Cubic(c1, c2, p));
                next_cubic = Some(c2);
                at = p;
            }
            b'Q' => {
                let (c, p) = (off(r.point()?, at), off(r.point()?, at));
                out.push(El::Quad(c, p));
                next_quad = Some(c);
                at = p;
            }
            b'T' => {
                let c = last_quad.map_or(at, |c| (2.0 * at.0 - c.0, 2.0 * at.1 - c.1));
                let p = off(r.point()?, at);
                out.push(El::Quad(c, p));
                next_quad = Some(c);
                at = p;
            }
            b'A' => {
                let (rx, ry, rot) = (r.number()?, r.number()?, r.number()?);
                let (large, sweep) = (r.flag()?, r.flag()?);
                let p = off(r.point()?, at);
                out.extend(arc(at, rx, ry, rot, large, sweep, p));
                at = p;
            }
            b'Z' => {
                out.push(El::Close);
                at = start;
            }
            other => return Err(format!("unknown path command {}", other as char)),
        }
        last_cubic = next_cubic;
        last_quad = next_quad;
        if !cmd.eq_ignore_ascii_case(&b'Z') && r.at_number() {
            continue; // the same command again
        }
        match r.command() {
            Some(c) => cmd = c,
            None => {
                r.skip();
                if r.i < r.s.len() {
                    return Err(format!("unexpected text at {}", r.i));
                }
                break;
            }
        }
    }
    Ok(out)
}

/// An SVG elliptical arc from `from` to `to`, as cubic curves (SVG 1.1, appendix F.6).
pub fn arc(from: Point, rx: f64, ry: f64, rotation: f64, large: bool, sweep: bool, to: Point) -> Vec<El> {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if from == to {
        return Vec::new();
    }
    if rx < 1e-12 || ry < 1e-12 {
        return vec![El::Line(to)];
    }
    let (s, c) = rotation.to_radians().sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x1, y1) = (c * dx + s * dy, -s * dx + c * dy);
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        let k = lambda.sqrt();
        rx *= k;
        ry *= k;
    }
    let num = (rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1).max(0.0);
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut coef = if den > 0.0 { (num / den).sqrt() } else { 0.0 };
    if large == sweep {
        coef = -coef;
    }
    let (cx1, cy1) = (coef * rx * y1 / ry, -coef * ry * x1 / rx);
    let (cx, cy) = (c * cx1 - s * cy1 + (from.0 + to.0) / 2.0, s * cx1 + c * cy1 + (from.1 + to.1) / 2.0);
    let angle = |ux: f64, uy: f64, vx: f64, vy: f64| {
        let a = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
        if a.is_nan() { 0.0 } else { a }
    };
    let (ux, uy) = ((x1 - cx1) / rx, (y1 - cy1) / ry);
    let (vx, vy) = ((-x1 - cx1) / rx, (-y1 - cy1) / ry);
    let theta = angle(1.0, 0.0, ux, uy);
    let mut delta = angle(ux, uy, vx, vy);
    if !sweep && delta > 0.0 {
        delta -= 2.0 * PI;
    } else if sweep && delta < 0.0 {
        delta += 2.0 * PI;
    }
    let n = ((delta.abs() / (PI / 2.0)).ceil() as usize).max(1);
    let step = delta / n as f64;
    let t = 4.0 / 3.0 * (step / 4.0).tan();
    let point = |a: f64| {
        let (sa, ca) = a.sin_cos();
        (cx + rx * ca * c - ry * sa * s, cy + rx * ca * s + ry * sa * c)
    };
    let deriv = |a: f64| {
        let (sa, ca) = a.sin_cos();
        (-rx * sa * c - ry * ca * s, -rx * sa * s + ry * ca * c)
    };
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (a0, a1) = (theta + step * i as f64, theta + step * (i + 1) as f64);
        let (p0, p1) = (point(a0), if i + 1 == n { to } else { point(a1) });
        let (d0, d1) = (deriv(a0), deriv(a1));
        out.push(El::Cubic((p0.0 + t * d0.0, p0.1 + t * d0.1), (p1.0 - t * d1.0, p1.1 - t * d1.1), p1));
    }
    out
}

/// Saving an outline as SVG path data, for serde's `with`.
pub mod svg_data {
    use serde::{Deserialize, Deserializer, Serializer};

    use super::El;

    pub fn serialize<S: Serializer>(path: &[El], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&super::to_svg(path))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<El>, D::Error> {
        let text = String::deserialize(d)?;
        super::parse_svg(&text).map_err(serde::de::Error::custom)
    }
}

/// "12.5", "-3", "0.25": a number as short as it reads.
pub fn short(v: f64) -> String {
    let mut s = String::new();
    let _ = write!(s, "{:.2}", v);
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Point, b: Point) -> bool {
        dist(a, b) < 1e-6
    }

    #[test]
    fn transforms_compose_and_invert() {
        let m = Affine::scale(2.0, 3.0).then(&Affine::rotate(90.0)).then(&Affine::translate(10.0, 0.0));
        // (1, 1) → (2, 3) → turned a quarter clockwise on screen → (-3, 2) → (7, 2)
        assert!(close(m.apply((1.0, 1.0)), (7.0, 2.0)));
        let back = m.invert().unwrap();
        assert!(close(back.apply((7.0, 2.0)), (1.0, 1.0)));
        assert!((m.scale_factor() - 6f64.sqrt()).abs() < 1e-9);
    }

    #[test]
    fn curves_flatten_within_the_tolerance() {
        let polys = flatten(&ellipse(100.0, 100.0), 0.02);
        assert_eq!(polys.len(), 1);
        let p = &polys[0];
        assert!(p.closed);
        for &(x, y) in &p.pts {
            assert!((x.hypot(y) - 50.0).abs() < 0.05, "{x}, {y}");
        }
        assert!((p.length() - PI * 100.0).abs() < 0.1, "{}", p.length());
        let b = Bounds::of_polys(&polys).unwrap();
        assert!((b.w() - 100.0).abs() < 1e-6 && (b.h() - 100.0).abs() < 1e-6);
    }

    #[test]
    fn shapes_fill_their_boxes() {
        for path in [rect(30.0, 20.0, 4.0), ellipse(30.0, 20.0), polygon(30.0, 20.0, 5), star(30.0, 20.0, 5, 0.4), heart(30.0, 20.0)] {
            let b = Bounds::of_polys(&flatten(&path, 0.01)).unwrap();
            assert!((b.w() - 30.0).abs() < 0.05 && (b.h() - 20.0).abs() < 0.05, "{b:?}");
            assert!(b.center().0.abs() < 0.05 && b.center().1.abs() < 0.05, "{b:?}");
        }
        let r = flatten(&rect(10.0, 10.0, 0.0), 0.01);
        assert_eq!(r[0].pts.len(), 5, "the middle of the top edge, then the four corners");
        assert!(r[0].area2() > 0.0, "clockwise on screen");
    }

    #[test]
    fn path_data_reads_what_it_writes() {
        let path = vec![
            El::Move((0.0, 0.0)),
            El::Line((10.5, 0.0)),
            El::Quad((12.0, 1.0), (12.0, 3.0)),
            El::Cubic((12.0, 5.0), (-1.25, 6.0), (0.0, 0.0)),
            El::Close,
        ];
        let d = to_svg(&path);
        assert_eq!(d, "M0 0L10.5 0Q12 1 12 3C12 5-1.25 6 0 0Z");
        assert_eq!(parse_svg(&d).unwrap(), path);
    }

    #[test]
    fn relative_shorthand_and_arc_commands_are_read() {
        let p = parse_svg("m10 10 h5 v5 l-5 0 z M0 0 H 4 V 4 S 8 8 10 4 T 20 4").unwrap();
        assert_eq!(&p[..5], &[El::Move((10.0, 10.0)), El::Line((15.0, 10.0)), El::Line((15.0, 15.0)), El::Line((10.0, 15.0)), El::Close]);
        assert_eq!(p[8], El::Cubic((4.0, 4.0), (8.0, 8.0), (10.0, 4.0)));
        assert_eq!(p[9], El::Quad((10.0, 4.0), (20.0, 4.0)));
        // Implicit lines after a move, and numbers run together.
        let q = parse_svg("M1,2 3,4.5.5-1e1").unwrap();
        assert_eq!(q, vec![El::Move((1.0, 2.0)), El::Line((3.0, 4.5)), El::Line((0.5, -10.0))]);
        // A half circle of radius 5 from (0, 0) to (10, 0), over the top.
        let a = parse_svg("M0 0 A5 5 0 0 1 10 0").unwrap();
        let pts = &flatten(&a, 0.01)[0].pts;
        assert!(close(*pts.last().unwrap(), (10.0, 0.0)));
        for &(x, y) in pts {
            assert!(((x - 5.0).hypot(y) - 5.0).abs() < 0.02 && y <= 1e-9, "{x}, {y}");
        }
        assert!(parse_svg("M0 0 X").is_err() && parse_svg("5 5").is_err());
        assert!(parse_svg("  ").unwrap().is_empty());
    }

    #[test]
    fn points_are_found_inside_loops_but_not_in_holes() {
        let mut path = rect(20.0, 20.0, 0.0);
        path.extend(rect(10.0, 10.0, 0.0));
        let polys = flatten(&path, 0.01);
        assert!(inside(&polys, (8.0, 0.0)));
        assert!(!inside(&polys, (0.0, 0.0)), "in the hole");
        assert!(!inside(&polys, (11.0, 0.0)));
        assert!((distance_to(&polys, (0.0, 0.0)) - 5.0).abs() < 1e-9);
    }
}
