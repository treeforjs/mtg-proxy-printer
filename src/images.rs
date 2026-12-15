//! Card image preparation: fill transparent rounded corners, add bleed, encode for the PDF.
//!
//! Scryfall's PNG scans have transparent rounded corners. The blade follows the card's own
//! rounded corner, so the transparent pixels just outside it must be filled with border colour,
//! and the image must extend past the cut line (bleed) so a small misalignment doesn't leave
//! a white edge. Images that already carry 1/8 in bleed (MPC-style) are cropped instead.

use std::path::{Path, PathBuf};

use image::{RgbImage, RgbaImage, imageops};
use serde::{Deserialize, Serialize};

use crate::paths;

/// How many points of a measured tone curve are kept: inputs 0, 16, 32 … 240 and 255.
pub const CURVE_POINTS: usize = 17;

/// What a scan of the colour chart showed this printer and paper need: tone curves for red,
/// green and blue, which turn the colours wanted into what to send the printer to get them,
/// and how much more (or less) vivid to make colours first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Measured {
    /// For each channel, the output at each point, in 1/256ths of a level.
    pub points: [[u16; CURVE_POINTS]; 3],
    /// Like the saturation slider, -50 to +50.
    pub saturation: i32,
}

impl Measured {
    /// The input level of point `i`.
    pub fn input(i: usize) -> f64 {
        (i * 16).min(255) as f64
    }

    /// Keep the points of three full lookup tables (outputs 0 to 255 for inputs 0 to 255).
    pub fn from_tables(tables: &[[f64; 256]; 3], saturation: i32) -> Self {
        let mut points = [[0u16; CURVE_POINTS]; 3];
        for (out, table) in points.iter_mut().zip(tables) {
            for (i, p) in out.iter_mut().enumerate() {
                let v = table.get(Self::input(i) as usize).copied().unwrap_or(0.0);
                *p = (v.clamp(0.0, 255.0) * 256.0).round() as u16;
            }
        }
        Self { points, saturation: saturation.clamp(-ColorAdjust::LIMIT, ColorAdjust::LIMIT) }
    }

    /// Lookup tables for the three channels, smooth between the points and never turning back.
    pub fn tables(&self) -> [[u8; 256]; 3] {
        let mut out = [[0u8; 256]; 3];
        for (lut, pts) in out.iter_mut().zip(&self.points) {
            let xs: Vec<f64> = (0..CURVE_POINTS).map(Self::input).collect();
            let ys: Vec<f64> = pts.iter().map(|p| f64::from(*p) / 256.0).collect();
            for (i, o) in lut.iter_mut().enumerate() {
                *o = monotone_cubic(&xs, &ys, i as f64).round().clamp(0.0, 255.0) as u8;
            }
        }
        out
    }
}

/// Monotone cubic interpolation through (xs, ys), xs increasing: smooth, and never
/// overshooting, so a curve that only rises keeps rising.
pub fn monotone_cubic(xs: &[f64], ys: &[f64], x: f64) -> f64 {
    let n = xs.len().min(ys.len());
    if n == 0 {
        return x;
    }
    let at = |v: &[f64], i: usize| v.get(i).copied().unwrap_or(0.0);
    if n == 1 || x <= at(xs, 0) {
        return at(ys, 0);
    }
    if x >= at(xs, n - 1) {
        return at(ys, n - 1);
    }
    let k = (1..n).find(|&i| x <= at(xs, i)).unwrap_or(n - 1) - 1;
    let secant = |i: usize| (at(ys, i + 1) - at(ys, i)) / (at(xs, i + 1) - at(xs, i)).max(1e-9);
    let tangent = |i: usize| {
        if i == 0 {
            return secant(0);
        }
        if i >= n - 1 {
            return secant(n - 2);
        }
        // The harmonic mean of the neighbouring slopes (Fritsch–Butland): flat where the
        // data turns, and never steep enough to overshoot.
        let (a, b) = (secant(i - 1), secant(i));
        if a * b <= 0.0 { 0.0 } else { 2.0 * a * b / (a + b) }
    };
    let (x0, x1) = (at(xs, k), at(xs, k + 1));
    let h = x1 - x0;
    let t = (x - x0) / h;
    let (y0, y1) = (at(ys, k), at(ys, k + 1));
    let (m0, m1) = (tangent(k), tangent(k + 1));
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * y0 + (t3 - 2.0 * t2 + t) * h * m0 + (-2.0 * t3 + 3.0 * t2) * y1 + (t3 - t2) * h * m1
}

/// Colour changes made to card images before they're printed, for printers and papers that
/// come out too dark or too dull. Each slider runs from -50 to +50; 0 leaves the image alone.
/// A measurement, when there is one, comes after the sliders: they're changes to taste on top
/// of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorAdjust {
    /// Lightens or darkens the midtones, leaving black and white where they are.
    pub brightness: i32,
    pub contrast: i32,
    pub saturation: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measured: Option<Measured>,
}

impl ColorAdjust {
    pub const LIMIT: i32 = 50;

    pub fn is_identity(&self) -> bool {
        *self == Self::default()
    }

    /// Whether the sliders are all at 0 (a measurement aside).
    pub fn sliders_at_zero(&self) -> bool {
        self.brightness == 0 && self.contrast == 0 && self.saturation == 0
    }

    /// Every value kept within ±[`Self::LIMIT`].
    pub fn clamped(self) -> Self {
        let c = |v: i32| v.clamp(-Self::LIMIT, Self::LIMIT);
        Self { brightness: c(self.brightness), contrast: c(self.contrast), saturation: c(self.saturation), measured: self.measured }
    }

    /// "brightness +10, saturation -5", or "no change".
    pub fn describe(&self) -> String {
        let parts: Vec<String> = [("brightness", self.brightness), ("contrast", self.contrast), ("saturation", self.saturation)]
            .iter()
            .filter(|(_, v)| *v != 0)
            .map(|(n, v)| format!("{n} {v:+}"))
            .chain(self.measured.map(|_| "measured".to_owned()))
            .collect();
        if parts.is_empty() { "no change".into() } else { parts.join(", ") }
    }

    /// Brightness as a gamma curve, then contrast about the middle grey, as a lookup table.
    fn tone_curve(&self) -> [u8; 256] {
        let c = self.clamped();
        let gamma = 2f64.powf(f64::from(c.brightness) / f64::from(Self::LIMIT));
        let contrast = 1.0 + f64::from(c.contrast) / 100.0;
        let mut lut = [0u8; 256];
        for (i, out) in lut.iter_mut().enumerate() {
            let v = (i as f64 / 255.0).powf(1.0 / gamma);
            let v = (v - 0.5) * contrast + 0.5;
            *out = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        lut
    }

    pub fn apply(&self, img: &mut RgbImage) {
        if self.is_identity() {
            return;
        }
        let lut = self.tone_curve();
        let measured_sat = self.measured.map_or(0, |m| m.saturation.clamp(-Self::LIMIT, Self::LIMIT));
        let sat = (1.0 + f64::from(self.clamped().saturation) / 100.0) * (1.0 + f64::from(measured_sat) / 100.0);
        let curves = self.measured.map(|c| c.tables());
        for p in img.pixels_mut() {
            let [r, g, b] = p.0.map(|v| f64::from(lut.get(usize::from(v)).copied().unwrap_or(v)));
            let grey = 0.299 * r + 0.587 * g + 0.114 * b;
            let mut out = [r, g, b].map(|v| (grey + (v - grey) * sat).round().clamp(0.0, 255.0) as u8);
            if let Some(tables) = &curves {
                for (v, t) in out.iter_mut().zip(tables) {
                    *v = t.get(usize::from(*v)).copied().unwrap_or(*v);
                }
            }
            p.0 = out;
        }
    }
}

/// MPC-style images carry 1/8 in of bleed on every side.
pub const SOURCE_BLEED_MM: f64 = 3.175;
const ASPECT_TOLERANCE: f64 = 0.006;
/// Images sharper than this are scaled down: more doesn't print better and swells the PDF.
pub const MAX_DPI: f64 = 600.0;
const JPEG_QUALITY: u8 = 95;
/// Bump when the preparation changes, so cached results are rebuilt.
const PREP_VERSION: u32 = 1;

#[derive(Debug)]
pub struct ImageError(pub String);

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ImageError {}

/// A card image ready to place: JPEG covering the card plus `bleed` on each side.
#[derive(Clone, Debug)]
pub struct PreparedImage {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// True if the image's proportions match the card plus 1/8 in bleed rather than the bare card.
pub fn has_source_bleed(w: u32, h: u32, card_w: f64, card_h: f64) -> bool {
    if w == 0 || h == 0 {
        return false;
    }
    let aspect = f64::from(w) / f64::from(h);
    let bare = card_w / card_h;
    let bled = (card_w + 2.0 * SOURCE_BLEED_MM) / (card_h + 2.0 * SOURCE_BLEED_MM);
    (aspect - bled).abs() < ASPECT_TOLERANCE && (aspect - bled).abs() < (aspect - bare).abs()
}

/// Fill pixels that aren't fully opaque with the average of their opaque neighbours, growing
/// inwards from the edge of the artwork, then put the original back on top using its alpha.
/// Only the four corner regions are touched, which is where scans are transparent.
pub fn fill_transparent_corners(img: &RgbaImage) -> RgbImage {
    let (w, h) = img.dimensions();
    let mut out = RgbImage::new(w, h);
    for (x, y, p) in img.enumerate_pixels() {
        out.put_pixel(x, y, image::Rgb([p[0], p[1], p[2]]));
    }
    if w < 4 || h < 4 {
        return out;
    }
    let (hw, hh) = (w / 2, h / 2);
    let quadrants = [(0, 0, hw, hh), (hw, 0, w, hh), (0, hh, hw, h), (hw, hh, w, h)];
    for (qx0, qy0, qx1, qy1) in quadrants {
        // Bounding box of the non-opaque pixels in this quadrant.
        let (mut bx0, mut by0, mut bx1, mut by1) = (u32::MAX, u32::MAX, 0, 0);
        for y in qy0..qy1 {
            for x in qx0..qx1 {
                if img.get_pixel(x, y)[3] < 255 {
                    (bx0, by0, bx1, by1) = (bx0.min(x), by0.min(y), bx1.max(x), by1.max(y));
                }
            }
        }
        if bx0 == u32::MAX {
            continue;
        }
        fill_region(img, &mut out, (bx0.saturating_sub(1), by0.saturating_sub(1), (bx1 + 2).min(w), (by1 + 2).min(h)));
    }
    out
}

fn fill_region(img: &RgbaImage, out: &mut RgbImage, (x0, y0, x1, y1): (u32, u32, u32, u32)) {
    let (rw, rh) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let idx = |x: usize, y: usize| y * rw + x;
    let mut known: Vec<bool> = Vec::with_capacity(rw * rh);
    let mut colour: Vec<[f32; 3]> = Vec::with_capacity(rw * rh);
    for y in y0..y1 {
        for x in x0..x1 {
            let p = img.get_pixel(x, y);
            known.push(p[3] == 255);
            colour.push([f32::from(p[0]), f32::from(p[1]), f32::from(p[2])]);
        }
    }
    let mut unknown: Vec<(usize, usize)> =
        (0..rh).flat_map(|y| (0..rw).map(move |x| (x, y))).filter(|&(x, y)| !known.get(idx(x, y)).copied().unwrap_or(true)).collect();
    if unknown.len() == rw * rh {
        return; // nothing opaque to grow from
    }
    while !unknown.is_empty() {
        let mut filled = Vec::new();
        let mut rest = Vec::new();
        for &(x, y) in &unknown {
            let mut sum = [0.0f32; 3];
            let mut n = 0.0f32;
            for (dx, dy) in [(-1i64, -1i64), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                if nx < 0 || ny < 0 || nx >= rw as i64 || ny >= rh as i64 {
                    continue;
                }
                let j = idx(nx as usize, ny as usize);
                if known.get(j).copied().unwrap_or(false)
                    && let Some(c) = colour.get(j)
                {
                    for (s, v) in sum.iter_mut().zip(c) {
                        *s += v;
                    }
                    n += 1.0;
                }
            }
            if n > 0.0 {
                filled.push((x, y, sum.map(|s| s / n)));
            } else {
                rest.push((x, y));
            }
        }
        if filled.is_empty() {
            break;
        }
        for (x, y, c) in filled {
            let j = idx(x, y);
            if let (Some(k), Some(slot)) = (known.get_mut(j), colour.get_mut(j)) {
                *k = true;
                *slot = c;
            }
        }
        unknown = rest;
    }
    for y in 0..rh {
        for x in 0..rw {
            let (px, py) = (x0 + x as u32, y0 + y as u32);
            let orig = img.get_pixel(px, py);
            if orig[3] == 255 {
                continue;
            }
            let Some(fill) = colour.get(idx(x, y)) else { continue };
            let a = f32::from(orig[3]) / 255.0;
            let mix = |o: u8, f: f32| (f32::from(o) * a + f * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            out.put_pixel(px, py, image::Rgb([mix(orig[0], fill[0]), mix(orig[1], fill[1]), mix(orig[2], fill[2])]));
        }
    }
}

/// Mirror the image outwards by `px` horizontally and `py` vertically.
pub fn mirror_pad(img: &RgbImage, px: u32, py: u32) -> RgbImage {
    let (w, h) = img.dimensions();
    let reflect = |i: i64, n: u32| -> u32 {
        let n = i64::from(n);
        let mut i = i;
        // Symmetric reflection, repeated if the pad is wider than the image.
        for _ in 0..8 {
            if i < 0 {
                i = -i - 1;
            } else if i >= n {
                i = 2 * n - 1 - i;
            } else {
                break;
            }
        }
        i.clamp(0, n - 1) as u32
    };
    RgbImage::from_fn(w + 2 * px, h + 2 * py, |x, y| {
        *img.get_pixel(reflect(i64::from(x) - i64::from(px), w), reflect(i64::from(y) - i64::from(py), h))
    })
}

/// Make the printable image: the card plus `bleed_mm` on every side.
pub fn prepare(src: &RgbaImage, card_w: f64, card_h: f64, bleed_mm: f64) -> RgbImage {
    let (w, h) = src.dimensions();
    let mut img = if has_source_bleed(w, h, card_w, card_h) {
        let rgb = fill_transparent_corners(src);
        let (sx, sy) = (f64::from(w) / (card_w + 2.0 * SOURCE_BLEED_MM), f64::from(h) / (card_h + 2.0 * SOURCE_BLEED_MM));
        if bleed_mm <= SOURCE_BLEED_MM {
            let (cx, cy) = (((SOURCE_BLEED_MM - bleed_mm) * sx).round() as u32, ((SOURCE_BLEED_MM - bleed_mm) * sy).round() as u32);
            imageops::crop_imm(&rgb, cx, cy, w.saturating_sub(2 * cx).max(1), h.saturating_sub(2 * cy).max(1)).to_image()
        } else {
            let extra = bleed_mm - SOURCE_BLEED_MM;
            mirror_pad(&rgb, (extra * sx).round() as u32, (extra * sy).round() as u32)
        }
    } else {
        let rgb = fill_transparent_corners(src);
        let (sx, sy) = (f64::from(w) / card_w, f64::from(h) / card_h);
        mirror_pad(&rgb, (bleed_mm * sx).round() as u32, (bleed_mm * sy).round() as u32)
    };
    let max_w = ((card_w + 2.0 * bleed_mm) / 25.4 * MAX_DPI).round() as u32;
    if img.width() > max_w && max_w > 0 {
        let new_h = (f64::from(img.height()) * f64::from(max_w) / f64::from(img.width())).round() as u32;
        img = imageops::resize(&img, max_w, new_h.max(1), imageops::FilterType::Lanczos3);
    }
    img
}

pub fn encode_jpeg(img: &RgbImage) -> Result<Vec<u8>, ImageError> {
    let (w, h) = (u16::try_from(img.width()), u16::try_from(img.height()));
    let (Ok(w), Ok(h)) = (w, h) else { return Err(ImageError("Image too large to encode".into())) };
    let mut out = Vec::new();
    let mut enc = jpeg_encoder::Encoder::new(&mut out, JPEG_QUALITY);
    enc.set_sampling_factor(jpeg_encoder::SamplingFactor::R_4_4_4);
    enc.encode(img.as_raw(), w, h, jpeg_encoder::ColorType::Rgb).map_err(|e| ImageError(format!("Couldn't encode the image: {e}")))?;
    Ok(out)
}

pub fn load(path: &Path) -> Result<RgbaImage, ImageError> {
    let reader = image::ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| ImageError(format!("Couldn't open {}: {e}", path.display())))?;
    let img = reader.decode().map_err(|e| ImageError(format!("Couldn't read {}: {e}", path.display())))?;
    Ok(img.to_rgba8())
}

/// Below this many dots per inch at card size an image prints soft: fine lines and small text
/// blur. Scryfall's large and PNG images have 270 to 300.
pub const LOW_DPI: f64 = 200.0;

/// An image's dots per inch printed at `card` (width, height in mm): the lesser of across
/// and down. An image with bleed of its own spreads over the bleed too.
pub fn print_dpi((w, h): (u32, u32), card: (f64, f64)) -> f64 {
    let extra = if has_source_bleed(w, h, card.0, card.1) { 2.0 * SOURCE_BLEED_MM } else { 0.0 };
    let per_inch = |px: u32, mm: f64| f64::from(px) / ((mm + extra) / 25.4);
    per_inch(w, card.0).min(per_inch(h, card.1))
}

/// An image file's size in pixels, read from its header without decoding it.
pub fn pixel_size(path: &Path) -> Option<(u32, u32)> {
    image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_dimensions().ok()
}

/// How much ink a colour takes: its cyan, magenta and yellow once black stands in for what
/// they have in common, plus that black. 0 for white, 1 for black or a mid grey's worth of
/// each, up to 2 for a pure red, green or blue.
pub fn pixel_ink(r: u8, g: u8, b: u8) -> f64 {
    let (r, g, b) = (f64::from(r) / 255.0, f64::from(g) / 255.0, f64::from(b) / 255.0);
    let k = 1.0 - r.max(g).max(b);
    (3.0 - r - g - b) - 2.0 * k
}

/// The ink an image takes, averaged over it (see [`pixel_ink`]); clear parts take none.
pub fn ink_coverage(path: &Path) -> Result<f64, ImageError> {
    let img = thumbnail(path, 96)?;
    let n = img.pixels().len().max(1) as f64;
    Ok(img.pixels().map(|p| pixel_ink(p[0], p[1], p[2]) * f64::from(p[3]) / 255.0).sum::<f64>() / n)
}

/// FNV-1a, for cache keys.
pub fn fnv1a(data: &[u8], seed: u64) -> u64 {
    let mut h = seed ^ 0xcbf2_9ce4_8422_2325;
    for &b in data {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn cache_key(source: &[u8], card_w: f64, card_h: f64, bleed: f64, color: ColorAdjust) -> String {
    let mut params = format!("{PREP_VERSION}:{card_w:.3}:{card_h:.3}:{bleed:.3}");
    if !color.is_identity() {
        params.push_str(&format!(":{}:{}:{}", color.brightness, color.contrast, color.saturation));
    }
    if let Some(c) = color.measured {
        params.push_str(&format!(":{:?}:{}", c.points, c.saturation));
    }
    format!("{:016x}", fnv1a(source, fnv1a(params.as_bytes(), 0)))
}

fn cache_path(key: &str) -> Option<PathBuf> {
    prepared_dir().map(|d| d.join(format!("{key}.jpg")))
}

/// Where prepared images are kept.
#[cfg(not(test))]
pub fn prepared_dir() -> Option<PathBuf> {
    paths::cache_dir().map(|d| d.join("prepared"))
}

/// In tests, a folder of each test's own, so they leave the real cache alone, and each other.
#[cfg(test)]
pub fn prepared_dir() -> Option<PathBuf> {
    Some(test_cache::dir())
}

#[cfg(test)]
mod test_cache {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// A test's folder, deleted when the test's thread ends; `false` for threads working for it.
    struct Folder(PathBuf, bool);

    impl Drop for Folder {
        fn drop(&mut self) {
            if self.1 {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    thread_local! {
        static FOLDER: RefCell<Option<Folder>> = const { RefCell::new(None) };
    }

    /// This thread's folder, made up the first time.
    pub fn dir() -> PathBuf {
        static N: AtomicU64 = AtomicU64::new(0);
        FOLDER.with_borrow_mut(|f| {
            let f = f.get_or_insert_with(|| {
                let n = N.fetch_add(1, Ordering::Relaxed);
                Folder(std::env::temp_dir().join(format!("mtgpp-prepared-{}-{n}", std::process::id())), true)
            });
            f.0.clone()
        })
    }

    /// This thread works for the test with `dir`, and shares its folder.
    pub fn share(dir: &std::path::Path) {
        FOLDER.with_borrow_mut(|f| {
            if f.as_ref().is_none_or(|kept| kept.0 != dir) {
                *f = Some(Folder(dir.to_path_buf(), false));
            }
        });
    }
}

/// Prepare an image file for printing, using the cache when the same file was prepared before.
pub fn prepare_file(path: &Path, card_w: f64, card_h: f64, bleed_mm: f64, color: ColorAdjust) -> Result<PreparedImage, ImageError> {
    let bytes = std::fs::read(path).map_err(|e| ImageError(format!("Couldn't open {}: {e}", path.display())))?;
    let cached = cache_path(&cache_key(&bytes, card_w, card_h, bleed_mm, color));
    if let Some(c) = &cached
        && let Ok(jpeg) = std::fs::read(c)
        && let Ok((w, h)) = image::ImageReader::new(std::io::Cursor::new(&jpeg))
            .with_guessed_format()
            .map_err(|_| ())
            .and_then(|r| r.into_dimensions().map_err(|_| ()))
    {
        return Ok(PreparedImage { jpeg, width: w, height: h });
    }
    let src = image::load_from_memory(&bytes).map_err(|e| ImageError(format!("Couldn't read {}: {e}", path.display())))?.to_rgba8();
    let mut img = prepare(&src, card_w, card_h, bleed_mm);
    color.apply(&mut img);
    let jpeg = encode_jpeg(&img)?;
    if let Some(c) = cached {
        if let Some(dir) = c.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Written whole under a name of its own, then renamed: the same image may be read from
        // the cache meanwhile, by another export or another thread of this one.
        static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let part = c.with_extension(format!("{}-{n}.part", std::process::id()));
        if std::fs::write(&part, &jpeg).is_err() || std::fs::rename(&part, &c).is_err() {
            let _ = std::fs::remove_file(&part);
        }
    }
    Ok(PreparedImage { jpeg, width: img.width(), height: img.height() })
}

/// At most this many images are prepared at once: each holds a decoded image or two.
const PREPARE_THREADS: usize = 8;

/// `work(i)` for each `i` below `n`, several at once, the results in order. `ready(k)` is
/// called on this thread once the first `k` are done, for each `k` from 0 to `n - 1` in turn,
/// as a loop doing one at a time would before starting each.
pub fn in_parallel<T: Send>(n: usize, work: impl Fn(usize) -> T + Sync, mut ready: impl FnMut(usize)) -> Vec<T> {
    // In tests, the threads prepare images into the folder of the test that started them.
    #[cfg(test)]
    let work = {
        let dir = test_cache::dir();
        move |i| {
            test_cache::share(&dir);
            work(i)
        }
    };
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get).clamp(1, PREPARE_THREADS).min(n.max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut done: Vec<Option<T>> = std::iter::repeat_with(|| None).take(n).collect();
    std::thread::scope(|s| {
        let (tx, rx) = std::sync::mpsc::channel();
        for _ in 0..threads {
            let (tx, next, work) = (tx.clone(), &next, &work);
            s.spawn(move || {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= n || tx.send((i, work(i))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        let mut k = 0;
        if n > 0 {
            ready(0);
        }
        for (i, t) in rx {
            if let Some(slot) = done.get_mut(i) {
                *slot = Some(t);
            }
            while done.get(k).is_some_and(Option::is_some) {
                k += 1;
                if k < n {
                    ready(k);
                }
            }
        }
    });
    done.into_iter().flatten().collect()
}

/// A small RGBA copy for on-screen previews.
pub fn thumbnail(path: &Path, max_height: u32) -> Result<RgbaImage, ImageError> {
    let img = load(path)?;
    if img.height() <= max_height {
        return Ok(img);
    }
    let w = (f64::from(img.width()) * f64::from(max_height) / f64::from(img.height())).round() as u32;
    Ok(imageops::resize(&img, w.max(1), max_height, imageops::FilterType::Triangle))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    /// A 63 × 88 "card" at 4 px/mm: red border, blue middle, transparent rounded corners.
    fn card() -> RgbaImage {
        let (w, h) = (252u32, 352u32);
        RgbaImage::from_fn(w, h, |x, y| {
            let r = 12.0f64;
            let (fx, fy) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            let cx = fx.clamp(r, f64::from(w) - r);
            let cy = fy.clamp(r, f64::from(h) - r);
            if (fx - cx).hypot(fy - cy) > r {
                Rgba([0, 0, 0, 0])
            } else if x < 16 || y < 16 || x >= w - 16 || y >= h - 16 {
                Rgba([200, 20, 20, 255])
            } else {
                Rgba([20, 20, 200, 255])
            }
        })
    }

    #[test]
    fn tests_prepare_images_in_a_folder_of_their_own() {
        let mine = prepared_dir().unwrap();
        assert!(mine.starts_with(std::env::temp_dir()), "{}", mine.display());
        assert_ne!(Some(&mine), paths::cache_dir().map(|d| d.join("prepared")).as_ref());
        // The threads preparing images for this test share its folder.
        assert!(in_parallel(4, |_| prepared_dir(), |_| {}).iter().all(|d| d.as_ref() == Some(&mine)));
        // Another test's is its own, and goes when that test ends.
        let src = std::env::temp_dir().join(format!("mtgpp-own-folder-{}.png", std::process::id()));
        card().save(&src).unwrap();
        let from = src.clone();
        let (theirs, kept) = std::thread::spawn(move || {
            prepare_file(&from, 63.0, 88.0, 2.0, ColorAdjust::default()).unwrap();
            let theirs = prepared_dir().unwrap();
            let kept = std::fs::read_dir(&theirs).map_or(0, Iterator::count);
            (theirs, kept)
        })
        .join()
        .unwrap();
        assert_ne!(theirs, mine);
        assert_eq!(kept, 1, "the prepared image is kept there");
        assert!(!theirs.exists());
        let _ = std::fs::remove_file(src);
    }

    #[test]
    fn corners_are_filled_with_the_border_colour() {
        let out = fill_transparent_corners(&card());
        for (x, y) in [(0, 0), (251, 0), (0, 351), (251, 351)] {
            let p = out.get_pixel(x, y);
            assert!(p[0] > 150 && p[2] < 60, "corner ({x},{y}) is {p:?}");
        }
    }

    #[test]
    fn bleed_is_added_by_mirroring() {
        let out = prepare(&card(), 63.0, 88.0, 1.0);
        assert_eq!(out.dimensions(), (252 + 8, 352 + 8));
        let p = out.get_pixel(0, 180);
        assert!(p[0] > 150, "bleed should continue the red border: {p:?}");
    }

    #[test]
    fn source_bleed_is_detected_and_cropped() {
        assert!(has_source_bleed(822, 1122, 63.0, 88.0));
        assert!(!has_source_bleed(745, 1040, 63.0, 88.0));
        let src = RgbaImage::from_pixel(822, 1122, Rgba([1, 2, 3, 255]));
        let out = prepare(&src, 63.0, 88.0, 1.0);
        let px_per_mm = 822.0 / (63.0 + 2.0 * SOURCE_BLEED_MM);
        assert!((f64::from(out.width()) - (65.0 * px_per_mm)).abs() < 2.0);
    }

    #[test]
    fn huge_images_are_scaled_to_the_print_resolution() {
        let src = RgbaImage::from_pixel(2520, 3520, Rgba([9, 9, 9, 255]));
        let out = prepare(&src, 63.0, 88.0, 1.0);
        assert_eq!(out.width(), (65.0 / 25.4 * MAX_DPI).round() as u32);
    }

    #[test]
    fn jpeg_round_trips() {
        let img = prepare(&card(), 63.0, 88.0, 1.0);
        let jpeg = encode_jpeg(&img).unwrap();
        let back = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((back.width(), back.height()), img.dimensions());
    }

    #[test]
    fn mirror_handles_pads_wider_than_the_image() {
        let img = RgbImage::from_fn(3, 1, |x, _| image::Rgb([x as u8, 0, 0]));
        let out = mirror_pad(&img, 4, 0);
        let row: Vec<u8> = (0..out.width()).map(|x| out.get_pixel(x, 0)[0]).collect();
        assert_eq!(row, [2, 2, 1, 0, 0, 1, 2, 2, 1, 0, 0]);
    }

    #[test]
    fn colour_changes_lighten_and_mute_as_asked() {
        let mut img = RgbImage::from_pixel(2, 1, image::Rgb([100, 100, 100]));
        img.put_pixel(1, 0, image::Rgb([200, 40, 40]));
        let before = img.clone();
        ColorAdjust::default().apply(&mut img);
        assert_eq!(img, before, "no change leaves pixels alone");

        let mut light = before.clone();
        ColorAdjust { brightness: 25, ..Default::default() }.apply(&mut light);
        assert!(light.get_pixel(0, 0)[0] > 100, "brighter");
        let mut grey = before.clone();
        ColorAdjust { saturation: -50, ..Default::default() }.apply(&mut grey);
        let p = grey.get_pixel(1, 0);
        assert!(p[0] < 200 && p[1] > 40, "half as colourful: {p:?}");
        assert_eq!(grey.get_pixel(0, 0), before.get_pixel(0, 0), "greys stay grey");

        let lut = ColorAdjust { contrast: 30, ..Default::default() }.tone_curve();
        assert!(lut[64] < 64 && lut[192] > 192 && lut[0] == 0 && lut[255] == 255);
        assert_eq!(
            ColorAdjust { brightness: 90, contrast: -80, saturation: 3, ..Default::default() }.clamped(),
            ColorAdjust { brightness: 50, contrast: -50, saturation: 3, ..Default::default() }
        );
        assert_eq!(ColorAdjust { brightness: 10, saturation: -5, ..Default::default() }.describe(), "brightness +10, saturation -5");
    }

    #[test]
    fn work_done_several_at_once_comes_back_in_order() {
        for n in [0, 1, 2, 7, 40] {
            let finished: Vec<std::sync::atomic::AtomicBool> = (0..n).map(|_| std::sync::atomic::AtomicBool::new(false)).collect();
            let mut readied = Vec::new();
            let out = in_parallel(
                n,
                |i| {
                    // Later ones are quicker, so they finish out of order.
                    std::thread::sleep(std::time::Duration::from_micros(((n - i) % 5 * 300) as u64));
                    finished[i].store(true, std::sync::atomic::Ordering::SeqCst);
                    i * i
                },
                |k| {
                    assert!(finished[..k].iter().all(|f| f.load(std::sync::atomic::Ordering::SeqCst)), "{k} ready before the ones before it");
                    readied.push(k);
                },
            );
            assert_eq!(out, (0..n).map(|i| i * i).collect::<Vec<_>>());
            assert_eq!(readied, (0..n).collect::<Vec<_>>(), "as a loop doing one at a time would say");
        }
    }

    #[test]
    fn colour_changes_get_their_own_cache_entry() {
        let p = b"same image bytes";
        let plain = cache_key(p, 63.0, 88.0, 1.0, ColorAdjust::default());
        let light = cache_key(p, 63.0, 88.0, 1.0, ColorAdjust { brightness: 10, ..Default::default() });
        assert_ne!(plain, light);
    }
}
