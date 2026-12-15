//! Gift boxes, each cut in one piece with its folds scored and a tab to glue down the side.
//!
//! A pillow box is a flattened tube: two faces side by side, joined by a fold, with the glue
//! tab down the other side. Each end closes with a curved flap on each face, folded in along
//! a scored arc, and the faces bow out between their side folds as the flaps go in. The
//! arcs follow from the box's width and depth (see [`pillow_face`]), so the two flaps at each
//! end meet in the middle of it.
//!
//! A gable box has four walls in a row, as the tuck box has, and a bottom of glued flaps. Over
//! the front and the back, a roof slopes up to a handle with a hole through it, and the ends
//! over the sides are gables, closed by flaps that fold in under the roof.
//!
//! A box with a hinged lid has the same walls and bottom, and a lid on the top of the back,
//! folding over on a scored hinge, with a tuck flap at its front that tucks in behind the
//! front wall over a dust flap on each side.

use std::f64::consts::SQRT_2;

use super::geom::{self, Affine, El, Point};
use super::template::{self, BoxSize};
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

/// A box's four walls in a row, as the tuck box has them (the front, a side, the back and the
/// other side), `h` tall, with a glue tab down the left of the front and a bottom of glued
/// flaps below. Where the walls are across, from the left of the tab.
struct Walls {
    x: [f64; 5],
    d: f64,
    h: f64,
    taper: f64,
}

/// How much shorter the back's bottom flap is than the box is deep, so it lies flat inside
/// the front wall.
const BOTTOM_PLAY_MM: f64 = 1.0;

impl Walls {
    fn new(w: f64, d: f64, h: f64) -> Self {
        let tab = (d * 0.6).clamp(8.0, 15.0);
        let taper = (tab * 0.8).min(h / 4.0);
        Self { x: [tab, tab + w, tab + w + d, tab + 2.0 * w + d, tab + 2.0 * w + 2.0 * d], d, h, taper }
    }

    /// The outline from the top of the last wall's far edge, down it, along the bottom's flaps
    /// and up the glue tab, to just short of the top of the front's near edge.
    ///
    /// The bottom is glued flaps rather than a crash-lock (auto) bottom. A crash-lock's flaps
    /// are glued to each other at angles while the box lies flat, and it springs square only if
    /// that glue is just where it should be: a machine's job. Glued flaps fold in one at a time,
    /// in the order they go, and can be pressed flat from inside. The sides' small flaps fold in
    /// first, then the back's, nearly as deep as the box, and the front's, the whole bottom,
    /// over it and glued to it, so the bottom is two layers of card.
    fn bottom(&self) -> Vec<Point> {
        let [x0, x1, x2, x3, x4] = self.x;
        let (d, h, w) = (self.d, self.h, x1 - x0);
        let (dust, slant) = self.dust();
        let back = d - BOTTOM_PLAY_MM;
        let clip = (back * 0.15).min(w / 4.0).min(4.0);
        vec![
            (x4, h),
            (x4 - slant, h + dust),
            (x3 + slant, h + dust),
            (x3, h),
            (x3 - clip, h + back),
            (x2 + clip, h + back),
            (x2, h),
            (x2 - slant, h + dust),
            (x1 + slant, h + dust),
            (x1, h),
            (x1, h + d),
            (x0, h + d),
            (x0, h),
            (0.0, h - self.taper),
            (0.0, self.taper),
        ]
    }

    /// How far the small flaps on the sides reach, and how much their edges slant in, so they
    /// fold in clear of the flaps beside them: as a tuck box's.
    fn dust(&self) -> (f64, f64) {
        let (d, w) = (self.d, self.x[1] - self.x[0]);
        let dust = (w * 0.4).min(d).min(25.0);
        (dust, (dust * 0.35).min(d * 0.3))
    }

    /// The folds between the walls and the tab, and along the bottom.
    fn folds(&self) -> Vec<(Point, Point)> {
        let [x0, x1, x2, x3, x4] = self.x;
        let h = self.h;
        vec![((x0, 0.0), (x0, h)), ((x1, 0.0), (x1, h)), ((x2, 0.0), (x2, h)), ((x3, 0.0), (x3, h)), ((x0, h), (x4, h))]
    }
}

/// A gable box's size, in millimetres: inside, how wide and deep it is and how tall its walls
/// are up to where the roof starts, and how far the handle stands up above the roof.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gable {
    pub w: f64,
    pub d: f64,
    pub h: f64,
    pub handle: f64,
}

impl Default for Gable {
    fn default() -> Self {
        Self { w: 80.0, d: 50.0, h: 70.0, handle: 35.0 }
    }
}

/// How high a gable box's roof rises over walls `d` apart. Its ends are triangles with equal
/// sides, so the roof slopes at 60°, as steep as gable boxes usually are, and is as long up
/// its slope as the box is deep.
pub fn rise(d: f64) -> f64 {
    d * 3f64.sqrt() / 2.0
}

/// The hole through a gable box's handle, to carry it by: how wide and how tall.
pub fn handle_hole(g: &Gable) -> (f64, f64) {
    ((g.w * 0.6).min(90.0), (g.handle * 0.45).min(25.0))
}

/// How far apart the flaps from a gable box's two ends stay under its roof.
const FLAP_GAP_MM: f64 = 2.0;

/// How far a gable box's dust flap leans away from the edge of the roof beside it, in degrees,
/// as a tuck box's do from its lid: a gap between them for the knife, so the flap folds in
/// clear of the roof.
const FLAP_LEAN_DEG: f64 = 10.0;

/// How a gable box's dust flaps are cut: how far each reaches in under the roof from its slope,
/// how far up from the walls' tops its edge beside the roof goes, and how far across from that
/// roof's edge it meets the line across the top of its gable end.
///
/// Laid flat, each slope of a gable end leans 30° away from the edge of the roof beside it,
/// which runs straight up from the same corner. The dust flap on the slope is the wedge
/// between them, up to the height of the gable's top, less the lean. Folded in under the roof
/// it reaches in from the roof's edge as far as its corner is from the slope; where the box is
/// deep for its width, the two ends' flaps would meet under the roof, so they're cut back along
/// a line beside the slope.
fn dust_flaps(g: &Gable) -> (f64, f64, f64) {
    let r = rise(g.d);
    let lean = FLAP_LEAN_DEG.to_radians().tan();
    // A point `y` up the flap's edge is y/2 from the slope, less what the lean takes off.
    let per = (1.0 - 3f64.sqrt() * lean) / 2.0;
    let reach = (r * per).min((g.w - FLAP_GAP_MM) / 2.0);
    let up = reach / per;
    (reach, up, lean * up + (r - up) / 3f64.sqrt())
}

/// A gable box laid flat: the walls in a row with a glue tab and a glued bottom; over the front
/// and back, the roof, and over it the handle, a hole through it; over each side, a gable end,
/// a triangle with a dust flap on each slope that folds in under the roof. Its outline (holes
/// and all), its folds, and its valley folds, where the roof meets the handle.
pub fn gable_box(g: &Gable) -> Result<Vec<Shape>, String> {
    template::too_small("A gable box", &[g.w, g.d, g.h, g.handle])?;
    let walls = Walls::new(g.w, g.d, g.h);
    let [x0, x1, x2, x3, _] = walls.x;
    let (s, r) = (g.d, rise(g.d));
    let top = -s - g.handle;
    let round = (g.handle / 4.0).min(g.w / 8.0).min(8.0);
    let (_, up, across) = dust_flaps(g);
    let lean = FLAP_LEAN_DEG.to_radians().tan() * up;
    // The roof and handle over the front or the back, from `a` across to `b`, ending at the
    // foot of its far edge.
    let roof = |a: f64, b: f64, pts: &mut Vec<Point>| {
        pts.push((a, top + round));
        pts.extend(template::arc((a + round, top + round), round, 180.0, 270.0));
        pts.push((b - round, top));
        pts.extend(template::arc((b - round, top + round), round, 270.0, 360.0));
        pts.push((b, 0.0));
    };
    // A gable end over a side from `a`: up the edge of its left dust flap, round the flaps and
    // the top, and down the edge of its right one.
    let gable = |a: f64, pts: &mut Vec<Point>| {
        let cut_back = up < r - 1e-9;
        pts.push((a + lean, -up));
        if cut_back {
            pts.push((a + across, -r));
        }
        pts.push((a + g.d / 2.0, -r));
        if cut_back {
            pts.push((a + g.d - across, -r));
        }
        pts.extend([(a + g.d - lean, -up), (a + g.d, 0.0)]);
    };
    let mut pts = vec![(x0, 0.0)];
    roof(x0, x1, &mut pts);
    gable(x1, &mut pts);
    roof(x2, x3, &mut pts);
    gable(x3, &mut pts);
    pts.extend(walls.bottom());
    // One outline with the handles' holes in it.
    let (hw, hh) = handle_hole(g);
    let mut outline = template::cut("Gable box", &pts).world();
    for (a, b) in [(x0, x1), (x2, x3)] {
        let at = Affine::translate((a + b) / 2.0, -s - g.handle / 2.0);
        outline.extend(geom::transform(&geom::rect(hw, hh, hh / 2.0), &at));
    }
    let mut lines = walls.folds();
    lines.extend([((x0, 0.0), (x1, 0.0)), ((x2, 0.0), (x3, 0.0))]);
    for a in [x1, x3] {
        let apex = (a + g.d / 2.0, -r);
        lines.extend([((a, 0.0), apex), (apex, (a + g.d, 0.0))]);
    }
    let valleys = [((x0, -s), (x1, -s)), ((x2, -s), (x3, -s))];
    Ok(vec![Shape::from_path(&outline, "Gable box"), template::folds("Gable box folds", &lines), template::folds("Gable box valley folds", &valleys)])
}

/// How thick the card a box is cut from is taken to be, in millimetres. Materials don't say how
/// thick they are, so it's heavy card stock's (100–110 lb cover is about 0.35 mm), a little
/// over: on thinner card a lid only closes a little looser.
pub const CARD_MM: f64 = 0.4;

/// How much deeper a hinged lid is than its box: a card's thickness for the back wall and one
/// for the front, so it closes over the tops of both and its tuck flap folds down round the
/// front wall's edge, behind it, rather than catching on it.
pub const LID_OVER_MM: f64 = 2.0 * CARD_MM;

/// How long a hinged lid's tuck flap is, for a box `b`: no longer than the front wall it tucks
/// in behind.
pub fn tuck_flap(b: &BoxSize) -> f64 {
    (b.d * 0.5).clamp(8.0, 25.0).min(b.h * 0.8)
}

/// A box with a hinged lid laid flat: the walls in a row with a glue tab and a glued bottom; the
/// lid on the top of the back, [`LID_OVER_MM`] deeper than the box, with a tuck flap at its
/// front a little narrower than it, to go in between the sides; and a dust flap on top of each
/// side, to fold in under it. Its outline and folds.
pub fn hinged_box(b: &BoxSize) -> Result<Vec<Shape>, String> {
    template::too_small("A box", &[b.w, b.d, b.h])?;
    let walls = Walls::new(b.w, b.d, b.h);
    let [x0, x1, x2, x3, x4] = walls.x;
    let lid = b.d + LID_OVER_MM;
    let (dust, slant) = walls.dust();
    let tongue = tuck_flap(b);
    let inset = 1.0;
    let r = (tongue * 0.5).min(b.w / 2.0 - inset - 0.5);
    // The front's top is a plain edge for the lid to close over; then a side's dust flap.
    let mut pts = vec![(x0, 0.0), (x1, 0.0), (x1 + slant, -dust), (x2 - slant, -dust), (x2, 0.0)];
    // The lid on the back, with its tuck flap.
    pts.extend([(x2, -lid), (x2 + inset, -lid), (x2 + inset, -lid - tongue + r)]);
    pts.extend(template::arc((x2 + inset + r, -lid - tongue + r), r, 180.0, 270.0));
    pts.push((x3 - inset - r, -lid - tongue));
    pts.extend(template::arc((x3 - inset - r, -lid - tongue + r), r, 270.0, 360.0));
    // The other side's dust flap, and round the bottom.
    pts.extend([(x3 - inset, -lid), (x3, -lid), (x3, 0.0), (x3 + slant, -dust), (x4 - slant, -dust), (x4, 0.0)]);
    pts.extend(walls.bottom());
    let mut lines = walls.folds();
    lines.extend([((x1, 0.0), (x4, 0.0)), ((x2 + inset, -lid), (x3 - inset, -lid))]);
    Ok(vec![template::cut("Box with a hinged lid", &pts), template::folds("Box with a hinged lid folds", &lines)])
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

    /// Edges of the loops that cross one another, or themselves.
    fn all_crossings(loops: &[Poly]) -> usize {
        let edges: Vec<Vec<(Point, Point)>> = loops
            .iter()
            .map(|l| {
                let mut pts = l.pts.clone();
                pts.dedup_by(|a, b| dist(*a, *b) < 1e-9);
                if pts.len() > 1 && dist(pts[0], pts[pts.len() - 1]) < 1e-9 {
                    pts.pop();
                }
                let n = pts.len();
                (0..n).map(|i| (pts[i], pts[(i + 1) % n])).collect()
            })
            .collect();
        let mut count = 0;
        for (i, a) in edges.iter().enumerate() {
            for (j, b) in edges.iter().enumerate().skip(i) {
                for (k, e) in a.iter().enumerate() {
                    for (m, f) in b.iter().enumerate() {
                        if i == j && (m <= k + 1 || (k == 0 && m == a.len() - 1)) {
                            continue;
                        }
                        if cross(e.0, e.1, f.0, f.1) {
                            count += 1;
                        }
                    }
                }
            }
        }
        count
    }

    fn has(poly: &Poly, p: Point) -> bool {
        poly.pts.iter().any(|q| dist(*q, p) < 1e-6)
    }

    fn gable(g: &Gable) -> [Shape; 3] {
        <[Shape; 3]>::try_from(gable_box(g).unwrap()).unwrap()
    }

    /// How far `p` is from the line through `a` and `b`.
    fn from_line(p: Point, a: Point, b: Point) -> f64 {
        ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)).abs() / dist(a, b)
    }

    #[test]
    fn a_gable_box_is_its_walls_roof_and_handle_with_its_ends_pitched() {
        let g = Gable::default();
        let [outline, folds, valleys] = gable(&g);
        assert_eq!((outline.op, folds.op, valleys.op), (Op::Cut, Op::Score, Op::Score));
        let loops = outline.polys();
        assert_eq!(loops.len(), 3, "the outline and a hole through each half of the handle");
        let walls = Walls::new(g.w, g.d, g.h);
        let [x0, x1, x2, x3, x4] = walls.x;
        // Across: the tab, two fronts and two sides. Down: the handle, the roof as long up its
        // slope as the box is deep, the walls, and the bottom as deep as the box.
        let b = outline.bounds().unwrap();
        assert!(near(b.w(), x4, 1e-9) && near(b.x0, 0.0, 1e-9), "{b:?}");
        assert!(near(b.y0, -g.d - g.handle, 1e-9) && near(b.y1, g.h + g.d, 1e-9), "{b:?}");
        // The folds: between the walls and at the tab, along the bottom, where the roof meets
        // the front and the back, and the gable ends' slopes, where the dust flaps fold in.
        let lines = folds.polys();
        assert_eq!(lines.len(), 5 + 2 + 4);
        // The valley folds, where the roof meets the handle, as wide as the front and back.
        let ridges = valleys.polys();
        assert_eq!(ridges.len(), 2);
        for (r, a) in ridges.iter().zip([x0, x2]) {
            assert!(r.pts.len() == 2 && dist(r.pts[0], (a, -g.d)) < 1e-9 && dist(r.pts[1], (a + g.w, -g.d)) < 1e-9, "{r:?}");
        }
        // Each gable end rises to a point over the middle of its side, as high as the roof,
        // and its dust flaps are cut from the roof beside them right down to the walls' tops,
        // leaning away from it.
        for a in [x1, x3] {
            assert!(has(&loops[0], (a + g.d / 2.0, -rise(g.d))));
        }
        let (_, up, _) = dust_flaps(&g);
        let lean = FLAP_LEAN_DEG.to_radians().tan() * up;
        for x in [x1, x2, x3, x4] {
            assert!(has(&loops[0], (x, 0.0)), "{x}");
        }
        for x in [x1, x3] {
            assert!(has(&loops[0], (x + lean, -up)) && has(&loops[0], (x + g.d - lean, -up)), "{x}");
        }
        // The holes are the same size, as far above the ridge and centred: back to back, they
        // line up.
        let holes: Vec<Bounds> = loops[1..].iter().map(|l| Bounds::of_points(&l.pts).unwrap()).collect();
        let (hw, hh) = handle_hole(&g);
        for (h, a) in holes.iter().zip([x0, x2]) {
            assert!(near(h.w(), hw, 0.01) && near(h.h(), hh, 0.01), "{h:?}");
            assert!(near(h.center().0, a + g.w / 2.0, 1e-6) && near(h.center().1, -g.d - g.handle / 2.0, 1e-6), "{h:?}");
        }
    }

    #[test]
    fn a_gable_box_s_edges_that_meet_are_as_long_as_each_other() {
        for g in [Gable::default(), Gable { w: 40.0, d: 25.0, h: 30.0, handle: 20.0 }, Gable { w: 30.0, d: 80.0, h: 60.0, handle: 40.0 }] {
            let [outline, folds, _] = gable(&g);
            let outer = std::slice::from_ref(&outline.polys()[0]).to_vec();
            let on = |p: Point| geom::distance_to(&outer, p) < 1e-9;
            let walls = Walls::new(g.w, g.d, g.h);
            let [x0, x1, x2, x3, x4] = walls.x;
            // The roof's side edges run up from the walls' tops past the ridge, the box's depth
            // up the slope; the gable ends' slopes they close against are as long, and they
            // meet at the ridge: the roof rises as high as the gable ends over half the depth.
            let r = rise(g.d);
            assert!(near((g.d / 2.0).hypot(r), g.d, 1e-9));
            let slopes: Vec<Poly> =
                folds.polys().into_iter().filter(|l| (l.pts[0].0 - l.pts[1].0).abs() > 1e-9 && (l.pts[0].1 - l.pts[1].1).abs() > 1e-9).collect();
            assert_eq!(slopes.len(), 4);
            for f in &slopes {
                assert!(near(dist(f.pts[0], f.pts[1]), g.d, 1e-9), "{f:?}");
                assert!(f.pts.iter().any(|&p| on(p) && near(p.1, -r, 1e-9)), "{f:?} rises to its gable's top");
            }
            for a in [x0, x1, x2, x3] {
                assert!(on((a, -g.d)), "the roof's edge reaches the ridge at {a}");
            }
            // Each dust flap, folded in under the roof, reaches in from the roof's edge as far
            // as its farthest corner is from its slope: no further than halfway across less a
            // little, so the two ends' flaps don't meet. It goes no higher than the gable's top.
            let (reach, up, across) = dust_flaps(&g);
            assert!(reach <= (g.w - FLAP_GAP_MM) / 2.0 + 1e-9 && up <= r + 1e-9, "{g:?}");
            let lean = FLAP_LEAN_DEG.to_radians().tan() * up;
            for a in [x1, x3] {
                let (foot, apex, far) = ((a, 0.0), (a + g.d / 2.0, -r), (a + g.d, 0.0));
                for (corner, top, slope) in
                    [((a + lean, -up), (a + across, -r), (foot, apex)), ((a + g.d - lean, -up), (a + g.d - across, -r), (far, apex))]
                {
                    assert!(has(&outer[0], corner) && has(&outer[0], top), "{g:?}");
                    assert!(near(from_line(corner, slope.0, slope.1), reach, 1e-9), "{g:?}");
                    assert!(from_line(top, slope.0, slope.1) <= reach + 1e-9, "{g:?}");
                }
            }
            // The tab is as long as the free edge of the last side it's glued under.
            assert!(on((x4, 0.0)) && has(&outer[0], (x4, g.h)));
            assert!(has(&outer[0], (0.0, walls.taper)) && has(&outer[0], (0.0, g.h - walls.taper)));
            // The bottom: the front's flap as wide as the back wall it meets and as deep as the
            // sides; the back's inside it a little shorter.
            assert!(has(&outer[0], (x0, g.h + g.d)) && has(&outer[0], (x1, g.h + g.d)));
            assert!(near(x1 - x0, x3 - x2, 1e-9) && near(x2 - x1, g.d, 1e-9) && near(x4 - x3, g.d, 1e-9));
            let back = outer[0].pts.iter().filter(|p| p.0 > x2 && p.0 < x3).map(|p| p.1).fold(f64::MIN, f64::max);
            assert!(near(back, g.h + g.d - BOTTOM_PLAY_MM, 1e-9), "{back}");
        }
    }

    #[test]
    fn nothing_in_a_gable_box_overlaps() {
        for g in [
            Gable::default(),
            Gable { w: 15.0, d: 15.0, h: 15.0, handle: 15.0 },
            Gable { w: 120.0, d: 30.0, h: 40.0, handle: 60.0 },
            Gable { w: 30.0, d: 90.0, h: 40.0, handle: 20.0 },
        ] {
            let [outline, folds, valleys] = gable(&g);
            let loops = outline.polys();
            assert_eq!(all_crossings(&loops), 0, "{g:?}");
            for hole in &loops[1..] {
                assert!(hole.pts.iter().all(|p| geom::inside(&loops[..1], *p)), "{g:?}");
            }
            let mut lines = folds.polys();
            lines.extend(valleys.polys());
            folds_inside(&loops, &lines);
        }
    }

    fn hinged(b: &BoxSize) -> [Shape; 2] {
        <[Shape; 2]>::try_from(hinged_box(b).unwrap()).unwrap()
    }

    /// The fold from `a` to `b`, if there's one.
    fn fold(lines: &[Poly], a: Point, b: Point) -> bool {
        lines.iter().any(|l| l.pts.len() == 2 && dist(l.pts[0], a) < 1e-9 && dist(l.pts[1], b) < 1e-9)
    }

    #[test]
    fn a_hinged_lid_is_on_the_back_two_card_thicknesses_deeper_than_the_box() {
        let b = BoxSize { w: 70.0, d: 50.0, h: 40.0 };
        let [outline, folds] = hinged(&b);
        assert_eq!((outline.op, folds.op), (Op::Cut, Op::Score));
        assert!(near(LID_OVER_MM, 0.8, 1e-9));
        let walls = Walls::new(b.w, b.d, b.h);
        let [x0, x1, x2, x3, x4] = walls.x;
        let loops = outline.polys();
        assert_eq!(loops.len(), 1);
        let outer = &loops[0];
        let lid = b.d + LID_OVER_MM;
        // The hinge on the top of the back, the dust flaps' folds either side of it, and the
        // tuck flap's, a little narrower than the lid so it goes in between the sides.
        let lines = folds.polys();
        assert_eq!(lines.len(), 5 + 2);
        assert!(fold(&lines, (x1, 0.0), (x4, 0.0)), "the hinge, and the dust flaps' folds");
        assert!(fold(&lines, (x2 + 1.0, -lid), (x3 - 1.0, -lid)), "the tuck flap's");
        assert!(has(outer, (x2, -lid)) && has(outer, (x3, -lid)));
        // Down: the tuck flap, the lid, the walls and the bottom as deep as the box.
        let ob = outline.bounds().unwrap();
        assert!(near(ob.w(), x4, 1e-9) && near(ob.x0, 0.0, 1e-9), "{ob:?}");
        assert!(near(ob.y0, -lid - tuck_flap(&b), 1e-9) && near(ob.y1, b.h + b.d, 1e-9), "{ob:?}");
        // Nothing on top of the front: the lid closes over its edge.
        assert!(outer.pts.iter().filter(|p| p.0 > x0 + 1e-9 && p.0 < x1 - 1e-9).all(|p| p.1 >= -1e-9), "the front's top is a plain edge");
    }

    #[test]
    fn a_hinged_box_s_edges_that_meet_are_as_long_as_each_other() {
        for b in [BoxSize { w: 70.0, d: 50.0, h: 40.0 }, BoxSize { w: 20.0, d: 60.0, h: 15.0 }, BoxSize { w: 90.0, d: 15.0, h: 80.0 }] {
            let [outline, folds] = hinged(&b);
            let outer = &outline.polys()[0];
            let walls = Walls::new(b.w, b.d, b.h);
            let [x0, x1, x2, x3, x4] = walls.x;
            let lid = b.d + LID_OVER_MM;
            // The hinge is the back's top, as wide as the lid; the lid's sides close over the
            // sides' tops, a card's thickness either end longer than them.
            assert!(has(outer, (x2, 0.0)) && has(outer, (x3, 0.0)) && has(outer, (x2, -lid)) && has(outer, (x3, -lid)));
            assert!(near(x3 - x2, x1 - x0, 1e-9) && near(lid - (x2 - x1), 2.0 * CARD_MM, 1e-9));
            // The dust flaps fold along the sides' tops, as deep as the box, and fit under the
            // lid; the tuck flap goes in no further than the front is high.
            let dust = outer.pts.iter().filter(|p| p.0 > x1 && p.0 < x2).map(|p| -p.1).fold(0.0, f64::max);
            assert!(dust > 0.0 && dust < lid && 2.0 * dust < b.w, "{b:?}: {dust}");
            assert!(tuck_flap(&b) < b.h);
            // The tab is as long as the free edge of the last side it's glued under.
            assert!(has(outer, (x4, 0.0)) && has(outer, (x4, b.h)));
            assert!(has(outer, (0.0, walls.taper)) && has(outer, (0.0, b.h - walls.taper)));
            // The bottom's front flap meets the back as wide as it, and the sides as deep.
            assert!(has(outer, (x0, b.h + b.d)) && has(outer, (x1, b.h + b.d)));
            assert!(near(x2 - x1, b.d, 1e-9) && near(x4 - x3, b.d, 1e-9));
            assert!(fold(&folds.polys(), (x0, b.h), (x4, b.h)));
        }
    }

    #[test]
    fn nothing_in_a_hinged_box_overlaps() {
        for b in [
            BoxSize { w: 70.0, d: 50.0, h: 40.0 },
            BoxSize { w: 15.0, d: 15.0, h: 15.0 },
            BoxSize { w: 150.0, d: 20.0, h: 20.0 },
            BoxSize { w: 20.0, d: 100.0, h: 30.0 },
        ] {
            let [outline, folds] = hinged(&b);
            let loops = outline.polys();
            assert_eq!(loops.len(), 1);
            assert_eq!(all_crossings(&loops), 0, "{b:?}");
            folds_inside(&loops, &folds.polys());
        }
        assert!(hinged_box(&BoxSize { w: 70.0, d: 14.0, h: 40.0 }).is_err());
    }
}
