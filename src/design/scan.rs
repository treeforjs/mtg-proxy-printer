//! Scan to cut: a drawing on paper, scanned on the printer's scanner and traced into a
//! design at its true size. The scan's pixels to the inch make millimetres of it, so a circle
//! drawn 30 mm across cuts 30 mm across. The glass round the drawing is cropped off; what's
//! left is traced round its dark parts (every line and shape, filled, holes and all) or only
//! round its outside, with specks of dust and the paper's grain left out. The scan can come
//! too, as a picture to print and then cut round.

use std::path::Path;

use image::RgbImage;
use serde::{Deserialize, Serialize};

use super::geom::{self, Point};
use super::picture::{self, Picture, Trace, TraceBy, Traced};
use super::{COLOURS, Design, Kind, MM_PER_INCH, Shape};

/// The resolutions a drawing can be scanned at, in pixels to the inch.
pub const RESOLUTIONS: [u32; 3] = [150, 300, 600];

/// The most pixels across or down that tracing works on: at the size of a page of drawing
/// still a sixth of a millimetre a pixel, finer than a blade follows.
const TRACE_MAX_PX: u32 = 1600;

/// Finding the drawing on the glass works on a copy no bigger than this.
const FIND_MAX_PX: u32 = 1200;

/// The room kept round the drawing when the rest of the glass is cropped off, in millimetres.
const MARGIN_MM: f64 = 5.0;

/// Specks no bigger across than this, in millimetres, don't count when finding the drawing.
const DUST_MM: f64 = 1.0;

/// Darker than this, against the paper, counts as drawn on when finding the drawing: lighter
/// than any threshold tracing is likely to use, so faint lines aren't cropped off.
const INK: f64 = 0.85;

/// How a scanned drawing is made into shapes. Kept between scans.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Pixels to the inch to scan at.
    pub dpi: u32,
    /// Parts darker than this, 0–100, against the paper, are the drawing.
    pub threshold: f64,
    /// Only round the outside of each part: no holes, nothing inside them.
    pub outside: bool,
    /// Specks smaller across than this, in millimetres, are left out, and holes as small
    /// filled in.
    pub specks: f64,
    /// 0–100: more rounds the outline into smooth curves.
    pub smoothing: f64,
    /// Keep the scan as a picture, to print and then cut round.
    pub picture: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { dpi: 300, threshold: 50.0, outside: false, specks: 0.5, smoothing: 50.0, picture: false }
    }
}

impl Settings {
    /// The settings tracing depends on, to tell when it needs doing again.
    pub fn trace_key(&self) -> [u64; 4] {
        [self.threshold.to_bits(), u64::from(self.outside), self.specks.to_bits(), self.smoothing.to_bits()]
    }
}

/// A drawing scanned, cropped to what's drawn on it.
pub struct Scanned {
    /// The part of the scan with the drawing on it, at the resolution it was scanned at.
    pub full: RgbImage,
    /// Pixels to the inch.
    pub dpi: f64,
    /// A copy no bigger than tracing works on.
    pub work: RgbImage,
    /// How light the paper is, 0–1: lightness is measured against it.
    pub paper: f64,
}

impl std::fmt::Debug for Scanned {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scanned").field("full", &self.full.dimensions()).field("dpi", &self.dpi).field("paper", &self.paper).finish()
    }
}

impl Scanned {
    /// The drawing's size in millimetres, as it was on the glass.
    pub fn size_mm(&self) -> (f64, f64) {
        let (w, h) = self.full.dimensions();
        (f64::from(w) / self.dpi * MM_PER_INCH, f64::from(h) / self.dpi * MM_PER_INCH)
    }

    /// The outlines the settings trace, in millimetres from the drawing's middle.
    pub fn trace(&self, s: &Settings) -> Traced {
        trace(&self.work, self.paper, self.size_mm(), s)
    }

    /// The shapes the scan makes, at its true size round (0, 0): the traced outline, and,
    /// when the scan is kept as a picture, the picture over it, grouped. Err when there's
    /// nothing to trace.
    pub fn shapes(&self, s: &Settings, name: &str) -> Result<Vec<Shape>, String> {
        let traced = self.trace(s);
        if traced.d.is_empty() {
            return Err("There's nothing to trace with these settings. Try a lighter threshold, or leave out fewer specks.".into());
        }
        let (w, h) = self.size_mm();
        if !s.picture {
            return Ok(vec![Shape::from_path(&traced.d, name)]);
        }
        let mut png = Vec::new();
        self.full
            .write_with_encoder(image::codecs::png::PngEncoder::new(&mut png))
            .map_err(|e| format!("Couldn't keep the scan as a picture: {e}"))?;
        let mut p = Picture::from_bytes(png)?;
        (p.w, p.h) = (w, h);
        p.trace = Trace { by: TraceBy::Lightness, threshold: s.threshold, smoothing: s.smoothing, outer: s.outside, ..Trace::default() };
        let outline = Shape { group: Some(1), ..Shape::from_path(&traced.d, &format!("{name} outline")) };
        let picture = Shape { group: Some(1), ..picture::shape(p, name) };
        // The outline just behind the picture, as tracing a picture puts it.
        Ok(vec![outline, picture])
    }
}

/// How light each pixel is, 0–1, as it would look printed.
fn lightness(p: &image::Rgb<u8>) -> f64 {
    let [r, g, b] = p.0;
    (0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)) / 255.0
}

/// How light the paper is: lighter than nine pixels in ten, as most of a drawing is paper.
/// Never darker than half, so a page drawn all over still has a paper to measure against.
pub fn paper_lightness(img: &RgbImage) -> f64 {
    let mut counts = [0usize; 256];
    for p in img.pixels() {
        if let Some(c) = counts.get_mut((lightness(p) * 255.0).round() as usize) {
            *c += 1;
        }
    }
    let total: usize = counts.iter().sum();
    let mut seen = 0;
    for (level, c) in counts.iter().enumerate() {
        seen += c;
        if seen * 10 >= total * 9 {
            return (level as f64 / 255.0).max(0.5);
        }
    }
    1.0
}

/// The box round what's drawn on a scan, in its pixels, `[x0, y0, x1, y1)`: everything
/// clearly darker than the paper, leaving out specks no bigger than `speck_px` across.
/// None when nothing's drawn.
pub fn drawing_bounds(img: &RgbImage, paper: f64, speck_px: f64) -> Option<[u32; 4]> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    // A smaller copy, each of its pixels the darkest of those it covers, so thin lines stay.
    let f = w.max(h).div_ceil(FIND_MAX_PX).max(1);
    let (sw, sh) = (w.div_ceil(f), h.div_ceil(f));
    let mut ink = vec![false; (sw * sh) as usize];
    for (x, y, p) in img.enumerate_pixels() {
        if lightness(p) < INK * paper
            && let Some(i) = ink.get_mut(((y / f) * sw + x / f) as usize)
        {
            *i = true;
        }
    }
    // Each piece drawn, by a flood fill; only pieces bigger than a speck count.
    let speck = speck_px / f64::from(f);
    let mut seen = vec![false; ink.len()];
    let mut found: Option<[u32; 4]> = None;
    let (sw, sh) = (sw as usize, sh as usize);
    for start in 0..ink.len() {
        if !ink.get(start).copied().unwrap_or(false) || seen.get(start).copied().unwrap_or(true) {
            continue;
        }
        let mut b = [start % sw, start / sw, start % sw, start / sw];
        let mut stack = vec![start];
        if let Some(s) = seen.get_mut(start) {
            *s = true;
        }
        while let Some(i) = stack.pop() {
            let (x, y) = (i % sw, i / sw);
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            let mut near = Vec::with_capacity(8);
            for (dx, dy) in [(-1i64, -1i64), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                if nx >= 0 && ny >= 0 && (nx as usize) < sw && (ny as usize) < sh {
                    near.push(ny as usize * sw + nx as usize);
                }
            }
            for n in near {
                if ink.get(n).copied().unwrap_or(false) && !seen.get(n).copied().unwrap_or(true) {
                    if let Some(s) = seen.get_mut(n) {
                        *s = true;
                    }
                    stack.push(n);
                }
            }
        }
        // A speck touches a pixel more than it covers.
        let across = (b[2] - b[0]).max(b[3] - b[1]) as f64;
        if across <= speck {
            continue;
        }
        let px = |v: usize| (v as u32).saturating_mul(f);
        let piece = [px(b[0]), px(b[1]), (px(b[2]) + f).min(w), (px(b[3]) + f).min(h)];
        found = Some(match found {
            None => piece,
            Some(a) => [a[0].min(piece[0]), a[1].min(piece[1]), a[2].max(piece[2]), a[3].max(piece[3])],
        });
    }
    found
}

/// A scan read from its file, cropped to the drawing on it with a margin round it. `dpi` is
/// what it was scanned at, unless the file says otherwise.
pub fn read(path: &Path, dpi: u32) -> Result<Scanned, String> {
    let data = std::fs::read(path).map_err(|e| format!("Couldn't read the scan: {e}"))?;
    let dpi = picture::file_ppi(&data).unwrap_or(f64::from(dpi));
    let img = image::load_from_memory(&data).map_err(|e| format!("The scan can't be read: {e}."))?.into_rgb8();
    from_image(img, dpi)
}

/// A scan's pixels, `dpi` to the inch, cropped to the drawing on it with a margin round it.
pub fn from_image(img: RgbImage, dpi: f64) -> Result<Scanned, String> {
    if !(dpi.is_finite() && dpi > 0.0) {
        return Err("The scan doesn't say how big it is.".into());
    }
    let paper = paper_lightness(&img);
    let px_per_mm = dpi / MM_PER_INCH;
    // Dust and grain are smaller than a millimetre; anything drawn on its own that small is
    // still traced if it's inside the margin, but doesn't stretch the crop to reach it.
    let Some([x0, y0, x1, y1]) = drawing_bounds(&img, paper, DUST_MM * px_per_mm) else {
        return Err("There's no drawing on the scan. Lay it face down on the glass, close the lid and scan again.".into());
    };
    let margin = (MARGIN_MM * px_per_mm).round() as u32;
    let (w, h) = img.dimensions();
    let (x0, y0) = (x0.saturating_sub(margin), y0.saturating_sub(margin));
    let (x1, y1) = ((x1 + margin).min(w), (y1 + margin).min(h));
    let full = image::imageops::crop_imm(&img, x0, y0, x1 - x0, y1 - y0).to_image();
    let (cw, ch) = full.dimensions();
    let long = cw.max(ch);
    let work = if long <= TRACE_MAX_PX {
        full.clone()
    } else {
        let f = f64::from(TRACE_MAX_PX) / f64::from(long);
        let (ww, wh) = (((f64::from(cw) * f).round() as u32).max(1), ((f64::from(ch) * f).round() as u32).max(1));
        image::imageops::resize(&full, ww, wh, image::imageops::FilterType::Triangle)
    };
    Ok(Scanned { full, dpi, work, paper })
}

/// The outlines round the dark parts of `img` (a drawing `size` millimetres across and down,
/// on paper `paper` light), in millimetres from its middle.
pub fn trace(img: &RgbImage, paper: f64, (w_mm, h_mm): (f64, f64), s: &Settings) -> Traced {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Traced::default();
    }
    let threshold = s.threshold.clamp(0.0, 100.0) / 100.0;
    let field: Vec<f32> = img.pixels().map(|p| (threshold - (lightness(p) / paper.max(1e-3)).min(1.0)) as f32).collect();
    let t = Trace { by: TraceBy::Lightness, threshold: s.threshold, detail: 70.0, smoothing: s.smoothing, outer: s.outside, ..Trace::default() };
    // A speck as big across as `specks` is a dot that size; anything smaller is left out.
    let px_per_mm = f64::from(w) / w_mm.max(1e-9);
    let across = s.specks.max(0.0) * px_per_mm;
    let min_area = (std::f64::consts::PI / 4.0 * across * across).max(2.0);
    picture::outlines(&field, (w, h), &t, (w_mm, h_mm), min_area)
}

/// The colour a scan's outline is drawn in on the mat.
fn colour(design: &Design) -> [u8; 3] {
    COLOURS.get(design.shapes.len() % COLOURS.len()).copied().unwrap_or(COLOURS[0])
}

impl Design {
    /// Add a scan's shapes in the middle of the material at their true size, grouped when
    /// there are several. Returns their ids.
    pub fn add_scan(&mut self, mut shapes: Vec<Shape>) -> Vec<u64> {
        let Some(b) = geom::union_all(shapes.iter().filter_map(Shape::bounds)) else { return Vec::new() };
        let (mx, my): Point = self.middle();
        let (cx, cy) = b.center();
        let colour = colour(self);
        for s in &mut shapes {
            s.x += mx - cx;
            s.y += my - cy;
            if !matches!(s.kind, Kind::Image(_)) {
                s.colour = colour;
            }
        }
        self.paste(shapes, 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: image::Rgb<u8> = image::Rgb([236, 236, 232]);
    const INK_RGB: image::Rgb<u8> = image::Rgb([30, 30, 40]);

    /// A scan of the glass at `dpi`, `w_mm` × `h_mm`, paper-coloured, with `draw` saying
    /// where (in millimetres) it's dark.
    fn scan(dpi: f64, w_mm: f64, h_mm: f64, draw: impl Fn(f64, f64) -> bool) -> RgbImage {
        let per_mm = dpi / MM_PER_INCH;
        let (w, h) = ((w_mm * per_mm).round() as u32, (h_mm * per_mm).round() as u32);
        RgbImage::from_fn(w, h, |x, y| {
            let (mx, my) = ((f64::from(x) + 0.5) / per_mm, (f64::from(y) + 0.5) / per_mm);
            if draw(mx, my) { INK_RGB } else { WHITE }
        })
    }

    fn ring(cx: f64, cy: f64, outer: f64, inner: f64) -> impl Fn(f64, f64) -> bool {
        move |x, y| {
            let d = (x - cx).hypot(y - cy);
            d <= outer && d >= inner
        }
    }

    fn bounds_mm(traced: &Traced) -> geom::Bounds {
        geom::Bounds::of_polys(&geom::flatten(&traced.d, 0.05)).unwrap()
    }

    #[test]
    fn a_drawing_is_found_on_the_glass_and_cropped_with_a_margin() {
        // A ring 30 mm across, 20 mm in from the left and 40 down, on a glass 120 × 100 mm,
        // with specks of dust about.
        let ring = ring(35.0, 55.0, 15.0, 10.0);
        let img = scan(150.0, 120.0, 100.0, |x, y| ring(x, y) || (x - 100.0).hypot(y - 10.0) < 0.15 || (x - 90.0).hypot(y - 90.0) < 0.2);
        let s = from_image(img, 150.0).unwrap();
        let (w, h) = s.size_mm();
        assert!((w - 40.0).abs() < 1.0 && (h - 40.0).abs() < 1.0, "the ring and 5 mm round it: {w} × {h}");
        assert!(s.paper > 0.9, "{}", s.paper);
        // Nothing drawn: nothing to find.
        let blank = scan(150.0, 50.0, 50.0, |_, _| false);
        assert!(from_image(blank, 150.0).is_err());
    }

    #[test]
    fn a_scan_traces_at_its_true_size_whatever_the_resolution() {
        for dpi in [150.0, 300.0, 600.0] {
            let ring = ring(30.0, 30.0, 15.0, 10.0);
            let s = from_image(scan(dpi, 60.0, 60.0, ring), dpi).unwrap();
            let traced = s.trace(&Settings::default());
            assert_eq!((traced.outlines, traced.holes), (2, 1), "the ring and its hole at {dpi}");
            let b = bounds_mm(&traced);
            assert!((b.w() - 30.0).abs() < 0.4 && (b.h() - 30.0).abs() < 0.4, "30 mm across at {dpi}: {b:?}");
        }
    }

    #[test]
    fn round_the_outside_leaves_out_the_holes() {
        let ring = ring(30.0, 30.0, 15.0, 10.0);
        let s = from_image(scan(150.0, 60.0, 60.0, ring), 150.0).unwrap();
        let traced = s.trace(&Settings { outside: true, ..Settings::default() });
        assert_eq!((traced.outlines, traced.holes), (1, 0));
    }

    #[test]
    fn specks_are_left_out_as_far_as_asked() {
        // A square 20 mm across, and dots 0.6 and 1.5 mm across beside it.
        let img = scan(300.0, 60.0, 40.0, |x, y| {
            ((10.0..30.0).contains(&x) && (10.0..30.0).contains(&y)) || (x - 40.0).hypot(y - 20.0) < 0.3 || (x - 50.0).hypot(y - 20.0) < 0.75
        });
        let s = from_image(img, 300.0).unwrap();
        let count = |specks: f64| s.trace(&Settings { specks, ..Settings::default() }).outlines;
        assert_eq!(count(0.0), 3);
        assert_eq!(count(1.0), 2, "the smaller dot goes");
        assert_eq!(count(2.0), 1, "both dots go");
    }

    #[test]
    fn the_threshold_is_against_the_paper() {
        // A mid-grey square on paper: traced with the threshold under it, and not over it.
        let grey = image::Rgb([150, 150, 150]);
        let img = RgbImage::from_fn(300, 300, |x, y| if (100..200).contains(&x) && (100..200).contains(&y) { grey } else { WHITE });
        let s = from_image(img, 300.0).unwrap();
        assert_eq!(s.trace(&Settings { threshold: 70.0, ..Settings::default() }).outlines, 1);
        assert_eq!(s.trace(&Settings { threshold: 50.0, ..Settings::default() }).outlines, 0);
    }

    #[test]
    fn a_scan_comes_in_as_an_outline_or_with_its_picture_over_it() {
        let ring = ring(30.0, 30.0, 15.0, 10.0);
        let s = from_image(scan(150.0, 60.0, 60.0, ring), 150.0).unwrap();
        let only = s.shapes(&Settings::default(), "Drawing").unwrap();
        assert_eq!(only.len(), 1);
        assert!(matches!(only[0].kind, Kind::Path { .. }) && only[0].group.is_none());
        let both = s.shapes(&Settings { picture: true, ..Settings::default() }, "Drawing").unwrap();
        assert_eq!(both.len(), 2);
        assert!(matches!(both[0].kind, Kind::Path { .. }) && both[0].name == "Drawing outline");
        let Kind::Image(p) = &both[1].kind else { panic!("a picture") };
        let (w, h) = s.size_mm();
        assert!((p.w - w).abs() < 1e-9 && (p.h - h).abs() < 1e-9, "the picture at its true size");
        assert_eq!(both[0].group, both[1].group);
        // In a design: in the middle of the material, grouped, the outline behind.
        let mut d = Design::default();
        let ids = d.add_scan(both);
        assert_eq!(ids.len(), 2);
        let b = d.bounds(&ids).unwrap();
        let (mx, my) = d.middle();
        assert!((b.center().0 - mx).abs() < 1e-6 && (b.center().1 - my).abs() < 1e-6);
        assert!(d.shapes[0].group.is_some() && d.shapes[0].group == d.shapes[1].group);
        let outline = d.shapes[0].bounds().unwrap();
        assert!((outline.w() - 30.0).abs() < 0.5, "{outline:?}");
        // Nothing traced, nothing made.
        assert!(s.shapes(&Settings { threshold: 0.0, ..Settings::default() }, "Drawing").is_err());
    }

    #[test]
    fn a_scan_file_says_its_own_resolution() {
        let dir = std::env::temp_dir().join(format!("scan-to-cut-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ring = ring(20.0, 20.0, 10.0, 6.0);
        let img = scan(200.0, 40.0, 40.0, ring);
        let rgba = image::DynamicImage::ImageRgb8(img).into_rgba8();
        let file = dir.join("drawing.png");
        std::fs::write(&file, crate::design::picture::tests::png(&rgba, Some(200.0))).unwrap();
        // Scanned at 200 to the inch, whatever was asked for.
        let s = read(&file, 600).unwrap();
        assert!((s.dpi - 200.0).abs() < 0.5, "{}", s.dpi);
        let b = bounds_mm(&s.trace(&Settings::default()));
        assert!((b.w() - 20.0).abs() < 0.5, "{b:?}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
