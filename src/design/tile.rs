//! Tiling: a design bigger than the material, cut a tile at a time. The tiles are the size
//! of the material, laid from the mat's corner across and down, each reaching over the next
//! by the overlap. Every cut is clipped to each tile it crosses, so a piece cut across a
//! seam comes out in parts that line up exactly; each tile is then its own job, cut with its
//! corner at the mat's corner.
//!
//! The parts are joined in one of two ways. With marks, everything in an overlap is cut on
//! both tiles, with numbered crosses cut there too: lay one tile's overlap on the other's
//! so the crosses meet. With tabs, the seam runs down the middle of each overlap: the later
//! tile's part of a piece is cut cleanly along it, and the earlier tile's part carries on
//! past it to the edge of its material, a glue tab for the later part to sit on.

use serde::{Deserialize, Serialize};

use super::cut::{self, Piece};
use super::geom::{self, Bounds, Point, Poly};
use super::{Design, Kind, Op, Shape};
use crate::cutter::gpgl::CutSettings;
use crate::cutter::{CutJob, Stage};

/// How far tiles reach over each other when nothing else is chosen, in millimetres.
pub const DEFAULT_OVERLAP_MM: f64 = 10.0;
/// How far marks keep from the design's cuts.
const MARK_CLEARANCE_MM: f64 = 1.5;

/// How the parts of a piece cut across tiles are joined.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Join {
    /// Numbered crosses cut in each overlap, the same on both tiles, to line them up by.
    #[default]
    Marks,
    /// The earlier tile's part keeps a glue tab; the later tile's is cut cleanly along the seam.
    Tabs,
}

impl Join {
    pub const ALL: [Join; 2] = [Join::Marks, Join::Tabs];

    pub fn label(self) -> &'static str {
        match self {
            Join::Marks => "Marks",
            Join::Tabs => "Tabs",
        }
    }
}

/// Cutting a design in tiles, kept with the design.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tiling {
    /// Cut the design in tiles the size of the material.
    pub on: bool,
    /// How far each tile reaches over the next, in millimetres.
    pub overlap: f64,
    pub join: Join,
}

impl Default for Tiling {
    fn default() -> Self {
        Self { on: false, overlap: DEFAULT_OVERLAP_MM, join: Join::Marks }
    }
}

impl Tiling {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// One tile: a piece of the design the size of the material, numbered from 1 across, then down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub number: usize,
    pub col: usize,
    pub row: usize,
    /// Where it is in the design.
    pub rect: Bounds,
}

/// Where two tiles overlap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seam {
    pub number: usize,
    /// The tiles either side, by number: left then right, or top then bottom.
    pub tiles: (usize, usize),
    /// The tiles are side by side, so the overlap runs down.
    pub side_by_side: bool,
    /// The overlap.
    pub strip: Bounds,
}

/// An alignment mark: a cross with its seam's number beside it, cut on both tiles.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub seam: usize,
    /// The middle of the cross.
    pub at: Point,
    pub polys: Vec<Poly>,
}

/// The tiles, their seams and marks, and what each tile cuts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub tiles: Vec<Tile>,
    pub seams: Vec<Seam>,
    pub marks: Vec<Mark>,
    /// What each tile cuts, in order, where it is in the design.
    cuts: Vec<Vec<Piece>>,
}

impl Layout {
    /// What tile `number` cuts, in order, where it is in the design.
    pub fn cuts(&self, number: usize) -> &[Piece] {
        number.checked_sub(1).and_then(|i| self.cuts.get(i)).map_or(&[], Vec::as_slice)
    }

    pub fn tile(&self, number: usize) -> Option<&Tile> {
        self.tiles.iter().find(|t| t.number == number)
    }

    /// The tiles with something to cut, by number.
    pub fn filled(&self) -> Vec<usize> {
        self.tiles.iter().filter(|t| !self.cuts(t.number).is_empty()).map(|t| t.number).collect()
    }
}

/// The overlap as it can be used: no more than half a tile.
fn overlap(design: &Design) -> f64 {
    let most = (design.material.w.min(design.material.h) / 2.0 - 1.0).max(0.0);
    design.tiling.overlap.clamp(0.0, most)
}

/// The box round everything shown, and the weeding round it.
fn extent(design: &Design) -> Option<Bounds> {
    let shapes = geom::union_all(design.shapes.iter().filter(|s| !s.hidden).filter_map(Shape::bounds));
    geom::union_all(shapes.into_iter().chain(super::weed::area(design)))
}

/// The tiles covering everything shown, from the mat's corner. None when tiling is off.
pub fn tiles(design: &Design) -> Vec<Tile> {
    if !design.tiling.on {
        return Vec::new();
    }
    let (tw, th) = (design.material.w, design.material.h);
    let ov = overlap(design);
    let ext = extent(design).unwrap_or_default();
    let count = |far: f64, size: f64| 1 + ((far - size - 1e-6).max(0.0) / (size - ov).max(1.0)).ceil() as usize;
    let (cols, rows) = (count(ext.x1, tw), count(ext.y1, th));
    let mut out = Vec::with_capacity(cols * rows);
    for row in 0..rows {
        for col in 0..cols {
            let (x, y) = (col as f64 * (tw - ov), row as f64 * (th - ov));
            out.push(Tile { number: out.len() + 1, col, row, rect: Bounds::new(x, y, x + tw, y + th) });
        }
    }
    out
}

/// Where a segment from `a` to `b` is inside `r`: the part from `t0` to `t1` of the way along.
fn clip_segment(a: Point, b: Point, r: &Bounds) -> Option<(f64, f64)> {
    const EPS: f64 = 1e-9;
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (p, q) in [(-dx, a.0 - r.x0 + EPS), (dx, r.x1 - a.0 + EPS), (-dy, a.1 - r.y0 + EPS), (dy, r.y1 - a.1 + EPS)] {
        if p.abs() < 1e-15 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                if t > t1 {
                    return None;
                }
                t0 = t0.max(t);
            } else {
                if t < t0 {
                    return None;
                }
                t1 = t1.min(t);
            }
        }
    }
    Some((t0, t1))
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// The parts of a line or loop inside `r`. A loop wholly inside stays a loop; one cut by the
/// edge becomes the lines that are inside, which stop exactly at the edge.
pub fn clip(poly: &Poly, r: &Bounds) -> Vec<Poly> {
    let inside = r.expand(1e-9);
    if poly.pts.iter().all(|&p| inside.contains(p)) {
        return vec![poly.clone()];
    }
    // Where a line meets the edge, it ends on it exactly.
    let snap = |(x, y): Point| (x.clamp(r.x0, r.x1), y.clamp(r.y0, r.y1));
    let pts = poly.cut_points();
    let mut runs: Vec<Vec<Point>> = Vec::new();
    let mut current: Vec<Point> = Vec::new();
    let mut starts_at_start = false;
    for (i, w) in pts.windows(2).enumerate() {
        let [a, b] = w else { continue };
        match clip_segment(*a, *b, r) {
            Some((t0, t1)) => {
                if current.is_empty() || t0 > 1e-12 {
                    if !current.is_empty() {
                        runs.push(std::mem::take(&mut current));
                    }
                    current.push(snap(lerp(*a, *b, t0)));
                    starts_at_start |= i == 0 && t0 <= 1e-12;
                }
                current.push(snap(lerp(*a, *b, t1)));
                if t1 < 1.0 - 1e-12 {
                    runs.push(std::mem::take(&mut current));
                }
            }
            None => {
                if !current.is_empty() {
                    runs.push(std::mem::take(&mut current));
                }
            }
        }
    }
    let ends_at_end = !current.is_empty();
    if ends_at_end {
        runs.push(current);
    }
    // A loop that starts inside: its last part carries straight on into its first.
    if poly.closed && starts_at_start && ends_at_end && runs.len() > 1 {
        let first = runs.remove(0);
        if let Some(last) = runs.last_mut() {
            last.extend(first.into_iter().skip(1));
        }
    }
    runs.into_iter().map(Poly::open).filter(|p| p.pts.len() >= 2 && p.length() > 1e-6).collect()
}

/// The parts of a line or loop outside `r`: what's left of it with the box cut out.
fn outside(poly: &Poly, r: &Bounds) -> Vec<Poly> {
    let pts = poly.cut_points();
    let hit = |a: Point, b: Point| clip_segment(a, b, r).filter(|(t0, t1)| t1 - t0 > 1e-12);
    if !pts.windows(2).any(|w| if let [a, b] = w { hit(*a, *b).is_some() } else { false }) {
        return vec![poly.clone()];
    }
    let mut runs: Vec<Vec<Point>> = Vec::new();
    let mut current: Vec<Point> = Vec::new();
    for w in pts.windows(2) {
        let [a, b] = w else { continue };
        match hit(*a, *b) {
            None => {
                if current.is_empty() {
                    current.push(*a);
                }
                current.push(*b);
            }
            Some((t0, t1)) => {
                if t0 > 1e-12 {
                    if current.is_empty() {
                        current.push(*a);
                    }
                    current.push(lerp(*a, *b, t0));
                }
                if !current.is_empty() {
                    runs.push(std::mem::take(&mut current));
                }
                if t1 < 1.0 - 1e-12 {
                    current = vec![lerp(*a, *b, t1), *b];
                }
            }
        }
    }
    if !current.is_empty() {
        runs.push(current);
    }
    // A loop that starts outside: its last part carries straight on into its first.
    let wraps = runs.first().and_then(|r| r.first()) == pts.first() && runs.last().and_then(|r| r.last()) == pts.last();
    if poly.closed && wraps && runs.len() > 1 {
        let first = runs.remove(0);
        if let Some(last) = runs.last_mut() {
            last.extend(first.into_iter().skip(1));
        }
    }
    runs.into_iter().map(Poly::open).filter(|p| p.pts.len() >= 2 && p.length() > 1e-6).collect()
}

/// Where a line crosses into the filled loops: the stretches of the line `y = at` (or, not
/// `across`, `x = at`) that are inside them, filled by the even-odd rule or by winding.
pub fn spans(polys: &[Poly], winding: bool, across: bool, at: f64) -> Vec<(f64, f64)> {
    let mut crossings: Vec<(f64, i32)> = Vec::new();
    for p in polys.iter().filter(|p| p.closed) {
        for (a, b) in p.edges() {
            let ((ax, ay), (bx, by)) = if across { (a, b) } else { ((a.1, a.0), (b.1, b.0)) };
            if (ay > at) != (by > at) {
                crossings.push((ax + (at - ay) / (by - ay) * (bx - ax), if by > ay { 1 } else { -1 }));
            }
        }
    }
    crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = Vec::new();
    let (mut count, mut from) = (0, 0.0);
    for (x, dir) in crossings {
        let was = if winding { count != 0 } else { count % 2 != 0 };
        count += if winding { dir } else { 1 };
        let now = if winding { count != 0 } else { count % 2 != 0 };
        if !was && now {
            from = x;
        } else if was && !now && x > from {
            out.push((from, x));
        }
    }
    out
}

/// The shapes being cut, each as its loops and how they fill: what seams cut through.
fn solids(design: &Design, plan: &[Piece]) -> Vec<(u64, Vec<Poly>, bool)> {
    let mut out: Vec<(u64, Vec<Poly>, bool)> = Vec::new();
    for p in plan.iter().filter(|p| p.shape != 0 && p.op.cuts()) {
        match out.iter_mut().find(|(id, _, _)| *id == p.shape) {
            Some((_, polys, _)) => polys.push(p.poly.clone()),
            None => {
                let winding = design.get(p.shape).is_some_and(|s| matches!(s.kind, Kind::Text(_)));
                out.push((p.shape, vec![p.poly.clone()], winding));
            }
        }
    }
    out
}

/// What one tile cuts, where it is in the design: with marks, everything inside the tile;
/// with tabs, what's in the tile's own part (out to the middle of its overlaps), with the
/// pieces there carried on to its far edges as tabs, and cut along its near seams.
fn tile_cuts(design: &Design, plan: &[Piece], solids: &[(u64, Vec<Poly>, bool)], tile: &Tile, last: (usize, usize)) -> Vec<Piece> {
    let r = tile.rect;
    if design.tiling.join == Join::Marks {
        return plan.iter().flat_map(|p| clip(&p.poly, &r).into_iter().map(|poly| Piece { poly, shape: p.shape, op: p.op })).collect();
    }
    let half = overlap(design) / 2.0;
    let own = Bounds::new(
        if tile.col > 0 { r.x0 + half } else { r.x0 },
        if tile.row > 0 { r.y0 + half } else { r.y0 },
        if tile.col < last.0 { r.x1 - half } else { r.x1 },
        if tile.row < last.1 { r.y1 - half } else { r.y1 },
    );
    let reach = Bounds::new(own.x0, own.y0, r.x1, r.y1);
    // A shape is this tile's to cut if any of it is in the tile's own part.
    let mine = |shape: u64, poly: &Poly| {
        if shape == 0 { !clip(poly, &own).is_empty() } else { plan.iter().filter(|p| p.shape == shape).any(|p| !clip(&p.poly, &own).is_empty()) }
    };
    let mut out = Vec::new();
    // The seams on the near sides, cut through the shapes that cross them.
    for (across, at, from, to) in [(false, own.x0, reach.y0, reach.y1), (true, own.y0, reach.x0, reach.x1)] {
        if (across && tile.row == 0) || (!across && tile.col == 0) {
            continue;
        }
        for (shape, polys, winding) in solids {
            for (a, b) in spans(polys, *winding, across, at) {
                let (a, b) = (a.max(from), b.min(to));
                if b - a > 1e-6 {
                    let pts = if across { vec![(a, at), (b, at)] } else { vec![(at, a), (at, b)] };
                    out.push(Piece { poly: Poly::open(pts), shape: *shape, op: Op::Cut });
                }
            }
        }
    }
    for p in plan.iter().filter(|p| mine(p.shape, &p.poly)) {
        out.extend(clip(&p.poly, &reach).into_iter().map(|poly| Piece { poly, shape: p.shape, op: p.op }));
    }
    out
}

/// The lines of one digit, in a box 1 wide and 2 high. Loops are left a little open, so
/// nothing falls out of the material.
fn digit(d: u32) -> Vec<Vec<Point>> {
    let g = 0.3; // the gap left in a loop
    match d {
        0 => vec![vec![(0.0, g), (0.0, 2.0), (1.0, 2.0), (1.0, 0.0), (g, 0.0)]],
        1 => vec![vec![(1.0, 0.0), (1.0, 2.0)]],
        2 => vec![vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 2.0), (1.0, 2.0)]],
        3 => vec![vec![(0.0, 0.0), (1.0, 0.0), (1.0, 2.0), (0.0, 2.0)], vec![(0.0, 1.0), (1.0 - g, 1.0)]],
        4 => vec![vec![(0.0, 0.0), (0.0, 1.0), (1.0, 1.0)], vec![(1.0, 0.0), (1.0, 2.0)]],
        5 => vec![vec![(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 2.0), (0.0, 2.0)]],
        6 => vec![vec![(1.0, 0.0), (0.0, 0.0), (0.0, 2.0), (1.0, 2.0), (1.0, 1.0), (g, 1.0)]],
        7 => vec![vec![(0.0, 0.0), (1.0, 0.0), (1.0, 2.0)]],
        8 => vec![vec![(g, 0.0), (1.0, 0.0), (1.0, 2.0), (0.0, 2.0), (0.0, g)], vec![(g, 1.0), (1.0, 1.0)]],
        _ => vec![vec![(0.0, 2.0), (1.0, 2.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0 - g, 1.0)]],
    }
}

/// A number as lines to cut, `h` high, its top-left corner at `at`.
fn number_lines(n: usize, at: Point, h: f64) -> Vec<Poly> {
    let unit = h / 2.0;
    let mut out = Vec::new();
    for (i, c) in n.to_string().chars().enumerate() {
        let x = at.0 + i as f64 * unit * 1.6;
        for stroke in digit(c.to_digit(10).unwrap_or(0)) {
            out.push(Poly::open(stroke.into_iter().map(|(px, py)| (x + px * unit, at.1 + py * unit)).collect()));
        }
    }
    out
}

/// A mark's lines: a cross at `at` with arms `arm` long, and the number beside it (below it
/// in an overlap that runs down, to its right in one that runs across). Also the box round it.
fn mark_lines(seam: usize, at: Point, arm: f64, side_by_side: bool) -> (Vec<Poly>, Bounds) {
    let (x, y) = at;
    let mut polys = vec![Poly::open(vec![(x - arm, y), (x + arm, y)]), Poly::open(vec![(x, y - arm), (x, y + arm)])];
    let h = arm * 4.0 / 3.0;
    let digits = seam.to_string().len() as f64;
    let w = h / 2.0 * (1.6 * digits - 0.6);
    let corner = if side_by_side { (x - w / 2.0, y + arm + arm / 2.0) } else { (x + arm + arm / 2.0, y - h / 2.0) };
    polys.extend(number_lines(seam, corner, h));
    let b = Bounds::of_polys(&polys).unwrap_or_default();
    (polys, b)
}

/// Whether a mark in `b` keeps clear of everything cut.
fn clear(b: &Bounds, plan: &[Piece], solids: &[(u64, Vec<Poly>, bool)]) -> bool {
    let area = b.expand(MARK_CLEARANCE_MM);
    let touches = plan.iter().any(|p| {
        Bounds::of_points(&p.poly.pts).is_some_and(|pb| pb.intersects(&area))
            && p.poly.cut_points().windows(2).any(|w| if let [a, c] = w { clip_segment(*a, *c, &area).is_some() } else { false })
    });
    !touches && !solids.iter().any(|(_, polys, _)| geom::inside(polys, area.center()))
}

/// The seams between tiles that both have something to cut, numbered in order, and their marks.
fn seams_and_marks(design: &Design, tiles: &[Tile], filled: &[usize], plan: &[Piece], solids: &[(u64, Vec<Poly>, bool)]) -> (Vec<Seam>, Vec<Mark>) {
    let mut seams = Vec::new();
    for t in tiles.iter().filter(|t| filled.contains(&t.number)) {
        for o in tiles.iter().filter(|o| filled.contains(&o.number)) {
            let side_by_side = o.row == t.row && o.col == t.col + 1;
            if side_by_side || (o.col == t.col && o.row == t.row + 1) {
                let strip = Bounds::new(t.rect.x0.max(o.rect.x0), t.rect.y0.max(o.rect.y0), t.rect.x1.min(o.rect.x1), t.rect.y1.min(o.rect.y1));
                seams.push(Seam { number: seams.len() + 1, tiles: (t.number, o.number), side_by_side, strip });
            }
        }
    }
    let mut marks = Vec::new();
    if design.tiling.join != Join::Marks {
        return (seams, marks);
    }
    let ov = overlap(design);
    for s in &seams {
        // Arms of 3 mm where the overlap has room, smaller where it hasn't.
        let digits = s.number.to_string().len() as f64;
        let room = ov - 2.0 * MARK_CLEARANCE_MM;
        let arm = (room / 2.0).min(if s.side_by_side { room / (2.0 / 3.0 * (1.6 * digits - 0.6)) } else { 3.0 }).min(3.0);
        if arm < 1.0 {
            continue;
        }
        let (along_from, along_to) = if s.side_by_side { (s.strip.y0, s.strip.y1) } else { (s.strip.x0, s.strip.x1) };
        let len = along_to - along_from;
        let across_mid = if s.side_by_side { s.strip.center().0 } else { s.strip.center().1 };
        for target in [0.25, 0.75] {
            let tries = (0..=(len / 10.0 / 2.0) as usize).flat_map(|k| [k as f64 * 2.0, -(k as f64) * 2.0]);
            for d in tries {
                let along = along_from + len * target + d;
                let at = if s.side_by_side { (across_mid, along) } else { (along, across_mid) };
                let (polys, b) = mark_lines(s.number, at, arm, s.side_by_side);
                if s.strip.contains_bounds(&b.expand(0.5)) && clear(&b, plan, solids) {
                    marks.push(Mark { seam: s.number, at, polys });
                    break;
                }
            }
        }
    }
    (seams, marks)
}

/// The tiles, the seams between them and their marks, and what each tile cuts.
pub fn layout(design: &Design) -> Layout {
    let plan = cut::plan(design);
    let tiles = tiles(design);
    let Some(last) = tiles.last().map(|t| (t.col, t.row)) else { return Layout::default() };
    let solids = solids(design, &plan);
    let mut cuts: Vec<Vec<Piece>> = tiles.iter().map(|t| tile_cuts(design, &plan, &solids, t, last)).collect();
    let filled: Vec<usize> = tiles.iter().zip(&cuts).filter(|(_, c)| !c.is_empty()).map(|(t, _)| t.number).collect();
    // Marks keep clear of the design, and the weeding gives way to them.
    let shapes: Vec<Piece> = plan.iter().filter(|p| p.shape != 0).cloned().collect();
    let (seams, marks) = seams_and_marks(design, &tiles, &filled, &shapes, &solids);
    let boxes: Vec<Bounds> = marks.iter().filter_map(|m| Bounds::of_polys(&m.polys)).map(|b| b.expand(MARK_CLEARANCE_MM)).collect();
    if !boxes.is_empty() {
        for c in &mut cuts {
            *c = std::mem::take(c)
                .into_iter()
                .flat_map(|p| {
                    if p.shape != 0 {
                        return vec![p];
                    }
                    let left = boxes.iter().fold(vec![p.poly], |polys, b| polys.iter().flat_map(|q| outside(q, b)).collect());
                    left.into_iter().map(|poly| Piece { poly, shape: 0, op: Op::Cut }).collect()
                })
                .collect();
        }
    }
    for m in &marks {
        let Some(s) = seams.iter().find(|s| s.number == m.seam) else { continue };
        for n in [s.tiles.0, s.tiles.1] {
            if let Some(c) = n.checked_sub(1).and_then(|i| cuts.get_mut(i)) {
                c.extend(m.polys.iter().map(|poly| Piece { poly: poly.clone(), shape: 0, op: Op::Cut }));
            }
        }
    }
    Layout { tiles, seams, marks, cuts }
}

/// What stands in the way of cutting the design in tiles: nothing to cut, or a shape above or
/// left of the first tile.
pub fn check(design: &Design) -> Result<(), String> {
    if !design.tiling.on {
        return cut::check(design);
    }
    let pieces = cut::pieces(design);
    if pieces.is_empty() {
        return Err("There's nothing to cut: add a shape, or show the hidden ones.".into());
    }
    for p in &pieces {
        if p.poly.pts.iter().any(|&(x, y)| x < -1e-6 || y < -1e-6) {
            let name = design.get(p.shape).map_or("A shape", |s| s.name.as_str());
            return Err(format!("{name} is partly above or left of the first tile, where it can't be cut. Move it right or down."));
        }
    }
    Ok(())
}

/// The job for tile `number`, a stage for each step: its cuts moved so the tile's corner is at
/// the mat's corner, where its material goes.
pub fn job(design: &Design, settings: &CutSettings, number: usize) -> Result<Vec<Stage>, String> {
    check(design)?;
    let layout = layout(design);
    let tile = layout.tile(number).ok_or_else(|| format!("There's no tile {number}."))?;
    let (dx, dy) = (tile.rect.x0, tile.rect.y0);
    let pieces: Vec<Piece> = layout
        .cuts(number)
        .iter()
        .map(|p| Piece {
            poly: Poly { pts: p.poly.pts.iter().map(|&(x, y)| (x - dx, y - dy)).collect(), closed: p.poly.closed },
            shape: p.shape,
            op: p.op,
        })
        .collect();
    if pieces.is_empty() {
        return Err(format!("Tile {number} has nothing to cut."));
    }
    let mut blade = settings.clone();
    blade.mat = design.mat;
    Ok(cut::Step::ALL
        .into_iter()
        .filter_map(|step| {
            let mine: Vec<Piece> = pieces.iter().filter(|p| cut::Step::of(p.op) == Some(step)).cloned().collect();
            let settings = step.settings(&blade);
            let paths = cut::paths(&mine, settings.overcut_mm, settings.passes);
            (!mine.is_empty()).then(|| Stage { job: CutJob { paths, marks: None, settings }, doing: step.doing().to_owned(), tool: step.tool() })
        })
        .collect())
}

/// The job for the command line's `cut`: tile `asked`, or else the first with something to
/// cut, and what to tell the user about it.
pub fn cli_job(design: &Design, settings: &CutSettings, asked: Option<usize>) -> Result<(Vec<Stage>, String), String> {
    check(design)?;
    let layout = layout(design);
    let filled = layout.filled();
    let number = match asked {
        Some(n) => n,
        None => filled.first().copied().ok_or_else(|| "There's nothing to cut on any tile.".to_owned())?,
    };
    let job = job(design, settings, number)?;
    let n = layout.cuts(number).len();
    let list: Vec<String> = filled.iter().map(usize::to_string).collect();
    let said = format!(
        "Cutting tile {number} of {}: {} on the {}, from its top-left corner. Load the material for this tile there.\nTiles with something to cut: {}. Cut each with --tile.",
        layout.tiles.len(),
        if n == 1 { "1 outline".to_owned() } else { format!("{n} outlines") },
        design.mat.label(),
        list.join(", ")
    );
    Ok((job, said))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{Material, Shape};

    fn tiled(join: Join, overlap: f64) -> Design {
        Design { material: Material { w: 100.0, h: 80.0 }, tiling: Tiling { on: true, overlap, join }, ..Design::default() }
    }

    fn near(a: Point, b: Point) -> bool {
        geom::dist(a, b) < 1e-6
    }

    #[test]
    fn lines_and_loops_are_clipped_exactly_to_a_tile() {
        let r = Bounds::new(0.0, 0.0, 10.0, 10.0);
        // A line through the box comes out as the part inside, ending on its edges.
        let parts = clip(&Poly::open(vec![(-5.0, 5.0), (15.0, 5.0)]), &r);
        assert_eq!(parts.len(), 1);
        assert!(near(parts[0].pts[0], (0.0, 5.0)) && near(parts[0].pts[1], (10.0, 5.0)), "{parts:?}");
        // A loop inside stays a loop; one outside is gone.
        let inside = Poly::closed(vec![(1.0, 1.0), (9.0, 1.0), (9.0, 9.0)]);
        assert_eq!(clip(&inside, &r), vec![inside.clone()]);
        assert!(clip(&Poly::closed(vec![(20.0, 20.0), (30.0, 20.0), (30.0, 30.0)]), &r).is_empty());
        // A square loop half over the edge, starting inside: one line, joined across its start.
        let square = Poly::closed(vec![(5.0, 2.0), (15.0, 2.0), (15.0, 8.0), (5.0, 8.0)]);
        let parts = clip(&square, &r);
        assert_eq!(parts.len(), 1, "{parts:?}");
        let p = &parts[0];
        assert!(near(p.pts[0], (10.0, 8.0)) && near(*p.pts.last().unwrap(), (10.0, 2.0)), "{p:?}");
        assert!((p.length() - 16.0).abs() < 1e-9);
        // A zigzag in and out comes out in pieces.
        let zig = Poly::open(vec![(-1.0, 1.0), (1.0, 3.0), (-1.0, 5.0), (1.0, 7.0)]);
        assert_eq!(clip(&zig, &r).len(), 2);
    }

    #[test]
    fn tiles_cover_the_design_and_its_cuts_exactly() {
        let mut d = tiled(Join::Marks, 10.0);
        let id = d.add(Shape::new(Kind::Ellipse { w: 170.0, h: 120.0 }, (90.0, 70.0)));
        let l = layout(&d);
        // 100 wide, stepping 90: two across for 175; 80 high, stepping 70: two down for 130.
        assert_eq!(l.tiles.len(), 4);
        assert_eq!(l.tiles[3].rect, Bounds::new(90.0, 70.0, 190.0, 150.0));
        let ext = d.get(id).unwrap().bounds().unwrap();
        assert!(l.tiles.iter().fold(Bounds::default(), |a, t| a.union(&t.rect)).contains_bounds(&ext));
        // Every point of the outline is cut on some tile, and every cut is on the outline,
        // inside its tile.
        let outline = d.get(id).unwrap().polys();
        for t in &l.tiles {
            for p in l.cuts(t.number).iter().filter(|p| p.shape == id) {
                for &q in &p.poly.pts {
                    assert!(t.rect.expand(1e-6).contains(q));
                    assert!(geom::distance_to(&outline, q) < 1e-6, "{q:?} is on the outline");
                }
            }
        }
        for &q in &outline[0].pts {
            assert!(
                l.tiles.iter().any(|t| l.cuts(t.number).iter().any(|p| p.shape == id && geom::distance_to(std::slice::from_ref(&p.poly), q) < 1e-6)),
                "{q:?} is cut somewhere"
            );
        }
        // Clipped, the tiles' cuts add up to the whole outline, and the overlaps' twice over.
        let length: f64 = l.tiles.iter().flat_map(|t| l.cuts(t.number)).filter(|p| p.shape == id).map(|p| p.poly.length()).sum();
        assert!(length > outline[0].length() && length < outline[0].length() * 1.3, "{length}");
    }

    #[test]
    fn marks_are_numbered_alike_on_both_tiles_and_clear_of_the_design() {
        let mut d = tiled(Join::Marks, 12.0);
        d.add(Shape::new(Kind::Rect { w: 150.0, h: 30.0, corner: 0.0 }, (80.0, 40.0)));
        let l = layout(&d);
        assert_eq!(l.tiles.len(), 2);
        assert_eq!(l.seams.len(), 1);
        let s = l.seams[0];
        assert!(s.side_by_side && s.tiles == (1, 2) && s.strip == Bounds::new(88.0, 0.0, 100.0, 80.0));
        assert_eq!(l.marks.len(), 2, "one near each end of the seam");
        let outline = d.shapes[0].polys();
        for m in &l.marks {
            let b = Bounds::of_polys(&m.polys).unwrap();
            assert!(s.strip.contains_bounds(&b));
            assert!(geom::distance_to(&outline, b.center()) > MARK_CLEARANCE_MM && !geom::inside(&outline, b.center()));
            for n in [1, 2] {
                for poly in &m.polys {
                    assert!(l.cuts(n).iter().any(|p| p.poly == *poly), "mark cut on tile {n}");
                }
            }
            assert!(m.polys.iter().all(|p| !p.closed), "nothing falls out");
        }
        // Too narrow an overlap for marks: none.
        d.tiling.overlap = 3.0;
        assert!(layout(&d).marks.is_empty());
    }

    #[test]
    fn tabs_cut_cleanly_along_the_seam_and_keep_a_tab() {
        let mut d = tiled(Join::Tabs, 10.0);
        let id = d.add(Shape::new(Kind::Rect { w: 150.0, h: 30.0, corner: 0.0 }, (80.0, 40.0)));
        let l = layout(&d);
        assert!(l.marks.is_empty());
        // The seam is the middle of the overlap, at 95.
        let right: Vec<&Piece> = l.cuts(2).iter().filter(|p| p.shape == id).collect();
        assert!(right.iter().any(|p| p.poly.pts.iter().all(|q| (q.0 - 95.0).abs() < 1e-9)), "cut along the seam: {right:?}");
        assert!(right.iter().flat_map(|p| &p.poly.pts).all(|q| q.0 >= 95.0 - 1e-9));
        // The left tile's part runs on to its edge at 100: a 5 mm tab under the right part.
        let left_reach = l.cuts(1).iter().flat_map(|p| &p.poly.pts).map(|q| q.0).fold(0.0, f64::max);
        assert!((left_reach - 100.0).abs() < 1e-9);
        assert!(!l.cuts(1).iter().any(|p| p.poly.pts.iter().all(|q| (q.0 - 95.0).abs() < 1e-9)), "no seam cut on the earlier tile");
        // A small shape wholly past the seam is cut on the later tile only.
        let small = d.add(Shape::new(Kind::Ellipse { w: 2.0, h: 2.0 }, (97.0, 10.0)));
        let l = layout(&d);
        assert!(l.cuts(2).iter().any(|p| p.shape == small) && !l.cuts(1).iter().any(|p| p.shape == small));
    }

    #[test]
    fn each_tile_is_a_job_from_the_mats_corner() {
        let mut d = tiled(Join::Marks, 10.0);
        d.add(Shape::new(Kind::Rect { w: 150.0, h: 30.0, corner: 0.0 }, (80.0, 40.0)));
        // Far off in a tile of its own, with empty tiles between.
        d.add(Shape::new(Kind::Rect { w: 10.0, h: 10.0, corner: 0.0 }, (350.0, 40.0)));
        let l = layout(&d);
        assert_eq!(l.tiles.len(), 4);
        assert_eq!(l.filled(), vec![1, 2, 4]);
        let settings = CutSettings { passes: 1, overcut_mm: 0.0, ..CutSettings::default() };
        let stages = job(&d, &settings, 4).unwrap();
        let [stage] = stages.as_slice() else { panic!("one stage: {stages:?}") };
        let b = Bounds::of_points(stage.job.paths.iter().flatten()).unwrap();
        // Tile 4 starts at 270: the square's at 75–85 on it.
        assert!((b.x0 - 75.0).abs() < 1e-6 && (b.x1 - 85.0).abs() < 1e-6, "{b:?}");
        assert!(super::job(&d, &settings, 3).unwrap_err().contains("nothing to cut"));
        assert!(super::job(&d, &settings, 9).is_err());
        // Shapes up and left of the first tile can't be cut.
        d.add(Shape::new(Kind::Rect { w: 10.0, h: 10.0, corner: 0.0 }, (0.0, 40.0)));
        assert!(check(&d).unwrap_err().contains("left of the first tile"));
    }

    #[test]
    fn seams_cut_through_shapes_by_their_own_fill() {
        let mut ring = geom::rect(20.0, 20.0, 0.0);
        ring.extend(geom::rect(10.0, 10.0, 0.0));
        let polys = geom::flatten(&ring, 0.01);
        assert_eq!(spans(&polys, false, true, 0.0), vec![(-10.0, -5.0), (5.0, 10.0)]);
        assert_eq!(spans(&polys, false, false, 7.0), vec![(-10.0, 10.0)]);
        // The two loops go the same way round, so by winding the hole is filled.
        assert_eq!(spans(&polys, true, true, 0.0), vec![(-10.0, 10.0)]);
    }

    #[test]
    fn tiling_saves_with_the_design() {
        let d = Design::default();
        assert!(!serde_json::to_string(&d).unwrap().contains("tiling"));
        let d = Design { tiling: Tiling { on: true, overlap: 6.0, join: Join::Tabs }, ..Design::default() };
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains(r#""tiling":{"on":true,"overlap":6.0,"join":"tabs"}"#), "{json}");
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back.tiling, d.tiling);
    }
}
