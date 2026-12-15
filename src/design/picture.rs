//! Pictures in designs: PNG and JPG photos and drawings, kept inside the design file so it
//! needs nothing else to open. A picture prints rather than cuts. Its background can be
//! taken out, and it can be traced into outlines to cut round it, or into layers of vinyl, a
//! colour each (see [`super::separation`]).

use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use image::{ImageDecoder, RgbaImage};
use serde::{Deserialize, Serialize};

use super::geom::{self, Affine, El, Point, Poly};
use super::separation::{Layers, Palette};
use super::{Design, Kind, MM_PER_INCH, Shape};

/// The kinds of picture that can be added, by extension.
pub const EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];

/// Pixels per inch for a picture whose file doesn't say.
pub const DEFAULT_PPI: f64 = 150.0;

/// Under this many pixels per inch, a picture may print blurry.
pub const BLURRY_PPI: f64 = 150.0;

/// Tracing works on a copy no bigger than this across: finer than a blade can follow at
/// any size that fits on the mat.
const TRACE_MAX_PX: u32 = 1200;

/// Smaller copies for drawing a picture small stop at this size.
const SMALLEST_COPY_PX: u32 = 32;

pub fn is_picture(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// What happens to a picture's background. Kept as settings, so the picture itself never
/// changes and the background can always come back.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Background {
    pub remove: Removal,
    /// The colour taken out, for `Removal::Colour`.
    pub colour: [u8; 3],
    /// How far a colour may be from the background's, 0–100, and still be taken out.
    pub tolerance: f64,
}

impl Default for Background {
    fn default() -> Self {
        Self { remove: Removal::Keep, colour: [255, 255, 255], tolerance: 12.0 }
    }
}

impl Background {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Removal {
    /// Keep the whole picture.
    #[default]
    Keep,
    /// Take out the background round the picture: the colour at its edges, as far in as it
    /// goes without a break.
    Edges,
    /// Take out one colour, wherever it is.
    Colour,
}

/// How a picture is traced into outlines. Kept with the picture, so tracing it again starts
/// from the same place.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trace {
    pub by: TraceBy,
    /// For `TraceBy::Lightness`: parts darker than this, 0–100, are traced round.
    pub threshold: f64,
    /// For `TraceBy::Colour`: parts this colour...
    pub colour: [u8; 3],
    /// ...or within this of it, 0–100.
    pub tolerance: f64,
    /// 0–100: more follows the picture more closely and keeps smaller specks.
    pub detail: f64,
    /// 0–100: more rounds the outline into smooth curves, keeping only its sharpest corners.
    pub smoothing: f64,
    /// Only the outer edge: no holes, and nothing inside them.
    pub outer: bool,
}

impl Default for Trace {
    fn default() -> Self {
        Self { by: TraceBy::Lightness, threshold: 50.0, colour: [0, 0, 0], tolerance: 20.0, detail: 50.0, smoothing: 50.0, outer: false }
    }
}

impl Trace {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TraceBy {
    /// Round the dark parts.
    #[default]
    Lightness,
    /// Round the parts of one colour.
    Colour,
    /// Round everything left once the background is taken out.
    Shape,
}

/// A picture on the mat: the file it came from, kept whole, and how big it's shown.
#[derive(Clone, Serialize, Deserialize)]
pub struct Picture {
    /// The PNG or JPG file as it was.
    #[serde(with = "base64_bytes")]
    pub data: Arc<[u8]>,
    /// Its size in pixels, the right way up.
    pub px: [u32; 2],
    /// Its size on the mat in millimetres, before it's stretched or turned.
    pub w: f64,
    pub h: f64,
    #[serde(default, skip_serializing_if = "Background::is_default")]
    pub background: Background,
    #[serde(default, skip_serializing_if = "Trace::is_default")]
    pub trace: Trace,
    /// How it's made into layers of vinyl, a colour each.
    #[serde(default, skip_serializing_if = "Layers::is_default")]
    pub layers: Layers,
    /// The decoded pixels and what's made from them, shared by every copy of the picture
    /// (undo keeps a copy of the design for every step).
    #[serde(skip)]
    cache: Arc<Cache>,
}

impl PartialEq for Picture {
    fn eq(&self, o: &Self) -> bool {
        // The same file, the same size and the same settings: the cache follows from them.
        self.data == o.data
            && self.px == o.px
            && self.w == o.w
            && self.h == o.h
            && self.background == o.background
            && self.trace == o.trace
            && self.layers == o.layers
    }
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Picture")
            .field("bytes", &self.data.len())
            .field("px", &self.px)
            .field("w", &self.w)
            .field("h", &self.h)
            .field("background", &self.background)
            .field("trace", &self.trace)
            .field("layers", &self.layers)
            .finish()
    }
}

#[derive(Default)]
struct Cache {
    image: OnceLock<Option<Arc<RgbaImage>>>,
    /// The copy tracing works on.
    small: OnceLock<Option<Arc<RgbaImage>>>,
    colours: OnceLock<Vec<[u8; 3]>>,
    /// The picture as it's drawn, for the background settings it was made with.
    shown: Mutex<Option<(Background, Arc<Shown>)>>,
    /// What the background settings take out of the small copy.
    small_removed: Mutex<Option<(Background, Arc<Vec<bool>>)>>,
    /// The colours found for its layers.
    palette: Mutex<Option<FoundFor>>,
}

/// Colours found for a picture's layers, with the background settings and the number of
/// colours they were found with.
type FoundFor = ((Background, usize), Arc<Palette>);

/// A picture ready to draw: premultiplied, its background taken out, and smaller copies of
/// it, each half the size of the last, to draw it small without it looking rough.
pub struct Shown {
    pub copies: Vec<tiny_skia::Pixmap>,
}

impl Picture {
    /// A picture from a PNG or JPG file's bytes, sized by the pixels per inch the file gives
    /// (or 150 when it doesn't say).
    pub fn from_bytes(data: Vec<u8>) -> Result<Picture, String> {
        let image = decode(&data)?;
        let (pw, ph) = image.dimensions();
        if pw == 0 || ph == 0 {
            return Err("This picture has no pixels.".into());
        }
        let ppi = file_ppi(&data).unwrap_or(DEFAULT_PPI);
        let cache = Cache::default();
        let _ = cache.image.set(Some(Arc::new(image)));
        Ok(Picture {
            data: data.into(),
            px: [pw, ph],
            w: tidy(f64::from(pw) / ppi * MM_PER_INCH),
            h: tidy(f64::from(ph) / ppi * MM_PER_INCH),
            background: Background::default(),
            trace: Trace::default(),
            layers: Layers::default(),
            cache: Arc::new(cache),
        })
    }

    pub fn read(path: &Path) -> Result<Picture, String> {
        let data = std::fs::read(path).map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
        Self::from_bytes(data)
    }

    /// Pixels per inch at the size it's shown: the fewer of across and down.
    pub fn ppi(&self) -> f64 {
        let across = f64::from(self.px[0]) / (self.w / MM_PER_INCH).max(1e-9);
        let down = f64::from(self.px[1]) / (self.h / MM_PER_INCH).max(1e-9);
        across.min(down)
    }

    /// Shrink the picture, keeping its proportions, to fit in `w` × `h`.
    pub fn fit_within(&mut self, w: f64, h: f64) {
        let f = (w / self.w).min(h / self.h);
        if f.is_finite() && f > 0.0 && f < 1.0 {
            self.w = tidy(self.w * f);
            self.h = tidy(self.h * f);
        }
    }

    /// The pixels, decoded the first time they're needed.
    pub fn image(&self) -> Option<Arc<RgbaImage>> {
        self.cache.image.get_or_init(|| decode(&self.data).ok().map(Arc::new)).clone()
    }

    /// The copy tracing works on.
    pub(super) fn small(&self) -> Option<Arc<RgbaImage>> {
        self.cache
            .small
            .get_or_init(|| {
                let img = self.image()?;
                let (w, h) = img.dimensions();
                let long = w.max(h);
                if long <= TRACE_MAX_PX {
                    return Some(img);
                }
                let f = f64::from(TRACE_MAX_PX) / f64::from(long);
                let (sw, sh) = (((f64::from(w) * f).round() as u32).max(1), ((f64::from(h) * f).round() as u32).max(1));
                Some(Arc::new(image::imageops::resize(&*img, sw, sh, image::imageops::FilterType::Triangle)))
            })
            .clone()
    }

    /// Which pixels of the copy tracing works on the background settings take out.
    pub(super) fn small_removed(&self, small: &RgbaImage) -> Arc<Vec<bool>> {
        if let Ok(c) = self.cache.small_removed.lock()
            && let Some((bg, r)) = &*c
            && *bg == self.background
        {
            return r.clone();
        }
        let r = Arc::new(removed(small, &self.background));
        if let Ok(mut c) = self.cache.small_removed.lock() {
            *c = Some((self.background, r.clone()));
        }
        r
    }

    /// The colours its layers are made from (see [`super::separation`]): found once for the
    /// background settings and the number of colours.
    pub fn palette(&self) -> Option<Arc<Palette>> {
        let key = (self.background, self.layers.count());
        if let Ok(c) = self.cache.palette.lock()
            && let Some((k, p)) = &*c
            && *k == key
        {
            return Some(p.clone());
        }
        let img = self.small()?;
        let removed = self.small_removed(&img);
        let palette = Arc::new(super::separation::palette(&img, &removed, key.1));
        if let Ok(mut c) = self.cache.palette.lock() {
            *c = Some((key, palette.clone()));
        }
        Some(palette)
    }

    /// The picture's main colours, the commonest first: to pick one to take out or trace.
    pub fn colours(&self) -> Vec<[u8; 3]> {
        self.cache.colours.get_or_init(|| self.small().map(|img| main_colours(&img, 8)).unwrap_or_default()).clone()
    }

    /// The colour round the picture's edges: what "from the edges" takes out.
    pub fn edge_colour(&self) -> Option<[u8; 3]> {
        self.small().map(|img| edge_colour(&img))
    }

    /// The picture as it's drawn, its background taken out.
    pub fn shown(&self) -> Option<Arc<Shown>> {
        if let Ok(c) = self.cache.shown.lock()
            && let Some((bg, s)) = &*c
            && *bg == self.background
        {
            return Some(s.clone());
        }
        let img = self.image()?;
        let gone = removed(&img, &self.background);
        let mut data = Vec::with_capacity(img.as_raw().len());
        for (p, &out) in img.pixels().zip(gone.iter()) {
            let [r, g, b, a] = p.0;
            let a = if out { 0 } else { a };
            let pre = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
            data.extend([pre(r), pre(g), pre(b), a]);
        }
        let size = tiny_skia::IntSize::from_wh(img.width(), img.height())?;
        let mut copies = vec![tiny_skia::Pixmap::from_vec(data, size)?];
        while let Some(last) = copies.last()
            && last.width().max(last.height()) > SMALLEST_COPY_PX
            && let Some(half) = halve(last)
        {
            copies.push(half);
        }
        let shown = Arc::new(Shown { copies });
        if let Ok(mut c) = self.cache.shown.lock() {
            *c = Some((self.background, shown.clone()));
        }
        Some(shown)
    }

    /// Draw the picture through `m`, from its own frame (millimetres from its middle) to
    /// pixels.
    pub fn draw(&self, pixmap: &mut tiny_skia::Pixmap, m: &Affine) {
        let Some(shown) = self.shown() else { return };
        // The smallest copy that still has a pixel for every pixel it covers; past that,
        // drawing it smaller skips pixels and looks rough.
        let place = |c: &tiny_skia::Pixmap| {
            Affine::scale(self.w / f64::from(c.width()), self.h / f64::from(c.height()))
                .then(&Affine::translate(-self.w / 2.0, -self.h / 2.0))
                .then(m)
        };
        let copy = shown.copies.iter().take_while(|c| place(c).scale_factor() <= 1.0).last().or_else(|| shown.copies.first());
        let Some(copy) = copy else { return };
        let [a, b, c, d, e, f] = place(copy).0.map(|v| v as f32);
        let paint = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..tiny_skia::PixmapPaint::default() };
        pixmap.draw_pixmap(0, 0, copy.as_ref(), &paint, tiny_skia::Transform::from_row(a, b, c, d, e, f), None);
    }

    /// The outlines tracing finds with the picture's own trace settings, in millimetres from
    /// its middle.
    pub fn traced(&self) -> Traced {
        let Some(img) = self.small() else { return Traced::default() };
        let removed = self.small_removed(&img);
        trace(&img, &removed, &self.trace, self.w, self.h)
    }
}

/// Read a picture file's pixels, turned the right way up when a camera says it was held
/// sideways.
fn decode(data: &[u8]) -> Result<RgbaImage, String> {
    let unreadable = |e: image::ImageError| format!("This picture can't be read: {e}.");
    let reader =
        image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().map_err(|e| format!("This picture can't be read: {e}."))?;
    let mut decoder = reader.into_decoder().map_err(unreadable)?;
    let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(decoder).map_err(unreadable)?;
    img.apply_orientation(orientation);
    Ok(img.into_rgba8())
}

/// The pixels per inch a picture file says it has, when it says something believable.
pub fn file_ppi(data: &[u8]) -> Option<f64> {
    png_ppi(data).or_else(|| jpeg_ppi(data)).filter(|p| (10.0..=10000.0).contains(p))
}

fn be32(d: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(i..i + 4)?.try_into().ok()?))
}

fn be16(d: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes(d.get(i..i + 2)?.try_into().ok()?))
}

/// A PNG's pHYs chunk: pixels per metre.
fn png_ppi(data: &[u8]) -> Option<f64> {
    let mut at = 8;
    if data.get(..8)? != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    while let Some(len) = be32(data, at) {
        let len = len as usize;
        let kind = data.get(at + 4..at + 8)?;
        if kind == b"pHYs" {
            let across = be32(data, at + 8)?;
            // Unit 1 is the metre; 0 only gives the pixels' shape.
            return (data.get(at + 16) == Some(&1)).then(|| f64::from(across) * MM_PER_INCH / 1000.0);
        }
        if kind == b"IDAT" {
            // It comes before the pixels, or not at all.
            return None;
        }
        at += 12 + len;
    }
    None
}

/// A JPG's JFIF density, or else its EXIF resolution.
fn jpeg_ppi(data: &[u8]) -> Option<f64> {
    if data.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut at = 2;
    let mut exif = None;
    while data.get(at) == Some(&0xFF) {
        let marker = *data.get(at + 1)?;
        // The pixels start here: no more settings after.
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        // Padding before a marker.
        if marker == 0xFF {
            at += 1;
            continue;
        }
        let len = usize::from(be16(data, at + 2)?);
        let body = data.get(at + 4..at + 2 + len)?;
        if marker == 0xE0 && body.starts_with(b"JFIF\0") {
            let (unit, across) = (*body.get(7)?, f64::from(be16(body, 8)?));
            match unit {
                1 => return Some(across),
                2 => return Some(across * 2.54),
                _ => {}
            }
        } else if marker == 0xE1 && body.starts_with(b"Exif\0\0") {
            exif = body.get(6..).and_then(exif_ppi);
        }
        at += 2 + len;
    }
    exif
}

/// The XResolution in EXIF's first directory, in pixels per inch.
fn exif_ppi(tiff: &[u8]) -> Option<f64> {
    let le = match tiff.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |i: usize| -> Option<u16> {
        let b: [u8; 2] = tiff.get(i..i + 2)?.try_into().ok()?;
        Some(if le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
    };
    let u32_at = |i: usize| -> Option<u32> {
        let b: [u8; 4] = tiff.get(i..i + 4)?.try_into().ok()?;
        Some(if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
    };
    let ifd = u32_at(4)? as usize;
    let (mut res, mut unit) = (None, 2);
    for k in 0..usize::from(u16_at(ifd)?) {
        let e = ifd + 2 + 12 * k;
        match u16_at(e)? {
            0x011A => {
                let off = u32_at(e + 8)? as usize;
                let (num, den) = (u32_at(off)?, u32_at(off + 4)?);
                res = (den > 0).then(|| f64::from(num) / f64::from(den));
            }
            0x0128 => unit = u16_at(e + 8)?,
            _ => {}
        }
    }
    match unit {
        3 => res.map(|r| r * 2.54),
        _ => res,
    }
}

/// How different two colours are, from 0 (the same) to 1 (black and white).
fn distance(a: [f64; 3], b: [u8; 3]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - f64::from(y)).powi(2)).sum::<f64>().sqrt() / (255.0 * 3f64.sqrt())
}

fn rgb(p: &image::Rgba<u8>) -> [f64; 3] {
    let [r, g, b, _] = p.0;
    [f64::from(r), f64::from(g), f64::from(b)]
}

/// Which pixels the background settings take out, row by row.
pub fn removed(img: &RgbaImage, bg: &Background) -> Vec<bool> {
    let tol = bg.tolerance.clamp(0.0, 100.0) / 100.0;
    match bg.remove {
        Removal::Keep => vec![false; img.as_raw().len() / 4],
        Removal::Colour => img.pixels().map(|p| distance(rgb(p), bg.colour) <= tol).collect(),
        Removal::Edges => flood(img, edge_colour(img), tol),
    }
}

/// Everything joined to the picture's edges that's within `tol` of `colour` (or already
/// see-through): a flood fill from every edge at once.
fn flood(img: &RgbaImage, colour: [u8; 3], tol: f64) -> Vec<bool> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let passable = |i: usize| {
        let (x, y) = ((i % w.max(1)) as u32, (i / w.max(1)) as u32);
        img.get_pixel_checked(x, y).is_some_and(|p| p.0[3] < 128 || distance(rgb(p), colour) <= tol)
    };
    let mut out = vec![false; w * h];
    let mut stack: Vec<usize> = Vec::new();
    let visit = |i: usize, out: &mut Vec<bool>, stack: &mut Vec<usize>| {
        if out.get(i) == Some(&false) && passable(i) {
            if let Some(o) = out.get_mut(i) {
                *o = true;
            }
            stack.push(i);
        }
    };
    for x in 0..w {
        visit(x, &mut out, &mut stack);
        visit((h.saturating_sub(1)) * w + x, &mut out, &mut stack);
    }
    for y in 0..h {
        visit(y * w, &mut out, &mut stack);
        visit(y * w + w.saturating_sub(1), &mut out, &mut stack);
    }
    while let Some(i) = stack.pop() {
        let (x, y) = (i % w, i / w);
        if x > 0 {
            visit(i - 1, &mut out, &mut stack);
        }
        if x + 1 < w {
            visit(i + 1, &mut out, &mut stack);
        }
        if y > 0 {
            visit(i - w, &mut out, &mut stack);
        }
        if y + 1 < h {
            visit(i + w, &mut out, &mut stack);
        }
    }
    out
}

/// The commonest colour along the picture's edges, leaving out see-through pixels: its
/// background, most likely. White when the edges are all see-through.
fn edge_colour(img: &RgbaImage) -> [u8; 3] {
    let (w, h) = img.dimensions();
    let mut edge: Vec<[u8; 3]> = Vec::new();
    let mut add = |x: u32, y: u32| {
        if let Some(p) = img.get_pixel_checked(x, y)
            && p.0[3] >= 128
        {
            let [r, g, b, _] = p.0;
            edge.push([r, g, b]);
        }
    };
    for x in 0..w {
        add(x, 0);
        add(x, h.saturating_sub(1));
    }
    for y in 0..h {
        add(0, y);
        add(w.saturating_sub(1), y);
    }
    commonest(&edge, 5, 1).first().copied().unwrap_or([255, 255, 255])
}

/// The picture's commonest colours, up to `n`, leaving out see-through pixels.
fn main_colours(img: &RgbaImage, n: usize) -> Vec<[u8; 3]> {
    let opaque: Vec<[u8; 3]> = img.pixels().filter(|p| p.0[3] >= 128).map(|p| [p.0[0], p.0[1], p.0[2]]).collect();
    let mut out: Vec<[u8; 3]> = Vec::new();
    // Colours close to one already chosen are left out: they'd look the same.
    for c in commonest(&opaque, 4, opaque.len() / 200 + 1) {
        if out.iter().all(|o| distance(c.map(f64::from), *o) > 0.08) {
            out.push(c);
        }
        if out.len() == n {
            break;
        }
    }
    out
}

/// Colours grouped by their top `bits` bits, the commonest group first, each the average of
/// its colours; groups of fewer than `min` are left out.
fn commonest(colours: &[[u8; 3]], bits: u32, min: usize) -> Vec<[u8; 3]> {
    let shift = 8 - bits;
    let mut groups: std::collections::HashMap<u32, (usize, [u64; 3])> = std::collections::HashMap::new();
    for c in colours {
        let key = c.iter().fold(0u32, |k, &v| (k << bits) | u32::from(v >> shift));
        let g = groups.entry(key).or_insert((0, [0; 3]));
        g.0 += 1;
        for (sum, v) in g.1.iter_mut().zip(c) {
            *sum += u64::from(*v);
        }
    }
    let mut list: Vec<(u32, (usize, [u64; 3]))> = groups.into_iter().filter(|(_, (count, _))| *count >= min).collect();
    // Ties go the same way every time.
    list.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(b.0.cmp(&a.0)));
    list.into_iter().map(|(_, (count, sums))| sums.map(|s| (s / count.max(1) as u64) as u8)).collect()
}

/// A size in millimetres to a ten-thousandth, which reads back from a design file exactly.
fn tidy(mm: f64) -> f64 {
    (mm * 1e4).round() / 1e4
}

/// A copy half the size each way, each pixel the average of the four it covers.
fn halve(p: &tiny_skia::Pixmap) -> Option<tiny_skia::Pixmap> {
    let (w, h) = (p.width() as usize, p.height() as usize);
    let (hw, hh) = (w.div_ceil(2), h.div_ceil(2));
    let src = p.data();
    let mut out = vec![0u8; hw * hh * 4];
    for y in 0..hh {
        for x in 0..hw {
            let mut sum = [0u32; 4];
            let mut n = 0;
            for (sx, sy) in [(2 * x, 2 * y), (2 * x + 1, 2 * y), (2 * x, 2 * y + 1), (2 * x + 1, 2 * y + 1)] {
                if sx < w
                    && sy < h
                    && let Some(px) = src.get((sy * w + sx) * 4..(sy * w + sx) * 4 + 4)
                {
                    for (s, v) in sum.iter_mut().zip(px) {
                        *s += u32::from(*v);
                    }
                    n += 1;
                }
            }
            if let Some(dst) = out.get_mut((y * hw + x) * 4..(y * hw + x) * 4 + 4) {
                for (d, s) in dst.iter_mut().zip(sum) {
                    *d = (s / n.max(1)) as u8;
                }
            }
        }
    }
    tiny_skia::Pixmap::from_vec(out, tiny_skia::IntSize::from_wh(hw as u32, hh as u32)?)
}

// ---- tracing ----

/// What tracing a picture finds: its outlines, in millimetres from the picture's middle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Traced {
    pub d: Vec<El>,
    /// The outlines, holes and all.
    pub outlines: usize,
    pub holes: usize,
}

/// Trace the picture's pixels (`removed` being what its background settings take out) into
/// outlines for a picture `w_mm` × `h_mm`: marching squares round what's traced, then
/// fewer points where they make no difference, then curves through them.
pub fn trace(img: &RgbaImage, removed: &[bool], t: &Trace, w_mm: f64, h_mm: f64) -> Traced {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Traced::default();
    }
    let field = field(img, removed, t);
    outlines(&field, (w, h), t, (w_mm, h_mm), speck(w, h, t.detail))
}

/// The smallest speck, in square pixels, that tracing a picture `w` × `h` pixels keeps: a
/// fiftieth of the picture across with no detail, a five-hundredth with all of it.
pub fn speck(w: u32, h: u32, detail: f64) -> f64 {
    let speck = f64::from(w.max(h)) * (0.02 - 0.018 * (detail / 100.0).clamp(0.0, 1.0));
    (speck * speck).max(2.0)
}

/// The outlines where `field` (`w` × `h` pixels, row by row, more than nothing inside what's
/// traced) crosses nothing, for a picture `w_mm` × `h_mm`, leaving out loops smaller than
/// `min_area` square pixels: marching squares round what's traced, then fewer points where
/// they make no difference, then curves through them.
pub fn outlines(field: &[f32], (w, h): (u32, u32), t: &Trace, (w_mm, h_mm): (f64, f64), min_area: f64) -> Traced {
    if w == 0 || h == 0 {
        return Traced::default();
    }
    let loops = contours(field, w as usize, h as usize);
    let detail = (t.detail / 100.0).clamp(0.0, 1.0);
    let smooth = (t.smoothing / 100.0).clamp(0.0, 1.0);
    let mut polys: Vec<Poly> = loops.into_iter().filter(|p| p.area2().abs() / 2.0 >= min_area).collect();
    if t.outer {
        polys = outermost(polys);
    }
    // How far, in pixels, the outline may stray to save a point.
    let eps = 1.5 - 1.2 * detail;
    let passes = (smooth * 2.0).round() as usize;
    let (sx, sy) = (w_mm / f64::from(w), h_mm / f64::from(h));
    // Rounding a corner may take the outline a pixel or so from where it was traced, more
    // with more smoothing.
    let stray = (1.0 + 3.0 * smooth) * (sx + sy) / 2.0;
    let mut out = Traced::default();
    for p in polys {
        let (pts, fixed) = corners(&p.pts);
        let pts = simplify(&relax(&pts, &fixed, passes), &fixed, eps);
        if pts.len() < 3 {
            continue;
        }
        let mm: Vec<Point> = pts.iter().map(|&(x, y)| (x * sx - w_mm / 2.0, y * sy - h_mm / 2.0)).collect();
        if p.area2() < 0.0 {
            out.holes += 1;
        }
        out.outlines += 1;
        out.d.extend(curves(&mm, smooth, stray));
    }
    out
}

/// The field's value outside the picture, and where its background is taken out: as far out
/// as a solid pixel is in, so the outline runs along the edge between them.
const OUT: f32 = -0.5;

/// For each pixel, how far it's into what's traced: more than nothing inside, less than
/// nothing outside, with the outline where it crosses nothing.
fn field(img: &RgbaImage, removed: &[bool], t: &Trace) -> Vec<f32> {
    let threshold = t.threshold.clamp(0.0, 100.0) / 100.0;
    let tol = t.tolerance.clamp(0.0, 100.0) / 100.0;
    img.pixels()
        .zip(removed.iter().copied().chain(std::iter::repeat(false)))
        .map(|(p, gone)| {
            let [r, g, b, a] = p.0;
            if gone || a == 0 {
                return OUT;
            }
            let alpha = f64::from(a) / 255.0;
            // As it would look printed on white.
            let over = |c: u8| f64::from(c) * alpha + 255.0 * (1.0 - alpha);
            let v = match t.by {
                TraceBy::Shape => alpha - 0.5,
                TraceBy::Lightness => threshold - (0.299 * over(r) + 0.587 * over(g) + 0.114 * over(b)) / 255.0,
                // A little over nothing, so a tolerance of nothing still traces the colour itself.
                TraceBy::Colour => tol + 1e-3 - distance([over(r), over(g), over(b)], t.colour),
            };
            v as f32
        })
        .collect()
}

/// The loops where the field crosses nothing, by marching squares over the pixels' middles,
/// with nothing all round the picture so every loop closes. Each runs with what's traced on
/// its right: outlines clockwise on screen and holes the other way. In pixels from the
/// picture's top-left corner.
fn contours(field: &[f32], w: usize, h: usize) -> Vec<Poly> {
    const NONE: u32 = u32::MAX;
    let (gw, gh) = (w + 2, h + 2);
    let v = |x: usize, y: usize| -> f32 {
        if x == 0 || y == 0 || x > w || y > h {
            return OUT;
        }
        field.get((y - 1) * w + (x - 1)).copied().unwrap_or(OUT)
    };
    // Each edge between two neighbouring samples, across or down, and where the outline
    // goes next from the point where it crosses it.
    let edge = |x: usize, y: usize, down: bool| 2 * (y * gw + x) + usize::from(down);
    let mut next = vec![NONE; 2 * gw * gh];
    for cy in 0..gh - 1 {
        for cx in 0..gw - 1 {
            let corners = [(cx, cy), (cx + 1, cy), (cx + 1, cy + 1), (cx, cy + 1)];
            let vals = corners.map(|(x, y)| v(x, y));
            let inside = vals.map(|a| a > 0.0);
            let bits = inside.iter().fold(0u8, |acc, &b| (acc << 1) | u8::from(b));
            if bits == 0 || bits == 0b1111 {
                continue;
            }
            // The square's sides going round it clockwise, from its top-left corner, and
            // where the outline crosses them: leaving what's traced, or coming into it.
            let sides = [edge(cx, cy, false), edge(cx + 1, cy, true), edge(cx, cy + 1, false), edge(cx, cy, true)];
            let mut crossings = [(0usize, false); 4];
            let mut n = 0;
            for ((side, a), b) in sides.iter().zip(inside).zip(inside.iter().cycle().skip(1)) {
                if a != *b
                    && let Some(c) = crossings.get_mut(n)
                {
                    *c = (*side, a);
                    n += 1;
                }
            }
            // Where two opposite corners are in, the middle decides whether they're joined.
            let joined = vals.iter().sum::<f32>() > 0.0;
            for (i, &(from, leaving)) in crossings.iter().take(n).enumerate() {
                if !leaving {
                    continue;
                }
                let j = if joined { (i + 1) % n } else { (i + n - 1) % n };
                if let (Some(slot), Some(&(to, _))) = (next.get_mut(from), crossings.get(j)) {
                    *slot = to as u32;
                }
            }
        }
    }
    let point = |e: usize| -> Point {
        let (cell, down) = (e / 2, e % 2 == 1);
        let (x, y) = (cell % gw, cell / gw);
        let (bx, by) = if down { (x, y + 1) } else { (x + 1, y) };
        let (va, vb) = (v(x, y), v(bx, by));
        let t = if (va - vb).abs() > 1e-12 { f64::from(va / (va - vb)).clamp(0.0, 1.0) } else { 0.5 };
        let (px, py) = if down { (x as f64, y as f64 + t) } else { (x as f64 + t, y as f64) };
        // The samples are the pixels' middles, and the first is outside the picture.
        (px - 0.5, py - 0.5)
    };
    let mut out = Vec::new();
    for start in 0..next.len() {
        if next.get(start).is_none_or(|&n| n == NONE) {
            continue;
        }
        let mut pts: Vec<Point> = Vec::new();
        let mut at = start;
        loop {
            let p = point(at);
            if pts.last() != Some(&p) {
                pts.push(p);
            }
            let Some(slot) = next.get_mut(at) else { break };
            let to = std::mem::replace(slot, NONE);
            if to == NONE || to as usize == start {
                break;
            }
            at = to as usize;
        }
        if pts.len() > 1 && pts.first() == pts.last() {
            pts.pop();
        }
        if pts.len() >= 3 {
            out.push(Poly::closed(pts));
        }
    }
    out
}

/// Only the loops inside no other: the outer edges.
fn outermost(polys: Vec<Poly>) -> Vec<Poly> {
    let bounds: Vec<Option<geom::Bounds>> = polys.iter().map(|p| geom::Bounds::of_points(&p.pts)).collect();
    let keep: Vec<bool> = polys
        .iter()
        .zip(&bounds)
        .enumerate()
        .map(|(i, (p, b))| {
            let Some(first) = p.pts.first() else { return false };
            !polys.iter().zip(&bounds).enumerate().any(|(j, (o, ob))| {
                j != i && ob.zip(*b).is_some_and(|(ob, b)| ob.contains_bounds(&b)) && geom::inside(std::slice::from_ref(o), *first)
            })
        })
        .collect();
    polys.into_iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| p).collect()
}

/// The corners of a loop traced round pixels, where it turns by more than 60° across a few
/// pixels. Marching squares cuts a pixel's corner off; each corner becomes one point again,
/// where the lines either side of it meet. Returns the loop, and which of its points are
/// corners.
fn corners(pts: &[Point]) -> (Vec<Point>, Vec<bool>) {
    let n = pts.len();
    if n < 8 {
        return (pts.to_vec(), vec![false; n]);
    }
    let at = |i: usize| pts.get(i % n).copied().unwrap_or_default();
    let dir = |a: Point, b: Point| (b.1 - a.1).atan2(b.0 - a.0);
    // The turn from the line just before each point to the line just after it.
    let turns: Vec<f64> = (0..n)
        .map(|i| {
            let t = dir(at(i + 1), at(i + 3)) - dir(at(i + n - 3), at(i + n - 1));
            (t + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
        })
        .map(f64::abs)
        .collect();
    let sharp = |i: usize| turns.get(i % n).is_some_and(|&t| t > 60f64.to_radians());
    // Start where it's not turning, so no run of corner points goes past the end.
    let Some(start) = (0..n).find(|&i| !sharp(i)) else { return (pts.to_vec(), vec![false; n]) };
    let (mut out, mut fixed) = (Vec::with_capacity(n), Vec::with_capacity(n));
    let mut k = 0;
    while k < n {
        let i = start + k;
        if !sharp(i) {
            out.push(at(i));
            fixed.push(false);
            k += 1;
            continue;
        }
        let mut j = i;
        while j + 1 < start + n && sharp(j + 1) {
            j += 1;
        }
        let run: Vec<Point> = (i..=j).map(at).collect();
        let middle = (run.iter().map(|p| p.0).sum::<f64>() / run.len() as f64, run.iter().map(|p| p.1).sum::<f64>() / run.len() as f64);
        let corner = meet(at(i + n - 3), at(i + n - 1), at(j + 1), at(j + 3)).filter(|&c| geom::dist(c, middle) < 2.0).unwrap_or(middle);
        out.push(corner);
        fixed.push(true);
        k += j - i + 1;
    }
    (out, fixed)
}

/// Where the line through `a` and `b` meets the line through `c` and `d`, if they're far
/// from parallel.
fn meet(a: Point, b: Point, c: Point, d: Point) -> Option<Point> {
    let (r, s) = ((b.0 - a.0, b.1 - a.1), (d.0 - c.0, d.1 - c.1));
    let cross = r.0 * s.1 - r.1 * s.0;
    if cross.abs() < 1e-9 * (r.0.hypot(r.1) * s.0.hypot(s.1)).max(1e-12) {
        return None;
    }
    let t = ((c.0 - a.0) * s.1 - (c.1 - a.1) * s.0) / cross;
    Some((a.0 + r.0 * t, a.1 + r.1 * t))
}

/// A loop's points eased towards their neighbours `passes` times, smoothing the steps of
/// the pixels. Corners stay where they are.
fn relax(pts: &[Point], fixed: &[bool], passes: usize) -> Vec<Point> {
    let mut pts = pts.to_vec();
    let n = pts.len();
    if n < 3 {
        return pts;
    }
    for _ in 0..passes {
        let prev = pts.iter().cycle().skip(n - 1);
        let next = pts.iter().cycle().skip(1);
        pts = pts
            .iter()
            .zip(prev)
            .zip(next)
            .zip(fixed.iter().chain(std::iter::repeat(&false)))
            .map(|(((p, a), b), &f)| if f { *p } else { ((a.0 + 2.0 * p.0 + b.0) / 4.0, (a.1 + 2.0 * p.1 + b.1) / 4.0) })
            .collect();
    }
    pts
}

/// A loop with only the points that keep it within `eps` of where it was (Douglas–Peucker),
/// always keeping its corners. Without corners it's split at its first point and the point
/// furthest from it.
fn simplify(pts: &[Point], fixed: &[bool], eps: f64) -> Vec<Point> {
    let n = pts.len();
    let Some(&first) = pts.first() else { return Vec::new() };
    if n < 4 {
        return pts.to_vec();
    }
    let far = pts.iter().enumerate().max_by(|a, b| geom::dist(first, *a.1).total_cmp(&geom::dist(first, *b.1))).map_or(0, |(i, _)| i);
    // Once round, back to the first point.
    let ring: Vec<Point> = pts.iter().chain(std::iter::once(&first)).copied().collect();
    let mut keep: Vec<bool> = fixed.iter().copied().chain(std::iter::repeat(false)).take(n + 1).collect();
    for k in [0, far, n] {
        if let Some(slot) = keep.get_mut(k) {
            *slot = true;
        }
    }
    let kept: Vec<usize> = keep.iter().enumerate().filter(|(_, k)| **k).map(|(i, _)| i).collect();
    let mut stack: Vec<(usize, usize)> = kept.windows(2).filter_map(|w| if let [a, b] = w { Some((*a, *b)) } else { None }).collect();
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let (Some(&pa), Some(&pb)) = (ring.get(a), ring.get(b)) else { continue };
        let worst =
            ring.iter().enumerate().take(b).skip(a + 1).map(|(i, &p)| (i, geom::segment_distance(p, pa, pb))).max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((i, d)) = worst
            && d > eps
        {
            if let Some(slot) = keep.get_mut(i) {
                *slot = true;
            }
            stack.push((a, i));
            stack.push((i, b));
        }
    }
    ring.into_iter().zip(keep).take(n).filter(|(_, k)| *k).map(|(p, _)| p).collect()
}

/// A loop through the points: straight lines with no smoothing, otherwise curves through
/// them that keep only corners sharper than the smoothing allows, and corners that rounding
/// would take more than `stray` from the lines either side of them (a corner between two long
/// straight sides, which would bulge).
pub fn curves(pts: &[Point], smooth: f64, stray: f64) -> Vec<El> {
    let n = pts.len();
    let Some(&first) = pts.first() else { return Vec::new() };
    let at = |i: usize| pts.get(i % n).copied().unwrap_or(first);
    let mut out = vec![El::Move(first)];
    if smooth < 0.05 || n < 3 {
        out.extend(pts.iter().skip(1).map(|&p| El::Line(p)));
        out.push(El::Close);
        return out;
    }
    // Turns sharper than this stay corners: 30° with a little smoothing, 120° with all of it.
    let limit = (25.0 + 95.0 * smooth).to_radians();
    let unit = |(x, y): Point| {
        let l = x.hypot(y);
        if l > 1e-12 { Some((x / l, y / l)) } else { None }
    };
    // The direction the curve passes through each point, or none at a corner.
    let tangents: Vec<Option<Point>> = (0..n)
        .map(|i| {
            let (a, p, b) = (at(i + n - 1), at(i), at(i + 1));
            let (u, v) = (unit((p.0 - a.0, p.1 - a.1))?, unit((b.0 - p.0, b.1 - p.1))?);
            let turn = (u.0 * v.0 + u.1 * v.1).clamp(-1.0, 1.0).acos();
            if turn > limit {
                return None;
            }
            let t = unit((b.0 - a.0, b.1 - a.1))?;
            // A curve leaving along the tangent strays from a side at most 4/27 of its length
            // times the sine of the angle between them.
            let strays = |side: Point, len: f64| (t.0 * side.1 - t.1 * side.0).abs() * len * 4.0 / 27.0 > stray;
            if strays(u, geom::dist(a, p)) || strays(v, geom::dist(p, b)) { None } else { Some(t) }
        })
        .collect();
    for i in 0..n {
        let (p, q) = (at(i), at(i + 1));
        let (t0, t1) = (tangents.get(i).copied().flatten(), tangents.get((i + 1) % n).copied().flatten());
        if t0.is_none() && t1.is_none() {
            out.push(El::Line(q));
            continue;
        }
        // Handles a third of the way along, so the curve doesn't overshoot.
        let third = geom::dist(p, q) / 3.0;
        let c0 = t0.map_or((p.0 + (q.0 - p.0) / 3.0, p.1 + (q.1 - p.1) / 3.0), |t| (p.0 + t.0 * third, p.1 + t.1 * third));
        let c1 = t1.map_or((q.0 - (q.0 - p.0) / 3.0, q.1 - (q.1 - p.1) / 3.0), |t| (q.0 - t.0 * third, q.1 - t.1 * third));
        out.push(El::Cubic(c0, c1, q));
    }
    out.push(El::Close);
    out
}

impl Design {
    /// Trace a picture into an outline to cut round it: a shape of its own, exactly over the
    /// picture, grouped with it and just behind it so the picture still shows. Returns the
    /// outline's id, or None when there's nothing to trace.
    pub fn trace_picture(&mut self, id: u64) -> Option<u64> {
        let pic = self.get(id)?.clone();
        let Kind::Image(p) = &pic.kind else { return None };
        let traced = p.traced();
        if traced.d.is_empty() {
            return None;
        }
        let (d, c) = geom::centred(&traced.d);
        let (x, y) = pic.matrix().apply(c);
        let name = format!("{} outline", super::base_name(&pic.name));
        let outline = Shape { name, rotation: pic.rotation, sx: pic.sx, sy: pic.sy, group: pic.group, ..Shape::new(Kind::Path { d }, (x, y)) };
        let new = self.add(outline);
        if let (Some(from), Some(to)) = (self.shapes.iter().position(|s| s.id == new), self.shapes.iter().position(|s| s.id == id)) {
            let s = self.shapes.remove(from);
            self.shapes.insert(to, s);
        }
        if pic.group.is_none() {
            self.group(&[id, new]);
        }
        Some(new)
    }
}

/// A picture as a shape, named after its file.
pub fn shape(p: Picture, name: &str) -> Shape {
    Shape { name: name.to_owned(), ..Shape::new(Kind::Image(p), (0.0, 0.0)) }
}

/// Saving a picture's bytes as base64 text, for serde's `with`.
mod base64_bytes {
    use std::sync::Arc;

    use base64::Engine as _;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(data: &Arc<[u8]>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&base64::engine::general_purpose::STANDARD.encode(data))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<[u8]>, D::Error> {
        let text = String::deserialize(d)?;
        base64::engine::general_purpose::STANDARD.decode(text.as_bytes()).map(Arc::from).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A picture's pixels as a PNG file, with a pHYs chunk when `ppi` is given.
    pub fn png(img: &RgbaImage, ppi: Option<f64>) -> Vec<u8> {
        let mut out = Vec::new();
        img.write_with_encoder(image::codecs::png::PngEncoder::new(&mut out)).unwrap();
        if let Some(ppi) = ppi {
            // After the signature and the 25-byte IHDR chunk.
            let per_metre = (ppi / MM_PER_INCH * 1000.0).round() as u32;
            let mut body = b"pHYs".to_vec();
            body.extend(per_metre.to_be_bytes());
            body.extend(per_metre.to_be_bytes());
            body.push(1);
            let mut chunk = 9u32.to_be_bytes().to_vec();
            chunk.extend(&body);
            chunk.extend(crc32(&body).to_be_bytes());
            out.splice(33..33, chunk);
        }
        out
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut c = !0u32;
        for &b in data {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }

    /// `w` × `h` pixels of `bg`, with `f` choosing the colour of any pixel.
    fn image(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| image::Rgba(f(x, y)))
    }

    const WHITE: [u8; 4] = [255, 255, 255, 255];
    const BLACK: [u8; 4] = [0, 0, 0, 255];
    const RED: [u8; 4] = [220, 30, 30, 255];

    fn near(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    fn area(d: &[El]) -> f64 {
        // Holes run the other way, so they take their area away.
        geom::flatten(d, 0.01).iter().map(|p| p.area2() / 2.0).sum()
    }

    #[test]
    fn rounding_a_corner_between_long_sides_never_bulges_out() {
        // A star drawn on a picture: its inner corners turn by 72°, gently enough for the usual
        // smoothing to round, but rounding them between such long sides would bulge.
        let star: Vec<Point> = (0..10)
            .map(|i| {
                let a = -std::f64::consts::FRAC_PI_2 + f64::from(i) * std::f64::consts::PI / 5.0;
                let r = if i % 2 == 0 { 180.0 } else { 72.0 };
                (200.0 + r * a.cos(), 200.0 + r * a.sin())
            })
            .collect();
        let shape = [Poly::closed(star.clone())];
        let img = image(400, 400, |x, y| if geom::inside(&shape, (f64::from(x) + 0.5, f64::from(y) + 0.5)) { BLACK } else { WHITE });
        let traced = trace(&img, &vec![false; 160_000], &Trace::default(), 400.0, 400.0);
        assert_eq!(traced.outlines, 1);
        // A millimetre a pixel, from the middle: every point within a couple of pixels of the star.
        let at_corner: Vec<Point> = star.iter().map(|&(x, y)| (x - 200.0, y - 200.0)).collect();
        let edges = [Poly::closed(at_corner)];
        for p in geom::flatten(&traced.d, 0.05).iter().flat_map(|p| p.pts.clone()) {
            assert!(geom::distance_to(&edges, p) < 2.0, "{p:?} strays {} from the star", geom::distance_to(&edges, p));
        }
    }

    #[test]
    fn pictures_are_sized_by_their_pixels_per_inch() {
        let img = image(600, 300, |_, _| RED);
        let p = Picture::from_bytes(png(&img, Some(300.0))).unwrap();
        assert_eq!(p.px, [600, 300]);
        assert!(near(p.w, 50.8, 0.01) && near(p.h, 25.4, 0.01), "{p:?}");
        assert!(near(p.ppi(), 300.0, 0.5));
        let plain = Picture::from_bytes(png(&img, None)).unwrap();
        assert!(near(plain.w, 600.0 / DEFAULT_PPI * MM_PER_INCH, 0.01), "150 ppi when the file doesn't say");
        // A JPG's own density.
        let mut jpg = Vec::new();
        let mut enc = jpeg_encoder::Encoder::new(&mut jpg, 90);
        enc.set_density(jpeg_encoder::Density::Inch { x: 200, y: 200 });
        let rgb: Vec<u8> = img.pixels().flat_map(|p| [p.0[0], p.0[1], p.0[2]]).collect();
        enc.encode(&rgb, 600, 300, jpeg_encoder::ColorType::Rgb).unwrap();
        let j = Picture::from_bytes(jpg).unwrap();
        assert!(near(j.w, 76.2, 0.01), "{j:?}");
        // Too big for the material: it shrinks to fit, keeping its shape.
        let mut big = Picture::from_bytes(png(&image(1000, 500, |_, _| RED), Some(30.0))).unwrap();
        big.fit_within(304.8, 304.8);
        assert!(near(big.w, 304.8, 1e-9) && near(big.h, 152.4, 1e-9), "{big:?}");
        assert!(Picture::from_bytes(b"not a picture".to_vec()).is_err());
        assert!(is_picture(Path::new("a/Photo.JPG")) && !is_picture(Path::new("a.svg")));
    }

    #[test]
    fn exif_resolution_is_read_either_way_round() {
        // A little-endian TIFF header, one entry: XResolution = 240/1, stored after it.
        let mut tiff = b"II*\0\x08\0\0\0".to_vec();
        tiff.extend(1u16.to_le_bytes());
        tiff.extend(0x011Au16.to_le_bytes());
        tiff.extend(5u16.to_le_bytes());
        tiff.extend(1u32.to_le_bytes());
        tiff.extend(26u32.to_le_bytes());
        tiff.extend(0u32.to_le_bytes());
        tiff.extend(240u32.to_le_bytes());
        tiff.extend(1u32.to_le_bytes());
        assert_eq!(exif_ppi(&tiff), Some(240.0));
        assert_eq!(exif_ppi(b"XX"), None);
    }

    #[test]
    fn the_background_comes_out_from_the_edges_or_by_colour() {
        // White all round, a red square, and a white window in the square that the edges
        // can't reach. Near-white specks in the background.
        let img = image(40, 40, |x, y| {
            if (15..25).contains(&x) && (15..25).contains(&y) {
                WHITE
            } else if (10..30).contains(&x) && (10..30).contains(&y) {
                RED
            } else if (x + y) % 7 == 0 {
                [246, 248, 244, 255]
            } else {
                WHITE
            }
        });
        let at = |m: &[bool], x: u32, y: u32| m[(y * 40 + x) as usize];
        let edges = removed(&img, &Background { remove: Removal::Edges, ..Background::default() });
        assert!(at(&edges, 0, 0) && at(&edges, 5, 2) && at(&edges, 39, 39), "the background");
        assert!(!at(&edges, 12, 12), "the square stays");
        assert!(!at(&edges, 20, 20), "and the window in it, which the edges don't reach");
        assert_eq!(edges.iter().filter(|r| **r).count(), 1600 - 400, "everything outside the square");
        let strict = removed(&img, &Background { remove: Removal::Edges, tolerance: 0.0, ..Background::default() });
        assert!(!at(&strict, 5, 2), "a speck a little off white stays with no tolerance");
        let white = removed(&img, &Background { remove: Removal::Colour, colour: [255, 255, 255], tolerance: 5.0 });
        assert!(at(&white, 20, 20) && at(&white, 0, 0) && !at(&white, 12, 12), "the colour goes everywhere");
        let kept = removed(&img, &Background::default());
        assert!(kept.iter().all(|r| !r));
        assert_eq!(edge_colour(&img), [255, 255, 255]);
    }

    #[test]
    fn removing_the_background_leaves_the_picture_itself_alone() {
        let img = image(20, 20, |x, y| if (5..15).contains(&x) && (5..15).contains(&y) { BLACK } else { WHITE });
        let mut p = Picture::from_bytes(png(&img, None)).unwrap();
        let before = p.data.clone();
        p.background = Background { remove: Removal::Edges, ..Background::default() };
        let shown = p.shown().unwrap();
        let px = |x: u32, y: u32| shown.copies[0].pixel(x, y).unwrap();
        assert_eq!(px(2, 2).alpha(), 0, "the white round it is taken out");
        assert_eq!(px(10, 10).alpha(), 255);
        assert!(Arc::ptr_eq(&before, &p.data), "the file is kept as it was");
        p.background = Background::default();
        assert_eq!(p.shown().unwrap().copies[0].pixel(2, 2).unwrap().alpha(), 255, "and it comes back");
        assert!(shown.copies.len() == 1, "no smaller copies of a picture already small");
    }

    fn ring(size: u32, r_out: f64, r_in: f64) -> RgbaImage {
        let c = f64::from(size) / 2.0;
        image(size, size, |x, y| {
            let d = (f64::from(x) + 0.5 - c).hypot(f64::from(y) + 0.5 - c);
            if d <= r_out && d >= r_in { BLACK } else { WHITE }
        })
    }

    #[test]
    fn a_ring_traces_as_an_outline_and_a_hole() {
        let img = ring(200, 80.0, 40.0);
        let none = vec![false; 200 * 200];
        // 1 mm a pixel.
        let t = trace(&img, &none, &Trace::default(), 200.0, 200.0);
        assert_eq!((t.outlines, t.holes), (2, 1));
        let polys = geom::flatten(&t.d, 0.01);
        assert_eq!(polys.len(), 2);
        assert!(polys.iter().all(|p| p.closed));
        let expected = std::f64::consts::PI * (80.0f64.powi(2) - 40.0f64.powi(2));
        assert!(near(area(&t.d), expected, expected * 0.02), "{} {expected}", area(&t.d));
        // The outline runs clockwise and the hole the other way, so the hole cuts first and
        // fills as a hole.
        let outer = polys.iter().max_by(|a, b| a.area2().abs().total_cmp(&b.area2().abs())).unwrap();
        assert!(outer.area2() > 0.0);
        let b = geom::Bounds::of_polys(&polys).unwrap();
        assert!(near(b.w(), 160.0, 2.0) && near(b.center().0, 0.0, 1.0) && near(b.center().1, 0.0, 1.0), "{b:?}");
        // The outer edge only.
        let outer_only = trace(&img, &none, &Trace { outer: true, ..Trace::default() }, 200.0, 200.0);
        assert_eq!((outer_only.outlines, outer_only.holes), (1, 0));
        let disc = std::f64::consts::PI * 80.0f64.powi(2);
        assert!(near(area(&outer_only.d), disc, disc * 0.02));
        // With no smoothing it's all straight lines; with some, curves.
        let sharp = trace(&img, &none, &Trace { smoothing: 0.0, ..Trace::default() }, 200.0, 200.0);
        assert!(sharp.d.iter().all(|e| !matches!(e, El::Cubic(..))));
        assert!(t.d.iter().any(|e| matches!(e, El::Cubic(..))));
    }

    #[test]
    fn tracing_counts_pieces_and_leaves_out_specks() {
        // Two squares, a dot of one pixel, and a red square.
        let img = image(100, 100, |x, y| {
            if (10..30).contains(&x) && (10..30).contains(&y) || (50..90).contains(&x) && (10..40).contains(&y) || (x, y) == (5, 80) {
                BLACK
            } else if (40..60).contains(&x) && (60..80).contains(&y) {
                RED
            } else {
                WHITE
            }
        });
        let none = vec![false; 100 * 100];
        // Darker than 20%: the black squares. Their outlines are 0.3 of a pixel in from their
        // edges, where the lightness crosses 20% between a black pixel's middle and a white one's.
        let dark = trace(&img, &none, &Trace { threshold: 20.0, smoothing: 0.0, ..Trace::default() }, 100.0, 100.0);
        assert_eq!(dark.outlines, 2, "the dot is a speck");
        let expected = 19.4 * 19.4 + 39.4 * 29.4;
        assert!(near(area(&dark.d), expected, 0.5), "{} {expected}", area(&dark.d));
        // Squares keep their corners, whatever the smoothing.
        let smooth = trace(&img, &none, &Trace { threshold: 20.0, smoothing: 60.0, ..Trace::default() }, 100.0, 100.0);
        assert!(near(area(&smooth.d), expected, 1.0), "{}", area(&smooth.d));
        let corner = (10.3 - 50.0, 10.3 - 50.0);
        let pts: Vec<Point> = geom::flatten(&smooth.d, 0.01).into_iter().flat_map(|p| p.pts).collect();
        assert!(pts.iter().any(|&p| geom::dist(p, corner) < 0.6), "the top-left corner is still there");
        // Lighter: the red square too.
        let more = trace(&img, &none, &Trace { threshold: 60.0, ..Trace::default() }, 100.0, 100.0);
        assert_eq!(more.outlines, 3);
        // By colour: only the red.
        let red = trace(&img, &none, &Trace { by: TraceBy::Colour, colour: [220, 30, 30], tolerance: 10.0, ..Trace::default() }, 100.0, 100.0);
        assert_eq!(red.outlines, 1);
        let b = geom::Bounds::of_polys(&geom::flatten(&red.d, 0.01)).unwrap();
        assert!(near(b.center().0, 0.0, 0.5) && near(b.center().1, 20.0, 0.5) && near(b.w(), 20.0, 1.0), "{b:?}");
        // Nothing dark enough: nothing at all.
        assert_eq!(trace(&img, &none, &Trace { threshold: 0.0, ..Trace::default() }, 100.0, 100.0), Traced::default());
    }

    #[test]
    fn the_shape_left_once_the_background_is_out_traces() {
        let img = ring(100, 40.0, 0.0);
        let mut p = Picture::from_bytes(png(&img, Some(MM_PER_INCH))).unwrap();
        p.background = Background { remove: Removal::Edges, ..Background::default() };
        p.trace = Trace { by: TraceBy::Shape, ..Trace::default() };
        let t = p.traced();
        assert_eq!(t.outlines, 1);
        let disc = std::f64::consts::PI * 40.0f64.powi(2);
        assert!(near(area(&t.d), disc, disc * 0.03), "{}", area(&t.d));
        // Keeping the background, the shape is the whole picture.
        p.background = Background::default();
        let whole = p.traced();
        assert!(near(area(&whole.d), 10000.0, 0.5), "{} {whole:?}", area(&whole.d));
    }

    #[test]
    fn a_traced_outline_sits_over_its_picture_behind_it_and_grouped() {
        let mut d = Design::default();
        let img = image(300, 200, |x, y| if (50..250).contains(&x) && (50..150).contains(&y) { BLACK } else { WHITE });
        let pic = d.add(shape(Picture::from_bytes(png(&img, Some(MM_PER_INCH * 10.0))).unwrap(), "Photo"));
        {
            let s = d.get_mut(pic).unwrap();
            (s.x, s.y, s.rotation) = (100.0, 80.0, 90.0);
        }
        let outline = d.trace_picture(pic).unwrap();
        assert_eq!(d.shapes.iter().map(|s| s.id).collect::<Vec<_>>(), vec![outline, pic], "behind the picture");
        assert_eq!(d.units(&[pic]).len(), 1);
        assert!(d.get(pic).unwrap().group.is_some() && d.get(pic).unwrap().group == d.get(outline).unwrap().group);
        let s = d.get(outline).unwrap();
        assert_eq!(s.name, "Photo outline");
        assert!(matches!(s.kind, Kind::Path { .. }) && s.is_closed());
        // 200 × 100 pixels at 10 a millimetre, turned a quarter: 10 across and 20 down, in the
        // middle of the picture.
        let b = s.bounds().unwrap();
        assert!(near(b.w(), 10.0, 0.1) && near(b.h(), 20.0, 0.1), "{b:?}");
        assert!(near(b.center().0, 100.0, 0.1) && near(b.center().1, 80.0, 0.1), "{b:?}");
        // A picture with nothing to trace makes nothing.
        let blank = d.add(shape(Picture::from_bytes(png(&image(10, 10, |_, _| WHITE), None)).unwrap(), "Blank"));
        assert!(d.trace_picture(blank).is_none());
    }

    #[test]
    fn a_design_keeps_its_pictures_inside_it() {
        let mut d = Design::default();
        let img = image(30, 20, |x, _| if x < 15 { RED } else { WHITE });
        let file = png(&img, Some(300.0));
        let mut p = Picture::from_bytes(file.clone()).unwrap();
        p.background = Background { remove: Removal::Colour, colour: [255, 255, 255], tolerance: 3.0 };
        let id = d.add(shape(p, "Flag"));
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains(r#""type":"image","data":"iVBORw0KGgo"#), "{json}");
        assert!(json.contains(r#""remove":"colour""#) && !json.contains(r#""trace""#), "{json}");
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back, d);
        let Kind::Image(p) = &back.get(id).unwrap().kind else { panic!("not a picture") };
        assert_eq!(&*p.data, file.as_slice());
        assert_eq!(p.image().unwrap().dimensions(), (30, 20));
        assert_eq!(p.shown().unwrap().copies[0].pixel(20, 5).unwrap().alpha(), 0, "its background is still out");
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
        assert_eq!(back.get(id).unwrap().kind.name(), "Picture");
    }

    #[test]
    fn the_main_colours_come_commonest_first() {
        let img = image(10, 10, |x, _| if x < 7 { WHITE } else { RED });
        let p = Picture::from_bytes(png(&img, None)).unwrap();
        assert_eq!(p.colours(), vec![[255, 255, 255], [220, 30, 30]]);
        assert_eq!(p.edge_colour(), Some([255, 255, 255]));
    }
}
