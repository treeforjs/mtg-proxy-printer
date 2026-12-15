//! Mirror symmetry: what's drawn repeats round a centre, for mandalas and snowflakes. The
//! circle round the centre is cut into as many sectors as there are copies, and each copy is
//! what was drawn turned into the next sector, as a repeat round a circle turns it (see
//! [`super::repeat`]). Mirrored, as in a kaleidoscope, each copy has a twin: the copy
//! reflected across its own sector's line, so six mirrored make a snowflake. The settings are
//! saved with the design, and nothing but the canvas reads them.

use serde::{Deserialize, Serialize};

use super::boolean::Combine;
use super::geom::{self, Affine, Bounds, Point, Poly};
use super::repeat::{Layout, Place, Repeat};
use super::{Design, Shape};

/// The fewest copies round the centre that make a repeat, what's drawn among them.
pub const FEWEST: u32 = 2;
/// The most round the centre.
pub const MOST: u32 = 24;

/// How near, in millimetres, two copies have to be everywhere to lie on each other: more than
/// the curves are flattened by, so a shape that's its own mirror image is found to be.
const SAME_MM: f64 = 0.05;
/// The most points of an outline looked at to tell whether it lies on another.
const MOST_LOOKED_AT: usize = 400;

/// How the copies are made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Join {
    /// Each a shape of its own, grouped with what was drawn, to move and size as one.
    #[default]
    Group,
    /// Welded with what was drawn into one outline, as a snowflake is cut. Lines have no
    /// inside to weld, so they're grouped.
    Weld,
}

/// A design's symmetry, and whether drawing repeats round its centre.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Symmetry {
    /// What's drawn with the pen, freehand or the shapes on the rail repeats round the centre.
    pub on: bool,
    /// How many round the centre, what's drawn among them.
    pub count: u32,
    /// Each copy has a twin mirrored across its sector's line, as in a kaleidoscope.
    pub mirror: bool,
    /// Where the centre is on the mat; none for the middle of the material.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub centre: Option<Point>,
    pub join: Join,
}

impl Default for Symmetry {
    fn default() -> Self {
        Self { on: false, count: 6, mirror: true, centre: None, join: Join::Group }
    }
}

impl Symmetry {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// How many round the centre, what's drawn among them: 1, when nothing repeats, to
    /// [`MOST`].
    pub fn round(&self) -> u32 {
        self.count.clamp(1, MOST)
    }

    /// How many there are in all, what's drawn among them.
    pub fn total(&self) -> usize {
        let round = self.round() as usize;
        if round < FEWEST as usize { 1 } else { round * (1 + usize::from(self.mirror)) }
    }

    /// Whether drawing makes copies: it's on, with more than one round.
    pub fn draws(&self) -> bool {
        self.on && self.round() >= FEWEST
    }

    /// Where the centre is in `design`: where it was put, or the middle of the material.
    pub fn centre_of(&self, design: &Design) -> Point {
        self.centre.unwrap_or_else(|| design.middle())
    }

    /// The turns into the other sectors, about `centre`: a repeat round a circle about its
    /// own middle, there.
    pub fn turns(&self, centre: Point) -> Vec<Place> {
        if self.round() < FEWEST {
            return Vec::new();
        }
        let round = Repeat { layout: Layout::Circle, count: self.round(), own_centre: true, full: true, ..Repeat::default() };
        round.places(&Bounds::new(centre.0, centre.1, centre.0, centre.1))
    }

    /// The mirror across the first sector's line: the line straight up from the centre.
    pub fn mirror_matrix(centre: Point) -> Affine {
        Affine::translate(-centre.0, 0.0).then(&Affine::scale(-1.0, 1.0)).then(&Affine::translate(centre.0, 0.0))
    }

    /// From what's drawn to each copy, about `centre`, but not to what's drawn itself: turned
    /// into each other sector; and, mirrored, its twin across the first sector's line, turned
    /// into each sector too.
    pub fn copies(&self, centre: Point) -> Vec<Affine> {
        let turns: Vec<Affine> = self.turns(centre).iter().map(Place::matrix).collect();
        if turns.is_empty() || !self.mirror {
            return turns;
        }
        let f = Self::mirror_matrix(centre);
        let twins = std::iter::once(f).chain(turns.iter().map(|t| f.then(t)));
        turns.clone().into_iter().chain(twins).collect()
    }

    /// The lines out from the centre, in degrees clockwise from straight up: one between each
    /// sector and the next; mirrored, one halfway along each sector too, as a copy in one and
    /// the twin in the next are mirror images across it. Nothing when nothing repeats.
    pub fn lines(&self) -> Vec<f64> {
        let round = self.round();
        if round < FEWEST {
            return Vec::new();
        }
        let n = if self.mirror { 2 * round } else { round };
        (0..n).map(|k| f64::from(k) * 360.0 / f64::from(n)).collect()
    }
}

/// The outlines moved by `m`.
fn moved(polys: &[Poly], m: &Affine) -> Vec<Poly> {
    polys.iter().map(|p| Poly { pts: p.pts.iter().map(|&q| m.apply(q)).collect(), closed: p.closed }).collect()
}

/// Whether every point of `a` (or of a long outline, every so many) is on `b`.
fn on(a: &[Poly], b: &[Poly]) -> bool {
    let pts: Vec<Point> = a.iter().flat_map(|p| p.pts.iter().copied()).collect();
    let step = pts.len().div_ceil(MOST_LOOKED_AT).max(1);
    pts.iter().step_by(step).all(|&p| geom::distance_to(b, p) <= SAME_MM)
}

/// Whether two outlines lie on each other, so cutting both would cut the same line twice.
fn same(a: &[Poly], b: &[Poly]) -> bool {
    let (Some(ba), Some(bb)) = (Bounds::of_polys(a), Bounds::of_polys(b)) else { return false };
    let near = |x: f64, y: f64| (x - y).abs() <= SAME_MM;
    near(ba.x0, bb.x0) && near(ba.y0, bb.y0) && near(ba.x1, bb.x1) && near(ba.y1, bb.y1) && on(a, b) && on(b, a)
}

impl Design {
    /// Copies of the shapes (and the groups they're in) round the symmetry's centre, as `how`
    /// says, grouped with them or welded with them into one outline. A copy that would lie on
    /// another is left out: a shape that's its own mirror image across a sector's line has no
    /// twin, and one that's the same all round the centre isn't copied at all. Returns every
    /// shape there is of them, the shapes first (just the welded one when it's welded); nothing
    /// when there's nothing to copy, and then nothing has changed.
    pub fn symmetric(&mut self, ids: &[u64], how: &Symmetry) -> Vec<u64> {
        let ids = self.with_groups(ids);
        let centre = how.centre_of(self);
        let turns = how.turns(centre);
        if ids.is_empty() || turns.is_empty() {
            return Vec::new();
        }
        let drawn: Vec<Poly> = self.shapes.iter().filter(|s| ids.contains(&s.id)).flat_map(Shape::polys).collect();
        // Turned far enough, a shape that's the same all round lies on itself: only the turns
        // before that.
        let distinct = turns.iter().position(|p| same(&moved(&drawn, &p.matrix()), &drawn)).unwrap_or(turns.len());
        let turns = turns.get(..distinct).unwrap_or_default();
        let twins = how.mirror && {
            let twin = moved(&drawn, &Symmetry::mirror_matrix(centre));
            !same(&twin, &drawn) && !turns.iter().any(|p| same(&twin, &moved(&drawn, &p.matrix())))
        };
        let mut all = ids.clone();
        all.extend(self.place_copies(&ids, turns));
        if twins {
            let twin = self.duplicate(&ids, 0.0);
            self.flip_about(&twin, centre, true);
            all.extend(twin.iter().copied());
            all.extend(self.place_copies(&twin, turns));
        }
        if all.len() == ids.len() {
            return Vec::new();
        }
        if how.join == Join::Weld
            && let Ok(welded) = self.combine(&all, Combine::Weld)
        {
            // Lines have no inside, so they're left as they are, grouped with the outline.
            let left: Vec<u64> = std::iter::once(welded).chain(all.iter().copied().filter(|i| self.get(*i).is_some())).collect();
            self.group(&left);
            return left;
        }
        self.group(&all);
        all
    }

    /// Add `shape` repeated round the symmetry's centre, as a shape from the rail is: out from
    /// the centre in the first sector (halfway between its lines when mirrored, so it isn't
    /// its own twin), turned as the sector is, and as far out as the copies need to only just
    /// touch, as far as the material has room. Returns every shape there is of it, the shape
    /// first.
    pub fn add_round(&mut self, mut shape: Shape, how: &Symmetry) -> Vec<u64> {
        let (cx, cy) = how.centre_of(self);
        let (w, h) = shape.size();
        let size = w.max(h);
        let turn = if how.mirror { 90.0 / f64::from(how.round()) } else { 0.0 };
        let touching = size / (2.0 * (std::f64::consts::PI / how.total() as f64).sin()).max(1e-9);
        let room = (self.material.w.min(self.material.h) - size) / 2.0;
        let r = touching.min(room).max(size / 2.0);
        let (s, c) = turn.to_radians().sin_cos();
        (shape.x, shape.y, shape.rotation) = (cx + r * s, cy - r * c, turn);
        let id = self.add(shape);
        let all = self.symmetric(&[id], how);
        if all.is_empty() { vec![id] } else { all }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{Kind, boolean, freehand};

    const C: Point = (150.0, 150.0);

    fn near(a: Point, b: Point) -> bool {
        geom::dist(a, b) < 1e-6
    }

    fn sym(count: u32, mirror: bool) -> Symmetry {
        Symmetry { on: true, count, mirror, centre: Some(C), join: Join::Group }
    }

    /// A shape of the outline, where the outline is.
    fn path(d: &mut Design, svg: &str) -> u64 {
        d.add(Shape::from_path(&geom::parse_svg(svg).unwrap(), "Shape"))
    }

    /// The turn of `degrees` clockwise about the centre.
    fn turn(degrees: f64) -> Affine {
        Affine::translate(-C.0, -C.1).then(&Affine::rotate(degrees)).then(&Affine::translate(C.0, C.1))
    }

    /// The reflection across the line out from the centre `degrees` clockwise from straight up.
    fn reflect(degrees: f64) -> Affine {
        turn(-degrees).then(&Symmetry::mirror_matrix(C)).then(&turn(degrees))
    }

    /// Whether some shape of the design lies where `polys` are.
    fn found(d: &Design, ids: &[u64], polys: &[Poly]) -> bool {
        ids.iter().filter_map(|i| d.get(*i)).any(|s| same(&s.polys(), polys))
    }

    #[test]
    fn copies_are_turned_a_whole_turn_over_the_count_apart() {
        let s = sym(6, false);
        let copies = s.copies(C);
        assert_eq!(copies.len(), 5);
        // A point straight up from the centre goes round to each sector's line in turn.
        for (k, m) in (1..).zip(&copies) {
            let a = f64::from(k) * 60.0_f64.to_radians();
            let want = (C.0 + 50.0 * a.sin(), C.1 - 50.0 * a.cos());
            assert!(near(m.apply((C.0, C.1 - 50.0)), want), "{k}: {:?} {want:?}", m.apply((C.0, C.1 - 50.0)));
        }
        assert_eq!(s.lines(), vec![0.0, 60.0, 120.0, 180.0, 240.0, 300.0]);
        assert_eq!(s.total(), 6);
        // Mirrored: a twin of each, and lines halfway between.
        let s = sym(6, true);
        assert_eq!(s.copies(C).len(), 11);
        assert_eq!(s.total(), 12);
        assert_eq!(s.lines().len(), 12);
        assert_eq!(s.lines()[1], 30.0);
    }

    #[test]
    fn each_twin_is_its_copy_reflected_across_the_copys_sector_line() {
        let mut d = Design::default();
        // A wedge off to the right of the line straight up from the centre: like nothing turned
        // or mirrored.
        let id = path(&mut d, "M155 120 L175 100 L160 90 Z");
        let drawn = d.get(id).unwrap().polys();
        let all = d.symmetric(&[id], &sym(6, true));
        assert_eq!(all.len(), 12);
        assert_eq!(all[0], id, "what was drawn comes first");
        assert_eq!(d.shapes.len(), 12);
        assert_eq!(d.units(&all).len(), 1, "grouped");
        for k in 0..6 {
            let a = f64::from(k) * 60.0;
            let copy = moved(&drawn, &turn(a));
            assert!(found(&d, &all, &copy), "the copy turned {a}°");
            let twin = moved(&copy, &reflect(a));
            assert!(found(&d, &all, &twin), "its twin, reflected across the line at {a}°");
            assert!(!same(&copy, &twin));
        }
        // Not mirrored: only the turns.
        let mut d = Design::default();
        let id = path(&mut d, "M155 120 L175 100 L160 90 Z");
        let all = d.symmetric(&[id], &sym(5, false));
        assert_eq!(all.len(), 5);
        for k in 1..5 {
            assert!(found(&d, &all, &moved(&drawn, &turn(f64::from(k) * 72.0))), "{k}");
        }
    }

    #[test]
    fn one_round_makes_nothing() {
        let mut d = Design::default();
        let id = path(&mut d, "M155 120 L175 100 L160 90 Z");
        let before = d.clone();
        for how in [sym(1, false), sym(1, true), sym(0, true)] {
            assert!(d.symmetric(&[id], &how).is_empty());
            assert!(how.copies(C).is_empty() && how.lines().is_empty() && !how.draws());
            assert_eq!(how.total(), 1);
        }
        assert_eq!(d, before);
        assert!(d.symmetric(&[], &sym(6, true)).is_empty());
    }

    #[test]
    fn copies_that_would_lie_on_each_other_are_left_out() {
        // A square straight up from the centre is its own mirror image: no twins to cut twice.
        let mut d = Design::default();
        let id = d.add(Shape::new(Kind::Rect { w: 20.0, h: 20.0, corner: 0.0 }, (C.0, C.1 - 50.0)));
        assert_eq!(d.symmetric(&[id], &sym(6, true)).len(), 6);
        // Off the line, it has.
        let mut d = Design::default();
        let id = d.add(Shape::new(Kind::Rect { w: 20.0, h: 20.0, corner: 0.0 }, (C.0 + 20.0, C.1 - 50.0)));
        assert_eq!(d.symmetric(&[id], &sym(6, true)).len(), 12);
        // A circle on the centre is the same all round: nothing changes.
        let mut d = Design::default();
        let id = d.add(Shape::new(Kind::Ellipse { w: 30.0, h: 30.0 }, C));
        let before = d.clone();
        assert!(d.symmetric(&[id], &sym(6, true)).is_empty());
        assert_eq!(d, before);
        // A square on the centre is the same each quarter turn: one copy turned an eighth.
        let mut d = Design::default();
        let id = d.add(Shape::new(Kind::Rect { w: 20.0, h: 20.0, corner: 0.0 }, C));
        assert_eq!(d.symmetric(&[id], &sym(8, false)).len(), 2);
    }

    /// A freehand loop from over the centre out into the first sector, across the line
    /// straight up and the one halfway along the sector.
    fn petal(d: &mut Design) -> u64 {
        let stroke: Vec<Point> = (0..=72)
            .map(|i| f64::from(i) * 5.0_f64.to_radians())
            .map(|t| {
                // An ellipse 36 mm long and 16 mm across, its long way 15° clockwise from up.
                let (x, y) = (8.0 * t.cos(), -14.0 - 18.0 * t.sin());
                let (s, c) = 15.0_f64.to_radians().sin_cos();
                (C.0 + x * c - y * s, C.1 + x * s + y * c)
            })
            .collect();
        let piece = freehand::fit(&stroke, 0.05, 1.0).unwrap();
        assert!(piece.closed);
        d.add(Shape::from_path(&piece.to_els(), "Shape"))
    }

    #[test]
    fn a_welded_snowflake_is_one_closed_outline() {
        let mut d = Design::default();
        let id = petal(&mut d);
        let how = Symmetry { join: Join::Weld, ..sym(6, true) };
        let all = d.symmetric(&[id], &how);
        assert_eq!(all.len(), 1, "{all:?}");
        assert_eq!(d.shapes.len(), 1);
        let s = d.get(all[0]).unwrap();
        assert!(s.is_closed());
        assert_eq!(boolean::area(s).len(), 1, "one outline, with no holes");
        // Grouped, the twelve petals are shapes of their own.
        let mut d = Design::default();
        let id = petal(&mut d);
        assert_eq!(d.symmetric(&[id], &sym(6, true)).len(), 12);
        // A line has no inside to weld: its copies are grouped.
        let mut d = Design::default();
        let id = path(&mut d, "M150 140 L160 100");
        let all = d.symmetric(&[id], &how);
        assert_eq!(all.len(), 12);
        assert_eq!(d.units(&all).len(), 1);
    }

    #[test]
    fn a_new_shape_goes_out_from_the_centre_and_round_it() {
        let mut d = Design::default();
        let heart = Shape::new(crate::design::Basic::Heart.kind(), (0.0, 0.0));
        let all = d.add_round(heart.clone(), &sym(6, true));
        assert_eq!(all.len(), 12, "a heart halfway across the first sector isn't its own twin");
        // Twelve 50 mm hearts round the centre only just touch.
        let s = d.get(all[0]).unwrap();
        let r = 50.0 / (2.0 * 15.0_f64.to_radians().sin());
        assert!((geom::dist((s.x, s.y), C) - r).abs() < 1e-6 && (s.rotation - 15.0).abs() < 1e-9, "{s:?}");
        // Not mirrored, straight up from the centre; with more than fit, as far out as there's
        // room for.
        let mut d = Design::default();
        let all = d.add_round(heart, &sym(24, false));
        assert_eq!(all.len(), 24);
        let s = d.get(all[0]).unwrap();
        assert!(near((s.x, s.y), (C.0, C.1 - (304.8 - 50.0) / 2.0)) && s.rotation == 0.0, "{s:?}");
    }

    #[test]
    fn settings_read_what_they_write() {
        let how = Symmetry { on: true, count: 12, mirror: false, centre: Some((10.0, 20.5)), join: Join::Weld };
        let json = serde_json::to_string(&how).unwrap();
        assert_eq!(serde_json::from_str::<Symmetry>(&json).unwrap(), how);
        assert_eq!(serde_json::from_str::<Symmetry>("{}").unwrap(), Symmetry::default());
        // A design without symmetry says nothing of it, and one from before reads without it.
        let d = Design::default();
        assert!(!serde_json::to_string(&d).unwrap().contains("symmetry"));
        let d = Design { symmetry: how, ..Design::default() };
        let back: Design = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(back.symmetry, how);
    }
}
