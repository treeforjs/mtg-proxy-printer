//! What a design's job does: each shape's outline as points, pen lines drawn (and the lines
//! filling shapes, see [`super::hatch`]) and folds scored before anything is cut, cuts inside a
//! shape before the shape itself (so a piece is never cut free before its holes are), then the
//! nearest next, with a little overcut to close every loop. Perforations are cut in their
//! dashes.

use super::geom::{self, Bounds, Point, Poly};
use super::{Design, Kind, Op};
use crate::cutpaths::{self, Path};
use crate::cutter::gpgl::{CutSettings, Mat};
use crate::cutter::tools::ToolKind;
use crate::cutter::{CutJob, Stage};

/// One outline to go along, the shape it belongs to, and what's done along it.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub poly: Poly,
    pub shape: u64,
    pub op: Op,
}

/// The steps of a design's job, in the order they're done: pen lines are drawn and folds
/// scored before anything is cut, because pieces cut free can shift on the mat; and drawn
/// before the folds, so the pen doesn't skip over a crease.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Draw,
    Score,
    Cut,
}

impl Step {
    pub const ALL: [Step; 3] = [Step::Draw, Step::Score, Step::Cut];

    /// The step a shape's outline is done in, if any.
    pub fn of(op: Op) -> Option<Step> {
        match op {
            Op::Draw => Some(Step::Draw),
            Op::Score => Some(Step::Score),
            Op::Cut | Op::Perforate { .. } => Some(Step::Cut),
        }
    }

    pub fn doing(self) -> &'static str {
        match self {
            Step::Draw => "Drawing",
            Step::Score => "Scoring the folds",
            Step::Cut => "Cutting",
        }
    }

    /// What the step is done with, given what's in each holder: lines are drawn with the pen
    /// or the Heat Pen in the other holder; folds are scored with a stylus there, or else with
    /// the blade; and the rest is cut with whatever is in the blade's holder.
    pub fn tool(self, s: &CutSettings) -> ToolKind {
        match self {
            Step::Draw => s.tools.other_holder,
            Step::Score if s.tools.other_holder == ToolKind::Stylus => ToolKind::Stylus,
            Step::Score | Step::Cut => s.tools.cutter,
        }
    }

    /// The settings the step is done with: the blade's own to cut, or the other cutting tool's
    /// force and speed; to score, the stylus's own, or one light pass of the blade, not deep
    /// enough to cut through; to draw, the pen's own. Whatever draws or scores with a point is
    /// in the holder the blade isn't in.
    pub fn settings(self, blade: &CutSettings) -> CutSettings {
        let tools = &blade.tools;
        let kind = self.tool(blade);
        let (force, speed) = tools.force_speed(kind).unwrap_or((blade.force, blade.speed));
        let offset = kind.offset(blade.blade_offset_mm);
        match self {
            Step::Cut => crate::cutter::tools::cutting_settings(blade, kind),
            Step::Draw | Step::Score if ToolKind::OTHER.contains(&kind) => CutSettings {
                force,
                speed,
                tool_holder: crate::cutter::tools::other_holder(blade.tool_holder),
                autoblade: false,
                blade_offset_mm: offset,
                passes: 1,
                overcut_mm: 0.0,
                ..blade.clone()
            },
            Step::Draw | Step::Score => {
                CutSettings { force: tools.score_force, depth: tools.score_depth, passes: 1, overcut_mm: 0.0, ..blade.clone() }
            }
        }
    }
}

fn pieces_where(design: &Design, keep: impl Fn(Op) -> bool) -> Vec<Piece> {
    design
        .shapes
        .iter()
        // Pictures print; they're never cut.
        .filter(|s| !s.hidden && keep(s.op) && !matches!(s.kind, Kind::Image(_)) && s.goes_round())
        .flat_map(|s| s.polys().into_iter().filter(|p| p.pts.len() >= 2).map(move |poly| Piece { poly, shape: s.id, op: s.op }))
        .collect()
}

/// The outlines of the shapes shown that are cut, in drawing order. Pictures print rather
/// than cut.
pub fn pieces(design: &Design) -> Vec<Piece> {
    pieces_where(design, Op::cuts)
}

/// The outlines of the shapes shown that the job goes along, whatever it does there.
fn outlines(design: &Design) -> Vec<Piece> {
    pieces_where(design, |op| Step::of(op).is_some())
}

/// Everything the job goes along, whatever it does there: the outlines of the shapes shown,
/// and the lines filling those drawn filled.
pub fn all_pieces(design: &Design) -> Vec<Piece> {
    let mut all = outlines(design);
    all.extend(super::hatch::pieces(design));
    all
}

/// What the job does, step by step: "Scores 1 fold, then cuts 3 outlines".
pub fn describe(design: &Design) -> String {
    let count = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
    let parts: Vec<String> = steps(design)
        .iter()
        .map(|(step, pieces)| match step {
            Step::Draw => {
                let mut filled: Vec<u64> = pieces.iter().filter(|p| super::hatch::is_fill(design, p)).map(|p| p.shape).collect();
                let lines = pieces.len() - filled.len();
                filled.sort_unstable();
                filled.dedup();
                match (lines, filled.len()) {
                    (n, 0) => format!("draws {}", count(n, "line", "lines")),
                    (0, f) => format!("fills {} with pen lines", count(f, "shape", "shapes")),
                    (n, f) => format!("draws {} and fills {}", count(n, "line", "lines"), count(f, "shape", "shapes")),
                }
            }
            Step::Score => format!("scores {}", count(pieces.len(), "fold", "folds")),
            Step::Cut => format!("cuts {}", count(pieces.len(), "outline", "outlines")),
        })
        .collect();
    let text = parts.join(", then ");
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// Each step with something to do, in the order they're done, with its pieces in order: the
/// lines filling shapes, then what's drawn round them; the cuts, then the weeding.
pub fn steps(design: &Design) -> Vec<(Step, Vec<Piece>)> {
    let all = outlines(design);
    Step::ALL
        .into_iter()
        .filter_map(|step| {
            let these: Vec<Piece> = all.iter().filter(|p| Step::of(p.op) == Some(step)).cloned().collect();
            let mut pieces = if step == Step::Draw {
                let mut fills = order(super::hatch::pieces(design));
                let at = fills.last().and_then(end).unwrap_or((0.0, 0.0));
                fills.extend(order_from(these, at));
                fills
            } else {
                order(these)
            };
            if step == Step::Cut {
                let weeding = super::weed::cuts(design, &pieces);
                pieces.extend(weeding);
            }
            (!pieces.is_empty()).then_some((step, pieces))
        })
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
    order_from(pieces, (0.0, 0.0))
}

/// Below this many pieces each is looked for among all the others; from it on, among those
/// near it (see [`Grid`]), which comes to the same order far sooner for a busy design.
const BY_GRID_FROM: usize = 64;

/// The cutting order, from the tool at `at`.
fn order_from(pieces: Vec<Piece>, at: Point) -> Vec<Piece> {
    let bounds: Vec<Bounds> = pieces.iter().map(|p| Bounds::of_points(&p.poly.pts).unwrap_or_default()).collect();
    let finite = |(x, y): Point| x.is_finite() && y.is_finite();
    let placed = finite(at) && pieces.iter().all(|p| !p.poly.pts.is_empty() && p.poly.pts.iter().all(|&q| finite(q)));
    if pieces.len() < BY_GRID_FROM || !placed {
        let depth = depths_one_by_one(&pieces, &bounds);
        return nearest_one_by_one(pieces, depth, at);
    }
    let depth = depths_by_grid(&pieces, &bounds);
    nearest_by_grid(pieces, depth, at)
}

/// How many others each piece is inside, each against every other.
fn depths_one_by_one(pieces: &[Piece], bounds: &[Bounds]) -> Vec<usize> {
    pieces
        .iter()
        .zip(bounds)
        .enumerate()
        .map(|(i, (p, b))| pieces.iter().zip(bounds).enumerate().filter(|(j, (o, ob))| *j != i && inside(&p.poly, b, &o.poly, ob)).count())
        .collect()
}

/// The deepest first, and among those equally deep the nearest to the tool, each looked for
/// among all that are left; of several as near, the first in the list, which taking one out
/// reorders (its place goes to the last).
fn nearest_one_by_one(pieces: Vec<Piece>, depth: Vec<usize>, mut at: Point) -> Vec<Piece> {
    let mut left: Vec<(usize, Piece)> = depth.into_iter().zip(pieces).collect();
    let mut out = Vec::with_capacity(left.len());
    while let Some(deepest) = left.iter().map(|(d, _)| *d).max() {
        let nearest = left
            .iter()
            .enumerate()
            .filter(|(_, (d, _))| *d == deepest)
            .map(|(i, (_, p))| (i, start_distance(&p.poly, at)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        let Some(i) = nearest else { break };
        let (_, piece) = left.swap_remove(i);
        out.push(cut_from(piece, &mut at));
    }
    out
}

/// The piece as the tool goes along it from `at`: a line from whichever end is nearer. `at`
/// moves on to where the tool is once it's done.
fn cut_from(mut piece: Piece, at: &mut Point) -> Piece {
    if !piece.poly.closed
        && let (Some(&first), Some(&last)) = (piece.poly.pts.first(), piece.poly.pts.last())
        && geom::dist(last, *at) < geom::dist(first, *at)
    {
        piece.poly.pts.reverse();
    }
    *at = end(&piece).unwrap_or(*at);
    piece
}

/// Square cells over an area, each with the things in it, to find those near a place, or
/// round a box, without going through all of them.
struct Grid {
    origin: Point,
    cell: f64,
    cols: i64,
    rows: i64,
    cells: Vec<Vec<usize>>,
}

impl Grid {
    /// About one cell for each of `n` things over `area`.
    fn over(area: Bounds, n: usize) -> Self {
        let across = (n as f64).sqrt().ceil().max(1.0);
        let cell = (area.w().max(area.h()) / across).max(1e-6);
        let count = |len: f64| ((len / cell).floor().clamp(0.0, across) as i64) + 1;
        let (cols, rows) = (count(area.w()), count(area.h()));
        Self { origin: (area.x0, area.y0), cell, cols, rows, cells: vec![Vec::new(); (cols * rows) as usize] }
    }

    /// The column and row `p` is in, past the edges for places outside.
    fn place(&self, (x, y): Point) -> (i64, i64) {
        (((x - self.origin.0) / self.cell).floor() as i64, ((y - self.origin.1) / self.cell).floor() as i64)
    }

    /// The cell at a column and row, the nearest at the edge for those past it.
    fn index(&self, (c, r): (i64, i64)) -> usize {
        (r.clamp(0, self.rows - 1) * self.cols + c.clamp(0, self.cols - 1)) as usize
    }

    fn add(&mut self, p: Point, thing: usize) {
        let i = self.index(self.place(p));
        if let Some(cell) = self.cells.get_mut(i) {
            cell.push(thing);
        }
    }

    fn remove(&mut self, p: Point, thing: usize) {
        let i = self.index(self.place(p));
        if let Some(cell) = self.cells.get_mut(i)
            && let Some(k) = cell.iter().position(|&t| t == thing)
        {
            cell.swap_remove(k);
        }
    }

    /// The cells `r` columns or rows round the one at `(c, r)`, those in the grid.
    fn ring(&self, (c, r): (i64, i64), n: i64) -> Vec<usize> {
        let mut out = Vec::new();
        let across = (c - n).max(0)..=(c + n).min(self.cols - 1);
        for row in if n == 0 { vec![r] } else { vec![r - n, r + n] } {
            if (0..self.rows).contains(&row) {
                out.extend(across.clone().map(|col| (row * self.cols + col) as usize));
            }
        }
        if n > 0 {
            for col in [c - n, c + n] {
                if (0..self.cols).contains(&col) {
                    out.extend(((r - n + 1).max(0)..=(r + n - 1).min(self.rows - 1)).map(|row| (row * self.cols + col) as usize));
                }
            }
        }
        out
    }

    /// The thing nearest `at` by `distance`, of several as near the least by `order`: looked
    /// for in rings of cells round `at`'s, out to where nothing further can be nearer.
    fn nearest(&self, at: Point, distance: impl Fn(usize) -> f64, order: impl Fn(usize) -> usize) -> Option<usize> {
        let (c, r) = self.place(at);
        let beyond = |v: i64, n: i64| {
            if v < 0 {
                -v
            } else if v >= n {
                v - n + 1
            } else {
                0
            }
        };
        let first = beyond(c, self.cols).max(beyond(r, self.rows));
        let last = c.abs().max((c - self.cols + 1).abs()).max(r.abs()).max((r - self.rows + 1).abs());
        let mut best: Option<(f64, usize, usize)> = None;
        for n in first..=last {
            // Whatever is in this ring or further out is at least n - 1 cells away; a little
            // less is allowed for rounding, so nothing as near is left out.
            let least = (n - 1) as f64 * self.cell * (1.0 - 1e-9) - 1e-9;
            if best.is_some_and(|(d, ..)| d < least) {
                break;
            }
            for i in self.ring((c, r), n) {
                for &t in self.cells.get(i).map_or(&[][..], Vec::as_slice) {
                    let d = distance(t);
                    let nearer = best.is_none_or(|(bd, bo, _)| d.total_cmp(&bd).then(order(t).cmp(&bo)).is_lt());
                    if nearer {
                        best = Some((d, order(t), t));
                    }
                }
            }
        }
        best.map(|(.., t)| t)
    }
}

/// [`depths_one_by_one`], each piece against only the loops whose boxes hold its corner.
fn depths_by_grid(pieces: &[Piece], bounds: &[Bounds]) -> Vec<usize> {
    let Some(area) = geom::union_all(bounds.iter().copied()) else { return Vec::new() };
    let mut grid = Grid::over(area, pieces.len());
    // Loops covering many cells are tried against every piece rather than put in each.
    let mut large = Vec::new();
    for (j, b) in bounds.iter().enumerate().filter(|(j, _)| pieces.get(*j).is_some_and(|p| p.poly.closed)) {
        let ((c0, r0), (c1, r1)) = (grid.place((b.x0, b.y0)), grid.place((b.x1, b.y1)));
        let (c0, c1, r0, r1) = (c0.clamp(0, grid.cols - 1), c1.clamp(0, grid.cols - 1), r0.clamp(0, grid.rows - 1), r1.clamp(0, grid.rows - 1));
        if (c1 - c0 + 1) * (r1 - r0 + 1) > 64 {
            large.push(j);
            continue;
        }
        for row in r0..=r1 {
            for col in c0..=c1 {
                if let Some(cell) = grid.cells.get_mut((row * grid.cols + col) as usize) {
                    cell.push(j);
                }
            }
        }
    }
    pieces
        .iter()
        .zip(bounds)
        .enumerate()
        .map(|(i, (p, b))| {
            // A loop round this piece has a box round its box, so round its corner.
            let near = grid.cells.get(grid.index(grid.place((b.x0, b.y0)))).map_or(&[][..], Vec::as_slice);
            near.iter()
                .chain(&large)
                .filter(|&&j| j != i && pieces.get(j).zip(bounds.get(j)).is_some_and(|(o, ob)| inside(&p.poly, b, &o.poly, ob)))
                .count()
        })
        .collect()
}

/// [`nearest_one_by_one`], looking for the nearest of each depth among those near the tool.
fn nearest_by_grid(pieces: Vec<Piece>, depth: Vec<usize>, mut at: Point) -> Vec<Piece> {
    let n = pieces.len();
    // Where each is in the list the one-by-one look goes through, kept as it would be: of
    // several as near, it takes the first there.
    let (mut list, mut place): (Vec<usize>, Vec<usize>) = ((0..n).collect(), (0..n).collect());
    let mut pieces: Vec<Option<Piece>> = pieces.into_iter().map(Some).collect();
    let starts = |p: &Piece| -> Vec<Point> {
        let (first, last) = (p.poly.pts.first().copied(), p.poly.pts.last().copied());
        first.into_iter().chain(last.filter(|_| !p.poly.closed)).collect()
    };
    let mut levels = depth.clone();
    levels.sort_unstable();
    levels.dedup();
    let mut out = Vec::with_capacity(n);
    for level in levels.into_iter().rev() {
        let these: Vec<usize> = (0..n).filter(|&k| depth.get(k) == Some(&level)).collect();
        let points: Vec<(usize, Point)> = these
            .iter()
            .flat_map(|&k| pieces.get(k).and_then(Option::as_ref).map(starts).unwrap_or_default().into_iter().map(move |q| (k, q)))
            .collect();
        let Some(area) = Bounds::of_points(points.iter().map(|(_, q)| q)) else { continue };
        let mut grid = Grid::over(area, these.len());
        for &(k, q) in &points {
            grid.add(q, k);
        }
        for _ in 0..these.len() {
            let distance = |k: usize| pieces.get(k).and_then(Option::as_ref).map_or(f64::INFINITY, |p| start_distance(&p.poly, at));
            let Some(k) = grid.nearest(at, distance, |k| place.get(k).copied().unwrap_or(usize::MAX)) else { break };
            let Some(piece) = pieces.get_mut(k).and_then(Option::take) else { break };
            for q in starts(&piece) {
                grid.remove(q, k);
            }
            // Taken out of the list as the one-by-one look would: the last takes its place.
            let i = place.get(k).copied().unwrap_or_default();
            list.swap_remove(i);
            if let Some(slot) = list.get(i).and_then(|&moved| place.get_mut(moved)) {
                *slot = i;
            }
            out.push(cut_from(piece, &mut at));
        }
    }
    out
}

/// Where the tool is once it's done the piece: back at the start of a loop, or at the end
/// of a line.
fn end(piece: &Piece) -> Option<Point> {
    let p = &piece.poly.pts;
    if piece.poly.closed { p.first().copied() } else { p.last().copied() }
}

/// How far the blade travels to start the piece: to its start, or for a line either end.
fn start_distance(p: &Poly, at: Point) -> f64 {
    let first = p.pts.first().map_or(f64::INFINITY, |&q| geom::dist(q, at));
    if p.closed { first } else { first.min(p.pts.last().map_or(f64::INFINITY, |&q| geom::dist(q, at))) }
}

/// Everything the job goes along, in the order it's done: folds scored, then the design cut,
/// then its weeding.
pub fn plan(design: &Design) -> Vec<Piece> {
    steps(design).into_iter().flat_map(|(_, pieces)| pieces).collect()
}

/// The paths to send to cut the design and its weeding, in order: each loop closed and carried
/// `overcut` mm past its start, each piece `passes` times over.
pub fn cut_paths(design: &Design, overcut: f64, passes: u32) -> Vec<Path> {
    steps(design).into_iter().filter(|(step, _)| *step == Step::Cut).flat_map(|(_, pieces)| paths(&pieces, overcut, passes)).collect()
}

/// The paths to send for pieces already in order.
pub fn paths(pieces: &[Piece], overcut: f64, passes: u32) -> Vec<Path> {
    let mut out = Vec::new();
    for piece in pieces {
        // A perforation is its dashes, each cut as often as a whole cut would be; the
        // bridges between them are what holds it together, so there's no overcut.
        if let Op::Perforate { cut, gap } = piece.op {
            for dash in super::ops::dashes(&piece.poly.cut_points(), piece.poly.closed, cut, gap) {
                for _ in 0..passes.max(1) {
                    out.push(dash.clone());
                }
            }
            continue;
        }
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
    let pieces = all_pieces(design);
    if pieces.is_empty() {
        if design.shapes.iter().any(|s| !s.hidden && matches!(s.kind, Kind::Image(_))) {
            return Err("There's nothing to cut: pictures print rather than cut. Trace one to cut round it.".into());
        }
        return Err("There's nothing to cut: add a shape, or show the hidden ones.".into());
    }
    let (w, h) = design.mat_size();
    let mat = Bounds::new(0.0, 0.0, w, h).expand(1e-6);
    for p in &pieces {
        if p.poly.pts.iter().any(|&q| !mat.contains(q)) {
            let name = design.get(p.shape).map_or("A shape", |s| s.name.as_str());
            if design.mat == Mat::None {
                return Err(format!(
                    "{name} is partly off the material, and from the roll there's no mat around it. Move it onto the material, make the material longer, or cut the design in tiles (under Mat)."
                ));
            }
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
    for p in all_pieces(design) {
        if !out.contains(&p.shape) && p.poly.pts.iter().any(|&q| !m.contains(q)) {
            out.push(p.shape);
        }
    }
    out
}

/// The job for a design, a stage for each step: on the design's own mat, measured from the
/// mat's corner, with no registration marks to read.
pub fn job(design: &Design, settings: &CutSettings) -> Result<Vec<Stage>, String> {
    check(design)?;
    let mut blade = settings.clone();
    blade.mat = design.mat;
    stages(steps(design), &blade)
}

/// A stage for each step, its pieces already in order, done with the tools `blade` says.
/// From the roll, the last stage feeds the material out below everything cut, to be cut off
/// there.
pub fn stages(steps: Vec<(Step, Vec<Piece>)>, blade: &CutSettings) -> Result<Vec<Stage>, String> {
    // Both holders are used in the one job, so there's no swapping one tool for another: what's
    // in them has to do every step.
    let holder = crate::cutter::tools::other_holder(blade.tool_holder);
    let has = |step: Step| steps.iter().any(|(s, _)| *s == step);
    if has(Step::Draw) && !blade.tools.other_holder.draws() {
        return Err(format!(
            "Shapes are set to Draw with a pen, but tool holder {holder} has the {} in it. Put the pen in and choose Pen for holder {holder} under Tool holders; the folds are then scored with the blade.",
            blade.tools.other_holder.name()
        ));
    }
    if has(Step::Score) && !Step::Score.tool(blade).scores() {
        return Err(format!(
            "The {} can't score folds. Put a scoring stylus in tool holder {holder} and choose it under Tool holders, or score the folds with the blade on their own.",
            blade.tools.cutter.name()
        ));
    }
    let mut stages: Vec<Stage> = steps
        .into_iter()
        .map(|(step, pieces)| {
            let settings = step.settings(blade);
            let paths = paths(&pieces, settings.overcut_mm, settings.passes);
            Stage { job: CutJob { paths, marks: None, settings }, doing: step.doing().to_owned(), tool: step.tool(blade) }
        })
        .collect();
    if blade.mat == Mat::None {
        let bottom = stages.iter().flat_map(|s| s.job.paths.iter().flatten()).map(|p| p.1).fold(0.0, f64::max);
        if let Some(last) = stages.last_mut() {
            last.job.settings.feed_out_mm = Some(bottom);
        }
    }
    Ok(stages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{Kind, Shape};

    fn shape(d: &mut Design, kind: Kind, at: Point) -> u64 {
        d.add(Shape::new(kind, at))
    }

    /// Pieces like a busy design's: loops in a grid (many exactly as near as each other),
    /// holes in some and loops round groups of them, lines either way round, the same piece
    /// twice, and pieces all starting at one point.
    fn many_pieces(seed: u64, n: usize) -> Vec<Piece> {
        let mut state = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let mut next = |below: u64| {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) % below.max(1)
        };
        let square = |x: f64, y: f64, s: f64| Poly::closed(vec![(x, y), (x + s, y), (x + s, y + s), (x, y + s)]);
        let mut out = Vec::new();
        for i in 0..n {
            let (col, row) = ((i % 20) as f64, (i / 20) as f64);
            let (x, y) = (col * 10.0, row * 10.0);
            let poly = match next(9) {
                0 => Poly::open(vec![(x, y + 2.0), (x + 7.0, y + next(8) as f64)]),
                1 => Poly::open(vec![(x + 7.0, y + 1.0), (x + 3.0, y + 3.0), (x, y)]),
                2 => square(x + 2.0, y + 2.0, 3.0),
                3 => square(x - 1.0, y - 1.0, 30.0),
                4 => square(x + next(5) as f64, y + next(5) as f64, 1.0 + next(4) as f64),
                5 => Poly::closed(vec![(100.0, 100.0), (101.0, 100.0), (100.5, 101.0)]),
                _ => square(x, y, 8.0),
            };
            out.push(Piece { poly, shape: i as u64, op: Op::Cut });
            if next(15) == 0 {
                out.push(out[out.len() - 1].clone());
            }
        }
        // And a loop round them all, and round half of them.
        out.push(Piece { poly: square(-20.0, -20.0, 1000.0), shape: 0, op: Op::Cut });
        out.push(Piece { poly: square(-10.0, -10.0, 110.0), shape: 1, op: Op::Cut });
        out
    }

    #[test]
    fn many_pieces_are_ordered_as_one_by_one_orders_them() {
        for (seed, n) in [(1, 70), (2, 300), (3, 700), (4, 1200)] {
            let pieces = many_pieces(seed, n);
            assert!(pieces.len() >= BY_GRID_FROM);
            let bounds: Vec<Bounds> = pieces.iter().map(|p| Bounds::of_points(&p.poly.pts).unwrap_or_default()).collect();
            let depth = depths_one_by_one(&pieces, &bounds);
            assert_eq!(depths_by_grid(&pieces, &bounds), depth, "seed {seed}");
            assert!(depth.iter().any(|&d| d >= 3), "loops in loops in loops");
            for at in [(0.0, 0.0), (55.0, 47.0), (-400.0, 900.0), (100.0, 100.0)] {
                let one_by_one = nearest_one_by_one(pieces.clone(), depth.clone(), at);
                assert_eq!(nearest_by_grid(pieces.clone(), depth.clone(), at), one_by_one, "seed {seed} from {at:?}");
                assert_eq!(order_from(pieces.clone(), at), one_by_one);
            }
        }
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
        // From the roll, the material is all there is.
        d.get_mut(id).unwrap().hidden = false;
        d.mat = crate::cutter::gpgl::Mat::None;
        let err = check(&d).unwrap_err();
        assert!(err.contains("Circle is partly off the material"), "{err}");
    }

    #[test]
    fn pictures_print_rather_than_cut() {
        use crate::design::picture::{self, Picture};
        let img = image::RgbaImage::from_pixel(20, 20, image::Rgba([0, 0, 0, 255]));
        let mut d = Design::default();
        let id = d.add(picture::shape(Picture::from_bytes(picture::tests::png(&img, None)).unwrap(), "Photo"));
        d.get_mut(id).unwrap().x = 50.0;
        assert!(pieces(&d).is_empty());
        assert!(check(&d).unwrap_err().contains("pictures print rather than cut"));
        let outline = d.trace_picture(id).unwrap();
        assert_eq!(pieces(&d).iter().map(|p| p.shape).collect::<Vec<_>>(), vec![outline]);
    }

    #[test]
    fn the_job_cuts_on_the_designs_mat_without_marks() {
        let mut d = Design { mat: crate::cutter::gpgl::Mat::Mat12x24, ..Design::default() };
        shape(&mut d, Kind::Rect { w: 20.0, h: 10.0, corner: 0.0 }, (50.0, 400.0));
        let stages = job(&d, &CutSettings { passes: 1, ..CutSettings::default() }).unwrap();
        let [stage] = stages.as_slice() else { panic!("one stage: {stages:?}") };
        assert!(stage.job.marks.is_none());
        assert_eq!(stage.job.settings.mat, crate::cutter::gpgl::Mat::Mat12x24);
        assert_eq!(stage.job.paths.len(), 1);
    }

    #[test]
    fn folds_are_scored_lightly_before_anything_is_cut() {
        let mut d = Design::default();
        let card = shape(&mut d, Kind::Rect { w: 100.0, h: 60.0, corner: 0.0 }, (60.0, 40.0));
        let fold = d.add(Shape { op: Op::Score, ..Shape::new(Kind::Line { length: 60.0 }, (60.0, 40.0)) });
        d.get_mut(fold).unwrap().rotation = 90.0;
        let order: Vec<(Step, Vec<u64>)> = steps(&d).into_iter().map(|(s, p)| (s, p.iter().map(|p| p.shape).collect())).collect();
        assert_eq!(order, [(Step::Score, vec![fold]), (Step::Cut, vec![card])]);
        let settings = CutSettings { force: 30, depth: 7, passes: 2, ..CutSettings::default() };
        let stages = job(&d, &settings).unwrap();
        assert_eq!(stages.iter().map(|s| s.doing.as_str()).collect::<Vec<_>>(), ["Scoring the folds", "Cutting"]);
        let (score, cut) = (&stages[0].job, &stages[1].job);
        assert_eq!((score.settings.force, score.settings.depth, score.settings.passes), (10, 1, 1));
        let fold_path = &score.paths[0];
        assert_eq!(score.paths.len(), 1, "once along the fold");
        assert!(geom::dist(fold_path[0], (60.0, 10.0)) < 1e-9 && geom::dist(fold_path[1], (60.0, 70.0)) < 1e-9, "{fold_path:?}");
        assert_eq!(fold_path.len(), 2, "no overcut");
        assert_eq!((cut.settings.force, cut.settings.depth, cut.paths.len()), (30, 7, 2));
        // A fold alone is something to do; a hidden one isn't.
        d.delete(&[card]);
        assert!(check(&d).is_ok());
        d.get_mut(fold).unwrap().hidden = true;
        assert!(check(&d).is_err());
    }

    #[test]
    fn perforations_are_cut_in_dashes_before_the_shape_round_them() {
        use crate::cutter::{DryRunTransport, run_stages};
        let mut d = Design::default();
        let card = shape(&mut d, Kind::Rect { w: 100.0, h: 60.0, corner: 0.0 }, (60.0, 40.0));
        let tear = d.add(Shape { op: crate::design::ops::PERFORATED, ..Shape::new(Kind::Line { length: 60.0 }, (60.0, 40.0)) });
        d.get_mut(tear).unwrap().rotation = 90.0;
        let order: Vec<(Step, Vec<u64>)> = steps(&d).into_iter().map(|(s, p)| (s, p.iter().map(|p| p.shape).collect())).collect();
        assert_eq!(order, [(Step::Cut, vec![tear, card])], "with the blade, inside the card so first");
        let stages = job(&d, &CutSettings { passes: 2, overcut_mm: 1.0, ..CutSettings::default() }).unwrap();
        let paths = &stages[0].job.paths;
        // 60 mm in 2 mm cuts and 1 mm bridges: 20 cuts, each twice, then the card twice.
        assert_eq!(paths.len(), 42);
        let dash = &paths[0];
        assert_eq!(paths[1], *dash, "each dash cut twice over");
        assert!(geom::dist(dash[0], (60.0, 10.0)) < 1e-9, "from the top end: {dash:?}");
        let step = 60.0 / (20.0 * 2.0 + 19.0);
        assert!((geom::dist(dash[0], dash[1]) - 2.0 * step).abs() < 1e-9);
        assert!(geom::dist(paths[39][1], (60.0, 70.0)) < 1e-9, "to the bottom end");
        let mut t = DryRunTransport::new();
        run_stages(&mut t, &stages, &std::sync::atomic::AtomicBool::new(false), |_| {}).unwrap();
        let sent = String::from_utf8_lossy(&t.sent).into_owned();
        // Every dash is a move and a cut, the tool lifted over the bridges between.
        assert_eq!(sent.matches("\u{3}M").count() - sent.matches("\u{3}M0,0\u{3}").count(), 42, "{sent}");
    }

    #[test]
    fn a_dry_run_scores_then_cuts_each_with_its_own_setup() {
        use crate::cutter::{DryRunTransport, Progress, run_stages};
        let mut d = Design::default();
        shape(&mut d, Kind::Rect { w: 100.0, h: 60.0, corner: 0.0 }, (60.0, 40.0));
        d.add(Shape { op: Op::Score, ..Shape::new(Kind::Line { length: 100.0 }, (60.0, 40.0)) });
        let stages = job(&d, &CutSettings { force: 30, depth: 7, ..CutSettings::default() }).unwrap();
        let mut t = DryRunTransport::new();
        let mut events = Vec::new();
        run_stages(&mut t, &stages, &std::sync::atomic::AtomicBool::new(false), |p| events.push(p)).unwrap();
        let sent = String::from_utf8_lossy(&t.sent).into_owned();
        let pos = |needle: &str| sent.find(needle).unwrap_or_else(|| panic!("{needle} not sent: {sent}"));
        // The light pass's own force and depth, then the fold (from 10 mm across to 110 mm,
        // 40 mm down), then home; then the blade's force and depth for the cut.
        let fold = "\u{3}M800,200\u{3}D800,2200\u{3}";
        assert!(pos("FX10,1") < pos("TF1,1") && pos("TF1,1") < pos(fold), "{sent}");
        assert!(pos(fold) < pos("FX30,1") && pos("FX30,1") < pos("TF7,1"));
        assert_eq!(sent.matches("TG1").count(), 2, "the mat set up for each");
        assert_eq!(sent.matches("L0\u{3}\\0,0\u{3}M0,0\u{3}J0").count(), 2, "home after each");
        let doing: Vec<&str> =
            events.iter().filter_map(|e| if let Progress::Stage { doing, .. } = e { Some(doing.as_str()) } else { None }).collect();
        assert_eq!(doing, ["Scoring the folds", "Cutting"]);
        assert_eq!(events.last(), Some(&Progress::Finished));
    }

    #[test]
    fn from_the_roll_the_last_stage_feeds_the_material_out() {
        use crate::cutter::{DryRunTransport, run_stages};
        let mut d = Design { mat: Mat::None, material: crate::design::Material { w: 304.8, h: 914.4 }, ..Design::default() };
        shape(&mut d, Kind::Rect { w: 100.0, h: 60.0, corner: 0.0 }, (60.0, 40.0));
        // The fold reaches further down than the cut: the material is fed out below both.
        d.add(Shape { op: Op::Score, ..Shape::new(Kind::Line { length: 100.0 }, (60.0, 90.0)) });
        let stages = job(&d, &CutSettings::default()).unwrap();
        assert_eq!(stages.len(), 2);
        assert_eq!(stages[0].job.settings.feed_out_mm, None, "scoring ends at home, ready for the cut");
        assert_eq!(stages[1].job.settings.feed_out_mm, Some(90.0));
        let mut t = DryRunTransport::for_stages(&stages);
        run_stages(&mut t, &stages, &std::sync::atomic::AtomicBool::new(false), |_| {}).unwrap();
        let sent = String::from_utf8_lossy(&t.sent).into_owned();
        assert_eq!(sent.matches("TG0").count(), 2, "no mat for either");
        assert_eq!(sent.matches("L0\u{3}\\0,0\u{3}M0,0\u{3}J0").count(), 1, "home between the stages only");
        assert!(sent.ends_with("\u{5}M1800,0\u{3}SO0\u{3}"), "fed out below the fold, once the cut is done: {sent:?}");
        // On a mat, every stage goes home.
        d.mat = Mat::Mat12x12;
        assert!(job(&d, &CutSettings::default()).unwrap().iter().all(|s| s.job.settings.feed_out_mm.is_none()));
    }

    #[test]
    fn pen_lines_are_drawn_first_with_the_pen_in_the_other_holder() {
        use crate::cutter::{DryRunTransport, run_stages};
        let mut d = Design::default();
        let card = shape(&mut d, Kind::Rect { w: 100.0, h: 60.0, corner: 0.0 }, (60.0, 40.0));
        let fold = d.add(Shape { op: Op::Score, ..Shape::new(Kind::Line { length: 100.0 }, (60.0, 40.0)) });
        let star = d.add(Shape { op: Op::Draw, ..Shape::new(Kind::Ellipse { w: 20.0, h: 20.0 }, (60.0, 25.0)) });
        let order: Vec<(Step, Vec<u64>)> = steps(&d).into_iter().map(|(s, p)| (s, p.iter().map(|p| p.shape).collect())).collect();
        assert_eq!(order, [(Step::Draw, vec![star]), (Step::Score, vec![fold]), (Step::Cut, vec![card])]);
        assert_eq!(describe(&d), "Draws 1 line, then scores 1 fold, then cuts 1 outline");
        let stages = job(&d, &CutSettings { force: 30, passes: 2, ..CutSettings::default() }).unwrap();
        let draw = &stages[0];
        assert_eq!((draw.tool, draw.doing.as_str()), (ToolKind::Pen, "Drawing"));
        let s = &draw.job.settings;
        assert_eq!((s.force, s.speed, s.tool_holder, s.passes, s.autoblade, s.blade_offset_mm), (18, 10, 2, 1, false, 0.0));
        assert_eq!(draw.job.paths.len(), 1, "once round, closed and no further");
        assert_eq!(draw.job.paths[0].first(), draw.job.paths[0].last());
        assert_eq!(stages.iter().map(|s| s.tool).collect::<Vec<_>>(), [ToolKind::Pen, ToolKind::Blade, ToolKind::Blade]);
        // With the blade in holder 2, the pen goes in 1.
        let stages = job(&d, &CutSettings { tool_holder: 2, ..CutSettings::default() }).unwrap();
        assert_eq!(stages[0].job.settings.tool_holder, 1);

        let stages = job(&d, &CutSettings::default()).unwrap();
        let mut t = DryRunTransport::new();
        run_stages(&mut t, &stages, &std::sync::atomic::AtomicBool::new(false), |_| {}).unwrap();
        let sent = String::from_utf8_lossy(&t.sent).into_owned();
        let pos = |needle: &str| sent.find(needle).unwrap_or_else(|| panic!("{needle} not sent: {sent}"));
        // The pen set up in holder 2, unsharpened, and its circle drawn; then the blade in 1.
        let circle = format!("\u{3}{}\u{3}D", crate::cutter::gpgl::path_commands(&stages[0].job.paths)[0]);
        let circle = circle.as_str();
        assert!(pos("J2\u{3}FX18,2") < pos("FF0,0,2\u{3}FF0,0,2") && pos("FF0,0,2") < pos("TJ3\u{3}FC0,1,2\u{3}"), "{sent}");
        assert!(pos("TJ3\u{3}FC0,1,2\u{3}") < pos(circle) && pos(circle) < pos("J1"), "{sent}");
        assert!(pos("J1\u{3}FX10,1") < pos("J1\u{3}FX30,1"), "then the fold, then the cut: {sent}");
        assert!(!sent.contains("TF0,2") && !sent.contains("FF1,0,2"), "{sent}");
    }

    #[test]
    fn a_stylus_in_the_other_holder_scores_the_folds_before_the_blade_cuts() {
        use crate::cutter::tools::{Tools, put_in};
        use crate::cutter::{DryRunTransport, run_stages};
        let mut d = Design::default();
        shape(&mut d, Kind::Rect { w: 100.0, h: 60.0, corner: 0.0 }, (60.0, 40.0));
        d.add(Shape { op: Op::Score, ..Shape::new(Kind::Line { length: 100.0 }, (60.0, 40.0)) });
        let settings = CutSettings { tools: Tools { other_holder: ToolKind::Stylus, ..Tools::default() }, ..CutSettings::default() };
        let stages = job(&d, &settings).unwrap();
        assert_eq!(stages.iter().map(|s| (s.tool, s.job.settings.tool_holder)).collect::<Vec<_>>(), [(ToolKind::Stylus, 2), (ToolKind::Blade, 1)]);
        let s = &stages[0].job.settings;
        assert_eq!((s.force, s.speed, s.passes, s.autoblade, s.blade_offset_mm), (20, 5, 1, false, 0.0));
        assert_eq!(put_in(&stages).as_deref(), Some("Put the scoring stylus in tool holder 2 and the blade in tool holder 1."));
        let mut t = DryRunTransport::new();
        run_stages(&mut t, &stages, &std::sync::atomic::AtomicBool::new(false), |_| {}).unwrap();
        let sent = String::from_utf8_lossy(&t.sent).into_owned();
        let pos = |needle: &str| sent.find(needle).unwrap_or_else(|| panic!("{needle} not sent: {sent}"));
        // Set up as a pen is, in holder 2, then the fold; then the blade in holder 1.
        let fold = "\u{3}M800,200\u{3}D800,2200\u{3}";
        assert!(pos("J2\u{3}FX20,2\u{3}TJ0\u{3}!5,2") < pos("FF0,0,2") && pos("FF0,0,2") < pos(fold), "{sent}");
        assert!(pos(fold) < pos("J1\u{3}FX30,1") && pos("J1\u{3}FX30,1") < pos("FF1,1,1"), "{sent}");
        // The blade's light pass isn't used.
        assert!(!sent.contains("FX10,1"));
    }

    #[test]
    fn the_holders_are_told_and_a_pen_has_to_be_in_to_draw() {
        use crate::cutter::tools::{Tools, put_in};
        let mut d = Design::default();
        let card = shape(&mut d, Kind::Rect { w: 100.0, h: 60.0, corner: 0.0 }, (60.0, 40.0));
        assert_eq!(put_in(&job(&d, &CutSettings::default()).unwrap()), None, "the blade alone");
        let star = d.add(Shape { op: Op::Draw, ..Shape::new(Kind::Ellipse { w: 20.0, h: 20.0 }, (60.0, 25.0)) });
        let stages = job(&d, &CutSettings::default()).unwrap();
        assert_eq!(put_in(&stages).as_deref(), Some("Put the pen in tool holder 2 and the blade in tool holder 1."));
        let swapped = CutSettings { tool_holder: 2, ..CutSettings::default() };
        assert_eq!(put_in(&job(&d, &swapped).unwrap()).as_deref(), Some("Put the pen in tool holder 1 and the blade in tool holder 2."));
        d.delete(&[card]);
        assert_eq!(put_in(&job(&d, &CutSettings::default()).unwrap()).as_deref(), Some("Put the pen in tool holder 2."));
        // The stylus can't draw: the pen has to be in.
        let stylus = CutSettings { tools: Tools { other_holder: ToolKind::Stylus, ..Tools::default() }, ..CutSettings::default() };
        let err = job(&d, &stylus).unwrap_err();
        assert!(err.starts_with("Shapes are set to Draw with a pen, but tool holder 2 has the scoring stylus in it."), "{err}");
        d.get_mut(star).unwrap().op = Op::Score;
        assert!(job(&d, &stylus).is_ok());
    }

    #[test]
    fn the_kraft_blade_cuts_with_its_own_settings_once_the_cutter_has_it() {
        use crate::cutter::tools::{Tools, put_in};
        use crate::cutter::{CutterError, DryRunTransport, run_stages};
        let mut d = Design::default();
        shape(&mut d, Kind::Rect { w: 100.0, h: 60.0, corner: 0.0 }, (60.0, 40.0));
        let kraft = CutSettings { tools: Tools { cutter: ToolKind::Kraft, ..Tools::default() }, passes: 3, ..CutSettings::default() };
        let stages = job(&d, &kraft).unwrap();
        let [cut] = stages.as_slice() else { panic!("{stages:?}") };
        assert_eq!(cut.tool, ToolKind::Kraft);
        let s = &cut.job.settings;
        // Its own force and speed; the blade's offset and passes; no AutoBlade depth.
        assert_eq!((s.force, s.speed, s.blade_offset_mm, s.passes, s.autoblade, s.tool_holder), (33, 3, 0.9, 3, false, 1));
        assert_eq!(cut.job.paths.len(), 3);
        assert_eq!(put_in(&stages).as_deref(), Some("Put the kraft blade in tool holder 1."));
        // The cutter says the AutoBlade is in: nothing moves.
        let mut t = DryRunTransport::new();
        let err = run_stages(&mut t, &stages, &std::sync::atomic::AtomicBool::new(false), |_| {}).unwrap_err();
        assert!(matches!(err, CutterError::WrongTool { holder: 1, found: "AutoBlade", wanted: "kraft blade" }), "{err:?}");
        // It says the Kraft blade is in: set up as a blade, with no depth.
        let mut t = DryRunTransport::for_stages(&stages);
        run_stages(&mut t, &stages, &std::sync::atomic::AtomicBool::new(false), |_| {}).unwrap();
        let sent = String::from_utf8_lossy(&t.sent).into_owned();
        assert!(sent.contains("J1\u{3}FX33,1\u{3}TJ0\u{3}!3,1") && sent.contains("FF1,1,1") && sent.contains("FC18,1,1"), "{sent}");
        assert!(!sent.contains("TF"), "{sent}");
        // The rotary blade has no offset; neither blade scores folds.
        let rotary = CutSettings { tools: Tools { cutter: ToolKind::Rotary, ..Tools::default() }, ..CutSettings::default() };
        assert_eq!(job(&d, &rotary).unwrap()[0].job.settings.blade_offset_mm, 0.0);
        d.add(Shape { op: Op::Score, ..Shape::new(Kind::Line { length: 100.0 }, (60.0, 40.0)) });
        let err = job(&d, &kraft).unwrap_err();
        assert!(err.starts_with("The kraft blade can't score folds."), "{err}");
        let stylus = CutSettings { tools: Tools { other_holder: ToolKind::Stylus, ..kraft.tools.clone() }, ..kraft.clone() };
        let tools: Vec<ToolKind> = job(&d, &stylus).unwrap().iter().map(|s| s.tool).collect();
        assert_eq!(tools, [ToolKind::Stylus, ToolKind::Kraft]);
    }

    #[test]
    fn a_rhinestone_template_is_punched_and_the_heat_pen_draws() {
        use crate::cutter::tools::{Tools, instructions};
        use crate::cutter::{DryRunTransport, run_stages};
        let mut d = Design::default();
        let heart = d.add(Shape::new(Kind::Heart { w: 50.0, h: 45.0 }, (60.0, 40.0)));
        let holes = crate::design::rhinestone::template(&mut d, &[heart], &crate::design::rhinestone::Stones::default());
        d.add(Shape { op: Op::Draw, ..Shape::new(Kind::Line { length: 50.0 }, (60.0, 80.0)) });
        let settings =
            CutSettings { tools: Tools { cutter: ToolKind::Punch, other_holder: ToolKind::HeatPen, ..Tools::default() }, ..CutSettings::default() };
        let stages = job(&d, &settings).unwrap();
        assert_eq!(stages.iter().map(|s| (s.tool, s.job.settings.tool_holder)).collect::<Vec<_>>(), [(ToolKind::HeatPen, 2), (ToolKind::Punch, 1)]);
        let n = d.get(holes[0]).unwrap().polys().len();
        assert_eq!(stages[1].job.paths.len(), n * 2, "each hole, as many passes as the blade");
        let s = &stages[0].job.settings;
        assert_eq!((s.force, s.speed, s.blade_offset_mm), (10, 3, 0.0));
        let told = instructions(&stages);
        assert_eq!(told[0], "Put the Heat Pen in tool holder 2 and the punch tool in tool holder 1.");
        assert!(told[1].starts_with("MagicCraft can't set the Heat Pen's temperature"), "{told:?}");
        // Both set up as points: no sharpened corners and no offset.
        let mut t = DryRunTransport::for_stages(&stages);
        run_stages(&mut t, &stages, &std::sync::atomic::AtomicBool::new(false), |_| {}).unwrap();
        let sent = String::from_utf8_lossy(&t.sent).into_owned();
        assert!(sent.contains("FF0,0,2") && sent.contains("FF0,0,1") && !sent.contains("FF1,") && !sent.contains("FC18"), "{sent}");
    }

    #[test]
    fn single_line_text_is_drawn_as_open_strokes() {
        let mut d = Design::default();
        let text = crate::design::text::Text { font: "Hershey Sans".into(), ..crate::design::text::Text::new("HI") };
        let id = d.add(Shape { op: Op::Draw, ..Shape::new(Kind::Text(text), (60.0, 40.0)) });
        assert!(!d.get(id).unwrap().is_closed());
        let pieces = all_pieces(&d);
        // H is three strokes and I one.
        assert_eq!(pieces.len(), 4);
        assert!(pieces.iter().all(|p| !p.poly.closed && p.op == Op::Draw));
        let stages = job(&d, &CutSettings::default()).unwrap();
        let [stage] = stages.as_slice() else { panic!("one stage: {stages:?}") };
        assert_eq!(stage.job.paths.len(), 4);
        assert!(stage.job.paths.iter().all(|p| p.len() == 2), "straight strokes, as they are: {:?}", stage.job.paths);
        // Saved and loaded, it's the same.
        let back: Design = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(all_pieces(&back), pieces);
    }
}
