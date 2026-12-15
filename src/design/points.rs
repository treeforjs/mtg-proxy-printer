//! Editing an outline point by point: the points it goes through, the handles that bend the
//! curves either side of each, and the pieces it's drawn in, which can be split open and
//! joined up again. The pen draws a new one the same way, a point at a time.

use super::geom::{self, Affine, El, Point};
use super::{Design, Kind, Shape};

/// Handles count as in line when the angle between them is this far from straight (its sine).
const IN_LINE: f64 = 1e-3;
/// End points closer than this, in millimetres, become one point when they're joined.
const SAME_POINT_MM: f64 = 1e-3;

pub(crate) fn add(a: Point, b: Point) -> Point {
    (a.0 + b.0, a.1 + b.1)
}

pub(crate) fn sub(a: Point, b: Point) -> Point {
    (a.0 - b.0, a.1 - b.1)
}

pub(crate) fn scale(a: Point, k: f64) -> Point {
    (a.0 * k, a.1 * k)
}

pub(crate) fn dot(a: Point, b: Point) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

fn cross(a: Point, b: Point) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

pub(crate) fn length(a: Point) -> f64 {
    a.0.hypot(a.1)
}

/// The direction of `a`, one long; None when it has none.
pub(crate) fn unit(a: Point) -> Option<Point> {
    let l = length(a);
    (l > 1e-12).then(|| scale(a, 1.0 / l))
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    add(a, scale(sub(b, a), t))
}

/// A handle that's where its point is bends nothing: it's no handle.
fn handle(at: Point, h: Point) -> Option<Point> {
    (h != at).then_some(h)
}

/// Which side of a point a handle is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The curve coming in.
    Before,
    /// The curve going out.
    After,
}

impl Side {
    pub fn other(self) -> Side {
        match self {
            Side::Before => Side::After,
            Side::After => Side::Before,
        }
    }
}

/// One point of an outline, with the handles of the curves either side of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    pub at: Point,
    /// The handle of the curve coming in; None when the outline comes in straight.
    pub before: Option<Point>,
    /// The handle of the curve going out; None when the outline goes out straight.
    pub after: Option<Point>,
    /// Its handles are kept in line, so the outline goes through it without a corner.
    pub smooth: bool,
}

impl Node {
    pub fn corner(at: Point) -> Self {
        Self { at, before: None, after: None, smooth: false }
    }

    pub fn handle(&self, side: Side) -> Option<Point> {
        match side {
            Side::Before => self.before,
            Side::After => self.after,
        }
    }

    fn handle_mut(&mut self, side: Side) -> &mut Option<Point> {
        match side {
            Side::Before => &mut self.before,
            Side::After => &mut self.after,
        }
    }

    /// Whether its handles point opposite ways, in line.
    pub fn in_line(&self) -> bool {
        let (Some(b), Some(a)) = (self.before, self.after) else { return false };
        let (u, v) = (sub(b, self.at), sub(a, self.at));
        let (lu, lv) = (length(u), length(v));
        lu > 1e-9 && lv > 1e-9 && dot(u, v) < 0.0 && cross(u, v).abs() / (lu * lv) < IN_LINE
    }

    fn moved(&self, d: Point) -> Node {
        Node { at: add(self.at, d), before: self.before.map(|h| add(h, d)), after: self.after.map(|h| add(h, d)), smooth: self.smooth }
    }

    fn mapped(&self, m: &Affine) -> Node {
        Node { at: m.apply(self.at), before: self.before.map(|h| m.apply(h)), after: self.after.map(|h| m.apply(h)), smooth: self.smooth }
    }

    /// The same point, gone through the other way.
    fn reversed(&self) -> Node {
        Node { before: self.after, after: self.before, ..*self }
    }
}

/// A stretch of outline from one point to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Line(Point, Point),
    Cubic(Point, Point, Point, Point),
}

impl Seg {
    fn between(a: &Node, b: &Node) -> Seg {
        match (a.after, b.before) {
            (None, None) => Seg::Line(a.at, b.at),
            (c1, c2) => Seg::Cubic(a.at, c1.unwrap_or(a.at), c2.unwrap_or(b.at), b.at),
        }
    }

    /// The point `t` (0–1) of the way along.
    pub fn point(&self, t: f64) -> Point {
        match *self {
            Seg::Line(a, b) => lerp(a, b, t),
            Seg::Cubic(p0, p1, p2, p3) => {
                let (a, b, c) = (lerp(p0, p1, t), lerp(p1, p2, t), lerp(p2, p3, t));
                lerp(lerp(a, b, t), lerp(b, c, t), t)
            }
        }
    }

    fn mapped(&self, m: &Affine) -> Seg {
        match *self {
            Seg::Line(a, b) => Seg::Line(m.apply(a), m.apply(b)),
            Seg::Cubic(a, b, c, d) => Seg::Cubic(m.apply(a), m.apply(b), m.apply(c), m.apply(d)),
        }
    }

    /// How far along it (0–1) it comes nearest `p`, and how near.
    fn nearest(&self, p: Point) -> (f64, f64) {
        if let Seg::Line(a, b) = *self {
            let d = sub(b, a);
            let l2 = dot(d, d);
            let t = if l2 > 0.0 { (dot(sub(p, a), d) / l2).clamp(0.0, 1.0) } else { 0.0 };
            return (t, geom::dist(p, lerp(a, b, t)));
        }
        // Look along it, then closer in round the nearest.
        const STEPS: usize = 64;
        let mut best = (0.0, f64::INFINITY);
        for i in 0..=STEPS {
            let t = i as f64 / STEPS as f64;
            let d = geom::dist(p, self.point(t));
            if d < best.1 {
                best = (t, d);
            }
        }
        let step = 1.0 / STEPS as f64;
        let (mut lo, mut hi) = ((best.0 - step).max(0.0), (best.0 + step).min(1.0));
        for _ in 0..40 {
            let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
            if geom::dist(p, self.point(a)) < geom::dist(p, self.point(b)) {
                hi = b;
            } else {
                lo = a;
            }
        }
        let t = (lo + hi) / 2.0;
        let d = geom::dist(p, self.point(t));
        if d < best.1 { (t, d) } else { best }
    }
}

/// A piece of an outline: a loop, or a line with two ends.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    pub nodes: Vec<Node>,
    pub closed: bool,
}

impl Piece {
    /// How many stretches there are between its points.
    pub fn seg_count(&self) -> usize {
        match self.nodes.len() {
            0 => 0,
            n if self.closed => n,
            n => n - 1,
        }
    }

    /// The point after point `i`: the first again after a loop's last.
    pub fn next(&self, i: usize) -> Option<usize> {
        if i + 1 < self.nodes.len() { Some(i + 1) } else { (self.closed && i < self.nodes.len()).then_some(0) }
    }

    /// The point before point `i`: a loop's last before its first.
    pub fn prev(&self, i: usize) -> Option<usize> {
        match i {
            _ if i >= self.nodes.len() => None,
            0 if self.closed => Some(self.nodes.len() - 1),
            0 => None,
            i => Some(i - 1),
        }
    }

    /// Stretch `k`, from point `k` to the next.
    pub fn seg(&self, k: usize) -> Option<Seg> {
        let a = self.nodes.get(k)?;
        let b = self.nodes.get(self.next(k)?)?;
        Some(Seg::between(a, b))
    }

    /// Whether it draws anything: a line needs two points; a loop needs two, or one with a
    /// curve that comes back round to it.
    pub fn draws(&self) -> bool {
        match self.nodes.as_slice() {
            [] => false,
            [n] => self.closed && (n.before.is_some() || n.after.is_some()),
            _ => true,
        }
    }

    /// A line's ends have nothing beyond them to bend, nor to be in line with.
    fn tidy(&mut self) {
        for n in &mut self.nodes {
            n.before = n.before.and_then(|h| handle(n.at, h));
            n.after = n.after.and_then(|h| handle(n.at, h));
        }
        if self.closed {
            return;
        }
        if let Some(first) = self.nodes.first_mut() {
            first.before = None;
            first.smooth = false;
        }
        if let Some(last) = self.nodes.last_mut() {
            last.after = None;
            last.smooth = false;
        }
    }

    /// The piece gone through the other way.
    fn reversed(&self) -> Piece {
        Piece { nodes: self.nodes.iter().rev().map(Node::reversed).collect(), closed: self.closed }
    }

    fn push_els(&self, out: &mut Vec<El>) {
        let Some(first) = self.nodes.first() else { return };
        out.push(El::Move(first.at));
        for k in 0..self.seg_count() {
            match self.seg(k) {
                Some(Seg::Line(_, b)) if self.closed && k + 1 == self.nodes.len() && b == first.at => {}
                Some(Seg::Line(_, b)) => out.push(El::Line(b)),
                Some(Seg::Cubic(_, c1, c2, b)) => out.push(El::Cubic(c1, c2, b)),
                None => {}
            }
        }
        if self.closed {
            out.push(El::Close);
        }
    }

    /// The outline of this piece alone.
    pub fn to_els(&self) -> Vec<El> {
        let mut out = Vec::new();
        if self.draws() {
            self.push_els(&mut out);
        }
        out
    }

    // ---- The pen, a point at a time ----

    /// Put down a corner point at `at`.
    pub fn place(&mut self, at: Point) {
        self.nodes.push(Node::corner(at));
    }

    /// Pull handles out of point `i`, towards `to` and as far the other way: a smooth point
    /// the curves either side go through.
    pub fn pull(&mut self, i: usize, to: Point) {
        let Some(n) = self.nodes.get_mut(i) else { return };
        if to == n.at {
            *n = Node::corner(n.at);
            return;
        }
        n.after = Some(to);
        n.before = Some(sub(scale(n.at, 2.0), to));
        n.smooth = true;
    }

    /// Whether it has enough to it to make a loop.
    pub fn can_close(&self) -> bool {
        match self.nodes.len() {
            0 | 1 => false,
            2 => self.nodes.iter().any(|n| n.before.is_some() || n.after.is_some()),
            _ => true,
        }
    }
}

/// A point of an outline: its piece, and where it is among the piece's points.
pub type At = (usize, usize);

/// An outline as points and handles, to edit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    pub pieces: Vec<Piece>,
}

impl Outline {
    /// The points of an outline. Quadratic curves become cubic ones, which draw the same.
    pub fn from_els(path: &[El]) -> Outline {
        let mut pieces = Vec::new();
        let mut cur: Option<Piece> = None;
        let (mut start, mut at) = ((0.0, 0.0), (0.0, 0.0));
        for el in path {
            let (c1, c2, p) = match *el {
                El::Move(p) => {
                    pieces.extend(cur.take());
                    cur = Some(Piece { nodes: vec![Node::corner(p)], closed: false });
                    (start, at) = (p, p);
                    continue;
                }
                El::Close => {
                    if let Some(mut piece) = cur.take() {
                        // A last point back where it started is the first point.
                        if piece.nodes.len() > 1
                            && let (Some(first), Some(last)) = (piece.nodes.first(), piece.nodes.last())
                            && geom::dist(first.at, last.at) < 1e-9
                            && let Some(last) = piece.nodes.pop()
                            && let Some(first) = piece.nodes.first_mut()
                        {
                            first.before = last.before;
                        }
                        piece.closed = true;
                        pieces.push(piece);
                    }
                    at = start;
                    continue;
                }
                El::Line(p) => (None, None, p),
                El::Quad(c, p) => (Some(lerp(at, c, 2.0 / 3.0)), Some(lerp(p, c, 2.0 / 3.0)), p),
                El::Cubic(c1, c2, p) => (Some(c1), Some(c2), p),
            };
            // Drawing on after a loop closes, with no move between, starts where it started.
            let piece = cur.get_or_insert_with(|| Piece { nodes: vec![Node::corner(at)], closed: false });
            if let Some(last) = piece.nodes.last_mut() {
                last.after = c1;
            }
            piece.nodes.push(Node { at: p, before: c2, after: None, smooth: false });
            at = p;
        }
        pieces.extend(cur);
        for piece in &mut pieces {
            piece.tidy();
            for n in &mut piece.nodes {
                n.smooth = n.in_line();
            }
        }
        pieces.retain(Piece::draws);
        Outline { pieces }
    }

    pub fn to_els(&self) -> Vec<El> {
        let mut out = Vec::new();
        for piece in self.pieces.iter().filter(|p| p.draws()) {
            piece.push_els(&mut out);
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        !self.pieces.iter().any(Piece::draws)
    }

    pub fn node(&self, (p, i): At) -> Option<&Node> {
        self.pieces.get(p)?.nodes.get(i)
    }

    fn node_mut(&mut self, (p, i): At) -> Option<&mut Node> {
        self.pieces.get_mut(p)?.nodes.get_mut(i)
    }

    /// Every point.
    pub fn every(&self) -> Vec<At> {
        self.pieces.iter().enumerate().flat_map(|(p, piece)| (0..piece.nodes.len()).map(move |i| (p, i))).collect()
    }

    /// Whether the point is an end of a line.
    pub fn is_end(&self, (p, i): At) -> bool {
        self.pieces.get(p).is_some_and(|piece| !piece.closed && piece.nodes.len() > 1 && (i == 0 || i + 1 == piece.nodes.len()))
    }

    /// The outline through `m`.
    pub fn mapped(&self, m: &Affine) -> Outline {
        let pieces = self.pieces.iter().map(|p| Piece { nodes: p.nodes.iter().map(|n| n.mapped(m)).collect(), closed: p.closed }).collect();
        Outline { pieces }
    }

    /// Move the points, their handles with them, by `d`.
    pub fn move_points(&mut self, ats: &[At], d: Point) {
        for &at in ats {
            if let Some(n) = self.node_mut(at) {
                *n = n.moved(d);
            }
        }
    }

    /// Move one handle to `to`. A smooth point's other handle turns to stay in line with it.
    pub fn move_handle(&mut self, at: At, side: Side, to: Point) {
        let Some(n) = self.node_mut(at) else { return };
        *n.handle_mut(side) = Some(to);
        if n.smooth
            && let Some(other) = n.handle(side.other())
            && let Some(dir) = unit(sub(n.at, to))
        {
            let l = geom::dist(other, n.at);
            *n.handle_mut(side.other()) = Some(add(n.at, scale(dir, l)));
        }
    }

    /// Add a point `t` (0–1) of the way along stretch `seg` of piece `piece`, without changing
    /// the outline: a curve is split in two at it (de Casteljau). Returns the new point.
    pub fn insert(&mut self, piece: usize, seg: usize, t: f64) -> Option<At> {
        let p = self.pieces.get_mut(piece)?;
        let j = p.next(seg)?;
        let s = p.seg(seg)?;
        let new = match s {
            Seg::Line(a, b) => Node::corner(lerp(a, b, t)),
            Seg::Cubic(p0, p1, p2, p3) => {
                let (p01, p12, p23) = (lerp(p0, p1, t), lerp(p1, p2, t), lerp(p2, p3, t));
                let (p012, p123) = (lerp(p01, p12, t), lerp(p12, p23, t));
                let at = lerp(p012, p123, t);
                if let Some(a) = p.nodes.get_mut(seg) {
                    a.after = handle(p0, p01);
                }
                if let Some(b) = p.nodes.get_mut(j) {
                    b.before = handle(p3, p23);
                }
                let mut n = Node { at, before: handle(at, p012), after: handle(at, p123), smooth: false };
                n.smooth = n.in_line();
                n
            }
        };
        p.nodes.insert(seg + 1, new);
        Some((piece, seg + 1))
    }

    /// Take the points out. The outline goes straight on from the point before each to the
    /// point after, bent by their handles. A piece left with nothing to draw goes too.
    pub fn delete(&mut self, ats: &[At]) {
        let mut pieces = Vec::new();
        for (p, piece) in std::mem::take(&mut self.pieces).into_iter().enumerate() {
            let nodes = piece.nodes.into_iter().enumerate().filter(|(i, _)| !ats.contains(&(p, *i))).map(|(_, n)| n).collect();
            let mut piece = Piece { nodes, closed: piece.closed };
            piece.tidy();
            if piece.draws() {
                pieces.push(piece);
            }
        }
        self.pieces = pieces;
    }

    /// Make the points corners, whose handles move on their own, or smooth, with their
    /// handles in line. A corner with no handles gets them, pointing to the points either
    /// side, so the outline rounds it.
    pub fn set_smooth(&mut self, ats: &[At], smooth: bool) {
        for &at in ats {
            let Some(piece) = self.pieces.get(at.0) else { continue };
            let near = |i: Option<usize>| i.and_then(|i| piece.nodes.get(i)).map(|n| n.at);
            let (prev, next) = (near(piece.prev(at.1)), near(piece.next(at.1)));
            let Some(n) = self.node_mut(at) else { continue };
            if !smooth {
                n.smooth = false;
                continue;
            }
            // An end of a line has only one side.
            let (Some(prev), Some(next)) = (prev, next) else { continue };
            let p = n.at;
            let dir = match (n.before, n.after) {
                (Some(b), Some(a)) if a != b => unit(sub(a, b)),
                (Some(b), _) if b != p => unit(sub(p, b)),
                (_, Some(a)) if a != p => unit(sub(a, p)),
                _ => unit(sub(next, prev)),
            };
            let Some(dir) = dir else { continue };
            let reach = |h: Option<Point>, other: Point| h.map(|h| geom::dist(h, p)).filter(|l| *l > 1e-9).unwrap_or(geom::dist(p, other) / 3.0);
            let (lb, la) = (reach(n.before, prev), reach(n.after, next));
            n.before = Some(sub(p, scale(dir, lb)));
            n.after = Some(add(p, scale(dir, la)));
            n.smooth = true;
        }
    }

    /// The stretches between the points: those with both ends among them, or else every one
    /// with an end among them. As (piece, stretch).
    pub fn segs_of(&self, ats: &[At]) -> Vec<(usize, usize)> {
        let mut both = Vec::new();
        let mut either = Vec::new();
        for (p, piece) in self.pieces.iter().enumerate() {
            for k in 0..piece.seg_count() {
                let Some(j) = piece.next(k) else { continue };
                let (a, b) = (ats.contains(&(p, k)), ats.contains(&(p, j)));
                if a && b {
                    both.push((p, k));
                } else if a || b {
                    either.push((p, k));
                }
            }
        }
        if both.is_empty() { either } else { both }
    }

    /// Make the stretches straight lines, or curves with handles to bend them by (a third of
    /// the way along from each end, so they're still straight until they're bent).
    pub fn set_straight(&mut self, segs: &[(usize, usize)], straight: bool) {
        for &(p, k) in segs {
            let Some(piece) = self.pieces.get_mut(p) else { continue };
            let Some(j) = piece.next(k) else { continue };
            let (Some(a), Some(b)) = (piece.nodes.get(k).map(|n| n.at), piece.nodes.get(j).map(|n| n.at)) else { continue };
            if let Some(n) = piece.nodes.get_mut(k) {
                if straight {
                    n.after = None;
                    n.smooth = false;
                } else if n.after.is_none() {
                    n.after = handle(a, lerp(a, b, 1.0 / 3.0));
                }
            }
            if let Some(n) = piece.nodes.get_mut(j) {
                if straight {
                    n.before = None;
                    n.smooth = false;
                } else if n.before.is_none() {
                    n.before = handle(b, lerp(a, b, 2.0 / 3.0));
                }
            }
        }
    }

    /// Bend stretch `seg` of piece `piece` so the point `t` of the way along it moves by `d`,
    /// the handles near it moving most (as drawing programs do). A straight stretch becomes a
    /// curve.
    pub fn bend(&mut self, piece: usize, seg: usize, t: f64, d: Point) {
        self.set_straight(&[(piece, seg)], false);
        let Some(j) = self.pieces.get(piece).and_then(|p| p.next(seg)) else { return };
        let (Some(a), Some(b)) = (self.node((piece, seg)).and_then(|n| n.after), self.node((piece, j)).and_then(|n| n.before)) else { return };
        let t = t.clamp(0.05, 0.95);
        let w = if t <= 1.0 / 6.0 {
            0.0
        } else if t <= 0.5 {
            ((6.0 * t - 1.0) / 2.0).powi(3) / 2.0
        } else if t <= 5.0 / 6.0 {
            (1.0 - ((6.0 * (1.0 - t) - 1.0) / 2.0).powi(3)) / 2.0 + 0.5
        } else {
            1.0
        };
        let first = scale(d, (1.0 - w) / (3.0 * t * (1.0 - t) * (1.0 - t)));
        let second = scale(d, w / (3.0 * t * t * (1.0 - t)));
        self.move_handle((piece, seg), Side::After, add(a, first));
        self.move_handle((piece, j), Side::Before, add(b, second));
    }

    /// Open the outline at each of the points: a loop becomes a line that starts and ends
    /// there, and a line breaks in two.
    pub fn split(&mut self, ats: &[At]) {
        let mut out = Vec::new();
        for (p, piece) in std::mem::take(&mut self.pieces).into_iter().enumerate() {
            let n = piece.nodes.len();
            let mut marks: Vec<usize> = ats.iter().filter(|(q, i)| *q == p && *i < n).map(|(_, i)| *i).collect();
            marks.sort_unstable();
            marks.dedup();
            let Some(&m0) = marks.first() else {
                out.push(piece);
                continue;
            };
            let (nodes, marks) = if piece.closed {
                // Opened at the first of the points: it starts there, and comes back to it.
                let mut nodes: Vec<Node> = piece.nodes.iter().skip(m0).chain(piece.nodes.iter().take(m0)).copied().collect();
                nodes.extend(nodes.first().copied());
                (nodes, marks.iter().skip(1).map(|m| m - m0).collect::<Vec<_>>())
            } else {
                (piece.nodes, marks)
            };
            let last = nodes.len().saturating_sub(1);
            let mut from = 0;
            for &m in marks.iter().filter(|&&m| m > 0 && m < last) {
                out.push(Piece { nodes: nodes.get(from..=m).unwrap_or_default().to_vec(), closed: false });
                from = m;
            }
            out.push(Piece { nodes: nodes.get(from..).unwrap_or_default().to_vec(), closed: false });
        }
        for piece in &mut out {
            piece.tidy();
        }
        out.retain(Piece::draws);
        self.pieces = out;
    }

    /// Join two ends: the two ends of one line close it into a loop, and the ends of two
    /// lines make them one. Ends in the same place become one point; otherwise a straight
    /// line joins them. Returns the point where they joined.
    pub fn join(&mut self, a: At, b: At) -> Option<At> {
        if a == b || !self.is_end(a) || !self.is_end(b) {
            return None;
        }
        let same = |x: &Node, y: &Node| geom::dist(x.at, y.at) < SAME_POINT_MM;
        if a.0 == b.0 {
            let piece = self.pieces.get_mut(a.0)?;
            if piece.nodes.len() > 2
                && let (Some(first), Some(last)) = (piece.nodes.first(), piece.nodes.last())
                && same(first, last)
                && let Some(last) = piece.nodes.pop()
                && let Some(first) = piece.nodes.first_mut()
            {
                first.before = last.before;
                first.smooth = first.in_line();
            }
            piece.closed = true;
            return Some((a.0, 0));
        }
        // The first line ends where they join, and the second starts there.
        let first = self.pieces.get(a.0)?;
        let first = if a.1 == 0 { first.reversed() } else { first.clone() };
        let second = self.pieces.get(b.0)?;
        let second = if b.1 == 0 { second.clone() } else { second.reversed() };
        let mut nodes = first.nodes;
        let mut rest = second.nodes.into_iter();
        let at = nodes.len().checked_sub(1)?;
        if let (Some(end), Some(start)) = (nodes.last_mut(), rest.as_slice().first())
            && same(end, start)
        {
            end.after = start.after;
            end.smooth = end.in_line();
            rest.next();
        }
        nodes.extend(rest);
        let (keep, gone) = (a.0.min(b.0), a.0.max(b.0));
        self.pieces.remove(gone);
        *self.pieces.get_mut(keep)? = Piece { nodes, closed: false };
        Some((keep, at))
    }

    /// The stretch nearest `p`, measured through `m` (the outline's frame to the screen's):
    /// (piece, stretch, how far along it, how near).
    pub fn nearest(&self, m: &Affine, p: Point) -> Option<(usize, usize, f64, f64)> {
        let mut best: Option<(usize, usize, f64, f64)> = None;
        for (i, piece) in self.pieces.iter().enumerate() {
            for k in 0..piece.seg_count() {
                let Some(seg) = piece.seg(k) else { continue };
                let (t, d) = seg.mapped(m).nearest(p);
                if best.is_none_or(|b| d < b.3) {
                    best = Some((i, k, t, d));
                }
            }
        }
        best
    }
}

impl Shape {
    /// Whether it has points to edit: a picture hasn't.
    pub fn has_points(&self) -> bool {
        !matches!(self.kind, Kind::Image(_))
    }

    /// The outline to edit point by point, in the shape's own frame: as it's drawn, warp and
    /// all, without the pieces Contour leaves out.
    pub fn points(&self) -> Option<Outline> {
        self.has_points().then(|| Outline::from_els(&self.outline()))
    }

    /// Make the outline the shape's own, as a path, its middle still the shape's middle so it
    /// stays where it is on the mat. The warp is part of the outline now, and the pieces left
    /// out are gone. Returns how far its middle moved, in its own frame.
    pub fn set_points(&mut self, outline: &Outline) -> Point {
        let (d, c) = geom::centred(&outline.to_els());
        (self.x, self.y) = self.matrix().apply(c);
        self.kind = Kind::Path { d };
        self.warp = None;
        self.left_out.clear();
        // What's placed on it, in its frame, stays where it was.
        let back = Affine::translate(-c.0, -c.1);
        for s in self.parts.iter_mut().chain(self.made_from.iter_mut()) {
            (s.x, s.y) = back.apply((s.x, s.y));
        }
        c
    }
}

impl Design {
    /// Give shape `id` the outline, edited point by point, keeping it where it is; with
    /// nothing left to draw, the shape goes. Returns the outline as the shape keeps it.
    pub fn set_points(&mut self, id: u64, outline: &Outline) -> Option<Outline> {
        if outline.is_empty() {
            self.delete(&[id]);
            return None;
        }
        let c = self.get_mut(id)?.set_points(outline);
        Some(outline.mapped(&Affine::translate(-c.0, -c.1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::Basic;

    fn near(a: Point, b: Point) -> bool {
        geom::dist(a, b) < 1e-6
    }

    /// Every point the outline is drawn through, flattened finely.
    fn drawn(path: &[El]) -> Vec<geom::Poly> {
        geom::flatten(path, 0.001)
    }

    /// Whether every point of `a`'s lines is on `b`'s, and the other way round.
    fn same_lines(a: &[El], b: &[El], tol: f64) -> bool {
        let (pa, pb) = (drawn(a), drawn(b));
        pa.iter().flat_map(|p| p.pts.iter()).all(|&q| geom::distance_to(&pb, q) < tol)
            && pb.iter().flat_map(|p| p.pts.iter()).all(|&q| geom::distance_to(&pa, q) < tol)
    }

    fn valid(path: &[El]) -> bool {
        // Every piece starts with a move, draws something, and only closes at its end.
        let mut drawing = false;
        let mut closed = false;
        for (i, el) in path.iter().enumerate() {
            match el {
                El::Move(_) => {
                    if i > 0 && !drawing {
                        return false;
                    }
                    (drawing, closed) = (false, false);
                }
                El::Close if closed || !drawing => return false,
                El::Close => closed = true,
                _ if closed || i == 0 => return false,
                _ => drawing = true,
            }
        }
        path.is_empty() || drawing
    }

    #[test]
    fn splitting_a_curve_keeps_its_shape() {
        let c = (El::Move((0.0, 0.0)), El::Cubic((10.0, -20.0), (30.0, 20.0), (40.0, 0.0)));
        let path = vec![c.0, c.1];
        let mut o = Outline::from_els(&path);
        let at = o.insert(0, 0, 0.3).unwrap();
        assert_eq!(at, (0, 1));
        let after = o.to_els();
        assert_eq!(after.len(), 3, "{after:?}");
        assert!(same_lines(&path, &after, 1e-3));
        // The new point is on the curve, where it was 0.3 of the way along, and smooth.
        let on = Seg::Cubic((0.0, 0.0), (10.0, -20.0), (30.0, 20.0), (40.0, 0.0)).point(0.3);
        let n = o.node(at).unwrap();
        assert!(near(n.at, on) && n.smooth);
        // A straight line gets a corner where it's clicked.
        let mut line = Outline::from_els(&[El::Move((0.0, 0.0)), El::Line((10.0, 0.0))]);
        line.insert(0, 0, 0.5);
        assert_eq!(line.to_els(), vec![El::Move((0.0, 0.0)), El::Line((5.0, 0.0)), El::Line((10.0, 0.0))]);
    }

    #[test]
    fn outlines_read_back_as_they_were() {
        for kind in [Basic::Square, Basic::Circle, Basic::Star, Basic::Heart, Basic::Line].map(Basic::kind) {
            let path = kind.outline();
            let o = Outline::from_els(&path);
            assert!(same_lines(&path, &o.to_els(), 1e-6), "{kind:?}");
        }
        // A circle's points are smooth; a square's are corners; quadratic curves draw the same.
        assert!(Outline::from_els(&geom::ellipse(10.0, 10.0)).pieces[0].nodes.iter().all(|n| n.smooth));
        assert!(Outline::from_els(&geom::rect(10.0, 10.0, 0.0)).pieces[0].nodes.iter().all(|n| !n.smooth));
        let q = vec![El::Move((0.0, 0.0)), El::Quad((5.0, 10.0), (10.0, 0.0)), El::Close];
        assert!(same_lines(&q, &Outline::from_els(&q).to_els(), 1e-6));
        // Two loops with no move between them are two pieces.
        let two = geom::parse_svg("M0 0L10 0L10 10ZL-10 0L-10 -10Z").unwrap();
        assert_eq!(Outline::from_els(&two).pieces.len(), 2);
    }

    #[test]
    fn deleting_points_keeps_a_valid_path() {
        let mut o = Outline::from_els(&geom::rect(20.0, 20.0, 0.0));
        assert_eq!(o.pieces[0].nodes.len(), 5);
        o.delete(&[(0, 1), (0, 2)]);
        let path = o.to_els();
        assert!(valid(&path), "{path:?}");
        assert_eq!(geom::flatten(&path, 0.01)[0].pts.len(), 3, "a triangle is left");
        // An end of a line: what's left is still a line.
        let mut line = Outline::from_els(&geom::parse_svg("M0 0C5 -5 10 -5 15 0L20 0L30 0").unwrap());
        line.delete(&[(0, 0)]);
        assert!(valid(&line.to_els()));
        assert_eq!(line.to_els().first(), Some(&El::Move((15.0, 0.0))));
        assert!(line.node((0, 0)).unwrap().before.is_none());
        // Down to one point there's nothing to draw, so the piece goes.
        line.delete(&[(0, 0), (0, 1)]);
        assert!(line.is_empty() && line.to_els().is_empty());
    }

    #[test]
    fn splitting_opens_a_loop_and_breaks_a_line() {
        let square = geom::rect(20.0, 20.0, 0.0);
        let mut o = Outline::from_els(&square);
        o.split(&[(0, 2)]);
        assert_eq!(o.pieces.len(), 1);
        assert!(!o.pieces[0].closed);
        assert_eq!(o.pieces[0].nodes.len(), 6, "it starts and ends at the point split");
        let path = o.to_els();
        assert!(valid(&path) && !path.contains(&El::Close));
        assert!(same_lines(&square, &path, 1e-6), "it's still drawn the same");
        // The line breaks in two at a point between its ends; at an end there's nothing to do.
        o.split(&[(0, 0), (0, 3)]);
        assert_eq!(o.pieces.len(), 2);
        assert!(valid(&o.to_els()) && same_lines(&square, &o.to_els(), 1e-6));
        // A circle opened keeps its curves.
        let circle = geom::ellipse(20.0, 20.0);
        let mut c = Outline::from_els(&circle);
        c.split(&[(0, 1)]);
        assert!(valid(&c.to_els()) && same_lines(&circle, &c.to_els(), 1e-6));
    }

    #[test]
    fn joining_closes_a_line_or_makes_two_one() {
        // A square opened, then closed again where it was opened.
        let square = geom::rect(20.0, 20.0, 0.0);
        let mut o = Outline::from_els(&square);
        o.split(&[(0, 0)]);
        let last = o.pieces[0].nodes.len() - 1;
        assert_eq!(o.join((0, 0), (0, last)), Some((0, 0)));
        assert!(o.pieces[0].closed && o.pieces[0].nodes.len() == 5, "the ends are one point again");
        assert!(valid(&o.to_els()) && same_lines(&square, &o.to_els(), 1e-6));
        // Two lines, end to end the wrong way round: one line through them all.
        let mut two = Outline::from_els(&geom::parse_svg("M0 0L10 0M20 5L10 5").unwrap());
        assert_eq!(two.join((0, 1), (1, 1)), Some((0, 1)));
        assert_eq!(two.to_els(), geom::parse_svg("M0 0L10 0L10 5L20 5").unwrap());
        // A line's ends apart: a straight line closes it.
        let mut v = Outline::from_els(&geom::parse_svg("M0 0L10 10L20 0").unwrap());
        assert!(v.join((0, 2), (0, 0)).is_some());
        assert_eq!(v.to_els(), geom::parse_svg("M0 0L10 10L20 0Z").unwrap());
        // Only ends join.
        assert!(v.join((0, 0), (0, 1)).is_none());
    }

    #[test]
    fn corners_smooth_and_stretches_straighten() {
        let mut o = Outline::from_els(&geom::rect(20.0, 20.0, 0.0));
        o.set_smooth(&[(0, 1)], true);
        let n = *o.node((0, 1)).unwrap();
        assert!(n.smooth && n.in_line(), "{n:?}");
        // Its handles are a third of the way to the points either side.
        assert!((geom::dist(n.at, n.after.unwrap()) - 20.0 / 3.0).abs() < 1e-9);
        // A smooth point's other handle follows the one moved; a corner's doesn't.
        o.move_handle((0, 1), Side::After, (20.0, -5.0));
        assert!(o.node((0, 1)).unwrap().in_line());
        o.set_smooth(&[(0, 1)], false);
        let before = o.node((0, 1)).unwrap().before;
        o.move_handle((0, 1), Side::After, (15.0, 0.0));
        assert_eq!(o.node((0, 1)).unwrap().before, before);
        // The stretches either side of the point go straight again.
        let segs = o.segs_of(&[(0, 1)]);
        assert_eq!(segs, vec![(0, 0), (0, 1)]);
        o.set_straight(&segs, true);
        assert!(o.to_els().iter().all(|e| !matches!(e, El::Cubic(..))));
        // A straight stretch made curved draws the same until it's bent.
        let line = geom::parse_svg("M0 0L30 0").unwrap();
        let mut l = Outline::from_els(&line);
        l.set_straight(&[(0, 0)], false);
        assert!(matches!(l.to_els()[1], El::Cubic(..)) && same_lines(&line, &l.to_els(), 1e-6));
        // Bent, the point grabbed goes where it's dragged.
        l.bend(0, 0, 0.5, (0.0, 10.0));
        let seg = l.pieces[0].seg(0).unwrap();
        assert!(near(seg.point(0.5), (15.0, 10.0)), "{:?}", seg.point(0.5));
    }

    #[test]
    fn the_nearest_stretch_is_found_through_the_view() {
        let o = Outline::from_els(&geom::rect(20.0, 10.0, 0.0));
        // Twice the size on screen: the right side is at x = 20.
        let m = Affine::scale(2.0, 2.0);
        let (p, k, t, d) = o.nearest(&m, (21.0, 0.0)).unwrap();
        assert_eq!((p, k), (0, 1));
        assert!((t - 0.5).abs() < 1e-9 && (d - 1.0).abs() < 1e-9);
        let curve = Outline::from_els(&geom::ellipse(20.0, 20.0));
        let (_, _, _, d) = curve.nearest(&Affine::IDENTITY, (0.0, -12.0)).unwrap();
        assert!((d - 2.0).abs() < 1e-3, "{d}");
    }

    #[test]
    fn a_shape_becomes_a_path_where_it_was() {
        for kind in [Basic::Square, Basic::Star, Basic::Heart].map(Basic::kind) {
            let mut s = Shape::new(kind, (80.0, 60.0));
            (s.rotation, s.sx) = (30.0, -1.5);
            let before = s.world();
            let o = s.points().unwrap();
            s.set_points(&o);
            assert!(matches!(s.kind, Kind::Path { .. }));
            assert!(same_lines(&before, &s.world(), 1e-6), "{:?}", s.name);
            assert_eq!((s.rotation, s.sx), (30.0, -1.5), "turned and stretched as it was");
        }
        // Warped, the warp is drawn into the outline.
        let mut s = Shape::new(Kind::Rect { w: 40.0, h: 10.0, corner: 0.0 }, (50.0, 50.0));
        s.warp = Some(crate::design::warp::Warp::default());
        let before = s.world();
        let o = s.points().unwrap();
        s.set_points(&o);
        assert!(s.warp.is_none() && same_lines(&before, &s.world(), 1e-6));
        // A picture has no points.
        use crate::design::picture::{self, Picture};
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([200, 0, 0, 255]));
        let p = Picture::from_bytes(picture::tests::png(&img, None)).unwrap();
        assert!(Shape::new(Kind::Image(p), (0.0, 0.0)).points().is_none());
    }

    #[test]
    fn moving_one_point_moves_only_that_point() {
        let mut d = Design::default();
        let id = d.add(Shape { rotation: 90.0, ..Shape::new(Kind::Rect { w: 20.0, h: 10.0, corner: 0.0 }, (50.0, 50.0)) });
        let s = d.get(id).unwrap().clone();
        let o = s.points().unwrap();
        let world =
            |s: &Shape, o: &Outline| o.mapped(&s.matrix()).every().iter().map(|&at| o.mapped(&s.matrix()).node(at).unwrap().at).collect::<Vec<_>>();
        let before = world(&s, &o);
        let mut moved = o.clone();
        moved.move_points(&[(0, 2)], (3.0, 4.0));
        let kept = d.set_points(id, &moved).unwrap();
        let after = world(d.get(id).unwrap(), &kept);
        assert_eq!(before.len(), after.len());
        for (i, (a, b)) in before.iter().zip(&after).enumerate() {
            if i == 2 {
                // (3, 4) along the shape's own sides, turned a quarter: (-4, 3) on the mat.
                assert!(near(*b, (a.0 - 4.0, a.1 + 3.0)), "{a:?} {b:?}");
            } else {
                assert!(near(*a, *b), "point {i} moved: {a:?} {b:?}");
            }
        }
        // What the shape keeps reads back as the outline kept.
        assert_eq!(d.get(id).unwrap().points().unwrap().to_els(), kept.to_els());
        // Deleting every point deletes the shape.
        assert!(d.set_points(id, &Outline::default()).is_none() && d.get(id).is_none());
    }

    #[test]
    fn the_pen_makes_corners_and_curves() {
        let mut pen = Piece::default();
        pen.place((0.0, 0.0));
        pen.place((10.0, 0.0));
        pen.pull(1, (12.0, 5.0));
        pen.place((20.0, 0.0));
        assert_eq!(
            pen.to_els(),
            vec![El::Move((0.0, 0.0)), El::Cubic((0.0, 0.0), (8.0, -5.0), (10.0, 0.0)), El::Cubic((12.0, 5.0), (20.0, 0.0), (20.0, 0.0))]
        );
        assert!(pen.nodes[1].smooth && pen.can_close());
        pen.closed = true;
        assert_eq!(pen.to_els().last(), Some(&El::Close));
        assert!(valid(&pen.to_els()));
        // Pulling nowhere leaves a corner.
        let mut two = Piece::default();
        two.place((0.0, 0.0));
        two.pull(0, (0.0, 0.0));
        two.place((5.0, 0.0));
        assert!(!two.can_close());
        assert_eq!(two.to_els(), vec![El::Move((0.0, 0.0)), El::Line((5.0, 0.0))]);
    }
}
