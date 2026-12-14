//! Weld, slice, unite, subtract, intersect and exclude: new outlines from where shapes
//! overlap, as Cricut and Silhouette Studio make them. Curves are flattened finely first (to
//! [`geom::TOLERANCE_MM`], well under what a blade can follow), so the new outlines are made
//! of short straight lines.

use std::f64::consts::PI;

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::simplify::SimplifyShape;
use i_overlay::float::single::SingleFloatOverlay;
use i_overlay::float::slice::FloatSlice;

use super::geom::{self, Affine, El, Poly};
use super::{Design, Kind, Shape};

pub(super) type Pt = [f64; 2];

/// Loops that fill by winding: each outer loop goes one way round and each hole the other,
/// so they fill the same by winding as by counting crossings, and add up by winding.
pub type Area = Vec<Vec<Pt>>;

/// Loops smaller than this, in square millimetres, are slivers left where edges nearly meet.
const SLIVER_MM2: f64 = 1e-3;

/// The closed loops among `polys`, as points.
fn loops(polys: &[Poly]) -> Area {
    polys
        .iter()
        .filter(|p| p.closed && p.pts.len() >= 3)
        .map(|p| p.pts.iter().map(|&(x, y)| [x, y]).collect::<Vec<Pt>>())
        .filter(|c| c.iter().all(|p| p[0].is_finite() && p[1].is_finite()))
        .collect()
}

/// Twice the loop's signed area.
fn area2(c: &[Pt]) -> f64 {
    c.iter().zip(c.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum()
}

/// The loops of every piece, slivers left out.
pub(super) fn tidy(pieces: Vec<Vec<Vec<Pt>>>) -> Area {
    pieces.into_iter().flatten().filter(|c| c.len() >= 3 && area2(c).abs() / 2.0 >= SLIVER_MM2).collect()
}

/// What a shape covers: its closed outlines, filled the way it's drawn (text by winding, as
/// fonts mark their holes; everything else by counting crossings).
pub fn area(shape: &Shape) -> Area {
    let raw = loops(&shape.polys());
    if raw.is_empty() {
        return raw;
    }
    let rule = if matches!(shape.kind, Kind::Text(_)) { FillRule::NonZero } else { FillRule::EvenOdd };
    tidy(raw.simplify_shape(rule))
}

/// Everything the areas cover, as one.
pub fn union(areas: &[Area]) -> Area {
    let all = areas.concat();
    if all.is_empty() {
        return all;
    }
    tidy(all.simplify_shape(FillRule::NonZero))
}

/// The separate pieces `rule` leaves of `a` and `b`, each an outer loop and its holes.
fn pieces(a: &Area, b: &Area, rule: OverlayRule) -> Vec<Area> {
    if a.is_empty() && b.is_empty() {
        return Vec::new();
    }
    a.overlay(b, rule, FillRule::NonZero).into_iter().map(|piece| tidy(vec![piece])).filter(|p| !p.is_empty()).collect()
}

/// What's left of `a` with `b` taken away.
pub fn difference(a: &Area, b: &Area) -> Area {
    pieces(a, b, OverlayRule::Difference).concat()
}

/// Where `a` and `b` overlap.
pub fn intersection(a: &Area, b: &Area) -> Area {
    pieces(a, b, OverlayRule::Intersect).concat()
}

/// What's covered by only one of the areas.
pub fn exclusion(areas: &[Area]) -> Area {
    let only: Vec<Area> = (0..areas.len())
        .filter_map(|i| {
            let this = areas.get(i)?;
            let others: Vec<Area> = areas.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, a)| a.clone()).collect();
            Some(difference(this, &union(&others)))
        })
        .collect();
    union(&only)
}

/// The area's size in square millimetres: its outer loops less its holes.
pub fn size(area: &Area) -> f64 {
    (area.iter().map(|c| area2(c)).sum::<f64>() / 2.0).abs()
}

/// The loops as an outline of straight lines.
pub fn path(area: &Area) -> Vec<El> {
    let polys: Vec<Poly> = area.iter().map(|c| Poly::closed(c.iter().map(|p| (p[0], p[1])).collect())).collect();
    geom::from_polys(&polys)
}

/// Ways to make one shape of several.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combine {
    Weld,
    Unite,
    Subtract,
    Intersect,
    Exclude,
}

impl Combine {
    pub const ALL: [Combine; 5] = [Combine::Weld, Combine::Unite, Combine::Subtract, Combine::Intersect, Combine::Exclude];

    pub fn label(self) -> &'static str {
        match self {
            Combine::Weld => "Weld",
            Combine::Unite => "Unite",
            Combine::Subtract => "Subtract",
            Combine::Intersect => "Intersect",
            Combine::Exclude => "Exclude",
        }
    }

    /// What it does, in a sentence.
    pub fn tip(self) -> &'static str {
        match self {
            Combine::Weld => "Weld: join them into one outline, with no cuts left where they overlapped",
            Combine::Unite => "Unite: join them into one shape, which Uncombine takes apart again",
            Combine::Subtract => "Subtract: cut the shapes on top out of the bottom one",
            Combine::Intersect => "Intersect: keep only where they all overlap",
            Combine::Exclude => "Exclude: leave out where they overlap",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Combine::Weld => "merge",
            Combine::Unite => "blend",
            Combine::Subtract => "copy-minus",
            Combine::Intersect => "crop",
            Combine::Exclude => "copy-x",
        }
    }

    pub fn command(self) -> &'static str {
        match self {
            Combine::Weld => "design.weld",
            Combine::Unite => "design.unite",
            Combine::Subtract => "design.subtract",
            Combine::Intersect => "design.intersect",
            Combine::Exclude => "design.exclude",
        }
    }

    pub fn from_command(id: &str) -> Option<Combine> {
        Combine::ALL.into_iter().find(|c| c.command() == id)
    }

    /// What the new shape is called; Subtract keeps the bottom shape's name.
    fn name(self) -> Option<&'static str> {
        match self {
            Combine::Weld => Some("Weld"),
            Combine::Unite => Some("Union"),
            Combine::Subtract => None,
            Combine::Intersect => Some("Overlap"),
            Combine::Exclude => Some("Exclusion"),
        }
    }

    /// Why nothing came of it.
    fn empty(self) -> &'static str {
        match self {
            Combine::Weld | Combine::Unite => "There's nothing to join.",
            Combine::Subtract => "Nothing would be left: the shapes on top cover the bottom one.",
            Combine::Intersect => "These shapes don't all overlap, so they have nothing in common.",
            Combine::Exclude => "Nothing would be left: the shapes cover each other completely.",
        }
    }
}

/// `part`, kept in the frame of a shape placed by `outer`, put back on the mat: moved, turned
/// and sized along with that shape. Stretched askew, it becomes an outline that looks the same.
fn placed(part: &Shape, outer: &Affine) -> Shape {
    let [a, b, c, d, e, f] = part.matrix().then(outer).0;
    let mut p = part.clone();
    (p.x, p.y) = (e, f);
    let sx = a.hypot(b);
    let square = (a * c + b * d).abs() <= 1e-9 * (a * a + b * b + c * c + d * d);
    if sx > 1e-12 && square {
        // Scale, then turn: the first column is the turn, and the second gives the height.
        let r = b.atan2(a);
        let (s, co) = r.sin_cos();
        let sy = d * co - c * s;
        // The same placement turned half round with both scales negated: keep the one that
        // mirrors the way the shape already did.
        let (r, sx, sy) = if part.sx < 0.0 { (r + PI, -sx, -sy) } else { (r, sx, sy) };
        p.rotation = r.to_degrees().rem_euclid(360.0);
        (p.sx, p.sy) = (sx, sy);
    } else {
        let outline = geom::transform(&part.outline(), &Affine([a, b, c, d, 0.0, 0.0]));
        let (outline, at) = geom::centred(&outline);
        p.kind = Kind::Path { d: outline };
        p.left_out.clear();
        p.warp = None;
        (p.x, p.y) = (e + at.0, f + at.1);
        (p.rotation, p.sx, p.sy) = (0.0, 1.0, 1.0);
    }
    p
}

impl Design {
    /// The selected shapes that have an inside, as the things to combine: each group or shape
    /// on its own, or each shape when they're all in one group.
    fn operands(&self, ids: &[u64]) -> Vec<Vec<u64>> {
        let all = self.with_groups(ids);
        // A picture prints as it is: it isn't one of the shapes combined.
        let filled: Vec<u64> =
            self.shapes.iter().filter(|s| all.contains(&s.id) && !matches!(s.kind, Kind::Image(_)) && !area(s).is_empty()).map(|s| s.id).collect();
        let units = self.units(&filled);
        if units.len() >= 2 { units } else { filled.into_iter().map(|id| vec![id]).collect() }
    }

    /// What the shapes cover, together.
    fn area_of(&self, ids: &[u64]) -> Area {
        let areas: Vec<Area> = self.shapes.iter().filter(|s| ids.contains(&s.id)).map(area).collect();
        if let [one] = areas.as_slice() { one.clone() } else { union(&areas) }
    }

    /// A new shape of `area`, in the colour of `like` and doing what it does.
    fn shape_like(&mut self, area: &Area, like: &Shape, name: &str) -> Shape {
        let mut s = Shape::from_path(&path(area), name);
        s.colour = like.colour;
        s.op = like.op;
        s.id = self.new_id();
        s
    }

    /// Replace the shapes `gone` with `new`, each put where the shape it's paired with was
    /// in the layers, and named afresh. Returns the new shapes' ids, bottom first.
    fn replace(&mut self, gone: &[u64], new: Vec<(u64, Shape)>) -> Vec<u64> {
        self.put_by(gone, new, false)
    }

    /// Put each of `new` just in front of the shape it's paired with (or just behind it),
    /// take the shapes `gone` away, and name the new ones afresh. Returns the new shapes'
    /// ids, bottom first.
    pub(super) fn put_by(&mut self, gone: &[u64], new: Vec<(u64, Shape)>, behind: bool) -> Vec<u64> {
        let mut names = Vec::new();
        let mut shapes = Vec::with_capacity(self.shapes.len() + new.len());
        let mut new: Vec<Option<(u64, Shape)>> = new.into_iter().map(Some).collect();
        // Unnamed until the shapes they replace are gone, so they can have their names.
        let mut put = |shapes: &mut Vec<Shape>, mut n: Shape| {
            names.push((n.id, std::mem::take(&mut n.name)));
            shapes.push(n);
        };
        for s in std::mem::take(&mut self.shapes) {
            let here: Vec<Shape> =
                new.iter_mut().filter(|n| n.as_ref().is_some_and(|(at, _)| *at == s.id)).filter_map(Option::take).map(|(_, n)| n).collect();
            if behind {
                for n in here {
                    put(&mut shapes, n);
                }
                if !gone.contains(&s.id) {
                    shapes.push(s);
                }
                continue;
            }
            if !gone.contains(&s.id) {
                shapes.push(s);
            }
            for n in here {
                put(&mut shapes, n);
            }
        }
        // Anything paired with a shape that wasn't there goes on top.
        for (_, n) in new.into_iter().flatten() {
            put(&mut shapes, n);
        }
        self.shapes = shapes;
        let mut out = Vec::new();
        for (id, name) in names {
            let name = self.fresh_name(&name);
            if let Some(s) = self.get_mut(id) {
                s.name = name;
            }
            out.push(id);
        }
        out
    }

    /// Make one shape of the selected ones. Weld leaves only the new shape; the others keep
    /// the shapes it was made from, so Uncombine can bring them back. The new shape takes the
    /// colour that showed most and the top shape's place in the layers (Subtract: the bottom
    /// shape's, as it's what's left of it). Lines, having no inside, are left as they are.
    /// Returns the new shape's id, or why nothing could be made.
    pub fn combine(&mut self, ids: &[u64], how: Combine) -> Result<u64, String> {
        let operands = self.operands(ids);
        if operands.len() < 2 {
            return Err(format!("{} needs two or more shapes with an inside. Lines have none.", how.label()));
        }
        let areas: Vec<Area> = operands.iter().map(|o| self.area_of(o)).collect();
        let result = match (how, areas.split_first()) {
            (_, None) => Vec::new(),
            (Combine::Weld | Combine::Unite, _) => union(&areas),
            (Combine::Subtract, Some((bottom, rest))) => difference(bottom, &union(rest)),
            (Combine::Intersect, Some((first, rest))) => rest.iter().fold(first.clone(), |acc, a| intersection(&acc, a)),
            (Combine::Exclude, _) => exclusion(&areas),
        };
        if result.is_empty() {
            return Err(how.empty().into());
        }
        let used: Vec<u64> = operands.concat();
        let in_order: Vec<Shape> = self.shapes.iter().filter(|s| used.contains(&s.id)).cloned().collect();
        let like = if how == Combine::Subtract { in_order.first() } else { in_order.last() };
        let Some(like) = like.cloned() else { return Err(how.empty().into()) };
        let name = how.name().unwrap_or(like.name.as_str()).to_owned();
        let mut s = self.shape_like(&result, &like, &name);
        if how != Combine::Weld {
            s.made_from = in_order
                .into_iter()
                .map(|mut p| {
                    p.x -= s.x;
                    p.y -= s.y;
                    p
                })
                .collect();
        }
        let id = s.id;
        self.replace(&used, vec![(like.id, s)]);
        Ok(id)
    }

    /// Cut two shapes into their separate pieces: what's left of each where they don't
    /// overlap, and the overlap, each piece a shape of its own in the colour that showed
    /// there. A line across a shape cuts it in two along the line. Returns the pieces' ids.
    pub fn slice(&mut self, ids: &[u64]) -> Result<Vec<u64>, String> {
        let all = self.with_groups(ids);
        let filled = self.operands(ids);
        let picture = |id: &u64| self.get(*id).is_some_and(|s| matches!(s.kind, Kind::Image(_)));
        let lines: Vec<u64> = all.iter().copied().filter(|id| !picture(id) && !filled.iter().flatten().any(|f| f == id)).collect();
        match (filled.as_slice(), lines.is_empty()) {
            ([a, b], true) => self.slice_two(a, b),
            ([a], false) => self.slice_by_lines(a, &lines),
            _ => Err("Slice cuts two overlapping shapes into pieces, or a shape along a line across it: select just two.".into()),
        }
    }

    fn slice_two(&mut self, a: &[u64], b: &[u64]) -> Result<Vec<u64>, String> {
        let (aa, ba) = (self.area_of(a), self.area_of(b));
        let overlap = pieces(&aa, &ba, OverlayRule::Intersect);
        if overlap.is_empty() {
            return Err("These shapes don't overlap, so there's nothing to slice.".into());
        }
        // Each piece goes where the top shape of what it came from was; the overlap shows
        // the upper one's colour, so it goes above that.
        let top = |ids: &[u64]| self.shapes.iter().rev().find(|s| ids.contains(&s.id)).cloned();
        let (Some(ta), Some(tb)) = (top(a), top(b)) else { return Err("There's nothing to slice.".into()) };
        let upper = if self.shapes.iter().position(|s| s.id == ta.id) > self.shapes.iter().position(|s| s.id == tb.id) { &ta } else { &tb };
        let mut new = Vec::new();
        for (rule, like) in [(OverlayRule::Difference, &ta), (OverlayRule::InverseDifference, &tb)] {
            for piece in pieces(&aa, &ba, rule) {
                new.push((like.id, self.shape_like(&piece, like, &like.name)));
            }
        }
        for piece in &overlap {
            new.push((upper.id, self.shape_like(piece, upper, &upper.name)));
        }
        let gone: Vec<u64> = a.iter().chain(b).copied().collect();
        Ok(self.replace(&gone, new))
    }

    fn slice_by_lines(&mut self, shape: &[u64], lines: &[u64]) -> Result<Vec<u64>, String> {
        let area = self.area_of(shape);
        let knife: Vec<Vec<Pt>> = self
            .shapes
            .iter()
            .filter(|s| lines.contains(&s.id))
            .flat_map(|s| s.polys())
            .map(|p| p.cut_points().iter().map(|&(x, y)| [x, y]).collect::<Vec<Pt>>())
            .filter(|c| c.len() >= 2 && c.iter().all(|p| p[0].is_finite() && p[1].is_finite()))
            .collect();
        let cut: Vec<Area> = if area.is_empty() || knife.is_empty() {
            Vec::new()
        } else {
            area.slice_by(&knife, FillRule::NonZero).into_iter().map(|p| tidy(vec![p])).filter(|p| !p.is_empty()).collect()
        };
        if cut.len() < 2 {
            return Err("The line doesn't cross the shape from side to side, so it doesn't cut it in two.".into());
        }
        let Some(like) = self.shapes.iter().rev().find(|s| shape.contains(&s.id)).cloned() else { return Err("There's nothing to slice.".into()) };
        let new: Vec<(u64, Shape)> = cut.iter().map(|p| (like.id, self.shape_like(p, &like, &like.name))).collect();
        let gone: Vec<u64> = shape.iter().chain(lines).copied().collect();
        Ok(self.replace(&gone, new))
    }

    /// Take shapes made by Unite, Subtract, Intersect or Exclude apart, back into the shapes
    /// they were made from, moved, turned and sized as they have been since. Returns the
    /// shapes brought back.
    pub fn uncombine(&mut self, ids: &[u64]) -> Vec<u64> {
        let combined: Vec<Shape> = self.shapes.iter().filter(|s| ids.contains(&s.id) && !s.made_from.is_empty()).cloned().collect();
        let mut out = Vec::new();
        for c in combined {
            let m = c.matrix();
            let parts: Vec<Shape> = c.made_from.iter().map(|p| placed(p, &m)).collect();
            // Pasted on top, with ids and groups of their own, then moved to where the
            // combined shape was.
            let back = self.paste(parts, 0.0);
            let (moved, mut rest): (Vec<Shape>, Vec<Shape>) = std::mem::take(&mut self.shapes).into_iter().partition(|s| back.contains(&s.id));
            let at = rest.iter().position(|s| s.id == c.id).unwrap_or(rest.len());
            rest.splice(at..at, moved);
            rest.retain(|s| s.id != c.id);
            self.shapes = rest;
            out.extend(back);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::COLOURS;
    use crate::design::text::Text;

    fn square(d: &mut Design, x: f64, y: f64, size: f64) -> u64 {
        d.add(Shape::new(Kind::Rect { w: size, h: size, corner: 0.0 }, (x, y)))
    }

    fn near(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() < tol
    }

    fn area_of(d: &Design, id: u64) -> f64 {
        size(&area(d.get(id).unwrap()))
    }

    fn inside(d: &Design, id: u64, p: (f64, f64)) -> bool {
        geom::inside(&d.get(id).unwrap().polys(), p)
    }

    /// Two 20 mm squares, the second 10 mm to the right of the first and on top of it.
    fn pair() -> (Design, u64, u64) {
        let mut d = Design::default();
        let a = square(&mut d, 50.0, 50.0, 20.0);
        let b = square(&mut d, 60.0, 50.0, 20.0);
        (d, a, b)
    }

    #[test]
    fn areas_add_up() {
        let (d, a, b) = pair();
        let (aa, ba) = (area(d.get(a).unwrap()), area(d.get(b).unwrap()));
        assert!(near(size(&aa), 400.0, 1e-6));
        assert!(near(size(&union(&[aa.clone(), ba.clone()])), 600.0, 1e-6));
        assert!(near(size(&intersection(&aa, &ba)), 200.0, 1e-6));
        assert!(near(size(&difference(&aa, &ba)), 200.0, 1e-6));
        assert!(near(size(&exclusion(&[aa.clone(), ba.clone()])), 400.0, 1e-6));
        assert!(difference(&aa, &aa).is_empty() && union(&[]).is_empty());
    }

    #[test]
    fn pictures_print_and_are_never_combined_or_cut() {
        use crate::design::picture::{self, Picture};
        let img = image::RgbaImage::from_pixel(40, 20, image::Rgba([200, 0, 0, 255]));
        let p = Picture::from_bytes(picture::tests::png(&img, Some(crate::design::MM_PER_INCH))).unwrap();
        let mut d = Design { material: crate::design::Material { w: 215.9, h: 279.4 }, ..Design::default() };
        let pic = d.add(Shape::new(Kind::Image(p), (100.0, 100.0)));
        assert!(crate::design::print::prints(&d), "a picture prints without being asked to");
        assert!(crate::design::cut::pieces(&d).is_empty(), "and isn't cut");
        let (a, b) = (square(&mut d, 100.0, 100.0, 20.0), square(&mut d, 110.0, 100.0, 20.0));
        let welded = d.combine(&[pic, a, b], Combine::Weld).unwrap();
        assert!(matches!(d.get(pic).unwrap().kind, Kind::Image(_)), "the picture is left as it is");
        let w = d.get(welded).unwrap().bounds().unwrap();
        assert!((w.w() - 30.0).abs() < 1e-6, "only the squares welded: {w:?}");
        // Bent, its outline stays as it's drawn.
        d.get_mut(pic).unwrap().warp = Some(crate::design::warp::Warp::default());
        assert_eq!(d.get(pic).unwrap().outline(), crate::design::geom::rect(40.0, 20.0, 0.0));
    }

    #[test]
    fn welding_leaves_one_outline_with_no_cuts_inside() {
        let (mut d, a, b) = pair();
        let colour = d.get(b).unwrap().colour;
        let id = d.combine(&[a, b], Combine::Weld).unwrap();
        assert_eq!(d.shapes.len(), 1);
        let s = d.get(id).unwrap();
        assert!(matches!(s.kind, Kind::Path { .. }) && s.made_from.is_empty(), "welding is for good");
        assert_eq!((s.name.as_str(), s.colour), ("Weld", colour), "the top shape's colour");
        assert_eq!(s.polys().len(), 1, "one loop, no line where they overlapped");
        assert_eq!(crate::design::cut::pieces(&d).len(), 1);
        assert!(near(area_of(&d, id), 600.0, 1e-6));
        let b = s.bounds().unwrap();
        assert!(near(b.x0, 40.0, 1e-6) && near(b.x1, 70.0, 1e-6) && near(b.y0, 40.0, 1e-6), "{b:?}");
    }

    #[test]
    fn shapes_that_only_touch_weld_into_one() {
        let mut d = Design::default();
        let a = square(&mut d, 50.0, 50.0, 20.0);
        let b = square(&mut d, 70.0, 50.0, 20.0);
        let id = d.combine(&[a, b], Combine::Weld).unwrap();
        let s = d.get(id).unwrap();
        assert_eq!(s.polys().len(), 1, "the edge they shared is gone");
        assert!(near(area_of(&d, id), 800.0, 1e-6));
        // Apart, they stay two pieces of one shape.
        let mut d = Design::default();
        let a = square(&mut d, 50.0, 50.0, 20.0);
        let b = square(&mut d, 100.0, 50.0, 20.0);
        let id = d.combine(&[a, b], Combine::Weld).unwrap();
        assert_eq!(d.get(id).unwrap().polys().len(), 2);
    }

    #[test]
    fn holes_stay_holes_and_islands_stay_islands() {
        let mut d = Design::default();
        // A 40 mm frame with a 20 mm hole, and a 10 mm square in the hole.
        let mut frame = geom::rect(40.0, 40.0, 0.0);
        frame.extend(geom::rect(20.0, 20.0, 0.0));
        let f = d.add(Shape::new(Kind::Path { d: frame }, (100.0, 100.0)));
        let island = square(&mut d, 100.0, 100.0, 10.0);
        // And a bar across the frame's right side.
        let bar = d.add(Shape::new(Kind::Rect { w: 30.0, h: 6.0, corner: 0.0 }, (120.0, 100.0)));
        let id = d.combine(&[f, island, bar], Combine::Unite).unwrap();
        // The frame less its hole, the island, and the bar less the part over the frame.
        assert!(near(area_of(&d, id), 1200.0 + 100.0 + 180.0 - 60.0, 1e-6), "{}", area_of(&d, id));
        assert!(inside(&d, id, (100.0, 100.0)), "the island");
        assert!(!inside(&d, id, (93.0, 93.0)), "the hole round it");
        assert!(inside(&d, id, (85.0, 85.0)), "the frame");
        assert!(inside(&d, id, (108.0, 100.0)), "the bar reaches into the hole");
        assert!(inside(&d, id, (130.0, 100.0)) && !inside(&d, id, (130.0, 105.0)));
        // Subtracting the island's square from the frame's middle leaves the frame as it was.
        let mut d = Design::default();
        let mut frame = geom::rect(40.0, 40.0, 0.0);
        frame.extend(geom::rect(20.0, 20.0, 0.0));
        let f = d.add(Shape::new(Kind::Path { d: frame }, (100.0, 100.0)));
        let island = square(&mut d, 100.0, 100.0, 10.0);
        let err = d.combine(&[f, island], Combine::Intersect).unwrap_err();
        assert!(err.contains("don't all overlap"), "{err}");
        assert_eq!(d.shapes.len(), 2, "nothing changes");
        let id = d.combine(&[f, island], Combine::Subtract).unwrap();
        assert!(near(area_of(&d, id), 1200.0, 1e-6));
    }

    #[test]
    fn subtract_keeps_the_bottom_shapes_colour_and_place() {
        let mut d = Design::default();
        let below = square(&mut d, 10.0, 10.0, 5.0);
        let (a, b) = (square(&mut d, 50.0, 50.0, 20.0), square(&mut d, 60.0, 50.0, 20.0));
        let above = square(&mut d, 90.0, 90.0, 5.0);
        let ca = d.get(a).unwrap().colour;
        let id = d.combine(&[a, b], Combine::Subtract).unwrap();
        let order: Vec<u64> = d.shapes.iter().map(|s| s.id).collect();
        assert_eq!(order, vec![below, id, above], "in the bottom shape's place");
        let s = d.get(id).unwrap();
        assert_eq!((s.colour, s.name.as_str()), (ca, "Square 2"), "the bottom shape's colour and name");
        assert!(near(area_of(&d, id), 200.0, 1e-6));
        assert!(inside(&d, id, (45.0, 50.0)) && !inside(&d, id, (55.0, 50.0)));
        // Intersect and Exclude take the top shape's colour, and its place.
        let (mut d, a, b) = pair();
        let cb = d.get(b).unwrap().colour;
        let id = d.combine(&[a, b], Combine::Intersect).unwrap();
        assert_eq!(d.get(id).unwrap().colour, cb);
        assert_eq!(d.shapes.len(), 1);
        assert!(near(area_of(&d, id), 200.0, 1e-6) && inside(&d, id, (55.0, 50.0)));
        let (mut d, a, b) = pair();
        let id = d.combine(&[a, b], Combine::Exclude).unwrap();
        assert!(near(area_of(&d, id), 400.0, 1e-6));
        assert!(!inside(&d, id, (55.0, 50.0)) && inside(&d, id, (45.0, 50.0)) && inside(&d, id, (65.0, 50.0)));
    }

    #[test]
    fn exclude_leaves_what_only_one_shape_covers() {
        let mut d = Design::default();
        let ids = [40.0, 50.0, 60.0].map(|x| square(&mut d, x, 50.0, 20.0));
        let id = d.combine(&ids, Combine::Exclude).unwrap();
        // 30..40 only the first, 60..70 only the last; 40..60 is covered twice everywhere.
        assert!(near(area_of(&d, id), 400.0, 1e-6), "{}", area_of(&d, id));
        assert!(!inside(&d, id, (50.0, 50.0)));
    }

    #[test]
    fn groups_combine_as_one_and_lines_are_left_alone() {
        let mut d = Design::default();
        let a = square(&mut d, 50.0, 50.0, 20.0);
        let b = square(&mut d, 70.0, 50.0, 20.0);
        let line = d.add(Shape::new(Kind::Line { length: 30.0 }, (60.0, 80.0)));
        d.group(&[a, b]);
        let bar = d.add(Shape::new(Kind::Rect { w: 60.0, h: 10.0, corner: 0.0 }, (60.0, 50.0)));
        // The group of two squares is one thing to intersect with the bar.
        let id = d.combine(&[a, bar, line], Combine::Intersect).unwrap();
        assert!(near(area_of(&d, id), 40.0 * 10.0, 1e-6));
        assert!(d.get(line).is_some(), "the line isn't part of it");
        let err = d.combine(&[id, line], Combine::Weld).unwrap_err();
        assert!(err.contains("two or more shapes with an inside"), "{err}");
        // One group on its own: its shapes are combined with each other.
        let mut d = Design::default();
        let a = square(&mut d, 50.0, 50.0, 20.0);
        let b = square(&mut d, 60.0, 50.0, 20.0);
        d.group(&[a, b]);
        let id = d.combine(&[a], Combine::Subtract).unwrap();
        assert!(near(area_of(&d, id), 200.0, 1e-6));
        assert!(d.get(id).unwrap().group.is_none());
    }

    #[test]
    fn text_combines_by_its_outline_holes_and_all() {
        let mut d = Design::default();
        let t = d.add(Shape::new(Kind::Text(Text { size: 40.0, ..Text::new("O") }), (100.0, 100.0)));
        let letter = area(d.get(t).unwrap());
        assert!(size(&letter) > 100.0);
        let glyph = d.get(t).unwrap().bounds().unwrap();
        let middle = glyph.center();
        assert!(!inside(&d, t, middle), "the O has a hole");
        // A bar under the letter, not touching it.
        let bar = d.add(Shape::new(Kind::Rect { w: 40.0, h: 4.0, corner: 0.0 }, (100.0, glyph.y1 + 10.0)));
        let id = d.combine(&[t, bar], Combine::Weld).unwrap();
        assert!(near(area_of(&d, id), size(&letter) + 160.0, 0.01), "{} {}", area_of(&d, id), size(&letter));
        assert!(!inside(&d, id, middle) && inside(&d, id, (100.0, glyph.y1 + 10.0)), "the O's hole stays open");
        assert_eq!(d.get(id).unwrap().polys().len(), 3, "the O's two outlines and the bar");
    }

    #[test]
    fn uncombine_brings_the_shapes_back_where_they_went() {
        let (mut d, a, b) = pair();
        d.get_mut(b).unwrap().rotation = 30.0;
        d.get_mut(b).unwrap().sx = -1.0;
        let before: Vec<Shape> = d.shapes.clone();
        let id = d.combine(&[a, b], Combine::Unite).unwrap();
        assert_eq!(d.get(id).unwrap().made_from.len(), 2);
        let mut back = d.clone();
        let ids = back.uncombine(&[id]);
        assert_eq!(ids.len(), 2);
        for (old, new) in before.iter().zip(&back.shapes) {
            assert_eq!(old.kind, new.kind);
            assert!(near(old.x, new.x, 1e-9) && near(old.y, new.y, 1e-9) && near(old.rotation, new.rotation, 1e-9), "{new:?}");
            assert!(near(old.sx, new.sx, 1e-9) && near(old.sy, new.sy, 1e-9) && old.colour == new.colour);
        }
        // Moved, turned, mirrored and sized, the shapes it was made from go along with it.
        let c = d.get(id).unwrap().clone();
        let (cx, cy) = (c.x, c.y);
        d.rotate_about(&[id], (cx, cy), 90.0);
        d.flip(&[id], true);
        d.move_by(&[id], 20.0, 5.0);
        let s = d.get_mut(id).unwrap();
        let (w, h) = s.size();
        s.set_size(w * 2.0, h * 2.0);
        let outline = d.get(id).unwrap().bounds().unwrap();
        let ids = d.uncombine(&[id]);
        assert!(d.get(id).is_none());
        let parts = d.bounds(&ids).unwrap();
        assert!(near(parts.x0, outline.x0, 1e-6) && near(parts.y1, outline.y1, 1e-6) && near(parts.w(), outline.w(), 1e-6), "{parts:?} {outline:?}");
        let united = union(&ids.iter().map(|i| area(d.get(*i).unwrap())).collect::<Vec<_>>());
        assert!(near(size(&united), size(&area(&c)) * 4.0, 1e-3));
        // Stretched one way, a turned part keeps its look as an outline of its own.
        let (mut d, a, b) = pair();
        d.get_mut(b).unwrap().rotation = 30.0;
        let id = d.combine(&[a, b], Combine::Unite).unwrap();
        let s = d.get_mut(id).unwrap();
        let (w, h) = s.size();
        s.set_size(w * 2.0, h);
        let ids = d.uncombine(&[id]);
        let turned = d.get(ids[1]).unwrap();
        assert!(matches!(turned.kind, Kind::Path { .. }));
        assert!(near(d.bounds(&ids).unwrap().w(), w * 2.0, 1e-6));
    }

    #[test]
    fn slice_makes_a_shape_of_each_piece() {
        let (mut d, a, b) = pair();
        let (ca, cb) = (d.get(a).unwrap().colour, d.get(b).unwrap().colour);
        let ids = d.slice(&[a, b]).unwrap();
        assert_eq!(ids.len(), 3);
        assert_eq!(d.shapes.len(), 3);
        let colours: Vec<[u8; 3]> = d.shapes.iter().map(|s| s.colour).collect();
        assert_eq!(colours, vec![ca, cb, cb], "each piece in the colour that showed there, the overlap on top");
        for id in &ids {
            assert!(near(area_of(&d, *id), 200.0, 1e-6));
        }
        assert!(inside(&d, ids[0], (45.0, 50.0)) && inside(&d, ids[1], (65.0, 50.0)) && inside(&d, ids[2], (55.0, 50.0)));
        // Apart, there's nothing to slice.
        let mut d = Design::default();
        let a = square(&mut d, 20.0, 20.0, 10.0);
        let b = square(&mut d, 80.0, 20.0, 10.0);
        assert!(d.slice(&[a, b]).unwrap_err().contains("don't overlap"));
        let c = square(&mut d, 25.0, 20.0, 10.0);
        assert!(d.slice(&[a, b, c]).unwrap_err().contains("select just two"));
        assert_eq!(d.shapes.len(), 3);
    }

    #[test]
    fn a_line_across_a_shape_slices_it_in_two() {
        let mut d = Design::default();
        let s = d.add(Shape::new(Kind::Ellipse { w: 40.0, h: 40.0 }, (100.0, 100.0)));
        let line = d.add(Shape::new(Kind::Line { length: 60.0 }, (100.0, 100.0)));
        d.get_mut(line).unwrap().rotation = 90.0;
        let ids = d.slice(&[s, line]).unwrap();
        assert_eq!(ids.len(), 2);
        assert!(d.get(line).is_none(), "the line is used up");
        let whole = std::f64::consts::PI * 400.0;
        for id in &ids {
            assert!(near(area_of(&d, *id), whole / 2.0, 2.0), "{}", area_of(&d, *id));
            assert_eq!(d.get(*id).unwrap().colour, COLOURS[0]);
        }
        assert!(near(area_of(&d, ids[0]), area_of(&d, ids[1]), 1e-3), "cut through the middle");
        // A line that stops short doesn't cut it in two.
        let mut d = Design::default();
        let s = d.add(Shape::new(Kind::Ellipse { w: 40.0, h: 40.0 }, (100.0, 100.0)));
        let line = d.add(Shape::new(Kind::Line { length: 10.0 }, (100.0, 100.0)));
        assert!(d.slice(&[s, line]).unwrap_err().contains("doesn't cross"));
    }

    #[test]
    fn combined_shapes_save_and_read_back() {
        let (mut d, a, b) = pair();
        let id = d.combine(&[a, b], Combine::Subtract).unwrap();
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains(r#""made_from":[{"id":"#), "{json}");
        let mut back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
        assert_eq!(back.get(id).unwrap().made_from, d.get(id).unwrap().made_from);
        assert_eq!(back.uncombine(&[id]).len(), 2);
        // A shape that isn't made of others saves as it always did.
        let (d, _, _) = pair();
        assert!(!serde_json::to_string(&d).unwrap().contains("made_from"));
    }
}
