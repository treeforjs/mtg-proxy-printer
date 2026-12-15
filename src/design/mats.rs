//! Splitting a design across mats to cut, as the mat preview shows it: each colour on a mat
//! of its own, its pieces packed from the top-left corner of the material. Pieces moved by
//! hand, to another mat or about their mat, stay where they're put, and the layout saves
//! with the design. Shapes attached together are one piece whatever their colours, cut
//! where they are on the canvas; the others are arranged around them. With marks to line up
//! the layers (see [`super::layering`]), every piece is cut where it is in the design, the
//! design moved into the corner as a whole, the same way on every mat.
//!
//! [`pack`] is the one place pieces are arranged, so better nesting can take its place.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::geom::{self, Bounds, Point, Poly};
use super::{Design, Shape};
use crate::cutter::gpgl::{self, Mat};
use crate::materials::{self, Material};

/// The room left between pieces, and between a piece and the edge of the material: a
/// quarter of an inch.
pub const GAP_MM: f64 = 6.35;

/// One mat to cut, and what goes on it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MatPlan {
    /// The colour of the material to load: its shapes' colour.
    pub colour: [u8; 3],
    /// The library material it's cut from (see [`crate::materials`]), by id, when it isn't
    /// the design's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    pub pieces: Vec<Placed>,
}

/// A piece on a mat: the shapes it's made of, and where the top-left corner of the box
/// around them goes on the mat, in millimetres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placed {
    pub shapes: Vec<u64>,
    pub x: f64,
    pub y: f64,
    /// The colour it was when placed: one changed since goes on a mat of its new colour.
    pub colour: [u8; 3],
}

/// Shapes cut together: they keep their places relative to each other on the mat.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// In drawing order.
    pub shapes: Vec<u64>,
    /// The colour of its topmost shape.
    pub colour: [u8; 3],
    /// Where it is on the canvas.
    pub bounds: Bounds,
    /// Some of its shapes are attached, so it's cut where it is on the canvas.
    pub attached: bool,
}

/// Whether the design is cut on a mat for each colour: when that's turned on, and it's
/// neither printed (its colours are ink then, all on one page) nor cut in tiles.
pub fn split(design: &Design) -> bool {
    design.by_colour && !design.tiling.on && !super::print::prints(design)
}

/// Whether two shapes are one piece: shapes attached together, or shapes of the same colour
/// that overlap (a hole in a shape, or a detail on it) or are grouped. A line drawn or a fold
/// scored goes with what it's on, whatever its colour: it isn't a material of its own.
fn together(a: &Shape, ab: &Bounds, b: &Shape, bb: &Bounds) -> bool {
    let colours = a.colour == b.colour || !a.op.cuts() || !b.op.cuts();
    (a.attach.is_some() && a.attach == b.attach) || (colours && ((a.group.is_some() && a.group == b.group) || ab.intersects(bb)))
}

/// The pieces of the shapes shown, in drawing order.
pub fn pieces(design: &Design) -> Vec<Piece> {
    let shown: Vec<(&Shape, Bounds)> = design.shapes.iter().filter(|s| !s.hidden).filter_map(|s| Some((s, s.bounds()?))).collect();
    // Join each shape to the pieces it belongs with, merging them when it joins several.
    let mut clusters: Vec<Vec<usize>> = Vec::new();
    for (i, (s, b)) in shown.iter().enumerate() {
        let (joined, rest): (Vec<Vec<usize>>, Vec<Vec<usize>>) =
            clusters.into_iter().partition(|c| c.iter().any(|&j| shown.get(j).is_some_and(|(o, ob)| together(s, b, o, ob))));
        let mut merged: Vec<usize> = joined.into_iter().flatten().chain([i]).collect();
        merged.sort_unstable();
        clusters = rest;
        clusters.push(merged);
    }
    clusters.sort_by_key(|c| c.first().copied());
    clusters
        .into_iter()
        .filter_map(|c| {
            let members: Vec<&(&Shape, Bounds)> = c.iter().filter_map(|&i| shown.get(i)).collect();
            let bounds = geom::union_all(members.iter().map(|(_, b)| *b))?;
            // The colour of the material: its topmost shape that's cut.
            let colour = members.iter().rev().find(|(s, _)| s.op.cuts()).or(members.last()).map(|(s, _)| s.colour)?;
            let attached = members.iter().any(|(s, _)| s.attach.is_some());
            Some(Piece { shapes: members.iter().map(|(s, _)| s.id).collect(), colour, bounds, attached })
        })
        .collect()
}

/// The outlines of the shapes, where they are on the canvas.
fn outlines(design: &Design, ids: &[u64]) -> Vec<Poly> {
    design.shapes.iter().filter(|s| ids.contains(&s.id)).flat_map(Shape::polys).collect()
}

/// Whether two boxes come closer than `gap`.
fn crowds(a: &Bounds, b: &Bounds, gap: f64) -> bool {
    let g = gap - 1e-6;
    a.x0 < b.x1 + g && b.x0 < a.x1 + g && a.y0 < b.y1 + g && b.y0 < a.y1 + g
}

/// Whether a box from `y0` down to `y1` comes closer than `gap` to `b` up or down: what
/// [`crowds`] asks of the tops and bottoms.
fn crowds_down(y0: f64, y1: f64, b: &Bounds, gap: f64) -> bool {
    let g = gap - 1e-6;
    y0 < b.y1 + g && b.y0 < y1 + g
}

/// Where to put each item on the material `area`, around what's already `taken`: how far to
/// move each one (its outlines as they are now), or None for one that doesn't fit. Items
/// stay `gap` from each other and from the material's edges.
///
/// This first fit puts each item's box, the tallest first, at the first place where it fits
/// going along from the top-left corner, row by row. Nesting the outlines themselves would
/// fit more on a mat; it can take this function's place.
pub fn pack(area: Bounds, taken: &[Vec<Poly>], items: &[Vec<Poly>], gap: f64) -> Vec<Option<Point>> {
    let inner = Bounds::new(area.x0 + gap, area.y0 + gap, area.x1 - gap, area.y1 - gap);
    let mut boxes: Vec<Bounds> = taken.iter().filter_map(|t| Bounds::of_polys(t)).collect();
    let item_boxes: Vec<Option<Bounds>> = items.iter().map(|i| Bounds::of_polys(i)).collect();
    let mut order: Vec<usize> = (0..items.len()).collect();
    let height = |i: &usize| item_boxes.get(*i).copied().flatten().map_or(0.0, |b| b.h());
    order.sort_by(|a, b| height(b).total_cmp(&height(a)).then(a.cmp(b)));
    let mut out = vec![None; items.len()];
    let room = inner.expand(1e-6);
    for i in order {
        let Some(b) = item_boxes.get(i).copied().flatten() else { continue };
        let mut xs: Vec<f64> = std::iter::once(inner.x0).chain(boxes.iter().map(|o| o.x1 + gap)).collect();
        let mut ys: Vec<f64> = std::iter::once(inner.y0).chain(boxes.iter().map(|o| o.y1 + gap)).collect();
        for v in [&mut xs, &mut ys] {
            v.sort_by(f64::total_cmp);
            v.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        }
        let (w, h) = (b.w(), b.h());
        // The first place it fits, along each row from the top. Only the boxes level with a
        // row can crowd a place in it, and past where the material ends nothing fits, along
        // the row or further down: a mat of many small pieces is quick to fill.
        let mut spot = None;
        'rows: for &y in &ys {
            if y + h > room.y1 {
                break;
            }
            let level: Vec<&Bounds> = boxes.iter().filter(|o| crowds_down(y, y + h, o, gap)).collect();
            for &x in &xs {
                if x + w > room.x1 {
                    break;
                }
                let at = Bounds::new(x, y, x + w, y + h);
                if room.contains_bounds(&at) && !level.iter().any(|o| crowds(&at, o, gap)) {
                    spot = Some((x, y));
                    break 'rows;
                }
            }
        }
        if let Some((x, y)) = spot {
            boxes.push(Bounds::new(x, y, x + b.w(), y + b.h()));
            if let Some(slot) = out.get_mut(i) {
                *slot = Some((x - b.x0, y - b.y0));
            }
        }
    }
    out
}

/// The material on a mat, where pieces go.
fn material_area(design: &Design) -> Bounds {
    let (mw, mh) = design.mat_size();
    Bounds::new(0.0, 0.0, design.material.w.min(mw), design.material.h.min(mh))
}

/// A piece's box where it's placed.
fn placed_box(p: &Piece, x: f64, y: f64) -> Bounds {
    Bounds::new(x, y, x + p.bounds.w(), y + p.bounds.h())
}

/// A box as an outline, for what's already on a mat.
fn box_outline(b: &Bounds) -> Vec<Poly> {
    vec![Poly::closed(vec![(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1)])]
}

/// Where a placed piece's box is on its mat.
fn placed_bounds(design: &Design, p: &Placed) -> Option<Bounds> {
    let b = design.bounds(&p.shapes)?;
    Some(Bounds::new(p.x, p.y, p.x + b.w(), p.y + b.h()))
}

/// Where the design's shapes were placed on its mats, by shape, to find a piece's placement
/// by its shapes without looking through every placement for each piece.
struct Placements {
    /// The mat and placement of each shape, once for each time it's there.
    of_shape: HashMap<u64, Vec<(usize, usize)>>,
}

impl Placements {
    fn of(design: &Design) -> Self {
        let mut of_shape: HashMap<u64, Vec<(usize, usize)>> = HashMap::new();
        for (m, plan) in design.mats.iter().enumerate() {
            for (i, p) in plan.pieces.iter().enumerate() {
                for &s in &p.shapes {
                    of_shape.entry(s).or_default().push((m, i));
                }
            }
        }
        Self { of_shape }
    }

    /// The placement `piece` was given, of those not `claimed`: the one of its colour sharing
    /// the most of its shapes, the first of them when several share as many. With it, its mat,
    /// its number on the mat and how many shapes it shares.
    fn best<'a>(&self, design: &'a Design, piece: &Piece, claimed: &HashSet<(usize, usize)>) -> Option<(usize, usize, &'a Placed, usize)> {
        let mut shared: HashMap<(usize, usize), usize> = HashMap::new();
        let mut seen = HashSet::new();
        for s in piece.shapes.iter().filter(|s| seen.insert(**s)) {
            for &at in self.of_shape.get(s).into_iter().flatten() {
                *shared.entry(at).or_default() += 1;
            }
        }
        shared
            .into_iter()
            .filter(|(at, _)| !claimed.contains(at))
            .filter_map(|((m, i), n)| design.mats.get(m)?.pieces.get(i).filter(|p| p.colour == piece.colour).map(|p| (m, i, p, n)))
            .max_by(|a, b| a.3.cmp(&b.3).then((b.0, b.1).cmp(&(a.0, a.1))))
    }
}

/// The mats to cut the design on: as they were laid out by hand, if they were, with anything
/// new or changed since put where there's room on a mat of its colour (or on a mat of its
/// own). Attached pieces go where they are on the canvas, first, and the others around
/// them; with marks to line up the layers, every piece goes where it is in the design. Mats
/// left empty are dropped.
pub fn layout(design: &Design) -> Vec<MatPlan> {
    let area = material_area(design);
    let all = pieces(design);
    let lined_up = super::layering::on(design);
    let (dx, dy) = if lined_up { super::layering::shift(design).unwrap_or_default() } else { (0.0, 0.0) };
    let mut mats: Vec<MatPlan> = design.mats.iter().map(|m| MatPlan { pieces: Vec::new(), ..m.clone() }).collect();
    let mut boxes: Vec<Vec<Bounds>> = vec![Vec::new(); mats.len()];
    let placements = Placements::of(design);
    let mut claimed: HashSet<(usize, usize)> = HashSet::new();
    let mut left: Vec<&Piece> = Vec::new();
    let (fixed, loose): (Vec<&Piece>, Vec<&Piece>) = all.iter().partition(|p| p.attached || lined_up);
    for piece in fixed.into_iter().chain(loose) {
        let best = placements.best(design, piece, &claimed);
        if piece.attached || lined_up {
            // Where it is on the canvas (or in the design, moved with the marks): on the mat
            // it was put on, if it's clear of the others there, or else on the first of its
            // colour it's clear on.
            let b = piece.bounds;
            let at = Bounds::new(b.x0 + dx, b.y0 + dy, b.x1 + dx, b.y1 + dy);
            let room = |m: usize| boxes.get(m).is_some_and(|b| !b.iter().any(|o| crowds(&at, o, 0.0)));
            let stored = best.map(|(m, i, ..)| (m, i));
            let found = stored
                .map(|(m, _)| m)
                .filter(|&m| room(m))
                .or_else(|| (0..mats.len()).find(|&m| mats.get(m).is_some_and(|plan| plan.colour == piece.colour) && room(m)));
            let m = match found {
                Some(m) => m,
                None => {
                    mats.push(MatPlan { colour: piece.colour, material: None, pieces: Vec::new() });
                    boxes.push(Vec::new());
                    mats.len() - 1
                }
            };
            claimed.extend(stored);
            if let (Some(plan), Some(b)) = (mats.get_mut(m), boxes.get_mut(m)) {
                plan.pieces.push(Placed { shapes: piece.shapes.clone(), x: at.x0, y: at.y0, colour: piece.colour });
                b.push(at);
            }
            continue;
        }
        let kept = best.and_then(|(m, i, p, _)| {
            let at = placed_box(piece, p.x, p.y);
            let room = area.expand(1e-6).contains_bounds(&at) && boxes.get(m).is_some_and(|b| !b.iter().any(|o| crowds(&at, o, 0.0)));
            room.then_some((m, i, p, at))
        });
        match kept {
            Some((m, i, p, at)) => {
                claimed.insert((m, i));
                if let (Some(plan), Some(b)) = (mats.get_mut(m), boxes.get_mut(m)) {
                    plan.pieces.push(Placed { shapes: piece.shapes.clone(), x: p.x, y: p.y, colour: piece.colour });
                    b.push(at);
                }
            }
            None => left.push(piece),
        }
    }
    // One too big for the material goes on a mat of its own, in the corner, where the check
    // before cutting will point it out.
    let fits = |p: &Piece| p.bounds.w() <= area.w() - 2.0 * GAP_MM + 1e-6 && p.bounds.h() <= area.h() - 2.0 * GAP_MM + 1e-6;
    let (fitting, too_big): (Vec<&Piece>, Vec<&Piece>) = left.into_iter().partition(|p| fits(p));
    left = fitting;
    for piece in too_big {
        mats.push(MatPlan {
            colour: piece.colour,
            material: None,
            pieces: vec![Placed { shapes: piece.shapes.clone(), x: GAP_MM, y: GAP_MM, colour: piece.colour }],
        });
        boxes.push(vec![placed_box(piece, GAP_MM, GAP_MM)]);
    }
    // The rest go on a mat of their colour where there's room, or onto new mats. Each new
    // mat takes at least the first of them, so this comes to an end.
    while let Some(colour) = left.first().map(|p| p.colour) {
        let (mut todo, rest): (Vec<&Piece>, Vec<&Piece>) = left.into_iter().partition(|p| p.colour == colour);
        left = rest;
        let mut m = 0;
        while !todo.is_empty() {
            if m == mats.len() {
                mats.push(MatPlan { colour, material: None, pieces: Vec::new() });
                boxes.push(Vec::new());
            }
            let (Some(plan), Some(b)) = (mats.get_mut(m), boxes.get_mut(m)) else { break };
            m += 1;
            if plan.colour != colour {
                continue;
            }
            let taken: Vec<Vec<Poly>> = b.iter().map(box_outline).collect();
            let items: Vec<Vec<Poly>> = todo.iter().map(|p| outlines(design, &p.shapes)).collect();
            let spots = pack(area, &taken, &items, GAP_MM);
            let mut unplaced = Vec::new();
            for (piece, spot) in todo.into_iter().zip(spots) {
                match spot {
                    Some((dx, dy)) => {
                        let (x, y) = (piece.bounds.x0 + dx, piece.bounds.y0 + dy);
                        plan.pieces.push(Placed { shapes: piece.shapes.clone(), x, y, colour });
                        b.push(placed_box(piece, x, y));
                    }
                    None => unplaced.push(piece),
                }
            }
            todo = unplaced;
        }
    }
    mats.retain(|m| !m.pieces.is_empty());
    mats
}

/// The design as it's cut on mat `k` of `mats`: only that mat's shapes, each moved to its
/// place on the mat, and the mat's material, with the marks to line up the layers if
/// they're on.
pub fn on_mat(design: &Design, mats: &[MatPlan], k: usize) -> Option<Design> {
    let plan = mats.get(k)?;
    // Each piece's box, the design's shapes gone through once rather than once for each
    // piece: the Cut step asks on every frame, and a mat can hold thousands.
    let mut pieces_of: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, p) in plan.pieces.iter().enumerate() {
        for &id in &p.shapes {
            let of = pieces_of.entry(id).or_default();
            if of.last() != Some(&i) {
                of.push(i);
            }
        }
    }
    let mut boxes: Vec<Option<Bounds>> = vec![None; plan.pieces.len()];
    for s in &design.shapes {
        let Some(of) = pieces_of.get(&s.id) else { continue };
        let Some(b) = s.bounds() else { continue };
        for &i in of {
            if let Some(piece) = boxes.get_mut(i) {
                *piece = Some(piece.map_or(b, |p| p.union(&b)));
            }
        }
    }
    // Where each shape goes: as the first piece holding it puts it.
    let mut moves: HashMap<u64, (f64, f64)> = HashMap::new();
    for (p, b) in plan.pieces.iter().zip(&boxes) {
        let Some(b) = b else { continue };
        for &id in &p.shapes {
            moves.entry(id).or_insert((p.x - b.x0, p.y - b.y0));
        }
    }
    let shapes = design
        .shapes
        .iter()
        .filter_map(|s| {
            let &(dx, dy) = moves.get(&s.id)?;
            Some(Shape { x: s.x + dx, y: s.y + dy, ..s.clone() })
        })
        .collect();
    let cut_material = plan.material.clone().or_else(|| design.cut_material.clone());
    let mut out = Design { shapes, mats: Vec::new(), cut_material, ..design.clone() };
    if super::layering::on(design) {
        for mark in super::layering::shapes(design, plan.colour) {
            let id = out.new_id();
            out.shapes.push(Shape { id, ..mark });
        }
    }
    Some(out)
}

/// The mats with the piece holding `shape` moved to mat `to`, or to a mat of its own when
/// `to` is past the last: placed where there's room, or where it is when there's none (or
/// when it's attached, or lined up with the marks, and so stays where it is).
pub fn move_piece(design: &Design, mats: &[MatPlan], shape: u64, to: usize) -> Vec<MatPlan> {
    let mut mats = mats.to_vec();
    let Some((from, i)) = find(&mats, shape) else { return mats };
    let Some(placed) = mats.get_mut(from).filter(|_| from != to).map(|m| m.pieces.remove(i)) else { return mats };
    if to >= mats.len() {
        mats.push(MatPlan { colour: placed.colour, material: None, pieces: Vec::new() });
    }
    let area = material_area(design);
    let to = to.min(mats.len() - 1);
    let Some(plan) = mats.get_mut(to) else { return mats };
    let taken: Vec<Vec<Poly>> = plan.pieces.iter().filter_map(|p| placed_bounds(design, p)).map(|b| box_outline(&b)).collect();
    let item = outlines(design, &placed.shapes);
    let attached = super::layering::on(design) || placed.shapes.iter().any(|id| design.get(*id).is_some_and(|s| s.attach.is_some()));
    let spot = if attached { None } else { pack(area, &taken, std::slice::from_ref(&item), GAP_MM).first().copied().flatten() };
    let (x, y) = match (spot, Bounds::of_polys(&item)) {
        (Some((dx, dy)), Some(b)) => (b.x0 + dx, b.y0 + dy),
        _ => (placed.x, placed.y),
    };
    plan.pieces.push(Placed { x, y, ..placed });
    mats.retain(|m| !m.pieces.is_empty());
    mats
}

/// The mats with the piece holding `shape` moved by `(dx, dy)` on its mat.
pub fn nudge_piece(mats: &[MatPlan], shape: u64, dx: f64, dy: f64) -> Vec<MatPlan> {
    let mut mats = mats.to_vec();
    if let Some((m, i)) = find(&mats, shape)
        && let Some(p) = mats.get_mut(m).and_then(|m| m.pieces.get_mut(i))
    {
        p.x += dx;
        p.y += dy;
    }
    mats
}

/// Whether the piece holding `shape`, moved by `(dx, dy)` on its mat, stays clear of the
/// other pieces there, so none is cut through.
pub fn clear_of_others(design: &Design, mats: &[MatPlan], shape: u64, dx: f64, dy: f64) -> bool {
    let Some((m, i)) = find(mats, shape) else { return false };
    let Some(plan) = mats.get(m) else { return false };
    let Some(b) = plan.pieces.get(i).and_then(|p| placed_bounds(design, p)) else { return false };
    let moved = Bounds::new(b.x0 + dx, b.y0 + dy, b.x1 + dx, b.y1 + dy);
    plan.pieces.iter().enumerate().filter(|(j, _)| *j != i).filter_map(|(_, p)| placed_bounds(design, p)).all(|o| !crowds(&moved, &o, 0.0))
}

/// Whether the piece holding `shape` is attached, and so cut where it is on the canvas.
pub fn is_attached(design: &Design, mats: &[MatPlan], shape: u64) -> bool {
    let shapes = find(mats, shape).and_then(|(m, i)| mats.get(m)?.pieces.get(i)).map_or(&[][..], |p| p.shapes.as_slice());
    shapes.iter().any(|id| design.get(*id).is_some_and(|s| s.attach.is_some()))
}

/// Which mat, and which piece on it, holds `shape`.
pub fn find(mats: &[MatPlan], shape: u64) -> Option<(usize, usize)> {
    mats.iter().enumerate().find_map(|(m, plan)| plan.pieces.iter().position(|p| p.shapes.contains(&shape)).map(|i| (m, i)))
}

impl Design {
    /// The shapes, and every shape attached to any of them.
    pub fn with_attached(&self, ids: &[u64]) -> Vec<u64> {
        let sets: Vec<u64> = ids.iter().filter_map(|&id| self.get(id)?.attach).collect();
        self.shapes.iter().filter(|s| ids.contains(&s.id) || s.attach.is_some_and(|a| sets.contains(&a))).map(|s| s.id).collect()
    }

    /// Attach the shapes (with their groups, and what they're attached to already), so
    /// they're cut on one mat, where they are on the canvas. Returns the attachment's id.
    pub fn attach(&mut self, ids: &[u64]) -> Option<u64> {
        let all = self.with_attached(&self.with_groups(ids));
        if all.is_empty() {
            return None;
        }
        let a = self.new_id();
        for s in self.shapes.iter_mut().filter(|s| all.contains(&s.id)) {
            s.attach = Some(a);
        }
        Some(a)
    }

    /// Let the shapes, and those attached to them, be arranged on the mats again.
    pub fn detach(&mut self, ids: &[u64]) {
        for id in self.with_attached(ids) {
            if let Some(s) = self.get_mut(id) {
                s.attach = None;
            }
        }
    }

    /// Whether attaching the shapes would change anything: they aren't all attached to each
    /// other already.
    pub fn can_attach(&self, ids: &[u64]) -> bool {
        let all = self.with_groups(ids);
        let first = all.first().and_then(|id| self.get(*id)).map(|s| s.attach);
        match first {
            Some(Some(a)) => !self.with_attached(&all).iter().all(|id| self.get(*id).is_some_and(|s| s.attach == Some(a))),
            Some(None) => true,
            None => false,
        }
    }
}

/// Sizes of material on the roll, (name, width, length) in mm.
pub const ROLL_SIZES: [(&str, f64, f64); 4] = [
    ("12 in × 3 ft", 304.8, 914.4),
    ("12 in × 5 ft", 304.8, 1524.0),
    ("12 in × 3 m", 304.8, gpgl::MAX_ROLL_MM),
    ("13 in × 3 m", 330.2, gpgl::MAX_ROLL_MM),
];

/// The widest and longest material cut from the roll: as much as a Cameo 5 takes.
pub fn roll_limits() -> (f64, f64) {
    let width = gpgl::MODELS.iter().find(|m| m.name == "Cameo 5").map_or(304.8, |m| f64::from(m.width_tenth_mm) / 10.0);
    (width, gpgl::MAX_ROLL_MM)
}

/// What the design's cut on: "mat", or "roll" when it's cut from the roll without one.
pub fn word(design: &Design) -> &'static str {
    if design.mat == Mat::None { "roll" } else { "mat" }
}

/// How far down the material the shapes shown reach: how much of the roll a cut uses.
pub fn roll_used(design: &Design) -> f64 {
    let shown: Vec<u64> = design.shapes.iter().filter(|s| !s.hidden).map(|s| s.id).collect();
    design.bounds(&shown).map_or(0.0, |b| b.y1.max(0.0))
}

impl Design {
    /// Cut on another mat, or from the roll. The material is cut down to fit a mat; off the
    /// roll it's as wide as the cutter takes at most, and a yard of it to start with.
    pub fn set_mat(&mut self, mat: Mat) {
        if mat == Mat::None {
            let (w, h) = roll_limits();
            self.material.w = self.material.w.min(w);
            self.material.h = self.material.h.max(ROLL_SIZES[0].2).min(h);
        }
        self.mat = mat;
        let (w, h) = self.mat_size();
        self.material.w = self.material.w.min(w);
        self.material.h = self.material.h.min(h);
    }
}

/// The library material mat `k` is cut from: its own, or else the design's.
pub fn mat_material(design: &Design, mats: &[MatPlan], k: usize) -> Option<String> {
    mats.get(k).and_then(|p| p.material.clone()).or_else(|| design.cut_material.clone())
}

/// What to load on mat `k`, by colour and material: "red card stock (65–80 lb)".
pub fn material_text(design: &Design, mats: &[MatPlan], k: usize, own: &[Material]) -> String {
    let colour = mats.get(k).map_or("", |p| colour_name(p.colour));
    let name = match mat_material(design, mats, k).and_then(|id| materials::find(own, &id)) {
        // The library's names are everyday words, so they go in lower case in a sentence;
        // your own may be names.
        Some(m) if materials::is_built_in(&m.id) => {
            let mut c = m.name.chars();
            c.next().map(|f| f.to_lowercase().chain(c).collect()).unwrap_or_default()
        }
        Some(m) => m.name,
        None => "material".to_owned(),
    };
    format!("{colour} {name}").trim_start().to_owned()
}

/// A colour's everyday name, to say which material to load: "red", "light blue".
pub fn colour_name([r, g, b]: [u8; 3]) -> &'static str {
    let (r, g, b) = (f64::from(r) / 255.0, f64::from(g) / 255.0, f64::from(b) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    let s = if d < 1e-9 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()) };
    if s < 0.18 || d < 0.08 {
        return match l {
            l if l < 0.18 => "black",
            l if l > 0.88 => "white",
            _ => "grey",
        };
    }
    let h = if (max - r).abs() < 1e-9 {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if (max - g).abs() < 1e-9 {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    match h {
        h if !(15.0..345.0).contains(&h) => "red",
        h if h < 42.0 && l < 0.4 => "brown",
        h if h < 42.0 => "orange",
        h if h < 70.0 => "yellow",
        h if h < 165.0 => "green",
        h if h < 185.0 => "teal",
        h if h < 210.0 => "light blue",
        h if h < 255.0 => "blue",
        h if h < 290.0 => "purple",
        _ => "pink",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{COLOURS, Kind, Material};

    const RED: [u8; 3] = [0xE0, 0x5A, 0x47];
    const BLUE: [u8; 3] = [0x4F, 0x5B, 0xD5];
    const GREEN: [u8; 3] = [0x2E, 0x9E, 0x6B];

    fn square(d: &mut Design, x: f64, y: f64, size: f64, colour: [u8; 3]) -> u64 {
        let id = d.add(Shape::new(Kind::Rect { w: size, h: size, corner: 0.0 }, (x, y)));
        d.get_mut(id).unwrap().colour = colour;
        id
    }

    fn circle(d: &mut Design, x: f64, y: f64, size: f64, colour: [u8; 3]) -> u64 {
        let id = d.add(Shape::new(Kind::Ellipse { w: size, h: size }, (x, y)));
        d.get_mut(id).unwrap().colour = colour;
        id
    }

    /// Every piece on every mat is on the material, and no two overlap.
    fn tidy(d: &Design, mats: &[MatPlan]) {
        let area = Bounds::new(0.0, 0.0, d.material.w, d.material.h);
        for (k, m) in mats.iter().enumerate() {
            let on = on_mat(d, mats, k).unwrap();
            let boxes: Vec<Bounds> = m.pieces.iter().map(|p| on.bounds(&p.shapes).unwrap()).collect();
            for (i, b) in boxes.iter().enumerate() {
                assert!(area.expand(1e-6).contains_bounds(b), "mat {k}: {b:?} is off the material");
                for o in boxes.iter().skip(i + 1) {
                    assert!(!b.intersects(o), "mat {k}: {b:?} and {o:?} overlap");
                }
            }
        }
    }

    #[test]
    fn each_colour_goes_on_a_mat_of_its_own() {
        let mut d = Design::default();
        let r1 = square(&mut d, 100.0, 100.0, 20.0, RED);
        let b1 = square(&mut d, 150.0, 100.0, 30.0, BLUE);
        let r2 = circle(&mut d, 200.0, 200.0, 40.0, RED);
        let g1 = square(&mut d, 250.0, 250.0, 10.0, GREEN);
        let mats = layout(&d);
        assert_eq!(mats.iter().map(|m| m.colour).collect::<Vec<_>>(), [RED, BLUE, GREEN], "in the order the colours come");
        let ids = |m: &MatPlan| m.pieces.iter().flat_map(|p| p.shapes.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&mats[0]), [r1, r2]);
        assert_eq!((ids(&mats[1]), ids(&mats[2])), (vec![b1], vec![g1]));
        // Packed from the corner, the tallest first, a quarter inch apart.
        let red = on_mat(&d, &mats, 0).unwrap();
        let (c, s) = (red.get(r2).unwrap().bounds().unwrap(), red.get(r1).unwrap().bounds().unwrap());
        assert!((c.x0 - GAP_MM).abs() < 1e-6 && (c.y0 - GAP_MM).abs() < 1e-6, "{c:?}");
        assert!((s.x0 - (c.x1 + GAP_MM)).abs() < 1e-6 && (s.y0 - GAP_MM).abs() < 1e-6, "beside it: {s:?}");
        tidy(&d, &mats);
        // A design of one colour is one mat.
        let mut one = Design::default();
        for i in 0..5 {
            square(&mut one, 30.0 + 40.0 * f64::from(i), 50.0, 25.0, BLUE);
        }
        assert_eq!(layout(&one).len(), 1);
    }

    #[test]
    fn holes_details_and_groups_stay_with_their_shape() {
        let mut d = Design::default();
        let outer = square(&mut d, 200.0, 200.0, 60.0, RED);
        let hole = circle(&mut d, 200.0, 200.0, 20.0, RED);
        let detail = circle(&mut d, 230.0, 230.0, 10.0, BLUE);
        let a = square(&mut d, 50.0, 250.0, 10.0, RED);
        let b = square(&mut d, 100.0, 280.0, 10.0, RED);
        let other = square(&mut d, 150.0, 150.0, 5.0, GREEN);
        d.group(&[a, b, other]);
        let p = pieces(&d);
        let shapes: Vec<Vec<u64>> = p.iter().map(|p| p.shapes.clone()).collect();
        assert!(shapes.contains(&vec![outer, hole]), "the hole stays in its shape: {shapes:?}");
        assert!(shapes.contains(&vec![detail]), "a detail of another colour goes on its own mat");
        assert!(shapes.contains(&vec![a, b]) && shapes.contains(&vec![other]), "a group keeps each colour together");
        let mats = layout(&d);
        let red = on_mat(&d, &mats, 0).unwrap();
        let (o, h) = (red.get(outer).unwrap(), red.get(hole).unwrap());
        assert!((o.x - h.x).abs() < 1e-9 && (o.y - h.y).abs() < 1e-9, "still in the middle");
        let (sa, sb) = (red.get(a).unwrap(), red.get(b).unwrap());
        assert!((sb.x - sa.x - 50.0).abs() < 1e-9 && (sb.y - sa.y - 30.0).abs() < 1e-9, "the group keeps its shape");
        // Inner cuts still go first on the mat.
        let order: Vec<u64> = crate::design::cut::order(crate::design::cut::pieces(&red)).iter().map(|p| p.shape).collect();
        assert!(order.iter().position(|&s| s == hole) < order.iter().position(|&s| s == outer));
        tidy(&d, &mats);
    }

    #[test]
    fn pieces_that_dont_fit_go_onto_another_mat() {
        let mut d = Design { material: Material { w: 100.0, h: 100.0 }, ..Design::default() };
        let ids: Vec<u64> = (0..5).map(|i| square(&mut d, 30.0 + 50.0 * f64::from(i), 30.0, 40.0, BLUE)).collect();
        let mats = layout(&d);
        // Two 40 mm squares fit across and down 100 mm with the gaps: four to a mat.
        assert_eq!(mats.iter().map(|m| m.pieces.len()).collect::<Vec<_>>(), [4, 1]);
        assert!(mats.iter().all(|m| m.colour == BLUE));
        tidy(&d, &mats);
        // One too big for the material is on a mat of its own, and pointed out before cutting.
        let big = square(&mut d, 50.0, 50.0, 150.0, RED);
        let mats = layout(&d);
        let k = mats.iter().position(|m| m.pieces.iter().any(|p| p.shapes == [big])).unwrap();
        assert_eq!(mats[k].pieces.len(), 1);
        assert!(crate::design::cut::off_material(&on_mat(&d, &mats, k).unwrap()) == [big]);
        assert!(ids.iter().all(|id| find(&mats, *id).is_some()));
    }

    #[test]
    fn pieces_move_between_mats_and_about_their_mat() {
        let mut d = Design::default();
        let r = square(&mut d, 100.0, 100.0, 20.0, RED);
        let b = square(&mut d, 150.0, 100.0, 30.0, BLUE);
        let r2 = square(&mut d, 200.0, 200.0, 20.0, RED);
        let mats = layout(&d);
        assert_eq!(mats.len(), 2);
        // Onto the blue mat, beside what's there.
        d.mats = move_piece(&d, &mats, r2, 1);
        let mats = layout(&d);
        assert_eq!(find(&mats, r2).map(|f| f.0), Some(1));
        assert_eq!(mats[1].pieces.len(), 2);
        tidy(&d, &mats);
        // Onto a mat of its own; the mat it leaves empty goes.
        d.mats = move_piece(&d, &mats, b, 9);
        let mats = layout(&d);
        assert_eq!(mats.len(), 3);
        assert_eq!(find(&mats, b), Some((2, 0)));
        d.mats = move_piece(&d, &mats, r2, 0);
        d.mats = move_piece(&d, &d.mats.clone(), b, 0);
        let mats = layout(&d);
        assert_eq!(mats.len(), 1, "{mats:?}");
        tidy(&d, &mats);
        // Dragged about its mat, it stays put, wherever the shape goes on the canvas.
        let (m, i) = find(&mats, r).unwrap();
        let before = (mats[m].pieces[i].x, mats[m].pieces[i].y);
        d.mats = nudge_piece(&mats, r, 100.0, 150.0);
        d.move_by(&[r], -40.0, 7.0);
        let mats = layout(&d);
        let (m, i) = find(&mats, r).unwrap();
        assert_eq!((mats[m].pieces[i].x, mats[m].pieces[i].y), (before.0 + 100.0, before.1 + 150.0));
        // Something new goes where there's room, around what's been placed by hand.
        let new = square(&mut d, 20.0, 20.0, 25.0, RED);
        let mats = layout(&d);
        assert_eq!(find(&mats, new).map(|f| f.0), Some(0));
        tidy(&d, &mats);
        // A shape recoloured goes onto a mat of its new colour.
        d.get_mut(new).unwrap().colour = GREEN;
        let mats = layout(&d);
        assert_eq!(mats.last().map(|m| (m.colour, m.pieces.len())), Some((GREEN, 1)));
        // Dragged off the material, it's packed back on.
        d.mats = nudge_piece(&mats, r, 900.0, 0.0);
        tidy(&d, &layout(&d));
        // Deleted shapes leave their mats.
        d.delete(&[r, r2, b]);
        assert_eq!(layout(&d).len(), 1);
    }

    #[test]
    fn hidden_shapes_stay_off_the_mats() {
        let mut d = Design::default();
        let a = square(&mut d, 50.0, 50.0, 20.0, RED);
        let b = square(&mut d, 100.0, 50.0, 20.0, BLUE);
        d.get_mut(b).unwrap().hidden = true;
        let mats = layout(&d);
        assert_eq!(mats.len(), 1);
        assert_eq!(on_mat(&d, &mats, 0).unwrap().shapes.iter().map(|s| s.id).collect::<Vec<_>>(), [a]);
        assert!(on_mat(&d, &mats, 1).is_none());
    }

    #[test]
    fn the_layout_saves_with_the_design() {
        let mut d = Design::default();
        square(&mut d, 100.0, 100.0, 20.0, RED);
        let b = square(&mut d, 150.0, 100.0, 30.0, BLUE);
        let plain = serde_json::to_string(&d).unwrap();
        assert!(!plain.contains("mats"), "nothing saved until the mats are changed: {plain}");
        let mut mats = move_piece(&d, &layout(&d), b, 0);
        mats[0].material = Some("vinyl".into());
        d.mats = mats;
        let json = serde_json::to_string(&d).unwrap();
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back, d);
        assert_eq!(layout(&back), layout(&d));
        assert_eq!(on_mat(&back, &layout(&back), 0).unwrap().cut_material.as_deref(), Some("vinyl"));
    }

    #[test]
    fn a_mat_cuts_as_a_design_of_its_own() {
        let mut d = Design::default();
        square(&mut d, 280.0, 280.0, 20.0, RED);
        circle(&mut d, 10.0, 290.0, 30.0, BLUE); // partly off the mat on the canvas
        let mats = layout(&d);
        for k in 0..mats.len() {
            let on = on_mat(&d, &mats, k).unwrap();
            let job = crate::design::cut::job(&on, &crate::cutter::gpgl::CutSettings::default()).unwrap();
            for p in job.iter().flat_map(|s| s.job.paths.iter()).flatten() {
                assert!(p.0 >= GAP_MM - 1.5 && p.1 >= GAP_MM - 1.5, "in the corner: {p:?}");
            }
        }
    }

    #[test]
    fn packing_fills_rows_around_what_is_there() {
        let sq = |x: f64, y: f64, w: f64, h: f64| vec![Poly::closed(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)])];
        let area = Bounds::new(0.0, 0.0, 100.0, 100.0);
        let spots = pack(area, &[sq(0.0, 0.0, 50.0, 50.0)], &[sq(10.0, 10.0, 20.0, 20.0), sq(0.0, 0.0, 60.0, 30.0), sq(0.0, 0.0, 200.0, 5.0)], 5.0);
        assert_eq!(spots[0], Some((45.0, -5.0)), "beside what's there");
        assert_eq!(spots[1], Some((5.0, 55.0)), "the wide one below it");
        assert_eq!(spots[2], None, "too wide for the material");
    }

    /// Numbers that look random, the same every run.
    fn numbers(seed: u64) -> impl FnMut(u64) -> u64 {
        let mut x = seed;
        move |below| {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (x >> 33) % below.max(1)
        }
    }

    #[test]
    fn packing_many_pieces_finds_the_places_trying_each_one_would() {
        // Each place along each row, against every box, as it was first written.
        let one_by_one = |area: Bounds, taken: &[Vec<Poly>], items: &[Vec<Poly>], gap: f64| {
            let inner = Bounds::new(area.x0 + gap, area.y0 + gap, area.x1 - gap, area.y1 - gap);
            let mut boxes: Vec<Bounds> = taken.iter().filter_map(|t| Bounds::of_polys(t)).collect();
            let item_boxes: Vec<Option<Bounds>> = items.iter().map(|i| Bounds::of_polys(i)).collect();
            let mut order: Vec<usize> = (0..items.len()).collect();
            let height = |i: &usize| item_boxes[*i].map_or(0.0, |b| b.h());
            order.sort_by(|a, b| height(b).total_cmp(&height(a)).then(a.cmp(b)));
            let mut out = vec![None; items.len()];
            for i in order {
                let Some(b) = item_boxes[i] else { continue };
                let mut xs: Vec<f64> = std::iter::once(inner.x0).chain(boxes.iter().map(|o| o.x1 + gap)).collect();
                let mut ys: Vec<f64> = std::iter::once(inner.y0).chain(boxes.iter().map(|o| o.y1 + gap)).collect();
                for v in [&mut xs, &mut ys] {
                    v.sort_by(f64::total_cmp);
                    v.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
                }
                let spot = ys.iter().flat_map(|&y| xs.iter().map(move |&x| (x, y))).find(|&(x, y)| {
                    let at = Bounds::new(x, y, x + b.w(), y + b.h());
                    inner.expand(1e-6).contains_bounds(&at) && !boxes.iter().any(|o| crowds(&at, o, gap))
                });
                if let Some((x, y)) = spot {
                    boxes.push(Bounds::new(x, y, x + b.w(), y + b.h()));
                    out[i] = Some((x - b.x0, y - b.y0));
                }
            }
            out
        };
        let sq = |x: f64, y: f64, w: f64, h: f64| vec![Poly::closed(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)])];
        let (mut placed, mut left_out) = (0, 0);
        for seed in 0..6 {
            let mut n = numbers(seed);
            let area = Bounds::new(0.0, 0.0, 100.0 + n(200) as f64, 100.0 + n(300) as f64);
            let taken: Vec<Vec<Poly>> = (0..n(6)).map(|_| sq(n(200) as f64, n(300) as f64, 5.0 + n(60) as f64, 5.0 + n(60) as f64)).collect();
            // Sizes in whole and half millimetres, so many come out level with each other.
            let items: Vec<Vec<Poly>> =
                (0..90).map(|_| sq(n(100) as f64, n(100) as f64, 2.0 + n(60) as f64 / 2.0, 2.0 + n(60) as f64 / 2.0)).collect();
            for gap in [0.0, GAP_MM, 2.5] {
                let spots = pack(area, &taken, &items, gap);
                assert_eq!(spots, one_by_one(area, &taken, &items, gap), "seed {seed}, gap {gap}");
                placed += spots.iter().filter(|s| s.is_some()).count();
                left_out += spots.iter().filter(|s| s.is_none()).count();
            }
        }
        assert!(placed > 1000 && left_out > 100, "{placed} placed, {left_out} left out");
    }

    #[test]
    fn a_piece_finds_its_placement_by_its_shapes() {
        // Every placement looked through for each piece, as it was first written.
        let one_by_one = |design: &Design, piece: &Piece, claimed: &HashSet<(usize, usize)>| {
            design
                .mats
                .iter()
                .enumerate()
                .flat_map(|(m, plan)| plan.pieces.iter().enumerate().map(move |(i, p)| (m, i, p)))
                .filter(|(m, i, p)| !claimed.contains(&(*m, *i)) && p.colour == piece.colour)
                .map(|(m, i, p)| (m, i, p, p.shapes.iter().filter(|s| piece.shapes.contains(s)).count()))
                .filter(|(.., shared)| *shared > 0)
                .fold(None::<(usize, usize, &Placed, usize)>, |best, c| if best.is_some_and(|b| b.3 >= c.3) { best } else { Some(c) })
                .map(|(m, i, _, n)| (m, i, n))
        };
        for seed in 0..20 {
            let mut n = numbers(seed);
            // Placements of shapes 1 to 40 in two colours, some shapes in more than one, and
            // some twice in one, as a file edited by hand might have them.
            let colours = [RED, BLUE];
            let mats = (0..1 + n(4))
                .map(|_| MatPlan {
                    colour: colours[n(2) as usize],
                    material: None,
                    pieces: (0..n(8))
                        .map(|_| Placed { shapes: (0..1 + n(5)).map(|_| 1 + n(40)).collect(), x: 0.0, y: 0.0, colour: colours[n(2) as usize] })
                        .collect(),
                })
                .collect();
            let d = Design { mats, ..Design::default() };
            let placements = Placements::of(&d);
            for _ in 0..30 {
                let piece = Piece {
                    shapes: (0..1 + n(6)).map(|_| 1 + n(40)).collect(),
                    colour: colours[n(2) as usize],
                    bounds: Bounds::new(0.0, 0.0, 1.0, 1.0),
                    attached: false,
                };
                let claimed: HashSet<(usize, usize)> = (0..n(4)).map(|_| (n(5) as usize, n(8) as usize)).collect();
                let found = placements.best(&d, &piece, &claimed).map(|(m, i, _, n)| (m, i, n));
                assert_eq!(found, one_by_one(&d, &piece, &claimed), "seed {seed}: {piece:?} with {claimed:?} claimed");
            }
        }
    }

    #[test]
    fn a_mat_of_many_pieces_is_as_a_piece_by_piece_look_finds_it() {
        // Each piece against every shape, and each shape against every move, as first written.
        let one_by_one = |design: &Design, mats: &[MatPlan], k: usize| {
            let plan = mats.get(k)?;
            let mut moves: Vec<(u64, f64, f64)> = Vec::new();
            for p in &plan.pieces {
                let Some(b) = design.bounds(&p.shapes) else { continue };
                moves.extend(p.shapes.iter().map(|&id| (id, p.x - b.x0, p.y - b.y0)));
            }
            let shapes: Vec<Shape> = design
                .shapes
                .iter()
                .filter_map(|s| {
                    let &(_, dx, dy) = moves.iter().find(|(id, ..)| *id == s.id)?;
                    Some(Shape { x: s.x + dx, y: s.y + dy, ..s.clone() })
                })
                .collect();
            Some(shapes)
        };
        let mut d = Design { material: Material { w: 304.8, h: 304.8 }, ..Design::default() };
        let mut n = numbers(11);
        for i in 0..300 {
            let (x, y) = (5.0 + n(290) as f64, 5.0 + n(290) as f64);
            let colour = [RED, BLUE][i % 2];
            if i % 3 == 0 {
                circle(&mut d, x, y, 3.0 + n(8) as f64, colour)
            } else {
                square(&mut d, x, y, 3.0 + n(8) as f64, colour)
            };
        }
        // A twin with the same id as another shape.
        let twin = Shape { x: d.shapes[4].x + 20.0, ..d.shapes[4].clone() };
        d.shapes.push(twin);
        let mut mats = layout(&d);
        // Pieces in more than one place, ids twice in a piece, ids of no shape, and a piece of none.
        let ids: Vec<u64> = d.shapes.iter().map(|s| s.id).collect();
        mats[0].pieces.push(Placed { shapes: vec![ids[1], ids[1], 99_999], x: 40.0, y: 50.0, colour: RED });
        mats[0].pieces.push(Placed { shapes: vec![ids[7], ids[4]], x: 3.0, y: 9.0, colour: RED });
        mats[0].pieces.push(Placed { shapes: vec![99_998], x: 1.0, y: 1.0, colour: RED });
        mats[1].pieces.push(Placed { shapes: Vec::new(), x: 0.0, y: 0.0, colour: BLUE });
        let mut on = 0;
        for k in 0..=mats.len() {
            let now = on_mat(&d, &mats, k);
            assert_eq!(now.as_ref().map(|d| d.shapes.clone()), one_by_one(&d, &mats, k), "mat {k}");
            on += now.map_or(0, |d| d.shapes.len());
        }
        assert!(on > 300, "{on} shapes on the mats");
    }

    #[test]
    fn a_busy_design_laid_out_again_stays_where_it_was() {
        let mut d = Design { material: Material { w: 304.8, h: 304.8 }, ..Design::default() };
        let mut n = numbers(7);
        for i in 0..400 {
            let (x, y) = (5.0 + n(290) as f64, 5.0 + n(290) as f64);
            let colour = [RED, BLUE, GREEN][i % 3];
            if i % 2 == 0 {
                square(&mut d, x, y, 3.0 + n(8) as f64, colour)
            } else {
                circle(&mut d, x, y, 3.0 + n(8) as f64, colour)
            };
        }
        let first = layout(&d);
        tidy(&d, &first);
        assert!(first.len() >= 3, "{} mats", first.len());
        // Kept with the design, the next layout starts from it, and nothing moves.
        let kept = Design { mats: first.clone(), ..d.clone() };
        assert_eq!(layout(&kept), first);
    }

    #[test]
    fn attached_shapes_are_cut_where_they_are() {
        let mut d = Design::default();
        let a = square(&mut d, 100.0, 100.0, 20.0, RED);
        let b = circle(&mut d, 160.0, 130.0, 30.0, BLUE);
        let c = square(&mut d, 250.0, 250.0, 20.0, RED);
        assert!(d.can_attach(&[a, b]));
        let set = d.attach(&[a, b]).unwrap();
        assert!(!d.can_attach(&[a, b]) && !d.can_attach(&[b]), "attached already");
        assert!(d.can_attach(&[a, c]));
        assert_eq!(d.with_attached(&[b]), [a, b]);
        let p = pieces(&d);
        assert!(p.iter().any(|p| p.shapes == [a, b] && p.attached && p.colour == BLUE), "one piece, of its topmost colour: {p:?}");
        let mats = layout(&d);
        let (m, _) = find(&mats, a).unwrap();
        assert_eq!(find(&mats, b).map(|f| f.0), Some(m), "on one mat");
        assert!(is_attached(&d, &mats, a) && !is_attached(&d, &mats, c));
        let on = on_mat(&d, &mats, m).unwrap();
        for id in [a, b] {
            let (was, now) = (d.get(id).unwrap(), on.get(id).unwrap());
            assert_eq!((now.x, now.y), (was.x, was.y), "exactly where it is on the canvas");
        }
        // The others go round them, even where they were put by hand.
        let loose = square(&mut d, 30.0, 30.0, 20.0, BLUE);
        d.mats = layout(&d);
        let (rm, ri) = find(&d.mats, loose).unwrap();
        d.mats[rm].pieces[ri].x = 95.0;
        d.mats[rm].pieces[ri].y = 95.0;
        let mats = layout(&d);
        tidy(&d, &mats);
        let (rm, ri) = find(&mats, loose).unwrap();
        assert!((mats[rm].pieces[ri].x - 95.0).abs() > 1.0, "moved off the attached shapes");
        // Moved to another mat, an attached piece stays where it is.
        let to = mats.iter().position(|p| p.colour == RED).unwrap();
        let moved = move_piece(&d, &mats, a, to);
        let (m, i) = find(&moved, a).unwrap();
        assert_eq!((m, moved[m].pieces[i].x, moved[m].pieces[i].y), (to, 90.0, 90.0));
        d.mats = moved;
        assert_eq!(find(&layout(&d), b).map(|f| f.0), Some(to));
        // Copies are attached to each other, not to the shapes they came from.
        let copies = d.duplicate(&[a, b], 5.0);
        let attach: Vec<Option<u64>> = copies.iter().map(|id| d.get(*id).unwrap().attach).collect();
        assert!(attach[0].is_some() && attach[0] == attach[1] && attach[0] != Some(set));
        // It saves with the design.
        let back: Design = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(back.get(a).unwrap().attach, Some(set));
        assert!(!serde_json::to_string(back.get(c).unwrap()).unwrap().contains("attach"));
        // Detached, the shapes are arranged on the mats again.
        d.detach(&[b]);
        assert!(d.shapes.iter().filter(|s| [a, b].contains(&s.id)).all(|s| s.attach.is_none()));
        assert!(!pieces(&d).iter().any(|p| p.shapes == [a, b]));
    }

    #[test]
    fn a_dragged_piece_keeps_clear_of_the_others() {
        let mut d = Design::default();
        let a = square(&mut d, 100.0, 100.0, 20.0, RED);
        let b = square(&mut d, 150.0, 100.0, 30.0, RED);
        let mats = layout(&d);
        let (m, i) = find(&mats, a).unwrap();
        let (j, k) = find(&mats, b).unwrap();
        assert_eq!(m, j);
        let (pa, pb) = (&mats[m].pieces[i], &mats[m].pieces[k]);
        assert!(clear_of_others(&d, &mats, a, 0.0, 100.0), "down onto empty material");
        assert!(!clear_of_others(&d, &mats, a, pb.x - pa.x, pb.y - pa.y), "onto the other piece");
        assert!(!clear_of_others(&d, &mats, 999, 0.0, 0.0), "no such piece");
    }

    #[test]
    fn a_mat_says_what_to_load_on_it() {
        let mut d = Design { cut_material: Some("card-stock".into()), ..Design::default() };
        square(&mut d, 100.0, 100.0, 20.0, RED);
        let b = square(&mut d, 150.0, 100.0, 30.0, BLUE);
        let mut mats = layout(&d);
        assert_eq!(material_text(&d, &mats, 0, &[]), "red card stock (65–80 lb)");
        mats[1].material = Some("own-1".into());
        let own = [crate::materials::Material { id: "own-1".into(), name: "Shimmer Vinyl".into(), ..Default::default() }];
        assert_eq!(material_text(&d, &mats, 1, &own), "blue Shimmer Vinyl", "your own names as you wrote them");
        assert_eq!(mat_material(&d, &mats, 1).as_deref(), Some("own-1"));
        d.cut_material = None;
        assert_eq!(material_text(&d, &mats, 0, &own), "red material");
        assert_eq!(material_text(&d, &mats, 7, &own), "material");
        assert_eq!(find(&mats, b).map(|f| f.0), Some(1));
    }

    #[test]
    fn a_roll_is_as_long_as_its_material() {
        let mut d = Design { mat: Mat::None, material: Material { w: 304.8, h: 1524.0 }, ..Design::default() };
        assert_eq!(roll_limits(), (330.2, 3000.0), "a Cameo 5's");
        assert_eq!(word(&d), "roll");
        assert_eq!(d.mat_size(), (304.8, 1524.0));
        // Packed from the top of the material, using as little of the roll as can be.
        let ids: Vec<u64> = (0..4).map(|i| square(&mut d, 100.0, 300.0 + 200.0 * f64::from(i), 100.0, BLUE)).collect();
        let mats = layout(&d);
        assert_eq!(mats.len(), 1);
        let on = on_mat(&d, &mats, 0).unwrap();
        let used = roll_used(&on);
        assert!((used - (2.0 * 100.0 + 2.0 * GAP_MM)).abs() < 1e-6, "two rows of two: {used}");
        tidy(&d, &mats);
        // The job feeds the material out to the bottom of the cut, and is cut with no mat.
        let job = crate::design::cut::job(&on, &gpgl::CutSettings::default()).unwrap().pop().unwrap().job;
        assert_eq!(job.settings.mat, Mat::None);
        let bottom = job.paths.iter().flatten().map(|p| p.1).fold(0.0, f64::max);
        assert!(job.settings.feed_out_mm.is_some_and(|f| (f - bottom).abs() < 1e-9 && f >= used - 0.5));
        // On a mat, it goes home as ever.
        d.mat = Mat::Mat12x24;
        d.material = Material { w: 304.8, h: 609.6 };
        let on = on_mat(&d, &layout(&d), 0).unwrap();
        assert_eq!(crate::design::cut::job(&on, &gpgl::CutSettings::default()).unwrap().pop().unwrap().job.settings.feed_out_mm, None);
        assert_eq!(word(&d), "mat");
        assert!(ids.iter().all(|id| on.get(*id).is_some()));
    }

    #[test]
    fn colours_have_everyday_names() {
        let names: Vec<&str> = COLOURS.iter().map(|c| colour_name(*c)).collect();
        assert_eq!(names, ["blue", "red", "green", "orange", "purple", "light blue", "pink", "grey"]);
        assert_eq!(colour_name([0, 0, 0]), "black");
        assert_eq!(colour_name([255, 255, 255]), "white");
        assert_eq!(colour_name([250, 230, 40]), "yellow");
        assert_eq!(colour_name([120, 70, 30]), "brown");
    }
}
