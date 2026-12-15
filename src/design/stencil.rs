//! Stencils: bridges across letters (or any shape) cut out of a sheet, so the middles of
//! letters like O, A and B, which would otherwise fall out with the letter, stay joined to
//! the rest of the sheet. Each middle (a hole in the shape) gets a bar or two from it across
//! the shape round it, out to the sheet beyond; the bars are taken out of the shape, so
//! they're left standing when it's cut.

use serde::{Deserialize, Serialize};

use super::boolean::{self, Area, Pt};
use super::geom::{self, Point, Poly};
use super::{Design, Kind, Shape};

/// The narrowest a bridge can be, in millimetres.
pub const MIN_WIDTH_MM: f64 = 0.3;
/// The widest, in millimetres.
pub const MAX_WIDTH_MM: f64 = 10.0;
/// How far a bridge reaches past the shape on the far side, in millimetres, so the cuts each
/// side of it run cleanly out of the shape.
const PAST_MM: f64 = 0.3;

/// How a stencil's middles are held on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stencil {
    /// How wide each bridge is, in millimetres.
    pub width: f64,
    /// Two bridges to each middle, on opposite sides of it, rather than one.
    pub two: bool,
    /// Which way the bridges run from each middle, in degrees anticlockwise from straight
    /// across: straight up (and down, for two) to start with.
    pub angle: f64,
}

impl Default for Stencil {
    fn default() -> Self {
        Self { width: 1.5, two: true, angle: 90.0 }
    }
}

fn points(c: &[Pt]) -> Vec<Point> {
    c.iter().map(|&[x, y]| (x, y)).collect()
}

/// The loops of `area` that are holes in it: the middles that would fall out of a stencil.
/// Its loops go one way round for what it covers and the other for its holes, and the
/// biggest is always round what it covers.
pub fn islands(area: &Area) -> Vec<usize> {
    let signed: Vec<f64> = area.iter().map(|c| Poly::closed(points(c)).area2()).collect();
    let Some(outer) = signed.iter().copied().max_by(|a, b| a.abs().total_cmp(&b.abs())) else { return Vec::new() };
    signed.iter().enumerate().filter(|(_, s)| **s != 0.0 && s.signum() != outer.signum()).map(|(i, _)| i).collect()
}

/// Where the line `v` across crosses the rings, in order along it, with the ring crossed.
fn crossings(rings: &[Vec<Point>], v: f64) -> Vec<(f64, usize)> {
    let mut out = Vec::new();
    for (r, ring) in rings.iter().enumerate() {
        for (a, b) in ring.iter().copied().zip(ring.iter().copied().cycle().skip(1)) {
            if (a.1 > v) != (b.1 > v) {
                out.push((a.0 + (v - a.1) / (b.1 - a.1) * (b.0 - a.0), r));
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// The stretches of the line `v` across that are inside the rings, counting crossings.
fn inside(rings: &[Vec<Point>], v: f64) -> Vec<(f64, f64)> {
    crossings(rings, v).as_chunks::<2>().0.iter().map(|[a, b]| (a.0, b.0)).collect()
}

/// A bar `width` wide from the middle `island` of `loops`, at `angle` (degrees anticlockwise
/// from straight across), across the shape round it to just past its far side: from where a
/// line through the middle of the island last leaves it, a little way back into it, to where
/// that line, and lines along each side of the bar, come out of the shape.
fn bar(loops: &[Vec<Point>], island: usize, width: f64, angle: f64) -> Option<Vec<Point>> {
    // Turned so the bar runs straight across: u along it, v from side to side.
    let (sin, cos) = angle.to_radians().sin_cos();
    let to = |(x, y): Point| (x * cos - y * sin, x * sin + y * cos);
    let back = |(u, v): Point| (u * cos + v * sin, v * cos - u * sin);
    let rings: Vec<Vec<Point>> = loops.iter().map(|l| l.iter().map(|&p| to(p)).collect()).collect();
    let (lo, hi) = rings.get(island)?.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.1), hi.max(p.1)));
    if hi - lo <= 1e-6 || !(hi - lo).is_finite() {
        return None;
    }
    let v = (lo + hi) / 2.0;
    // No wider than the middle, so it doesn't cut into the sides round it.
    let w = width.min(0.8 * (hi - lo));
    let line = crossings(&rings, v);
    let leaves = line.iter().filter(|c| c.1 == island).map(|c| c.0).fold(f64::NEG_INFINITY, f64::max);
    if !leaves.is_finite() {
        return None;
    }
    // Back into the middle, but not as far as anything inside it.
    let before = line.iter().map(|c| c.0).filter(|&u| u < leaves - 1e-9).fold(f64::NEG_INFINITY, f64::max);
    let start = leaves - if before.is_finite() { w.min((leaves - before) / 2.0) } else { w };
    // Across the shape round it, as far as any of the lines through the bar finds it.
    let out = inside(&rings, v).into_iter().find(|&(_, b)| b > leaves + 1e-9).map(|(_, b)| b)?;
    let mut end = out;
    for side in [-0.5, -0.25, 0.25, 0.5] {
        for (a, b) in inside(&rings, v + side * w) {
            if a <= out + 1e-9 && b > leaves {
                end = end.max(b);
            }
        }
    }
    // Then a little further, but not into whatever's next along the way.
    let next = line.iter().map(|c| c.0).filter(|&u| u > end + 1e-9).fold(f64::INFINITY, f64::min);
    let end = (end + PAST_MM).min((end + next) / 2.0);
    let (v0, v1) = (v - w / 2.0, v + w / 2.0);
    Some([(start, v0), (end, v0), (end, v1), (start, v1)].into_iter().map(back).collect())
}

/// The bars that hold each middle of `area` on: none when it has no middles.
pub fn bars(area: &Area, how: &Stencil) -> Area {
    let loops: Vec<Vec<Point>> = area.iter().map(|c| points(c)).collect();
    let width = how.width.clamp(MIN_WIDTH_MM, MAX_WIDTH_MM);
    let turns: &[f64] = if how.two { &[0.0, 180.0] } else { &[0.0] };
    let loops = &loops;
    islands(area)
        .into_iter()
        .flat_map(|i| turns.iter().filter_map(move |turn| bar(loops, i, width, how.angle + turn)))
        .map(|b| b.into_iter().map(|(x, y)| [x, y]).collect())
        .collect()
}

/// Whether the shape can be made a stencil: it's cut from its outline, and isn't a picture or
/// shapes flattened into one, which print.
fn can_bridge(s: &Shape) -> bool {
    !matches!(s.kind, Kind::Image(_)) && s.parts.is_empty()
}

/// The shape with bridges holding its middles on, where it is, as an outline of its own; or
/// nothing, when it has no middles to hold.
pub fn bridged(s: &Shape, how: &Stencil) -> Option<Shape> {
    if !can_bridge(s) {
        return None;
    }
    let area = boolean::area(s);
    let bars = bars(&area, how);
    if bars.is_empty() {
        return None;
    }
    let left = boolean::difference(&area, &boolean::union(&[bars]));
    if left.is_empty() {
        return None;
    }
    let (d, (x, y)) = geom::centred(&boolean::path(&left));
    Some(Shape {
        kind: Kind::Path { d },
        x,
        y,
        rotation: 0.0,
        sx: 1.0,
        sy: 1.0,
        left_out: Vec::new(),
        warp: None,
        made_from: Vec::new(),
        ..s.clone()
    })
}

/// How many middles the shapes have between them, to be held on.
pub fn middles(shapes: &[&Shape]) -> usize {
    shapes.iter().filter(|s| can_bridge(s)).map(|s| islands(&boolean::area(s)).len()).sum()
}

impl Design {
    /// Add bridges to the selected shapes (text too, which becomes an outline), so their
    /// middles stay joined to the sheet they're cut out of. Each keeps its place, colour and
    /// name. Returns the shapes bridged and how many others were left as they were, having no
    /// middles; or why none could be.
    pub fn stencil(&mut self, ids: &[u64], how: &Stencil) -> Result<(Vec<u64>, usize), String> {
        let all = self.with_groups(ids);
        let chosen: Vec<u64> = self.shapes.iter().filter(|s| all.contains(&s.id) && can_bridge(s)).map(|s| s.id).collect();
        if chosen.is_empty() {
            return Err("Select the shapes or text to make a stencil of first.".into());
        }
        let mut done = Vec::new();
        for id in &chosen {
            let Some(new) = self.get(*id).and_then(|s| bridged(s, how)) else { continue };
            if let Some(s) = self.get_mut(*id) {
                *s = new;
                done.push(*id);
            }
        }
        if done.is_empty() {
            let these = if chosen.len() == 1 { "This shape has" } else { "None of these shapes has" };
            return Err(format!("{these} no middles to hold on: nothing in it would fall out of a stencil, as the middle of an O would."));
        }
        let left = chosen.len() - done.len();
        Ok((done, left))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::text::Text;

    fn ring(d: &mut Design, at: Point, outer: f64, inner: f64) -> u64 {
        let mut path = geom::ellipse(outer, outer);
        path.extend(geom::ellipse(inner, inner));
        d.add(Shape::new(Kind::Path { d: path }, at))
    }

    /// The separate pieces the shape is cut in: its outer loops, those that aren't holes.
    fn pieces(s: &Shape) -> usize {
        let area = boolean::area(s);
        area.len() - islands(&area).len()
    }

    /// What's left of a sheet round the shapes once they're cut out, in pieces: one, unless a
    /// middle falls out.
    fn sheet(d: &Design) -> usize {
        let b = geom::union_all(d.shapes.iter().filter_map(Shape::bounds)).unwrap().expand(5.0);
        let sheet: Area = vec![vec![[b.x0, b.y0], [b.x1, b.y0], [b.x1, b.y1], [b.x0, b.y1]]];
        let cut = boolean::union(&d.shapes.iter().map(boolean::area).collect::<Vec<_>>());
        let left = boolean::difference(&sheet, &cut);
        left.len() - islands(&left).len()
    }

    fn covered(d: &Design, id: u64, p: Point) -> bool {
        geom::inside(&d.get(id).unwrap().polys(), p)
    }

    #[test]
    fn an_o_is_held_on_top_and_bottom_or_by_one_bridge() {
        let mut d = Design::default();
        let o = ring(&mut d, (100.0, 100.0), 40.0, 20.0);
        assert_eq!(sheet(&d), 2, "the middle falls out");
        let before = d.clone();
        let (done, left) = d.stencil(&[o], &Stencil::default()).unwrap();
        assert_eq!((done, left), (vec![o], 0));
        let s = d.get(o).unwrap();
        assert!(matches!(s.kind, Kind::Path { .. }));
        assert_eq!((s.name.as_str(), s.colour), (before.shapes[0].name.as_str(), before.shapes[0].colour));
        assert_eq!(pieces(s), 2, "the left and right of the O");
        assert!(islands(&boolean::area(s)).is_empty());
        assert_eq!(sheet(&d), 1, "the middle stays with the sheet");
        // The bridges are straight up and down, 1.5 mm wide; the sides are as they were.
        assert!(!covered(&d, o, (100.0, 85.0)) && !covered(&d, o, (100.0, 115.0)));
        assert!(!covered(&d, o, (100.7, 85.0)) && covered(&d, o, (100.8, 85.0)) && covered(&d, o, (99.2, 115.0)));
        assert!(covered(&d, o, (85.0, 100.0)) && covered(&d, o, (115.0, 100.0)));
        assert!(!covered(&d, o, (100.0, 100.0)));
        // One bridge, at the top: a C.
        let mut one = before.clone();
        one.stencil(&[o], &Stencil { two: false, ..Stencil::default() }).unwrap();
        assert_eq!(pieces(one.get(o).unwrap()), 1);
        assert!(!covered(&one, o, (100.0, 85.0)) && covered(&one, o, (100.0, 115.0)));
        assert_eq!(sheet(&one), 1);
        // Across instead, wider: bridges left and right.
        let mut across = before;
        across.stencil(&[o], &Stencil { width: 3.0, angle: 0.0, ..Stencil::default() }).unwrap();
        assert!(!covered(&across, o, (85.0, 101.4)) && !covered(&across, o, (115.0, 98.6)) && covered(&across, o, (100.0, 85.0)));
        assert_eq!(sheet(&across), 1);
    }

    #[test]
    fn a_middle_inside_a_middle_is_held_on_too() {
        // A target: a ring, and inside its middle another ring.
        let mut d = Design::default();
        let mut path = geom::ellipse(80.0, 80.0);
        for r in [60.0, 40.0, 20.0] {
            path.extend(geom::ellipse(r, r));
        }
        let id = d.add(Shape::new(Kind::Path { d: path }, (100.0, 100.0)));
        assert_eq!(islands(&boolean::area(d.get(id).unwrap())).len(), 2);
        assert_eq!(sheet(&d), 3);
        d.stencil(&[id], &Stencil::default()).unwrap();
        let s = d.get(id).unwrap();
        assert_eq!(pieces(s), 4, "each ring in two");
        assert_eq!(sheet(&d), 1);
        // The ring between the middles is bridged where it is, the outer ring where it is.
        for y in [65.0, 85.0, 115.0, 135.0] {
            assert!(!covered(&d, id, (100.0, y)), "{y}");
        }
        assert!(!covered(&d, id, (100.0, 100.0)) && !covered(&d, id, (100.0, 75.0)), "the middles are left alone");
    }

    #[test]
    fn shapes_with_no_middles_are_left_alone() {
        let mut d = Design::default();
        let square = d.add(Shape::new(Kind::Rect { w: 20.0, h: 20.0, corner: 0.0 }, (50.0, 50.0)));
        let line = d.add(Shape::new(Kind::Line { length: 20.0 }, (50.0, 90.0)));
        let before = d.clone();
        let err = d.stencil(&[square], &Stencil::default()).unwrap_err();
        assert!(err.starts_with("This shape has no middles"), "{err}");
        let err = d.stencil(&[square, line], &Stencil::default()).unwrap_err();
        assert!(err.starts_with("None of these shapes has"), "{err}");
        assert_eq!(d, before, "nothing changed");
        // Along with one that has, they're counted and kept as they were.
        let o = ring(&mut d, (150.0, 150.0), 30.0, 15.0);
        let (done, left) = d.stencil(&[square, line, o], &Stencil::default()).unwrap();
        assert_eq!((done, left), (vec![o], 2));
        assert_eq!(d.get(square), before.get(square));
        assert!(d.stencil(&[], &Stencil::default()).is_err());
    }

    #[test]
    fn text_becomes_a_stencil_with_no_middle_loose() {
        let mut d = Design::default();
        let id = d.add(Shape::new(Kind::Text(Text { size: 40.0, ..Text::new("BOOK 80") }), (150.0, 100.0)));
        d.get_mut(id).unwrap().group = Some(77);
        let text = d.get(id).unwrap().clone();
        let holes = islands(&boolean::area(&text)).len();
        assert_eq!(holes, 7, "two in the B, one in each O, two in the 8 and one in the 0");
        assert!(sheet(&d) > 1);
        d.stencil(&[id], &Stencil::default()).unwrap();
        let s = d.get(id).unwrap();
        assert!(matches!(s.kind, Kind::Path { .. }));
        assert_eq!((s.name.as_str(), s.group, s.op), (text.name.as_str(), Some(77), text.op), "otherwise as it was");
        let b = (text.bounds().unwrap(), s.bounds().unwrap());
        assert!((b.0.x0 - b.1.x0).abs() < 0.05 && (b.0.y1 - b.1.y1).abs() < 0.05, "where it was: {b:?}");
        assert_eq!(sheet(&d), 1, "nothing falls out");
        // As the job cuts it: no loop inside another, so nothing is cut free of the sheet.
        let cuts = crate::design::cut::pieces(&d);
        assert!(cuts.len() > 7);
        for (i, a) in cuts.iter().enumerate() {
            for (j, o) in cuts.iter().enumerate() {
                if i != j {
                    assert!(!geom::inside(std::slice::from_ref(&o.poly), a.poly.pts[0]), "loop {i} is inside loop {j}");
                }
            }
        }
    }

    #[test]
    fn stencil_settings_read_what_they_write() {
        let s = Stencil { width: 2.0, two: false, angle: 45.0 };
        let back: Stencil = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        assert_eq!(serde_json::from_str::<Stencil>("{}").unwrap(), Stencil::default());
    }
}
