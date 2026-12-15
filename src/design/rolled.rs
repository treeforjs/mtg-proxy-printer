//! Cones and cylinders unrolled: a lampshade, a party hat, a cup sleeve or a plain cylinder,
//! laid flat as the piece that rolls up into it. The side of a cone with its top cut off
//! unrolls to part of a ring: its middle is where the cone's point would be, its radii are how
//! far the top and bottom edges are from that point along the side, and it's as much of the
//! ring as makes its arcs as long as the circles round the top and the bottom. A cone unrolls
//! to part of a circle, and a cylinder to a rectangle as long as the circle round it.
//!
//! The ends join with an overlap (the piece a little longer, to glue under the other end) or
//! a glue tab along one end, its fold scored. When the piece is too big for the material it's
//! cut in as few pieces as fit, each with its own overlap or tab, to join in a ring.

use std::f64::consts::PI;

use super::Shape;
use super::geom::{self, Affine, Bounds, El, Point};
use super::template::{self, GAP_MM};

/// The most pieces a big one is cut in.
pub const MOST_PIECES: usize = 16;
/// The smallest a diameter or a height can be, in millimetres.
pub const MIN_MM: f64 = 10.0;

/// What's rolled up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    /// A cone with its top cut off, by its top and bottom diameters and height.
    #[default]
    Lampshade,
    /// A cone, by the diameter round its bottom and its height.
    Hat,
    /// A band round a cup, from the cup's measurements.
    Sleeve,
    /// A tube, by its diameter and height.
    Cylinder,
}

impl Form {
    pub const ALL: [Form; 4] = [Form::Lampshade, Form::Hat, Form::Sleeve, Form::Cylinder];

    pub fn label(self) -> &'static str {
        match self {
            Form::Lampshade => "Lampshade",
            Form::Hat => "Party hat",
            Form::Sleeve => "Cup sleeve",
            Form::Cylinder => "Cylinder",
        }
    }
}

/// How the ends are joined.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Join {
    /// One end longer, glued under the other.
    #[default]
    Overlap,
    /// A tab along one end, folded under and glued.
    Tab,
}

impl Join {
    pub const ALL: [Join; 2] = [Join::Overlap, Join::Tab];

    pub fn label(self) -> &'static str {
        match self {
            Join::Overlap => "Overlap",
            Join::Tab => "Glue tab",
        }
    }
}

/// A cone or cylinder's settings, a set for each form so they're kept while switching.
/// Lengths in millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct Rolled {
    pub form: Form,
    /// A lampshade's diameter round its top and its bottom, and its height.
    pub shade: (f64, f64, f64),
    /// A party hat's diameter round its bottom, and its height.
    pub hat: (f64, f64),
    /// The cup a sleeve goes round: its diameter at the rim and at the base, and its height.
    pub cup: (f64, f64, f64),
    /// The sleeve's height, and how far below the rim it starts.
    pub sleeve: (f64, f64),
    /// A cylinder's diameter and height.
    pub tube: (f64, f64),
    pub join: Join,
    /// How wide the overlap (at its widest) or the tab is.
    pub join_w: f64,
    /// The material the pieces are cut from, to split them to fit.
    pub room: (f64, f64),
}

impl Default for Rolled {
    fn default() -> Self {
        Self {
            form: Form::Lampshade,
            shade: (150.0, 250.0, 180.0),
            hat: (120.0, 150.0),
            cup: (90.0, 60.0, 110.0),
            sleeve: (55.0, 20.0),
            tube: (80.0, 100.0),
            join: Join::Overlap,
            join_w: 10.0,
            room: (304.8, 304.8),
        }
    }
}

/// A cone with its top cut off, upright: the diameters round its top and bottom, and how
/// tall it is. A cone's top is 0 across, and a cylinder's the same as its bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frustum {
    pub top: f64,
    pub bottom: f64,
    pub height: f64,
}

impl Rolled {
    /// What's rolled up, as a cone with its top cut off.
    pub fn frustum(&self) -> Result<Frustum, String> {
        let bad = |v: f64| v.is_nan() || v < MIN_MM;
        let f = match self.form {
            Form::Lampshade => {
                let (top, bottom, height) = self.shade;
                if top.is_nan() || top < 0.0 || bad(bottom.max(top)) || bad(height) {
                    return Err(format!("A lampshade needs to be at least {MIN_MM} mm across and {MIN_MM} mm tall."));
                }
                Frustum { top, bottom, height }
            }
            Form::Hat => {
                let (bottom, height) = self.hat;
                if bad(bottom) || bad(height) {
                    return Err(format!("A party hat needs to be at least {MIN_MM} mm across and {MIN_MM} mm tall."));
                }
                Frustum { top: 0.0, bottom, height }
            }
            Form::Sleeve => {
                let (rim, base, cup) = self.cup;
                let (tall, below) = self.sleeve;
                if bad(rim) || bad(base) || bad(cup) {
                    return Err(format!("The cup needs to be at least {MIN_MM} mm across and {MIN_MM} mm tall."));
                }
                if bad(tall) || below.is_nan() || below < 0.0 {
                    return Err(format!("The sleeve needs to be at least {MIN_MM} mm tall."));
                }
                if below + tall > cup + 1e-9 {
                    return Err("The sleeve goes past the bottom of the cup. Make it shorter, or start it nearer the rim.".into());
                }
                // The cup's side is straight from the rim to the base.
                let across = |down: f64| rim + (base - rim) * down / cup;
                Frustum { top: across(below), bottom: across(below + tall), height: tall }
            }
            Form::Cylinder => {
                let (d, height) = self.tube;
                if bad(d) || bad(height) {
                    return Err(format!("A cylinder needs to be at least {MIN_MM} mm across and {MIN_MM} mm tall."));
                }
                Frustum { top: d, bottom: d, height }
            }
        };
        Ok(f)
    }

    fn name(&self) -> &'static str {
        self.form.label()
    }
}

/// What the side of a frustum unrolls to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flat {
    /// Part of a ring round where the cone's point would be: its radii, and how much of the
    /// ring it is, in radians.
    Ring { inner: f64, outer: f64, sweep: f64 },
    /// A rectangle: as long as the circle round the cylinder, and as tall.
    Band { length: f64, height: f64 },
}

/// The side of a frustum laid flat.
pub fn unroll(f: &Frustum) -> Flat {
    let (small, big) = (f.top.min(f.bottom) / 2.0, f.top.max(f.bottom) / 2.0);
    if big - small < 1e-6 {
        return Flat::Band { length: PI * f.bottom, height: f.height };
    }
    // Along the side from the top edge to the bottom one; and from the point it would come
    // to, to each edge.
    let slant = f.height.hypot(big - small);
    let outer = slant * big / (big - small);
    let inner = outer - slant;
    Flat::Ring { inner, outer, sweep: 2.0 * PI * big / outer }
}

/// A point on a circle of radius `r` round the origin, `a` radians round from straight down
/// (towards +x).
fn on(r: f64, a: f64) -> Point {
    (r * a.sin(), r * a.cos())
}

/// An arc of radius `r` round the origin from `a0` to `a1` radians, as curves, from the
/// point at `a0` (not included).
fn arc(r: f64, a0: f64, a1: f64) -> Vec<El> {
    let steps = ((a1 - a0).abs() / (PI / 4.0)).ceil().max(1.0) as u32;
    (0..steps)
        .map(|i| {
            let (a, b) = (a0 + (a1 - a0) * f64::from(i) / f64::from(steps), a0 + (a1 - a0) * f64::from(i + 1) / f64::from(steps));
            let h = 4.0 / 3.0 * ((b - a) / 4.0).tan() * r;
            let (p, q) = (on(r, a), on(r, b));
            El::Cubic((p.0 + h * a.cos(), p.1 - h * a.sin()), (q.0 - h * b.cos(), q.1 + h * b.sin()), q)
        })
        .collect()
}

/// A glue tab `w` wide on the edge from `a` to `b`, on the side `out` points to, its ends
/// sloping in at 45°: its two far corners, `a`'s first.
fn tab(a: Point, b: Point, out: Point, w: f64) -> [Point; 2] {
    let len = geom::dist(a, b).max(1e-9);
    let u = ((b.0 - a.0) / len, (b.1 - a.1) / len);
    let inset = w.min(len / 2.0 - 0.5).max(0.0);
    [(a.0 + out.0 * w + u.0 * inset, a.1 + out.1 * w + u.1 * inset), (b.0 + out.0 * w - u.0 * inset, b.1 + out.1 * w - u.1 * inset)]
}

/// One of `n` pieces of the flat side, joined to the next by `join` `w` wide: its outline,
/// and the fold along its tab, if it has one. A piece of a ring has its middle (where the
/// cone's point would be) at the origin and hangs below it; a piece of a band has its
/// top-left corner there.
pub fn piece(flat: &Flat, n: usize, join: Join, w: f64) -> (Vec<El>, Option<(Point, Point)>) {
    let n = n.max(1) as f64;
    match *flat {
        Flat::Ring { inner, outer, sweep } => {
            let a = sweep / n;
            let (start, end) = (-a / 2.0, a / 2.0);
            // An overlap carries the ring on, as wide as asked at its wide edge.
            let end_cut = if join == Join::Overlap { end + w / outer } else { end };
            let mut d = vec![if inner > 1e-9 { El::Move(on(inner, start)) } else { El::Move((0.0, 0.0)) }, El::Line(on(outer, start))];
            d.extend(arc(outer, start, end_cut));
            let mut fold = None;
            if join == Join::Tab {
                // Along the end from the wide edge in, stopping short of a cone's point.
                let (from, to) = (on(outer, end), on(inner.max((2.0 * w).min(outer / 2.0)), end));
                let out = (end.cos(), -end.sin());
                let [p, q] = tab(from, to, out, w);
                d.extend([El::Line(p), El::Line(q), El::Line(to)]);
                fold = Some((from, to));
            }
            if inner > 1e-9 {
                d.push(El::Line(on(inner, end_cut)));
                d.extend(arc(inner, end_cut, start));
            } else {
                d.push(El::Line((0.0, 0.0)));
            }
            d.push(El::Close);
            (d, fold)
        }
        Flat::Band { length, height } => {
            let l = length / n;
            let right = if join == Join::Overlap { l + w } else { l };
            let mut d = vec![El::Move((0.0, 0.0)), El::Line((right, 0.0))];
            let mut fold = None;
            if join == Join::Tab {
                let [p, q] = tab((l, 0.0), (l, height), (1.0, 0.0), w);
                d.extend([El::Line(p), El::Line(q)]);
                fold = Some(((l, 0.0), (l, height)));
            }
            d.extend([El::Line((right, height)), El::Line((0.0, height)), El::Close]);
            (d, fold)
        }
    }
}

/// What a cone or cylinder comes to: its pieces (each its outline and the fold along its
/// tab), laid out in rows; the side laid flat; how many pieces; and how it's turned to fit.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub frustum: Frustum,
    pub flat: Flat,
    pub pieces: usize,
    pub parts: Vec<Vec<Shape>>,
    /// Whether the pieces fit on the material all together.
    pub together: bool,
}

/// The smallest box round the outline turned some way that fits in `room`, and the turn.
fn fitting(d: &[El], room: (f64, f64)) -> Option<(f64, Bounds)> {
    let polys = geom::flatten(d, 0.1);
    (0..180)
        .map(f64::from)
        .filter_map(|deg| {
            let m = Affine::rotate(deg);
            let pts: Vec<Point> = polys.iter().flat_map(|p| p.pts.iter().map(|&q| m.apply(q))).collect();
            Some((deg, Bounds::of_points(&pts)?))
        })
        .filter(|(_, b)| b.w() <= room.0 + 1e-6 && b.h() <= room.1 + 1e-6)
        .min_by(|a, b| (a.1.w() * a.1.h()).total_cmp(&(b.1.w() * b.1.h())).then(b.1.w().total_cmp(&a.1.w())))
}

/// The cone or cylinder unrolled, in as few pieces as fit the material, each turned to
/// take the least room and laid out in rows across it.
pub fn make(r: &Rolled) -> Result<Made, String> {
    let f = r.frustum()?;
    let w = r.join_w;
    if w.is_nan() || !(2.0..=40.0).contains(&w) {
        return Err(format!("The {} needs to be 2 to 40 mm wide.", r.join.label().to_lowercase()));
    }
    let flat = unroll(&f);
    let (mut n, mut found) = (1, None);
    while n <= MOST_PIECES {
        let (d, fold) = piece(&flat, n, r.join, w);
        if let Some((deg, b)) = fitting(&d, r.room) {
            found = Some((d, fold, deg, b));
            break;
        }
        n += 1;
    }
    let Some((d, fold, deg, b)) = found else {
        return Err(format!("Even in {MOST_PIECES} pieces it doesn't fit on the material. Make it smaller, or choose bigger material under Mat."));
    };
    let turn = Affine::rotate(deg);
    let (across, _) = r.room;
    let (mut x, mut y, mut row_h) = (0.0, 0.0, 0.0_f64);
    let mut parts = Vec::new();
    let mut bottom = 0.0_f64;
    for k in 0..n {
        if x > 0.0 && x + b.w() > across + 1e-6 {
            (x, y) = (0.0, y + row_h + GAP_MM);
            row_h = 0.0;
        }
        let at = turn.then(&Affine::translate(x - b.x0, y - b.y0));
        let name = if n == 1 { r.name().to_owned() } else { format!("{} {}", r.name(), k + 1) };
        let mut part = vec![Shape::from_path(&geom::transform(&d, &at), &name)];
        if let Some((p, q)) = fold {
            part.push(template::folds(&format!("{name} tab"), &[(at.apply(p), at.apply(q))]));
        }
        parts.push(part);
        x += b.w() + GAP_MM;
        row_h = row_h.max(b.h());
        bottom = bottom.max(y + b.h());
    }
    Ok(Made { frustum: f, flat, pieces: n, parts, together: bottom <= r.room.1 + 1e-6 })
}

/// How each piece's ends meet: overlapped or tabbed.
pub fn joining(r: &Rolled, pieces: usize) -> String {
    let what = match (r.join, pieces) {
        (Join::Overlap, 1) => "Roll it up and glue the longer end under the other.",
        (Join::Tab, 1) => "Fold the tab under and glue it inside the other end.",
        (Join::Overlap, _) => "Glue the longer end of each piece under the next, in a ring.",
        (Join::Tab, _) => "Fold each piece's tab under and glue it inside the next piece's end, in a ring.",
    };
    what.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::Op;
    use crate::design::geom::Poly;

    fn near(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    /// How much of the outline runs along the circle of radius `r` round the origin.
    fn along_circle(polys: &[Poly], r: f64) -> f64 {
        polys
            .iter()
            .flat_map(|p| p.cut_points().windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>())
            .filter(|(a, b)| near(a.0.hypot(a.1), r, 0.05) && near(b.0.hypot(b.1), r, 0.05))
            .map(|(a, b)| geom::dist(a, b))
            .sum()
    }

    #[test]
    fn a_lampshade_unrolls_to_arcs_as_long_as_the_circles_round_it() {
        let f = Frustum { top: 150.0, bottom: 250.0, height: 180.0 };
        let Flat::Ring { inner, outer, sweep } = unroll(&f) else { panic!() };
        assert!(near(sweep * outer, PI * 250.0, 1e-9) && near(sweep * inner, PI * 150.0, 1e-9));
        // Its side is as long, top edge to bottom, as the slant of the shade.
        assert!(near(outer - inner, 180f64.hypot(50.0), 1e-9));
        // Laid flat in three pieces with no overlap, the arcs add up to the circles.
        for n in [1, 3] {
            let (d, fold) = piece(&unroll(&f), n, Join::Tab, 10.0);
            let polys = geom::flatten(&d, 0.01);
            assert!(near(n as f64 * along_circle(&polys, outer), PI * 250.0, 0.2), "{n}: {}", along_circle(&polys, outer));
            assert!(near(n as f64 * along_circle(&polys, inner), PI * 150.0, 0.2), "{n}");
            // The tab's fold runs along the end, from the wide edge to the narrow.
            let (a, b) = fold.unwrap();
            assert!(near(a.0.hypot(a.1), outer, 1e-9) && near(b.0.hypot(b.1), inner, 1e-9));
        }
        // An overlap carries the wide edge on by as much as asked.
        let (d, fold) = piece(&unroll(&f), 1, Join::Overlap, 10.0);
        assert!(fold.is_none());
        assert!(near(along_circle(&geom::flatten(&d, 0.01), outer), PI * 250.0 + 10.0, 0.2));
    }

    #[test]
    fn upside_down_it_unrolls_the_same() {
        let up = unroll(&Frustum { top: 150.0, bottom: 250.0, height: 180.0 });
        let down = unroll(&Frustum { top: 250.0, bottom: 150.0, height: 180.0 });
        assert_eq!(up, down);
    }

    #[test]
    fn a_party_hat_unrolls_to_part_of_a_circle_with_a_tab() {
        let r = Rolled { form: Form::Hat, join: Join::Tab, ..Rolled::default() };
        let made = make(&r).unwrap();
        let Flat::Ring { inner, outer, sweep } = made.flat else { panic!() };
        assert!(near(inner, 0.0, 1e-9) && near(outer, 150f64.hypot(60.0), 1e-9));
        assert!(near(sweep * outer, PI * 120.0, 1e-9));
        // One piece, with the fold along its tab scored.
        assert_eq!(made.pieces, 1);
        let [side, tab] = made.parts[0].as_slice() else { panic!("{:?}", made.parts) };
        assert_eq!((side.op, tab.op), (Op::Cut, Op::Score));
        assert!(side.is_closed());
        // The fold is along the side, from the rim towards the point.
        let fold = tab.polys()[0].length();
        assert!(fold > outer - 25.0 && fold < outer, "{fold}");
    }

    #[test]
    fn a_cylinder_unrolls_to_a_rectangle_as_long_as_the_circle_round_it() {
        let f = Frustum { top: 80.0, bottom: 80.0, height: 100.0 };
        assert_eq!(unroll(&f), Flat::Band { length: PI * 80.0, height: 100.0 });
        let made = make(&Rolled { form: Form::Cylinder, join: Join::Overlap, join_w: 8.0, ..Rolled::default() }).unwrap();
        let b = made.parts[0][0].bounds().unwrap();
        // Turned or not, it's the circle and the overlap long, and as tall as the cylinder.
        let (long, short) = (b.w().max(b.h()), b.w().min(b.h()));
        assert!(near(long, PI * 80.0 + 8.0, 0.01) && near(short, 100.0, 0.01), "{b:?}");
    }

    #[test]
    fn a_cup_sleeve_follows_the_side_of_the_cup() {
        // A cup 90 mm across the rim and 60 across the base, 110 mm tall: a sleeve 55 mm
        // tall, 20 mm below the rim.
        let r = Rolled { form: Form::Sleeve, ..Rolled::default() };
        let f = r.frustum().unwrap();
        assert!(near(f.top, 90.0 - 30.0 * 20.0 / 110.0, 1e-9) && near(f.bottom, 90.0 - 30.0 * 75.0 / 110.0, 1e-9));
        assert!(near(f.height, 55.0, 1e-9));
        let Flat::Ring { inner, outer, sweep } = unroll(&f) else { panic!() };
        // Wider at the top, the wide arc goes round the top.
        assert!(near(sweep * outer, PI * f.top, 1e-9) && near(sweep * inner, PI * f.bottom, 1e-9));
        let made = make(&r).unwrap();
        assert_eq!(made.pieces, 1);
        let past = Rolled { sleeve: (100.0, 20.0), ..r };
        assert!(make(&past).unwrap_err().contains("past the bottom"));
    }

    #[test]
    fn too_big_for_the_material_it_comes_in_pieces_that_each_fit() {
        // The lampshade unrolls to about 700 mm across: on a 12 in square, three pieces.
        let r = Rolled::default();
        let made = make(&r).unwrap();
        assert_eq!(made.pieces, 3);
        assert_eq!(made.parts.len(), 3);
        for part in &made.parts {
            let b = part[0].bounds().unwrap();
            assert!(b.w() <= 304.8 + 1e-6 && b.h() <= 304.8 + 1e-6, "{b:?}");
        }
        // Too many to go on the 12 in square together, they go across and down.
        assert!(!made.together);
        assert_eq!(made.parts[1][0].name, "Lampshade 2");
        // On a 24 in roll width they'd go in fewer.
        let wide = make(&Rolled { room: (609.6, 609.6), ..r.clone() }).unwrap();
        assert!(wide.pieces < 3);
        // Nothing fits on a postage stamp.
        assert!(make(&Rolled { room: (20.0, 20.0), ..r.clone() }).is_err());
        assert!(make(&Rolled { shade: (150.0, 250.0, 5.0), ..r.clone() }).is_err());
        assert!(make(&Rolled { join_w: 0.5, ..r }).is_err());
    }
}
