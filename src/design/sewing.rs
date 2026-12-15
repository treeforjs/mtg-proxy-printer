//! Sewing: a seam allowance round a pattern piece, for cutting fabric, with notches to match
//! the pieces up by, a grain line and a mirrored second piece; and quilt blocks, each of their
//! pieces cut with the allowance round it, so the block sews up to the size it's made at.
//!
//! The shape chosen is the sewing line, the size the piece comes out sewn; the outline cut is
//! the allowance out from it, its corners drawn out to a point (the sharpest squared off at the
//! allowance), as quilters cut them: a half-square triangle cut this way is all but the
//! square ⅞ in bigger, cut across, of the usual rule.

use std::f64::consts::FRAC_1_SQRT_2;

use serde::{Deserialize, Serialize};

use super::boolean::{self, Area};
use super::geom::{self, Bounds, El, Point, Poly};
use super::offset::{self, Corners};
use super::render::fold_colour;
use super::{Design, Kind, MM_PER_INCH, Op, Shape, length_text};

/// The usual seam allowances: a quarter inch for quilting, 3/8 in, 5/8 in for dressmaking in
/// inches, and 15 mm for patterns in centimetres.
pub const ALLOWANCES: [(f64, &str); 4] =
    [(MM_PER_INCH / 4.0, "1/4 in"), (MM_PER_INCH * 3.0 / 8.0, "3/8 in"), (MM_PER_INCH * 5.0 / 8.0, "5/8 in"), (15.0, "15 mm")];

/// The narrowest and widest seam allowance, in millimetres.
pub const ALLOWANCE_RANGE: (f64, f64) = (1.0, 50.0);

/// How far a mirrored piece is from the one it mirrors, in millimetres.
const MIRROR_GAP_MM: f64 = 10.0;
/// The room between quilt pieces laid out to cut.
const PIECE_GAP_MM: f64 = 4.0;
/// How long a side has to be, at the least, for a notch in its middle.
const SIDE_MM: f64 = 20.0;

/// A notch: a small V cut into the allowance, or a slit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Notch {
    None,
    #[default]
    V,
    Slit,
}

impl Notch {
    pub const ALL: [Notch; 3] = [Notch::None, Notch::V, Notch::Slit];

    pub fn label(self) -> &'static str {
        match self {
            Notch::None => "None",
            Notch::V => "V",
            Notch::Slit => "Slit",
        }
    }
}

/// Which way the grain line runs: up and down the mat (the fabric laid with its lengthwise
/// grain, along the selvage, that way), or across it at 45°.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Grain {
    None,
    #[default]
    Lengthwise,
    Bias,
}

impl Grain {
    pub const ALL: [Grain; 3] = [Grain::None, Grain::Lengthwise, Grain::Bias];

    pub fn label(self) -> &'static str {
        match self {
            Grain::None => "None",
            Grain::Lengthwise => "Lengthwise",
            Grain::Bias => "Bias",
        }
    }
}

/// How to make a pattern piece of the selection.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seam {
    /// How far out from the sewing line the piece is cut, in millimetres.
    pub allowance: f64,
    /// Keep the shape as the sewing line, drawn with the pen; or take it away.
    pub sewing_line: bool,
    pub notch: Notch,
    /// A notch in the middle of each straight side long enough to have one.
    pub side_notches: bool,
    pub grain: Grain,
    /// A second piece beside it, mirrored, for the other side ("cut 2").
    pub mirrored: bool,
}

impl Default for Seam {
    fn default() -> Self {
        Self { allowance: MM_PER_INCH / 4.0, sewing_line: true, notch: Notch::V, side_notches: true, grain: Grain::Lengthwise, mirrored: false }
    }
}

/// How deep a notch goes into the allowance: half of it, between 1.5 and 6 mm, and never
/// most of the way to the sewing line.
pub fn notch_depth(allowance: f64) -> f64 {
    (allowance / 2.0).clamp(1.5, 6.0).min(allowance * 0.8)
}

fn add(a: Point, b: Point) -> Point {
    (a.0 + b.0, a.1 + b.1)
}

fn times(a: Point, k: f64) -> Point {
    (a.0 * k, a.1 * k)
}

fn cross(a: Point, b: Point) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

fn sub(a: Point, b: Point) -> Point {
    (a.0 - b.0, a.1 - b.1)
}

fn unit(a: Point) -> Point {
    let n = a.0.hypot(a.1).max(1e-12);
    (a.0 / n, a.1 / n)
}

/// The straight sides of an outline, each from one end to the other: lines that carry on
/// straight from one another, as a rectangle's top does from its middle, are one side.
fn straight_sides(d: &[El]) -> Vec<(Point, Point)> {
    let (mut at, mut start) = ((0.0, 0.0), (0.0, 0.0));
    let mut loops: Vec<Vec<(Point, Point)>> = Vec::new();
    // A line, or a curve (which no side carries on across).
    let mut sides: Vec<Option<(Point, Point)>> = Vec::new();
    for e in d {
        match *e {
            El::Move(p) => {
                loops.push(join_straight(std::mem::take(&mut sides)));
                (at, start) = (p, p);
            }
            El::Line(p) => {
                sides.push(Some((at, p)));
                at = p;
            }
            El::Quad(_, p) | El::Cubic(_, _, p) => {
                sides.push(None);
                at = p;
            }
            El::Close => {
                if geom::dist(at, start) > 1e-9 {
                    sides.push(Some((at, start)));
                }
                at = start;
            }
        }
    }
    loops.push(join_straight(sides));
    loops.concat()
}

/// The lines of one loop, those that carry straight on from the last joined into one, the
/// last with the first too when they do.
fn join_straight(sides: Vec<Option<(Point, Point)>>) -> Vec<(Point, Point)> {
    let straight_on = |a: (Point, Point), b: (Point, Point)| {
        let (u, v) = (unit(sub(a.1, a.0)), unit(sub(b.1, b.0)));
        geom::dist(a.1, b.0) < 1e-9 && cross(u, v).abs() < 1e-9 && u.0 * v.0 + u.1 * v.1 > 0.0
    };
    let mut out: Vec<Option<(Point, Point)>> = Vec::new();
    for s in sides {
        match (out.last_mut(), s) {
            (Some(Some(last)), Some(next)) if straight_on(*last, next) => last.1 = next.1,
            _ => out.push(s),
        }
    }
    if out.len() > 1
        && let (Some(Some(last)), Some(Some(first))) = (out.last().copied(), out.first().copied())
        && straight_on(last, first)
    {
        out.pop();
        if let Some(Some(f)) = out.first_mut() {
            f.0 = last.0;
        }
    }
    out.into_iter().flatten().collect()
}

/// The way out of the outline, square to the side from `a` to `b`.
fn outward(polys: &[Poly], a: Point, b: Point) -> Point {
    let t = unit(sub(b, a));
    let n = (t.1, -t.0);
    let mid = times(add(a, b), 0.5);
    if geom::inside(polys, add(mid, times(n, 0.01))) { times(n, -1.0) } else { n }
}

/// Where the segment from `q0` to `q1` crosses the one from `p0` to `p1`, if it does.
fn crossing(q0: Point, q1: Point, p0: Point, p1: Point) -> Option<Point> {
    let (r, d) = (sub(q1, q0), sub(p1, p0));
    let denom = cross(r, d);
    if denom.abs() < 1e-12 {
        return None;
    }
    let w = sub(p0, q0);
    let (t, s) = (cross(w, d) / denom, cross(w, r) / denom);
    ((0.0..=1.0).contains(&t) && (0.0..1.0).contains(&s)).then(|| add(q0, times(r, t)))
}

/// How far along the line through `c` going `u` it crosses the side from `p` to `q`.
fn along(c: Point, u: Point, p: Point, q: Point) -> Option<f64> {
    let d = sub(q, p);
    let denom = cross(u, d);
    if denom.abs() < 1e-12 {
        return None;
    }
    let w = sub(p, c);
    let s = cross(w, u) / denom;
    (0.0..1.0).contains(&s).then(|| cross(w, d) / denom)
}

/// A grain line across the inside of the outline, through its middle (or across its widest
/// part there), with an arrowhead at each end.
pub fn grain_line(polys: &[Poly], grain: Grain) -> Vec<El> {
    let u = match grain {
        Grain::None => return Vec::new(),
        Grain::Lengthwise => (0.0, 1.0),
        Grain::Bias => (FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
    };
    let Some(b) = Bounds::of_polys(polys) else { return Vec::new() };
    let c = b.center();
    let mut ts: Vec<f64> = polys.iter().filter(|p| p.closed).flat_map(|p| p.edges().filter_map(|(p, q)| along(c, u, p, q))).collect();
    ts.sort_by(f64::total_cmp);
    let spans: Vec<(f64, f64)> = ts
        .iter()
        .zip(ts.iter().skip(1))
        .filter(|(a, b)| *b - *a > 1e-6 && geom::inside(polys, add(c, times(u, (*a + *b) / 2.0))))
        .map(|(a, b)| (*a, *b))
        .collect();
    let longest = |s: &&(f64, f64)| s.1 - s.0;
    let Some(&(t0, t1)) = spans.iter().find(|s| s.0 <= 0.0 && 0.0 <= s.1).or_else(|| spans.iter().max_by(|a, b| longest(a).total_cmp(&longest(b))))
    else {
        return Vec::new();
    };
    let (mid, len) = ((t0 + t1) / 2.0, (t1 - t0) * 0.7);
    let (p0, p1) = (add(c, times(u, mid - len / 2.0)), add(c, times(u, mid + len / 2.0)));
    let h = (len * 0.15).min(5.0);
    let v = (-u.1, u.0);
    let head = |tip: Point, back: Point| {
        let base = add(tip, times(back, h));
        [El::Move(add(base, times(v, h / 2.0))), El::Line(tip), El::Line(add(base, times(v, -h / 2.0)))]
    };
    let mut d = vec![El::Move(p0), El::Line(p1)];
    d.extend(head(p1, times(u, -1.0)));
    d.extend(head(p0, u));
    d
}

/// A pattern piece made of a shape: the outline to cut, `allowance` out from it and its V
/// notches taken out of it; the slits to cut; the grain line; and which of `markers` (lines
/// drawn across the outline where a notch goes) made notches.
struct Pattern {
    cut: Area,
    slits: Vec<El>,
    grain: Vec<El>,
    marked: Vec<usize>,
}

fn pattern(shape: &Shape, how: &Seam, allowance: f64, markers: &[Vec<Point>]) -> Pattern {
    let area = boolean::area(shape);
    let polys: Vec<Poly> = shape.polys().into_iter().filter(|p| p.closed).collect();
    // Each notch: where it is on the sewing line, and the way out.
    let mut at: Vec<(Point, Point)> = Vec::new();
    let mut marked = Vec::new();
    if how.notch != Notch::None {
        if how.side_notches {
            for (a, b) in straight_sides(&shape.world()) {
                if geom::dist(a, b) >= (2.0 * allowance).max(SIDE_MM) {
                    at.push((times(add(a, b), 0.5), outward(&polys, a, b)));
                }
            }
        }
        for (k, line) in markers.iter().enumerate() {
            for (q0, q1) in line.iter().zip(line.iter().skip(1)) {
                for (p0, p1) in polys.iter().flat_map(Poly::edges) {
                    if let Some(x) = crossing(*q0, *q1, p0, p1) {
                        at.push((x, outward(&polys, p0, p1)));
                        if !marked.contains(&k) {
                            marked.push(k);
                        }
                    }
                }
            }
        }
    }
    let mut kept: Vec<(Point, Point)> = Vec::new();
    for n in at {
        if !kept.iter().any(|k| geom::dist(k.0, n.0) < 1.0) {
            kept.push(n);
        }
    }
    let depth = notch_depth(allowance);
    let mut vs: Area = Vec::new();
    let mut slits = Vec::new();
    for (p, n) in kept {
        let t = (-n.1, n.0);
        // On the line cut, and the notch's end, in towards the sewing line.
        let edge = add(p, times(n, allowance));
        let tip = add(edge, times(n, -depth));
        match how.notch {
            Notch::V => {
                // From a little outside the edge, so it's as wide as it's deep where it's cut.
                let base = add(edge, times(n, 1.0));
                let half = depth / 2.0 * (depth + 1.0) / depth;
                vs.push([tip, add(base, times(t, half)), add(base, times(t, -half))].iter().map(|&(x, y)| [x, y]).collect());
            }
            Notch::Slit => slits.extend([El::Move(add(edge, times(n, 0.5))), El::Line(tip)]),
            Notch::None => {}
        }
    }
    let mut cut = offset::grown(&area, allowance, Corners::Sharp);
    if !vs.is_empty() {
        cut = boolean::difference(&cut, &boolean::union(&[vs]));
    }
    Pattern { cut, slits, grain: grain_line(&polys, how.grain), marked }
}

impl Design {
    /// Make pattern pieces of the selected shapes, for cutting fabric: each cut `how.allowance`
    /// out from its outline, which is kept as the sewing line drawn with the pen (or taken
    /// away), with notches where lines selected with it cross its outline (and in the middle
    /// of its sides, if asked), its grain line, and a mirrored copy beside it if asked. Each
    /// piece is grouped. Returns the new shapes' ids, or why there are none.
    pub fn seam_allowance(&mut self, ids: &[u64], how: &Seam) -> Result<Vec<u64>, String> {
        let all = self.with_groups(ids);
        let chosen: Vec<Shape> = self.shapes.iter().filter(|s| all.contains(&s.id) && !s.hidden).cloned().collect();
        let pieces: Vec<&Shape> = chosen.iter().filter(|s| s.is_closed() && !matches!(s.kind, Kind::Image(_))).collect();
        if pieces.is_empty() {
            return Err("Select a pattern piece first: a shape with an inside, its outline where it's sewn.".into());
        }
        // Lines across the outline, marking where the notches go.
        let lines: Vec<(u64, Vec<Point>)> =
            chosen.iter().filter(|s| !s.is_closed()).flat_map(|s| s.polys().into_iter().map(|p| (s.id, p.pts))).collect();
        let markers: Vec<Vec<Point>> = lines.iter().map(|l| l.1.clone()).collect();
        let allowance = how.allowance.clamp(ALLOWANCE_RANGE.0, ALLOWANCE_RANGE.1);
        let colour = self.colour_of_its_own(&chosen);
        let mut made = Vec::new();
        let mut gone = Vec::new();
        for piece in pieces {
            let p = pattern(piece, how, allowance, &markers);
            if p.cut.is_empty() {
                continue;
            }
            gone.extend(p.marked.iter().filter_map(|k| lines.get(*k).map(|l| l.0)));
            if !how.sewing_line {
                gone.push(piece.id);
            }
            made.push((piece.id, piece.colour, p));
        }
        if made.is_empty() {
            return Err("There's nothing to sew round: the shape has no inside.".into());
        }
        // Each piece's outline to cut goes just behind it, or where it was.
        let outlines = made
            .iter()
            .map(|(id, _, p)| {
                let mut s = Shape::from_path(&boolean::path(&p.cut), "Pattern piece");
                s.colour = colour;
                s.id = self.new_id();
                (*id, s)
            })
            .collect();
        let cut_ids = self.put_by(&gone, outlines, true);
        let mut out = Vec::new();
        for ((id, ink, p), cut) in made.into_iter().zip(cut_ids) {
            let mut piece = vec![cut];
            if how.sewing_line
                && let Some(s) = self.get_mut(id)
            {
                s.op = Op::Draw;
                s.hatch = None;
                piece.push(id);
            }
            if !p.grain.is_empty() {
                piece.push(self.add_in(Shape { op: Op::Draw, ..Shape::from_path(&p.grain, "Grain line") }, ink));
            }
            if !p.slits.is_empty() {
                piece.push(self.add_in(Shape::from_path(&p.slits, "Notches"), colour));
            }
            self.group(&piece);
            out.extend(piece);
        }
        if how.mirrored {
            for unit in self.units(&out) {
                let Some(b) = self.bounds(&unit) else { continue };
                let copies = self.duplicate(&unit, 0.0);
                self.flip(&copies, true);
                self.move_by(&copies, b.w() + MIRROR_GAP_MM, 0.0);
                out.extend(copies);
            }
        }
        Ok(self.with_groups(&out))
    }

    /// Add a shape in `colour`, whichever colour that is.
    fn add_in(&mut self, shape: Shape, colour: [u8; 3]) -> u64 {
        let id = self.add(shape);
        if let Some(s) = self.get_mut(id) {
            s.colour = colour;
        }
        id
    }
}

/// A quilt block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Block {
    #[default]
    HalfSquare,
    FlyingGeese,
    SquareInSquare,
    LogCabin,
    FourPatch,
    NinePatch,
    Hourglass,
    RailFence,
    Pinwheel,
}

impl Block {
    pub const ALL: [Block; 9] = [
        Block::HalfSquare,
        Block::FlyingGeese,
        Block::SquareInSquare,
        Block::LogCabin,
        Block::FourPatch,
        Block::NinePatch,
        Block::Hourglass,
        Block::RailFence,
        Block::Pinwheel,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Block::HalfSquare => "Half-square triangle",
            Block::FlyingGeese => "Flying geese",
            Block::SquareInSquare => "Square in a square",
            Block::LogCabin => "Log cabin",
            Block::FourPatch => "Four-patch",
            Block::NinePatch => "Nine-patch",
            Block::Hourglass => "Hourglass",
            Block::RailFence => "Rail fence",
            Block::Pinwheel => "Pinwheel",
        }
    }

    /// How it goes together, in a sentence.
    pub fn about(self) -> &'static str {
        match self {
            Block::HalfSquare => "Two triangles, sewn along the long side into a square.",
            Block::FlyingGeese => "A goose (a triangle as wide as the block) with a triangle of sky each side: twice as wide as it's high.",
            Block::SquareInSquare => "A square on its point, with a triangle sewn to each side.",
            Block::LogCabin => {
                "A square in the middle, and logs sewn round it three times, each round the light logs on two sides and the dark on the others."
            }
            Block::FourPatch => "Four squares, two light and two dark, sewn in two rows of two.",
            Block::NinePatch => "Nine squares, five dark and four light, sewn in three rows of three.",
            Block::Hourglass => "Four triangles, meeting in the middle: the dark top and bottom, the light either side.",
            Block::RailFence => "Three strips, light, accent and dark, sewn side by side.",
            Block::Pinwheel => "Four half-square triangles, each turned a quarter from the last, sewn in two rows of two.",
        }
    }
}

/// The fabric a quilt piece is cut from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fabric {
    Light,
    Dark,
    Accent,
}

impl Fabric {
    pub const ALL: [Fabric; 3] = [Fabric::Light, Fabric::Dark, Fabric::Accent];

    pub fn label(self) -> &'static str {
        match self {
            Fabric::Light => "Light",
            Fabric::Dark => "Dark",
            Fabric::Accent => "Accent",
        }
    }

    fn index(self) -> usize {
        match self {
            Fabric::Light => 0,
            Fabric::Dark => 1,
            Fabric::Accent => 2,
        }
    }
}

/// The smallest and biggest quilt block, finished, in millimetres (1 to 24 in).
pub const BLOCK_RANGE: (f64, f64) = (MM_PER_INCH, 24.0 * MM_PER_INCH);
/// The most blocks made at once.
pub const MOST_BLOCKS: u32 = 24;

/// A quilt block's pieces to cut.
#[derive(Clone, Debug, PartialEq)]
pub struct Quilt {
    pub block: Block,
    /// How wide the block comes out sewn, in millimetres (flying geese are half as high).
    pub size: f64,
    pub allowance: f64,
    /// How many blocks' pieces.
    pub blocks: u32,
    /// Draw each piece's sewing line with the pen.
    pub sewing_lines: bool,
    /// The light, dark and accent fabrics' colours.
    pub colours: [[u8; 3]; 3],
}

impl Default for Quilt {
    fn default() -> Self {
        Self {
            block: Block::HalfSquare,
            size: 4.0 * MM_PER_INCH,
            allowance: MM_PER_INCH / 4.0,
            blocks: 1,
            sewing_lines: false,
            colours: [[0xF1, 0xE4, 0xC3], [0x2F, 0x4B, 0x7C], [0xC4, 0x4B, 0x3A]],
        }
    }
}

impl Quilt {
    /// The block's size sewn: width and height.
    pub fn finished(&self) -> (f64, f64) {
        finished(self.block, self.size)
    }

    pub fn colour(&self, f: Fabric) -> [u8; 3] {
        self.colours.get(f.index()).copied().unwrap_or([0x80; 3])
    }

    pub fn set_colour(&mut self, f: Fabric, colour: [u8; 3]) {
        if let Some(c) = self.colours.get_mut(f.index()) {
            *c = colour;
        }
    }

    /// The fabrics the block is cut from.
    pub fn fabrics(&self) -> Vec<Fabric> {
        let pieces = block_pieces(self.block, self.size);
        Fabric::ALL.into_iter().filter(|f| pieces.iter().any(|p| p.1 == *f)).collect()
    }

    /// What it comes to: how big a block comes out, and how many pieces of each fabric.
    pub fn note(&self, inches: bool) -> String {
        let (w, h) = self.finished();
        let pieces = block_pieces(self.block, self.size);
        let n = self.blocks as usize;
        let each: Vec<String> = Fabric::ALL
            .iter()
            .map(|f| (f, pieces.iter().filter(|p| p.1 == *f).count() * n))
            .filter(|(_, k)| *k > 0)
            .map(|(f, k)| format!("{k} {}", f.label().to_lowercase()))
            .collect();
        let list = match each.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        };
        let blocks = if n == 1 { "the block".to_owned() } else { format!("{n} blocks") };
        format!(
            "Sewn with a {} seam allowance, each block comes out {} × {}. {} pieces for {blocks}: {list}.",
            length_text(self.allowance, inches),
            length_text(w, inches),
            length_text(h, inches),
            pieces.len() * n
        )
    }
}

/// A block's size sewn, `size` wide.
pub fn finished(block: Block, size: f64) -> (f64, f64) {
    match block {
        Block::FlyingGeese => (size, size / 2.0),
        _ => (size, size),
    }
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

/// The block's pieces as they're sewn together, each the shape it comes out (its sewing
/// line), placed in the block from its top-left corner, y down, and the fabric it's cut from.
pub fn block_pieces(block: Block, size: f64) -> Vec<(Vec<Point>, Fabric)> {
    use Fabric::{Accent, Dark, Light};
    let f = size;
    match block {
        Block::HalfSquare => vec![(vec![(0.0, 0.0), (f, 0.0), (0.0, f)], Light), (vec![(f, 0.0), (f, f), (0.0, f)], Dark)],
        Block::FlyingGeese => {
            let h = f / 2.0;
            vec![
                (vec![(0.0, h), (f / 2.0, 0.0), (f, h)], Dark),
                (vec![(0.0, 0.0), (f / 2.0, 0.0), (0.0, h)], Light),
                (vec![(f / 2.0, 0.0), (f, 0.0), (f, h)], Light),
            ]
        }
        Block::SquareInSquare => {
            let m = f / 2.0;
            vec![
                (vec![(m, 0.0), (f, m), (m, f), (0.0, m)], Dark),
                (vec![(0.0, 0.0), (m, 0.0), (0.0, m)], Light),
                (vec![(m, 0.0), (f, 0.0), (f, m)], Light),
                (vec![(f, m), (f, f), (m, f)], Light),
                (vec![(0.0, m), (m, f), (0.0, f)], Light),
            ]
        }
        Block::LogCabin => {
            // A middle two logs wide, and three rounds of logs round it: eight logs across.
            let w = f / 8.0;
            let (mut x0, mut y0, mut x1, mut y1) = (3.0 * w, 3.0 * w, 5.0 * w, 5.0 * w);
            let mut out = vec![(rect(x0, y0, x1, y1), Accent)];
            for _ in 0..3 {
                out.push((rect(x0, y0 - w, x1, y0), Light));
                y0 -= w;
                out.push((rect(x1, y0, x1 + w, y1), Light));
                x1 += w;
                out.push((rect(x0, y1, x1, y1 + w), Dark));
                y1 += w;
                out.push((rect(x0 - w, y0, x0, y1), Dark));
                x0 -= w;
            }
            out
        }
        Block::FourPatch => {
            let s = f / 2.0;
            (0..4)
                .map(|k| {
                    let (i, j) = (f64::from(k % 2), f64::from(k / 2));
                    (rect(i * s, j * s, (i + 1.0) * s, (j + 1.0) * s), if k == 0 || k == 3 { Light } else { Dark })
                })
                .collect()
        }
        Block::NinePatch => {
            let s = f / 3.0;
            (0..9)
                .map(|k| {
                    let (i, j) = (f64::from(k % 3), f64::from(k / 3));
                    (rect(i * s, j * s, (i + 1.0) * s, (j + 1.0) * s), if k % 2 == 0 { Dark } else { Light })
                })
                .collect()
        }
        Block::Hourglass => {
            let c = (f / 2.0, f / 2.0);
            vec![
                (vec![(0.0, 0.0), (f, 0.0), c], Dark),
                (vec![(f, 0.0), (f, f), c], Light),
                (vec![(f, f), (0.0, f), c], Dark),
                (vec![(0.0, f), (0.0, 0.0), c], Light),
            ]
        }
        Block::RailFence => {
            let s = f / 3.0;
            vec![(rect(0.0, 0.0, f, s), Light), (rect(0.0, s, f, 2.0 * s), Accent), (rect(0.0, 2.0 * s, f, f), Dark)]
        }
        Block::Pinwheel => {
            // The top-left half-square triangle, turned a quarter at a time about the middle.
            let h = f / 2.0;
            let turn = |p: Point| (2.0 * h - p.1, p.0);
            let mut unit = [(vec![(0.0, 0.0), (h, 0.0), (h, h)], Dark), (vec![(0.0, 0.0), (h, h), (0.0, h)], Light)];
            let mut out = Vec::new();
            for _ in 0..4 {
                out.extend(unit.iter().cloned());
                for (pts, _) in &mut unit {
                    pts.iter_mut().for_each(|p| *p = turn(*p));
                }
            }
            out
        }
    }
}

/// What a quilt piece is cut along: `allowance` out from its sewing line, corners mitred.
pub fn cut_line(sewn: &[Point], allowance: f64) -> Area {
    let area = boolean::union(&[vec![sewn.iter().map(|&(x, y)| [x, y]).collect()]]);
    offset::grown(&area, allowance, Corners::Sharp)
}

/// The quilt block's pieces, as many blocks' as asked, each cut with the allowance round it
/// (and its sewing line drawn, if asked), in the colour of its fabric: laid out in rows across
/// `material_w`, the pieces of each fabric together, the biggest first. A piece taller than
/// it's wide is turned on its side, which keeps its straight edges on the grain.
pub fn quilt(q: &Quilt, material_w: f64) -> Result<Vec<Vec<Shape>>, String> {
    let (lo, hi) = BLOCK_RANGE;
    if !(lo - 1e-9..=hi + 1e-9).contains(&q.size) {
        return Err(format!("Make the block between {} and {} across.", length_text(lo, true), length_text(hi, true)));
    }
    let (alo, ahi) = ALLOWANCE_RANGE;
    if !(alo..=ahi).contains(&q.allowance) {
        return Err(format!("Make the seam allowance between {alo} and {ahi} mm."));
    }
    let blocks = q.blocks.clamp(1, MOST_BLOCKS) as usize;
    let bounds = |area: &Area| Bounds::of_polys(&area.iter().map(|c| Poly::closed(c.iter().map(|p| (p[0], p[1])).collect())).collect::<Vec<_>>());
    // Each piece: its fabric, its sewing line and the line it's cut along, lying down.
    let mut pieces: Vec<(Fabric, Vec<Point>, Area, Bounds)> = Vec::new();
    for (sewn, fabric) in block_pieces(q.block, q.size) {
        let mut cut = cut_line(&sewn, q.allowance);
        let Some(mut b) = bounds(&cut) else { continue };
        let mut sewn = sewn;
        if b.h() > b.w() + 1e-6 {
            sewn = sewn.iter().map(|p| (p.1, -p.0)).collect();
            cut = cut.iter().map(|c| c.iter().map(|p| [p[1], -p[0]]).collect()).collect();
            let Some(turned) = bounds(&cut) else { continue };
            b = turned;
        }
        pieces.extend(std::iter::repeat_n((fabric, sewn, cut, b), blocks));
    }
    pieces.sort_by(|a, b| a.0.index().cmp(&b.0.index()).then(b.3.h().total_cmp(&a.3.h())).then(b.3.w().total_cmp(&a.3.w())));
    let (mut x, mut y, mut row) = (0.0, 0.0, 0.0_f64);
    let mut out = Vec::new();
    let mut last = None;
    for (fabric, sewn, cut, b) in pieces {
        // A new row for each fabric, and when the row's full.
        if x > 0.0 && (x + b.w() > material_w || last != Some(fabric)) {
            (x, y, row) = (0.0, y + row + PIECE_GAP_MM, 0.0);
        }
        last = Some(fabric);
        let (dx, dy) = (x - b.x0, y - b.y0);
        let moved: Area = cut.iter().map(|c| c.iter().map(|p| [p[0] + dx, p[1] + dy]).collect()).collect();
        let colour = q.colour(fabric);
        let mut part = vec![Shape { colour, ..Shape::from_path(&boolean::path(&moved), &format!("{} fabric", fabric.label())) }];
        if q.sewing_lines {
            let line = geom::from_polys(&[Poly::closed(sewn.iter().map(|p| (p.0 + dx, p.1 + dy)).collect())]);
            part.push(Shape { op: Op::Draw, colour: fold_colour(colour), ..Shape::from_path(&line, "Sewing line") });
        }
        out.push(part);
        x += b.w() + PIECE_GAP_MM;
        row = row.max(b.h());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::boolean::size;
    use crate::design::geom::Bounds;

    fn near(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() < tol
    }

    fn polys_of(area: &Area) -> Vec<Poly> {
        area.iter().map(|c| Poly::closed(c.iter().map(|p| (p[0], p[1])).collect())).collect()
    }

    /// Every point along the sewing line is exactly `a` from the line cut.
    fn exactly_out(sewn: &[Poly], cut: &[Poly], a: f64) {
        for poly in sewn {
            for (p, q) in poly.edges() {
                for k in 0..=10 {
                    let t = f64::from(k) / 10.0;
                    let at = (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
                    let d = geom::distance_to(cut, at);
                    assert!(near(d, a, 1e-3), "{at:?} is {d} from the cut, not {a}");
                    assert!(geom::inside(cut, at));
                }
            }
        }
    }

    #[test]
    fn the_allowance_is_exactly_the_offset() {
        for (a, _) in ALLOWANCES {
            let mut d = Design::default();
            let id = d.add(Shape::new(Kind::Rect { w: 100.0, h: 60.0, corner: 0.0 }, (150.0, 150.0)));
            let how = Seam { allowance: a, notch: Notch::None, grain: Grain::None, ..Seam::default() };
            let ids = d.seam_allowance(&[id], &how).unwrap();
            let cut = d.shapes.iter().find(|s| ids.contains(&s.id) && s.op == Op::Cut).unwrap();
            let b = cut.bounds().unwrap();
            assert!(near(b.w(), 100.0 + 2.0 * a, 1e-4) && near(b.h(), 60.0 + 2.0 * a, 1e-4), "{b:?}");
            assert!(near(size(&boolean::area(cut)), (100.0 + 2.0 * a) * (60.0 + 2.0 * a), 1e-2));
            exactly_out(&d.get(id).unwrap().polys(), &cut.polys(), a);
            // The shape is kept as the sewing line, drawn with the pen, grouped with the piece.
            let sewn = d.get(id).unwrap();
            assert_eq!(sewn.op, Op::Draw);
            assert!(sewn.group.is_some() && sewn.group == cut.group);
            assert_ne!(cut.colour, sewn.colour, "the piece to cut shows behind its sewing line");
        }
        // A triangle, its sharp corners drawn out to points, every side still exactly out.
        let mut d = Design::default();
        let tri = geom::from_polys(&[Poly::closed(vec![(0.0, 0.0), (80.0, 0.0), (20.0, 50.0)])]);
        let id = d.add(Shape::from_path(&tri, "Triangle"));
        let how = Seam { allowance: 15.0, notch: Notch::None, grain: Grain::None, sewing_line: false, ..Seam::default() };
        let ids = d.seam_allowance(&[id], &how).unwrap();
        assert!(d.get(id).is_none(), "taken away when its sewing line isn't drawn");
        let cut = d.get(ids[0]).unwrap();
        exactly_out(&geom::flatten(&tri, 0.01), &cut.polys(), 15.0);
    }

    #[test]
    fn notches_go_where_lines_cross_the_outline_and_in_the_middle_of_the_sides() {
        let a = MM_PER_INCH * 5.0 / 8.0;
        let depth = notch_depth(a);
        let mut d = Design::default();
        let piece = d.add(Shape::new(Kind::Rect { w: 100.0, h: 60.0, corner: 0.0 }, (150.0, 150.0)));
        // A short line across the right side, 10 mm up from the middle.
        let mark = d.add(Shape::from_path(&[El::Move((195.0, 140.0)), El::Line((205.0, 140.0))], "Mark"));
        let how = Seam { allowance: a, notch: Notch::V, side_notches: false, grain: Grain::None, ..Seam::default() };
        let ids = d.seam_allowance(&[piece, mark], &how).unwrap();
        assert!(d.get(mark).is_none(), "the mark is used up");
        let cut = d.shapes.iter().find(|s| ids.contains(&s.id) && s.op == Op::Cut).unwrap();
        let whole = (100.0 + 2.0 * a) * (60.0 + 2.0 * a);
        assert!(near(size(&boolean::area(cut)), whole - depth * depth / 2.0, 1e-2), "a V as wide as it's deep");
        let polys = cut.polys();
        assert!(!geom::inside(&polys, (200.0 + a - depth / 2.0, 140.0)), "the V is cut out where the mark crossed");
        assert!(geom::inside(&polys, (200.0 + a - depth - 0.1, 140.0)), "short of the sewing line");
        assert!(geom::inside(&polys, (200.0 + a - depth / 2.0, 150.0)));

        // A slit in the middle of each side.
        let mut d = Design::default();
        let piece = d.add(Shape::new(Kind::Rect { w: 100.0, h: 60.0, corner: 0.0 }, (150.0, 150.0)));
        let how = Seam { allowance: a, notch: Notch::Slit, side_notches: true, grain: Grain::None, ..Seam::default() };
        let ids = d.seam_allowance(&[piece], &how).unwrap();
        let slits = d.shapes.iter().find(|s| ids.contains(&s.id) && s.name == "Notches").unwrap();
        let lines = slits.polys();
        assert_eq!(lines.len(), 4);
        assert!(lines.iter().all(|l| !l.closed && near(l.length(), depth + 0.5, 1e-9)));
        let ends: Vec<Point> = lines.iter().filter_map(|l| l.pts.last().copied()).collect();
        for want in [(150.0, 120.0 - a + depth), (200.0 + a - depth, 150.0), (150.0, 180.0 + a - depth), (100.0 - a + depth, 150.0)] {
            assert!(ends.iter().any(|e| geom::dist(*e, want) < 1e-6), "{want:?} in {ends:?}");
        }
        // A circle has no straight sides, so none.
        let mut d = Design::default();
        let round = d.add(Shape::new(Kind::Ellipse { w: 80.0, h: 80.0 }, (100.0, 100.0)));
        let ids = d.seam_allowance(&[round], &how).unwrap();
        assert!(!d.shapes.iter().any(|s| ids.contains(&s.id) && s.name == "Notches"));
    }

    #[test]
    fn the_grain_line_runs_inside_the_piece_and_a_second_piece_is_mirrored() {
        let mut d = Design::default();
        let tri = geom::from_polys(&[Poly::closed(vec![(100.0, 100.0), (160.0, 100.0), (100.0, 200.0)])]);
        let piece = d.add(Shape::from_path(&tri, "Triangle"));
        let how = Seam { allowance: 10.0, notch: Notch::None, grain: Grain::Lengthwise, mirrored: true, ..Seam::default() };
        let ids = d.seam_allowance(&[piece], &how).unwrap();
        let grain: Vec<&Shape> = d.shapes.iter().filter(|s| ids.contains(&s.id) && s.name.starts_with("Grain line")).collect();
        assert_eq!(grain.len(), 2, "on the piece and its mirror");
        assert_eq!(grain[0].op, Op::Draw);
        assert_eq!(grain[0].colour, d.get(piece).unwrap().colour, "drawn in the sewing line's colour, whatever it is");
        let sewn = geom::flatten(&tri, 0.01);
        let polys = grain[0].polys();
        let shaft = &polys[0];
        assert!(near(shaft.pts[0].0, shaft.pts[1].0, 1e-9), "up and down the mat");
        assert!(polys.iter().flat_map(|p| &p.pts).all(|p| geom::inside(&sewn, *p) || geom::distance_to(&sewn, *p) < 1e-9));
        // The mirror: beside it, left for right.
        let cuts: Vec<Bounds> = d.shapes.iter().filter(|s| ids.contains(&s.id) && s.op == Op::Cut).map(|s| s.bounds().unwrap()).collect();
        assert_eq!(cuts.len(), 2);
        assert!(near(cuts[1].x0, cuts[0].x1 + MIRROR_GAP_MM, 1e-4) && near(cuts[1].y0, cuts[0].y0, 1e-4));
        let copy = d.shapes.iter().rev().find(|s| ids.contains(&s.id) && s.op == Op::Draw && s.name.starts_with("Triangle")).unwrap();
        let corner = copy.polys()[0].pts.iter().copied().fold((f64::MIN, 0.0), |a, p| if p.1 > a.1 + 1e-9 { p } else { a });
        let b = copy.bounds().unwrap();
        assert!(near(corner.0, b.x1, 1e-6), "the long point is on the right in the mirror, {corner:?} {b:?}");
        assert_ne!(d.get(ids[0]).unwrap().group, copy.group, "each grouped on its own");
    }

    #[test]
    fn nothing_to_sew_round_says_so() {
        let mut d = Design::default();
        let line = d.add(Shape::new(Kind::Line { length: 40.0 }, (100.0, 100.0)));
        let before = d.clone();
        assert!(d.seam_allowance(&[line], &Seam::default()).unwrap_err().contains("pattern piece"));
        assert_eq!(d, before);
    }

    #[test]
    fn every_block_comes_out_its_finished_size() {
        for block in Block::ALL {
            let f = 6.0 * MM_PER_INCH;
            let (w, h) = finished(block, f);
            let pieces = block_pieces(block, f);
            let areas: Vec<Area> = pieces.iter().map(|(p, _)| vec![p.iter().map(|&(x, y)| [x, y]).collect()]).collect();
            let sum: f64 = areas.iter().map(size).sum();
            assert!(near(sum, w * h, 1e-6), "{block:?}: the pieces cover {sum}, not {}", w * h);
            let whole = boolean::union(&areas);
            assert_eq!(whole.len(), 1, "{block:?}: in one piece, with no gaps");
            assert!(near(size(&whole), w * h, 1e-2), "{block:?}: no piece overlaps another");
            let b = Bounds::of_polys(&polys_of(&whole)).unwrap();
            assert!(near(b.x0, 0.0, 1e-4) && near(b.y0, 0.0, 1e-4) && near(b.w(), w, 1e-4) && near(b.h(), h, 1e-4), "{block:?}: {b:?}");
            // Each piece cut exactly the allowance out from its sewing line.
            for (sewn, _) in &pieces {
                let cut = cut_line(sewn, MM_PER_INCH / 4.0);
                exactly_out(&[Poly::closed(sewn.clone())], &polys_of(&cut), MM_PER_INCH / 4.0);
            }
        }
        let count = |b: Block| block_pieces(b, 100.0).len();
        assert_eq!(
            Block::ALL.map(count),
            [2, 3, 5, 13, 4, 9, 4, 3, 8],
            "half-square, geese, square in a square, log cabin, four- and nine-patch, hourglass, rail fence, pinwheel"
        );
    }

    #[test]
    fn half_square_triangles_are_cut_from_the_square_seven_eighths_bigger() {
        let f = 6.0 * MM_PER_INCH;
        let pieces = block_pieces(Block::HalfSquare, f);
        let cut = cut_line(&pieces[0].0, MM_PER_INCH / 4.0);
        let b = Bounds::of_polys(&polys_of(&cut)).unwrap();
        // Legs a quarter inch times (2 + √2) longer: the "⅞ in" rule, which rounds it up a
        // little to leave something to trim.
        let legs = f + MM_PER_INCH / 4.0 * (2.0 + 2f64.sqrt());
        assert!(near(b.w(), legs, 1e-4) && near(b.h(), legs, 1e-4), "{b:?}");
        assert!(legs < f + 7.0 / 8.0 * MM_PER_INCH && near(legs, f + 7.0 / 8.0 * MM_PER_INCH, MM_PER_INCH / 32.0));
        // A nine-patch's squares are cut half an inch bigger.
        let nine = block_pieces(Block::NinePatch, 4.5 * MM_PER_INCH);
        let b = Bounds::of_polys(&polys_of(&cut_line(&nine[0].0, MM_PER_INCH / 4.0))).unwrap();
        assert!(near(b.w(), 2.0 * MM_PER_INCH, 1e-4) && near(b.h(), 2.0 * MM_PER_INCH, 1e-4));
    }

    #[test]
    fn blocks_are_laid_out_by_fabric_in_their_colours() {
        let q = Quilt { block: Block::LogCabin, size: 6.0 * MM_PER_INCH, blocks: 2, sewing_lines: true, ..Quilt::default() };
        let parts = quilt(&q, 304.8).unwrap();
        assert_eq!(parts.len(), 26);
        assert!(parts.iter().all(|p| p.len() == 2 && p[0].op == Op::Cut && p[1].op == Op::Draw));
        let colours: Vec<[u8; 3]> = parts.iter().map(|p| p[0].colour).collect();
        assert_eq!(colours.iter().filter(|c| **c == q.colour(Fabric::Light)).count(), 12);
        assert_eq!(colours.iter().filter(|c| **c == q.colour(Fabric::Dark)).count(), 12);
        assert_eq!(colours.iter().filter(|c| **c == q.colour(Fabric::Accent)).count(), 2);
        assert!(colours.windows(2).filter(|w| w[0] != w[1]).count() == 2, "each fabric's pieces together");
        let all: Vec<Bounds> = parts.iter().map(|p| p[0].bounds().unwrap()).collect();
        assert!(all.iter().all(|b| b.x0 >= -1e-9 && b.x1 <= 304.8 + 1e-9));
        assert!(all.iter().all(|b| b.w() >= b.h() - 1e-6), "each lying down");
        // In a 6 in block the longest logs, 6 in long and ¾ in wide, are cut 6½ in by 1¼ in.
        let longest = all.iter().map(|b| (b.w(), b.h())).fold((0.0, 0.0), |a, b| if b.0 > a.0 { b } else { a });
        assert!(near(longest.0, 6.5 * MM_PER_INCH, 1e-3) && near(longest.1, 1.25 * MM_PER_INCH, 1e-3), "{longest:?}");
        for (i, a) in all.iter().enumerate() {
            assert!(all.iter().skip(i + 1).all(|b| !a.intersects(b)), "no two pieces overlap");
        }
        assert_eq!(q.fabrics(), Fabric::ALL.to_vec());
        assert_eq!(
            q.note(true),
            "Sewn with a 0.25 in seam allowance, each block comes out 6 in × 6 in. 26 pieces for 2 blocks: 12 light, 12 dark and 2 accent."
        );
        assert!(quilt(&Quilt { size: 10.0, ..Quilt::default() }, 304.8).unwrap_err().contains("between"));
        // As it starts, it fits on a 12 × 12 in mat.
        let b = crate::design::template::bounds(&quilt(&Quilt::default(), 304.8).unwrap()).unwrap();
        assert!(b.w() <= 304.8 && b.h() <= 304.8, "{b:?}");
    }

    #[test]
    fn seam_settings_read_what_they_write() {
        let s = Seam { allowance: 15.0, notch: Notch::Slit, grain: Grain::Bias, mirrored: true, ..Seam::default() };
        let back: Seam = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        assert_eq!(serde_json::from_str::<Seam>("{}").unwrap(), Seam::default());
    }
}
