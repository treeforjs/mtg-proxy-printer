//! Offset: a new outline a set distance outside the selection (or inside it), as a sticker's
//! border or a shadow layer is made.

use i_overlay::mesh::float::outline::offset::OutlineOffset;
use i_overlay::mesh::float::stroke::offset::StrokeOffset;
use i_overlay::mesh::float::style::{LineCap, LineJoin, OutlineStyle, StrokeStyle};
use serde::{Deserialize, Serialize};

use super::boolean::{self, Area, Pt};
use super::geom::TOLERANCE_MM;
use super::{COLOURS, Design, Shape};

/// The corners an offset outline has where the shape's outline turns outwards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Corners {
    #[default]
    Round,
    Sharp,
}

/// How to offset the selection.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Offset {
    /// How far out the new outline is, in millimetres; less than nothing is inside.
    pub distance: f64,
    pub corners: Corners,
    /// Offset the shapes as one outline, joined where their offsets meet, rather than an
    /// outline for each.
    pub together: bool,
}

impl Default for Offset {
    fn default() -> Self {
        Self { distance: 3.0, corners: Corners::Round, together: true }
    }
}

/// The furthest an outline can be offset, in or out, in millimetres.
pub const MAX_OFFSET_MM: f64 = 100.0;

/// Corners sharper than this (about 30°) are cut off square rather than drawn out to a long
/// spike, as drawing programs do.
const MITER_RADIANS: f64 = 0.5;

/// The turn a round corner takes in each straight step, so the steps stay within the
/// tolerance of a true circle of radius `distance`.
fn round_step(distance: f64) -> f64 {
    (8.0 * TOLERANCE_MM / distance.abs().max(1e-6)).sqrt()
}

/// The area `distance` out from `area` (in, when it's less than nothing).
pub fn grown(area: &Area, distance: f64, corners: Corners) -> Area {
    if area.is_empty() || distance == 0.0 || !distance.is_finite() {
        return area.clone();
    }
    let join = match corners {
        Corners::Round => LineJoin::Round(round_step(distance)),
        Corners::Sharp => LineJoin::Miter(MITER_RADIANS),
    };
    boolean::tidy(area.outline(&OutlineStyle::new(distance).line_join(join)))
}

/// A band `distance` either side of each line, with round ends (square ones for sharp
/// corners). Lines have no inside to shrink, so a distance of nothing or less gives nothing.
pub fn around(lines: &[Vec<Pt>], distance: f64, corners: Corners) -> Area {
    if lines.is_empty() || distance <= 0.0 || !distance.is_finite() {
        return Vec::new();
    }
    let (cap, join) = match corners {
        Corners::Round => (LineCap::Round(round_step(distance)), LineJoin::Round(round_step(distance))),
        Corners::Sharp => (LineCap::Square, LineJoin::Miter(MITER_RADIANS)),
    };
    let style = StrokeStyle::new(2.0 * distance).line_join(join).start_cap(cap.clone()).end_cap(cap);
    boolean::union(&[boolean::tidy(lines.stroke(style, false))])
}

/// The open outlines of the shape: lines, and drawings that don't close.
fn lines(shape: &Shape) -> Vec<Vec<Pt>> {
    shape
        .polys()
        .into_iter()
        .filter(|p| !p.closed && p.pts.len() >= 2)
        .map(|p| p.pts.iter().map(|&(x, y)| [x, y]).collect::<Vec<Pt>>())
        .filter(|c| c.iter().all(|p| p[0].is_finite() && p[1].is_finite()))
        .collect()
}

impl Design {
    /// A colour none of the shapes has, or failing that one none of `these` has.
    pub(super) fn colour_of_its_own(&self, these: &[Shape]) -> [u8; 3] {
        let free = |shapes: &[Shape]| COLOURS.iter().find(|c| !shapes.iter().any(|s| s.colour == **c)).copied();
        free(&self.shapes).or_else(|| free(these)).unwrap_or(COLOURS[0])
    }

    /// Add an outline `how.distance` out from the selected shapes (or in, when it's less than
    /// nothing), just behind them and in a colour of its own: as one outline round them all
    /// when `how.together`, or one for each shape. Returns the new shapes' ids, or why there
    /// are none.
    pub fn offset(&mut self, ids: &[u64], how: &Offset) -> Result<Vec<u64>, String> {
        let all = self.with_groups(ids);
        let chosen: Vec<Shape> = self.shapes.iter().filter(|s| all.contains(&s.id)).cloned().collect();
        if chosen.is_empty() {
            return Err("Select the shapes to offset first.".into());
        }
        let sets: Vec<Vec<&Shape>> = if how.together { vec![chosen.iter().collect()] } else { chosen.iter().map(|s| vec![s]).collect() };
        let distance = how.distance.clamp(-MAX_OFFSET_MM, MAX_OFFSET_MM);
        let colour = self.colour_of_its_own(&chosen);
        let mut new = Vec::new();
        for set in sets {
            let area = boolean::union(&set.iter().map(|s| boolean::area(s)).collect::<Vec<_>>());
            let lines: Vec<Vec<Pt>> = set.iter().flat_map(|s| lines(s)).collect();
            let out = boolean::union(&[grown(&area, distance, how.corners), around(&lines, distance, how.corners)]);
            let Some(bottom) = set.first() else { continue };
            if out.is_empty() {
                continue;
            }
            let mut s = Shape::from_path(&boolean::path(&out), "Offset");
            s.colour = colour;
            s.id = self.new_id();
            new.push((bottom.id, s));
        }
        if new.is_empty() {
            return Err(if distance < 0.0 {
                "Shrunk that far, nothing is left. Try a smaller distance.".into()
            } else {
                "There's nothing to offset: lines need a distance of more than nothing.".into()
            });
        }
        Ok(self.put_by(&[], new, true))
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use super::*;
    use crate::design::boolean::size;
    use crate::design::text::Text;
    use crate::design::{Kind, geom};

    fn near(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() < tol
    }

    fn square(d: &mut Design, x: f64, y: f64, size: f64) -> u64 {
        d.add(Shape::new(Kind::Rect { w: size, h: size, corner: 0.0 }, (x, y)))
    }

    fn area_of(d: &Design, id: u64) -> f64 {
        size(&boolean::area(d.get(id).unwrap()))
    }

    fn by(distance: f64, corners: Corners, together: bool) -> Offset {
        Offset { distance, corners, together }
    }

    #[test]
    fn outlines_grow_with_round_or_sharp_corners() {
        let mut d = Design::default();
        let s = square(&mut d, 50.0, 50.0, 20.0);
        let round = d.offset(&[s], &by(5.0, Corners::Round, true)).unwrap();
        // 30 mm square, its corners rounded to a 5 mm radius.
        assert!(near(area_of(&d, round[0]), 900.0 - (4.0 - PI) * 25.0, 0.6), "{}", area_of(&d, round[0]));
        let sharp = d.offset(&[s], &by(5.0, Corners::Sharp, true)).unwrap();
        assert!(near(area_of(&d, sharp[0]), 900.0, 1e-6), "{}", area_of(&d, sharp[0]));
        let b = d.get(sharp[0]).unwrap().bounds().unwrap();
        assert!(near(b.x0, 35.0, 1e-6) && near(b.y1, 65.0, 1e-6), "{b:?}");
        // A circle stays a circle.
        let c = d.add(Shape::new(Kind::Ellipse { w: 20.0, h: 20.0 }, (150.0, 150.0)));
        let ring = d.offset(&[c], &by(5.0, Corners::Round, true)).unwrap();
        assert!(near(area_of(&d, ring[0]), PI * 225.0, 1.5), "{}", area_of(&d, ring[0]));
    }

    #[test]
    fn outlines_shrink_until_nothing_is_left() {
        let mut d = Design::default();
        let s = square(&mut d, 50.0, 50.0, 20.0);
        let inner = d.offset(&[s], &by(-5.0, Corners::Round, true)).unwrap();
        assert!(near(area_of(&d, inner[0]), 100.0, 1e-6), "{}", area_of(&d, inner[0]));
        let before = d.clone();
        let err = d.offset(&[s], &by(-12.0, Corners::Round, true)).unwrap_err();
        assert!(err.contains("nothing is left"), "{err}");
        assert_eq!(d, before);
    }

    #[test]
    fn holes_shrink_as_the_outline_grows() {
        let mut d = Design::default();
        let mut frame = geom::rect(40.0, 40.0, 0.0);
        frame.extend(geom::rect(20.0, 20.0, 0.0));
        let f = d.add(Shape::new(Kind::Path { d: frame }, (100.0, 100.0)));
        let id = d.offset(&[f], &by(5.0, Corners::Sharp, true)).unwrap()[0];
        assert!(near(area_of(&d, id), 2500.0 - 100.0, 1e-6), "{}", area_of(&d, id));
        let polys = d.get(id).unwrap().polys();
        assert!(!geom::inside(&polys, (100.0, 100.0)), "a smaller hole");
        assert!(geom::inside(&polys, (106.0, 100.0)) && geom::inside(&polys, (78.0, 78.0)));
        // Offset far enough, the hole closes up.
        let id = d.offset(&[f], &by(10.5, Corners::Round, true)).unwrap()[0];
        assert_eq!(d.get(id).unwrap().polys().len(), 1);
    }

    #[test]
    fn shapes_offset_together_or_each_on_its_own() {
        let mut d = Design::default();
        let a = square(&mut d, 50.0, 50.0, 20.0);
        let b = square(&mut d, 76.0, 50.0, 20.0); // 6 mm apart
        let above = square(&mut d, 200.0, 200.0, 10.0);
        let colours: Vec<[u8; 3]> = d.shapes.iter().map(|s| s.colour).collect();
        let one = d.offset(&[a, b], &by(5.0, Corners::Sharp, true)).unwrap();
        assert_eq!(one.len(), 1);
        let s = d.get(one[0]).unwrap();
        assert_eq!(s.polys().len(), 1, "their offsets meet in the gap and join");
        assert!(!colours.contains(&s.colour), "a colour of its own");
        assert_eq!(s.name, "Offset");
        assert_eq!(d.shapes.iter().map(|s| s.id).collect::<Vec<_>>(), vec![one[0], a, b, above], "behind the selection");
        let each = d.offset(&[a, b], &by(2.0, Corners::Round, false)).unwrap();
        assert_eq!(each.len(), 2);
        let order: Vec<u64> = d.shapes.iter().map(|s| s.id).collect();
        assert_eq!(order, vec![one[0], each[0], a, each[1], b, above], "each just behind its own shape");
        assert_eq!(d.get(each[1]).unwrap().name, "Offset 3");
    }

    #[test]
    fn lines_and_text_are_offset_by_their_outlines() {
        let mut d = Design::default();
        let line = d.add(Shape::new(Kind::Line { length: 40.0 }, (100.0, 100.0)));
        let round = d.offset(&[line], &by(3.0, Corners::Round, true)).unwrap()[0];
        assert!(near(area_of(&d, round), 240.0 + PI * 9.0, 0.5), "{}", area_of(&d, round));
        let square_ends = d.offset(&[line], &by(3.0, Corners::Sharp, true)).unwrap()[0];
        assert!(near(area_of(&d, square_ends), 46.0 * 6.0, 1e-6), "{}", area_of(&d, square_ends));
        assert!(d.offset(&[line], &by(-3.0, Corners::Round, true)).is_err(), "a line has no inside to shrink");
        // Text: one outline round all its letters, their holes filled in.
        let t = d.add(Shape::new(Kind::Text(Text { size: 30.0, ..Text::new("Hi O") }), (150.0, 200.0)));
        let id = d.offset(&[t], &by(3.0, Corners::Round, true)).unwrap()[0];
        let text = d.get(t).unwrap().polys();
        let outline = d.get(id).unwrap().polys();
        assert!(text.iter().flat_map(|p| &p.pts).all(|&p| geom::inside(&outline, p)), "every letter inside");
        assert!(area_of(&d, id) > area_of(&d, t) * 1.5);
    }

    #[test]
    fn offset_settings_read_what_they_write() {
        let o = Offset { distance: -2.5, corners: Corners::Sharp, together: false };
        let back: Offset = serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
        assert_eq!(back, o);
        assert_eq!(serde_json::from_str::<Offset>("{}").unwrap(), Offset::default());
    }
}
