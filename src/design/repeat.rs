//! Repeats: copies of the selection in a grid, or round a circle (or part of one), made as
//! shapes and grouped with it. A group, or several shapes, repeats as one.

use serde::{Deserialize, Serialize};

use super::Design;
use super::geom::{Affine, Bounds, Point};

/// The most rows or columns in a grid.
pub const MOST_ACROSS: u32 = 50;
/// The most round a circle.
pub const MOST_ROUND: u32 = 120;

/// How the copies are laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// In rows and columns.
    #[default]
    Grid,
    /// Round a circle, or part of one.
    Circle,
}

/// How far apart copies in a grid are measured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Spacing {
    /// The space between one copy's edge and the next one's.
    #[default]
    Gap,
    /// From one copy's middle to the next one's.
    Distance,
}

/// How to repeat the selection.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Repeat {
    pub layout: Layout,
    pub rows: u32,
    pub columns: u32,
    pub spacing: Spacing,
    /// Across and down, in millimetres: the gaps between copies or the distances between
    /// them, as `spacing` says.
    pub across: f64,
    pub down: f64,
    /// Every other row moved across by half a step, for bricks or a honeycomb.
    pub stagger: bool,
    /// How many round the circle, the selection itself among them.
    pub count: u32,
    /// From the middle of the circle to the middle of each copy, in millimetres.
    pub radius: f64,
    /// Turned round the selection's own middle, with no circle between the copies: petals
    /// into a flower, a line into a star.
    pub own_centre: bool,
    /// Where the selection is on the circle: degrees clockwise from the top.
    pub start: f64,
    /// Each copy turned as it goes round, so it faces outward as the selection does.
    pub turn: bool,
    /// All the way round; otherwise an arc of `arc` degrees, with the copies spread from one
    /// end of it to the other.
    pub full: bool,
    pub arc: f64,
}

impl Default for Repeat {
    fn default() -> Self {
        Self {
            layout: Layout::Grid,
            rows: 2,
            columns: 3,
            spacing: Spacing::Gap,
            across: 5.0,
            down: 5.0,
            stagger: false,
            count: 6,
            radius: 50.0,
            own_centre: false,
            start: 0.0,
            turn: true,
            full: true,
            arc: 180.0,
        }
    }
}

/// Where one copy goes: turned `turn` degrees clockwise about `about`, then moved by `by`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub turn: f64,
    pub about: Point,
    pub by: Point,
}

impl Place {
    /// From where the selection is to where this copy goes, on the mat.
    pub fn matrix(&self) -> Affine {
        let (ax, ay) = self.about;
        Affine::translate(-ax, -ay).then(&Affine::rotate(self.turn)).then(&Affine::translate(ax + self.by.0, ay + self.by.1))
    }
}

/// A point `r` from `c` in the direction `degrees` clockwise from the top (y down).
fn on_circle(c: Point, r: f64, degrees: f64) -> Point {
    let (s, co) = degrees.to_radians().sin_cos();
    (c.0 + r * s, c.1 - r * co)
}

impl Repeat {
    /// How many there are in all, the selection itself among them.
    pub fn total(&self) -> usize {
        match self.layout {
            Layout::Grid => (self.rows.clamp(1, MOST_ACROSS) * self.columns.clamp(1, MOST_ACROSS)) as usize,
            Layout::Circle => self.count.clamp(1, MOST_ROUND) as usize,
        }
    }

    /// Where each copy goes, for a selection whose box is `b`: not the selection itself,
    /// which stays where it is, first in the grid or at the start of the circle.
    pub fn places(&self, b: &Bounds) -> Vec<Place> {
        let c = b.center();
        let mut out = Vec::new();
        match self.layout {
            Layout::Grid => {
                let (step_x, step_y) = match self.spacing {
                    Spacing::Gap => (b.w() + self.across, b.h() + self.down),
                    Spacing::Distance => (self.across, self.down),
                };
                for row in 0..self.rows.clamp(1, MOST_ACROSS) {
                    let shift = if self.stagger && row % 2 == 1 { step_x / 2.0 } else { 0.0 };
                    for col in 0..self.columns.clamp(1, MOST_ACROSS) {
                        if row == 0 && col == 0 {
                            continue;
                        }
                        out.push(Place { turn: 0.0, about: c, by: (f64::from(col) * step_x + shift, f64::from(row) * step_y) });
                    }
                }
            }
            Layout::Circle => {
                let n = self.count.clamp(1, MOST_ROUND);
                if n < 2 {
                    return out;
                }
                let step = if self.full { 360.0 / f64::from(n) } else { self.arc.clamp(0.0, 360.0) / f64::from(n - 1) };
                let r = if self.own_centre { 0.0 } else { self.radius.max(0.0) };
                // The selection is on the circle at the start, so the circle's middle is
                // the radius away from it, the other way.
                let middle = on_circle(c, -r, self.start);
                for k in 1..n {
                    let at = on_circle(middle, r, self.start + f64::from(k) * step);
                    let turn = if self.turn || self.own_centre { f64::from(k) * step } else { 0.0 };
                    out.push(Place { turn, about: c, by: (at.0 - c.0, at.1 - c.1) });
                }
            }
        }
        out
    }
}

impl Design {
    /// Copies of the shapes (and the groups they're in), placed as `how` says, as one group
    /// with them. Returns every shape in the group, the shapes first; nothing when there are
    /// no copies to make.
    pub fn repeat(&mut self, ids: &[u64], how: &Repeat) -> Vec<u64> {
        let ids = self.with_groups(ids);
        let Some(b) = self.bounds(&ids) else { return Vec::new() };
        let places = how.places(&b);
        if places.is_empty() {
            return Vec::new();
        }
        let mut all = ids.clone();
        all.extend(self.place_copies(&ids, &places));
        self.group(&all);
        all
    }

    /// A copy of the shapes at each place, the copies of each group a group of their own.
    /// Returns the copies' ids, place by place.
    pub fn place_copies(&mut self, ids: &[u64], places: &[Place]) -> Vec<u64> {
        let mut out = Vec::new();
        for p in places {
            let copies = self.duplicate(ids, 0.0);
            if p.turn != 0.0 {
                self.rotate_about(&copies, p.about, p.turn);
            }
            self.move_by(&copies, p.by.0, p.by.1);
            out.extend(copies);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{Kind, Shape};

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn square(d: &mut Design, x: f64, y: f64, size: f64) -> u64 {
        d.add(Shape::new(Kind::Rect { w: size, h: size, corner: 0.0 }, (x, y)))
    }

    /// Where each shape is, and its turn, in drawing order.
    fn spots(d: &Design, ids: &[u64]) -> Vec<(f64, f64, f64)> {
        ids.iter().filter_map(|i| d.get(*i)).map(|s| (s.x, s.y, s.rotation)).collect()
    }

    fn has(spots: &[(f64, f64, f64)], x: f64, y: f64, turn: f64) -> bool {
        spots.iter().any(|&(sx, sy, r)| near(sx, x) && near(sy, y) && near(r.rem_euclid(360.0), turn.rem_euclid(360.0)))
    }

    #[test]
    fn a_grid_has_its_rows_and_columns_the_gap_apart() {
        let mut d = Design::default();
        let id = square(&mut d, 50.0, 50.0, 10.0);
        let how = Repeat { rows: 2, columns: 3, across: 5.0, down: 2.0, ..Repeat::default() };
        assert_eq!(how.total(), 6);
        let all = d.repeat(&[id], &how);
        assert_eq!(all.len(), 6);
        assert_eq!(all[0], id, "the square itself first");
        assert_eq!(d.shapes.len(), 6);
        let at = spots(&d, &all);
        for (x, y) in [(50.0, 50.0), (65.0, 50.0), (80.0, 50.0), (50.0, 62.0), (65.0, 62.0), (80.0, 62.0)] {
            assert!(has(&at, x, y, 0.0), "({x}, {y}) in {at:?}");
        }
        // Measured middle to middle, the distances are the steps.
        let mut d = Design::default();
        let id = square(&mut d, 50.0, 50.0, 10.0);
        let all = d.repeat(&[id], &Repeat { rows: 1, columns: 3, spacing: Spacing::Distance, across: 20.0, ..Repeat::default() });
        let at = spots(&d, &all);
        assert!(has(&at, 70.0, 50.0, 0.0) && has(&at, 90.0, 50.0, 0.0), "{at:?}");
        // One row and one column is no repeat.
        assert!(d.repeat(&[id], &Repeat { rows: 1, columns: 1, ..Repeat::default() }).is_empty());
        assert_eq!(d.shapes.len(), 3);
    }

    #[test]
    fn every_other_row_moves_across_by_half_for_bricks() {
        let mut d = Design::default();
        let id = square(&mut d, 10.0, 10.0, 10.0);
        let all = d.repeat(&[id], &Repeat { rows: 3, columns: 2, across: 0.0, down: 0.0, stagger: true, ..Repeat::default() });
        let at = spots(&d, &all);
        assert_eq!(at.len(), 6);
        for (x, y) in [(10.0, 10.0), (20.0, 10.0), (15.0, 20.0), (25.0, 20.0), (10.0, 30.0), (20.0, 30.0)] {
            assert!(has(&at, x, y, 0.0), "({x}, {y}) in {at:?}");
        }
    }

    /// Where each shape is, and its turn, in a copy of the design with `id` repeated.
    fn repeated(d: &Design, id: u64, how: &Repeat) -> Vec<(f64, f64, f64)> {
        let mut d = d.clone();
        let all = d.repeat(&[id], how);
        spots(&d, &all)
    }

    #[test]
    fn round_a_circle_the_copies_face_outward_or_keep_their_turn() {
        let mut d = Design::default();
        let id = square(&mut d, 100.0, 100.0, 10.0);
        let how = Repeat { layout: Layout::Circle, count: 4, radius: 30.0, start: 0.0, turn: true, ..Repeat::default() };
        // The square is at the top of the circle, so the middle is 30 mm below it.
        let at = repeated(&d, id, &how);
        assert_eq!(at.len(), 4);
        for (x, y, r) in [(100.0, 100.0, 0.0), (130.0, 130.0, 90.0), (100.0, 160.0, 180.0), (70.0, 130.0, 270.0)] {
            assert!(has(&at, x, y, r), "({x}, {y}) turned {r} in {at:?}");
        }
        let at = repeated(&d, id, &Repeat { turn: false, ..how });
        assert!(at.iter().all(|s| near(s.2, 0.0)), "{at:?}");
        assert!(has(&at, 130.0, 130.0, 0.0), "{at:?}");
        // Starting at 3 o'clock, the middle is to the left.
        let at = repeated(&d, id, &Repeat { start: 90.0, ..how });
        assert!(has(&at, 70.0, 130.0, 90.0) && has(&at, 40.0, 100.0, 180.0), "{at:?}");
        // Round its own middle: turned in place.
        let at = repeated(&d, id, &Repeat { count: 3, own_centre: true, turn: false, ..how });
        for r in [0.0, 120.0, 240.0] {
            assert!(has(&at, 100.0, 100.0, r), "turned {r} in {at:?}");
        }
        // An arc of 180°: three copies, from one end to the other.
        let at = repeated(&d, id, &Repeat { count: 3, full: false, arc: 180.0, ..how });
        assert!(has(&at, 130.0, 130.0, 90.0) && has(&at, 100.0, 160.0, 180.0), "{at:?}");
    }

    #[test]
    fn a_group_repeats_as_one_and_everything_ends_up_in_one_group() {
        let mut d = Design::default();
        let a = square(&mut d, 10.0, 10.0, 10.0);
        let b = square(&mut d, 30.0, 10.0, 10.0);
        let other = square(&mut d, 200.0, 200.0, 10.0);
        d.group(&[a, b]);
        // Asking for one of the group repeats the whole group, 30 mm wide.
        let all = d.repeat(&[a], &Repeat { rows: 1, columns: 3, across: 10.0, ..Repeat::default() });
        assert_eq!(all.len(), 6);
        assert_eq!(d.units(&all).len(), 1, "one group");
        assert!(d.get(other).unwrap().group.is_none(), "the rest are left alone");
        let at = spots(&d, &all);
        for x in [10.0, 30.0, 50.0, 70.0, 90.0, 110.0] {
            assert!(has(&at, x, 10.0, 0.0), "{x} in {at:?}");
        }
        // The copies have names and ids of their own.
        let names: Vec<&str> = all.iter().filter_map(|i| d.get(*i)).map(|s| s.name.as_str()).collect();
        let mut unique = names.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), names.len(), "{names:?}");
    }

    #[test]
    fn a_turned_copy_is_the_shape_turned_about_the_circle() {
        let mut d = Design::default();
        let id = d.add(Shape::from_path(&crate::design::geom::parse_svg("M0 0 L20 0 L0 10 Z").unwrap(), "Wedge"));
        let before = d.get(id).unwrap().polys();
        let b = d.bounds(&[id]).unwrap();
        let how = Repeat { layout: Layout::Circle, count: 5, radius: 40.0, start: 30.0, ..Repeat::default() };
        let places = how.places(&b);
        let all = d.repeat(&[id], &how);
        // Each copy's outline is where its place puts the shape's.
        for (copy, p) in all.iter().skip(1).zip(&places) {
            let m = p.matrix();
            let got = d.get(*copy).unwrap().polys();
            for (q, r) in before[0].pts.iter().zip(&got[0].pts) {
                let w = m.apply(*q);
                assert!(near(w.0, r.0) && near(w.1, r.1), "{w:?} {r:?}");
            }
        }
    }

    #[test]
    fn settings_read_what_they_write() {
        let how = Repeat { layout: Layout::Circle, spacing: Spacing::Distance, stagger: true, full: false, ..Repeat::default() };
        let json = serde_json::to_string(&how).unwrap();
        assert_eq!(serde_json::from_str::<Repeat>(&json).unwrap(), how);
        assert_eq!(serde_json::from_str::<Repeat>("{}").unwrap(), Repeat::default());
    }
}
