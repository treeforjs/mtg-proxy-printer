//! Saving a design for other programs: as an SVG or a DXF to cut or draw with something
//! else, a PDF to print or share, or a PNG picture.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use image::RgbaImage;
use pdf_writer::types::{LineCapStyle, LineJoinStyle};
use pdf_writer::{Content, Name};
use serde::{Deserialize, Serialize};

use super::geom::{self, Affine, Bounds, El, Point, Poly};
use super::picture::Picture;
use super::render::{self, Placement};
use super::{Design, Kind, MM_PER_INCH, Op, Shape};
use crate::pdf::{ClearImage, FlatImage};

/// The kinds of file a design can be exported as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    #[default]
    Svg,
    Dxf,
    Pdf,
    Png,
}

impl Format {
    pub const ALL: [Format; 4] = [Format::Svg, Format::Dxf, Format::Pdf, Format::Png];

    pub fn extension(self) -> &'static str {
        match self {
            Format::Svg => "svg",
            Format::Dxf => "dxf",
            Format::Pdf => "pdf",
            Format::Png => "png",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Format::Svg => "SVG",
            Format::Dxf => "DXF",
            Format::Pdf => "PDF",
            Format::Png => "PNG",
        }
    }

    /// What the file is good for.
    pub fn about(self) -> &'static str {
        match self {
            Format::Svg => {
                "Every shape as an outline in its colour, at its real size, for Inkscape, Cricut Design Space and the like. Printed shapes are filled, and pictures go in too."
            }
            Format::Dxf => "Outlines only, as lines, on a layer for each colour, for CAD programs and laser cutters.",
            Format::Pdf => "A page the size of the material with the design on it as it looks here, to print or to send.",
            Format::Png => "A picture of the design as it looks here, on a clear background.",
        }
    }

    /// The format a file's name asks for, by its extension.
    pub fn of(path: &Path) -> Option<Format> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        Format::ALL.into_iter().find(|f| f.extension() == ext)
    }
}

/// A PNG's resolution unless another is chosen, and the resolutions it can have, in pixels
/// per inch.
pub const DEFAULT_DPI: u32 = 300;
pub const DPI_RANGE: RangeInclusive<u32> = 50..=1200;
/// The most pixels a PNG is drawn with: more would take gigabytes of memory.
const MOST_PIXELS: u64 = 120_000_000;

/// How a cut line is drawn, and a pen line, in millimetres.
const CUT_LINE: f64 = 0.25;
const PEN_LINE: f64 = 0.12;
/// A fold's dashes and the gaps between them, in millimetres.
const SCORE_DASH: f64 = 1.5;
const SCORE_GAP: f64 = 1.0;

/// How the design is exported, as last chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Export {
    pub format: Format,
    /// Only the shapes selected, rather than the whole design.
    pub selection: bool,
    /// A PNG's pixels per inch.
    pub dpi: u32,
}

impl Default for Export {
    fn default() -> Self {
        Self { format: Format::Svg, selection: false, dpi: DEFAULT_DPI }
    }
}

/// The file to write and its format: the format its name's extension asks for, or else
/// `chosen`, with its extension added to the name.
pub fn target(path: &Path, chosen: Format) -> (PathBuf, Format) {
    match Format::of(path) {
        Some(f) => (path.to_path_buf(), f),
        None => {
            let mut name = path.as_os_str().to_owned();
            name.push(".");
            name.push(chosen.extension());
            (PathBuf::from(name), chosen)
        }
    }
}

/// The size of a PNG of the design at `dpi`, in pixels: the material's size.
pub fn png_size(design: &Design, dpi: u32) -> (u32, u32) {
    let scale = f64::from(dpi) / MM_PER_INCH;
    // A hair less, so a size that comes out whole isn't a pixel too big by rounding.
    let px = |mm: f64| (mm * scale - 1e-6).ceil().max(1.0) as u32;
    (px(design.material.w), px(design.material.h))
}

/// The design with only the shapes to export: those shown, and of them only `only` (with
/// the rest of their groups) when it's given.
fn chosen(design: &Design, only: Option<&[u64]>) -> Result<Design, String> {
    let keep: Option<HashSet<u64>> = only.map(|ids| design.with_groups(ids).into_iter().collect());
    let mut d = design.clone();
    d.shapes.retain(|s| !s.hidden && keep.as_ref().is_none_or(|k| k.contains(&s.id)));
    if d.shapes.is_empty() {
        return Err(if only.is_some() { "Nothing is selected to export." } else { "There's nothing in the design to export." }.into());
    }
    Ok(d)
}

/// The design (or only the shapes `only`) as a file in `format`. A PNG is drawn at `dpi`;
/// a PDF's document is called `title`.
pub fn bytes(design: &Design, only: Option<&[u64]>, format: Format, dpi: u32, title: &str) -> Result<Vec<u8>, String> {
    let d = chosen(design, only)?;
    Ok(match format {
        Format::Svg => svg(&d).into_bytes(),
        Format::Dxf => dxf(&d)?.into_bytes(),
        Format::Pdf => pdf(&d, title),
        Format::Png => png(&d, dpi)?,
    })
}

/// Write the design to `path` (see [`target`]), and say where it went.
pub fn write(design: &Design, only: Option<&[u64]>, path: &Path, chosen: Format, dpi: u32) -> Result<PathBuf, String> {
    let (path, format) = target(path, chosen);
    let title = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Design");
    let data = bytes(design, only, format, dpi, title)?;
    std::fs::write(&path, data).map_err(|e| format!("Couldn't write {}: {e}", path.display()))?;
    Ok(path)
}

/// A number as short as it reads, to a ten-thousandth of a millimetre.
fn num(v: f64) -> String {
    let v = if v.abs() < 5e-5 { 0.0 } else { v };
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The picture's pixels with its background taken out, as it's drawn.
fn clear_pixels(p: &Picture) -> Option<RgbaImage> {
    let img = p.image()?;
    let gone = super::picture::removed(&img, &p.background);
    let mut img = (*img).clone();
    for (px, &out) in img.pixels_mut().zip(gone.iter()) {
        if out {
            px.0 = [0, 0, 0, 0];
        }
    }
    Some(img)
}

fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    img.write_with_encoder(image::codecs::png::PngEncoder::new(&mut out)).map_err(|e| format!("Couldn't make the PNG: {e}"))?;
    Ok(out)
}

// ---- SVG ----

/// The design as an SVG the size of the material, measured in millimetres: each shape a
/// path in its colour, named as it is, so it comes back as it was when it's imported.
pub fn svg(design: &Design) -> String {
    let (w, h) = (num(design.material.w), num(design.material.h));
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}">"#
    );
    let mut names = HashSet::new();
    for s in &design.shapes {
        svg_shape(&mut out, s, &Affine::IDENTITY, false, &mut names);
    }
    out.push_str("</svg>\n");
    out
}

/// One shape, through `m` from where it is to the page. A `part` of a flattened shape is
/// printed, like the shape it's in.
fn svg_shape(out: &mut String, s: &Shape, m: &Affine, part: bool, names: &mut HashSet<String>) {
    let at = s.matrix().then(m);
    let id = escape(&unique(&s.name, names));
    if !s.parts.is_empty() {
        // What it prints, then the outline round it all that's cut.
        out.push_str("<g>\n");
        for p in s.parts.iter().filter(|p| !p.hidden) {
            svg_shape(out, p, &at, true, names);
        }
        out.push_str("</g>\n");
        let d = geom::to_svg(&geom::transform(&s.outline(), &at));
        let _ = writeln!(out, r#"<path id="{id}" d="{d}" {}/>"#, stroke(s.colour, CUT_LINE, None));
        return;
    }
    if let Kind::Image(p) = &s.kind {
        let Some(png) = clear_pixels(p).and_then(|img| encode_png(&img).ok()) else { return };
        let [a, b, c, d, e, f] = at.0.map(num);
        let _ = writeln!(
            out,
            r#"<image id="{id}" x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="none" transform="matrix({a} {b} {c} {d} {e} {f})" xlink:href="data:image/png;base64,{}"/>"#,
            num(-p.w / 2.0),
            num(-p.h / 2.0),
            num(p.w),
            num(p.h),
            base64::engine::general_purpose::STANDARD.encode(png)
        );
        return;
    }
    let path = geom::transform(&s.outline(), &at);
    if path.is_empty() {
        return;
    }
    let style = if s.is_closed() && (s.print || (part && s.op.fills())) {
        // Fonts mark their holes by the way round they go, so letters fill by winding.
        let rule = if matches!(s.kind, Kind::Text(_)) { "nonzero" } else { "evenodd" };
        format!(r#"fill="{}" fill-rule="{rule}""#, hex(s.colour))
    } else {
        match s.op {
            Op::Cut => stroke(s.colour, CUT_LINE, None),
            Op::Score => stroke(s.colour, CUT_LINE, Some((SCORE_DASH, SCORE_GAP))),
            Op::Draw => stroke(s.colour, PEN_LINE, None),
            Op::Perforate { cut, gap } => stroke(s.colour, CUT_LINE, Some((cut, gap))),
        }
    };
    let _ = writeln!(out, r#"<path id="{id}" d="{}" {style}/>"#, geom::to_svg(&path));
}

/// A line's look: `width` mm wide, in dashes and gaps when `dash` is given.
fn stroke(colour: [u8; 3], width: f64, dash: Option<(f64, f64)>) -> String {
    let mut s = format!(r#"fill="none" stroke="{}" stroke-width="{}" stroke-linejoin="round""#, hex(colour), num(width));
    match dash {
        Some((on, off)) => {
            let _ = write!(s, r#" stroke-dasharray="{} {}""#, num(on), num(off));
        }
        None => s.push_str(r#" stroke-linecap="round""#),
    }
    s
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// The name, or a number after it when another shape has it already: ids in an SVG are
/// each used once.
fn unique(name: &str, names: &mut HashSet<String>) -> String {
    let base = if name.trim().is_empty() { "Shape" } else { name };
    let mut id = base.to_owned();
    let mut n = 2;
    while !names.insert(id.clone()) {
        id = format!("{base} {n}");
        n += 1;
    }
    id
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

// ---- DXF ----

/// The colours a DXF names by number, as the importer reads them back, and black, grey and
/// light grey.
fn aci_palette() -> [(i32, [u8; 3]); 9] {
    let own = super::import::aci_colour;
    [(1, own(1)), (2, own(2)), (3, own(3)), (4, own(4)), (5, own(5)), (6, own(6)), (7, [0, 0, 0]), (8, [128, 128, 128]), (9, [192, 192, 192])]
}

/// The nearest colour a DXF can name.
fn aci(c: [u8; 3]) -> i32 {
    let far = |o: [u8; 3]| c.iter().zip(o).map(|(&a, b)| (i32::from(a) - i32::from(b)).pow(2)).sum::<i32>();
    aci_palette().into_iter().min_by_key(|&(_, o)| far(o)).map_or(7, |(n, _)| n)
}

/// The design's outlines as a DXF (the old R12 kind, which everything reads), in
/// millimetres with y up: each outline a polyline, on a layer for its colour. Pictures
/// have no outlines to give it, and a flattened shape gives only the outline that's cut.
pub fn dxf(design: &Design) -> Result<String, String> {
    let page_h = design.material.h;
    let mut layers: Vec<[u8; 3]> = Vec::new();
    let mut lines: Vec<(usize, Poly)> = Vec::new();
    for s in design.shapes.iter().filter(|s| !matches!(s.kind, Kind::Image(_))) {
        let polys: Vec<Poly> = s.polys().into_iter().filter(|p| p.pts.len() >= 2).collect();
        if polys.is_empty() {
            continue;
        }
        let layer = layers.iter().position(|&c| c == s.colour).unwrap_or_else(|| {
            layers.push(s.colour);
            layers.len() - 1
        });
        for mut p in polys {
            // A loop is closed by its flag, not by going back to its first point.
            if p.closed && p.pts.len() > 2 && p.pts.first() == p.pts.last() {
                p.pts.pop();
            }
            p.pts = p.pts.iter().map(|&(x, y)| (x, page_h - y)).collect();
            lines.push((layer, p));
        }
    }
    let Some(b) = Bounds::of_points(lines.iter().flat_map(|(_, p)| &p.pts)) else {
        return Err("There are no outlines to put in a DXF: it holds lines, not pictures.".into());
    };
    let name = |c: [u8; 3]| format!("COLOUR_{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
    let mut out = String::new();
    let mut put = |code: i32, value: &str| {
        let _ = writeln!(out, "{code:>3}\n{value}");
    };
    put(0, "SECTION");
    put(2, "HEADER");
    put(9, "$ACADVER");
    put(1, "AC1009");
    // Millimetres.
    put(9, "$INSUNITS");
    put(70, "4");
    put(9, "$EXTMIN");
    put(10, &num(b.x0));
    put(20, &num(b.y0));
    put(30, "0");
    put(9, "$EXTMAX");
    put(10, &num(b.x1));
    put(20, &num(b.y1));
    put(30, "0");
    put(0, "ENDSEC");
    put(0, "SECTION");
    put(2, "TABLES");
    put(0, "TABLE");
    put(2, "LTYPE");
    put(70, "1");
    put(0, "LTYPE");
    put(2, "CONTINUOUS");
    put(70, "0");
    put(3, "Solid line");
    put(72, "65");
    put(73, "0");
    put(40, "0");
    put(0, "ENDTAB");
    put(0, "TABLE");
    put(2, "LAYER");
    put(70, &layers.len().to_string());
    for &c in &layers {
        put(0, "LAYER");
        put(2, &name(c));
        put(70, "0");
        put(62, &aci(c).to_string());
        put(6, "CONTINUOUS");
    }
    put(0, "ENDTAB");
    put(0, "ENDSEC");
    put(0, "SECTION");
    put(2, "ENTITIES");
    for (layer, p) in &lines {
        let layer = layers.get(*layer).map(|&c| name(c)).unwrap_or_default();
        put(0, "POLYLINE");
        put(8, &layer);
        put(66, "1");
        put(10, "0");
        put(20, "0");
        put(30, "0");
        put(70, if p.closed { "1" } else { "0" });
        for &(x, y) in &p.pts {
            put(0, "VERTEX");
            put(8, &layer);
            put(10, &num(x));
            put(20, &num(y));
            put(30, "0");
        }
        put(0, "SEQEND");
        put(8, &layer);
    }
    put(0, "ENDSEC");
    put(0, "EOF");
    Ok(out)
}

// ---- PDF ----

/// The design as a PDF page the size of the material, drawn as it looks on the mat: cut
/// shapes filled, folds dashed, pen lines thin, pictures as they are.
pub fn pdf(design: &Design, title: &str) -> Vec<u8> {
    let (w, h) = (design.material.w, design.material.h);
    let k = 72.0 / MM_PER_INCH;
    let mut c = Content::new();
    // Drawn in millimetres from the top-left corner, as on the mat.
    c.transform([k as f32, 0.0, 0.0, -k as f32, 0.0, (h * k) as f32]);
    c.set_line_join(LineJoinStyle::RoundJoin);
    c.set_line_cap(LineCapStyle::RoundCap);
    let mut pictures = Vec::new();
    for s in &design.shapes {
        pdf_shape(&mut c, s, &Affine::IDENTITY, &mut pictures);
    }
    crate::pdf::drawing_pdf(title, (w, h), c, &pictures)
}

/// One shape, through `m` from where it is to the page, as [`render::draw_through`] draws
/// it.
fn pdf_shape(c: &mut Content, s: &Shape, m: &Affine, pictures: &mut Vec<ClearImage>) {
    let at = s.matrix().then(m);
    if !s.parts.is_empty() {
        for p in s.parts.iter().filter(|p| !p.hidden) {
            pdf_shape(c, p, &at, pictures);
        }
        return;
    }
    if let Kind::Image(p) = &s.kind {
        let Some(img) = clear_pixels(p) else { return };
        let (pw, ph) = img.dimensions();
        let (mut rgb, mut alpha) = (Vec::with_capacity(img.as_raw().len() / 4 * 3), Vec::with_capacity(img.as_raw().len() / 4));
        for px in img.pixels() {
            let [r, g, b, a] = px.0;
            rgb.extend([r, g, b]);
            alpha.push(a);
        }
        let name = format!("Im{}", pictures.len());
        pictures.push(ClearImage {
            rgb: FlatImage::rgb(&rgb, pw, ph),
            alpha: FlatImage { zlib: miniz_oxide::deflate::compress_to_vec_zlib(&alpha, 6), width: pw, height: ph },
        });
        // A picture fills the square from (0, 0) to (1, 1), its top row at the top.
        let place = Affine([p.w, 0.0, 0.0, -p.h, -p.w / 2.0, p.h / 2.0]).then(&at);
        c.save_state();
        c.transform(place.0.map(|v| v as f32));
        c.x_object(Name(name.as_bytes()));
        c.restore_state();
        return;
    }
    let path = geom::transform(&s.outline(), &at);
    let colour = if s.op == Op::Score { render::fold_colour(s.colour) } else { s.colour };
    let [r, g, b] = colour.map(|v| f32::from(v) / 255.0);
    if s.op.fills() && s.is_closed() {
        c.set_fill_rgb(r, g, b);
        pdf_path(c, &path);
        if matches!(s.kind, Kind::Text(_)) {
            c.fill_nonzero();
        } else {
            c.fill_even_odd();
        }
        return;
    }
    c.save_state();
    c.set_stroke_rgb(r, g, b);
    c.set_line_width(if s.op == Op::Draw { PEN_LINE } else { CUT_LINE } as f32);
    match s.op {
        Op::Perforate { cut, gap } => {
            // The very dashes the blade will cut, bridges and all.
            for poly in geom::flatten(&path, geom::TOLERANCE_MM) {
                for dash in super::ops::dashes(&poly.cut_points(), poly.closed, cut, gap) {
                    pdf_polyline(c, &dash);
                }
            }
        }
        Op::Score => {
            c.set_line_cap(LineCapStyle::ButtCap);
            c.set_dash_pattern([SCORE_DASH as f32, SCORE_GAP as f32], 0.0);
            pdf_path(c, &path);
        }
        Op::Cut | Op::Draw => {
            pdf_path(c, &path);
        }
    }
    c.stroke();
    c.restore_state();
}

fn pdf_path(c: &mut Content, path: &[El]) {
    let f = |(x, y): Point| (x as f32, y as f32);
    let (mut cur, mut start) = ((0.0, 0.0), (0.0, 0.0));
    for el in path {
        match *el {
            El::Move(p) => {
                let (x, y) = f(p);
                c.move_to(x, y);
                (cur, start) = (p, p);
            }
            El::Line(p) => {
                let (x, y) = f(p);
                c.line_to(x, y);
                cur = p;
            }
            El::Quad(q, p) => {
                // The same curve, as a PDF draws it.
                let third = |a: Point, b: Point| (a.0 + (b.0 - a.0) * 2.0 / 3.0, a.1 + (b.1 - a.1) * 2.0 / 3.0);
                let ((x1, y1), (x2, y2), (x, y)) = (f(third(cur, q)), f(third(p, q)), f(p));
                c.cubic_to(x1, y1, x2, y2, x, y);
                cur = p;
            }
            El::Cubic(c1, c2, p) => {
                let ((x1, y1), (x2, y2), (x, y)) = (f(c1), f(c2), f(p));
                c.cubic_to(x1, y1, x2, y2, x, y);
                cur = p;
            }
            El::Close => {
                c.close_path();
                cur = start;
            }
        }
    }
}

fn pdf_polyline(c: &mut Content, pts: &[Point]) {
    for (i, &(x, y)) in pts.iter().enumerate() {
        if i == 0 {
            c.move_to(x as f32, y as f32);
        } else {
            c.line_to(x as f32, y as f32);
        }
    }
}

// ---- PNG ----

/// The design as a PNG the size of the material at `dpi`, as it looks on the mat, on a
/// clear background. The file says its resolution, so it comes back at its size.
pub fn png(design: &Design, dpi: u32) -> Result<Vec<u8>, String> {
    let dpi = dpi.clamp(*DPI_RANGE.start(), *DPI_RANGE.end());
    let (w, h) = png_size(design, dpi);
    if u64::from(w) * u64::from(h) > MOST_PIXELS {
        return Err(format!("At {dpi} dpi the picture would be {w} × {h} pixels, which is more than can be drawn. Choose a lower resolution."));
    }
    let scale = f64::from(dpi) / MM_PER_INCH;
    let at = Placement { scale, origin: (0.0, 0.0) };
    let line = ((CUT_LINE * scale) as f32).max(1.0);
    let pixmap = render::render(design, w, h, &at, line).ok_or_else(|| "There isn't room to draw a picture that big.".to_owned())?;
    let mut data = pixmap.take();
    // Drawn with its colours premultiplied, which a PNG doesn't have.
    for [r, g, b, a] in data.as_chunks_mut::<4>().0 {
        if *a > 0 && *a < 255 {
            let a16 = u16::from(*a);
            for c in [r, g, b] {
                *c = ((u16::from(*c) * 255 + a16 / 2) / a16).min(255) as u8;
            }
        }
    }
    let img = RgbaImage::from_raw(w, h, data).ok_or_else(|| "The picture came out the wrong size.".to_owned())?;
    Ok(with_ppi(encode_png(&img)?, f64::from(dpi)))
}

/// The PNG with a pHYs chunk saying it has `ppi` pixels to the inch.
fn with_ppi(mut png: Vec<u8>, ppi: f64) -> Vec<u8> {
    // After the 8-byte signature and the 25-byte IHDR chunk every PNG starts with.
    const AFTER_HEADER: usize = 33;
    if png.len() < AFTER_HEADER {
        return png;
    }
    let per_metre = (ppi / MM_PER_INCH * 1000.0).round() as u32;
    let mut body = b"pHYs".to_vec();
    body.extend(per_metre.to_be_bytes());
    body.extend(per_metre.to_be_bytes());
    // In metres.
    body.push(1);
    let mut chunk = 9u32.to_be_bytes().to_vec();
    chunk.extend(&body);
    chunk.extend(crc32(&body).to_be_bytes());
    png.splice(AFTER_HEADER..AFTER_HEADER, chunk);
    png
}

/// The check a PNG chunk ends with.
fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::import;
    use crate::design::text::Text;

    fn close(a: Bounds, b: Bounds, slop: f64) -> bool {
        (a.x0 - b.x0).abs() < slop && (a.y0 - b.y0).abs() < slop && (a.x1 - b.x1).abs() < slop && (a.y1 - b.y1).abs() < slop
    }

    /// A rectangle turned, a heart to score, a pen line, a printed star, a perforated
    /// ellipse and some words, each in a colour of its own, and a picture.
    fn sample() -> Design {
        let mut d = Design::default();
        let shapes = [
            Shape { rotation: 30.0, ..Shape::new(Kind::Rect { w: 40.0, h: 20.0, corner: 3.0 }, (60.0, 70.0)) },
            Shape { op: Op::Score, ..Shape::new(Kind::Heart { w: 30.0, h: 30.0 }, (150.0, 80.0)) },
            Shape { op: Op::Draw, ..Shape::new(Kind::Line { length: 50.0 }, (100.0, 200.0)) },
            Shape { print: true, ..Shape::new(Kind::Star { w: 40.0, h: 40.0, points: 5, inner: 0.5 }, (220.0, 220.0)) },
            Shape { op: Op::Perforate { cut: 3.0, gap: 1.0 }, sx: -1.5, ..Shape::new(Kind::Ellipse { w: 30.0, h: 20.0 }, (80.0, 250.0)) },
            Shape::new(Kind::Text(Text { size: 20.0, ..Text::new("Hi") }), (200.0, 150.0)),
        ];
        for (i, s) in shapes.into_iter().enumerate() {
            let colour = crate::design::COLOURS.get(i).copied().unwrap();
            d.add(Shape { colour, ..s });
        }
        let img = RgbaImage::from_fn(20, 10, |x, _| image::Rgba(if x < 10 { [200, 0, 0, 255] } else { [0, 0, 200, 255] }));
        let p = Picture::from_bytes(crate::design::picture::tests::png(&img, Some(MM_PER_INCH))).unwrap();
        d.add(Shape { rotation: 90.0, ..Shape::new(Kind::Image(p), (250.0, 40.0)) });
        d
    }

    #[test]
    fn formats_go_by_the_name_or_the_choice() {
        assert_eq!(Format::of(Path::new("a/b.SVG")), Some(Format::Svg));
        assert_eq!(Format::of(Path::new("b.dxf")), Some(Format::Dxf));
        assert_eq!(Format::of(Path::new("b.txt")), None);
        assert_eq!(target(Path::new("x/cat.pdf"), Format::Png), (PathBuf::from("x/cat.pdf"), Format::Pdf));
        assert_eq!(target(Path::new("x/cat"), Format::Png), (PathBuf::from("x/cat.png"), Format::Png));
        assert_eq!(target(Path::new("x/cat.v2"), Format::Dxf), (PathBuf::from("x/cat.v2.dxf"), Format::Dxf));
        let json = serde_json::to_string(&Export { format: Format::Png, selection: true, dpi: 600 }).unwrap();
        assert_eq!(serde_json::from_str::<Export>(&json).unwrap(), Export { format: Format::Png, selection: true, dpi: 600 });
        assert_eq!(serde_json::from_str::<Export>("{}").unwrap(), Export::default());
    }

    #[test]
    fn an_svg_imports_back_the_same_size_and_in_the_same_place() {
        let d = sample();
        let text = svg(&d);
        assert!(text.contains(r#"width="304.8mm" height="304.8mm" viewBox="0 0 304.8 304.8""#), "{text}");
        assert!(!text.contains("<text"), "words go as their outlines");
        assert!(text.contains(r#"<image id="Picture""#) && text.contains("data:image/png;base64,"), "pictures go in");
        assert!(text.contains("stroke-dasharray=\"1.5 1\""), "the fold is dashed");
        assert!(text.contains("stroke-dasharray=\"3 1\""), "the perforation too");
        let printed = crate::design::COLOURS.get(3).copied().unwrap();
        assert!(text.contains(&format!(r#"fill="{}" fill-rule="evenodd""#, hex(printed))), "the printed star is filled");
        let back = import::svg(text.as_bytes(), "Back").unwrap();
        let outlines: Vec<&Shape> = d.shapes.iter().filter(|s| !matches!(s.kind, Kind::Image(_))).collect();
        assert_eq!(back.len(), outlines.len(), "a shape for each outline, and none for the picture");
        for (was, now) in outlines.iter().zip(&back) {
            assert_eq!(now.name, was.name);
            assert_eq!(now.colour, was.colour, "{}", was.name);
            assert!(close(was.bounds().unwrap(), now.bounds().unwrap(), 0.05), "{}: {:?} {:?}", was.name, was.bounds(), now.bounds());
        }
        // Imported into a design, it stays where it was.
        let mut again = Design::default();
        let ids = again.import(back.clone(), true);
        let was = geom::union_all(outlines.iter().filter_map(|s| s.bounds())).unwrap();
        assert!(close(again.bounds(&ids).unwrap(), was, 0.05));
    }

    #[test]
    fn a_dxf_imports_back_the_same_size_with_a_layer_for_each_colour() {
        let mut d = Design::default();
        let red = import::aci_colour(1);
        let green = import::aci_colour(3);
        d.add(Shape { colour: red, rotation: 20.0, ..Shape::new(Kind::Rect { w: 40.0, h: 20.0, corner: 4.0 }, (60.0, 70.0)) });
        d.add(Shape { colour: green, ..Shape::new(Kind::Heart { w: 30.0, h: 30.0 }, (150.0, 200.0)) });
        d.add(Shape { colour: red, op: Op::Score, ..Shape::new(Kind::Line { length: 30.0 }, (60.0, 120.0)) });
        let text = dxf(&d).unwrap();
        assert!(text.contains("AC1009") && text.contains("$INSUNITS"));
        assert!(text.contains("COLOUR_E05A47") && text.contains("COLOUR_2E9E6B"));
        let back = import::dxf(&text, "Back").unwrap();
        assert_eq!(back.len(), 2, "one shape a layer");
        // A DXF's y runs up from the bottom of the page.
        let up = |b: Bounds| Bounds::new(b.x0, b.y0 + d.material.h, b.x1, b.y1 + d.material.h);
        let reds = d.bounds(&[1, 3]).unwrap();
        let greens = d.bounds(&[2]).unwrap();
        let (r, g) = (back.first().unwrap(), back.get(1).unwrap());
        assert_eq!((r.colour, g.colour), (red, green));
        assert!(close(up(r.bounds().unwrap()), reds, 0.05), "{:?} {reds:?}", r.bounds());
        assert!(close(up(g.bounds().unwrap()), greens, 0.05), "{:?} {greens:?}", g.bounds());
        // Colours a DXF can't name go on the nearest it can.
        assert_eq!(aci([0x5C, 0x6B, 0x73]), 8);
        assert_eq!(aci([250, 10, 10]), 1);
        // Pictures have no lines to give it.
        let mut pictures = sample();
        pictures.shapes.retain(|s| matches!(s.kind, Kind::Image(_)));
        assert!(dxf(&pictures).is_err());
    }

    #[test]
    fn a_png_is_the_material_at_the_resolution_chosen() {
        let mut d = Design { material: crate::design::Material { w: 101.6, h: 50.8 }, ..Design::default() };
        let colour = [0x2E, 0x9E, 0x6B];
        d.add(Shape { colour, ..Shape::new(Kind::Rect { w: 20.0, h: 20.0, corner: 0.0 }, (20.0, 20.0)) });
        let data = png(&d, 150).unwrap();
        let img = image::load_from_memory(&data).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (600, 300));
        assert_eq!(png_size(&d, 150), (600, 300));
        assert_eq!(img.get_pixel(590, 290).0, [0, 0, 0, 0], "a clear background");
        assert_eq!(img.get_pixel(118, 118).0, [0x2E, 0x9E, 0x6B, 255], "the square, filled");
        // It says how big it is, so it comes back the size of the material.
        let p = Picture::from_bytes(data).unwrap();
        assert!((p.w - 101.6).abs() < 0.1 && (p.h - 50.8).abs() < 0.1, "{} × {}", p.w, p.h);
        let too_big = Design { material: crate::design::Material { w: 609.6, h: 609.6 }, ..d };
        assert!(png(&too_big, 1200).is_err());
    }

    #[test]
    fn a_pdf_is_a_page_the_size_of_the_material() {
        let mut d = sample();
        d.material = crate::design::Material { w: 215.9, h: 279.4 };
        let data = bytes(&d, None, Format::Pdf, DEFAULT_DPI, "Sample").unwrap();
        assert!(data.starts_with(b"%PDF"));
        let text = String::from_utf8_lossy(&data);
        let at = text.find("/MediaBox [").unwrap();
        let rest = text.get(at + "/MediaBox [".len()..).unwrap();
        let numbers: Vec<f64> = rest.split(']').next().unwrap().split_whitespace().map(|n| n.parse().unwrap()).collect();
        assert_eq!(numbers.len(), 4);
        for (got, want) in numbers.iter().zip([0.0, 0.0, 612.0, 792.0]) {
            assert!((got - want).abs() < 0.01, "{numbers:?}");
        }
        assert!(text.contains("/SMask"), "the picture keeps its clear parts");
    }

    #[test]
    fn only_the_selection_is_exported_when_asked() {
        let mut d = sample();
        let star = d.shapes.get(3).map(|s| s.id).unwrap();
        let heart = d.shapes.get(1).map(|s| s.id).unwrap();
        let text = String::from_utf8(bytes(&d, Some(&[star]), Format::Svg, DEFAULT_DPI, "").unwrap()).unwrap();
        assert_eq!(text.matches("<path").count(), 1);
        // A group goes whole, and hidden shapes not at all.
        d.group(&[star, heart]);
        d.get_mut(heart).unwrap().hidden = true;
        let text = String::from_utf8(bytes(&d, Some(&[star]), Format::Svg, DEFAULT_DPI, "").unwrap()).unwrap();
        assert_eq!(text.matches("<path").count(), 1);
        d.get_mut(heart).unwrap().hidden = false;
        let text = String::from_utf8(bytes(&d, Some(&[star]), Format::Svg, DEFAULT_DPI, "").unwrap()).unwrap();
        assert_eq!(text.matches("<path").count(), 2);
        assert!(bytes(&d, Some(&[]), Format::Svg, DEFAULT_DPI, "").is_err());
        assert!(bytes(&Design::default(), None, Format::Png, DEFAULT_DPI, "").is_err());
    }

    #[test]
    fn names_are_made_safe_and_used_once() {
        let mut names = HashSet::new();
        assert_eq!(unique("Heart", &mut names), "Heart");
        assert_eq!(unique("Heart", &mut names), "Heart 2");
        assert_eq!(unique(" ", &mut names), "Shape");
        assert_eq!(escape(r#"Tom & "Jerry" <3"#), "Tom &amp; &quot;Jerry&quot; &lt;3");
        assert_eq!(num(1.0), "1");
        assert_eq!(num(-0.00001), "0");
        assert_eq!(num(12.34567), "12.3457");
        // The check PNG files use, on the bytes the standard tests it with.
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
