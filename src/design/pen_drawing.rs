//! Pictures drawn with the pen: a photo made into lines for a pen to draw, the picture's size
//! and where it is. **Hatching** lays straight lines in one to four directions, more of them
//! where the picture is darker. **Stippling** puts dots, closer together where it's darker,
//! each a small circle the pen goes round. **One line** goes through dots like those from
//! each to the nearest, then shortened where its path crosses itself, and is drawn without
//! lifting the pen. **Spiral** winds out from the middle in one line that wiggles more where
//! it's darker.
//!
//! How dark a place is comes from the picture's lightness, with what its background settings
//! take out left white. The pen's width sets how close lines and dots can be.

use serde::{Deserialize, Serialize};

use super::geom::{self, El, Point};
use super::picture::Picture;
use super::{Design, Kind, Op, Shape};

/// The pen's width to start with, in millimetres: a fine felt-tip.
pub const PEN_MM: f64 = 0.5;
/// The narrowest and widest pens.
pub const MIN_PEN_MM: f64 = 0.1;
pub const MAX_PEN_MM: f64 = 3.0;
/// The most dots, so a big picture finely stippled can't run away.
pub const MAX_DOTS: usize = 20_000;
/// The most points one line goes through: finding its way takes longer the more there are.
pub const MAX_LINE_POINTS: usize = 6_000;
/// The most pieces of hatching.
pub const MAX_PIECES: usize = 40_000;
/// The most points along a spiral.
const MAX_SPIRAL_POINTS: usize = 120_000;
/// The colour the drawing's shape is: the ink.
pub const INK: [u8; 3] = [24, 24, 28];
/// The directions hatching lines run in, in degrees anticlockwise from straight across, in
/// the order they're added as there are more.
const ANGLES: [f64; 4] = [45.0, 135.0, 0.0, 90.0];
/// Which of each four neighbouring hatching lines comes in first as it gets darker: every
/// fourth, then every second, then the rest.
const BAYER: [usize; 4] = [0, 2, 1, 3];

/// How the picture is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    #[default]
    Hatching,
    Stippling,
    OneLine,
    Spiral,
}

impl Style {
    pub const ALL: [Style; 4] = [Style::Hatching, Style::Stippling, Style::OneLine, Style::Spiral];

    pub fn label(self) -> &'static str {
        match self {
            Style::Hatching => "Hatching",
            Style::Stippling => "Dots",
            Style::OneLine => "One line",
            Style::Spiral => "Spiral",
        }
    }
}

/// How a picture is drawn with the pen.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub style: Style,
    /// For hatching: the directions lines run in, 1 to 4.
    pub directions: u8,
    /// 0–100: more draws closer lines and dots, following the picture more finely, and
    /// takes longer.
    pub detail: f64,
    /// The pen's width, in millimetres.
    pub pen: f64,
    /// 0–100: more draws the picture's middle tones darker; 50 leaves them as they are.
    pub dark: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self { style: Style::Hatching, directions: 2, detail: 50.0, pen: PEN_MM, dark: 50.0 }
    }
}

impl Settings {
    /// The pen's width, kept to the pens there are.
    fn pen(&self) -> f64 {
        self.pen.clamp(MIN_PEN_MM, MAX_PEN_MM)
    }

    /// From 1 (most detail) to 0.
    fn fine(&self) -> f64 {
        (self.detail / 100.0).clamp(0.0, 1.0)
    }

    /// How far apart hatching lines are where it's darkest: from just over the pen's width
    /// to four times it.
    pub fn line_spacing(&self) -> f64 {
        self.pen() * (1.2 + 2.8 * (1.0 - self.fine()))
    }

    /// How far apart dots are where it's darkest. Each dot is a circle the pen goes round,
    /// twice the pen's width across in ink.
    pub fn dot_spacing(&self) -> f64 {
        self.pen() * (2.1 + 3.0 * (1.0 - self.fine()))
    }

    /// How far apart the points one line goes through are where it's darkest.
    fn line_point_spacing(&self) -> f64 {
        self.pen() * (1.2 + 3.0 * (1.0 - self.fine()))
    }

    /// From one turn of the spiral to the next.
    fn turn_spacing(&self) -> f64 {
        self.pen() * (2.5 + 5.0 * (1.0 - self.fine()))
    }
}

/// How dark a picture is all over: 0 white (or taken out by its background settings) to 1
/// black, made darker or lighter as the settings say.
pub struct Tone {
    w: usize,
    h: usize,
    v: Vec<f32>,
    /// The picture's size in millimetres.
    pub size: (f64, f64),
}

impl Tone {
    pub fn of(p: &Picture, dark: f64) -> Option<Tone> {
        let img = p.small()?;
        let removed = p.small_removed(&img);
        let (w, h) = (img.width() as usize, img.height() as usize);
        // Above 50 the middle tones darken, below they lighten; black and white stay.
        let gamma = 2f64.powf((50.0 - dark.clamp(0.0, 100.0)) / 35.0);
        let v = img
            .pixels()
            .enumerate()
            .map(|(i, px)| {
                let [r, g, b, a] = px.0;
                if removed.get(i).copied().unwrap_or(false) || a == 0 {
                    return 0.0;
                }
                let light = (0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b)) / 255.0;
                // Partly see-through is lighter: it's over white paper.
                let tone = (1.0 - light) * f64::from(a) / 255.0;
                tone.clamp(0.0, 1.0).powf(gamma) as f32
            })
            .collect();
        Some(Tone { w, h, v, size: (p.w, p.h) })
    }

    /// A tone from values row by row, `w` across, for a picture `size` millimetres.
    pub fn from_values(w: usize, h: usize, v: Vec<f32>, size: (f64, f64)) -> Tone {
        Tone { w, h, v, size }
    }

    fn px(&self, x: isize, y: isize) -> f64 {
        let (x, y) = (x.clamp(0, self.w as isize - 1) as usize, y.clamp(0, self.h as isize - 1) as usize);
        self.v.get(y * self.w + x).copied().map_or(0.0, f64::from)
    }

    /// How dark it is at `(x, y)` millimetres from the picture's top-left corner: 0 outside it.
    pub fn at(&self, (x, y): Point) -> f64 {
        let (wm, hm) = self.size;
        if self.w == 0 || self.h == 0 || !(0.0..=wm).contains(&x) || !(0.0..=hm).contains(&y) {
            return 0.0;
        }
        let fx = x / wm * self.w as f64 - 0.5;
        let fy = y / hm * self.h as f64 - 0.5;
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let (x0, y0) = (x0 as isize, y0 as isize);
        let top = self.px(x0, y0) * (1.0 - tx) + self.px(x0 + 1, y0) * tx;
        let bottom = self.px(x0, y0 + 1) * (1.0 - tx) + self.px(x0 + 1, y0 + 1) * tx;
        top * (1.0 - ty) + bottom * ty
    }

    /// The average over a square `size` across round `p`, from a few points in it.
    fn around(&self, p: Point, size: f64) -> f64 {
        let q = size / 4.0;
        [(-q, -q), (q, -q), (-q, q), (q, q)].iter().map(|(dx, dy)| self.at((p.0 + dx, p.1 + dy))).sum::<f64>() / 4.0
    }
}

/// The pen lines for a picture, in millimetres from its middle.
#[derive(Debug, Default)]
pub struct Drawing {
    pub d: Vec<El>,
    /// How many times the pen goes down, and how far it draws, in millimetres.
    pub pieces: usize,
    pub length: f64,
    /// Some was left out to keep within the most there can be.
    pub capped: bool,
}

impl Drawing {
    fn add(&mut self, pts: &[Point], closed: bool, middle: Point) {
        let Some((&first, rest)) = pts.split_first() else { return };
        let at = |p: Point| (p.0 - middle.0, p.1 - middle.1);
        self.d.push(El::Move(at(first)));
        let mut last = first;
        for &p in rest {
            self.d.push(El::Line(at(p)));
            self.length += geom::dist(last, p);
            last = p;
        }
        if closed {
            self.d.push(El::Close);
            self.length += geom::dist(last, first);
        }
        self.pieces += 1;
    }
}

/// Draw the picture as the settings say.
pub fn draw(p: &Picture, s: &Settings) -> Drawing {
    match Tone::of(p, s.dark) {
        Some(tone) => draw_tone(&tone, s),
        None => Drawing::default(),
    }
}

/// Draw a tone as the settings say.
pub fn draw_tone(tone: &Tone, s: &Settings) -> Drawing {
    match s.style {
        Style::Hatching => hatching(tone, s),
        Style::Stippling => stippling(tone, s),
        Style::OneLine => one_line(tone, s),
        Style::Spiral => spiral(tone, s),
    }
}

fn middle(tone: &Tone) -> Point {
    (tone.size.0 / 2.0, tone.size.1 / 2.0)
}

// ---- Hatching ----

fn hatching(tone: &Tone, s: &Settings) -> Drawing {
    let (w, h) = tone.size;
    let n = usize::from(s.directions.clamp(1, 4));
    let spacing = s.line_spacing();
    let pen = s.pen();
    let step = (pen / 2.0).max(0.05);
    let mut out = Drawing::default();
    let c = middle(tone);
    let reach = w.hypot(h) / 2.0;
    let lines = (reach / spacing).ceil() as i64;
    for (j, angle) in ANGLES.iter().take(n).enumerate() {
        let a = angle.to_radians();
        // Along the line, and across from one line to the next; y runs down the mat.
        let (along, across) = ((a.cos(), -a.sin()), (a.sin(), a.cos()));
        let mut forward = true;
        for i in -lines..=lines {
            // Each fourth line's place among its neighbours says how dark it has to be for it.
            let b = BAYER.get(i.rem_euclid(4) as usize).copied().unwrap_or(0);
            let needs = (j * 4 + b) as f64 / (4 * n) as f64 + 0.5 / (4 * n) as f64;
            let o = i as f64 * spacing;
            let base = (c.0 + across.0 * o, c.1 + across.1 * o);
            let Some((t0, t1)) = clip_line(base, along, (w, h)) else { continue };
            let mut runs = runs_along(tone, base, along, (t0, t1), step, needs, pen);
            if !forward {
                runs.reverse();
                for r in &mut runs {
                    *r = (r.1, r.0);
                }
            }
            if !runs.is_empty() {
                forward = !forward;
            }
            for (a0, a1) in runs {
                if out.pieces >= MAX_PIECES {
                    out.capped = true;
                    return out;
                }
                out.add(&[(base.0 + along.0 * a0, base.1 + along.1 * a0), (base.0 + along.0 * a1, base.1 + along.1 * a1)], false, c);
            }
        }
    }
    out
}

/// Where the line through `base` along `dir` is inside the picture, as distances along it.
fn clip_line(base: Point, dir: Point, (w, h): (f64, f64)) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
    for (p, d, max) in [(base.0, dir.0, w), (base.1, dir.1, h)] {
        if d.abs() < 1e-12 {
            if !(0.0..=max).contains(&p) {
                return None;
            }
        } else {
            let (a, b) = ((0.0 - p) / d, (max - p) / d);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
    }
    (t1 - t0 > 1e-9).then_some((t0, t1))
}

/// The stretches along a line dark enough for it, joined across gaps narrower than the pen
/// and without the ones shorter than it.
fn runs_along(tone: &Tone, base: Point, dir: Point, (t0, t1): (f64, f64), step: f64, needs: f64, pen: f64) -> Vec<(f64, f64)> {
    let mut runs: Vec<(f64, f64)> = Vec::new();
    let mut start = None;
    let samples = ((t1 - t0) / step).ceil().max(1.0) as usize;
    for k in 0..=samples {
        let t = (t0 + k as f64 * step).min(t1);
        let dark = tone.at((base.0 + dir.0 * t, base.1 + dir.1 * t)) >= needs;
        match (dark, start) {
            (true, None) => start = Some(t),
            (false, Some(s)) => {
                runs.push((s, t));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        runs.push((s, t1));
    }
    let mut joined: Vec<(f64, f64)> = Vec::new();
    for r in runs {
        match joined.last_mut() {
            Some(last) if r.0 - last.1 < pen => last.1 = r.1,
            _ => joined.push(r),
        }
    }
    joined.retain(|r| r.1 - r.0 >= pen);
    joined
}

// ---- Dots ----

/// A number from 0 to 1 that looks random but is the same every time for the same cell.
fn noise(x: i64, y: i64, salt: u64) -> f64 {
    let mut v = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ salt;
    v ^= v >> 31;
    v = v.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    v ^= v >> 29;
    (v >> 11) as f64 / (1u64 << 53) as f64
}

/// Points placed more closely where it's darker: one to a square `cell` across where it's
/// black, and the dark carried on to the squares round about where there isn't one (error
/// diffusion), so they follow its tone. Each is shifted a little, so they don't line up.
fn points(tone: &Tone, cell: f64, max: usize) -> (Vec<Point>, bool) {
    let (w, h) = tone.size;
    // Fewer, further apart, when there would be too many.
    let mut cell = cell.max(0.05);
    let expected = |cell: f64| -> f64 {
        let (cols, rows) = ((w / cell).ceil() as usize, (h / cell).ceil() as usize);
        let mut sum = 0.0;
        let k = (cols * rows / 4000).max(1);
        for i in (0..cols * rows).step_by(k) {
            sum += tone.at((((i % cols) as f64 + 0.5) * cell, ((i / cols) as f64 + 0.5) * cell));
        }
        sum * k as f64
    };
    let mut capped = false;
    let e = expected(cell);
    if e > max as f64 {
        cell *= (e / max as f64).sqrt() * 1.02;
        capped = true;
    }
    let (cols, rows) = ((w / cell).ceil().max(1.0) as usize, (h / cell).ceil().max(1.0) as usize);
    let mut err = vec![0.0f64; cols * (rows + 1) + 2];
    let mut out = Vec::new();
    for y in 0..rows {
        let left_to_right = y % 2 == 0;
        for k in 0..cols {
            let x = if left_to_right { k } else { cols - 1 - k };
            let centre = ((x as f64 + 0.5) * cell, (y as f64 + 0.5) * cell);
            let here = y * cols + x;
            let v = tone.around(centre, cell) + err.get(here).copied().unwrap_or(0.0);
            let on = v >= 0.5;
            let e = if on { v - 1.0 } else { v };
            if on && out.len() < max {
                let jx = (noise(x as i64, y as i64, 1) - 0.5) * cell * 0.5;
                let jy = (noise(x as i64, y as i64, 2) - 0.5) * cell * 0.5;
                out.push(((centre.0 + jx).clamp(0.0, w), (centre.1 + jy).clamp(0.0, h)));
            } else if on {
                capped = true;
            }
            // Floyd and Steinberg's shares: ahead, and on the next row behind, below and
            // ahead, the way the row runs.
            let ahead = |d: isize| -> Option<usize> {
                let nx = if left_to_right { x as isize + d } else { x as isize - d };
                (0..cols as isize).contains(&nx).then_some(nx as usize)
            };
            for (dx, dy, share) in [(1, 0, 7.0), (-1, 1, 3.0), (0, 1, 5.0), (1, 1, 1.0)] {
                if let Some(nx) = ahead(dx)
                    && let Some(cell) = err.get_mut((y + dy) * cols + nx)
                {
                    *cell += e * share / 16.0;
                }
            }
        }
    }
    (out, capped)
}

/// The points in the order that goes from each to the nearest one left, from the top-left.
pub fn nearest_order(pts: &[Point]) -> Vec<usize> {
    let n = pts.len();
    if n == 0 {
        return Vec::new();
    }
    let b = geom::Bounds::of_points(pts).unwrap_or_else(|| geom::Bounds::new(0.0, 0.0, 1.0, 1.0));
    let size = ((b.w() * b.h()) / n as f64 * 4.0).sqrt().max(1e-3);
    let grid = Grid::new(pts, size);
    let mut left: Vec<Vec<usize>> = grid.cells.clone();
    let mut done = vec![false; n];
    let mut order = Vec::with_capacity(n);
    let start = (0..n).min_by(|&a, &c| {
        let key = |i: usize| pts.get(i).map_or(0.0, |p| p.0 + p.1);
        key(a).total_cmp(&key(c))
    });
    let mut at = start.unwrap_or(0);
    loop {
        order.push(at);
        if let Some(d) = done.get_mut(at) {
            *d = true;
        }
        if let Some(cell) = left.get_mut(grid.cell_of(pts.get(at).copied().unwrap_or_default())) {
            cell.retain(|&i| i != at);
        }
        if order.len() == n {
            break;
        }
        let p = pts.get(at).copied().unwrap_or_default();
        let Some(next) = grid.nearest(&left, pts, p, &done) else { break };
        at = next;
    }
    order
}

/// Points sorted into squares, to find those near a place quickly.
struct Grid {
    x0: f64,
    y0: f64,
    size: f64,
    cols: usize,
    rows: usize,
    cells: Vec<Vec<usize>>,
}

impl Grid {
    fn new(pts: &[Point], size: f64) -> Grid {
        let b = geom::Bounds::of_points(pts).unwrap_or_else(|| geom::Bounds::new(0.0, 0.0, 1.0, 1.0));
        let cols = ((b.w() / size).floor() as usize + 1).min(4096);
        let rows = ((b.h() / size).floor() as usize + 1).min(4096);
        let size = size.max(b.w() / cols as f64).max(b.h() / rows as f64);
        let mut g = Grid { x0: b.x0, y0: b.y0, size, cols, rows, cells: vec![Vec::new(); cols * rows] };
        for (i, p) in pts.iter().enumerate() {
            let c = g.cell_of(*p);
            if let Some(cell) = g.cells.get_mut(c) {
                cell.push(i);
            }
        }
        g
    }

    fn col_row(&self, p: Point) -> (usize, usize) {
        let cx = ((p.0 - self.x0) / self.size).floor().clamp(0.0, (self.cols - 1) as f64) as usize;
        let cy = ((p.1 - self.y0) / self.size).floor().clamp(0.0, (self.rows - 1) as f64) as usize;
        (cx, cy)
    }

    fn cell_of(&self, p: Point) -> usize {
        let (cx, cy) = self.col_row(p);
        cy * self.cols + cx
    }

    /// The nearest point among `cells` not yet `done`, looking in rings of squares out from
    /// `p` until one can't hold anything nearer.
    fn nearest(&self, cells: &[Vec<usize>], pts: &[Point], p: Point, done: &[bool]) -> Option<usize> {
        let (cx, cy) = self.col_row(p);
        let mut best: Option<(f64, usize)> = None;
        let most = self.cols.max(self.rows);
        for ring in 0..=most {
            if let Some((d, _)) = best
                && (ring as f64 - 1.0) * self.size > d
            {
                break;
            }
            let r = ring as isize;
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    let (x, y) = (cx as isize + dx, cy as isize + dy);
                    if x < 0 || y < 0 || x >= self.cols as isize || y >= self.rows as isize {
                        continue;
                    }
                    for &i in cells.get(y as usize * self.cols + x as usize).map(Vec::as_slice).unwrap_or_default() {
                        if done.get(i).copied().unwrap_or(true) {
                            continue;
                        }
                        let d = geom::dist(p, pts.get(i).copied().unwrap_or_default());
                        if best.is_none_or(|(b, _)| d < b) {
                            best = Some((d, i));
                        }
                    }
                }
            }
        }
        best.map(|(_, i)| i)
    }

    /// The `k` points nearest each point, for shortening a path.
    fn neighbours(&self, pts: &[Point], k: usize) -> Vec<Vec<usize>> {
        pts.iter()
            .enumerate()
            .map(|(i, &p)| {
                let (cx, cy) = self.col_row(p);
                let mut near: Vec<(f64, usize)> = Vec::new();
                for ring in 0..3isize {
                    for dy in -ring..=ring {
                        for dx in -ring..=ring {
                            if dx.abs() != ring && dy.abs() != ring {
                                continue;
                            }
                            let (x, y) = (cx as isize + dx, cy as isize + dy);
                            if x < 0 || y < 0 || x >= self.cols as isize || y >= self.rows as isize {
                                continue;
                            }
                            for &j in self.cells.get(y as usize * self.cols + x as usize).map(Vec::as_slice).unwrap_or_default() {
                                if j != i {
                                    near.push((geom::dist(p, pts.get(j).copied().unwrap_or_default()), j));
                                }
                            }
                        }
                    }
                    if near.len() >= k {
                        break;
                    }
                }
                near.sort_by(|a, b| a.0.total_cmp(&b.0));
                near.into_iter().take(k).map(|(_, j)| j).collect()
            })
            .collect()
    }
}

/// A dot: a small circle round `p` for the pen to go round, `pen` across, so the ink is a
/// solid dot twice the pen's width.
fn dot(p: Point, pen: f64) -> Vec<Point> {
    let r = pen / 2.0;
    (0..8).map(|k| f64::from(k) * std::f64::consts::FRAC_PI_4).map(|a| (p.0 + r * a.cos(), p.1 + r * a.sin())).collect()
}

fn stippling(tone: &Tone, s: &Settings) -> Drawing {
    let (pts, capped) = points(tone, s.dot_spacing(), MAX_DOTS);
    let mut out = Drawing { capped, ..Drawing::default() };
    let c = middle(tone);
    for i in nearest_order(&pts) {
        if let Some(&p) = pts.get(i) {
            out.add(&dot(p, s.pen()), true, c);
        }
    }
    out
}

// ---- One line ----

/// Shorten an open path through `pts` (in `order`) by turning round any stretch of it where
/// that makes it shorter (2-opt), looking only at each point's nearest neighbours, until
/// nothing more helps or it's been round `passes` times.
pub fn shorten(pts: &[Point], order: &mut [usize], passes: usize) {
    let n = order.len();
    if n < 4 {
        return;
    }
    let grid = Grid::new(pts, {
        let b = geom::Bounds::of_points(pts).unwrap_or_else(|| geom::Bounds::new(0.0, 0.0, 1.0, 1.0));
        ((b.w() * b.h()) / n as f64 * 3.0).sqrt().max(1e-3)
    });
    let near = grid.neighbours(pts, 8);
    let mut pos = vec![0usize; pts.len()];
    for (i, &c) in order.iter().enumerate() {
        if let Some(p) = pos.get_mut(c) {
            *p = i;
        }
    }
    let pt = |c: usize| pts.get(c).copied().unwrap_or_default();
    let d = |a: usize, b: usize| geom::dist(pt(a), pt(b));
    for _ in 0..passes {
        let mut better = false;
        for i in 0..n - 1 {
            let (Some(&a), Some(&b)) = (order.get(i), order.get(i + 1)) else { continue };
            for &c in near.get(a).map(Vec::as_slice).unwrap_or_default() {
                let j = pos.get(c).copied().unwrap_or(0);
                // a … b … c e: a to c and b to e instead of a to b and c to e, turning b … c
                // round. At the path's end there's no e.
                let (from, to, gain) = if j > i + 1 {
                    let e = order.get(j + 1).copied();
                    let gain = d(a, b) - d(a, c) + e.map_or(0.0, |e| d(c, e) - d(b, e));
                    (i + 1, j, gain)
                } else if j + 1 < i {
                    // c f … a b: c to a and f to b instead, turning f … a round.
                    let Some(&f) = order.get(j + 1) else { continue };
                    let gain = d(c, f) - d(c, a) + if i + 1 < n { d(a, b) - d(f, b) } else { 0.0 };
                    (j + 1, i, gain)
                } else {
                    continue;
                };
                if gain > 1e-9 {
                    if let Some(stretch) = order.get_mut(from..=to) {
                        stretch.reverse();
                        for (k, &city) in stretch.iter().enumerate() {
                            if let Some(p) = pos.get_mut(city) {
                                *p = from + k;
                            }
                        }
                    }
                    better = true;
                    break;
                }
            }
        }
        if !better {
            break;
        }
    }
}

fn one_line(tone: &Tone, s: &Settings) -> Drawing {
    let (pts, capped) = points(tone, s.line_point_spacing(), MAX_LINE_POINTS);
    let mut order = nearest_order(&pts);
    shorten(&pts, &mut order, 40);
    let path: Vec<Point> = order.iter().filter_map(|&i| pts.get(i).copied()).collect();
    let mut out = Drawing { capped, ..Drawing::default() };
    if path.len() >= 2 {
        out.add(&path, false, middle(tone));
    }
    out
}

// ---- Spiral ----

fn spiral(tone: &Tone, s: &Settings) -> Drawing {
    let (w, h) = tone.size;
    let c = middle(tone);
    let pen = s.pen();
    let mut pitch = s.turn_spacing();
    let radius = w.min(h) / 2.0;
    // The wiggle: up and down across the line, a little more than twice the pen's width from
    // one wave to the next, so where it's black the waves touch.
    let mut wave = pen * 2.2;
    let mut capped = false;
    let length = std::f64::consts::PI * radius * radius / pitch;
    let wanted = length / (wave / 8.0);
    if wanted > MAX_SPIRAL_POINTS as f64 {
        let k = (wanted / MAX_SPIRAL_POINTS as f64).sqrt();
        (pitch, wave) = (pitch * k, wave * k);
        capped = true;
    }
    let step = wave / 8.0;
    let most = pitch * 0.45;
    let mut pts = Vec::new();
    let (mut angle, mut along) = (0.0f64, 0.0f64);
    loop {
        let r = pitch * angle / std::f64::consts::TAU;
        if r > radius {
            break;
        }
        let (cos, sin) = (angle.cos(), angle.sin());
        let base = (c.0 + r * cos, c.1 + r * sin);
        let lift = most * tone.at(base) * (along / wave * std::f64::consts::TAU).sin();
        pts.push((base.0 + lift * cos, base.1 + lift * sin));
        angle += step / r.max(pitch);
        along += step;
    }
    let mut out = Drawing { capped, ..Drawing::default() };
    if pts.len() >= 2 {
        out.add(&pts, false, c);
    }
    out
}

impl Design {
    /// Draw picture `id` with the pen: a shape of pen lines over it, the same size and turned
    /// the same way, named for it. The picture is hidden, so it isn't printed under its
    /// drawing. Returns the new shape's id, or None when there's nothing dark enough to
    /// draw.
    pub fn pen_drawing(&mut self, id: u64, s: &Settings) -> Option<u64> {
        let pic = self.get(id)?.clone();
        let Kind::Image(p) = &pic.kind else { return None };
        let drawn = draw(p, s);
        if drawn.d.is_empty() {
            return None;
        }
        let (d, c) = geom::centred(&drawn.d);
        // The lines are in millimetres from the picture's middle, before it's stretched.
        let (x, y) = pic.matrix().apply(c);
        let name = format!("{} pen drawing", super::base_name(&pic.name));
        let shape = Shape { name, rotation: pic.rotation, sx: pic.sx, sy: pic.sy, op: Op::Draw, colour: INK, ..Shape::new(Kind::Path { d }, (x, y)) };
        let new = self.add(shape);
        if let Some(p) = self.get_mut(id) {
            p.hidden = true;
        }
        Some(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::picture::tests::png;

    /// A tone `w` × `h` millimetres, a value a millimetre, from a function of where.
    fn tone(w: usize, h: usize, f: impl Fn(f64, f64) -> f64) -> Tone {
        let v = (0..w * h).map(|i| f((i % w) as f64 + 0.5, (i / w) as f64 + 0.5) as f32).collect();
        Tone::from_values(w, h, v, (w as f64, h as f64))
    }

    /// The pieces of a drawing, flattened, in millimetres from its top-left corner.
    fn pieces(d: &Drawing, size: (f64, f64)) -> Vec<geom::Poly> {
        let mut polys = geom::flatten(&d.d, 0.01);
        for p in &mut polys {
            for q in &mut p.pts {
                *q = (q.0 + size.0 / 2.0, q.1 + size.1 / 2.0);
            }
        }
        polys
    }

    /// How much is drawn in each band from left to right, `bands` of them.
    fn ink_by_band(polys: &[geom::Poly], w: f64, bands: usize, by_count: bool) -> Vec<f64> {
        let mut out = vec![0.0; bands];
        for p in polys {
            if by_count {
                let x = p.pts.iter().map(|q| q.0).sum::<f64>() / p.pts.len() as f64;
                if let Some(b) = out.get_mut(((x / w * bands as f64) as usize).min(bands - 1)) {
                    *b += 1.0;
                }
            } else {
                for s in p.pts.windows(2) {
                    let [a, b] = s else { continue };
                    let x = (a.0 + b.0) / 2.0;
                    if let Some(o) = out.get_mut(((x / w * bands as f64) as usize).min(bands - 1)) {
                        *o += geom::dist(*a, *b);
                    }
                }
            }
        }
        out
    }

    /// White on the left to black on the right.
    fn ramp() -> Tone {
        tone(100, 40, |x, _| x / 100.0)
    }

    fn rising(v: &[f64]) -> bool {
        v.windows(2).all(|w| w[1] > w[0])
    }

    #[test]
    fn hatching_has_more_lines_where_its_darker() {
        for directions in 1..=4 {
            let s = Settings { style: Style::Hatching, directions, ..Settings::default() };
            let d = draw_tone(&ramp(), &s);
            let ink = ink_by_band(&pieces(&d, (100.0, 40.0)), 100.0, 5, false);
            assert!(rising(&ink), "{directions} directions: {ink:?}");
            assert!(ink[0] < ink[4] * 0.2, "nearly nothing where it's nearly white: {ink:?}");
            assert!(d.pieces > 10 && d.d.iter().all(|e| !matches!(e, El::Close)));
        }
        // More directions draw more where it's black.
        let black = tone(40, 40, |_, _| 1.0);
        let len = |n| draw_tone(&black, &Settings { directions: n, ..Settings::default() }).length;
        assert!(len(1) < len(2) && len(2) < len(3) && len(3) < len(4));
        // Each set of lines is spaced as the settings say: 1.2 to 4 pens.
        let one = draw_tone(&black, &Settings { directions: 1, detail: 100.0, ..Settings::default() });
        let expected = 40.0 * 40.0 / (0.5 * 1.2);
        assert!((one.length - expected).abs() / expected < 0.05, "{} {expected}", one.length);
    }

    #[test]
    fn dots_are_closer_where_its_darker_and_each_is_a_small_circle() {
        let s = Settings { style: Style::Stippling, ..Settings::default() };
        let d = draw_tone(&ramp(), &s);
        let polys = pieces(&d, (100.0, 40.0));
        let count = ink_by_band(&polys, 100.0, 5, true);
        assert!(rising(&count), "{count:?}");
        // Dots follow the tone: about one to a spacing's square where it's black, half that
        // at mid-grey.
        let area = 20.0 * 40.0 / s.dot_spacing().powi(2);
        assert!((count[4] / area - 0.9).abs() < 0.12, "{} of {area}", count[4]);
        assert!((count[2] / area - 0.5).abs() < 0.1, "{} of {area}", count[2]);
        for p in &polys {
            assert!(p.closed);
            let b = geom::Bounds::of_points(&p.pts).unwrap();
            assert!((b.w() - s.pen).abs() < 0.01, "a circle the pen's width across: {b:?}");
        }
        assert_eq!(d.pieces, polys.len());
        // Nearest first: the pen travels far less than through them in any old order.
        let centres: Vec<Point> = polys.iter().map(|p| geom::Bounds::of_points(&p.pts).unwrap().center()).collect();
        let travel: f64 = centres.windows(2).map(|w| geom::dist(w[0], w[1])).sum();
        assert!(travel < centres.len() as f64 * s.dot_spacing() * 2.0, "{travel} for {}", centres.len());
    }

    #[test]
    fn one_line_is_one_path_and_denser_where_its_darker() {
        let s = Settings { style: Style::OneLine, ..Settings::default() };
        let d = draw_tone(&ramp(), &s);
        assert_eq!(d.pieces, 1);
        assert_eq!(d.d.iter().filter(|e| matches!(e, El::Move(_))).count(), 1, "one line, the pen never lifted");
        let polys = pieces(&d, (100.0, 40.0));
        assert_eq!(polys.len(), 1);
        let ink = ink_by_band(&polys, 100.0, 5, false);
        assert!(ink[4] > ink[2] && ink[2] > ink[0], "{ink:?}");
        // Shortened: never longer than going from each point to the nearest.
        let (pts, _) = points(&ramp(), s.line_point_spacing(), MAX_LINE_POINTS);
        let order = nearest_order(&pts);
        let length = |o: &[usize]| o.windows(2).map(|w| geom::dist(pts[w[0]], pts[w[1]])).sum::<f64>();
        let mut shorter = order.clone();
        shorten(&pts, &mut shorter, 40);
        assert!(length(&shorter) < length(&order), "{} {}", length(&shorter), length(&order));
        let mut sorted = shorter.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..pts.len()).collect::<Vec<_>>(), "every point, once");
        assert!((d.length - length(&shorter)).abs() < 1e-6);
    }

    #[test]
    fn a_crossing_is_taken_out() {
        // Corners of a square, in the order that crosses it: shortened, it goes round.
        let pts = [(0.0, 0.0), (10.0, 10.0), (10.0, 0.0), (0.0, 10.0), (0.0, 20.0)];
        let mut order = vec![0, 1, 2, 3, 4];
        shorten(&pts, &mut order, 10);
        let length: f64 = order.windows(2).map(|w| geom::dist(pts[w[0]], pts[w[1]])).sum();
        assert!((length - 40.0).abs() < 1e-9, "{order:?} {length}");
    }

    #[test]
    fn a_spiral_is_one_line_wiggling_more_where_its_darker() {
        let s = Settings { style: Style::Spiral, ..Settings::default() };
        let d = draw_tone(&tone(60, 60, |x, _| if x > 30.0 { 1.0 } else { 0.0 }), &s);
        assert_eq!(d.pieces, 1);
        assert_eq!(d.d.iter().filter(|e| matches!(e, El::Move(_))).count(), 1);
        let polys = pieces(&d, (60.0, 60.0));
        let ink = ink_by_band(&polys, 60.0, 2, false);
        assert!(ink[1] > ink[0] * 1.5, "the dark half has more line in it: {ink:?}");
        // It stays in the circle that fits the picture.
        assert!(polys[0].pts.iter().all(|p| geom::dist(*p, (30.0, 30.0)) <= 30.0 + s.turn_spacing() * 0.5));
    }

    #[test]
    fn darker_settings_draw_more_and_white_draws_nothing() {
        let img = image::RgbaImage::from_pixel(60, 60, image::Rgba([150, 150, 150, 255]));
        let mut p = Picture::from_bytes(png(&img, None)).unwrap();
        (p.w, p.h) = (30.0, 30.0);
        let dots = |dark| draw(&p, &Settings { style: Style::Stippling, dark, ..Settings::default() }).pieces;
        assert!(dots(20.0) < dots(50.0) && dots(50.0) < dots(80.0), "{} {} {}", dots(20.0), dots(50.0), dots(80.0));
        let white = tone(40, 40, |_, _| 0.0);
        for style in Style::ALL {
            let d = draw_tone(&white, &Settings { style, ..Settings::default() });
            if style == Style::Spiral {
                assert_eq!(d.pieces, 1, "a plain spiral");
            } else {
                assert!(d.d.is_empty(), "{style:?}");
            }
        }
    }

    #[test]
    fn a_picture_is_drawn_over_itself_and_hidden() {
        // A picture 40 × 20 mm, its right half black, turned and stretched on the mat.
        let img = image::RgbaImage::from_fn(80, 40, |x, _| image::Rgba(if x >= 40 { [0, 0, 0, 255] } else { [255, 255, 255, 255] }));
        let mut p = Picture::from_bytes(png(&img, None)).unwrap();
        (p.w, p.h) = (40.0, 20.0);
        let mut d = Design::default();
        let pic = d.add(Shape { x: 100.0, y: 80.0, rotation: 90.0, name: "Cat".into(), ..super::super::picture::shape(p, "Cat") });
        // Darker or lighter as asked.
        let Kind::Image(p) = &d.get(pic).unwrap().kind else { panic!() };
        let grey = |dark| Tone::of(p, dark).unwrap().at((30.0, 10.0));
        assert!((grey(50.0) - 1.0).abs() < 1e-6 && Tone::of(p, 80.0).unwrap().at((10.0, 10.0)) < 1e-6);
        let made = d.pen_drawing(pic, &Settings::default()).unwrap();
        let s = d.get(made).unwrap();
        assert_eq!((s.op, s.colour, s.name.as_str()), (Op::Draw, INK, "Cat pen drawing"));
        assert!(d.get(pic).unwrap().hidden);
        // Over the black half: turned a quarter clockwise, that's the bottom half.
        let b = s.bounds().unwrap();
        let pb = d.get(pic).unwrap().bounds().unwrap();
        assert!((b.x0 - pb.x0).abs() < 0.6 && (b.x1 - pb.x1).abs() < 0.6, "{b:?} {pb:?}");
        assert!((b.y0 - 80.0).abs() < 0.6 && (b.y1 - pb.y1).abs() < 0.6, "{b:?} {pb:?}");
        // A white picture has nothing to draw.
        let blank = image::RgbaImage::from_pixel(10, 10, image::Rgba([255, 255, 255, 255]));
        let white = d.add(super::super::picture::shape(Picture::from_bytes(png(&blank, None)).unwrap(), "Blank"));
        assert!(d.pen_drawing(white, &Settings::default()).is_none());
        assert!(!d.get(white).unwrap().hidden);
    }
}
