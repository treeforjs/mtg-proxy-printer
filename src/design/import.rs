//! Outlines from other programs: SVG files (from Inkscape, Illustrator, cut-file shops), DXF
//! files (from CAD), and PDF, Illustrator and EPS files (a page of one). Each comes in as
//! shapes, grouped, ready to place on the mat. PNG and JPG pictures come in this way too, as
//! a picture to print.

use std::collections::HashMap;
use std::path::Path;

use super::geom::{self, Affine, El, Point};
use super::pdf_import::Pdf;
use super::{COLOURS, MM_PER_INCH, Shape};

/// The kinds of file that can be imported, by extension.
pub const EXTENSIONS: [&str; 5] = ["svg", "dxf", "pdf", "ai", "eps"];

/// The kinds read as PDF pages: Illustrator files are PDFs inside, and EPS files are made
/// PDFs by Ghostscript.
pub const PDF_EXTENSIONS: [&str; 3] = ["pdf", "ai", "eps"];

fn extension(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

pub fn can_import(path: &Path) -> bool {
    EXTENSIONS.contains(&extension(path).as_str()) || super::picture::is_picture(path)
}

/// Whether the file is read as a PDF page.
pub fn is_pdf(path: &Path) -> bool {
    PDF_EXTENSIONS.contains(&extension(path).as_str())
}

/// What a file brought in: its shapes, whether they should stay where the file put them, and
/// what was left out on the way.
#[derive(Debug)]
pub struct Imported {
    pub shapes: Vec<Shape>,
    /// An SVG's page and a PDF's are laid out like the mat, from the top-left corner; a DXF
    /// has no page.
    pub keep_place: bool,
    pub notes: Vec<String>,
}

/// Read an SVG or DXF file's outlines, the first page of a PDF, Illustrator or EPS file, or
/// a picture.
pub fn file(path: &Path) -> Result<Imported, String> {
    if super::picture::is_picture(path) {
        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Picture");
        let p = super::picture::Picture::read(path)?;
        return Ok(Imported { shapes: vec![super::picture::shape(p, name)], keep_place: false, notes: Vec::new() });
    }
    if is_pdf(path) {
        return pdf_page(&mut Pdf::open(path)?, 1, path);
    }
    let data = std::fs::read(path).map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Shape");
    let ext = extension(path);
    let shapes = match ext.as_str() {
        "svg" => svg(&data, name)?,
        "dxf" => dxf(&String::from_utf8_lossy(&data), name)?,
        _ => return Err(format!("{} isn't an SVG or DXF file.", path.display())),
    };
    Ok(Imported { shapes, keep_place: ext == "svg", notes: Vec::new() })
}

/// Page `number` (from 1) of a PDF, Illustrator or EPS file read from `path`: its shapes
/// where the page puts them, the only one named for the file.
pub fn pdf_page(pdf: &mut Pdf, number: usize, path: &Path) -> Result<Imported, String> {
    let page = pdf.page(number)?;
    let file = path.file_name().map_or_else(String::new, |f| f.to_string_lossy().into_owned());
    if page.shapes.is_empty() {
        let on = if pdf.pages() > 1 { format!("page {number} of {file}") } else { file };
        // A line each, short enough for a toast.
        return Err(std::iter::once(format!("There's nothing on {on} to bring in.")).chain(page.notes).collect::<Vec<_>>().join("\n"));
    }
    let mut shapes = page.shapes;
    if let [only] = shapes.as_mut_slice()
        && let Some(name) = path.file_stem().and_then(|s| s.to_str())
    {
        only.name = name.to_owned();
    }
    Ok(Imported { shapes, keep_place: true, notes: page.notes })
}

// ---- SVG ----

/// The outlines in an SVG, a shape for each path (and each piece of text), in millimetres.
pub fn svg(data: &[u8], name: &str) -> Result<Vec<Shape>, String> {
    let options = usvg::Options { fontdb: super::text::font_db(), ..usvg::Options::default() };
    let tree = usvg::Tree::from_data(data, &options).map_err(|e| format!("This SVG can't be read: {e}."))?;
    let mut out = Vec::new();
    svg_group(tree.root(), None, &mut out);
    if let [only] = out.as_mut_slice()
        && only.name == "Shape"
    {
        only.name = name.to_owned();
    }
    if out.is_empty() { Err("There are no outlines in this SVG.".into()) } else { Ok(out) }
}

/// The shapes in a group. Inside text, `within` is where the text is: the outlines of its
/// letters don't know where they are themselves.
fn svg_group(g: &usvg::Group, within: Option<usvg::Transform>, out: &mut Vec<Shape>) {
    for node in g.children() {
        match node {
            usvg::Node::Group(g) => svg_group(g, within.map(|t| t.pre_concat(g.transform())), out),
            usvg::Node::Path(p) if p.is_visible() => out.extend(svg_path(p, within.unwrap_or_else(|| p.abs_transform()))),
            usvg::Node::Text(t) => {
                let flat = t.flattened();
                svg_group(flat, Some(within.unwrap_or_else(|| t.abs_transform()).pre_concat(flat.transform())), out);
            }
            _ => {}
        }
    }
}

fn svg_path(p: &usvg::Path, t: usvg::Transform) -> Option<Shape> {
    // SVG measures in pixels, 96 to the inch.
    let m = Affine([t.sx, t.ky, t.kx, t.sy, t.tx, t.ty].map(f64::from)).then(&Affine::scale(MM_PER_INCH / 96.0, MM_PER_INCH / 96.0));
    let pt = |p: usvg::tiny_skia_path::Point| m.apply((f64::from(p.x), f64::from(p.y)));
    let mut d = Vec::new();
    for seg in p.data().segments() {
        use usvg::tiny_skia_path::PathSegment as S;
        d.push(match seg {
            S::MoveTo(a) => El::Move(pt(a)),
            S::LineTo(a) => El::Line(pt(a)),
            S::QuadTo(c, a) => El::Quad(pt(c), pt(a)),
            S::CubicTo(c1, c2, a) => El::Cubic(pt(c1), pt(c2), pt(a)),
            S::Close => El::Close,
        });
    }
    let polys = geom::flatten(&d, geom::TOLERANCE_MM);
    if polys.iter().all(|p| p.length() < 1e-6) {
        return None;
    }
    let colour = p.fill().map(usvg::Fill::paint).or_else(|| p.stroke().map(usvg::Stroke::paint)).and_then(paint_colour).unwrap_or(COLOURS[0]);
    let name = if p.id().is_empty() { "Shape" } else { p.id() };
    Some(Shape { colour, ..Shape::from_path(&d, name) })
}

fn paint_colour(paint: &usvg::Paint) -> Option<[u8; 3]> {
    let c = match paint {
        usvg::Paint::Color(c) => *c,
        usvg::Paint::LinearGradient(g) => g.stops().first()?.color(),
        usvg::Paint::RadialGradient(g) => g.stops().first()?.color(),
        usvg::Paint::Pattern(_) => return None,
    };
    Some([c.red, c.green, c.blue])
}

// ---- DXF ----

/// One group code and its value.
type Pair<'a> = (i32, &'a str);

/// The outlines in a DXF, a shape for each layer, in millimetres. Lines and arcs that meet
/// end to end are joined into one outline, so a drawing made of separate pieces cuts as
/// whole shapes.
pub fn dxf(text: &str, name: &str) -> Result<Vec<Shape>, String> {
    if text.starts_with("AutoCAD Binary DXF") {
        return Err("This is a binary DXF. Save it as an ASCII DXF and import that.".into());
    }
    let mut lines = text.lines();
    let mut pairs: Vec<Pair> = Vec::new();
    while let (Some(code), Some(value)) = (lines.next(), lines.next()) {
        let Ok(code) = code.trim().parse::<i32>() else {
            return Err("This doesn't look like a DXF file.".into());
        };
        pairs.push((code, value.trim()));
    }
    let mut units = 1.0;
    let mut blocks: HashMap<String, Block> = HashMap::new();
    let mut layer_colours: HashMap<String, i32> = HashMap::new();
    let mut entities: Vec<Entity> = Vec::new();
    for section in sections(&pairs) {
        match section.first() {
            Some((2, "HEADER")) => units = header_units(section),
            Some((2, "TABLES")) => {
                for rec in records(section) {
                    if rec.kind == "LAYER"
                        && let (Some(n), Some(c)) = (rec.text(2), rec.int(62))
                    {
                        layer_colours.insert(n.to_owned(), c);
                    }
                }
            }
            Some((2, "BLOCKS")) => {
                let mut current: Option<(String, Block)> = None;
                for rec in records(section) {
                    match rec.kind {
                        "BLOCK" => current = Some((rec.text(2).unwrap_or("").to_owned(), Block { base: rec.point(10), entities: Vec::new() })),
                        "ENDBLK" => {
                            if let Some((n, b)) = current.take() {
                                blocks.insert(n, b);
                            }
                        }
                        _ => {
                            if let Some((_, b)) = &mut current {
                                b.entities.push(rec);
                            }
                        }
                    }
                }
            }
            Some((2, "ENTITIES")) => entities = records(section),
            _ => {}
        }
    }
    // Every outline, by layer, in the drawing's own units with y up.
    let mut by_layer: Vec<(String, i32, Vec<Vec<El>>)> = Vec::new();
    let mut add = |layer: &str, colour: i32, path: Vec<El>| match by_layer.iter_mut().find(|(l, _, _)| l == layer) {
        Some((_, _, paths)) => paths.push(path),
        None => by_layer.push((layer.to_owned(), colour, vec![path])),
    };
    let mut stack = Vec::new();
    draw_entities(&entities, &blocks, &Affine::IDENTITY, &mut stack, &mut |e, path| {
        let layer = e.text(8).unwrap_or("0");
        let colour = e.int(62).filter(|c| (1..=255).contains(c)).or_else(|| layer_colours.get(layer).copied()).unwrap_or(7);
        add(layer, colour, path);
    });
    // To millimetres, the right way up.
    let to_mm = Affine::scale(units, -units);
    let mut out = Vec::new();
    let several = by_layer.len() > 1;
    for (layer, colour, paths) in by_layer {
        let paths: Vec<Vec<El>> = paths.iter().map(|p| geom::transform(p, &to_mm)).collect();
        let d: Vec<El> = chain(paths, 0.01).into_iter().flatten().collect();
        if geom::flatten(&d, geom::TOLERANCE_MM).iter().all(|p| p.length() < 1e-6) {
            continue;
        }
        let name = if several { format!("Layer {layer}") } else { name.to_owned() };
        out.push(Shape { colour: aci_colour(colour), ..Shape::from_path(&d, &name) });
    }
    if out.is_empty() { Err("There are no outlines in this DXF.".into()) } else { Ok(out) }
}

/// The sections between SECTION and ENDSEC, each starting with its name.
fn sections<'a>(pairs: &'a [Pair<'a>]) -> Vec<&'a [Pair<'a>]> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, p) in pairs.iter().enumerate() {
        match p {
            (0, "SECTION") => start = Some(i + 1),
            (0, "ENDSEC") => {
                if let Some(s) = start.take() {
                    out.extend(pairs.get(s..i));
                }
            }
            _ => {}
        }
    }
    out
}

/// Millimetres in one of the drawing's units ($INSUNITS); a drawing without units is taken
/// to be in millimetres.
fn header_units(section: &[Pair]) -> f64 {
    let at = section.iter().position(|p| *p == (9, "$INSUNITS"));
    let code = at.and_then(|i| section.get(i + 1)).and_then(|(c, v)| (*c == 70).then(|| v.parse::<i32>().ok()).flatten()).unwrap_or(0);
    match code {
        1 => MM_PER_INCH,
        2 => MM_PER_INCH * 12.0,
        5 => 10.0,
        6 => 1000.0,
        8 => MM_PER_INCH / 1_000_000.0,
        9 => MM_PER_INCH / 1000.0,
        10 => MM_PER_INCH * 36.0,
        14 => 100.0,
        _ => 1.0,
    }
}

/// One entity (or table entry): its type and its group codes in order.
#[derive(Clone, Debug)]
struct Entity<'a> {
    kind: &'a str,
    codes: Vec<Pair<'a>>,
}

impl<'a> Entity<'a> {
    fn text(&self, code: i32) -> Option<&'a str> {
        self.codes.iter().find(|(c, _)| *c == code).map(|(_, v)| *v)
    }

    fn num(&self, code: i32) -> Option<f64> {
        self.text(code).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite())
    }

    fn int(&self, code: i32) -> Option<i32> {
        self.text(code).and_then(|v| v.parse::<i32>().ok())
    }

    fn point(&self, code: i32) -> Point {
        (self.num(code).unwrap_or(0.0), self.num(code + 10).unwrap_or(0.0))
    }

    /// Every value of a code, in order.
    fn all(&self, code: i32) -> Vec<f64> {
        self.codes.iter().filter(|(c, _)| *c == code).filter_map(|(_, v)| v.parse::<f64>().ok()).collect()
    }

    /// Whether the entity is drawn mirrored (its extrusion points down), so its x runs the
    /// other way.
    fn mirrored(&self) -> bool {
        self.num(230).is_some_and(|z| z < 0.0)
    }
}

struct Block<'a> {
    base: Point,
    entities: Vec<Entity<'a>>,
}

fn records<'a>(section: &'a [Pair<'a>]) -> Vec<Entity<'a>> {
    let mut out: Vec<Entity> = Vec::new();
    for &(code, value) in section {
        if code == 0 {
            out.push(Entity { kind: value, codes: Vec::new() });
        } else if let Some(e) = out.last_mut() {
            e.codes.push((code, value));
        }
    }
    out
}

/// The outline of each entity drawn, through `m`; blocks inserted where they're placed.
fn draw_entities<'a>(
    entities: &[Entity<'a>],
    blocks: &HashMap<String, Block<'a>>,
    m: &Affine,
    stack: &mut Vec<String>,
    out: &mut dyn FnMut(&Entity<'a>, Vec<El>),
) {
    let mut polyline: Option<(Entity<'a>, Vec<(Point, f64)>)> = None;
    for e in entities {
        // The vertices of an old-style POLYLINE follow it, up to SEQEND.
        if let Some((head, verts)) = &mut polyline {
            match e.kind {
                "VERTEX" => {
                    verts.push((e.point(10), e.num(42).unwrap_or(0.0)));
                    continue;
                }
                _ => {
                    let closed = head.int(70).is_some_and(|f| f & 1 != 0);
                    let path = bulged(verts, closed);
                    let head = head.clone();
                    polyline = None;
                    emit(&head, path, m, out);
                    if e.kind == "SEQEND" {
                        continue;
                    }
                }
            }
        }
        match e.kind {
            // Lines and splines are placed in the drawing's own coordinates, never mirrored.
            "LINE" => out(e, geom::transform(&[El::Move(e.point(10)), El::Line(e.point(11))], m)),
            "LWPOLYLINE" => {
                let mut verts: Vec<(Point, f64)> = Vec::new();
                for &(code, value) in &e.codes {
                    let v = value.parse::<f64>().unwrap_or(0.0);
                    match code {
                        10 => verts.push(((v, 0.0), 0.0)),
                        20 => {
                            if let Some(last) = verts.last_mut() {
                                last.0.1 = v;
                            }
                        }
                        42 => {
                            if let Some(last) = verts.last_mut() {
                                last.1 = v;
                            }
                        }
                        _ => {}
                    }
                }
                let closed = e.int(70).is_some_and(|f| f & 1 != 0);
                emit(e, bulged(&verts, closed), m, out);
            }
            "POLYLINE" => {
                // 3D meshes and polyface meshes aren't outlines.
                if e.int(70).is_none_or(|f| f & (16 | 64) == 0) {
                    polyline = Some((e.clone(), Vec::new()));
                }
            }
            "CIRCLE" => {
                let (c, r) = (e.point(10), e.num(40).unwrap_or(0.0));
                if r > 0.0 {
                    let mut d = geom::ellipse(r * 2.0, r * 2.0);
                    d = geom::transform(&d, &Affine::translate(c.0, c.1));
                    emit(e, d, m, out);
                }
            }
            "ARC" => {
                let (c, r) = (e.point(10), e.num(40).unwrap_or(0.0));
                let (a0, a1) = (e.num(50).unwrap_or(0.0), e.num(51).unwrap_or(360.0));
                if r > 0.0 {
                    emit(e, arc_path(c, r, r, 0.0, a0.to_radians(), a1.to_radians()), m, out);
                }
            }
            "ELLIPSE" => {
                let (c, major) = (e.point(10), e.point(11));
                let ratio = e.num(40).unwrap_or(1.0);
                let rx = major.0.hypot(major.1);
                if rx > 0.0 {
                    let rotation = major.1.atan2(major.0).to_degrees();
                    let (t0, t1) = (e.num(41).unwrap_or(0.0), e.num(42).unwrap_or(std::f64::consts::TAU));
                    // ELLIPSE is placed in the drawing's own coordinates, not the entity's.
                    let path = arc_path(c, rx, rx * ratio, rotation, t0, t1);
                    out(e, geom::transform(&path, m));
                }
            }
            "SPLINE" => {
                let path = spline(e);
                if path.len() >= 2 {
                    out(e, geom::transform(&path, m));
                }
            }
            "INSERT" => {
                let Some(name) = e.text(2) else { continue };
                let Some(block) = blocks.get(name) else { continue };
                if stack.len() > 8 || stack.iter().any(|s| s == name) {
                    continue;
                }
                let at = e.point(10);
                let (sx, sy) = (e.num(41).unwrap_or(1.0), e.num(42).unwrap_or(1.0));
                let turn = e.num(50).unwrap_or(0.0);
                let (cols, rows) = (e.int(70).unwrap_or(1).clamp(1, 100), e.int(71).unwrap_or(1).clamp(1, 100));
                let (dc, dr) = (e.num(44).unwrap_or(0.0), e.num(45).unwrap_or(0.0));
                stack.push(name.to_owned());
                for col in 0..cols {
                    for row in 0..rows {
                        let place = Affine::translate(-block.base.0, -block.base.1)
                            .then(&Affine::scale(sx, sy))
                            .then(&Affine::translate(f64::from(col) * dc, f64::from(row) * dr))
                            // DXF turns anticlockwise with y up, as Affine::rotate does with y down.
                            .then(&Affine::rotate(turn))
                            .then(&Affine::translate(at.0, at.1));
                        let mirror = if e.mirrored() { Affine::scale(-1.0, 1.0) } else { Affine::IDENTITY };
                        draw_entities(&block.entities, blocks, &place.then(&mirror).then(m), stack, out);
                    }
                }
                stack.pop();
            }
            _ => {}
        }
    }
    if let Some((head, verts)) = polyline {
        let closed = head.int(70).is_some_and(|f| f & 1 != 0);
        emit(&head, bulged(&verts, closed), m, out);
    }
}

/// An entity's outline through `m`, mirrored first if the entity is.
fn emit<'a>(e: &Entity<'a>, path: Vec<El>, m: &Affine, out: &mut dyn FnMut(&Entity<'a>, Vec<El>)) {
    if path.len() < 2 {
        return;
    }
    let m = if e.mirrored() { Affine::scale(-1.0, 1.0).then(m) } else { *m };
    out(e, geom::transform(&path, &m));
}

/// A polyline whose vertices may bulge into arcs: the bulge is the tangent of a quarter of
/// the arc's angle, more than nothing going anticlockwise.
fn bulged(verts: &[(Point, f64)], closed: bool) -> Vec<El> {
    let Some(&(first, _)) = verts.first() else { return Vec::new() };
    let mut out = vec![El::Move(first)];
    let n = verts.len();
    let segments = if closed { n } else { n.saturating_sub(1) };
    for i in 0..segments {
        let (Some(&(a, bulge)), Some(&(b, _))) = (verts.get(i), verts.get((i + 1) % n)) else { break };
        if bulge.abs() < 1e-9 || a == b {
            out.push(El::Line(b));
        } else {
            let angle = 4.0 * bulge.atan();
            let chord = geom::dist(a, b);
            let r = chord / (2.0 * (angle / 2.0).sin()).abs();
            // Anticlockwise with y up is the way angles grow, which is SVG's sweep.
            out.extend(geom::arc(a, r, r, 0.0, angle.abs() > std::f64::consts::PI, bulge > 0.0, b));
        }
    }
    if closed {
        out.push(El::Close);
    }
    out
}

/// An elliptical arc from angle `t0` to `t1` (radians, anticlockwise), centred on `c`.
fn arc_path(c: Point, rx: f64, ry: f64, rotation: f64, t0: f64, t1: f64) -> Vec<El> {
    let tau = std::f64::consts::TAU;
    let mut sweep = (t1 - t0).rem_euclid(tau);
    if sweep < 1e-9 {
        sweep = tau;
    }
    let (s, co) = rotation.to_radians().sin_cos();
    let at = |t: f64| {
        let (x, y) = (rx * t.cos(), ry * t.sin());
        (c.0 + x * co - y * s, c.1 + x * s + y * co)
    };
    // A whole ellipse goes in two halves: an arc can't end where it starts.
    let halves = if sweep > tau - 1e-6 { 2 } else { 1 };
    let mut out = vec![El::Move(at(t0))];
    for h in 0..halves {
        let step = sweep / f64::from(halves);
        let (from, to) = (t0 + step * f64::from(h), t0 + step * f64::from(h + 1));
        out.extend(geom::arc(at(from), rx, ry, rotation, step > std::f64::consts::PI, true, at(to)));
    }
    if halves == 2 {
        out.push(El::Close);
    }
    out
}

/// A B-spline (or NURBS) as a polyline through it; through its fit points when it has no
/// control points.
fn spline(e: &Entity) -> Vec<El> {
    let (xs, ys) = (e.all(10), e.all(20));
    let ctrl: Vec<Point> = xs.iter().copied().zip(ys.iter().copied()).collect();
    let fit: Vec<Point> = e.all(11).into_iter().zip(e.all(21)).collect();
    let knots = e.all(40);
    let degree = e.int(71).unwrap_or(3).max(1) as usize;
    let weights = e.all(41);
    let closed = e.int(70).is_some_and(|f| f & 1 != 0);
    let pts: Vec<Point> = if ctrl.len() > degree && knots.len() == ctrl.len() + degree + 1 {
        let w: Vec<f64> = if weights.len() == ctrl.len() { weights } else { vec![1.0; ctrl.len()] };
        let (Some(&lo), Some(&hi)) = (knots.get(degree), knots.get(ctrl.len())) else { return Vec::new() };
        let n = (ctrl.len() * 12).clamp(24, 2000);
        (0..=n).filter_map(|i| de_boor(&ctrl, &w, &knots, degree, lo + (hi - lo) * i as f64 / n as f64)).collect()
    } else if fit.len() >= 2 {
        fit
    } else {
        ctrl
    };
    let mut it = pts.into_iter();
    let Some(first) = it.next() else { return Vec::new() };
    let mut out = vec![El::Move(first)];
    out.extend(it.map(El::Line));
    if closed {
        out.push(El::Close);
    }
    out
}

/// The point on a NURBS curve at `t`, by de Boor's algorithm.
fn de_boor(ctrl: &[Point], w: &[f64], knots: &[f64], p: usize, t: f64) -> Option<Point> {
    let n = ctrl.len();
    // The knot span t falls in, the last one for the very end.
    let k = (p..n).rfind(|&i| knots.get(i).is_some_and(|&u| u <= t)).unwrap_or(p).min(n - 1);
    let mut d: Vec<(f64, f64, f64)> =
        (0..=p).map(|j| ctrl.get(j + k - p).zip(w.get(j + k - p)).map(|(&(x, y), &w)| (x * w, y * w, w))).collect::<Option<_>>()?;
    for r in 1..=p {
        for j in (r..=p).rev() {
            let i = j + k - p;
            let (u0, u1) = (*knots.get(i)?, *knots.get(i + 1 + p - r)?);
            let a = if (u1 - u0).abs() < 1e-12 { 0.0 } else { (t - u0) / (u1 - u0) };
            let (prev, cur) = (*d.get(j - 1)?, *d.get(j)?);
            *d.get_mut(j)? = (prev.0 * (1.0 - a) + cur.0 * a, prev.1 * (1.0 - a) + cur.1 * a, prev.2 * (1.0 - a) + cur.2 * a);
        }
    }
    let &(x, y, w) = d.get(p)?;
    (w.abs() > 1e-12).then(|| (x / w, y / w))
}

/// The AutoCAD colour index as one of the design's colours, for the first few; the rest
/// take the usual colours in turn.
pub(super) fn aci_colour(aci: i32) -> [u8; 3] {
    match aci {
        1 => [0xE0, 0x5A, 0x47],
        2 => [0xE8, 0xA3, 0x17],
        3 => [0x2E, 0x9E, 0x6B],
        4 => [0x1C, 0x9A, 0xC4],
        5 => [0x4F, 0x5B, 0xD5],
        6 => [0xD6, 0x4F, 0x9A],
        _ => COLOURS[0],
    }
}

// ---- joining pieces ----

/// Join open pieces that meet end to end (within `tol`) into longer ones, closing those that
/// come back to where they started. Closed pieces are left as they are.
pub fn chain(pieces: Vec<Vec<El>>, tol: f64) -> Vec<Vec<El>> {
    let mut out = Vec::new();
    let mut open: Vec<Option<Vec<El>>> = Vec::new();
    for p in pieces {
        if p.iter().any(|e| matches!(e, El::Close)) || p.iter().filter(|e| matches!(e, El::Move(_))).count() != 1 {
            out.push(p);
        } else if p.len() >= 2 {
            open.push(Some(p));
        }
    }
    // Where each open piece starts and ends, on a grid of `tol`, to find neighbours quickly.
    let cell = |p: Point| ((p.0 / tol).round() as i64, (p.1 / tol).round() as i64);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, p) in open.iter().enumerate() {
        if let Some(p) = p {
            for end in [start_of(p), end_of(p)] {
                grid.entry(cell(end)).or_default().push(i);
            }
        }
    }
    let near = |grid: &HashMap<(i64, i64), Vec<usize>>, open: &[Option<Vec<El>>], at: Point, not: usize| -> Option<usize> {
        let (cx, cy) = cell(at);
        let mut found = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for &i in grid.get(&(cx + dx, cy + dy)).into_iter().flatten() {
                    if i != not
                        && let Some(Some(p)) = open.get(i)
                        && (geom::dist(start_of(p), at) <= tol || geom::dist(end_of(p), at) <= tol)
                    {
                        found = Some(found.map_or(i, |f: usize| f.min(i)));
                    }
                }
            }
        }
        found
    };
    for i in 0..open.len() {
        let Some(mut path) = open.get_mut(i).and_then(Option::take) else { continue };
        // Grow from the end, then from the start.
        for from_end in [true, false] {
            loop {
                let at = if from_end { end_of(&path) } else { start_of(&path) };
                if geom::dist(start_of(&path), end_of(&path)) <= tol && path.len() > 2 {
                    break;
                }
                let Some(j) = near(&grid, &open, at, i) else { break };
                let Some(next) = open.get_mut(j).and_then(Option::take) else { break };
                let next_starts_here = geom::dist(start_of(&next), at) <= tol;
                path = match (from_end, next_starts_here) {
                    (true, true) => join(path, next),
                    (true, false) => join(path, reverse(&next)),
                    (false, true) => join(reverse(&next), path),
                    (false, false) => join(next, path),
                };
            }
        }
        if path.len() > 2 && geom::dist(start_of(&path), end_of(&path)) <= tol {
            // Land exactly on the start, then close.
            let s = start_of(&path);
            if let Some(last) = path.last_mut() {
                set_end(last, s);
            }
            path.push(El::Close);
        }
        out.push(path);
    }
    out
}

fn start_of(path: &[El]) -> Point {
    match path.first() {
        Some(El::Move(p)) => *p,
        _ => (0.0, 0.0),
    }
}

fn end_of(path: &[El]) -> Point {
    match path.last() {
        Some(El::Move(p) | El::Line(p) | El::Quad(_, p) | El::Cubic(_, _, p)) => *p,
        _ => start_of(path),
    }
}

fn set_end(el: &mut El, to: Point) {
    match el {
        El::Move(p) | El::Line(p) | El::Quad(_, p) | El::Cubic(_, _, p) => *p = to,
        El::Close => {}
    }
}

/// `b` after `a`, where `b` starts at (or very near) `a`'s end.
fn join(mut a: Vec<El>, b: Vec<El>) -> Vec<El> {
    a.extend(b.into_iter().skip(1));
    a
}

/// An open path the other way round.
fn reverse(path: &[El]) -> Vec<El> {
    let mut pts = Vec::new();
    let mut out = vec![El::Move(end_of(path))];
    let mut prev = start_of(path);
    for el in path {
        match *el {
            El::Move(p) => prev = p,
            El::Line(p) => {
                pts.push(El::Line(prev));
                prev = p;
            }
            El::Quad(c, p) => {
                pts.push(El::Quad(c, prev));
                prev = p;
            }
            El::Cubic(c1, c2, p) => {
                pts.push(El::Cubic(c2, c1, prev));
                prev = p;
            }
            El::Close => {}
        }
    }
    out.extend(pts.into_iter().rev());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::Kind;

    fn bounds(s: &Shape) -> geom::Bounds {
        s.bounds().unwrap()
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn an_svg_comes_in_a_shape_a_path_in_millimetres() {
        let file = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50">
            <rect id="box" x="10" y="10" width="30" height="20" fill="#ff0000"/>
            <g transform="translate(50 0)"><circle cx="20" cy="25" r="10" fill="none" stroke="#0000ff"/></g>
            <path d="M0 0 L0 0" stroke="black"/>
            <rect x="0" y="0" width="5" height="5" style="display:none"/>
        </svg>"##;
        let shapes = svg(file, "file").unwrap();
        assert_eq!(shapes.len(), 2, "the empty and hidden ones aren't outlines");
        let b = bounds(&shapes[0]);
        assert!(near(b.x0, 10.0) && near(b.y0, 10.0) && near(b.w(), 30.0) && near(b.h(), 20.0), "{b:?}");
        assert_eq!(shapes[0].name, "box");
        assert_eq!(shapes[0].colour, [255, 0, 0]);
        let c = bounds(&shapes[1]);
        assert!(near(c.center().0, 70.0) && near(c.center().1, 25.0) && near(c.w(), 20.0), "{c:?}");
        assert_eq!(shapes[1].colour, [0, 0, 255], "the stroke's colour when there's no fill");
        assert!(matches!(shapes[1].kind, Kind::Path { .. }));
    }

    #[test]
    fn svg_sizes_are_read_in_pixels_and_text_comes_as_outlines() {
        let file = br#"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96">
            <rect x="0" y="0" width="96" height="48"/>
            <g transform="translate(100 0)"><text x="10" y="80" font-family="Inter" font-size="20">Hi</text></g>
        </svg>"#;
        let shapes = svg(file, "Plain").unwrap();
        assert!(near(bounds(&shapes[0]).w(), 25.4), "96 pixels to the inch");
        assert!(shapes.len() >= 2, "the text too");
        // The text is where it was put, as big as it was: 20 px Inter capitals are about 15 px.
        let text = geom::union_all(shapes[1..].iter().filter_map(Shape::bounds)).unwrap();
        let px = MM_PER_INCH / 96.0;
        assert!((text.x0 / px - 111.0).abs() < 2.0 && (text.y1 / px - 80.0).abs() < 1.0, "{text:?}");
        assert!((text.h() / px - 15.0).abs() < 1.5, "{text:?}");
        assert!(svg(b"<svg xmlns='http://www.w3.org/2000/svg'/>", "x").is_err());
        assert!(svg(b"not svg", "x").is_err());
        let one = svg(br#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"/></svg>"#, "Plain").unwrap();
        assert_eq!(one[0].name, "Plain", "a lone shape takes the file's name");
    }

    fn dxf_of(units: i32, entities: &str) -> String {
        let mut s = format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n{units}\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
        s.push_str(entities);
        s.push_str("0\nENDSEC\n0\nEOF\n");
        s
    }

    #[test]
    fn dxf_lines_that_meet_become_one_closed_outline() {
        // A 1 × 1 in square drawn as four loose lines, in no particular order or direction.
        let lines = "0\nLINE\n8\nCut\n10\n0\n20\n0\n11\n1\n21\n0\n\
                     0\nLINE\n8\nCut\n10\n1\n20\n1\n11\n1\n21\n0\n\
                     0\nLINE\n8\nCut\n10\n0\n20\n1\n11\n1\n21\n1\n\
                     0\nLINE\n8\nCut\n10\n0\n20\n0\n11\n0\n21\n1\n";
        let shapes = dxf(&dxf_of(1, lines), "square").unwrap();
        assert_eq!(shapes.len(), 1);
        assert_eq!(shapes[0].name, "square");
        let polys = shapes[0].polys();
        assert_eq!(polys.len(), 1, "one outline");
        assert!(polys[0].closed);
        let b = bounds(&shapes[0]);
        assert!(near(b.w(), 25.4) && near(b.h(), 25.4), "{b:?}");
    }

    #[test]
    fn dxf_arcs_circles_and_bulges_are_round() {
        // A circle of radius 10 mm, and a slot: two lines and two half-circle bulges.
        let ents = "0\nCIRCLE\n8\nA\n62\n1\n10\n0\n20\n0\n40\n10\n\
                    0\nLWPOLYLINE\n8\nB\n70\n1\n10\n30\n20\n0\n42\n0\n10\n50\n20\n0\n42\n1\n10\n50\n20\n10\n42\n0\n10\n30\n20\n10\n42\n1\n\
                    0\nARC\n8\nB\n10\n100\n20\n0\n40\n5\n50\n0\n51\n180\n";
        let shapes = dxf(&dxf_of(4, ents), "x").unwrap();
        assert_eq!(shapes.len(), 2, "a shape for each layer");
        assert_eq!(shapes[0].name, "Layer A");
        assert_eq!(shapes[0].colour, [0xE0, 0x5A, 0x47], "red, colour 1");
        let c = bounds(&shapes[0]);
        assert!(near(c.w(), 20.0) && near(c.h(), 20.0), "{c:?}");
        let slot = shapes[1].polys();
        let sb = geom::Bounds::of_polys(&slot[..1]).unwrap();
        assert!(near(sb.w(), 30.0) && near(sb.h(), 10.0), "the slot is rounded at both ends: {sb:?}");
        // The arc is the top half of a circle (y up in the DXF), so it rises above its ends.
        let ab = geom::Bounds::of_polys(&slot[1..]).unwrap();
        assert!(near(ab.w(), 10.0) && near(ab.h(), 5.0), "{ab:?}");
    }

    #[test]
    fn dxf_blocks_splines_and_old_polylines() {
        let text = "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nTri\n10\n0\n20\n0\n\
                    0\nPOLYLINE\n70\n1\n0\nVERTEX\n10\n0\n20\n0\n0\nVERTEX\n10\n10\n20\n0\n0\nVERTEX\n10\n0\n20\n10\n0\nSEQEND\n\
                    0\nENDBLK\n0\nENDSEC\n\
                    0\nSECTION\n2\nENTITIES\n\
                    0\nINSERT\n2\nTri\n10\n100\n20\n0\n41\n2\n42\n2\n\
                    0\nINSERT\n2\nTri\n10\n200\n20\n0\n50\n90\n\
                    0\nSPLINE\n70\n8\n71\n3\n72\n8\n73\n4\n40\n0\n40\n0\n40\n0\n40\n0\n40\n1\n40\n1\n40\n1\n40\n1\n\
                    10\n0\n20\n50\n10\n10\n20\n60\n10\n20\n20\n60\n10\n30\n20\n50\n\
                    0\nENDSEC\n0\nEOF\n";
        let shapes = dxf(text, "x").unwrap();
        let polys = shapes[0].polys();
        assert_eq!(polys.len(), 3);
        let b: Vec<geom::Bounds> = polys.iter().map(|p| geom::Bounds::of_polys(std::slice::from_ref(p)).unwrap()).collect();
        assert!(near(b[0].w(), 20.0) && near(b[0].h(), 20.0), "doubled: {:?}", b[0]);
        // Turned a quarter anticlockwise about its corner, so it reaches back from x = 200.
        assert!(near(b[1].w(), 10.0) && near(b[1].h(), 10.0) && near(b[1].x1 - b[0].x0, 100.0), "{:?} {:?}", b[0], b[1]);
        // A cubic Bézier as a spline: from (0,50) to (30,50), bulging up 7.5.
        assert!(!polys[2].closed && near(b[2].w(), 30.0) && near(b[2].h(), 7.5), "{:?}", b[2]);
        assert!(dxf("AutoCAD Binary DXF\r\n", "x").is_err());
        assert!(dxf("hello\nthere\n", "x").is_err());
        assert!(dxf(&dxf_of(0, ""), "x").is_err());
    }

    #[test]
    fn chained_pieces_keep_their_curves() {
        let a = vec![El::Move((0.0, 0.0)), El::Cubic((0.0, 5.0), (10.0, 5.0), (10.0, 0.0))];
        let b = vec![El::Move((0.0, 0.0)), El::Line((10.0, 0.0))];
        let out = chain(vec![a.clone(), b], 0.01);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].last(), Some(&El::Close));
        let len: f64 = geom::flatten(&out[0], 0.001).iter().map(geom::Poly::length).sum();
        let curve: f64 = geom::flatten(&a, 0.001).iter().map(geom::Poly::length).sum();
        assert!((len - curve - 10.0).abs() < 0.01);
        assert_eq!(reverse(&reverse(&a)), a);
    }

    #[test]
    fn a_pdf_page_comes_in_where_it_is_and_an_empty_one_says_why() {
        use crate::design::pdf_import::tests::pdf;
        let dir = std::env::temp_dir().join(format!("import-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a4 = [0.0, 0.0, 595.0, 842.0];
        let tag = dir.join("tag.PDF");
        std::fs::write(&tag, pdf(&[(a4, 0, b"72 698 72 72 re f", ""), (a4, 0, b"BT /F1 9 Tf (Hi) Tj ET", "")], &[])).unwrap();
        assert!(can_import(&tag) && is_pdf(&tag) && !is_pdf(Path::new("tag.svg")));
        let one = file(&tag).unwrap();
        assert!(one.keep_place && one.notes.is_empty());
        assert_eq!(one.shapes.len(), 1);
        assert_eq!(one.shapes[0].name, "tag", "the only shape is named for the file");
        assert!(near(bounds(&one.shapes[0]).x0, 25.4));
        let mut two = Pdf::open_with(&tag, "magiccraft-no-such-program").unwrap();
        let err = pdf_page(&mut two, 2, &tag).unwrap_err();
        assert!(err.starts_with("There's nothing on page 2 of tag.PDF to bring in.\nIts text was left out: it isn't outlined"), "{err}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
