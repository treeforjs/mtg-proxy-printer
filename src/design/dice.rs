//! Paper dice: a d4, d6, d8, d10, d12 or d20 laid flat as a net, to cut out, fold and glue.
//! Each net is worked out from the solid itself: its faces found from its corners, then laid
//! flat one face at a time, each turned down across the edge it shares with one already laid,
//! along a tree of folds chosen so no two faces land on each other. Every other edge is cut,
//! and is glued to the edge it meets when folded: one of the two has a glue tab, put where
//! it doesn't cover a face or another tab. The numbers go the usual way, opposite faces
//! adding up to one more than the sides (to 9 on a d10, numbered 0 to 9, its even numbers
//! round one point), and on a d4 at the corners, the number at the top being the roll. They
//! print, then the net is cut out where they printed; or the pen draws them; or there are
//! none.

use std::collections::BTreeMap;

use super::games::{self, PRINTED_GAP_MM, Pages, Sheet};
use super::geom::{self, Bounds, El, Point};
use super::template;
use super::text::{self, Text, TextAlign};
use super::{Kind, Op, Shape};

/// The smallest a die can stand, in millimetres: smaller, its tabs are too fiddly to glue.
pub const MIN_HEIGHT_MM: f64 = 15.0;
/// The most dice made at once.
pub const MOST_DICE: u32 = 30;
/// The single-line font the pen draws the numbers in.
pub const PEN_FONT: &str = "Hershey Sans";
/// The colour printed dice are unless another is chosen: ivory, the numbers black on it.
pub const COLOUR: [u8; 3] = [0xF6, 0xF1, 0xE3];

/// The dice there are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Die {
    D4,
    #[default]
    D6,
    D8,
    D10,
    D12,
    D20,
}

impl Die {
    pub const ALL: [Die; 6] = [Die::D4, Die::D6, Die::D8, Die::D10, Die::D12, Die::D20];

    pub fn label(self) -> &'static str {
        match self {
            Die::D4 => "d4",
            Die::D6 => "d6",
            Die::D8 => "d8",
            Die::D10 => "d10",
            Die::D12 => "d12",
            Die::D20 => "d20",
        }
    }

    /// How many faces it has.
    pub fn sides(self) -> usize {
        match self {
            Die::D4 => 4,
            Die::D6 => 6,
            Die::D8 => 8,
            Die::D10 => 10,
            Die::D12 => 12,
            Die::D20 => 20,
        }
    }

    /// Its corners, centred on the origin: the regular solids, and for the d10 a pentagonal
    /// trapezohedron (the shape of the d10 sold in shops: ten kites round two points).
    fn corners(self) -> Vec<V3> {
        let phi = (1.0 + 5f64.sqrt()) / 2.0;
        let mut v = Vec::new();
        match self {
            Die::D4 => v.extend([[1.0, 1.0, 1.0], [1.0, -1.0, -1.0], [-1.0, 1.0, -1.0], [-1.0, -1.0, 1.0]]),
            Die::D6 => {
                for x in [-1.0, 1.0] {
                    for y in [-1.0, 1.0] {
                        for z in [-1.0, 1.0] {
                            v.push([x, y, z]);
                        }
                    }
                }
            }
            Die::D8 => v.extend([[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]]),
            Die::D10 => {
                // A ring of ten corners going up and down, with a point above and below: the
                // kites are flat when the ring is 1 − cos 36° above and below the middle and
                // the points 1 + cos 36°.
                let c = 36f64.to_radians().cos();
                v.push([0.0, 0.0, 1.0 + c]);
                for k in 0..10 {
                    let a = (36.0 * f64::from(k)).to_radians();
                    let z = if k % 2 == 0 { 1.0 - c } else { c - 1.0 };
                    v.push([a.cos(), a.sin(), z]);
                }
                v.push([0.0, 0.0, -1.0 - c]);
            }
            Die::D12 => {
                for x in [-1.0, 1.0] {
                    for y in [-1.0, 1.0] {
                        for z in [-1.0, 1.0] {
                            v.push([x, y, z]);
                        }
                    }
                }
                for a in [-1.0, 1.0] {
                    for b in [-1.0, 1.0] {
                        v.push([0.0, a / phi, b * phi]);
                        v.push([a / phi, b * phi, 0.0]);
                        v.push([a * phi, 0.0, b / phi]);
                    }
                }
            }
            Die::D20 => {
                for a in [-1.0, 1.0] {
                    for b in [-1.0, 1.0] {
                        v.push([0.0, a, b * phi]);
                        v.push([a, b * phi, 0.0]);
                        v.push([a * phi, 0.0, b]);
                    }
                }
            }
        }
        v
    }
}

/// What a die's size is measured by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SizeBy {
    /// How tall it stands on a face: from that face to the one opposite, or on a d4 to the
    /// corner on top.
    #[default]
    Height,
    /// How long its edges are (a d10's long edges, from its points).
    Edge,
}

impl SizeBy {
    pub const ALL: [SizeBy; 2] = [SizeBy::Height, SizeBy::Edge];

    pub fn label(self) -> &'static str {
        match self {
            SizeBy::Height => "Height",
            SizeBy::Edge => "Edge",
        }
    }
}

/// How the numbers go on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Numbers {
    /// Printed, and the die cut out where it printed.
    #[default]
    Printed,
    /// Drawn with a pen, in a single-line font.
    Pen,
    /// None: a plain die, to write on or for card that's printed already.
    None,
}

impl Numbers {
    pub const ALL: [Numbers; 3] = [Numbers::Printed, Numbers::Pen, Numbers::None];

    pub fn label(self) -> &'static str {
        match self {
            Numbers::Printed => "Printed",
            Numbers::Pen => "Pen",
            Numbers::None => "None",
        }
    }
}

/// Paper dice: which, how big, how they're numbered, and how many.
#[derive(Clone, Debug, PartialEq)]
pub struct Dice {
    pub die: Die,
    /// In millimetres, measured `by` its height or its edge.
    pub size: f64,
    pub by: SizeBy,
    pub numbers: Numbers,
    /// The colour printed dice print in; their numbers print black or white on it.
    pub colour: [u8; 3],
    pub count: u32,
}

impl Default for Dice {
    fn default() -> Self {
        Self { die: Die::default(), size: 25.0, by: SizeBy::Height, numbers: Numbers::Printed, colour: COLOUR, count: 1 }
    }
}

impl Dice {
    /// How long the die's edges come out (a d10's long ones), and how tall it stands, in
    /// millimetres.
    pub fn measures(&self) -> (f64, f64) {
        let s = Solid::of(self.die);
        let (edge, height) = (s.longest_edge(), s.height());
        let k = match self.by {
            SizeBy::Height => self.size / height,
            SizeBy::Edge => self.size / edge,
        };
        (edge * k, height * k)
    }

    fn check(&self) -> Result<f64, String> {
        let s = Solid::of(self.die);
        let k = match self.by {
            SizeBy::Height => self.size / s.height(),
            SizeBy::Edge => self.size / s.longest_edge(),
        };
        if !k.is_finite() || s.height() * k < MIN_HEIGHT_MM - 1e-9 {
            return Err(format!("A die needs to stand at least {MIN_HEIGHT_MM} mm tall."));
        }
        Ok(k)
    }
}

// ---- the solid ----

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn times(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn unit(a: V3) -> V3 {
    let n = dot(a, a).sqrt();
    if n > 1e-12 { times(a, 1.0 / n) } else { a }
}

/// A solid: its corners, and its faces, each its corners in order, anticlockwise seen from
/// outside.
struct Solid {
    verts: Vec<V3>,
    faces: Vec<Vec<usize>>,
}

impl Solid {
    fn of(die: Die) -> Solid {
        let verts = die.corners();
        let faces = hull(&verts);
        Solid { verts, faces }
    }

    fn at(&self, i: usize) -> V3 {
        self.verts.get(i).copied().unwrap_or([0.0; 3])
    }

    fn face(&self, f: usize) -> &[usize] {
        self.faces.get(f).map_or(&[], Vec::as_slice)
    }

    /// A face's outward normal.
    fn normal(&self, f: usize) -> V3 {
        let c = self.face(f);
        match c {
            [a, b, d, ..] => unit(cross(sub(self.at(*b), self.at(*a)), sub(self.at(*d), self.at(*a)))),
            _ => [0.0; 3],
        }
    }

    /// Each face's edges, as corner pairs in the face's order.
    fn edges_of(&self, f: usize) -> Vec<(usize, usize)> {
        let c = self.face(f);
        c.iter().zip(c.iter().cycle().skip(1)).map(|(&a, &b)| (a, b)).collect()
    }

    /// The edge two faces share, in `a`'s order, if they share one.
    fn shared(&self, a: usize, b: usize) -> Option<(usize, usize)> {
        let theirs = self.edges_of(b);
        self.edges_of(a).into_iter().find(|&(u, v)| theirs.contains(&(v, u)))
    }

    fn longest_edge(&self) -> f64 {
        (0..self.faces.len())
            .flat_map(|f| self.edges_of(f))
            .map(|(a, b)| dot(sub(self.at(a), self.at(b)), sub(self.at(a), self.at(b))).sqrt())
            .fold(0.0, f64::max)
    }

    /// How tall it stands on a face: the furthest any corner is from a face's plane.
    fn height(&self) -> f64 {
        (0..self.faces.len())
            .map(|f| {
                let n = self.normal(f);
                let d = self.face(f).first().map_or(0.0, |&a| dot(n, self.at(a)));
                self.verts.iter().map(|&v| d - dot(n, v)).fold(0.0, f64::max)
            })
            .fold(0.0, f64::max)
    }

    /// The faces round a corner, in order round it.
    fn around(&self, v: usize) -> Vec<usize> {
        let with: Vec<usize> = (0..self.faces.len()).filter(|&f| self.face(f).contains(&v)).collect();
        let mut out: Vec<usize> = with.first().copied().into_iter().collect();
        while let Some(&last) = out.last() {
            match with.iter().find(|&&f| !out.contains(&f) && self.shared(last, f).is_some()) {
                Some(&f) => out.push(f),
                None => break,
            }
        }
        out
    }

    /// The face opposite `f`, facing the other way.
    fn opposite(&self, f: usize) -> Option<usize> {
        let n = self.normal(f);
        (0..self.faces.len()).find(|&g| dot(self.normal(g), n) < -1.0 + 1e-6)
    }

    /// The corner opposite `v`, through the middle.
    fn opposite_corner(&self, v: usize) -> Option<usize> {
        let p = self.at(v);
        (0..self.verts.len()).find(|&w| dot(sub(self.at(w), times(p, -1.0)), sub(self.at(w), times(p, -1.0))) < 1e-9)
    }

    /// The faces next to `f`.
    fn neighbours(&self, f: usize) -> Vec<usize> {
        (0..self.faces.len()).filter(|&g| g != f && self.shared(f, g).is_some()).collect()
    }
}

/// The faces of the solid round the corners: each plane through three corners that has none
/// on its far side, with every corner on it, in order anticlockwise seen from outside.
fn hull(v: &[V3]) -> Vec<Vec<usize>> {
    const EPS: f64 = 1e-7;
    let mut faces: Vec<Vec<usize>> = Vec::new();
    let mut seen: Vec<Vec<usize>> = Vec::new();
    for (i, &a) in v.iter().enumerate() {
        for (j, &b) in v.iter().enumerate().skip(i + 1) {
            for &c in v.iter().skip(j + 1) {
                let n = cross(sub(b, a), sub(c, a));
                if dot(n, n) < 1e-12 {
                    continue;
                }
                let n = unit(n);
                let d = dot(n, a);
                let side: Vec<f64> = v.iter().map(|&p| dot(n, p) - d).collect();
                let (above, below) = (side.iter().any(|&s| s > EPS), side.iter().any(|&s| s < -EPS));
                if above && below {
                    continue;
                }
                let on: Vec<usize> = side.iter().enumerate().filter(|(_, s)| s.abs() <= EPS).map(|(m, _)| m).collect();
                if seen.contains(&on) {
                    continue;
                }
                seen.push(on.clone());
                let out = if above { times(n, -1.0) } else { n };
                let pts: Vec<V3> = on.iter().filter_map(|&m| v.get(m).copied()).collect();
                let mid = times(pts.iter().fold([0.0; 3], |s, &p| [s[0] + p[0], s[1] + p[1], s[2] + p[2]]), 1.0 / pts.len().max(1) as f64);
                let u = unit(sub(pts.first().copied().unwrap_or(mid), mid));
                let w = cross(out, u);
                let angle = |m: usize| {
                    let p = sub(v.get(m).copied().unwrap_or(mid), mid);
                    dot(p, w).atan2(dot(p, u))
                };
                let mut ordered = on;
                ordered.sort_by(|&p, &q| angle(p).total_cmp(&angle(q)));
                faces.push(ordered);
            }
        }
    }
    faces
}

// ---- laying it flat ----

/// A face's corners flat in its own plane, anticlockwise (y up): the first at the origin,
/// the second along x.
fn flat(s: &Solid, f: usize) -> Vec<Point> {
    let c = s.face(f);
    let (Some(&o), Some(&a)) = (c.first(), c.get(1)) else { return Vec::new() };
    let (o, a) = (s.at(o), s.at(a));
    let x = unit(sub(a, o));
    let y = cross(s.normal(f), x);
    c.iter().map(|&i| (dot(sub(s.at(i), o), x), dot(sub(s.at(i), o), y))).collect()
}

/// Each face's corners laid flat, and the folds as pairs of faces, the one laid first first.
type Unfolded = (Vec<Vec<Point>>, Vec<(usize, usize)>);

/// The faces laid flat along `tree` (pairs of faces joined by a fold) from `root`: each
/// face's corners where they land, anticlockwise (y up), and each fold's faces, the one
/// laid first first. None if the tree doesn't reach every face.
fn unfold(s: &Solid, root: usize, tree: &[(usize, usize)]) -> Option<Unfolded> {
    let n = s.faces.len();
    let mut pos: Vec<Option<Vec<Point>>> = vec![None; n];
    *pos.get_mut(root)? = Some(flat(s, root));
    let mut order = Vec::new();
    let mut queue = std::collections::VecDeque::from([root]);
    while let Some(p) = queue.pop_front() {
        for &(a, b) in tree {
            let c = match (a == p, b == p) {
                (true, _) => b,
                (_, true) => a,
                _ => continue,
            };
            if pos.get(c).is_none_or(Option::is_some) {
                continue;
            }
            let (u, v) = s.shared(p, c)?;
            let placed = pos.get(p)?.as_ref()?;
            let slot = |f: usize, corner: usize| s.face(f).iter().position(|&i| i == corner);
            let (pu, pv) = (*placed.get(slot(p, u)?)?, *placed.get(slot(p, v)?)?);
            let own = flat(s, c);
            let (lu, lv) = (*own.get(slot(c, u)?)?, *own.get(slot(c, v)?)?);
            let turn = (pv.1 - pu.1).atan2(pv.0 - pu.0) - (lv.1 - lu.1).atan2(lv.0 - lu.0);
            let (sn, cs) = turn.sin_cos();
            let rot = |q: Point| (q.0 * cs - q.1 * sn, q.0 * sn + q.1 * cs);
            let at = rot(lu);
            let landed = own.iter().map(|&q| rot(q)).map(|q| (q.0 - at.0 + pu.0, q.1 - at.1 + pu.1)).collect();
            *pos.get_mut(c)? = Some(landed);
            order.push((p, c));
            queue.push_back(c);
        }
    }
    let pos: Option<Vec<Vec<Point>>> = pos.into_iter().collect();
    Some((pos?, order))
}

/// Whether two convex outlines overlap, rather than only touch.
fn overlap(a: &[Point], b: &[Point]) -> bool {
    const EPS: f64 = 1e-6;
    for poly in [a, b] {
        for (p, q) in poly.iter().zip(poly.iter().cycle().skip(1)) {
            let axis = (p.1 - q.1, q.0 - p.0);
            let span = |pts: &[Point]| {
                pts.iter().map(|r| r.0 * axis.0 + r.1 * axis.1).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)))
            };
            let len = axis.0.hypot(axis.1).max(1e-12);
            let ((alo, ahi), (blo, bhi)) = (span(a), span(b));
            if ahi <= blo + EPS * len || bhi <= alo + EPS * len {
                return false;
            }
        }
    }
    true
}

/// A net: the faces laid flat, the folds between them, and the outline round them with a
/// glue tab on one edge of each pair glued together.
#[derive(Clone, Debug)]
struct Net {
    /// Each face's corners, in the solid's face order.
    faces: Vec<Vec<Point>>,
    folds: Vec<(Point, Point)>,
    /// Each glue tab: the edge it's on, and its two corners away from it.
    tabs: Vec<[Point; 4]>,
    outline: Vec<Point>,
    /// The two faces each fold joins, as numbered in the solid, and the pairs of faces glued.
    folded: Vec<(usize, usize)>,
    glued: Vec<(usize, usize)>,
    /// How many tabs had to be made smaller than the rest to fit.
    small_tabs: usize,
}

/// How deep a glue tab is for edges `edge` long.
fn tab_depth(edge: f64) -> f64 {
    (edge * 0.22).clamp(4.0, 8.0).min(edge * 0.3)
}

/// The angles a glue tab's ends slope in at, steepest first: where two faces meet at a
/// narrow angle on the net, as a d10's and a d12's do, a shallower slope keeps the tab off
/// the face beside it.
const TAB_SLOPES_DEG: [f64; 3] = [40.0, 28.0, 18.0];

/// A glue tab `depth` deep on the edge from `a` to `b`, on its right (outside an outline
/// going anticlockwise, y up), its ends sloping in at `slope` degrees.
fn tab(a: Point, b: Point, depth: f64, slope: f64) -> Option<[Point; 4]> {
    let len = geom::dist(a, b);
    let tan = slope.to_radians().tan();
    // The far side at least a millimetre long.
    let depth = depth.min((len - 1.0).max(0.0) / 2.0 * tan);
    let inset = depth / tan;
    if depth < 0.5 || len < 1e-9 || !inset.is_finite() {
        return None;
    }
    let (dx, dy) = ((b.0 - a.0) / len, (b.1 - a.1) / len);
    let out = (dy, -dx);
    let far = |p: Point, along: f64| (p.0 + out.0 * depth + dx * along, p.1 + out.1 * depth + dy * along);
    Some([a, b, far(b, -inset), far(a, inset)])
}

/// The net the tree makes, if no faces land on each other.
fn net(s: &Solid, root: usize, tree: &[(usize, usize)], depth: f64) -> Option<Net> {
    let (faces, order) = unfold(s, root, tree)?;
    for (i, a) in faces.iter().enumerate() {
        if faces.iter().skip(i + 1).any(|b| overlap(a, b)) {
            return None;
        }
    }
    // Round the outside, face by face as the tree reaches them: each edge either goes on to
    // the next face, across a fold, or is on the outline.
    let children = |f: usize| -> Vec<(usize, usize)> { order.iter().filter(|(p, _)| *p == f).map(|&(_, c)| (c, f)).collect() };
    let mut edges: Vec<(usize, usize)> = Vec::new();
    // Each entry: the face, the edge it's entered by, and how many of its edges are done.
    let mut stack: Vec<(usize, usize, usize)> = vec![(root, 0, 0)];
    while let Some((f, entry, done)) = stack.pop() {
        let corners = s.face(f);
        let n = corners.len();
        // Every edge of the first face; the others', all but the one they're entered by.
        let skip = usize::from(f != root);
        let total = n.saturating_sub(skip);
        if done >= total {
            continue;
        }
        let k = (entry + skip + done) % n;
        stack.push((f, entry, done + 1));
        let (u, v) = (corners.get(k).copied()?, corners.get((k + 1) % n).copied()?);
        match children(f).into_iter().find(|&(c, _)| s.shared(f, c) == Some((u, v))) {
            Some((c, _)) => {
                let m = s.face(c).iter().position(|&i| i == v)?;
                stack.push((c, m, 0));
            }
            None => edges.push((f, k)),
        }
    }
    let point = |f: usize, k: usize| -> Option<Point> {
        let p = faces.get(f)?;
        p.get(k % p.len().max(1)).copied()
    };
    let key = |f: usize, k: usize| -> Option<(usize, usize)> {
        let c = s.face(f);
        let (a, b) = (*c.get(k % c.len().max(1))?, *c.get((k + 1) % c.len().max(1))?);
        Some((a.min(b), a.max(b)))
    };
    // Which of each pair of glued edges takes the tab: the first, if it fits, or else the
    // other; made smaller if neither fits.
    let mut pairs: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (i, &(f, k)) in edges.iter().enumerate() {
        pairs.entry(key(f, k)?).or_default().push(i);
    }
    let mut tabs: Vec<(usize, [Point; 4])> = Vec::new();
    let mut glued = Vec::new();
    let mut small = 0;
    for list in pairs.values() {
        let [i, j] = list.as_slice() else { return None };
        let (&(fi, _), &(fj, _)) = (edges.get(*i)?, edges.get(*j)?);
        glued.push((fi.min(fj), fi.max(fj)));
        let fits = |t: &[Point; 4], tabs: &[(usize, [Point; 4])]| !faces.iter().any(|f| overlap(t, f)) && !tabs.iter().any(|(_, o)| overlap(t, o));
        let mut chosen = None;
        let tries = [1.0, 0.7, 0.45].into_iter().flat_map(|scale| TAB_SLOPES_DEG.into_iter().map(move |slope| (scale, slope)));
        'tries: for (scale, slope) in tries {
            for &e in [i, j] {
                let (f, k) = *edges.get(e)?;
                if let Some(t) = tab(point(f, k)?, point(f, k + 1)?, depth * scale, slope)
                    && fits(&t, &tabs)
                {
                    chosen = Some((e, t, scale < 1.0));
                    break 'tries;
                }
            }
        }
        let (e, t, shrunk) = chosen?;
        small += usize::from(shrunk);
        tabs.push((e, t));
    }
    let mut outline = Vec::new();
    for (i, &(f, k)) in edges.iter().enumerate() {
        outline.push(point(f, k)?);
        if let Some((_, t)) = tabs.iter().find(|(e, _)| *e == i) {
            outline.extend([t[3], t[2]]);
        }
    }
    let folds = order
        .iter()
        .filter_map(|&(p, c)| {
            let (u, v) = s.shared(p, c)?;
            let slot = |corner: usize| s.face(p).iter().position(|&i| i == corner);
            Some((point(p, slot(u)?)?, point(p, slot(v)?)?))
        })
        .collect();
    let folded = order.iter().map(|&(p, c)| (p.min(c), p.max(c))).collect();
    Some(Net { faces, folds, tabs: tabs.into_iter().map(|(_, t)| t).collect(), outline, folded, glued, small_tabs: small })
}

/// The trees of folds to try for the die, each from its root face: nets that lie flat in
/// the usual shapes (a cross for a d6, two flowers for a d12, a strip with caps for a d20),
/// opened at different places.
fn trees(s: &Solid, die: Die) -> Vec<(usize, Vec<(usize, usize)>)> {
    let path = |faces: &[usize]| -> Vec<(usize, usize)> { faces.windows(2).filter_map(|w| Some((*w.first()?, *w.get(1)?))).collect() };
    let rotated = |faces: &[usize], k: usize| -> Vec<usize> { faces.iter().cycle().skip(k).take(faces.len()).copied().collect() };
    let attach = |onto: &[usize], rest: &[usize]| -> Vec<(usize, usize)> {
        rest.iter().filter_map(|&r| onto.iter().find(|&&o| s.shared(o, r).is_some()).map(|&o| (o, r))).collect()
    };
    let all: Vec<usize> = (0..s.faces.len()).collect();
    let mut out = Vec::new();
    match die {
        Die::D4 => out.push((0, s.neighbours(0).into_iter().map(|f| (0, f)).collect())),
        Die::D6 => {
            let Some(back) = s.opposite(0) else { return out };
            let sides = s.neighbours(0);
            for &hang in &sides {
                let mut t: Vec<(usize, usize)> = sides.iter().map(|&f| (0, f)).collect();
                t.push((hang, back));
                out.push((0, t));
            }
        }
        Die::D8 => {
            let fan = s.around(0);
            let rest: Vec<usize> = all.iter().copied().filter(|f| !fan.contains(f)).collect();
            for k in 0..fan.len() {
                let chain = rotated(&fan, k);
                let mut t = path(&chain);
                t.extend(attach(&chain, &rest));
                out.push((chain.first().copied().unwrap_or(0), t));
            }
        }
        Die::D10 => {
            let Some(bottom) = s.opposite_corner(0) else { return out };
            let (top, under) = (s.around(0), s.around(bottom));
            for a in 0..top.len() {
                for b in 0..under.len() {
                    let (up, down) = (rotated(&top, a), rotated(&under, b));
                    for &x in &up {
                        for &y in &down {
                            if s.shared(x, y).is_some() {
                                let mut t = path(&up);
                                t.extend(path(&down));
                                t.push((x, y));
                                out.push((up.first().copied().unwrap_or(0), t));
                            }
                        }
                    }
                }
            }
        }
        Die::D12 => {
            let Some(back) = s.opposite(0) else { return out };
            let (front, behind) = (s.neighbours(0), s.neighbours(back));
            for &x in &front {
                for &y in &behind {
                    if s.shared(x, y).is_some() {
                        let mut t: Vec<(usize, usize)> = front.iter().map(|&f| (0, f)).collect();
                        t.extend(behind.iter().map(|&f| (back, f)));
                        t.push((x, y));
                        out.push((0, t));
                    }
                }
            }
        }
        Die::D20 => {
            let Some(bottom) = s.opposite_corner(0) else { return out };
            let caps: Vec<usize> = s.around(0).into_iter().chain(s.around(bottom)).collect();
            // The band of ten round the middle, in order round it.
            let band: Vec<usize> = all.iter().copied().filter(|f| !caps.contains(f)).collect();
            let mut ring: Vec<usize> = band.first().copied().into_iter().collect();
            while let Some(&last) = ring.last() {
                match band.iter().find(|&&f| !ring.contains(&f) && s.shared(last, f).is_some()) {
                    Some(&f) => ring.push(f),
                    None => break,
                }
            }
            for k in 0..ring.len() {
                let strip = rotated(&ring, k);
                let mut t = path(&strip);
                t.extend(attach(&strip, &caps));
                out.push((strip.first().copied().unwrap_or(0), t));
            }
        }
    }
    out
}

/// The box round the points turned `deg` degrees.
fn turned_box(pts: &[Point], deg: f64) -> Option<Bounds> {
    let (sn, cs) = deg.to_radians().sin_cos();
    let turned: Vec<Point> = pts.iter().map(|p| (p.0 * cs - p.1 * sn, p.0 * sn + p.1 * cs)).collect();
    Bounds::of_points(&turned)
}

/// The best net of those the trees make: its tabs full size if any's are, and the
/// smallest box round it.
fn best_net(s: &Solid, die: Die, depth: f64) -> Option<Net> {
    let area = |n: &Net| (0..90).filter_map(|d| turned_box(&n.outline, f64::from(d)).map(|b| b.w() * b.h())).fold(f64::INFINITY, f64::min);
    trees(s, die)
        .into_iter()
        .filter_map(|(root, t)| net(s, root, &t, depth))
        .map(|n| (n.small_tabs, area(&n), n))
        .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
        .map(|(_, _, n)| n)
}

/// A number to go on the die: what it says, where its middle is, which way is up (on the
/// screen, y down), and how big it can be across.
#[derive(Clone, Debug, PartialEq)]
struct Mark {
    label: String,
    at: Point,
    up: Point,
    room: f64,
}

/// The middle of the biggest circle inside a convex outline (anticlockwise, y up), and its
/// radius.
fn incircle(poly: &[Point]) -> (Point, f64) {
    let clear = |p: Point| {
        poly.iter()
            .zip(poly.iter().cycle().skip(1))
            .map(|(a, b)| {
                let len = geom::dist(*a, *b).max(1e-12);
                ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)) / len
            })
            .fold(f64::INFINITY, f64::min)
    };
    let n = poly.len().max(1) as f64;
    let mut p = poly.iter().fold((0.0, 0.0), |s, q| (s.0 + q.0 / n, s.1 + q.1 / n));
    let mut step = Bounds::of_points(poly).map_or(1.0, |b| b.w().max(b.h()) / 4.0);
    for _ in 0..200 {
        let here = clear(p);
        let better = (0..8)
            .map(|k| {
                let a = f64::from(k) * std::f64::consts::FRAC_PI_4;
                (p.0 + step * a.cos(), p.1 + step * a.sin())
            })
            .map(|q| (clear(q), q))
            .filter(|(c, _)| *c > here + 1e-12)
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match better {
            Some((_, q)) => p = q,
            None => step /= 2.0,
        }
        if step < 1e-6 {
            break;
        }
    }
    (p, clear(p))
}

/// The labels on the faces, in the solid's face order: opposite faces adding up to one more
/// than the sides, 1, 2 and 3 anticlockwise round a corner on a d6, and on a d10 0 to 9,
/// adding up to 9, the even numbers round one point. 6 and 9 have a dot after them, where
/// both are on the die, to tell them apart.
fn face_labels(s: &Solid, die: Die) -> Vec<String> {
    let n = s.faces.len();
    let mut num: Vec<Option<usize>> = vec![None; n];
    fn set(num: &mut [Option<usize>], f: usize, v: usize) {
        if let Some(slot) = num.get_mut(f) {
            *slot = Some(v);
        }
    }
    match die {
        Die::D10 => {
            for (k, f) in s.around(0).into_iter().enumerate() {
                set(&mut num, f, 2 * k);
                if let Some(o) = s.opposite(f) {
                    set(&mut num, o, 9 - 2 * k);
                }
            }
        }
        _ => {
            if die == Die::D6 {
                let one = 0;
                let around = s.neighbours(one);
                if let Some(&two) = around.first()
                    && let Some(&three) =
                        around.iter().find(|&&f| s.shared(two, f).is_some() && dot(cross(s.normal(one), s.normal(two)), s.normal(f)) > 0.0)
                {
                    for (f, v) in [(one, 1), (two, 2), (three, 3)] {
                        set(&mut num, f, v);
                        if let Some(o) = s.opposite(f) {
                            set(&mut num, o, 7 - v);
                        }
                    }
                }
            }
            let mut next = 1;
            for f in 0..n {
                if num.get(f).copied().flatten().is_some() {
                    continue;
                }
                while num.contains(&Some(next)) {
                    next += 1;
                }
                set(&mut num, f, next);
                if let Some(o) = s.opposite(f) {
                    set(&mut num, o, n + 1 - next);
                }
            }
        }
    }
    let dotted = n >= 9;
    num.into_iter()
        .map(|v| match v {
            Some(6) | Some(9) if dotted => format!("{}.", v.unwrap_or(0)),
            Some(v) => v.to_string(),
            None => String::new(),
        })
        .collect()
}

/// A die laid flat, in millimetres with y down, from the top-left of the box round it.
#[derive(Clone, Debug)]
struct Flat {
    outline: Vec<Point>,
    folds: Vec<(Point, Point)>,
    marks: Vec<Mark>,
}

/// The die at its size, and its net: every edge either folded or glued, and a tab for each
/// pair glued.
fn net_of(d: &Dice) -> Result<(Solid, Net), String> {
    let k = d.check()?;
    let unit_solid = Solid::of(d.die);
    let s = Solid { verts: unit_solid.verts.iter().map(|&v| times(v, k)).collect(), faces: unit_solid.faces };
    let mut edges: Vec<(usize, usize)> = (0..s.faces.len()).flat_map(|f| s.edges_of(f)).map(|(a, b)| (a.min(b), a.max(b))).collect();
    edges.sort_unstable();
    edges.dedup();
    let shortest = edges.iter().map(|&(a, b)| dot(sub(s.at(a), s.at(b)), sub(s.at(a), s.at(b))).sqrt()).fold(f64::INFINITY, f64::min);
    let cant = || "This die can't be laid flat.".to_owned();
    let net = best_net(&s, d.die, tab_depth(shortest)).ok_or_else(cant)?;
    if net.folded.len() + net.glued.len() != edges.len() || net.tabs.len() != net.glued.len() {
        return Err(cant());
    }
    Ok((s, net))
}

/// The die's net, scaled to its size and turned to take the least room, longer across than
/// down, with its numbers where they go.
fn laid(d: &Dice) -> Result<Flat, String> {
    let (s, net) = net_of(d)?;
    // Turned to the least room, then y flipped to y down: seen from outside, as printed.
    let deg = (0..180)
        .map(f64::from)
        .filter_map(|a| turned_box(&net.outline, a).map(|b| (a, b.w() * b.h(), b.w() >= b.h())))
        .min_by(|a, b| a.1.total_cmp(&b.1).then(b.2.cmp(&a.2)))
        .map_or(0.0, |(a, _, wide)| if wide { a } else { a + 90.0 });
    let b = turned_box(&net.outline, deg).ok_or("This die can't be laid flat.")?;
    let (sn, cs) = deg.to_radians().sin_cos();
    let place = |p: Point| {
        let (x, y) = (p.0 * cs - p.1 * sn, p.0 * sn + p.1 * cs);
        (x - b.x0, b.y1 - y)
    };
    let labels = face_labels(&s, d.die);
    let mut marks = Vec::new();
    for (f, poly) in net.faces.iter().enumerate() {
        let (centre, r) = incircle(poly);
        if d.die == Die::D4 {
            // A number at each corner, the corner's own, pointing at it.
            for (slot, &corner) in s.face(f).iter().enumerate() {
                let Some(&c) = poly.get(slot) else { continue };
                let at = (c.0 + (centre.0 - c.0) * 0.5, c.1 + (centre.1 - c.1) * 0.5);
                let (p, q) = (place(at), place(c));
                marks.push(Mark { label: (corner + 1).to_string(), at: p, up: (q.0 - p.0, q.1 - p.1), room: r * 0.9 });
            }
            continue;
        }
        let Some(label) = labels.get(f) else { continue };
        // Up away from the first edge, or on a d10 towards the kite's point.
        let toward = if d.die == Die::D10 {
            s.face(f).iter().position(|&i| i == 0 || Some(i) == s.opposite_corner(0)).and_then(|slot| poly.get(slot).copied())
        } else {
            None
        };
        let base = match (poly.first(), poly.get(1)) {
            (Some(a), Some(b)) => ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
            _ => centre,
        };
        let (p, q) = match toward {
            Some(t) => (place(centre), place(t)),
            None => (place(centre), place((2.0 * centre.0 - base.0, 2.0 * centre.1 - base.1))),
        };
        marks.push(Mark { label: label.clone(), at: p, up: (q.0 - p.0, q.1 - p.1), room: 2.0 * r });
    }
    Ok(Flat {
        outline: net.outline.iter().map(|&p| place(p)).collect(),
        folds: net.folds.iter().map(|&(a, b)| (place(a), place(b))).collect(),
        marks,
    })
}

/// The numbers as text, all the same size: the most the longest fits in its face.
fn numbers(marks: &[Mark], font: &str, bold: bool, share: f64) -> Vec<Shape> {
    let text = |label: &str| Text { font: font.to_owned(), bold, align: TextAlign::Centre, size: 10.0, ..Text::new(label) };
    let size = marks
        .iter()
        .map(|m| {
            let (w, h) = text(&m.label).laid().size;
            if w > 0.0 && h > 0.0 { 10.0 * m.room * share / w.hypot(h) } else { f64::INFINITY }
        })
        .fold(f64::INFINITY, f64::min);
    if !size.is_finite() {
        return Vec::new();
    }
    marks
        .iter()
        .map(|m| {
            let rotation = m.up.0.atan2(-m.up.1).to_degrees();
            Shape { rotation, ..Shape::new(Kind::Text(Text { size, ..text(&m.label) }), m.at) }
        })
        .collect()
}

/// One die: its outline to cut, its folds to score, and its numbers printed on it (as a
/// piece made as Flatten makes one), drawn with the pen, or none.
pub fn die(d: &Dice) -> Result<Vec<Shape>, String> {
    let flat = laid(d)?;
    let name = format!("{} net", d.die.label());
    let outline = template::cut(&name, &flat.outline);
    let folds = template::folds(&format!("{} folds", d.die.label()), &flat.folds);
    // How much of a face across the numbers take: less at a d4's corners, three to a face.
    let share = if d.die == Die::D4 { 0.75 } else { 0.62 };
    Ok(match d.numbers {
        Numbers::None => vec![outline, folds],
        Numbers::Pen => {
            let strokes: Vec<El> = numbers(&flat.marks, PEN_FONT, true, share).iter().flat_map(Shape::world).collect();
            let mut part = vec![outline, folds];
            if !strokes.is_empty() {
                part.push(Shape { op: Op::Draw, ..Shape::from_path(&strokes, "Numbers") });
            }
            part
        }
        Numbers::Printed => {
            let ink = games::lettering(d.colour);
            let (cx, cy) = (outline.x, outline.y);
            let here = |s: Shape| Shape { x: s.x - cx, y: s.y - cy, ..s };
            let mut parts = vec![here(Shape { name: "Faces".into(), colour: d.colour, ..outline.clone() })];
            parts.extend(
                numbers(&flat.marks, text::FALLBACK, text::styles(text::FALLBACK).0, share).into_iter().map(|s| here(Shape { colour: ink, ..s })),
            );
            let piece = Shape { parts, colour: d.colour, print: true, ..outline };
            vec![piece, Shape { colour: d.colour, ..folds }]
        }
    })
}

/// As many dice as asked for, laid out on the sheet: on a page, when they print, or in rows
/// across the material.
pub fn on_sheet(d: &Dice, sheet: &Sheet) -> Result<Pages, String> {
    let one = die(d)?;
    let parts = vec![one; d.count.clamp(1, MOST_DICE) as usize];
    games::lay_out_parts(parts, sheet, PRINTED_GAP_MM, "A die")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{Design, Material, cut, print};
    use crate::layout::LayoutSettings;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    /// The faces' outlines, edge to edge, and every edge of the solid as a pair of corners.
    fn solid_edges(s: &Solid) -> Vec<(usize, usize)> {
        let mut e: Vec<(usize, usize)> = (0..s.faces.len()).flat_map(|f| s.edges_of(f)).map(|(a, b)| (a.min(b), a.max(b))).collect();
        e.sort_unstable();
        e.dedup();
        e
    }

    #[test]
    fn each_solid_has_the_faces_and_edges_it_should() {
        // Faces, corners round each, and edges (Euler: corners − edges + faces = 2).
        for (die, corners, sides, edges) in
            [(Die::D4, 4, 3, 6), (Die::D6, 8, 4, 12), (Die::D8, 6, 3, 12), (Die::D10, 12, 4, 20), (Die::D12, 20, 5, 30), (Die::D20, 12, 3, 30)]
        {
            let s = Solid::of(die);
            assert_eq!(s.faces.len(), die.sides(), "{die:?}");
            assert_eq!(s.verts.len(), corners);
            assert!(s.faces.iter().all(|f| f.len() == sides), "{die:?}: {:?}", s.faces);
            assert_eq!(solid_edges(&s).len(), edges, "{die:?}");
            assert_eq!(corners + die.sides(), edges + 2);
            // Each edge is between exactly two faces, which go along it opposite ways round.
            for (a, b) in solid_edges(&s) {
                let along: Vec<usize> = (0..s.faces.len()).filter(|&f| s.edges_of(f).contains(&(a, b))).collect();
                let back: Vec<usize> = (0..s.faces.len()).filter(|&f| s.edges_of(f).contains(&(b, a))).collect();
                assert_eq!((along.len(), back.len()), (1, 1), "{die:?} {a}-{b}");
            }
            // Every face is the same shape: the same size, and as far from the middle.
            let flats: Vec<Vec<Point>> = (0..s.faces.len()).map(|f| flat(&s, f)).collect();
            let area = |p: &[Point]| p.iter().zip(p.iter().cycle().skip(1)).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum::<f64>() / 2.0;
            assert!(flats.iter().all(|p| area(p) > 0.0 && near(area(p), area(&flats[0]))), "{die:?}");
            let dist = |f: usize| dot(s.normal(f), s.at(s.face(f)[0]));
            assert!((0..s.faces.len()).all(|f| near(dist(f), dist(0))), "{die:?}: a fair die");
        }
    }

    #[test]
    fn each_net_folds_up_into_its_die() {
        for die in Die::ALL {
            let d = Dice { die, ..Dice::default() };
            let flat = laid(&d).unwrap();
            let (_, net) = net_of(&d).unwrap();
            let s = Solid::of(die);
            let edges = solid_edges(&s);
            // A face for each side, laid flat at its own size.
            assert_eq!(net.faces.len(), die.sides());
            // The faces folded together are next to each other on the die, and so are those
            // glued; every edge is folded or glued, and only once.
            let mut all: Vec<(usize, usize)> = net.folded.iter().chain(&net.glued).copied().collect();
            assert!(all.iter().all(|&(a, b)| s.shared(a, b).is_some()), "{die:?}");
            all.sort_unstable();
            let n = all.len();
            all.dedup();
            assert_eq!(all.len(), n, "{die:?}: an edge done twice");
            assert_eq!(n, edges.len(), "{die:?}: every edge folded or glued");
            assert_eq!(net.folded.len(), die.sides() - 1, "{die:?}: a tree of folds");
            assert_eq!(net.folds.len(), net.folded.len());
            assert_eq!(net.tabs.len(), net.glued.len(), "{die:?}: a tab for each pair glued");
            // Nothing laps over anything else.
            for (i, a) in net.faces.iter().enumerate() {
                assert!(net.faces.iter().skip(i + 1).all(|b| !overlap(a, b)), "{die:?}");
                assert!(net.tabs.iter().all(|t| !overlap(t, a)), "{die:?}");
            }
            for (i, a) in net.tabs.iter().enumerate() {
                assert!(net.tabs.iter().skip(i + 1).all(|b| !overlap(a, b)), "{die:?}");
            }
            assert_eq!(net.small_tabs, 0, "{die:?}: every tab full size");
            // The outline goes round every face's outside edges and every tab: the outside
            // edges of the faces less those folded, two corners more for each tab.
            let face_edges: usize = net.faces.iter().map(Vec::len).sum();
            assert_eq!(flat.outline.len(), face_edges - 2 * net.folds.len() + 2 * net.tabs.len(), "{die:?}");
            // Each fold is the edge two faces share, as long as the die's edges.
            let (edge, height) = d.measures();
            assert!(near(height, 25.0));
            for &(a, b) in &flat.folds {
                let len = geom::dist(a, b);
                assert!(len <= edge + 1e-6 && len > edge * 0.3, "{die:?}: {len}");
            }
        }
    }

    #[test]
    fn opposite_faces_add_up_to_one_more_than_the_sides() {
        for die in [Die::D6, Die::D8, Die::D12, Die::D20] {
            let s = Solid::of(die);
            let labels = face_labels(&s, die);
            let value = |f: usize| labels[f].trim_end_matches('.').parse::<usize>().unwrap();
            let mut seen: Vec<usize> = (0..s.faces.len()).map(value).collect();
            seen.sort_unstable();
            assert_eq!(seen, (1..=die.sides()).collect::<Vec<_>>(), "{die:?}");
            for f in 0..s.faces.len() {
                assert_eq!(value(f) + value(s.opposite(f).unwrap()), die.sides() + 1, "{die:?}");
            }
        }
        // A d6's 1, 2 and 3 go anticlockwise round the corner they meet at.
        let s = Solid::of(Die::D6);
        let labels = face_labels(&s, Die::D6);
        let face = |l: &str| labels.iter().position(|x| x == l).unwrap();
        let (one, two, three) = (face("1"), face("2"), face("3"));
        assert!(dot(cross(s.normal(one), s.normal(two)), s.normal(three)) > 0.0);
        // A d10's are 0 to 9, opposite faces adding up to 9, the even ones round one point.
        let s = Solid::of(Die::D10);
        let labels = face_labels(&s, Die::D10);
        let value = |f: usize| labels[f].trim_end_matches('.').parse::<usize>().unwrap();
        let mut seen: Vec<usize> = (0..10).map(value).collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..10).collect::<Vec<_>>());
        assert!((0..10).all(|f| value(f) + value(s.opposite(f).unwrap()) == 9));
        assert!(s.around(0).iter().all(|&f| value(f) % 2 == 0));
        assert!(labels.contains(&"6.".to_owned()) && labels.contains(&"9.".to_owned()));
    }

    #[test]
    fn a_d4_has_its_corners_numbered_three_to_a_face() {
        let flat = laid(&Dice { die: Die::D4, ..Dice::default() }).unwrap();
        assert_eq!(flat.marks.len(), 12);
        for n in 1..=4 {
            assert_eq!(flat.marks.iter().filter(|m| m.label == n.to_string()).count(), 3);
        }
    }

    #[test]
    fn a_die_is_sized_by_its_height_or_its_edge() {
        let cube = Dice { size: 20.0, by: SizeBy::Edge, ..Dice::default() };
        let (edge, height) = cube.measures();
        assert!(near(edge, 20.0) && near(height, 20.0));
        let d20 = Dice { die: Die::D20, size: 30.0, by: SizeBy::Height, ..Dice::default() };
        let (edge, height) = d20.measures();
        // An icosahedron stands about 1.51 times its edge.
        assert!(near(height, 30.0) && (edge * 1.5115 - 30.0).abs() < 0.01, "{edge}");
        let d4 = Dice { die: Die::D4, size: 30.0, by: SizeBy::Edge, ..Dice::default() };
        assert!((d4.measures().1 - 30.0 * (2.0f64 / 3.0).sqrt()).abs() < 1e-6, "a tetrahedron's height");
        assert!(die(&Dice { size: 10.0, ..Dice::default() }).unwrap_err().contains("15 mm"));
        assert!(die(&Dice { size: f64::NAN, ..Dice::default() }).is_err());
    }

    #[test]
    fn printed_dice_print_their_numbers_and_are_cut_out_where_they_printed() {
        let mut d = Design { material: Material { w: 215.9, h: 279.4 }, ..Design::default() };
        let layout = LayoutSettings::default();
        let sheet = Sheet::for_design(&d, &layout).unwrap();
        let dice = Dice { die: Die::D20, count: 2, ..Dice::default() };
        let pages = on_sheet(&dice, &sheet).unwrap();
        assert_eq!((pages.total, pages.count()), (2, 1));
        let ids = d.add_printed(pages.pages, &sheet);
        assert_eq!(ids.len(), 4);
        let printed: Vec<&Shape> = d.shapes.iter().filter(|s| s.print).collect();
        assert_eq!(printed.len(), 2);
        // Twenty numbers on each, as text, and the faces in its colour.
        let texts = printed[0].parts.iter().filter(|p| matches!(p.kind, Kind::Text(_))).count();
        assert_eq!(texts, 20);
        assert_eq!(printed[0].parts[0].colour, COLOUR);
        // Each net grouped with its folds; scored, then cut where it printed.
        assert!(d.shapes.iter().all(|s| s.group.is_some()));
        assert!(print::check(&d, &layout).is_ok());
        let steps: Vec<cut::Step> = cut::steps(&d).into_iter().map(|(s, _)| s).collect();
        assert_eq!(steps, [cut::Step::Score, cut::Step::Cut]);
    }

    #[test]
    fn numbers_drawn_with_the_pen_are_lines_drawn_before_the_folds() {
        let part = die(&Dice { die: Die::D8, numbers: Numbers::Pen, ..Dice::default() }).unwrap();
        let [outline, folds, numbers] = part.as_slice() else { panic!("{part:?}") };
        assert_eq!((outline.op, folds.op, numbers.op), (Op::Cut, Op::Score, Op::Draw));
        assert!(numbers.polys().iter().all(|p| !p.closed));
        // Inside the net.
        let ob = outline.bounds().unwrap();
        assert!(ob.contains_bounds(&numbers.bounds().unwrap()));
        let plain = die(&Dice { numbers: Numbers::None, ..Dice::default() }).unwrap();
        assert_eq!(plain.len(), 2);
    }
}
