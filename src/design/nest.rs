//! Nesting: fitting pieces close together on the material, to use as little of it as can be.
//!
//! Each piece is drawn on a fine grid as the cells its outline covers, widened by half the
//! spacing, for each turn it may take. Then the pieces go in one at a time, each where it
//! reaches least far down the material (then furthest left) without touching what's already
//! in, in whichever of its turns does best. Holes are left free, so small pieces can go
//! inside big ones. A few orders are tried at once, each on a thread of its own, and the
//! one that uses least material wins. Because the cells cover every bit of each outline,
//! pieces never come closer than the spacing, however they're turned.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::geom::{Affine, Bounds, Point, Poly};
use super::{Design, Kind, Shape};

/// The gap left between pieces when nothing else is chosen, in millimetres.
pub const DEFAULT_SPACING_MM: f64 = 2.0;
/// The most cells the material is split into: fine enough to fit pieces snugly, coarse
/// enough to nest fifty of them in a second or so.
const MAX_CELLS: f64 = 1_000_000.0;
/// After this long, orders still being tried are given up, and the best finished one used.
const TIME_LIMIT: Duration = Duration::from_millis(1500);
/// How much a cell further right counts against a place, against a cell further down.
const LEFTWARD: f64 = 0.05;

/// The turns pieces may be given to fit better.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Turns {
    /// Left the way they are.
    None,
    /// Quarter turns.
    #[default]
    Quarter,
    /// Eighth turns, 45° at a time.
    Eighth,
}

impl Turns {
    pub const ALL: [Turns; 3] = [Turns::None, Turns::Quarter, Turns::Eighth];

    pub fn label(self) -> &'static str {
        match self {
            Turns::None => "None",
            Turns::Quarter => "90°",
            Turns::Eighth => "45°",
        }
    }

    /// The turns tried, in degrees clockwise, none first.
    pub fn angles(self) -> &'static [f64] {
        match self {
            Turns::None => &[0.0],
            Turns::Quarter => &[0.0, 90.0, 180.0, 270.0],
            Turns::Eighth => &[0.0, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0],
        }
    }
}

/// How a design is nested, kept with it so the next nest is the same.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The gap between pieces, and between them and the edges of the material, in millimetres.
    pub spacing: f64,
    pub turns: Turns,
}

impl Default for Settings {
    fn default() -> Self {
        Self { spacing: DEFAULT_SPACING_MM, turns: Turns::Quarter }
    }
}

impl Settings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// One outline of a piece, filled as it's drawn: by the even-odd rule, so outlines inside
/// others are holes, or by winding, as fonts are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    pub polys: Vec<Poly>,
    pub winding: bool,
}

/// Something to place: a shape, or a group of them that keeps its own shape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    pub outlines: Vec<Outline>,
}

impl Piece {
    pub fn bounds(&self) -> Option<Bounds> {
        Bounds::of_points(self.outlines.iter().flat_map(|o| o.polys.iter()).flat_map(|p| p.pts.iter()))
    }
}

/// Where a piece goes: turned `turn` degrees clockwise about `from` (the middle of the box
/// round it, as it was given), then moved so `from` lands on `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub turn: f64,
    pub from: Point,
    pub to: Point,
}

impl Place {
    pub fn matrix(&self) -> Affine {
        Affine::translate(-self.from.0, -self.from.1).then(&Affine::rotate(self.turn)).then(&Affine::translate(self.to.0, self.to.1))
    }
}

/// What to keep to while nesting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// The gap between pieces, and between them and the edges of the material, in millimetres.
    pub spacing: f64,
    pub turns: Turns,
    /// The size of a grid cell in millimetres; 0 to choose one from the material's size.
    pub cell: f64,
}

impl Options {
    pub fn new(spacing: f64, turns: Turns) -> Self {
        Self { spacing, turns, cell: 0.0 }
    }
}

/// Where everything went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Nesting {
    /// Where each piece goes, in the order they were given; None for one that didn't fit.
    pub places: Vec<Option<Place>>,
}

/// The cell size for a material: as fine as can be within the cell budget, but no finer than
/// a quarter of a millimetre.
fn cell_for(material: (f64, f64)) -> f64 {
    (material.0.max(1.0) * material.1.max(1.0) / MAX_CELLS).sqrt().max(0.25)
}

/// Cells marked on a grid of `w` × `h`, whose cell (0, 0) has its top-left corner at `origin`.
struct Bitmap {
    origin: Point,
    cell: f64,
    w: usize,
    h: usize,
    cells: Vec<bool>,
}

impl Bitmap {
    fn new(origin: Point, cell: f64, w: usize, h: usize) -> Self {
        Self { origin, cell, w, h, cells: vec![false; w * h] }
    }

    fn get(&self, x: isize, y: isize) -> bool {
        x >= 0
            && y >= 0
            && (x as usize) < self.w
            && (y as usize) < self.h
            && self.cells.get(y as usize * self.w + x as usize).copied().unwrap_or(false)
    }

    fn set(&mut self, x: isize, y: isize) {
        if x >= 0
            && y >= 0
            && (x as usize) < self.w
            && (y as usize) < self.h
            && let Some(c) = self.cells.get_mut(y as usize * self.w + x as usize)
        {
            *c = true;
        }
    }

    /// Mark every cell the outlines (through `m`) cover: inside them, or touched by a line.
    fn draw(&mut self, outlines: &[Outline], m: &Affine) {
        for o in outlines {
            let polys: Vec<Poly> = o.polys.iter().map(|p| Poly { pts: p.pts.iter().map(|&q| m.apply(q)).collect(), closed: p.closed }).collect();
            self.fill(&polys, o.winding);
            for p in &polys {
                for w in p.cut_points().windows(2) {
                    if let [a, b] = w {
                        self.line(*a, *b);
                    }
                }
                if let [only] = p.pts.as_slice() {
                    self.line(*only, *only);
                }
            }
        }
    }

    /// Mark the cells whose middles are inside the loops.
    fn fill(&mut self, polys: &[Poly], winding: bool) {
        let Some(b) = Bounds::of_polys(polys) else { return };
        let r = self.cell;
        let first = ((b.y0 - self.origin.1) / r - 0.5).floor().max(0.0) as usize;
        let last = (((b.y1 - self.origin.1) / r - 0.5).ceil().max(0.0) as usize).min(self.h.saturating_sub(1));
        let mut crossings: Vec<(f64, i32)> = Vec::new();
        for row in first..=last {
            let y = self.origin.1 + (row as f64 + 0.5) * r;
            crossings.clear();
            for p in polys.iter().filter(|p| p.closed) {
                for ((x0, y0), (x1, y1)) in p.edges() {
                    if (y0 > y) != (y1 > y) {
                        crossings.push((x0 + (y - y0) / (y1 - y0) * (x1 - x0), if y1 > y0 { 1 } else { -1 }));
                    }
                }
            }
            crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut count = 0;
            let mut from = f64::NAN;
            for &(x, dir) in &crossings {
                let was = if winding { count != 0 } else { count % 2 != 0 };
                count += if winding { dir } else { 1 };
                let now = if winding { count != 0 } else { count % 2 != 0 };
                if !was && now {
                    from = x;
                } else if was && !now {
                    let a = ((from - self.origin.0) / r - 0.5).ceil().max(0.0) as isize;
                    let b = ((x - self.origin.0) / r - 0.5).floor() as isize;
                    for col in a..=b.min(self.w as isize - 1) {
                        self.set(col, row as isize);
                    }
                }
            }
        }
    }

    /// Mark every cell the line from `a` to `b` touches, a column of cells at a time.
    fn line(&mut self, a: Point, b: Point) {
        const EPS: f64 = 1e-9;
        let r = self.cell;
        let (ax, ay) = ((a.0 - self.origin.0) / r, (a.1 - self.origin.1) / r);
        let (bx, by) = ((b.0 - self.origin.0) / r, (b.1 - self.origin.1) / r);
        let (x0, x1) = (ax.min(bx), ax.max(bx));
        let first = (x0 - EPS).floor().max(0.0) as isize;
        let last = ((x1 + EPS).floor() as isize).min(self.w as isize - 1);
        for col in first..=last {
            let (xa, xb) = ((col as f64).max(x0), (col as f64 + 1.0).min(x1));
            let (ya, yb) = if (bx - ax).abs() < 1e-12 {
                (ay, by)
            } else {
                let at = |x: f64| ay + (x - ax) / (bx - ax) * (by - ay);
                (at(xa), at(xb))
            };
            let top = (ya.min(yb) - EPS).floor().max(0.0) as isize;
            let bottom = ((ya.max(yb) + EPS).floor() as isize).min(self.h as isize - 1);
            for row in top..=bottom {
                self.set(col, row);
            }
        }
    }

    /// Widen what's marked by `d`: every cell coming within `d` of a marked one is marked too.
    fn widen(&mut self, d: f64) {
        if d <= 0.0 {
            return;
        }
        let r = self.cell;
        let k = (d / r).floor() as isize + 1;
        let gap = |n: isize| (n.abs() - 1).max(0) as f64 * r;
        let disc: Vec<(isize, isize)> =
            (-k..=k).flat_map(|dy| (-k..=k).map(move |dx| (dx, dy))).filter(|&(dx, dy)| gap(dx).hypot(gap(dy)) <= d + 1e-9).collect();
        let mut out = self.cells.clone();
        for y in 0..self.h as isize {
            for x in 0..self.w as isize {
                // Only cells on the edge of what's marked can widen it.
                if !self.get(x, y) || (-1..=1).all(|dy| (-1..=1).all(|dx| self.get(x + dx, y + dy))) {
                    continue;
                }
                for &(dx, dy) in &disc {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx >= 0
                        && ny >= 0
                        && (nx as usize) < self.w
                        && (ny as usize) < self.h
                        && let Some(c) = out.get_mut(ny as usize * self.w + nx as usize)
                    {
                        *c = true;
                    }
                }
            }
        }
        self.cells = out;
    }
}

/// A piece in one of its turns, as the runs of cells it covers on each row.
#[derive(Clone, Debug, PartialEq)]
struct Mask {
    angle: f64,
    /// Where the top-left corner of cell (0, 0) is, with the piece turned where it was given.
    origin: Point,
    w: usize,
    h: usize,
    rows: Vec<Vec<(usize, usize)>>,
    cells: usize,
}

impl Mask {
    fn new(piece: &Piece, from: Point, angle: f64, cell: f64, widen: f64) -> Option<Mask> {
        let m = Affine::translate(-from.0, -from.1).then(&Affine::rotate(angle)).then(&Affine::translate(from.0, from.1));
        let b = Bounds::of_points(
            piece.outlines.iter().flat_map(|o| o.polys.iter()).flat_map(|p| p.pts.iter().map(|&q| m.apply(q))).collect::<Vec<_>>().iter(),
        )?;
        let pad = widen + cell;
        let w = ((b.w() + 2.0 * pad) / cell).ceil() as usize + 2;
        let h = ((b.h() + 2.0 * pad) / cell).ceil() as usize + 2;
        let mut bm = Bitmap::new((b.x0 - pad, b.y0 - pad), cell, w, h);
        bm.draw(&piece.outlines, &m);
        bm.widen(widen);
        // Trim to what's marked.
        let marked = |x: usize, y: usize| bm.cells.get(y * w + x).copied().unwrap_or(false);
        let ys: Vec<usize> = (0..h).filter(|&y| (0..w).any(|x| marked(x, y))).collect();
        let xs: Vec<usize> = (0..w).filter(|&x| (0..h).any(|y| marked(x, y))).collect();
        let (&y0, &y1, &x0, &x1) = (ys.first()?, ys.last()?, xs.first()?, xs.last()?);
        let mut rows = Vec::with_capacity(y1 - y0 + 1);
        let mut cells = 0;
        for y in y0..=y1 {
            let mut runs = Vec::new();
            let mut x = x0;
            while x <= x1 {
                if marked(x, y) {
                    let start = x;
                    while x <= x1 && marked(x, y) {
                        x += 1;
                    }
                    runs.push((start - x0, x - x0));
                    cells += x - start;
                } else {
                    x += 1;
                }
            }
            rows.push(runs);
        }
        let origin = (bm.origin.0 + x0 as f64 * cell, bm.origin.1 + y0 as f64 * cell);
        Some(Mask { angle, origin, w: x1 - x0 + 1, h: y1 - y0 + 1, rows, cells })
    }

    /// The same cells, wherever they are.
    fn same_cells(&self, o: &Mask) -> bool {
        self.w == o.w && self.h == o.h && self.rows == o.rows
    }
}

/// The material as cells, a bit each, filled as pieces go in.
#[derive(Clone)]
struct Grid {
    cols: usize,
    rows: usize,
    words: usize,
    bits: Vec<u64>,
}

impl Grid {
    fn new(cols: usize, rows: usize) -> Self {
        let words = cols.div_ceil(64).max(1);
        Self { cols, rows, words, bits: vec![0; words * rows] }
    }

    /// The last filled cell in `[a, b)` of the row, if any.
    fn last_filled(&self, row: usize, a: usize, b: usize) -> Option<usize> {
        if a >= b {
            return None;
        }
        let base = row * self.words;
        let (first, last) = (a / 64, (b - 1) / 64);
        for wi in (first..=last).rev() {
            let mut word = self.bits.get(base + wi).copied().unwrap_or(0);
            if wi == last && (b - 1) % 64 < 63 {
                word &= (1u64 << ((b - 1) % 64 + 1)) - 1;
            }
            if wi == first {
                word &= !0u64 << (a % 64);
            }
            if word != 0 {
                return Some(wi * 64 + 63 - word.leading_zeros() as usize);
            }
        }
        None
    }

    fn fill(&mut self, row: usize, a: usize, b: usize) {
        let base = row * self.words;
        for x in a..b.min(self.cols) {
            if let Some(w) = self.bits.get_mut(base + x / 64) {
                *w |= 1u64 << (x % 64);
            }
        }
    }

    /// Whether the mask fits with its corner at cell (x, y); if not, the next column worth trying.
    fn fits(&self, m: &Mask, x: usize, y: usize) -> Result<(), usize> {
        for (j, runs) in m.rows.iter().enumerate() {
            for &(a, b) in runs {
                if let Some(hit) = self.last_filled(y + j, x + a, x + b) {
                    return Err(hit + 1 - a);
                }
            }
        }
        Ok(())
    }

    /// The topmost, then leftmost, place the mask fits whose bottom is no lower than `limit`.
    fn find(&self, m: &Mask, limit: usize) -> Option<(usize, usize)> {
        if m.w > self.cols || m.h > self.rows {
            return None;
        }
        let last_y = (self.rows - m.h).min(limit.checked_sub(m.h)?);
        for y in 0..=last_y {
            let mut x = 0;
            while x + m.w <= self.cols {
                match self.fits(m, x, y) {
                    Ok(()) => return Some((x, y)),
                    Err(next) => x = next.max(x + 1),
                }
            }
        }
        None
    }

    /// Fill the cells a piece that stays put covers, widened by `widen`. The grid's cell
    /// (0, 0) has its corner `widen` in from the material's.
    fn stamp(&mut self, piece: &Piece, widen: f64, cell: f64) {
        let Some(b) = piece.bounds() else { return };
        // A bitmap round the piece, on the grid's own cells, with room to widen it.
        let pad = widen + 2.0 * cell;
        let (i0, j0) = (((b.x0 - pad - widen) / cell).floor(), ((b.y0 - pad - widen) / cell).floor());
        let w = ((b.x1 + pad - widen) / cell).ceil() - i0 + 1.0;
        let h = ((b.y1 + pad - widen) / cell).ceil() - j0 + 1.0;
        if w <= 0.0 || h <= 0.0 || i0 >= self.cols as f64 || j0 >= self.rows as f64 || i0 + w < 0.0 || j0 + h < 0.0 {
            return;
        }
        let mut bm = Bitmap::new((widen + i0 * cell, widen + j0 * cell), cell, w as usize, h as usize);
        bm.draw(&piece.outlines, &Affine::IDENTITY);
        bm.widen(widen);
        let (i0, j0) = (i0 as isize, j0 as isize);
        for y in 0..bm.h {
            let gy = j0 + y as isize;
            if gy < 0 || gy >= self.rows as isize {
                continue;
            }
            for x in 0..bm.w {
                let gx = i0 + x as isize;
                if gx >= 0 && gx < self.cols as isize && bm.cells.get(y * bm.w + x).copied().unwrap_or(false) {
                    self.fill(gy as usize, gx as usize, gx as usize + 1);
                }
            }
        }
    }

    fn put(&mut self, m: &Mask, x: usize, y: usize) {
        for (j, runs) in m.rows.iter().enumerate() {
            for &(a, b) in runs {
                self.fill(y + j, x + a, x + b);
            }
        }
    }
}

/// Each piece in one order: which of its masks went where (column, row), if anywhere.
type Run = Vec<Option<(usize, usize, usize)>>;

/// Place the pieces in `order`. None if time ran out first (unless `must_finish`).
fn run(grid: &Grid, masks: &[Vec<Mask>], order: &[usize], deadline: Instant, must_finish: bool) -> Option<Run> {
    let mut grid = grid.clone();
    let mut out: Run = vec![None; masks.len()];
    for &i in order {
        if !must_finish && Instant::now() > deadline {
            return None;
        }
        // The turn that reaches least far down wins; but a cell or two lower is worth it to
        // sit well over to the left, so pieces pair up rather than trail across.
        let mut best: Option<(f64, usize, usize, usize)> = None; // (cost, x, y, mask)
        for (k, m) in masks.get(i).into_iter().flatten().enumerate() {
            let limit = best.map_or(usize::MAX, |b| b.0.floor() as usize);
            if let Some((x, y)) = grid.find(m, limit) {
                let cost = (y + m.h) as f64 + LEFTWARD * x as f64;
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, x, y, k));
                }
            }
        }
        if let Some((_, x, y, k)) = best
            && let Some(m) = masks.get(i).and_then(|ms| ms.get(k))
        {
            grid.put(m, x, y);
            if let Some(slot) = out.get_mut(i) {
                *slot = Some((k, x, y));
            }
        }
    }
    Some(out)
}

/// How well a run did: what was left out, then how far down and across the material it
/// reaches. Smaller is better.
fn score(masks: &[Vec<Mask>], r: &Run) -> (usize, usize, usize) {
    let mut left_out = 0;
    let (mut bottom, mut right) = (0, 0);
    for (ms, placed) in masks.iter().zip(r) {
        match placed {
            Some((k, x, y)) => {
                if let Some(m) = ms.get(*k) {
                    bottom = bottom.max(y + m.h);
                    right = right.max(x + m.w);
                }
            }
            None => left_out += ms.first().map_or(0, |m| m.cells),
        }
    }
    (left_out, bottom, right)
}

/// A little shuffle of `order`, the same every time for the same `seed`.
fn shuffled(order: &[usize], seed: u64) -> Vec<usize> {
    let mut out = order.to_vec();
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let n = out.len();
    for i in 0..n {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        // Swap with a near neighbour, so big pieces still mostly go first.
        let j = (i + (s % 3) as usize).min(n.saturating_sub(1));
        out.swap(i, j);
    }
    out
}

/// Fit `pieces` on a `material` (width, length) in millimetres, around the `fixed` pieces
/// already on it, keeping `options.spacing` between everything and from the material's edges.
pub fn nest(pieces: &[Piece], fixed: &[Piece], material: (f64, f64), options: &Options) -> Nesting {
    let started = Instant::now();
    let cell = if options.cell > 0.0 { options.cell } else { cell_for(material) };
    let half = options.spacing.max(0.0) / 2.0;
    let mut out = Nesting { places: vec![None; pieces.len()] };
    // The grid covers the material less half the spacing all round; each piece is widened by
    // the other half, so it keeps the whole spacing from the edges and from other pieces.
    let cols = ((material.0 - 2.0 * half) / cell).floor();
    let rows = ((material.1 - 2.0 * half) / cell).floor();
    if cols < 1.0 || rows < 1.0 {
        return out;
    }
    let (cols, rows) = (cols as usize, rows as usize);
    let mut grid = Grid::new(cols, rows);
    for f in fixed {
        grid.stamp(f, half, cell);
    }

    // Every piece in every turn it may take, leaving out turns that cover the same cells.
    let froms: Vec<Point> = pieces.iter().map(|p| p.bounds().map_or((0.0, 0.0), |b| b.center())).collect();
    let masks: Vec<Vec<Mask>> = pieces
        .iter()
        .zip(&froms)
        .map(|(p, &from)| {
            let mut ms: Vec<Mask> = Vec::new();
            for &a in options.turns.angles() {
                if let Some(m) = Mask::new(p, from, a, cell, half)
                    && !ms.iter().any(|o| o.same_cells(&m))
                {
                    ms.push(m);
                }
            }
            ms
        })
        .collect();

    // Orders to try: biggest first by area, by length, by width and by longest side, then a
    // few shuffles of the first.
    let by = |key: &dyn Fn(&Mask) -> usize| {
        let mut o: Vec<usize> = (0..pieces.len()).collect();
        o.sort_by_key(|&i| std::cmp::Reverse(masks.get(i).and_then(|ms| ms.first()).map_or(0, key)));
        o
    };
    let by_area = by(&|m| m.cells);
    let mut orders = vec![by_area.clone(), by(&|m| m.h), by(&|m| m.w), by(&|m| m.w.max(m.h)), by(&|m| m.w * m.h)];
    orders.extend((1..=3).map(|s| shuffled(&by_area, s)));
    let mut unique: Vec<Vec<usize>> = Vec::new();
    for o in orders {
        if !unique.contains(&o) {
            unique.push(o);
        }
    }

    let deadline = started + TIME_LIMIT;
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, unique.len().max(1));
    let mut results: Vec<(usize, Run)> = Vec::new();
    std::thread::scope(|s| {
        let mut handles = Vec::new();
        for t in 0..threads {
            let (grid, masks, unique) = (&grid, &masks, &unique);
            let work = move || {
                let mut done = Vec::new();
                for (i, o) in unique.iter().enumerate().skip(t).step_by(threads) {
                    if let Some(r) = run(grid, masks, o, deadline, i == 0) {
                        done.push((i, r));
                    }
                }
                done
            };
            match std::thread::Builder::new().name(format!("nest-{t}")).spawn_scoped(s, work) {
                Ok(h) => handles.push(h),
                // No thread to be had: do the work here instead.
                Err(_) => results.extend(work()),
            }
        }
        for h in handles {
            if let Ok(done) = h.join() {
                results.extend(done);
            }
        }
    });
    let Some((_, best)) = results.into_iter().min_by_key(|(i, r)| (score(&masks, r), *i)) else { return out };

    for (i, placed) in best.iter().enumerate() {
        let (Some((k, x, y)), Some(&from)) = (placed, froms.get(i)) else { continue };
        let Some(m) = masks.get(i).and_then(|ms| ms.get(*k)) else { continue };
        let (gx, gy) = (half + *x as f64 * cell, half + *y as f64 * cell);
        let to = (from.0 + gx - m.origin.0, from.1 + gy - m.origin.1);
        if let Some(slot) = out.places.get_mut(i) {
            *slot = Some(Place { turn: m.angle, from, to });
        }
    }
    out
}

/// The shapes to nest and what stays put, from a design: each group, and each shape outside
/// one, among `ids` (or every shape when there are none) that isn't hidden or locked; and
/// every other shape shown, which the nested ones keep clear of.
pub fn pieces_of(design: &Design, ids: &[u64]) -> (Vec<Vec<u64>>, Vec<Piece>, Vec<Piece>) {
    let shown = |id: &u64| design.get(*id).is_some_and(|s| !s.hidden);
    let wanted: Vec<u64> =
        if ids.is_empty() { design.shapes.iter().filter(|s| !s.hidden && !s.locked).map(|s| s.id).collect() } else { ids.to_vec() };
    let piece = |unit: &[u64]| Piece {
        outlines: unit
            .iter()
            .filter_map(|id| design.get(*id))
            .filter(|s| !s.hidden)
            .map(|s| Outline { polys: s.polys(), winding: matches!(s.kind, Kind::Text(_)) })
            .collect(),
    };
    let mut units = Vec::new();
    let mut pieces = Vec::new();
    for unit in design.units(&wanted) {
        let movable = unit.iter().all(|id| design.get(*id).is_some_and(|s| !s.locked)) && unit.iter().any(shown);
        let p = piece(&unit);
        if movable && p.bounds().is_some() {
            units.push(unit);
            pieces.push(p);
        }
    }
    let moving: Vec<u64> = units.iter().flatten().copied().collect();
    let rest: Vec<u64> = design.shapes.iter().map(|s| s.id).filter(|id| !moving.contains(id) && shown(id)).collect();
    let fixed = design.units(&rest).iter().map(|u| piece(u)).filter(|p| p.bounds().is_some()).collect();
    (units, pieces, fixed)
}

/// What a nest came to.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// Shapes and groups moved into place.
    pub placed: usize,
    /// Shapes and groups that didn't fit, left where they were.
    pub left_out: usize,
    /// How much of the material the shapes shown take after nesting, as `used` gives it.
    pub used: Option<(f64, f64)>,
}

/// How much of the material the shapes shown take: the width and length, from its top-left
/// corner, of the box round them.
pub fn used(design: &Design) -> Option<(f64, f64)> {
    let shown: Vec<u64> = design.shapes.iter().filter(|s| !s.hidden).map(|s| s.id).collect();
    design.bounds(&shown).map(|b| (b.x1.max(0.0), b.y1.max(0.0)))
}

impl Design {
    /// Nest the shapes `ids` (or every shape that isn't hidden or locked, when there are none)
    /// on the material, by the design's own nest settings. Groups move as one; the shapes left
    /// out are kept clear of.
    pub fn nest(&mut self, ids: &[u64]) -> Report {
        if super::pages::count(self) > 1 {
            return self.nest_pages(ids);
        }
        let (units, pieces, fixed) = pieces_of(self, ids);
        let options = Options::new(self.nest.spacing, self.nest.turns);
        let nesting = nest(&pieces, &fixed, (self.material.w, self.material.h), &options);
        let mut placed = 0;
        for (unit, place) in units.iter().zip(&nesting.places) {
            if let Some(p) = place {
                self.rotate_about(unit, p.from, p.turn);
                self.move_by(unit, p.to.0 - p.from.0, p.to.1 - p.from.1);
                placed += 1;
            }
        }
        Report { placed, left_out: units.len() - placed, used: used(self) }
    }

    /// [`Design::nest`] for a design printed over several pages: each page's shapes nested on
    /// that page.
    fn nest_pages(&mut self, ids: &[u64]) -> Report {
        let mut report = Report { placed: 0, left_out: 0, used: None };
        for k in super::pages::filled(self) {
            let Some(mut on) = super::pages::on_page(self, k) else { continue };
            let mine: Vec<u64> = ids.iter().copied().filter(|id| on.get(*id).is_some()).collect();
            if !ids.is_empty() && mine.is_empty() {
                continue;
            }
            let r = on.nest(&mine);
            (report.placed, report.left_out) = (report.placed + r.placed, report.left_out + r.left_out);
            let along = super::pages::offset(self, k);
            for s in on.shapes {
                if let Some(t) = self.get_mut(s.id) {
                    *t = Shape { x: s.x + along, ..s };
                }
            }
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::geom::{self, segment_distance};
    use crate::design::{Material, Shape};

    fn outline(path: &[geom::El], at: Point, turn: f64) -> Piece {
        let m = Affine::rotate(turn).then(&Affine::translate(at.0, at.1));
        Piece { outlines: vec![Outline { polys: geom::flatten(&geom::transform(path, &m), geom::TOLERANCE_MM), winding: false }] }
    }

    fn placed(p: &Piece, place: &Place) -> Vec<Poly> {
        let m = place.matrix();
        p.outlines.iter().flat_map(|o| o.polys.iter()).map(|q| Poly { pts: q.pts.iter().map(|&x| m.apply(x)).collect(), closed: q.closed }).collect()
    }

    fn crosses(a: Point, b: Point, c: Point, d: Point) -> bool {
        let side = |p: Point, q: Point, r: Point| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
        let (d1, d2, d3, d4) = (side(c, d, a), side(c, d, b), side(a, b, c), side(a, b, d));
        (d1 > 0.0) != (d2 > 0.0) && (d3 > 0.0) != (d4 > 0.0)
    }

    /// The gap between two placed pieces: 0 when they cross or one is inside the other.
    fn gap(a: &[Poly], b: &[Poly]) -> f64 {
        let segs = |ps: &[Poly]| -> Vec<(Point, Point)> {
            ps.iter()
                .flat_map(|p| p.cut_points().windows(2).filter_map(|w| if let [x, y] = w { Some((*x, *y)) } else { None }).collect::<Vec<_>>())
                .collect()
        };
        let (sa, sb) = (segs(a), segs(b));
        for &(p, q) in &sa {
            for &(r, s) in &sb {
                if crosses(p, q, r, s) {
                    return 0.0;
                }
            }
        }
        if a.iter().flat_map(|p| p.pts.first()).any(|&p| geom::inside(b, p)) || b.iter().flat_map(|p| p.pts.first()).any(|&p| geom::inside(a, p)) {
            return 0.0;
        }
        let one_way = |ps: &[Poly], segs: &[(Point, Point)]| {
            ps.iter()
                .flat_map(|p| p.pts.iter())
                .flat_map(|&p| segs.iter().map(move |&(r, s)| segment_distance(p, r, s)))
                .fold(f64::INFINITY, f64::min)
        };
        one_way(a, &sb).min(one_way(b, &sa))
    }

    /// Every piece placed is clear of the others by the spacing, and inside the material by it.
    fn check(pieces: &[Piece], fixed: &[Piece], material: (f64, f64), spacing: f64, n: &Nesting) {
        let mut all: Vec<Vec<Poly>> = fixed.iter().map(|f| f.outlines.iter().flat_map(|o| o.polys.clone()).collect()).collect();
        let first_moved = all.len();
        for (p, place) in pieces.iter().zip(&n.places) {
            if let Some(place) = place {
                all.push(placed(p, place));
            }
        }
        for (i, a) in all.iter().enumerate().skip(first_moved) {
            let b = Bounds::of_polys(a).unwrap();
            let tol = 1e-6;
            assert!(
                b.x0 >= spacing - tol && b.y0 >= spacing - tol && b.x1 <= material.0 - spacing + tol && b.y1 <= material.1 - spacing + tol,
                "piece {i} at {b:?} is off the material"
            );
            for (j, o) in all.iter().enumerate().filter(|(j, _)| *j != i) {
                let g = gap(a, o);
                assert!(g >= spacing - 1e-6, "pieces {i} and {j} are {g} mm apart");
            }
        }
    }

    fn mixed(n: usize) -> Vec<Piece> {
        (0..n)
            .map(|i| {
                let s = 18.0 + (i % 7) as f64 * 6.0;
                let path = match i % 6 {
                    0 => geom::rect(s, s * 0.6, 0.0),
                    1 => geom::ellipse(s, s * 0.8),
                    2 => geom::star(s, s, 5, 0.45),
                    3 => geom::heart(s, s * 0.9),
                    4 => geom::polygon(s, s * 0.87, 3),
                    _ => geom::polygon(s, s, 6),
                };
                outline(&path, (500.0 + i as f64, 40.0 * i as f64), 17.0 * i as f64)
            })
            .collect()
    }

    #[test]
    fn nested_pieces_never_overlap_and_keep_their_spacing() {
        for (turns, spacing) in [(Turns::None, 3.0), (Turns::Quarter, 2.0), (Turns::Eighth, 0.0)] {
            let pieces = mixed(24);
            let material = (304.8, 304.8);
            let n = nest(&pieces, &[], material, &Options::new(spacing, turns));
            assert!(n.places.iter().all(Option::is_some), "{turns:?}: everything fits");
            check(&pieces, &[], material, spacing, &n);
            for place in n.places.iter().flatten() {
                assert!(turns.angles().contains(&place.turn), "{turns:?} {place:?}");
            }
        }
    }

    #[test]
    fn nesting_beats_boxes() {
        // Right triangles pair up, each turned half round against the next, to fill squares:
        // packing their boxes would need twice the material.
        let tri = geom::parse_svg("M0 0 L60 0 L0 60 Z").unwrap();
        let pieces: Vec<Piece> = (0..16).map(|i| outline(&tri, (100.0 * i as f64, 0.0), 0.0)).collect();
        let material = (304.8, 609.6);
        let n = nest(&pieces, &[], material, &Options::new(1.0, Turns::Quarter));
        check(&pieces, &[], material, 1.0, &n);
        let used =
            n.places.iter().zip(&pieces).filter_map(|(p, piece)| Bounds::of_polys(&placed(piece, p.as_ref()?))).reduce(|a, b| a.union(&b)).unwrap();
        // Boxes: four 60 mm boxes across (with spacing), four rows deep: 4 × 61 = 244 mm.
        assert!(used.y1 < 150.0, "the triangles reach {} mm down", used.y1);
    }

    #[test]
    fn small_pieces_go_in_holes_and_round_what_stays_put() {
        let mut ring = geom::ellipse(180.0, 180.0);
        ring.extend(geom::ellipse(150.0, 150.0));
        let fixed = vec![outline(&ring, (100.0, 100.0), 0.0)];
        let pieces: Vec<Piece> = (0..3).map(|i| outline(&geom::rect(40.0, 40.0, 0.0), (300.0, 50.0 * i as f64), 0.0)).collect();
        // Only room for them inside the ring.
        let material = (200.0, 200.0);
        let n = nest(&pieces, &fixed, material, &Options::new(2.0, Turns::None));
        assert!(n.places.iter().all(Option::is_some), "{n:?}");
        check(&pieces, &fixed, material, 2.0, &n);
        for (p, place) in pieces.iter().zip(&n.places) {
            let c = Bounds::of_polys(&placed(p, place.as_ref().unwrap())).unwrap().center();
            assert!(geom::dist(c, (100.0, 100.0)) < 75.0, "{c:?} is in the hole");
        }
    }

    #[test]
    fn what_doesnt_fit_is_left_out() {
        let pieces = vec![outline(&geom::rect(250.0, 250.0, 0.0), (0.0, 0.0), 0.0), outline(&geom::rect(250.0, 250.0, 0.0), (0.0, 0.0), 0.0)];
        let n = nest(&pieces, &[], (304.8, 304.8), &Options::new(2.0, Turns::Quarter));
        assert_eq!(n.places.iter().filter(|p| p.is_some()).count(), 1);
        let tiny = nest(&pieces, &[], (1.0, 1.0), &Options::new(2.0, Turns::Quarter));
        assert!(tiny.places.iter().all(Option::is_none));
    }

    #[test]
    fn fifty_pieces_nest_quickly() {
        let pieces = mixed(50);
        let started = Instant::now();
        let material = (304.8, 609.6);
        let n = nest(&pieces, &[], material, &Options::new(2.0, Turns::Eighth));
        let took = started.elapsed();
        assert!(n.places.iter().all(Option::is_some));
        check(&pieces, &[], material, 2.0, &n);
        // Tests aren't built optimised, so they get more time than the app needs.
        assert!(took < Duration::from_secs(if cfg!(debug_assertions) { 20 } else { 2 }), "{took:?}");
    }

    #[test]
    fn a_design_nests_its_shapes_with_groups_as_one() {
        let mut d = Design { material: Material { w: 200.0, h: 300.0 }, ..Design::default() };
        let a = d.add(Shape::new(Kind::Rect { w: 30.0, h: 20.0, corner: 0.0 }, (500.0, 500.0)));
        let b = d.add(Shape::new(Kind::Ellipse { w: 10.0, h: 10.0 }, (520.0, 500.0)));
        d.group(&[a, b]);
        let star = d.add(Shape::new(crate::design::Basic::Star.kind(), (-100.0, 40.0)));
        let locked = d.add(Shape::new(Kind::Rect { w: 100.0, h: 100.0, corner: 0.0 }, (50.0, 50.0)));
        d.get_mut(locked).unwrap().locked = true;
        let hidden = d.add(Shape::new(Kind::Rect { w: 10.0, h: 10.0, corner: 0.0 }, (700.0, 700.0)));
        d.get_mut(hidden).unwrap().hidden = true;
        let gap = |d: &Design| (d.get(b).unwrap().x - d.get(a).unwrap().x, d.get(b).unwrap().y - d.get(a).unwrap().y);
        let before = gap(&d);
        let report = d.nest(&[]);
        assert_eq!((report.placed, report.left_out), (2, 0));
        let after = gap(&d);
        assert!((before.0.hypot(before.1) - after.0.hypot(after.1)).abs() < 1e-9, "the group keeps its shape");
        assert_eq!(d.get(locked).unwrap().x, 50.0, "locked shapes stay put");
        assert_eq!(d.get(hidden).unwrap().x, 700.0, "hidden shapes are left alone");
        let material = Bounds::new(0.0, 0.0, 200.0, 300.0);
        for id in [a, b, star] {
            assert!(material.contains_bounds(&d.get(id).unwrap().bounds().unwrap()), "{id} is on the material");
        }
        assert!(!d.bounds(&[star]).unwrap().intersects(&d.bounds(&[locked]).unwrap()), "kept clear of the locked square");
        assert!(report.used.is_some_and(|(w, h)| w <= 200.0 && h <= 300.0), "{report:?}");
        // Only the selection moves.
        let mut e = d.clone();
        e.get_mut(star).unwrap().x = 150.0;
        let unmoved = e.get(a).unwrap().clone();
        e.nest(&[star]);
        assert_eq!(e.get(a).unwrap(), &unmoved);
    }

    #[test]
    fn nest_settings_save_with_the_design() {
        let d = Design::default();
        let json = serde_json::to_string(&d).unwrap();
        assert!(!json.contains("nest"), "left out while they're the default: {json}");
        let d = Design { nest: Settings { spacing: 5.0, turns: Turns::Eighth }, ..Design::default() };
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains(r#""nest":{"spacing":5.0,"turns":"eighth"}"#), "{json}");
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back.nest, d.nest);
    }
}
