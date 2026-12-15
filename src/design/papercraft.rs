//! Papercraft from a 3D model: an OBJ or STL file unfolded into flat pieces to cut, fold and
//! glue. Neighbouring triangles that lie flat together are joined into one face first, so a
//! box is six faces rather than twelve triangles. Each piece grows from its biggest face
//! across the longest edges it can fold along, and when the next face would land on one
//! already laid, that edge is cut instead and the face waits for another piece. Every edge
//! of the model is then a fold, scored, or a cut with the same number on both sides and a
//! glue tab on one of them. Folds are mountains (the print outside, folding away from you)
//! or valleys. The pieces print, then cut, with their numbers and folds printed on them;
//! or they're cut from plain card with the numbers drawn with a pen.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use super::boolean::{self, Area};
use super::games::{self, Pages, Sheet};
use super::geom::{self, Affine, Bounds, El, Point};
use super::text::{self, Text, TextAlign};
use super::{Kind, Op, Shape, render};

/// The kinds of file a model is read from, by extension.
pub const EXTENSIONS: [&str; 2] = ["obj", "stl"];
/// The most faces a model can have once its flat parts are joined: past this it's more
/// pieces and more gluing than paper is worth, and slow to unfold.
pub const MOST_FACES: usize = 600;
/// The most triangles read from a file, before any are joined.
const MOST_TRIANGLES: usize = 200_000;
/// Neighbouring triangles closer to flat than this, in degrees, are one face.
const FLAT_DEGREES: f64 = 0.05;
/// How close two corners of a piece are to be the same corner, in millimetres.
const SAME_MM: f64 = 1e-3;
/// How big a model can be made: its longest side, in millimetres.
pub const SIZE_RANGE: (f64, f64) = (20.0, 2000.0);
/// How deep glue tabs can be, in millimetres.
pub const TAB_RANGE: (f64, f64) = (2.0, 20.0);
/// The room left between pieces.
const PIECE_GAP_MM: f64 = 3.0;
/// The width of a printed fold line.
const PRINTED_LINE_MM: f64 = 0.3;

type V3 = [f64; 3];
/// A face of a model, and one of its edges: from its corner of that number to the next.
pub type Side = (usize, usize);

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}

fn unit(a: V3) -> V3 {
    let n = norm(a);
    if n > 0.0 { a.map(|v| v / n) } else { [0.0; 3] }
}

/// The normal of a loop of points, as long as twice the area it encloses (Newell's way, which
/// holds for loops that aren't quite flat).
fn newell(pts: impl Iterator<Item = V3> + Clone) -> V3 {
    let mut n = [0.0; 3];
    for (a, b) in pts.clone().zip(pts.cycle().skip(1)) {
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

/// Whether a path is a model to unfold.
pub fn is_model(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

fn too_many_triangles() -> String {
    format!("This model has more than {MOST_TRIANGLES} triangles. Make a simpler version of it in a 3D program (fewer faces), and open that.")
}

/// The triangles of an OBJ file: each face, its corners in order, split into triangles.
pub fn obj(text: &str) -> Result<Vec<[V3; 3]>, String> {
    let bad = |n: usize, what: &str| format!("This OBJ file can't be read: line {n} {what}.");
    let mut verts: Vec<V3> = Vec::new();
    let mut tris = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("v") => {
                let mut p = [0.0; 3];
                for c in &mut p {
                    *c = words
                        .next()
                        .and_then(|w| w.parse::<f64>().ok())
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| bad(n + 1, "has a point that isn't three numbers"))?;
                }
                verts.push(p);
            }
            Some("f") => {
                let mut corners = Vec::new();
                for w in words {
                    let i: i64 = w.split('/').next().and_then(|i| i.parse().ok()).ok_or_else(|| bad(n + 1, "has a face that isn't numbers"))?;
                    let at = if i < 0 { i64::try_from(verts.len()).unwrap_or(i64::MAX) + i } else { i - 1 };
                    let p =
                        usize::try_from(at).ok().and_then(|at| verts.get(at)).copied().ok_or_else(|| bad(n + 1, "has a corner that isn't there"))?;
                    corners.push(p);
                }
                tris.extend(triangulate(&corners));
                if tris.len() > MOST_TRIANGLES {
                    return Err(too_many_triangles());
                }
            }
            _ => {}
        }
    }
    if tris.is_empty() { Err("There are no faces in this OBJ file.".into()) } else { Ok(tris) }
}

/// A face of any number of corners split into triangles that keep its way round: cut off a
/// corner at a time where nothing else is inside the triangle it makes.
fn triangulate(pts: &[V3]) -> Vec<[V3; 3]> {
    match pts {
        [] | [_] | [_, _] => return Vec::new(),
        [a, b, c] => return vec![[*a, *b, *c]],
        _ => {}
    }
    let n = newell(pts.iter().copied());
    // Flat on the plane the face faces most, the right way round.
    let (ax, ay, az) = (n[0].abs(), n[1].abs(), n[2].abs());
    let (flat, sign): (Vec<Point>, f64) = if ax >= ay && ax >= az {
        (pts.iter().map(|p| (p[1], p[2])).collect(), n[0].signum())
    } else if ay >= az {
        (pts.iter().map(|p| (p[2], p[0])).collect(), n[1].signum())
    } else {
        (pts.iter().map(|p| (p[0], p[1])).collect(), n[2].signum())
    };
    let at = |i: usize| flat.get(i).copied().unwrap_or_default();
    let turn = |a: Point, b: Point, c: Point| ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)) * sign;
    let mut left: Vec<usize> = (0..pts.len()).collect();
    let mut out: Vec<[usize; 3]> = Vec::new();
    while left.len() > 3 {
        let m = left.len();
        let corner = |k: usize| left.get(k % m).copied().unwrap_or(0);
        let ear = (0..m).find(|&k| {
            let (i, j, l) = (corner(k + m - 1), corner(k), corner(k + 1));
            let (a, b, c) = (at(i), at(j), at(l));
            turn(a, b, c) > 0.0
                && !left.iter().any(|&o| {
                    let p = at(o);
                    // Inside it or on its edge: a corner on the cut would leave a tangle.
                    o != i && o != j && o != l && p != a && p != b && p != c && turn(a, b, p) >= 0.0 && turn(b, c, p) >= 0.0 && turn(c, a, p) >= 0.0
                })
        });
        let Some(k) = ear else { break };
        out.push([corner(k + m - 1), corner(k), corner(k + 1)]);
        left.remove(k);
    }
    // What's left (a triangle, or a tangle with no ear) as a fan.
    if let Some((&first, rest)) = left.split_first() {
        out.extend(rest.windows(2).filter_map(|w| match w {
            [a, b] => Some([first, *a, *b]),
            _ => None,
        }));
    }
    let p = |i: usize| pts.get(i).copied().unwrap_or_default();
    out.into_iter().map(|[a, b, c]| [p(a), p(b), p(c)]).collect()
}

/// The triangles of an STL file, binary or text.
pub fn stl(data: &[u8]) -> Result<Vec<[V3; 3]>, String> {
    let count = data.get(80..84).and_then(|b| <[u8; 4]>::try_from(b).ok()).map(|b| u32::from_le_bytes(b) as usize);
    let exact = count.is_some_and(|n| n.checked_mul(50).and_then(|b| b.checked_add(84)) == Some(data.len()));
    let text = data.trim_ascii_start().starts_with(b"solid");
    let tris = match count {
        Some(n) if exact || !text => stl_binary(data, n)?,
        _ if text => stl_text(&String::from_utf8_lossy(data))?,
        _ => return Err("This isn't an STL file.".into()),
    };
    if tris.is_empty() { Err("There are no faces in this STL file.".into()) } else { Ok(tris) }
}

fn stl_binary(data: &[u8], n: usize) -> Result<Vec<[V3; 3]>, String> {
    if n > MOST_TRIANGLES {
        return Err(too_many_triangles());
    }
    let float = |rec: &[u8], at: usize| rec.get(at..at + 4).and_then(|b| <[u8; 4]>::try_from(b).ok()).map(|b| f64::from(f32::from_le_bytes(b)));
    let short = || "This STL file is cut short.".to_owned();
    let mut tris = Vec::with_capacity(n);
    for k in 0..n {
        let rec = data.get(84 + 50 * k..84 + 50 * k + 50).ok_or_else(short)?;
        let mut tri = [[0.0; 3]; 3];
        for (c, corner) in tri.iter_mut().enumerate() {
            for (d, v) in corner.iter_mut().enumerate() {
                *v = float(rec, 12 + 12 * c + 4 * d).filter(|v| v.is_finite()).ok_or_else(short)?;
            }
        }
        tris.push(tri);
    }
    Ok(tris)
}

fn stl_text(text: &str) -> Result<Vec<[V3; 3]>, String> {
    let mut words = text.split_whitespace();
    let mut pts: Vec<V3> = Vec::new();
    while let Some(w) = words.next() {
        if w.eq_ignore_ascii_case("vertex") {
            let mut p = [0.0; 3];
            for c in &mut p {
                *c = words
                    .next()
                    .and_then(|w| w.parse::<f64>().ok())
                    .filter(|v| v.is_finite())
                    .ok_or("This STL file can't be read: a corner isn't three numbers.")?;
            }
            pts.push(p);
            if pts.len() > 3 * MOST_TRIANGLES {
                return Err(too_many_triangles());
            }
        }
    }
    Ok(pts.as_chunks::<3>().0.to_vec())
}

/// Corners shared by triangles, and the triangles by their corners.
#[derive(Debug, Default)]
struct Mesh {
    verts: Vec<V3>,
    tris: Vec<[usize; 3]>,
}

impl Mesh {
    fn vert(&self, i: usize) -> V3 {
        self.verts.get(i).copied().unwrap_or_default()
    }
}

fn sides([a, b, c]: [usize; 3]) -> [(usize, usize); 3] {
    [(a, b), (b, c), (c, a)]
}

fn key(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

/// Triangles' corners made one where they're in the same place (an STL file repeats them for
/// each triangle), leaving out triangles with no area and any that's there twice.
fn weld(tris: &[[V3; 3]]) -> Mesh {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in tris.iter().flatten() {
        for ((l, h), v) in lo.iter_mut().zip(hi.iter_mut()).zip(p) {
            *l = l.min(*v);
            *h = h.max(*v);
        }
    }
    let diag = norm(sub(hi, lo)).max(1e-9);
    let tol = diag * 1e-7;
    let cell = |p: V3| p.map(|v| (v / tol).round() as i64);
    let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    let mut mesh = Mesh::default();
    let mut seen = HashSet::new();
    for tri in tris {
        let mut ids = [0; 3];
        for (id, p) in ids.iter_mut().zip(tri) {
            let c = cell(*p);
            let mut found = None;
            'near: for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        for &i in grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]).into_iter().flatten() {
                            if norm(sub(mesh.vert(i), *p)) <= tol * 2.0 {
                                found = Some(i);
                                break 'near;
                            }
                        }
                    }
                }
            }
            *id = found.unwrap_or_else(|| {
                mesh.verts.push(*p);
                grid.entry(c).or_default().push(mesh.verts.len() - 1);
                mesh.verts.len() - 1
            });
        }
        let [a, b, c] = ids;
        let area2 = norm(cross(sub(mesh.vert(b), mesh.vert(a)), sub(mesh.vert(c), mesh.vert(a))));
        let mut sorted = ids;
        sorted.sort_unstable();
        if a != b && b != c && a != c && area2 > diag * diag * 1e-12 && seen.insert(sorted) {
            mesh.tris.push(ids);
        }
    }
    mesh
}

/// The triangles using each edge, whichever way round.
fn edge_users(tris: &[[usize; 3]]) -> HashMap<(usize, usize), Vec<usize>> {
    let mut users: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (t, tri) in tris.iter().enumerate() {
        for (a, b) in sides(*tri) {
            users.entry(key(a, b)).or_default().push(t);
        }
    }
    users
}

/// Every triangle turned to go the same way round as its neighbours, and each part of the
/// model the way round that has its faces facing out.
fn orient(mesh: &mut Mesh) {
    let users = edge_users(&mesh.tris);
    let mut seen = vec![false; mesh.tris.len()];
    for start in 0..mesh.tris.len() {
        if seen.get(start).copied().unwrap_or(true) {
            continue;
        }
        if let Some(s) = seen.get_mut(start) {
            *s = true;
        }
        let mut part = vec![start];
        let mut queue = VecDeque::from([start]);
        while let Some(t) = queue.pop_front() {
            let Some(&tri) = mesh.tris.get(t) else { continue };
            for (a, b) in sides(tri) {
                let Some([u, v]) = users.get(&key(a, b)).and_then(|us| <[usize; 2]>::try_from(us.as_slice()).ok()) else { continue };
                let other = if u == t { v } else { u };
                if seen.get(other).copied().unwrap_or(true) {
                    continue;
                }
                // Going the same way along the edge as this one, it's the wrong way round.
                if let Some(o) = mesh.tris.get_mut(other)
                    && sides(*o).contains(&(a, b))
                {
                    o.swap(1, 2);
                }
                if let Some(s) = seen.get_mut(other) {
                    *s = true;
                }
                part.push(other);
                queue.push_back(other);
            }
        }
        let volume: f64 = part.iter().filter_map(|&t| mesh.tris.get(t)).map(|&[a, b, c]| dot(mesh.vert(a), cross(mesh.vert(b), mesh.vert(c)))).sum();
        if volume < 0.0 {
            for &t in &part {
                if let Some(tri) = mesh.tris.get_mut(t) {
                    tri.swap(1, 2);
                }
            }
        }
    }
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while let Some(&p) = parent.get(i) {
        if p == i {
            break;
        }
        let up = parent.get(p).copied().unwrap_or(p);
        if let Some(slot) = parent.get_mut(i) {
            *slot = up;
        }
        i = up;
    }
    i
}

/// The faces of the model: triangles that lie flat together joined into one, each the
/// corners round it, anticlockwise seen from outside. Flat parts with holes in them, or
/// that only touch at a corner, stay as their triangles.
fn rings(mesh: &Mesh) -> Vec<Vec<usize>> {
    let normals: Vec<V3> = mesh.tris.iter().map(|&[a, b, c]| unit(cross(sub(mesh.vert(b), mesh.vert(a)), sub(mesh.vert(c), mesh.vert(a))))).collect();
    let mut parent: Vec<usize> = (0..mesh.tris.len()).collect();
    let flat = FLAT_DEGREES.to_radians().cos();
    for us in edge_users(&mesh.tris).values() {
        if let [a, b] = us.as_slice()
            && let (Some(na), Some(nb)) = (normals.get(*a), normals.get(*b))
            && dot(*na, *nb) >= flat
        {
            let (ra, rb) = (root(&mut parent, *a), root(&mut parent, *b));
            if let Some(p) = parent.get_mut(ra.max(rb)) {
                *p = ra.min(rb);
            }
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut slot: HashMap<usize, usize> = HashMap::new();
    for t in 0..mesh.tris.len() {
        let r = root(&mut parent, t);
        let g = *slot.entry(r).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        if let Some(group) = groups.get_mut(g) {
            group.push(t);
        }
    }
    let mut out = Vec::new();
    for g in groups {
        match ring_of(mesh, &g) {
            Some(ring) => out.push(ring),
            None => out.extend(g.iter().filter_map(|&t| mesh.tris.get(t)).map(|t| t.to_vec())),
        }
    }
    out
}

/// The one loop of edges round a flat group of triangles, if it has just one.
fn ring_of(mesh: &Mesh, group: &[usize]) -> Option<Vec<usize>> {
    if let [t] = group {
        return mesh.tris.get(*t).map(|t| t.to_vec());
    }
    let edges: HashSet<(usize, usize)> = group.iter().filter_map(|&t| mesh.tris.get(t)).flat_map(|&t| sides(t)).collect();
    let mut next: HashMap<usize, usize> = HashMap::new();
    for &(a, b) in &edges {
        if !edges.contains(&(b, a)) && next.insert(a, b).is_some() {
            return None;
        }
    }
    let &start = next.keys().min()?;
    let mut ring = vec![start];
    let mut at = start;
    loop {
        let &n = next.get(&at)?;
        if n == start {
            break;
        }
        ring.push(n);
        at = n;
        if ring.len() > next.len() {
            return None;
        }
    }
    (ring.len() == next.len() && ring.len() >= 3).then_some(ring)
}

/// Each edge of each face (from its corner `i` to the next), and the face and edge on the
/// other side of it, if there's one.
fn pairs(rings: &[Vec<usize>]) -> Vec<Vec<Option<(usize, usize)>>> {
    let mut by: HashMap<(usize, usize), (Vec<Side>, Vec<Side>)> = HashMap::new();
    for (f, ring) in rings.iter().enumerate() {
        for (i, (a, b)) in ring_sides(ring).enumerate() {
            let e = by.entry(key(a, b)).or_default();
            if a < b { e.0.push((f, i)) } else { e.1.push((f, i)) }
        }
    }
    let mut out: Vec<Vec<Option<(usize, usize)>>> = rings.iter().map(|r| vec![None; r.len()]).collect();
    for (along, back) in by.values() {
        for (&x, &y) in along.iter().zip(back) {
            if let Some(slot) = out.get_mut(x.0).and_then(|f| f.get_mut(x.1)) {
                *slot = Some(y);
            }
            if let Some(slot) = out.get_mut(y.0).and_then(|f| f.get_mut(y.1)) {
                *slot = Some(x);
            }
        }
    }
    out
}

fn ring_sides(ring: &[usize]) -> impl Iterator<Item = (usize, usize)> + '_ {
    ring.iter().copied().zip(ring.iter().copied().cycle().skip(1))
}

/// A face of the model.
#[derive(Clone, Debug)]
struct Face {
    /// Its corners, anticlockwise seen from outside.
    ring: Vec<usize>,
    /// Which way it faces, out of the model.
    normal: V3,
    area: f64,
    /// The face and edge across each of its edges.
    next: Vec<Option<(usize, usize)>>,
}

/// A model as faces, ready to unfold, in the units of its file.
#[derive(Debug)]
pub struct Solid {
    verts: Vec<V3>,
    faces: Vec<Face>,
    /// The longest side of the box round it.
    longest: f64,
}

impl Solid {
    /// The model made of these triangles, its flat parts joined into faces.
    pub fn of(tris: &[[V3; 3]]) -> Result<Solid, String> {
        if tris.len() > MOST_TRIANGLES {
            return Err(too_many_triangles());
        }
        let mut mesh = weld(tris);
        if mesh.tris.is_empty() {
            return Err("There are no faces in this model with any area to them.".into());
        }
        orient(&mut mesh);
        let rings = rings(&mesh);
        if rings.len() > MOST_FACES {
            return Err(format!(
                "This model has {} faces, even with its flat parts joined. Papercraft takes up to {MOST_FACES}: make a simpler version of it in a 3D program (fewer faces), and open that.",
                rings.len()
            ));
        }
        let rings = tidy(&mesh, rings);
        let next = pairs(&rings);
        let faces = rings
            .into_iter()
            .zip(next)
            .map(|(ring, next)| {
                let n = newell(ring.iter().map(|&i| mesh.vert(i)));
                Face { normal: unit(n), area: norm(n) / 2.0, ring, next }
            })
            .collect();
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &mesh.verts {
            for ((l, h), v) in lo.iter_mut().zip(hi.iter_mut()).zip(p) {
                *l = l.min(*v);
                *h = h.max(*v);
            }
        }
        let longest = sub(hi, lo).into_iter().fold(0.0, f64::max);
        Ok(Solid { verts: mesh.verts, faces, longest })
    }

    /// How many faces it has.
    pub fn faces(&self) -> usize {
        self.faces.len()
    }

    /// How big it is: the sides of the box round it, in the units of its file.
    pub fn longest(&self) -> f64 {
        self.longest
    }

    fn vert(&self, i: usize) -> V3 {
        self.verts.get(i).copied().unwrap_or_default()
    }

    /// The face laid flat on its own, `scale` times its size, as seen from outside: its first
    /// corner at the origin and its first edge along the x-axis (y up).
    fn flat(&self, f: &Face, scale: f64) -> Vec<Point> {
        let o = f.ring.first().map_or([0.0; 3], |&i| self.vert(i));
        let e = unit(sub(f.ring.get(1).map_or(o, |&i| self.vert(i)), o));
        let q = cross(f.normal, e);
        f.ring
            .iter()
            .map(|&i| {
                let d = sub(self.vert(i), o);
                (dot(d, e) * scale, dot(d, q) * scale)
            })
            .collect()
    }

    /// Which way the edge `i` of face `f` folds, to the face `g` across it.
    fn crease(&self, f: usize, i: usize, g: usize) -> Crease {
        let (Some(ff), Some(gf)) = (self.faces.get(f), self.faces.get(g)) else { return Crease::Flat };
        if dot(ff.normal, gf.normal) >= FLAT_DEGREES.to_radians().cos() {
            return Crease::Flat;
        }
        let m = ff.ring.len();
        let (a, b) = (ff.ring.get(i).map_or([0.0; 3], |&v| self.vert(v)), ff.ring.get((i + 1) % m).map_or([0.0; 3], |&v| self.vert(v)));
        // Bent away from the outside along an edge that runs anticlockwise round `f`, it's
        // a corner sticking out.
        if dot(cross(ff.normal, gf.normal), sub(b, a)) >= 0.0 { Crease::Mountain } else { Crease::Valley }
    }
}

/// The faces with corners in the middle of a straight edge left out, where the edge has the
/// same face on the other side all along it (or none): the edge is one fold or cut.
fn tidy(mesh: &Mesh, rings: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
    let next = pairs(&rings);
    rings
        .iter()
        .zip(&next)
        .map(|(ring, across)| {
            let m = ring.len();
            let corner = |k: usize| ring.get(k % m).copied().unwrap_or(0);
            let face = |k: usize| across.get(k % m).copied().flatten().map(|(g, _)| g);
            let kept: Vec<usize> = (0..m)
                .filter(|&k| {
                    let (a, b, c) = (mesh.vert(corner(k + m - 1)), mesh.vert(corner(k)), mesh.vert(corner(k + 1)));
                    let (u, v) = (sub(b, a), sub(c, b));
                    let straight = norm(cross(u, v)) <= 1e-7 * norm(u) * norm(v) && dot(u, v) > 0.0;
                    !(straight && face(k + m - 1) == face(k))
                })
                .map(corner)
                .collect();
            if kept.len() >= 3 { kept } else { ring.clone() }
        })
        .collect()
}

/// Which way an edge folds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crease {
    /// The corner sticks out: folded away from you with the outside up.
    Mountain,
    /// The corner goes in: folded towards you.
    Valley,
    /// No fold at all: the faces lie flat together.
    Flat,
}

/// What becomes of an edge of the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    /// Folded: the faces either side are in one piece.
    Fold(Crease),
    /// Cut, and glued back together: the same number on both sides, a tab on one.
    Glued(u32),
    /// Cut, with nothing on the other side (the model's open there).
    Open,
}

/// A number printed or drawn on a piece.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: String,
    /// Where its middle is, which way is up for it (a unit vector), and its font size.
    pub at: Point,
    pub up: Point,
    pub size: f64,
    /// The piece's own number, rather than an edge's.
    pub piece: bool,
}

/// One piece of the net, flat, in millimetres (y down, as on the mat).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetPiece {
    /// Its faces: which face of the model each is, and its corners.
    pub faces: Vec<(usize, Vec<Point>)>,
    /// Its glue tabs, each its four corners, the first two on the edge it folds along.
    pub tabs: Vec<Vec<Point>>,
    /// The line round it all, to cut.
    pub outline: Vec<El>,
    pub folds: Vec<(Point, Point, Crease)>,
    pub labels: Vec<Label>,
}

/// A model unfolded: its pieces, and what became of each edge (each edge once, as the face
/// and edge on one side, and on the other if there's one).
#[derive(Clone, Debug, Default)]
pub struct Net {
    pub pieces: Vec<NetPiece>,
    pub joins: Vec<(Side, Option<Side>, Join)>,
}

/// An edge to try folding along: the longest first.
#[derive(PartialEq)]
struct Hinge {
    length: f64,
    face: usize,
    edge: usize,
}

impl Eq for Hinge {}

impl Ord for Hinge {
    fn cmp(&self, o: &Self) -> Ordering {
        self.length.total_cmp(&o.length).then(o.face.cmp(&self.face)).then(o.edge.cmp(&self.edge))
    }
}

impl PartialOrd for Hinge {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

fn edge_of(pts: &[Point], i: usize) -> Option<(Point, Point)> {
    Some((*pts.get(i)?, *pts.get((i + 1) % pts.len().max(1))?))
}

/// The face `to` (flat on its own) turned and moved so its edge `j` lies along edge `i` of
/// the face `from` (as laid), on the other side of it.
fn hinge(from: &[Point], i: usize, to: &[Point], j: usize) -> Option<Vec<Point>> {
    let (pu, pv) = edge_of(from, i)?;
    // The same edge goes the other way round the face across it.
    let (lv, lu) = edge_of(to, j)?;
    let a = (pu.1 - pv.1).atan2(pu.0 - pv.0) - (lu.1 - lv.1).atan2(lu.0 - lv.0);
    let (s, c) = a.sin_cos();
    let turn = |p: Point| (c * p.0 - s * p.1, s * p.0 + c * p.1);
    let r = turn(lv);
    let (tx, ty) = (pv.0 - r.0, pv.1 - r.1);
    Some(to.iter().map(|&p| turn(p)).map(|(x, y)| (x + tx, y + ty)).collect())
}

/// What a piece covers so far, a loop at a time, to keep the next from landing on it.
#[derive(Default)]
struct Cover {
    loops: Vec<(Bounds, Area)>,
}

impl Cover {
    fn area(pts: &[Point]) -> Area {
        vec![pts.iter().map(|p| [p.0, p.1]).collect()]
    }

    fn hits(&self, pts: &[Point]) -> bool {
        let Some(b) = Bounds::of_points(pts) else { return false };
        let a = Self::area(pts);
        self.loops.iter().any(|(ob, o)| ob.expand(-SAME_MM).intersects(&b.expand(-SAME_MM)) && boolean::size(&boolean::intersection(&a, o)) > 0.0)
    }

    fn add(&mut self, pts: &[Point]) {
        if let Some(b) = Bounds::of_points(pts) {
            self.loops.push((b, Self::area(pts)));
        }
    }
}

/// A glue tab on edge `i` of a face (as laid, anticlockwise), `h` deep, its ends slanting in.
fn tab_on(face: &[Point], i: usize, h: f64) -> Option<Vec<Point>> {
    let (p0, p1) = edge_of(face, i)?;
    let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
    let len = dx.hypot(dy);
    if len < 1e-6 {
        return None;
    }
    let (ux, uy) = (dx / len, dy / len);
    // Outside the face: to the right going round it anticlockwise.
    let (ox, oy) = (uy, -ux);
    let h = h.min(len * 0.45);
    let inset = h.min(len * 0.4);
    Some(vec![p0, p1, (p1.0 + ox * h - ux * inset, p1.1 + oy * h - uy * inset), (p0.0 + ox * h + ux * inset, p0.1 + oy * h + uy * inset)])
}

/// The middle of a loop's area, or of its corners when it has none.
fn centroid(pts: &[Point]) -> Point {
    let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
    for (p, q) in pts.iter().zip(pts.iter().cycle().skip(1)) {
        let c = p.0 * q.1 - q.0 * p.1;
        a += c;
        cx += (p.0 + q.0) * c;
        cy += (p.1 + q.1) * c;
    }
    if a.abs() > 1e-12 {
        (cx / (3.0 * a), cy / (3.0 * a))
    } else {
        let n = pts.len().max(1) as f64;
        (pts.iter().map(|p| p.0).sum::<f64>() / n, pts.iter().map(|p| p.1).sum::<f64>() / n)
    }
}

/// Unfold the model with its longest side `size` millimetres, with tabs `tab` deep.
pub fn unfold(solid: &Solid, size: f64, tab: f64) -> Net {
    let scale = size / solid.longest.max(1e-12);
    let faces = &solid.faces;
    let local: Vec<Vec<Point>> = faces.iter().map(|f| solid.flat(f, scale)).collect();
    let mut placed: Vec<Option<(usize, Vec<Point>)>> = vec![None; faces.len()];
    let mut members: Vec<Vec<usize>> = Vec::new();
    let mut covers: Vec<Cover> = Vec::new();
    let mut order: Vec<usize> = (0..faces.len()).collect();
    let area = |f: usize| faces.get(f).map_or(0.0, |f| f.area);
    order.sort_by(|&a, &b| area(b).total_cmp(&area(a)).then(a.cmp(&b)));
    let length = |pts: &[Point], i: usize| edge_of(pts, i).map_or(0.0, |(a, b)| geom::dist(a, b));
    for seed in order {
        if placed.get(seed).is_none_or(Option::is_some) {
            continue;
        }
        let piece = members.len();
        let Some(pts) = local.get(seed).cloned() else { continue };
        let mut cover = Cover::default();
        cover.add(&pts);
        let mut heap = BinaryHeap::new();
        for i in 0..pts.len() {
            heap.push(Hinge { length: length(&pts, i), face: seed, edge: i });
        }
        if let Some(slot) = placed.get_mut(seed) {
            *slot = Some((piece, pts));
        }
        let mut these = vec![seed];
        while let Some(Hinge { face, edge, .. }) = heap.pop() {
            let Some((g, j)) = faces.get(face).and_then(|f| f.next.get(edge)).copied().flatten() else { continue };
            if placed.get(g).is_none_or(Option::is_some) {
                continue;
            }
            let Some(Some((_, from))) = placed.get(face) else { continue };
            let Some(pts) = local.get(g).and_then(|to| hinge(from, edge, to, j)) else { continue };
            if cover.hits(&pts) {
                continue;
            }
            cover.add(&pts);
            for i in 0..pts.len() {
                heap.push(Hinge { length: length(&pts, i), face: g, edge: i });
            }
            if let Some(slot) = placed.get_mut(g) {
                *slot = Some((piece, pts));
            }
            these.push(g);
        }
        members.push(these);
        covers.push(cover);
    }
    let laid = |f: usize| placed.get(f).and_then(Option::as_ref);
    let same = |a: Point, b: Point| geom::dist(a, b) <= SAME_MM;
    // What becomes of each edge, numbering the cut ones.
    let mut joins = Vec::new();
    let mut number = 0;
    for (f, face) in faces.iter().enumerate() {
        for (i, across) in face.next.iter().enumerate() {
            let how = match *across {
                None => Join::Open,
                Some((g, j)) if (f, i) < (g, j) => {
                    let joined = match (laid(f), laid(g)) {
                        (Some((pf, a)), Some((pg, b))) if pf == pg => {
                            matches!((edge_of(a, i), edge_of(b, j)), (Some((a0, a1)), Some((b0, b1))) if same(a0, b1) && same(a1, b0))
                        }
                        _ => false,
                    };
                    if joined {
                        Join::Fold(solid.crease(f, i, g))
                    } else {
                        number += 1;
                        Join::Glued(number)
                    }
                }
                Some(_) => continue,
            };
            joins.push(((f, i), *across, how));
        }
    }
    // A tab on one side of each cut edge, where it lands on nothing else of its piece: on
    // the first side, or the other, or half as deep, or (when nothing fits) none.
    let mut tabs: HashMap<(usize, usize), (Vec<Point>, f64)> = HashMap::new();
    let mut piece_tabs: Vec<Vec<Vec<Point>>> = vec![Vec::new(); members.len()];
    for &(a, b, how) in &joins {
        let (Join::Glued(_), Some(b)) = (how, b) else { continue };
        'tab: for h in [tab, tab / 2.0] {
            for (f, i) in [a, b] {
                let Some((piece, pts)) = laid(f) else { continue };
                let Some(poly) = tab_on(pts, i, h) else { continue };
                let Some(cover) = covers.get_mut(*piece) else { continue };
                if !cover.hits(&poly) {
                    cover.add(&poly);
                    let deep = geom::dist(poly.first().copied().unwrap_or_default(), poly.get(3).copied().unwrap_or_default());
                    if let Some(list) = piece_tabs.get_mut(*piece) {
                        list.push(poly.clone());
                    }
                    tabs.insert((f, i), (poly, deep));
                    break 'tab;
                }
            }
        }
    }
    let mut pieces: Vec<NetPiece> = members
        .iter()
        .zip(piece_tabs)
        .map(|(these, tabs)| NetPiece {
            faces: these.iter().filter_map(|&f| laid(f).map(|(_, pts)| (f, pts.clone()))).collect(),
            tabs,
            ..NetPiece::default()
        })
        .collect();
    let piece_of = |f: usize| laid(f).map(|(p, _)| *p);
    // The numbers on both sides of each cut edge, the folds, and the line round each piece.
    let mut cuts: Vec<Vec<Vec<El>>> = vec![Vec::new(); pieces.len()];
    for &(a, b, how) in &joins {
        match how {
            Join::Fold(crease) => {
                if crease != Crease::Flat
                    && let (Some(p), Some((_, pts))) = (piece_of(a.0), laid(a.0))
                    && let Some((p0, p1)) = edge_of(pts, a.1)
                    && let Some(piece) = pieces.get_mut(p)
                {
                    piece.folds.push((p0, p1, crease));
                }
            }
            Join::Glued(_) | Join::Open => {
                for (f, i) in std::iter::once(a).chain(b) {
                    let (Some(p), Some((_, pts))) = (piece_of(f), laid(f)) else { continue };
                    let Some((p0, p1)) = edge_of(pts, i) else { continue };
                    let tab = tabs.get(&(f, i));
                    let line = match tab {
                        Some((poly, _)) => match poly.as_slice() {
                            [_, _, c, d] => vec![El::Move(p0), El::Line(*d), El::Line(*c), El::Line(p1)],
                            _ => vec![El::Move(p0), El::Line(p1)],
                        },
                        None => vec![El::Move(p0), El::Line(p1)],
                    };
                    if let Some(list) = cuts.get_mut(p) {
                        list.push(line);
                    }
                    let Join::Glued(n) = how else { continue };
                    let len = geom::dist(p0, p1);
                    let (ux, uy) = ((p1.0 - p0.0) / len.max(1e-9), (p1.1 - p0.1) / len.max(1e-9));
                    let out = (uy, -ux);
                    let mid = ((p0.0 + p1.0) / 2.0, (p0.1 + p1.1) / 2.0);
                    let em = (len * 0.3).clamp(1.8, 4.5);
                    let label = match tab {
                        // On the tab, its foot to the fold.
                        Some((_, deep)) => Label {
                            text: numeral(n),
                            at: (mid.0 + out.0 * deep / 2.0, mid.1 + out.1 * deep / 2.0),
                            up: out,
                            size: em.min(deep * 1.1),
                            piece: false,
                        },
                        // Inside the face, its foot to the edge.
                        None => {
                            let inward = em * 0.4 + 0.8;
                            Label {
                                text: numeral(n),
                                at: (mid.0 - out.0 * inward, mid.1 - out.1 * inward),
                                up: (-out.0, -out.1),
                                size: em,
                                piece: false,
                            }
                        }
                    };
                    if let Some(piece) = pieces.get_mut(p) {
                        piece.labels.push(label);
                    }
                }
            }
        }
    }
    for (k, (piece, lines)) in pieces.iter_mut().zip(cuts).enumerate() {
        piece.outline = super::import::chain(lines, SAME_MM).concat();
        // The piece's number, in the middle of its biggest face.
        if let Some((f, pts)) = piece.faces.iter().max_by(|a, b| area(a.0).total_cmp(&area(b.0)))
            && let Some(face) = faces.get(*f)
        {
            let size = (face.area.sqrt() * scale * 0.3).clamp(3.0, 12.0);
            piece.labels.push(Label { text: numeral(k as u32 + 1), at: centroid(pts), up: (0.0, 1.0), size, piece: true });
        }
        // As on the mat, y down.
        piece.flip();
    }
    Net { pieces, joins }
}

impl NetPiece {
    /// Turned over top to bottom: from y up to y down, so it reads the same on the mat.
    fn flip(&mut self) {
        self.moved(&Affine::scale(1.0, -1.0));
    }

    /// Everything in it moved by `m`.
    fn moved(&mut self, m: &Affine) {
        let along = |v: Point| {
            let [a, b, c, d, _, _] = m.0;
            let (x, y) = (a * v.0 + c * v.1, b * v.0 + d * v.1);
            let n = x.hypot(y).max(1e-12);
            (x / n, y / n)
        };
        for (_, pts) in &mut self.faces {
            pts.iter_mut().for_each(|p| *p = m.apply(*p));
        }
        for pts in &mut self.tabs {
            pts.iter_mut().for_each(|p| *p = m.apply(*p));
        }
        self.outline = geom::transform(&self.outline, m);
        for (a, b, _) in &mut self.folds {
            (*a, *b) = (m.apply(*a), m.apply(*b));
        }
        for l in &mut self.labels {
            (l.at, l.up) = (m.apply(l.at), along(l.up));
        }
    }

    fn bounds(&self) -> Option<Bounds> {
        Bounds::of_polys(&geom::flatten(&self.outline, geom::TOLERANCE_MM))
    }

    /// Turned square to the way most of its outline runs, unless another way takes up much
    /// less room, and a quarter more if that's what fits on `sheet`; its top-left corner at
    /// the origin.
    fn laid_flat(mut self, sheet: &Sheet) -> NetPiece {
        let pts: Vec<Point> = geom::flatten(&self.outline, geom::TOLERANCE_MM).into_iter().flat_map(|p| p.pts).collect();
        // Each way its edges run (to the nearest half degree, square to it the same), and how
        // much of the outline runs that way.
        let mut ways: Vec<(f64, f64)> = vec![(0.0, 0.0)];
        for (a, b) in pts.iter().zip(pts.iter().skip(1)) {
            let len = geom::dist(*a, *b);
            if len > 1.0 {
                let deg = ((b.1 - a.1).atan2(b.0 - a.0).to_degrees().rem_euclid(90.0) * 2.0).round() / 2.0 % 90.0;
                match ways.iter_mut().find(|w| (w.0 - deg).abs() < 1e-9) {
                    Some(w) => w.1 += len,
                    None => ways.push((deg, len)),
                }
            }
        }
        ways.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.total_cmp(&b.0)));
        let a = sheet.area;
        let size = |deg: f64| {
            let m = Affine::rotate(-deg);
            Bounds::of_points(pts.iter().map(|p| m.apply(*p)).collect::<Vec<_>>().iter()).unwrap_or_default()
        };
        let room = |deg: f64| {
            let b = size(deg);
            b.w() * b.h()
        };
        let fits = |deg: f64| {
            let b = size(deg);
            (b.w() <= a.w() && b.h() <= a.h()) || (b.h() <= a.w() && b.w() <= a.h())
        };
        let least = ways.iter().map(|w| w.0).min_by(|x, y| room(*x).total_cmp(&room(*y))).unwrap_or(0.0);
        let best = ways.iter().map(|w| w.0).find(|&deg| room(deg) <= room(least) * 1.15 && fits(deg)).unwrap_or(least);
        self.moved(&Affine::rotate(-best));
        if let Some(b) = self.bounds()
            && !(b.w() <= a.w() && b.h() <= a.h())
            && b.h() <= a.w()
            && b.w() <= a.h()
        {
            self.moved(&Affine::rotate(90.0));
        }
        if let Some(b) = self.bounds() {
            self.moved(&Affine::translate(-b.x0, -b.y0));
        }
        self
    }
}

/// `n` as it's printed or drawn: with a dot after it when it would read as another number
/// upside down (a 6 a 9, a 16 a 91), as the pieces go every way round.
fn numeral(n: u32) -> String {
    let s = n.to_string();
    let turned: Option<String> = s
        .chars()
        .rev()
        .map(|c| match c {
            '0' | '1' | '8' => Some(c),
            '6' => Some('9'),
            '9' => Some('6'),
            _ => None,
        })
        .collect();
    match turned {
        Some(t) if t != s && !t.starts_with('0') => format!("{s}."),
        _ => s,
    }
}

/// How the numbers go on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Numbers {
    /// Printed, with the folds and the pieces' colour, and the pieces cut where they printed.
    #[default]
    Printed,
    /// Drawn with a pen on plain card, the valley folds drawn too.
    Pen,
}

impl Numbers {
    pub const ALL: [Numbers; 2] = [Numbers::Printed, Numbers::Pen];

    pub fn label(self) -> &'static str {
        match self {
            Numbers::Printed => "Printed",
            Numbers::Pen => "Drawn with a pen",
        }
    }
}

/// A model read from a file.
#[derive(Clone, Debug)]
pub struct Model {
    pub name: String,
    pub path: PathBuf,
    pub solid: Arc<Solid>,
}

impl PartialEq for Model {
    fn eq(&self, o: &Self) -> bool {
        self.name == o.name && self.path == o.path && Arc::ptr_eq(&self.solid, &o.solid)
    }
}

/// Read a model from an OBJ or STL file.
pub fn read(path: &Path) -> Result<Model, String> {
    let data = std::fs::read(path).map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let tris = match ext.as_str() {
        "obj" => obj(&String::from_utf8_lossy(&data))?,
        "stl" => stl(&data)?,
        _ => return Err(format!("{} isn't an OBJ or STL file.", path.display())),
    };
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Model").to_owned();
    Ok(Model { name, path: path.to_owned(), solid: Arc::new(Solid::of(&tris)?) })
}

/// A little house, to unfold until a model of your own is opened: its end walls are each a
/// wall and a gable, one face.
const HOUSE: &str = "\
v 0 0 0\nv 40 0 0\nv 40 0 30\nv 0 0 30\nv 0 25 0\nv 40 25 0\nv 40 25 30\nv 0 25 30\nv 0 37 15\nv 40 37 15
f 1 2 3 4\nf 4 3 7 8\nf 1 5 6 2\nf 2 6 10 7 3\nf 1 4 8 9 5\nf 5 9 10 6\nf 8 7 10 9
";

/// The little house.
pub fn sample() -> Arc<Solid> {
    static HOUSE_SOLID: OnceLock<Arc<Solid>> = OnceLock::new();
    HOUSE_SOLID
        .get_or_init(|| Arc::new(obj(HOUSE).and_then(|t| Solid::of(&t)).unwrap_or(Solid { verts: Vec::new(), faces: Vec::new(), longest: 1.0 })))
        .clone()
}

/// Papercraft from a model: which model, how big, and how it's finished.
#[derive(Clone, Debug, PartialEq)]
pub struct Papercraft {
    /// The model, or none for the little house.
    pub model: Option<Model>,
    /// How long the model's longest side is made, in millimetres.
    pub size: f64,
    /// How deep the glue tabs are.
    pub tab: f64,
    pub numbers: Numbers,
    /// The colour the pieces print in.
    pub colour: [u8; 3],
}

impl Default for Papercraft {
    fn default() -> Self {
        Self { model: None, size: 50.0, tab: 6.0, numbers: Numbers::Printed, colour: [0xE4, 0xEC, 0xF4] }
    }
}

impl Papercraft {
    pub fn solid(&self) -> Arc<Solid> {
        self.model.as_ref().map_or_else(sample, |m| m.solid.clone())
    }

    /// What the model is called: its file's name, or the little house.
    pub fn name(&self) -> String {
        self.model.as_ref().map_or_else(|| "The little house".to_owned(), |m| m.name.clone())
    }
}

/// `c` darkened by `f` (1 leaves it as it is).
fn shade(c: [u8; 3], f: f64) -> [u8; 3] {
    c.map(|v| (f64::from(v) * f).round().clamp(0.0, 255.0) as u8)
}

/// A line from `a` to `b` broken into dashes of the lengths in `pattern` (on, off, on, off…),
/// each a thin filled strip, to print.
fn dashed(a: Point, b: Point, pattern: &[f64], out: &mut Vec<El>) {
    let len = geom::dist(a, b);
    let period: f64 = pattern.iter().sum();
    if len < 1e-6 || period <= 0.0 {
        return;
    }
    let (ux, uy) = ((b.0 - a.0) / len, (b.1 - a.1) / len);
    let (nx, ny) = (-uy * PRINTED_LINE_MM / 2.0, ux * PRINTED_LINE_MM / 2.0);
    let at = |t: f64| (a.0 + ux * t, a.1 + uy * t);
    // Centred, so both ends look the same.
    let mut t = -(len % period) / 2.0;
    let mut k = 0;
    while t < len {
        let step = pattern.get(k % pattern.len()).copied().unwrap_or(period);
        if k % 2 == 0 {
            let (s, e) = (t.max(0.0), (t + step).min(len));
            if e - s > 0.05 {
                let (p, q) = (at(s), at(e));
                out.extend([
                    El::Move((p.0 + nx, p.1 + ny)),
                    El::Line((q.0 + nx, q.1 + ny)),
                    El::Line((q.0 - nx, q.1 - ny)),
                    El::Line((p.0 - nx, p.1 - ny)),
                    El::Close,
                ]);
            }
        }
        t += step;
        k += 1;
    }
}

/// A label's turn: clockwise degrees, so its up is `up`.
fn turn_of(up: Point) -> f64 {
    up.0.atan2(-up.1).to_degrees()
}

/// The label as text to print.
fn printed_label(l: &Label, ink: [u8; 3]) -> Shape {
    let bold = l.piece && text::styles(text::FALLBACK).0;
    let t = Text { size: l.size, align: TextAlign::Centre, bold, ..Text::new(&l.text) };
    Shape { colour: ink, rotation: turn_of(l.up), ..Shape::new(Kind::Text(t), l.at) }
}

/// The label's strokes, for a pen.
fn drawn_label(l: &Label) -> Vec<El> {
    let t = Text { font: "Hershey Sans".into(), size: l.size, align: TextAlign::Centre, bold: l.piece, ..Text::new(&l.text) };
    let m = Affine::rotate(turn_of(l.up)).then(&Affine::translate(l.at.0, l.at.1));
    geom::transform(&t.laid().outline(), &m)
}

/// Valley folds as dashes, mountain folds as dashes and dots: the usual way papercraft marks
/// them.
const VALLEY_DASHES: [f64; 2] = [3.0, 1.5];
const MOUNTAIN_DASHES: [f64; 4] = [3.0, 1.0, 0.6, 1.0];
/// The ink pen lines and numbers are drawn in on the mat.
const PEN_INK: [u8; 3] = [0x1C, 0x1C, 0x1E];
/// The colour the valley folds are scored in, so they stand apart from the mountain folds.
const VALLEY_COLOUR: [u8; 3] = [0x1C, 0x9A, 0xC4];

/// The shapes of piece `k`, where it is: what's cut (printed on, or not), its folds to score,
/// and with a pen, what's drawn.
fn piece_shapes(piece: &NetPiece, k: usize, p: &Papercraft) -> Vec<Shape> {
    let name = format!("Piece {k}");
    // Named so the design doesn't number it again.
    let mut outline = Shape::from_path(&piece.outline, &format!("Piece #{k}"));
    outline.colour = p.colour;
    let lines =
        |which: Crease| -> Vec<El> { piece.folds.iter().filter(|f| f.2 == which).flat_map(|&(a, b, _)| [El::Move(a), El::Line(b)]).collect() };
    let score = |which: Crease, label: &str, colour: [u8; 3]| {
        let d = lines(which);
        (!d.is_empty()).then(|| Shape { op: Op::Score, colour, ..Shape::from_path(&d, &format!("{name} {label}")) })
    };
    let mut out = Vec::new();
    match p.numbers {
        Numbers::Printed => {
            let (cx, cy) = (outline.x, outline.y);
            let here = |s: Shape| Shape { x: s.x - cx, y: s.y - cy, ..s };
            let ink = render::fold_colour(p.colour);
            let mut parts = vec![here(Shape { name: "Background".into(), ..outline.clone() })];
            let tabs: Vec<El> = piece.tabs.iter().flat_map(|t| geom::from_polys(&[geom::Poly::closed(t.clone())])).collect();
            if !tabs.is_empty() {
                parts.push(here(Shape { colour: shade(p.colour, 0.85), ..Shape::from_path(&tabs, "Tabs") }));
            }
            for (which, pattern, label) in
                [(Crease::Valley, VALLEY_DASHES.as_slice(), "Valley folds"), (Crease::Mountain, MOUNTAIN_DASHES.as_slice(), "Mountain folds")]
            {
                let mut d = Vec::new();
                for &(a, b, _) in piece.folds.iter().filter(|f| f.2 == which) {
                    dashed(a, b, pattern, &mut d);
                }
                if !d.is_empty() {
                    parts.push(here(Shape { colour: ink, ..Shape::from_path(&d, label) }));
                }
            }
            let words = games::lettering(p.colour);
            parts.extend(piece.labels.iter().map(|l| here(printed_label(l, words))));
            out.push(Shape { parts, print: true, ..outline });
        }
        Numbers::Pen => {
            out.push(outline);
            let numbers: Vec<El> = piece.labels.iter().flat_map(drawn_label).collect();
            if !numbers.is_empty() {
                out.push(Shape { op: Op::Draw, colour: PEN_INK, ..Shape::from_path(&numbers, &format!("{name} numbers")) });
            }
            let valleys = lines(Crease::Valley);
            if !valleys.is_empty() {
                out.push(Shape { op: Op::Draw, colour: PEN_INK, ..Shape::from_path(&valleys, &format!("{name} valley lines")) });
            }
        }
    }
    out.extend(score(Crease::Mountain, "mountain folds", p.colour));
    out.extend(score(Crease::Valley, "valley folds", VALLEY_COLOUR));
    out
}

/// Where each piece `w` × `h` goes: on which page, and its top-left corner. Rows across the
/// sheet, the tallest pieces first, clear of the marks; a new page when one's full. The piece
/// that fits on no page when there's one.
pub(super) fn pack(sizes: &[(f64, f64)], sheet: &Sheet, gap: f64) -> Result<Vec<(usize, Point)>, usize> {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    let size = |i: usize| sizes.get(i).copied().unwrap_or_default();
    order.sort_by(|&i, &j| size(j).1.total_cmp(&size(i).1).then(size(j).0.total_cmp(&size(i).0)).then(i.cmp(&j)));
    pack_in(sizes, order, sheet, gap)
}

/// As [`pack`], the pieces going on in `order`.
pub(super) fn pack_in(sizes: &[(f64, f64)], order: Vec<usize>, sheet: &Sheet, gap: f64) -> Result<Vec<(usize, Point)>, usize> {
    let a = sheet.area;
    let size = |i: usize| sizes.get(i).copied().unwrap_or_default();
    let mut spots = vec![(0, (0.0, 0.0)); sizes.len()];
    let (mut page, mut x, mut y, mut row) = (0, a.x0, a.y0, 0.0_f64);
    for i in order {
        let (w, h) = size(i);
        if w > a.w() + 1e-9 || h > a.h() + 1e-9 {
            return Err(i);
        }
        let mut fresh = false;
        loop {
            if x + w > a.x1 + 1e-9 {
                (x, y, row) = (a.x0, y + row + gap, 0.0);
            }
            if y + h > a.y1 + 1e-9 {
                if fresh {
                    return Err(i);
                }
                (page, x, y, row, fresh) = (page + 1, a.x0, a.y0, 0.0, true);
                continue;
            }
            let r = Bounds::new(x, y, x + w, y + h);
            if let Some(z) = sheet.zones.iter().find(|z| z.intersects(&r)) {
                x = z.x1 + 1e-6;
                continue;
            }
            if let Some(s) = spots.get_mut(i) {
                *s = (page, (x, y));
            }
            x += w + gap;
            row = row.max(h);
            break;
        }
    }
    Ok(spots)
}

/// The model unfolded and laid out on the sheet, page after page: each piece grouped with
/// its folds (and what's drawn on it).
pub fn on_sheet(p: &Papercraft, sheet: &Sheet) -> Result<Pages, String> {
    let (lo, hi) = SIZE_RANGE;
    if !(lo..=hi).contains(&p.size) {
        return Err(format!("Make the model between {lo} and {hi} mm along its longest side."));
    }
    let solid = p.solid();
    if solid.faces.is_empty() {
        return Err("There are no faces in this model.".into());
    }
    let tab = p.tab.clamp(TAB_RANGE.0, TAB_RANGE.1);
    let net = unfold(&solid, p.size, tab);
    let pieces: Vec<NetPiece> = net.pieces.into_iter().map(|piece| piece.laid_flat(sheet)).collect();
    let sizes: Vec<(f64, f64)> = pieces.iter().map(|piece| piece.bounds().map_or((0.0, 0.0), |b| (b.w(), b.h()))).collect();
    let spots = pack(&sizes, sheet, PIECE_GAP_MM).map_err(|i| {
        let (w, h) = sizes.get(i).copied().unwrap_or_default();
        let inside = if sheet.page.is_some() { " inside the registration marks" } else { "" };
        format!("Piece {} comes out {w:.0} × {h:.0} mm, too big for {}{inside}. Make the model smaller.", i + 1, sheet.label)
    })?;
    let count = spots.iter().map(|s| s.0 + 1).max().unwrap_or(0);
    let mut pages: Vec<Vec<Shape>> = vec![Vec::new(); count];
    for (k, (piece, (page, at))) in pieces.iter().zip(&spots).enumerate() {
        let shapes = piece_shapes(piece, k + 1, p);
        if let Some(list) = pages.get_mut(*page) {
            list.extend(shapes.into_iter().map(|s| Shape { x: s.x + at.0, y: s.y + at.1, group: Some(k as u64 + 1), ..s }));
        }
    }
    let glued = net.joins.iter().filter(|j| matches!(j.2, Join::Glued(_))).count();
    let per_page = (0..count).map(|k| spots.iter().filter(|s| s.0 == k).count()).max().unwrap_or(0);
    let faces = solid.faces.len();
    let note = format!(
        "{}, unfolded into {}, with {} to glue.",
        if faces == 1 { "1 face".to_owned() } else { format!("{faces} faces") },
        if pieces.len() == 1 { "1 piece".to_owned() } else { format!("{} pieces", pieces.len()) },
        if glued == 1 { "1 edge".to_owned() } else { format!("{glued} edges") }
    );
    Ok(Pages { pages, per_page, total: pieces.len(), note: Some(note) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{Design, Material, cut, print};
    use crate::layout::LayoutSettings;

    const CUBE: [V3; 8] =
        [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]];

    /// A cube's twelve triangles, as an STL file has them, each facing out.
    fn cube() -> Vec<[V3; 3]> {
        let quads = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [2, 3, 7, 6], [1, 2, 6, 5], [0, 4, 7, 3]];
        quads.iter().flat_map(|&[a, b, c, d]| [[CUBE[a], CUBE[b], CUBE[c]], [CUBE[a], CUBE[c], CUBE[d]]]).collect()
    }

    fn tetrahedron() -> Vec<[V3; 3]> {
        let p = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.5, 0.866, 0.0], [0.5, 0.289, 0.816]];
        vec![[p[0], p[2], p[1]], [p[0], p[1], p[3]], [p[1], p[2], p[3]], [p[2], p[0], p[3]]]
    }

    fn binary_stl(tris: &[[V3; 3]]) -> Vec<u8> {
        let mut out = vec![0_u8; 80];
        out.extend((tris.len() as u32).to_le_bytes());
        for t in tris {
            out.extend([0_u8; 12]);
            for p in t {
                for v in p {
                    out.extend((*v as f32).to_le_bytes());
                }
            }
            out.extend([0_u8; 2]);
        }
        out
    }

    fn text_stl(tris: &[[V3; 3]]) -> String {
        let mut s = String::from("solid cube\n");
        for t in tris {
            s.push_str("  facet normal 0 0 0\n    outer loop\n");
            for p in t {
                s.push_str(&format!("      vertex {} {} {}\n", p[0], p[1], p[2]));
            }
            s.push_str("    endloop\n  endfacet\n");
        }
        s.push_str("endsolid cube\n");
        s
    }

    /// Every edge of the model is a fold or a numbered pair, each number on both sides of its
    /// edge; and no piece covers itself, faces or tabs.
    fn check_net(solid: &Solid, net: &Net, closed: bool) {
        let mut seen = HashSet::new();
        for &(a, b, how) in &net.joins {
            assert!(seen.insert(a), "{a:?} twice");
            if let Some(b) = b {
                assert!(seen.insert(b), "{b:?} twice");
            }
            match how {
                Join::Fold(_) => assert!(b.is_some()),
                Join::Glued(n) => {
                    assert!(b.is_some());
                    let labels = net.pieces.iter().flat_map(|p| &p.labels).filter(|l| !l.piece && l.text == numeral(n)).count();
                    assert_eq!(labels, 2, "edge {n} is numbered on both sides");
                }
                Join::Open => assert!(!closed, "{a:?} is open"),
            }
        }
        let edges: usize = solid.faces.iter().map(|f| f.ring.len()).sum();
        assert_eq!(seen.len(), edges, "every edge of every face");
        let glued: Vec<u32> = net.joins.iter().filter_map(|j| if let Join::Glued(n) = j.2 { Some(n) } else { None }).collect();
        assert_eq!(glued, (1..=glued.len() as u32).collect::<Vec<_>>(), "numbered in order");
        for p in &net.pieces {
            let loops: Vec<&Vec<Point>> = p.faces.iter().map(|(_, f)| f).chain(&p.tabs).collect();
            for (i, a) in loops.iter().enumerate() {
                for b in loops.iter().skip(i + 1) {
                    let overlap = boolean::size(&boolean::intersection(&Cover::area(a), &Cover::area(b)));
                    assert!(overlap < 1e-6, "{a:?} and {b:?} overlap by {overlap}");
                }
            }
            // One line round it, closed.
            let polys = geom::flatten(&p.outline, geom::TOLERANCE_MM);
            assert!(!polys.is_empty() && polys.iter().all(|q| q.closed), "{polys:?}");
        }
    }

    #[test]
    fn a_cube_unfolds_into_one_piece_from_binary_or_text_stl() {
        for data in [binary_stl(&cube()), text_stl(&cube()).into_bytes()] {
            let tris = stl(&data).unwrap();
            assert_eq!(tris.len(), 12);
            let solid = Solid::of(&tris).unwrap();
            assert_eq!(solid.faces(), 6, "each pair of triangles one square face");
            assert!(solid.faces.iter().all(|f| f.ring.len() == 4 && (f.area - 1.0).abs() < 1e-9));
            let net = unfold(&solid, 40.0, 6.0);
            assert_eq!(net.pieces.len(), 1);
            check_net(&solid, &net, true);
            // Five folds join the six faces, all corners sticking out; the other seven edges
            // are glued.
            let folds = net.joins.iter().filter(|j| j.2 == Join::Fold(Crease::Mountain)).count();
            assert_eq!(folds, 5);
            assert_eq!(net.joins.iter().filter(|j| matches!(j.2, Join::Glued(_))).count(), 7);
            assert_eq!(net.pieces[0].tabs.len(), 7, "a tab on every glued edge");
            // Each face is the size asked for: 40 mm square.
            for (_, f) in &net.pieces[0].faces {
                let area = boolean::size(&Cover::area(f));
                assert!((area - 1600.0).abs() < 1e-6, "{area}");
            }
        }
    }

    #[test]
    fn numbers_that_read_as_others_upside_down_are_marked() {
        let shown: Vec<String> = [1, 6, 9, 8, 10, 16, 61, 66, 69, 88, 100, 7].into_iter().map(numeral).collect();
        assert_eq!(shown, ["1", "6.", "9.", "8", "10", "16.", "61.", "66.", "69", "88", "100", "7"]);
    }

    #[test]
    fn a_tetrahedron_unfolds_into_one_piece() {
        let solid = Solid::of(&tetrahedron()).unwrap();
        assert_eq!(solid.faces(), 4);
        let net = unfold(&solid, 60.0, 5.0);
        assert_eq!(net.pieces.len(), 1);
        check_net(&solid, &net, true);
        assert_eq!(net.joins.iter().filter(|j| matches!(j.2, Join::Fold(Crease::Mountain))).count(), 3);
        assert_eq!(net.joins.iter().filter(|j| matches!(j.2, Join::Glued(_))).count(), 3);
    }

    #[test]
    fn triangles_facing_in_are_turned_out_and_valleys_found() {
        // A cube with every other triangle the wrong way round, and the whole model inside out:
        // each is turned to face out.
        let mut tris = cube();
        for (k, t) in tris.iter_mut().enumerate() {
            if k % 2 == 0 {
                t.swap(1, 2);
            }
        }
        let solid = Solid::of(&tris).unwrap();
        assert_eq!(solid.faces(), 6);
        assert!(solid.faces.iter().all(|f| (f.area - 1.0).abs() < 1e-9));
        let net = unfold(&solid, 40.0, 6.0);
        assert!(net.joins.iter().all(|j| !matches!(j.2, Join::Fold(Crease::Valley))));
        // An L-shaped block: the inside corner is a valley, every other edge a mountain.
        let obj_text = "v 0 0 0\nv 2 0 0\nv 2 1 0\nv 1 1 0\nv 1 2 0\nv 0 2 0\nv 0 0 1\nv 2 0 1\nv 2 1 1\nv 1 1 1\nv 1 2 1\nv 0 2 1\n\
                        f 6 5 4 3 2 1\nf 7 8 9 10 11 12\nf 1 2 8 7\nf 2 3 9 8\nf 3 4 10 9\nf 4 5 11 10\nf 5 6 12 11\nf 6 1 7 12\n";
        let solid = Solid::of(&obj(obj_text).unwrap()).unwrap();
        assert_eq!(solid.faces(), 8, "the L-shaped ends stay one face each");
        let net = unfold(&solid, 80.0, 6.0);
        check_net(&solid, &net, true);
        let id = |p: V3| solid.verts.iter().position(|v| norm(sub(*v, p)) < 1e-9).unwrap();
        let inside = key(id([1.0, 1.0, 0.0]), id([1.0, 1.0, 1.0]));
        for &((f, i), b, how) in &net.joins {
            let ring = &solid.faces[f].ring;
            let (g, _) = b.unwrap();
            let want = if key(ring[i], ring[(i + 1) % ring.len()]) == inside { Crease::Valley } else { Crease::Mountain };
            assert_eq!(solid.crease(f, i, g), want);
            if let Join::Fold(c) = how {
                assert_eq!(c, want);
            }
        }
    }

    #[test]
    fn the_house_joins_its_flat_faces_and_unfolds() {
        let solid = sample();
        // The floor, two walls, two roofs and the two ends, each a wall and a gable together.
        assert_eq!(solid.faces(), 7);
        assert_eq!(solid.faces.iter().filter(|f| f.ring.len() == 5).count(), 2);
        let net = unfold(&solid, 50.0, 6.0);
        check_net(&solid, &net, true);
        assert_eq!(net.joins.len(), 15);
    }

    #[test]
    fn faces_that_would_land_on_each_other_go_elsewhere() {
        // A plus sign pushed up: at its inside corners the sides round its top would overlap.
        let plus = [
            (-0.5, -1.5),
            (0.5, -1.5),
            (0.5, -0.5),
            (1.5, -0.5),
            (1.5, 0.5),
            (0.5, 0.5),
            (0.5, 1.5),
            (-0.5, 1.5),
            (-0.5, 0.5),
            (-1.5, 0.5),
            (-1.5, -0.5),
            (-0.5, -0.5),
        ];
        let n = plus.len();
        let mut text = String::new();
        for (x, y) in plus {
            text.push_str(&format!("v {x} {y} 0\nv {x} {y} 2\n"));
        }
        for k in 0..n {
            let (b0, t0, b1, t1) = (2 * k + 1, 2 * k + 2, (2 * k + 2) % (2 * n) + 1, (2 * k + 3) % (2 * n) + 1);
            text.push_str(&format!("f {b0} {b1} {t1} {t0}\n"));
        }
        let bottom: Vec<String> = (0..n).rev().map(|k| (2 * k + 1).to_string()).collect();
        let top: Vec<String> = (0..n).map(|k| (2 * k + 2).to_string()).collect();
        text.push_str(&format!("f {}\nf {}\n", bottom.join(" "), top.join(" ")));
        let solid = Solid::of(&obj(&text).unwrap()).unwrap();
        assert_eq!(solid.faces(), n + 2);
        let net = unfold(&solid, 90.0, 6.0);
        check_net(&solid, &net, true);
        // The four inside corners fold in.
        let valleys = net.joins.iter().filter(|((f, i), b, _)| solid.crease(*f, *i, b.unwrap().0) == Crease::Valley).count();
        assert_eq!(valleys, 4);
    }

    #[test]
    fn too_many_faces_says_so() {
        // A bumpy sheet of 30 × 30 squares, every triangle at its own slope.
        let mut tris = Vec::new();
        let h = |x: usize, y: usize| ((x * x * 7 + y * y * 13 + x * y * 3) % 11) as f64 * 0.1;
        for x in 0..30 {
            for y in 0..30 {
                let p = |dx: usize, dy: usize| [(x + dx) as f64, (y + dy) as f64, h(x + dx, y + dy)];
                tris.push([p(0, 0), p(1, 0), p(1, 1)]);
                tris.push([p(0, 0), p(1, 1), p(0, 1)]);
            }
        }
        let e = Solid::of(&tris).unwrap_err();
        assert!(e.contains("Papercraft takes up to 600") && e.contains("fewer faces"), "{e}");
        assert!(stl(b"solid x\nfacet normal 0 0 0\nouter loop\nvertex 0 0\n").is_err());
        assert!(obj("f 1 2 3\n").unwrap_err().contains("line 1"));
        assert!(stl(&[0_u8; 10]).is_err());
    }

    #[test]
    fn printed_pieces_go_on_a_page_with_their_numbers_and_folds() {
        let letter = Design { material: Material { w: 215.9, h: 279.4 }, ..Design::default() };
        let layout = LayoutSettings::default();
        let sheet = Sheet::for_design(&letter, &layout).unwrap();
        let p = Papercraft::default();
        let pages = on_sheet(&p, &sheet).unwrap();
        assert_eq!((pages.total, pages.count()), (1, 1));
        assert_eq!(pages.note.as_deref(), Some("7 faces, unfolded into 1 piece, with 9 edges to glue."));
        let shapes = &pages.pages[0];
        let piece = shapes.iter().find(|s| s.print).unwrap();
        // The numbers 1 to 9 twice each, and the piece's own.
        let numbers = piece.parts.iter().filter(|s| matches!(s.kind, Kind::Text(_))).count();
        assert_eq!(numbers, 9 * 2 + 1);
        assert!(shapes.iter().any(|s| s.op == Op::Score && s.name.contains("mountain")));
        let mut d = Design { ..letter.clone() };
        d.add_printed(pages.pages.clone(), &sheet);
        assert!(print::check(&d, &layout).is_ok());
        assert!(cut::job(&d, &crate::cutter::gpgl::CutSettings::default()).is_ok());
        // Drawn with a pen instead: cut, scored and drawn, nothing printed.
        let pen = Papercraft { numbers: Numbers::Pen, ..p.clone() };
        let pages = on_sheet(&pen, &Sheet::across(304.8)).unwrap();
        let shapes = &pages.pages[0];
        assert!(shapes.iter().all(|s| !s.print));
        assert!(shapes.iter().any(|s| s.op == Op::Draw && s.name.ends_with("numbers")));
        // Too big for the page: it says which piece, and to make it smaller.
        let big = Papercraft { size: 400.0, ..p };
        let e = on_sheet(&big, &sheet).unwrap_err();
        assert!(e.starts_with("Piece 1 comes out") && e.ends_with("Make the model smaller."), "{e}");
    }

    #[test]
    fn concave_faces_are_split_into_triangles_that_keep_their_way_round() {
        // An L, anticlockwise.
        let l: Vec<V3> = [(0.0, 0.0), (2.0, 0.0), (2.0, 1.0), (1.0, 1.0), (1.0, 2.0), (0.0, 2.0)].iter().map(|&(x, y)| [x, y, 0.0]).collect();
        let tris = triangulate(&l);
        assert_eq!(tris.len(), 4);
        let area: f64 = tris.iter().map(|[a, b, c]| cross(sub(*b, *a), sub(*c, *a))[2] / 2.0).sum();
        assert!((area - 3.0).abs() < 1e-9);
        assert!(tris.iter().all(|[a, b, c]| cross(sub(*b, *a), sub(*c, *a))[2] > 0.0));
    }
}
