//! What a design cuts: each shape's outline as points, cuts inside a shape before the
//! shape itself (so a piece is never cut free before its holes are), then the nearest next,
//! with a little overcut to close every loop.

use super::geom::{self, Bounds, Point, Poly};
use super::{Design, Op};
use crate::cutpaths::{self, Path};
use crate::cutter::CutJob;
use crate::cutter::gpgl::CutSettings;

/// One outline to cut, and the shape it belongs to.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub poly: Poly,
    pub shape: u64,
}

/// The outlines of the shapes shown that are cut, in drawing order.
pub fn pieces(design: &Design) -> Vec<Piece> {
    design
        .shapes
        .iter()
        .filter(|s| !s.hidden && s.op == Op::Cut)
        .flat_map(|s| s.polys().into_iter().filter(|p| p.pts.len() >= 2).map(move |poly| Piece { poly, shape: s.id }))
        .collect()
}

/// Whether `inner` lies inside the loop `outer`.
fn inside(inner: &Poly, ib: &Bounds, outer: &Poly, ob: &Bounds) -> bool {
    outer.closed
        && ob.contains_bounds(ib)
        && inner.pts.first().is_some_and(|&p| geom::inside(std::slice::from_ref(outer), p))
        && inner
            .pts
            .iter()
            .take(16)
            .all(|&p| geom::inside(std::slice::from_ref(outer), p) || geom::distance_to(std::slice::from_ref(outer), p) < 1e-6)
}

/// Cutting order: the deepest pieces (inside the most others) first, and among pieces
/// equally deep, the nearest to where the blade is, starting from the mat's corner. Lines
/// are cut from whichever end is nearer.
pub fn order(pieces: Vec<Piece>) -> Vec<Piece> {
    let bounds: Vec<Bounds> = pieces.iter().map(|p| Bounds::of_points(&p.poly.pts).unwrap_or_default()).collect();
    let depth: Vec<usize> = pieces
        .iter()
        .zip(&bounds)
        .enumerate()
        .map(|(i, (p, b))| pieces.iter().zip(&bounds).enumerate().filter(|(j, (o, ob))| *j != i && inside(&p.poly, b, &o.poly, ob)).count())
        .collect();
    let mut left: Vec<(usize, Piece)> = depth.into_iter().zip(pieces).collect();
    let mut out = Vec::with_capacity(left.len());
    let mut at: Point = (0.0, 0.0);
    while let Some(deepest) = left.iter().map(|(d, _)| *d).max() {
        let nearest = left
            .iter()
            .enumerate()
            .filter(|(_, (d, _))| *d == deepest)
            .map(|(i, (_, p))| (i, start_distance(&p.poly, at)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        let Some(i) = nearest else { break };
        let (_, mut piece) = left.swap_remove(i);
        if !piece.poly.closed
            && let (Some(&first), Some(&last)) = (piece.poly.pts.first(), piece.poly.pts.last())
            && geom::dist(last, at) < geom::dist(first, at)
        {
            piece.poly.pts.reverse();
        }
        at = if piece.poly.closed { piece.poly.pts.first().copied().unwrap_or(at) } else { piece.poly.pts.last().copied().unwrap_or(at) };
        out.push(piece);
    }
    out
}

/// How far the blade travels to start the piece: to its start, or for a line either end.
fn start_distance(p: &Poly, at: Point) -> f64 {
    let first = p.pts.first().map_or(f64::INFINITY, |&q| geom::dist(q, at));
    if p.closed { first } else { first.min(p.pts.last().map_or(f64::INFINITY, |&q| geom::dist(q, at))) }
}

/// Everything the blade cuts, in the order it's cut: the design, then its weeding.
pub fn plan(design: &Design) -> Vec<Piece> {
    let mut plan = order(pieces(design));
    plan.extend(super::weed::cuts(design, &plan));
    plan
}

/// The paths to send, in order: each loop closed and carried `overcut` mm past its start,
/// each piece `passes` times over.
pub fn cut_paths(design: &Design, overcut: f64, passes: u32) -> Vec<Path> {
    paths_of(plan(design), overcut, passes)
}

/// Pieces already in order, as the paths to send.
pub fn paths_of(pieces: Vec<Piece>, overcut: f64, passes: u32) -> Vec<Path> {
    let mut out = Vec::new();
    for piece in pieces {
        let mut pts = piece.poly.cut_points();
        if piece.poly.closed && overcut > 0.0 {
            let extra = cutpaths::walk(&pts, overcut);
            pts.extend(extra);
        }
        for _ in 0..passes.max(1) {
            out.push(pts.clone());
        }
    }
    out
}

/// What stands in the way of cutting the design, if anything: nothing to cut, or a shape
/// off the mat where the blade can't reach.
pub fn check(design: &Design) -> Result<(), String> {
    let pieces = pieces(design);
    if pieces.is_empty() {
        return Err("There's nothing to cut: add a shape, or show the hidden ones.".into());
    }
    let (w, h) = design.mat_size();
    let mat = Bounds::new(0.0, 0.0, w, h).expand(1e-6);
    for p in &pieces {
        if p.poly.pts.iter().any(|&q| !mat.contains(q)) {
            let name = design.get(p.shape).map_or("A shape", |s| s.name.as_str());
            return Err(format!(
                "{name} is partly off the mat, where the blade can't reach. Move it onto the mat to cut it, or cut the design in tiles (under Mat)."
            ));
        }
    }
    Ok(())
}

/// The shapes that reach past the material, though still on the mat.
pub fn off_material(design: &Design) -> Vec<u64> {
    let m = Bounds::new(0.0, 0.0, design.material.w, design.material.h).expand(1e-6);
    let mut out: Vec<u64> = Vec::new();
    for p in pieces(design) {
        if !out.contains(&p.shape) && p.poly.pts.iter().any(|&q| !m.contains(q)) {
            out.push(p.shape);
        }
    }
    out
}

/// The cut job for a design: on the design's own mat, measured from the mat's corner, with
/// no registration marks to read.
pub fn job(design: &Design, settings: &CutSettings) -> Result<CutJob, String> {
    check(design)?;
    let mut settings = settings.clone();
    settings.mat = design.mat;
    Ok(CutJob { paths: cut_paths(design, settings.overcut_mm, settings.passes), marks: None, settings })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{Kind, Shape};

    fn shape(d: &mut Design, kind: Kind, at: Point) -> u64 {
        d.add(Shape::new(kind, at))
    }

    #[test]
    fn holes_are_cut_before_what_they_are_in() {
        let mut d = Design::default();
        let outer = shape(&mut d, Kind::Rect { w: 100.0, h: 100.0, corner: 0.0 }, (100.0, 100.0));
        let hole = shape(&mut d, Kind::Ellipse { w: 20.0, h: 20.0 }, (100.0, 100.0));
        let near = shape(&mut d, Kind::Rect { w: 10.0, h: 10.0, corner: 0.0 }, (20.0, 20.0));
        let slot = shape(&mut d, Kind::Line { length: 30.0 }, (100.0, 130.0));
        let order: Vec<u64> = order(pieces(&d)).iter().map(|p| p.shape).collect();
        let pos = |id| order.iter().position(|&s| s == id).unwrap();
        assert!(pos(hole) < pos(outer) && pos(slot) < pos(outer), "{order:?}");
        assert!(pos(near) > pos(hole), "pieces inside others go first, wherever they are");
        // A hole inside a hole inside a shape: innermost first.
        let inner = shape(&mut d, Kind::Ellipse { w: 5.0, h: 5.0 }, (100.0, 100.0));
        let order: Vec<u64> = super::order(pieces(&d)).iter().map(|p| p.shape).collect();
        assert_eq!(order.first(), Some(&inner));
    }

    #[test]
    fn lines_are_cut_from_the_nearer_end() {
        let mut d = Design::default();
        shape(&mut d, Kind::Line { length: 40.0 }, (50.0, 10.0));
        let p = order(pieces(&d));
        assert_eq!(p[0].poly.pts.first(), Some(&(30.0, 10.0)));
        let mut d = Design::default();
        let id = shape(&mut d, Kind::Line { length: 40.0 }, (50.0, 10.0));
        d.get_mut(id).unwrap().rotation = 180.0; // drawn from the far end
        let p = order(pieces(&d));
        let first = p[0].poly.pts.first().unwrap();
        assert!((first.0 - 30.0).abs() < 1e-9 && (first.1 - 10.0).abs() < 1e-9, "{first:?}");
    }

    #[test]
    fn loops_close_with_overcut_and_repeat_for_each_pass() {
        let mut d = Design::default();
        shape(&mut d, Kind::Rect { w: 20.0, h: 10.0, corner: 0.0 }, (50.0, 50.0));
        let paths = cut_paths(&d, 1.0, 2);
        assert_eq!(paths.len(), 2);
        let p = &paths[0];
        assert_eq!(p.first(), Some(&(50.0, 45.0)), "from the middle of the top edge");
        assert_eq!(p.last(), Some(&(51.0, 45.0)), "1 mm past the start");
        assert!((crate::cutpaths::paths_length(&paths[..1]) - 61.0).abs() < 1e-9);
    }

    #[test]
    fn hidden_and_off_mat_shapes_are_caught() {
        let mut d = Design::default();
        assert!(check(&d).is_err(), "nothing to cut");
        let id = shape(&mut d, Kind::Ellipse { w: 20.0, h: 20.0 }, (5.0, 50.0));
        let err = check(&d).unwrap_err();
        assert!(err.contains("Circle is partly off the mat"), "{err}");
        d.get_mut(id).unwrap().x = 50.0;
        assert!(check(&d).is_ok());
        d.material = crate::design::Material { w: 40.0, h: 40.0 };
        assert_eq!(off_material(&d), vec![id]);
        d.get_mut(id).unwrap().hidden = true;
        assert!(check(&d).is_err() && off_material(&d).is_empty());
    }

    #[test]
    fn the_job_cuts_on_the_designs_mat_without_marks() {
        let mut d = Design { mat: crate::cutter::gpgl::Mat::Mat12x24, ..Design::default() };
        shape(&mut d, Kind::Rect { w: 20.0, h: 10.0, corner: 0.0 }, (50.0, 400.0));
        let job = job(&d, &CutSettings { passes: 1, ..CutSettings::default() }).unwrap();
        assert!(job.marks.is_none());
        assert_eq!(job.settings.mat, crate::cutter::gpgl::Mat::Mat12x24);
        assert_eq!(job.paths.len(), 1);
    }
}
