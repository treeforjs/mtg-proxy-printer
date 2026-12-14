//! Shapes that keep their settings, so an arrow's thickness, a ring's width or a flower's
//! petals can still change after it's made; and the pen they and the shape library are drawn
//! with.

use serde::{Deserialize, Serialize};

use super::geom::{self, Affine, El, Point};

/// A shape from the library drawn afresh from its settings, at whatever size it's made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Figure {
    pub form: Form,
    pub w: f64,
    pub h: f64,
    /// The form's one measure, 0–1: an arrow's thickness, a ring's width, a banner's notch.
    pub amount: f64,
    /// How many, for forms that repeat: scallops, petals, teeth.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub number: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    Arrow,
    DoubleArrow,
    Chevron,
    Ring,
    Frame,
    Crescent,
    Cross,
    Scallop,
    Flower,
    Gear,
    Banner,
    Bubble,
    Parallelogram,
    Trapezoid,
}

/// What a form's measure is called, what it does and how far it goes, in percent.
pub struct Measure {
    pub label: &'static str,
    pub tip: &'static str,
    pub min: f64,
    pub max: f64,
}

/// What a form's count is called, and how few and how many it can have.
pub struct Count {
    pub label: &'static str,
    pub min: u32,
    pub max: u32,
}

impl Form {
    pub fn label(self) -> &'static str {
        match self {
            Form::Arrow => "Arrow",
            Form::DoubleArrow => "Double arrow",
            Form::Chevron => "Chevron",
            Form::Ring => "Ring",
            Form::Frame => "Frame",
            Form::Crescent => "Crescent",
            Form::Cross => "Cross",
            Form::Scallop => "Scalloped circle",
            Form::Flower => "Flower",
            Form::Gear => "Cog",
            Form::Banner => "Banner",
            Form::Bubble => "Speech bubble",
            Form::Parallelogram => "Parallelogram",
            Form::Trapezoid => "Trapezoid",
        }
    }

    pub fn measure(self) -> Measure {
        let m = |label, tip, min, max| Measure { label, tip, min, max };
        match self {
            Form::Arrow | Form::DoubleArrow => m("Thickness", "How thick the shaft is, against the head", 10.0, 90.0),
            Form::Chevron => m("Thickness", "How thick its arms are", 10.0, 60.0),
            Form::Ring => m("Width", "How wide the ring is, against its radius", 5.0, 95.0),
            Form::Frame => m("Width", "How wide the frame is, against half its shorter side", 5.0, 95.0),
            Form::Crescent => m("Thickness", "How thick the crescent is in the middle", 5.0, 90.0),
            Form::Cross => m("Thickness", "How thick its arms are", 10.0, 80.0),
            Form::Scallop => m("Depth", "How deep the scallops go", 5.0, 95.0),
            Form::Flower => m("Depth", "How deep the gaps between the petals go", 5.0, 95.0),
            Form::Gear => m("Hole", "How big the hole in the middle is; none at 0%", 0.0, 80.0),
            Form::Banner => m("Notch", "How deep the notches in its ends are", 0.0, 90.0),
            Form::Bubble => m("Tail", "How long the tail is, against the height", 10.0, 60.0),
            Form::Parallelogram => m("Slant", "How far the top is pushed across", 0.0, 80.0),
            Form::Trapezoid => m("Top", "How wide the top is, against the bottom", 10.0, 100.0),
        }
    }

    pub fn count(self) -> Option<Count> {
        match self {
            Form::Scallop => Some(Count { label: "Scallops", min: 5, max: 60 }),
            Form::Flower => Some(Count { label: "Petals", min: 3, max: 16 }),
            Form::Gear => Some(Count { label: "Teeth", min: 6, max: 60 }),
            _ => None,
        }
    }
}

impl Figure {
    /// The outline, centred on the origin and filling `w` × `h`.
    pub fn outline(&self) -> Vec<El> {
        let (w, h) = (self.w.max(1e-3), self.h.max(1e-3));
        let m = self.form.measure();
        let a = (self.amount * 100.0).clamp(m.min, m.max) / 100.0;
        let n = self.form.count().map_or(0, |c| self.number.clamp(c.min, c.max));
        let (x0, x1, y0, y1) = (-w / 2.0, w / 2.0, -h / 2.0, h / 2.0);
        let mut pen = Pen::new();
        match self.form {
            Form::Arrow => {
                let (t, l) = (a * h / 2.0, (0.75 * h).min(0.6 * w));
                pen.polygon(&[(x0, -t), (x1 - l, -t), (x1 - l, y0), (x1, 0.0), (x1 - l, y1), (x1 - l, t), (x0, t)]);
            }
            Form::DoubleArrow => {
                let (t, l) = (a * h / 2.0, (0.75 * h).min(0.3 * w));
                pen.polygon(&[
                    (x0, 0.0),
                    (x0 + l, y0),
                    (x0 + l, -t),
                    (x1 - l, -t),
                    (x1 - l, y0),
                    (x1, 0.0),
                    (x1 - l, y1),
                    (x1 - l, t),
                    (x0 + l, t),
                    (x0 + l, y1),
                ]);
            }
            Form::Chevron => {
                let t = a * w;
                pen.polygon(&[(x0, y0), (x0 + t, y0), (x1, 0.0), (x0 + t, y1), (x0, y1), (x1 - t, 0.0)]);
            }
            Form::Ring => {
                let b = a * w.min(h) / 2.0;
                return [geom::ellipse(w, h), geom::ellipse(w - 2.0 * b, h - 2.0 * b)].concat();
            }
            Form::Frame => {
                let b = a * w.min(h) / 2.0;
                return [geom::rect(w, h, 0.0), geom::rect(w - 2.0 * b, h - 2.0 * b, 0.0)].concat();
            }
            Form::Crescent => return fill(&crescent(a), w, h),
            Form::Cross => {
                let (tx, ty) = (a * w / 2.0, a * h / 2.0);
                pen.polygon(&[
                    (-tx, y0),
                    (tx, y0),
                    (tx, -ty),
                    (x1, -ty),
                    (x1, ty),
                    (tx, ty),
                    (tx, y1),
                    (-tx, y1),
                    (-tx, ty),
                    (x0, ty),
                    (x0, -ty),
                    (-tx, -ty),
                ]);
            }
            Form::Scallop | Form::Flower => return fill(&scallops(n, a), w, h),
            Form::Gear => return fill(&gear(n, a), w, h),
            Form::Banner => {
                let d = (a * h).min(0.45 * w);
                pen.polygon(&[(x0, y0), (x1, y0), (x1 - d, 0.0), (x1, y1), (x0, y1), (x0 + d, 0.0)]);
            }
            Form::Bubble => {
                // An oval with a tail down to the bottom edge, a little left of the middle.
                let tail = a * h;
                let (rx, ry, cy) = (w / 2.0, (h - tail) / 2.0, -tail / 2.0);
                let at = |deg: f64| {
                    let r = deg.to_radians();
                    (rx * r.cos(), cy + ry * r.sin())
                };
                pen.start(at(128.0));
                pen.ellipse_arc((0.0, cy), rx, ry, 128.0, 102.0 + 360.0);
                pen.line((-0.34 * w, y1));
            }
            Form::Parallelogram => {
                let s = a * w;
                pen.polygon(&[(x0 + s, y0), (x1, y0), (x1 - s, y1), (x0, y1)]);
            }
            Form::Trapezoid => {
                let t = a * w / 2.0;
                pen.polygon(&[(-t, y0), (t, y0), (x1, y1), (x0, y1)]);
            }
        }
        pen.finish()
    }
}

/// An outline about 2 across stretched to fill `w` × `h` exactly.
fn fill(unit: &[El], w: f64, h: f64) -> Vec<El> {
    // Brought near its size first, so its box is measured as closely as a blade cuts.
    geom::fit(&geom::transform(unit, &Affine::scale(w / 2.0, h / 2.0)), w, h)
}

/// A crescent moon opening to the right, `a` (0–1) of its width thick in the middle.
pub(super) fn crescent(a: f64) -> Vec<El> {
    // A circle with another the same size taken out of it, moved right by the thickness.
    let s = (a * 2.0).clamp(0.02, 1.9);
    let y = (1.0 - s * s / 4.0).max(0.0).sqrt();
    let deg = |x: f64, y: f64| y.atan2(x).to_degrees();
    let mut pen = Pen::new();
    pen.start((s / 2.0, -y));
    pen.arc((0.0, 0.0), 1.0, deg(s / 2.0, -y), deg(s / 2.0, y) - 360.0);
    pen.arc((s, 0.0), 1.0, deg(-s / 2.0, y), deg(-s / 2.0, -y) + 360.0);
    pen.finish()
}

/// A circle of `n` round bumps, the gaps between them `a` (0–1) as deep as they can go.
fn scallops(n: u32, a: f64) -> Vec<El> {
    let n = n.max(3);
    let half = std::f64::consts::PI / f64::from(n);
    let c = half.sin();
    // How deep the gaps are for bumps of radius r round a circle of radius 1, as a share of
    // the whole radius; the deepest is when neighbouring bumps only just touch.
    let depth = |r: f64| 1.0 - (half.cos() + (r * r - c * c).max(0.0).sqrt()) / (1.0 + r);
    let want = a.clamp(0.0, 0.97) * depth(c);
    let (mut lo, mut hi) = (c, c * 60.0);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if depth(mid) > want {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let r = (lo + hi) / 2.0;
    let circles: Vec<(Point, f64)> = (0..n)
        .map(|i| {
            let t = -std::f64::consts::FRAC_PI_2 + 2.0 * half * f64::from(i);
            ((t.cos(), t.sin()), r)
        })
        .collect();
    let mut pen = Pen::new();
    bumps(&mut pen, &circles);
    pen.finish()
}

/// A cog with `n` teeth and a hole `a` (0–1) of the way out to the bottom of the teeth.
fn gear(n: u32, a: f64) -> Vec<El> {
    let n = n.max(3);
    let step = 360.0 / f64::from(n);
    let (root, tip) = (0.8, 1.0);
    let (top, base) = (0.2 * step, 0.3 * step);
    let at = |r: f64, deg: f64| {
        let t = deg.to_radians();
        (r * t.cos(), r * t.sin())
    };
    let mut pen = Pen::new();
    for i in 0..n {
        let mid = -90.0 + step * f64::from(i);
        pen.line(at(root, mid - base));
        pen.line(at(tip, mid - top));
        pen.arc((0.0, 0.0), tip, mid - top, mid + top);
        pen.line(at(root, mid + base));
        pen.arc((0.0, 0.0), root, mid + base, mid + step - base);
    }
    pen.close();
    if a > 0.01 {
        pen.circle((0.0, 0.0), a * root);
    }
    pen.finish()
}

/// The outline round a ring of overlapping circles, each `(centre, radius)`, listed clockwise
/// on screen: the arc of each from where it crosses the one before to where it crosses the
/// one after. A circle can come more than once, as the middle of a snowman does.
pub(super) fn bumps(pen: &mut Pen, circles: &[(Point, f64)]) {
    let n = circles.len();
    let crossing = |i: usize| -> Point {
        let ((c1, r1), (c2, r2)) = (circles.get(i % n).copied().unwrap_or_default(), circles.get((i + 1) % n).copied().unwrap_or_default());
        let d = geom::dist(c1, c2).max(1e-12);
        let u = ((c2.0 - c1.0) / d, (c2.1 - c1.1) / d);
        let along = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
        let off = (r1 * r1 - along * along).max(0.0).sqrt();
        // Of the two crossings, the one on the outside: left of the way round.
        (c1.0 + along * u.0 - off * -u.1, c1.1 + along * u.1 - off * u.0)
    };
    let angle = |c: Point, p: Point| (p.1 - c.1).atan2(p.0 - c.0).to_degrees();
    for i in 0..n {
        let Some(&(c, r)) = circles.get(i) else { continue };
        let (from, to) = (crossing(i + n - 1), crossing(i));
        let a0 = angle(c, from);
        let mut a1 = angle(c, to);
        while a1 <= a0 {
            a1 += 360.0;
        }
        if i == 0 {
            pen.start(from);
        }
        pen.arc(c, r, a0, a1);
    }
    pen.close();
}

/// Draws an outline a piece at a time: straight lines, arcs of circles, and smooth curves
/// through any path at all.
#[derive(Default)]
pub struct Pen {
    d: Vec<El>,
    /// Where the pen is, while a loop is being drawn.
    at: Option<Point>,
}

impl Pen {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start a new loop at `p`, closing any that's open.
    pub fn start(&mut self, p: Point) -> &mut Self {
        self.close();
        self.d.push(El::Move(p));
        self.at = Some(p);
        self
    }

    /// A straight line to `p`, or the start of a loop there if none is open.
    pub fn line(&mut self, p: Point) -> &mut Self {
        match self.at {
            None => return self.start(p),
            Some(a) if geom::dist(a, p) < 1e-9 => {}
            Some(_) => self.d.push(El::Line(p)),
        }
        self.at = Some(p);
        self
    }

    pub fn lines(&mut self, pts: &[Point]) -> &mut Self {
        for &p in pts {
            self.line(p);
        }
        self
    }

    pub fn quad(&mut self, c: Point, p: Point) -> &mut Self {
        if self.at.is_none() {
            self.start(c);
        }
        self.d.push(El::Quad(c, p));
        self.at = Some(p);
        self
    }

    pub fn cubic(&mut self, c1: Point, c2: Point, p: Point) -> &mut Self {
        if self.at.is_none() {
            self.start(c1);
        }
        self.d.push(El::Cubic(c1, c2, p));
        self.at = Some(p);
        self
    }

    /// Along `f` from `t0` to `t1`, in `n` smooth pieces. A line joins it on if the pen is
    /// somewhere else. Each end keeps its own direction, so a corner there stays sharp.
    pub fn curve(&mut self, f: impl Fn(f64) -> Point, t0: f64, t1: f64, n: usize) -> &mut Self {
        let n = n.max(1);
        let g = |s: f64| f(t0 + (t1 - t0) * s);
        // How fast the curve moves at s, looking only within the piece from 0 to 1.
        let slope = |s: f64| {
            let h = 1e-6;
            let (a, b) = if s - h < 0.0 {
                (s, s + h)
            } else if s + h > 1.0 {
                (s - h, s)
            } else {
                (s - h / 2.0, s + h / 2.0)
            };
            let (pa, pb) = (g(a), g(b));
            ((pb.0 - pa.0) / (b - a), (pb.1 - pa.1) / (b - a))
        };
        self.line(g(0.0));
        let k = 1.0 / (3.0 * n as f64);
        for i in 0..n {
            let (s0, s1) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
            let (p0, p1) = (g(s0), g(s1));
            let (d0, d1) = (slope(s0), slope(s1));
            self.d.push(El::Cubic((p0.0 + d0.0 * k, p0.1 + d0.1 * k), (p1.0 - d1.0 * k, p1.1 - d1.1 * k), p1));
            self.at = Some(p1);
        }
        self
    }

    /// Round a circle centred on `c` from `a0` to `a1` degrees: clockwise on screen as the
    /// angle grows, starting from the right.
    pub fn arc(&mut self, c: Point, r: f64, a0: f64, a1: f64) -> &mut Self {
        self.ellipse_arc(c, r, r, a0, a1)
    }

    pub fn ellipse_arc(&mut self, c: Point, rx: f64, ry: f64, a0: f64, a1: f64) -> &mut Self {
        let at = |deg: f64| {
            let t = deg.to_radians();
            (c.0 + rx * t.cos(), c.1 + ry * t.sin())
        };
        self.line(at(a0));
        // A quarter circle or less to each curve, with the usual handle length for an arc.
        let n = ((a1 - a0).abs() / 90.0).ceil().max(1.0);
        let step = (a1 - a0) / n;
        let k = 4.0 / 3.0 * (step.to_radians() / 4.0).tan();
        let mut a = a0;
        for _ in 0..n as usize {
            let (t0, t1) = (a.to_radians(), (a + step).to_radians());
            let c1 = (c.0 + rx * (t0.cos() - k * t0.sin()), c.1 + ry * (t0.sin() + k * t0.cos()));
            let c2 = (c.0 + rx * (t1.cos() + k * t1.sin()), c.1 + ry * (t1.sin() - k * t1.cos()));
            let p = at(a + step);
            self.d.push(El::Cubic(c1, c2, p));
            self.at = Some(p);
            a += step;
        }
        self
    }

    /// A whole circle, as a loop of its own.
    pub fn circle(&mut self, c: Point, r: f64) -> &mut Self {
        self.ellipse(c, r, r)
    }

    pub fn ellipse(&mut self, c: Point, rx: f64, ry: f64) -> &mut Self {
        self.start((c.0, c.1 - ry));
        self.ellipse_arc(c, rx, ry, -90.0, 270.0);
        self.close()
    }

    /// Straight lines round the points, as a loop of its own.
    pub fn polygon(&mut self, pts: &[Point]) -> &mut Self {
        if let Some(&first) = pts.first() {
            self.start(first);
            self.lines(pts.get(1..).unwrap_or_default());
            self.close();
        }
        self
    }

    pub fn close(&mut self) -> &mut Self {
        if self.at.take().is_some() {
            self.d.push(El::Close);
        }
        self
    }

    pub fn finish(mut self) -> Vec<El> {
        self.close();
        self.d
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::geom::{Bounds, Poly};

    fn polys(d: &[El]) -> Vec<Poly> {
        geom::flatten(d, 0.001)
    }

    #[test]
    fn figures_fill_their_size_at_any_setting() {
        let forms = [
            Form::Arrow,
            Form::DoubleArrow,
            Form::Chevron,
            Form::Ring,
            Form::Frame,
            Form::Crescent,
            Form::Cross,
            Form::Scallop,
            Form::Flower,
            Form::Gear,
            Form::Banner,
            Form::Bubble,
            Form::Parallelogram,
            Form::Trapezoid,
        ];
        for form in forms {
            for amount in [0.0, 0.3, 0.6, 1.0] {
                for number in [0, 5, 12, 80] {
                    let f = Figure { form, w: 60.0, h: 40.0, amount, number };
                    let p = polys(&f.outline());
                    assert!(p.iter().all(|p| p.closed && p.pts.len() >= 3), "{form:?} {amount} {number}");
                    let b = Bounds::of_polys(&p).unwrap();
                    assert!((b.w() - 60.0).abs() < 0.05 && (b.h() - 40.0).abs() < 0.05, "{form:?} {amount} {number}: {b:?}");
                    assert!((b.center().0).abs() < 0.05 && (b.center().1).abs() < 0.05, "{form:?} {amount} {number}: {b:?}");
                }
            }
        }
    }

    #[test]
    fn settings_change_the_figure() {
        // The first outline's area less the holes'.
        let area = |f: &Figure| {
            let p = polys(&f.outline());
            p.iter().enumerate().map(|(i, p)| p.area2().abs() / 2.0 * if i == 0 { 1.0 } else { -1.0 }).sum::<f64>()
        };
        let ring = |amount| Figure { form: Form::Ring, w: 50.0, h: 50.0, amount, number: 0 };
        // A ring 20% of its radius wide: the circle less one 80% across.
        let r = std::f64::consts::PI * 25.0 * 25.0;
        assert!((area(&ring(0.2)) - r * (1.0 - 0.64)).abs() < 2.0, "{}", area(&ring(0.2)));
        assert!(area(&ring(0.6)) > area(&ring(0.2)));
        let gear = |number| Figure { form: Form::Gear, w: 50.0, h: 50.0, amount: 0.3, number };
        assert_eq!(polys(&gear(12).outline()).len(), 2, "a cog and its hole");
        let corners = |f: &Figure| f.outline().iter().filter(|e| matches!(e, El::Line(_))).count();
        assert!(corners(&gear(20)) > corners(&gear(10)));
        let flower = |amount| Figure { form: Form::Flower, w: 50.0, h: 50.0, amount, number: 5 };
        assert!(area(&flower(0.9)) < area(&flower(0.2)), "deeper gaps leave less flower");
    }

    #[test]
    fn arcs_stay_on_their_circle() {
        let mut pen = Pen::new();
        pen.start((10.0, 0.0)).arc((0.0, 0.0), 10.0, 0.0, 250.0);
        for p in polys(&pen.finish()).iter().flat_map(|p| p.pts.clone()) {
            assert!((geom::dist(p, (0.0, 0.0)) - 10.0).abs() < 0.01, "{p:?}");
        }
        // Curves through any path keep to it too, here a circle again.
        let mut pen = Pen::new();
        pen.curve(|t: f64| (10.0 * t.cos(), 10.0 * t.sin()), 0.0, 6.0, 12);
        for p in polys(&pen.finish()).iter().flat_map(|p| p.pts.clone()) {
            assert!((geom::dist(p, (0.0, 0.0)) - 10.0).abs() < 0.01, "{p:?}");
        }
    }
}
