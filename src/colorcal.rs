//! Measuring how the printer reproduces colour on a paper, from scans.
//!
//! The colour chart is an ordinary sheet of cards. The first is a reference card of colour
//! squares printed exactly as they are, the second the same squares through the paper's
//! colour settings (to check them), and the rest proxies of cards you own. A scan of the sheet
//! shows what the printer does to each colour on that paper.
//!
//! The scanner's lamp is taken out of every reading. The bare paper round the chart's cards
//! shows the lamp's light on the paper across the glass (its lamp response), and every square
//! is read relative to it, so the lamp's colour, its brightness and its fall-off, and the
//! paper's own tint, all drop out. When real cards are scanned beside the reference card cut
//! from the chart, the lid round them does the same for that scan, and the reference card ties
//! the second scan to the first, so the proxies can be compared with the real thing.
//!
//! Each paper takes ink, and reflects the lamp, in its own way, so each is measured on its own.

use std::path::{Path, PathBuf};

use image::{Rgb, RgbImage, imageops};
use serde::{Deserialize, Serialize};

use crate::cutpaths;
use crate::cutter::CutJob;
use crate::cutter::gpgl::CutSettings;
use crate::images::{self, ColorAdjust, Measured, PreparedImage};
use crate::layout::{LayoutSettings, PageLayout, REG_SQUARE_MM, Rect, RegMarks, compute_layout};
use crate::pdf::{self, PdfOptions, SlotFill};
use crate::project::Project;

/// The black frame round the reference card, like a card's own border.
pub const BORDER_MM: f64 = 3.0;
const PATCH_COLS: usize = 4;
const PATCH_ROWS: usize = 8;
/// Steps of the grey scale, white to black.
pub const GREY_STEPS: usize = 21;
/// Colours typical of card art and frames, after the grey scale.
const COLOURS: [[u8; 3]; 11] = [
    [190, 60, 55],   // red
    [70, 150, 70],   // green
    [60, 95, 175],   // blue
    [70, 170, 185],  // cyan
    [170, 70, 160],  // magenta
    [215, 190, 70],  // yellow
    [225, 175, 140], // skin
    [130, 170, 215], // sky
    [95, 120, 65],   // foliage
    [150, 105, 70],  // brown
    [235, 225, 200], // parchment, like a white frame
];
const PATCHES: usize = GREY_STEPS + COLOURS.len();
const _: () = assert!(PATCHES == PATCH_COLS * PATCH_ROWS);
/// The longest paper that fits on a Letter or A4 scanner glass.
const MAX_SCAN_MM: f64 = 300.0;
/// How sharp the reference card is drawn: plenty for flat squares.
const REFERENCE_PX_PER_MM: f64 = 12.0;
/// Scans are searched for marks and cards at about this size, then measured at full size.
const SEARCH_SIDE: u32 = 1600;
/// The proxies are compared with the real cards in squares this size.
const CELL_MM: f64 = 1.5;
/// Card images are measured at this resolution: plenty for squares of `CELL_MM`.
const SOURCE_PX_PER_MM: f64 = 6.0;
/// Light that varies more than this over the glass is more than a lamp's own: usually an open
/// lid or a sheet that isn't flat. It's left alone unless asked to even out any amount.
pub const MAX_UNEVENNESS: f64 = 0.08;

/// The grey level of step `i`: 255 (white, the bare paper) down to 0.
pub fn grey_level(i: usize) -> u8 {
    (255.0 - 255.0 * i as f64 / (GREY_STEPS - 1) as f64).round() as u8
}

/// The reference card's squares: the grey scale, then the colours.
pub fn patch_colours() -> Vec<[u8; 3]> {
    let mut v: Vec<[u8; 3]> = (0..GREY_STEPS).map(|i| [grey_level(i); 3]).collect();
    v.extend(COLOURS);
    v
}

fn patch_size(w: f64, h: f64) -> (f64, f64) {
    ((w - 2.0 * BORDER_MM) / PATCH_COLS as f64, (h - 2.0 * BORDER_MM) / PATCH_ROWS as f64)
}

/// Where square `i` sits on a `w` × `h` card, in mm from the card's top-left corner.
pub fn patch_rect(w: f64, h: f64, i: usize) -> Rect {
    let (cw, ch) = patch_size(w, h);
    let (col, row) = (i % PATCH_COLS, i / PATCH_COLS);
    Rect::new(BORDER_MM + col as f64 * cw, BORDER_MM + row as f64 * ch, cw, ch)
}

/// The reference card as printed: a black frame round the squares, with `bleed` mm round a
/// `w` × `h` card.
pub fn reference_image(w: f64, h: f64, bleed: f64, px_per_mm: f64) -> RgbImage {
    let colours = patch_colours();
    let (cw, ch) = patch_size(w, h);
    let (iw, ih) = (((w + 2.0 * bleed) * px_per_mm).round() as u32, ((h + 2.0 * bleed) * px_per_mm).round() as u32);
    RgbImage::from_fn(iw, ih, |x, y| {
        let u = (f64::from(x) + 0.5) / px_per_mm - bleed - BORDER_MM;
        let v = (f64::from(y) + 0.5) / px_per_mm - bleed - BORDER_MM;
        if u < 0.0 || v < 0.0 {
            return Rgb([0, 0, 0]);
        }
        let (col, row) = ((u / cw) as usize, (v / ch) as usize);
        if col >= PATCH_COLS || row >= PATCH_ROWS {
            return Rgb([0, 0, 0]);
        }
        Rgb(colours.get(row * PATCH_COLS + col).copied().unwrap_or([0, 0, 0]))
    })
}

/// A card on the chart that you own a real copy of.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChartCard {
    pub name: String,
    pub image: PathBuf,
}

/// What a colour chart was printed with, so its scan can be read.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChartRecord {
    pub layout: LayoutSettings,
    /// The colour settings the check card went through: the paper's, when it was printed.
    pub check: ColorAdjust,
    /// Proxies of real cards, after the reference and check cards.
    pub cards: Vec<ChartCard>,
}

impl ChartRecord {
    /// How many real cards fit beside the reference and check cards.
    pub fn room(layout: &PageLayout) -> usize {
        layout.per_page().saturating_sub(2)
    }

    pub fn page(&self) -> Result<PageLayout, String> {
        let l = compute_layout(&self.layout).map_err(|e| e.0)?;
        if l.width.max(l.height) > MAX_SCAN_MM {
            return Err("The colour chart has to fit on the scanner glass. Print it on Letter or A4 paper.".into());
        }
        if l.per_page() < 2 + self.cards.len() {
            return Err(match Self::room(&l) {
                0 => "The colour chart needs room for at least two cards on the page.".into(),
                1 => "Only 1 real card fits on the colour chart with this paper and card size.".into(),
                n => format!("Only {n} real cards fit on the colour chart with this paper and card size."),
            });
        }
        Ok(l)
    }
}

/// A chart for a project's cards: `entries` are the ones you own a real copy of (0-based, in
/// the project's order), and `check` the paper's colour settings now.
pub fn chart_for(project: &Project, entries: &[usize], check: ColorAdjust) -> Result<ChartRecord, String> {
    let mut cards = Vec::new();
    for &i in entries {
        let e = project.cards.get(i).ok_or_else(|| format!("The project has no card {}.", i + 1))?;
        if !cards.iter().any(|c: &ChartCard| c.image == e.image) {
            cards.push(ChartCard { name: e.name.clone(), image: e.image.clone() });
        }
    }
    let record = ChartRecord { layout: project.layout.clone(), check, cards };
    record.page()?;
    Ok(record)
}

/// Read a scan from a file.
pub fn load_scan(path: &Path) -> Result<RgbImage, String> {
    image::open(path).map(|i| i.to_rgb8()).map_err(|e| format!("Couldn't read the scan {}: {e}", path.display()))
}

fn prepared(img: &RgbImage) -> Result<PreparedImage, String> {
    Ok(PreparedImage { jpeg: images::encode_jpeg(img).map_err(|e| e.0)?, width: img.width(), height: img.height() })
}

/// The chart as a one-page PDF, to print at 100% like any sheet of cards.
pub fn chart_pdf(record: &ChartRecord) -> Result<Vec<u8>, String> {
    let layout = record.page()?;
    let (w, h, bleed) = (layout.card.width, layout.card.height, layout.bleed);
    let raw = reference_image(w, h, bleed, REFERENCE_PX_PER_MM);
    let mut check = raw.clone();
    record.check.apply(&mut check);
    let mut images = vec![prepared(&raw)?, prepared(&check)?];
    for c in &record.cards {
        let img = images::prepare_file(&c.image, w, h, bleed, ColorAdjust::default())
            .map_err(|e| format!("Couldn't use the image of {}: {}", c.name, e.0))?;
        images.push(img);
    }
    let sheet: Vec<SlotFill> = (0..images.len()).map(SlotFill::Image).collect();
    let opts = PdfOptions { title: "Colour chart".into(), footer: true, ..PdfOptions::default() };
    Ok(pdf::sheets_pdf(&layout, &images, &[sheet], record.layout.printer_margin_mm, &opts))
}

/// Cutting out the reference card, to scan beside real cards.
pub fn chart_cut_job(record: &ChartRecord, settings: &CutSettings) -> Result<CutJob, String> {
    let layout = record.page()?;
    let paths = cutpaths::sheet_cut_paths(&layout, &[0], settings.passes, settings.overcut_mm);
    Ok(CutJob { paths, marks: Some(layout.marks), settings: settings.clone() })
}

/// A map from millimetres (on the page, or on a card) to scan pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Affine {
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.b * y + self.c, self.d * x + self.e * y + self.f)
    }

    /// Pixels per millimetre.
    pub fn scale(&self) -> f64 {
        (self.a * self.e - self.b * self.d).abs().sqrt()
    }

    /// The map taking the three points `from` to `to`.
    pub fn through(from: [(f64, f64); 3], to: [(f64, f64); 3]) -> Option<Self> {
        let [(x0, y0), (x1, y1), (x2, y2)] = from;
        let det = x0 * (y1 - y2) - y0 * (x1 - x2) + (x1 * y2 - x2 * y1);
        if det.abs() < 1e-9 {
            return None;
        }
        let solve = |u0: f64, u1: f64, u2: f64| {
            (
                (u0 * (y1 - y2) - y0 * (u1 - u2) + (u1 * y2 - u2 * y1)) / det,
                (x0 * (u1 - u2) - u0 * (x1 - x2) + (x1 * u2 - x2 * u1)) / det,
                (x0 * (y1 * u2 - y2 * u1) - y0 * (x1 * u2 - x2 * u1) + u0 * (x1 * y2 - x2 * y1)) / det,
            )
        };
        let [(p0, q0), (p1, q1), (p2, q2)] = to;
        let (a, b, c) = solve(p0, p1, p2);
        let (d, e, f) = solve(q0, q1, q2);
        Some(Self { a, b, c, d, e, f })
    }
}

/// A scan made smaller for searching: block averages, `factor` scan pixels to a side.
struct Small {
    w: usize,
    h: usize,
    factor: usize,
    px: Vec<[f32; 3]>,
}

impl Small {
    fn of(img: &RgbImage) -> Self {
        let factor = (img.width().max(img.height()).div_ceil(SEARCH_SIDE)).max(1) as usize;
        let (w, h) = (img.width() as usize / factor, img.height() as usize / factor);
        let mut px = vec![[0f32; 3]; w * h];
        let n = (factor * factor) as f32;
        for (i, out) in px.iter_mut().enumerate() {
            let (sx, sy) = ((i % w) * factor, (i / w) * factor);
            let mut sum = [0f32; 3];
            for y in sy..sy + factor {
                for x in sx..sx + factor {
                    if let Some(p) = img.get_pixel_checked(x as u32, y as u32) {
                        for (s, v) in sum.iter_mut().zip(p.0) {
                            *s += f32::from(v);
                        }
                    }
                }
            }
            *out = sum.map(|s| s / n);
        }
        Self { w, h, factor, px }
    }

    /// A point here, in full-size scan pixels.
    fn full(&self, x: f64, y: f64) -> (f64, f64) {
        let k = self.factor as f64;
        ((x + 0.5) * k - 0.5, (y + 0.5) * k - 0.5)
    }
}

fn luma(p: [f32; 3]) -> f32 {
    let [r, g, b] = p;
    0.299 * r + 0.587 * g + 0.114 * b
}

fn luma64(p: [f64; 3]) -> f64 {
    let [r, g, b] = p;
    0.299 * r + 0.587 * g + 0.114 * b
}

/// A patch of connected pixels.
#[derive(Clone, Debug)]
struct Blob {
    label: u32,
    area: usize,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    sx: f64,
    sy: f64,
}

impl Blob {
    fn centre(&self) -> (f64, f64) {
        (self.sx / self.area as f64, self.sy / self.area as f64)
    }

    fn size(&self) -> (usize, usize) {
        (self.x1 - self.x0 + 1, self.y1 - self.y0 + 1)
    }

    fn squarish(&self) -> bool {
        let (w, h) = self.size();
        let r = w as f64 / h as f64;
        (0.7..=1.43).contains(&r)
    }

    fn fill(&self) -> f64 {
        let (w, h) = self.size();
        self.area as f64 / (w * h) as f64
    }
}

/// Connected areas of the mask (4-connected), and each pixel's label (0 for none).
fn blobs(mask: &[bool], w: usize, h: usize) -> (Vec<u32>, Vec<Blob>) {
    let mut labels = vec![0u32; mask.len()];
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for start in 0..mask.len() {
        if !mask.get(start).copied().unwrap_or(false) || labels.get(start).copied().unwrap_or(1) != 0 {
            continue;
        }
        let label = out.len() as u32 + 1;
        let mut b = Blob { label, area: 0, x0: usize::MAX, y0: usize::MAX, x1: 0, y1: 0, sx: 0.0, sy: 0.0 };
        stack.push(start);
        if let Some(l) = labels.get_mut(start) {
            *l = label;
        }
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            b.area += 1;
            (b.x0, b.y0, b.x1, b.y1) = (b.x0.min(x), b.y0.min(y), b.x1.max(x), b.y1.max(y));
            b.sx += x as f64;
            b.sy += y as f64;
            let near = [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), (y > 0).then(|| i - w), (y + 1 < h).then_some(i + w)];
            for j in near.into_iter().flatten() {
                if mask.get(j).copied().unwrap_or(false) && labels.get(j).copied() == Some(0) {
                    if let Some(l) = labels.get_mut(j) {
                        *l = label;
                    }
                    stack.push(j);
                }
            }
        }
        out.push(b);
    }
    (labels, out)
}

/// The share of a blob's pixels near each side of its box: top, right, bottom, left.
fn edge_shares(labels: &[u32], w: usize, b: &Blob) -> [f64; 4] {
    let (bw, bh) = b.size();
    let (band_x, band_y) = ((bw / 6).max(2), (bh / 6).max(2));
    let mut n = [0usize; 4];
    for y in b.y0..=b.y1 {
        for x in b.x0..=b.x1 {
            if labels.get(y * w + x).copied() != Some(b.label) {
                continue;
            }
            let near = [y - b.y0 < band_y, b.x1 - x < band_x, b.y1 - y < band_y, x - b.x0 < band_x];
            for (count, hit) in n.iter_mut().zip(near) {
                *count += usize::from(hit);
            }
        }
    }
    n.map(|c| c as f64 / b.area.max(1) as f64)
}

/// An L: its pixels lie along two sides of its box that meet at a corner.
fn is_bracket(labels: &[u32], w: usize, b: &Blob) -> bool {
    if !b.squarish() || b.fill() > 0.4 {
        return false;
    }
    let s = edge_shares(labels, w, b);
    let side = |i: usize| s.get(i % 4).copied().unwrap_or(0.0);
    (0..4).any(|i| side(i) >= 0.4 && side(i + 1) >= 0.4 && side(i + 2) <= 0.25 && side(i + 3) <= 0.25)
}

/// Where the middle of each mark is on the page: the square, the top-right L, the bottom-left L.
fn mark_centres(m: &RegMarks) -> [(f64, f64); 3] {
    let [square, tr_h, tr_v, bl_v, bl_h] = m.rects();
    let t = m.thickness;
    let centre = |r: &Rect| (r.x + r.w / 2.0, r.y + r.h / 2.0);
    // The two arms overlap in a t × t corner: count it once.
    let l_centre = |a: &Rect, b: &Rect, overlap: Rect| {
        let (aa, ab, ao) = (a.w * a.h, b.w * b.h, overlap.w * overlap.h);
        let (ca, cb, co) = (centre(a), centre(b), centre(&overlap));
        let area = aa + ab - ao;
        ((ca.0 * aa + cb.0 * ab - co.0 * ao) / area, (ca.1 * aa + cb.1 * ab - co.1 * ao) / area)
    };
    [centre(&square), l_centre(&tr_h, &tr_v, Rect::new(m.right() - t, m.y, t, t)), l_centre(&bl_v, &bl_h, Rect::new(m.x, m.bottom() - t, t, t))]
}

fn sub(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (a.0 - b.0, a.1 - b.1)
}

fn len(v: (f64, f64)) -> f64 {
    v.0.hypot(v.1)
}

/// The value below which `share` of the values fall.
fn percentile(values: &[f32], share: f64) -> f32 {
    let mut hist = [0usize; 256];
    for v in values {
        if let Some(h) = hist.get_mut(v.clamp(0.0, 255.0) as usize) {
            *h += 1;
        }
    }
    let want = (values.len() as f64 * share) as usize;
    let mut seen = 0;
    for (i, h) in hist.iter().enumerate() {
        seen += h;
        if seen > want {
            return i as f32;
        }
    }
    255.0
}

/// Find the registration marks, whichever way round the sheet was scanned, and return the map
/// from page millimetres to scan pixels.
fn find_marks(small: &Small, layout: &PageLayout) -> Result<Affine, String> {
    let lum: Vec<f32> = small.px.iter().map(|p| luma(*p)).collect();
    let (black, white) = (percentile(&lum, 0.005), percentile(&lum, 0.9));
    if white - black < 60.0 {
        return Err("The scan is almost blank. Scan the colour chart in colour, with the printed side on the glass.".into());
    }
    let threshold = black + 0.45 * (white - black);
    let mask: Vec<bool> = lum.iter().map(|v| *v < threshold).collect();
    let (labels, all) = blobs(&mask, small.w, small.h);
    let candidates: Vec<&Blob> = all.iter().filter(|b| b.area >= 12 && b.squarish()).collect();
    let squares: Vec<&Blob> = candidates.iter().copied().filter(|b| b.fill() >= 0.75).collect();
    let brackets: Vec<&Blob> = candidates.iter().copied().filter(|b| is_bracket(&labels, small.w, b)).collect();

    let m = &layout.marks;
    let [cs, ctr, cbl] = mark_centres(m);
    let page_span = len(sub(cbl, ctr));
    let arm = |b: &Blob| {
        let (w, h) = b.size();
        w.max(h) as f64
    };
    let mut best: Option<(f64, [&Blob; 3])> = None;
    for a in &brackets {
        for b in &brackets {
            if a.label == b.label || (arm(a) / arm(b) - 1.0).abs() > 0.2 {
                continue;
            }
            // Take `a` as the top-right L and `b` as the bottom-left: the turn and scale that
            // puts them there say where the square must be.
            let (pa, pb) = (a.centre(), b.centre());
            let scale = len(sub(pb, pa)) / page_span;
            let arm_error = (arm(a) / (m.length * scale) - 1.0).abs();
            if arm_error > 0.45 {
                continue;
            }
            // As complex numbers: z = (pb - pa) / (cbl - ctr), and square = pa + z (cs - ctr).
            let (sx, sy) = sub(pb, pa);
            let (px, py) = sub(cbl, ctr);
            let d = px * px + py * py;
            let (zr, zi) = ((sx * px + sy * py) / d, (sy * px - sx * py) / d);
            let (qx, qy) = sub(cs, ctr);
            let want = (pa.0 + zr * qx - zi * qy, pa.1 + zi * qx + zr * qy);
            for s in &squares {
                let off = len(sub(s.centre(), want)) / scale;
                let size = ((s.area as f64).sqrt() / (REG_SQUARE_MM * scale) - 1.0).abs();
                if off > 3.0 || size > 0.45 {
                    continue;
                }
                let score = off + size + arm_error;
                if best.as_ref().is_none_or(|(s, _)| score < *s) {
                    best = Some((score, [s, a, b]));
                }
            }
        }
    }
    let Some((_, [s, a, b])) = best else {
        return Err(
            "Couldn't find the registration marks on the scan. Scan the whole sheet, and keep the corners with the black square and the two L marks on the glass."
                .into(),
        );
    };
    let to = [s.centre(), a.centre(), b.centre()].map(|(x, y)| small.full(x, y));
    Affine::through([cs, ctr, cbl], to).ok_or_else(|| "The registration marks on the scan don't make sense.".to_owned())
}

/// The average colour inside the middle `keep` of a rectangle (mm, through `map`), leaving out
/// the darkest and lightest pixels (dust, specks). None if it falls off the scan.
fn sample(img: &RgbImage, map: &Affine, r: &Rect, keep: f64) -> Option<[f64; 3]> {
    let inner = Rect::new(r.x + r.w * (1.0 - keep) / 2.0, r.y + r.h * (1.0 - keep) / 2.0, r.w * keep, r.h * keep);
    let step = (1.0 / map.scale()).max(inner.w.max(inner.h) / 100.0);
    let mut channels: [Vec<f64>; 3] = Default::default();
    let mut y = inner.y + step / 2.0;
    while y < inner.y2() {
        let mut x = inner.x + step / 2.0;
        while x < inner.x2() {
            let (px, py) = map.apply(x, y);
            if px < 0.0 || py < 0.0 {
                return None;
            }
            let p = img.get_pixel_checked(px.round() as u32, py.round() as u32)?;
            for (c, v) in channels.iter_mut().zip(p.0) {
                c.push(f64::from(v));
            }
            x += step;
        }
        y += step;
    }
    let mut out = [0.0; 3];
    for (o, c) in out.iter_mut().zip(channels.iter_mut()) {
        *o = trimmed_mean(c)?;
    }
    Some(out)
}

fn trimmed_mean(v: &mut [f64]) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let cut = v.len() * 15 / 100;
    let kept = v.get(cut..v.len() - cut).filter(|k| !k.is_empty()).unwrap_or(v);
    Some(kept.iter().sum::<f64>() / kept.len() as f64)
}

/// Least squares: the `K` terms that best give `values` as sums of terms times `rows`. None
/// when the rows don't pin the terms down (too few, or all in a line).
fn least_squares<const K: usize>(rows: &[[f64; K]], values: &[f64]) -> Option<[f64; K]> {
    // The normal equations, solved by elimination with the largest pivot first.
    let mut eqs = [([0.0f64; K], 0.0f64); K];
    for (row, v) in rows.iter().zip(values) {
        for ((lhs, rhs), a) in eqs.iter_mut().zip(row) {
            for (l, b) in lhs.iter_mut().zip(row) {
                *l += a * b;
            }
            *rhs += a * v;
        }
    }
    let size = eqs.iter().enumerate().map(|(k, (lhs, _))| lhs.get(k).copied().unwrap_or(0.0).abs()).fold(0.0, f64::max);
    if size <= 0.0 {
        return None;
    }
    for k in 0..K {
        let pivot_row = (k..K).max_by(|a, b| {
            let at = |i: usize| eqs.get(i).and_then(|(lhs, _)| lhs.get(k)).copied().unwrap_or(0.0).abs();
            at(*a).total_cmp(&at(*b))
        })?;
        eqs.swap(k, pivot_row);
        let (done, rest) = eqs.split_at_mut(k + 1);
        let (prow, prhs) = done.last()?;
        let pivot = prow.get(k).copied()?;
        if pivot.abs() < 1e-10 * size {
            return None;
        }
        for (lhs, rhs) in rest.iter_mut() {
            let f = lhs.get(k).copied().unwrap_or(0.0) / pivot;
            for (l, p) in lhs.iter_mut().zip(prow) {
                *l -= f * p;
            }
            *rhs -= f * prhs;
        }
    }
    let mut out = [0.0; K];
    for k in (0..K).rev() {
        let (lhs, rhs) = eqs.get(k)?;
        let known: f64 = lhs.iter().zip(&out).skip(k + 1).map(|(a, x)| a * x).sum();
        *out.get_mut(k)? = (rhs - known) / lhs.get(k)?;
    }
    Some(out)
}

/// Scan positions for a [`Surface`], measured from the middle of the samples in units of their
/// spread, so the squared terms stay in proportion.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame {
    origin: (f64, f64),
    scale: f64,
}

impl Frame {
    fn of(points: &[(f64, f64)]) -> Self {
        let n = points.len().max(1) as f64;
        let origin = (points.iter().map(|p| p.0).sum::<f64>() / n, points.iter().map(|p| p.1).sum::<f64>() / n);
        let scale = points.iter().map(|p| (p.0 - origin.0).abs().max((p.1 - origin.1).abs())).fold(0.0, f64::max).max(1.0);
        Self { origin, scale }
    }

    /// 1, u, v, u², u·v, v², u³, u²·v, u·v², v³.
    fn terms(&self, p: (f64, f64)) -> Terms {
        let (u, v) = ((p.0 - self.origin.0) / self.scale, (p.1 - self.origin.1) / self.scale);
        [1.0, u, v, u * u, u * v, v * v, u * u * u, u * u * v, u * v * v, v * v * v]
    }
}

type Terms = [f64; 10];

/// Light across a scan as a smooth cubic surface: curved enough for a lamp that fades towards
/// the ends of the glass, or further into one corner than the others. A cubic is also the most
/// that samples all round the edge of an area settle everywhere inside it, so the bare paper
/// round a chart's cards is enough to know the light on the cards.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Surface(Terms);

impl Surface {
    /// The surface that best fits `values` at `rows` (from [`Frame::terms`]); a gentler curve,
    /// a tilted plane, or the average when the samples can't pin down more.
    fn fit(rows: &[Terms], values: &[f64]) -> Self {
        if let Some(t) = least_squares(rows, values) {
            return Self(t);
        }
        let curve: Vec<[f64; 6]> = rows.iter().map(|&[a, b, c, d, e, f, ..]| [a, b, c, d, e, f]).collect();
        if let Some([a, b, c, d, e, f]) = least_squares(&curve, values) {
            return Self([a, b, c, d, e, f, 0.0, 0.0, 0.0, 0.0]);
        }
        let flat: Vec<[f64; 3]> = rows.iter().map(|&[a, b, c, ..]| [a, b, c]).collect();
        if let Some([a, b, c]) = least_squares(&flat, values) {
            return Self([a, b, c, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        }
        let mut t = [0.0; 10];
        t[0] = values.iter().sum::<f64>() / values.len().max(1) as f64;
        Self(t)
    }

    fn at(&self, terms: &Terms) -> f64 {
        self.0.iter().zip(terms).map(|(a, t)| a * t).sum()
    }
}

/// The scanner's lamp as it falls on something evenly white (the bare paper round the chart's
/// cards, or the lid round cards on the glass): per channel, light as a smooth surface across
/// the scan.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lamp {
    frame: Frame,
    /// Per channel, linear light across the scan.
    surfaces: [Surface; 3],
    /// Each channel's average light: what an even lamp would give everywhere.
    mean: [f64; 3],
    /// Each channel's least and most light over the samples. The light elsewhere is held to
    /// half as much again either side, rather than trusted to carry on curving where there
    /// were no samples at all.
    range: [(f64, f64); 3],
    /// The white as scanned (levels, 0 to 255): the middle of the samples.
    white: [f64; 3],
    /// How much the light varies over the samples, as a share of it.
    unevenness: f64,
    /// How far the samples typically stray from the surface, as a share of the light: patchy
    /// light that evening out can't follow.
    patchiness: f64,
}

impl Lamp {
    /// From samples of the white: (scan pixel, levels). Specks, shadows and anything else that
    /// isn't the white are found by how far they stray from the light round them, so a lamp
    /// that fades a long way is still followed all the way.
    fn fit(samples: &[((f64, f64), [f64; 3])]) -> Option<Self> {
        const MIN_SAMPLES: usize = 12;
        if samples.len() < MIN_SAMPLES {
            return None;
        }
        let points: Vec<(f64, f64)> = samples.iter().map(|(p, _)| *p).collect();
        let frame = Frame::of(&points);
        let terms: Vec<Terms> = points.iter().map(|p| frame.terms(*p)).collect();
        let light: Vec<[f64; 3]> = samples.iter().map(|(_, v)| v.map(lin)).collect();
        let mut keep = vec![true; samples.len()];
        let mut surfaces = [Surface::default(); 3];
        let mut patchiness = 0.0;
        for round in 0..4 {
            let rows: Vec<Terms> = terms.iter().zip(&keep).filter(|(_, k)| **k).map(|(t, _)| *t).collect();
            if rows.len() < MIN_SAMPLES {
                return None;
            }
            for (c, s) in surfaces.iter_mut().enumerate() {
                let values: Vec<f64> = light.iter().zip(&keep).filter(|(_, k)| **k).map(|(v, _)| v.get(c).copied().unwrap_or(0.0)).collect();
                *s = Surface::fit(&rows, &values);
            }
            // Each sample's stray from the surfaces, as a share of the light there.
            let strays: Vec<f64> = terms
                .iter()
                .zip(&light)
                .map(|(t, v)| v.iter().sum::<f64>() / surfaces.iter().map(|s| s.at(t)).sum::<f64>().max(1e-6) - 1.0)
                .collect();
            let centre = median(strays.clone())?;
            let typical = 1.4826 * median(strays.iter().map(|r| (r - centre).abs()).collect())?;
            if round == 3 {
                patchiness = typical;
            } else {
                let limit = (3.0 * typical).max(0.02);
                keep = strays.iter().map(|r| (r - centre).abs() <= limit).collect();
            }
        }
        let kept: Vec<&Terms> = terms.iter().zip(&keep).filter(|(_, k)| **k).map(|(t, _)| t).collect();
        let mut mean = [0.0; 3];
        let mut range = [(0.0, 0.0); 3];
        let mut unevenness = 0.0f64;
        for ((m, r), s) in mean.iter_mut().zip(range.iter_mut()).zip(&surfaces) {
            let values: Vec<f64> = kept.iter().map(|t| s.at(t)).collect();
            *m = values.iter().sum::<f64>() / values.len().max(1) as f64;
            *r = values.iter().fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
            unevenness = unevenness.max((r.1 - r.0) / m.max(1e-6));
        }
        let mut white = [0.0; 3];
        for (c, w) in white.iter_mut().enumerate() {
            let values = light.iter().zip(&keep).filter(|(_, k)| **k).map(|(v, _)| v.get(c).copied().unwrap_or(0.0)).collect();
            *w = enc(median(values).unwrap_or(1.0));
        }
        Some(Self { frame, surfaces, mean, range, white, unevenness, patchiness })
    }

    /// Whether to even the light out by this: always when asked to even out any amount, and
    /// otherwise when it varies no more than a lamp's light does.
    fn usable(&self, any_amount: bool) -> bool {
        let lit = self.mean.iter().all(|m| *m > 0.05) && self.range.iter().all(|(lo, _)| *lo > 0.01);
        lit && (any_amount || self.unevenness <= MAX_UNEVENNESS)
    }

    /// Linear light at scan point `p`, per channel.
    fn light(&self, p: (f64, f64)) -> [f64; 3] {
        let t = self.frame.terms(p);
        let mut out = [0.0; 3];
        for ((o, s), (lo, hi)) in out.iter_mut().zip(&self.surfaces).zip(self.range) {
            let span = (hi - lo) / 2.0;
            *o = s.at(&t).clamp((lo - span).max(lo / 2.0), hi + span).max(1e-6);
        }
        out
    }

    /// A reading at scan point `p`, as it would be if the lamp gave the same light everywhere.
    fn even(&self, p: (f64, f64), v: [f64; 3]) -> [f64; 3] {
        let mut out = v;
        for ((o, l), m) in out.iter_mut().zip(self.light(p)).zip(self.mean) {
            *o = enc(lin(*o) * m / l);
        }
        out
    }
}

/// A scan, and the lamp's light across it when it's to be evened out.
struct Scan<'a> {
    img: &'a RgbImage,
    lamp: Option<Lamp>,
}

impl Scan<'_> {
    /// [`sample`], with the lamp taken out.
    fn read(&self, map: &Affine, r: &Rect, keep: f64) -> Option<[f64; 3]> {
        let v = sample(self.img, map, r, keep)?;
        Some(match &self.lamp {
            Some(l) => l.even(map.apply(r.x + r.w / 2.0, r.y + r.h / 2.0), v),
            None => v,
        })
    }
}

/// Points on the chart's page (mm) that are bare paper: clear of the cards, the marks and the
/// footer, and a little in from the paper's edge.
fn bare_paper(layout: &PageLayout) -> Vec<(f64, f64)> {
    let keep_out: Vec<Rect> =
        layout.slots.iter().map(|s| s.bleed.expanded(2.0)).chain(layout.marks.rects().iter().map(|r| r.expanded(2.0))).collect();
    let footer = layout.height - 10.0;
    let mut out = Vec::new();
    let mut y = 4.0;
    while y < footer {
        let mut x = 4.0;
        while x < layout.width - 4.0 {
            let r = Rect::new(x - 1.5, y - 1.5, 3.0, 3.0);
            if !keep_out.iter().any(|k| k.intersects(&r)) {
                out.push((x, y));
            }
            x += 4.0;
        }
        y += 4.0;
    }
    out
}

fn shifted(r: Rect, by: &Rect) -> Rect {
    Rect::new(r.x + by.x, r.y + by.y, r.w, r.h)
}

/// One square of a proxy: where it is (mm from the card's corner), the colour sent to the
/// printer, and the colour the scan saw.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub at: (f64, f64),
    pub source: [f64; 3],
    pub scan: [f64; 3],
}

/// What the scan of the chart showed, with the lamp taken out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartReading {
    /// The reference card's squares, in the order of [`patch_colours`].
    pub reference: Vec<[f64; 3]>,
    /// The check card's squares.
    pub check: Vec<[f64; 3]>,
    /// For each real card's proxy: its flat squares.
    pub proxies: Vec<Vec<Cell>>,
    /// For each proxy, the brightness of its picture on a coarse grid, to recognise the real
    /// card by.
    pub looks: Vec<Vec<f64>>,
    /// The bare paper under the scanner's lamp, as scanned (levels).
    pub paper: [f64; 3],
    /// How much the lamp's light varied over the paper, as a share of it.
    pub unevenness: f64,
    /// Whether the light was evened out.
    pub evened: bool,
    /// How far the light strayed from place to place beyond a smooth change across the glass,
    /// as a share of it: what evening out can't follow.
    pub patchiness: f64,
}

/// The coarse grid cards are recognised on: centres in mm from the card's corner.
fn look_points(w: f64, h: f64) -> Vec<(f64, f64)> {
    let (cols, rows) = (8, 11);
    let (x0, y0, x1, y1) = (5.0, 5.0, w - 5.0, h - 5.0);
    (0..rows)
        .flat_map(|r| (0..cols).map(move |c| (x0 + (x1 - x0) * (c as f64 + 0.5) / cols as f64, y0 + (y1 - y0) * (r as f64 + 0.5) / rows as f64)))
        .collect()
}

/// A card's image as sent to the printer, to measure from.
struct Source {
    img: RgbImage,
    bleed: f64,
}

impl Source {
    fn load(path: &Path, w: f64, h: f64, bleed: f64) -> Result<Self, String> {
        let src = images::load(path).map_err(|e| e.0)?;
        let full = images::prepare(&src, w, h, bleed);
        let (iw, ih) = (((w + 2.0 * bleed) * SOURCE_PX_PER_MM).round() as u32, ((h + 2.0 * bleed) * SOURCE_PX_PER_MM).round() as u32);
        let img = imageops::resize(&full, iw.max(1), ih.max(1), imageops::FilterType::Triangle);
        Ok(Self { img, bleed })
    }

    /// Mean and spread (the largest channel's standard deviation) over a square of side `size`
    /// mm centred on (u, v) mm from the card's corner.
    fn stats(&self, u: f64, v: f64, size: f64) -> Option<([f64; 3], f64)> {
        let half = size / 2.0 * SOURCE_PX_PER_MM;
        let (cx, cy) = ((u + self.bleed) * SOURCE_PX_PER_MM, (v + self.bleed) * SOURCE_PX_PER_MM);
        let (x0, x1) = ((cx - half).round().max(0.0) as u32, ((cx + half).round() as u32).min(self.img.width()));
        let (y0, y1) = ((cy - half).round().max(0.0) as u32, ((cy + half).round() as u32).min(self.img.height()));
        let (mut sum, mut sq, mut n) = ([0.0; 3], [0.0; 3], 0.0);
        for y in y0..y1 {
            for x in x0..x1 {
                let p = self.img.get_pixel_checked(x, y)?;
                for ((s, q), v) in sum.iter_mut().zip(sq.iter_mut()).zip(p.0) {
                    let v = f64::from(v);
                    *s += v;
                    *q += v * v;
                }
                n += 1.0;
            }
        }
        if n < 1.0 {
            return None;
        }
        let mean = sum.map(|s| s / n);
        let spread = sq.iter().zip(mean).map(|(q, m)| (q / n - m * m).max(0.0).sqrt()).fold(0.0, f64::max);
        Some((mean, spread))
    }

    /// Squares where the picture is flat enough that a fraction of a millimetre out of line
    /// doesn't change the colour: their centres and colours.
    fn flat_cells(&self, w: f64, h: f64) -> Vec<((f64, f64), [f64; 3])> {
        let mut out = Vec::new();
        let mut v = 4.0;
        while v <= h - 4.0 {
            let mut u = 4.0;
            while u <= w - 4.0 {
                if let (Some((mean, _)), Some((_, spread))) = (self.stats(u, v, CELL_MM), self.stats(u, v, 3.0 * CELL_MM))
                    && spread <= 8.0
                {
                    out.push(((u, v), mean));
                }
                u += CELL_MM;
            }
            v += CELL_MM;
        }
        out
    }

    fn look(&self, w: f64, h: f64) -> Vec<f64> {
        look_points(w, h).iter().map(|&(u, v)| self.stats(u, v, 3.0).map_or(0.0, |(m, _)| luma64(m))).collect()
    }
}

/// Read a scan of the chart printed as `record` says. The lamp's light is evened out when it
/// varies no more than [`MAX_UNEVENNESS`], or by any amount with `even_any`.
pub fn read_chart(img: &RgbImage, record: &ChartRecord, even_any: bool) -> Result<ChartReading, String> {
    let layout = record.page()?;
    let map = find_marks(&Small::of(img), &layout)?;
    // The lamp, from the bare paper.
    let paper_samples: Vec<((f64, f64), [f64; 3])> = bare_paper(&layout)
        .into_iter()
        .filter_map(|(x, y)| sample(img, &map, &Rect::new(x - 1.5, y - 1.5, 3.0, 3.0), 0.8).map(|v| (map.apply(x, y), v)))
        .collect();
    let Some(lamp) = Lamp::fit(&paper_samples) else {
        return Err("Couldn't see enough bare paper round the chart's cards. Scan the whole sheet.".into());
    };
    let evened = lamp.usable(even_any);
    let scan = Scan { img, lamp: evened.then_some(lamp) };
    let (w, h) = (layout.card.width, layout.card.height);
    let trim = |slot: usize| layout.slots.get(slot).map(|s| s.trim).ok_or_else(|| "The chart's layout changed.".to_owned());
    let squares = |slot: usize| -> Result<Vec<[f64; 3]>, String> {
        let t = trim(slot)?;
        (0..PATCHES)
            .map(|i| scan.read(&map, &shifted(patch_rect(w, h, i), &t), 0.5).ok_or_else(|| "Part of the chart is missing from the scan.".to_owned()))
            .collect()
    };
    let reference = squares(0)?;
    // The frame round the reference card must be dark and its first square (bare paper) light,
    // or the marks found belong to something else.
    let t0 = trim(0)?;
    let frame = scan.read(&map, &Rect::new(t0.x + 0.8, t0.y + 20.0, 1.4, 40.0), 0.8).unwrap_or([255.0; 3]);
    let paper = reference.first().copied().unwrap_or([0.0; 3]);
    if frame.iter().sum::<f64>() * 2.0 > paper.iter().sum::<f64>() {
        return Err("Found registration marks, but not the colour chart's cards. Is this a scan of the colour chart?".into());
    }
    let check = squares(1)?;
    let mut proxies = Vec::new();
    let mut looks = Vec::new();
    for (k, card) in record.cards.iter().enumerate() {
        let t = trim(2 + k)?;
        let src = Source::load(&card.image, w, h, layout.bleed).map_err(|e| format!("Couldn't use the image of {}: {e}", card.name))?;
        let cells = src
            .flat_cells(w, h)
            .into_iter()
            .filter_map(|((u, v), source)| {
                let r = Rect::new(t.x + u - CELL_MM / 2.0, t.y + v - CELL_MM / 2.0, CELL_MM, CELL_MM);
                scan.read(&map, &r, 0.7).map(|scan| Cell { at: (u, v), source, scan })
            })
            .collect();
        proxies.push(cells);
        looks.push(src.look(w, h));
    }
    Ok(ChartReading { reference, check, proxies, looks, paper: lamp.white, unevenness: lamp.unevenness, evened, patchiness: lamp.patchiness })
}

/// A rectangle found in a scan: its centre, half-sizes and the unit vector along its length,
/// in full-size scan pixels.
#[derive(Clone, Copy, Debug)]
struct Found {
    centre: (f64, f64),
    half_short: f64,
    half_long: f64,
    long: (f64, f64),
}

impl Found {
    /// The map from card millimetres to scan pixels, one way up or the other.
    fn map(&self, w: f64, h: f64, flipped: bool) -> Option<Affine> {
        let long = if flipped { (-self.long.0, -self.long.1) } else { self.long };
        // Across the card, the way the page's x runs when `long` is its y.
        let across = (long.1, -long.0);
        let corner = (
            self.centre.0 - across.0 * self.half_short - long.0 * self.half_long,
            self.centre.1 - across.1 * self.half_short - long.1 * self.half_long,
        );
        let along = |v: (f64, f64), d: f64| (corner.0 + v.0 * d, corner.1 + v.1 * d);
        Affine::through([(0.0, 0.0), (w, 0.0), (0.0, h)], [corner, along(across, 2.0 * self.half_short), along(long, 2.0 * self.half_long)])
    }

    fn aspect(&self) -> f64 {
        self.half_long / self.half_short.max(1e-9)
    }

    /// Whether a point is on the card or within `margin` pixels of it.
    fn covers(&self, p: (f64, f64), margin: f64) -> bool {
        let d = sub(p, self.centre);
        let along = d.0 * self.long.0 + d.1 * self.long.1;
        let across = d.0 * self.long.1 - d.1 * self.long.0;
        along.abs() <= self.half_long + margin && across.abs() <= self.half_short + margin
    }
}

/// The convex hull of points, counter-clockwise (monotone chain).
fn hull(mut pts: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    pts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0);
    let chain = |points: &mut dyn Iterator<Item = &(f64, f64)>| {
        let mut out: Vec<(f64, f64)> = Vec::new();
        for p in points {
            while let [.., o, a] = out.as_slice()
                && cross(*o, *a, *p) <= 0.0
            {
                out.pop();
            }
            out.push(*p);
        }
        out.pop();
        out
    };
    let mut lower = chain(&mut pts.iter());
    lower.extend(chain(&mut pts.iter().rev()));
    lower
}

/// The smallest rectangle round a convex hull: one of its sides lies along a hull edge.
fn min_rect(h: &[(f64, f64)]) -> Option<Found> {
    let mut best: Option<(f64, Found)> = None;
    for (i, a) in h.iter().enumerate() {
        let b = h.get((i + 1) % h.len())?;
        let l = len(sub(*b, *a));
        if l < 1e-9 {
            continue;
        }
        let ux = ((b.0 - a.0) / l, (b.1 - a.1) / l);
        let uy = (-ux.1, ux.0);
        let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
        for p in h {
            let (x, y) = (p.0 * ux.0 + p.1 * ux.1, p.0 * uy.0 + p.1 * uy.1);
            lo = (lo.0.min(x), lo.1.min(y));
            hi = (hi.0.max(x), hi.1.max(y));
        }
        let area = (hi.0 - lo.0) * (hi.1 - lo.1);
        let (cx, cy) = ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0);
        let centre = (cx * ux.0 + cy * uy.0, cx * ux.1 + cy * uy.1);
        let (hx, hy) = ((hi.0 - lo.0) / 2.0, (hi.1 - lo.1) / 2.0);
        let found = if hx >= hy {
            Found { centre, half_short: hy, half_long: hx, long: ux }
        } else {
            Found { centre, half_short: hx, half_long: hy, long: uy }
        };
        if best.as_ref().is_none_or(|(a, _)| area < *a) {
            best = Some((area, found));
        }
    }
    best.map(|(_, f)| f)
}

/// Card-shaped things on a scan of cards laid on the glass (anything that stands out from the
/// lid's white, roughly card-shaped), and the lamp's light on the lid round them.
fn find_cards(img: &RgbImage, w_mm: f64, h_mm: f64) -> (Vec<Found>, Option<Lamp>) {
    let small = Small::of(img);
    let (w, h) = (small.w, small.h);
    // The lid shows round the edge of the scan. Its light, carried across the glass, is what
    // anything on the glass stands out from, however unevenly the lamp lights it.
    let mut edge: Vec<((f64, f64), [f64; 3])> = Vec::new();
    for (i, p) in small.px.iter().enumerate().step_by(2) {
        let (x, y) = (i % w, i / w);
        if x < 2 || y < 2 || x + 2 >= w || y + 2 >= h {
            edge.push(((x as f64, y as f64), p.map(f64::from)));
        }
    }
    let lid_light = Lamp::fit(&edge);
    let lid_flat = {
        let mut e: Vec<f64> = edge.iter().map(|(_, v)| v.iter().sum::<f64>() / 3.0).collect();
        e.sort_by(f64::total_cmp);
        e.get(e.len() / 2).copied().unwrap_or(255.0)
    };
    let raw: Vec<bool> = small
        .px
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let lid = lid_light.map_or([lid_flat; 3], |l| l.light(((i % w) as f64, (i / w) as f64)).map(enc));
            p.iter().zip(lid).any(|(v, l)| (f64::from(*v) - l).abs() > 40.0)
        })
        .collect();
    // Join pixels a step apart, so a card's frame holds together.
    let mask: Vec<bool> = (0..raw.len())
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let at = |j: usize| raw.get(j).copied().unwrap_or(false);
            at(i) || (x > 0 && at(i - 1)) || (x + 1 < w && at(i + 1)) || (y > 0 && at(i - w)) || (y + 1 < h && at(i + w))
        })
        .collect();
    let (labels, all) = blobs(&mask, w, h);
    let min_area = w * h / 250;
    let aspect = h_mm.max(w_mm) / h_mm.min(w_mm).max(1e-9);
    let mut out = Vec::new();
    for b in all.iter().filter(|b| b.area >= min_area) {
        // The leftmost and rightmost pixels of each row are enough for the hull.
        let mut pts = Vec::new();
        for y in b.y0..=b.y1 {
            let mut row = (b.x0..=b.x1).filter(|x| labels.get(y * w + x).copied() == Some(b.label));
            if let Some(first) = row.next() {
                let last = row.next_back().unwrap_or(first);
                pts.push((first as f64, y as f64));
                pts.push((last as f64, y as f64));
            }
        }
        let Some(mut f) = min_rect(&hull(pts)) else { continue };
        let k = small.factor as f64;
        // Back to full size, less the step the mask was grown by.
        f.centre = small.full(f.centre.0, f.centre.1);
        f.half_short = (f.half_short - 0.5) * k;
        f.half_long = (f.half_long - 0.5) * k;
        if (f.aspect() / aspect - 1.0).abs() <= 0.07 {
            out.push(f);
        }
    }
    // The lid, well clear of the cards and of the glass's edges.
    let px_per_mm = out.first().map_or(1.0, |f| 2.0 * f.half_long / h_mm.max(w_mm));
    let step = (w.max(h) / 60).max(1);
    let mut samples = Vec::new();
    for y in (h / 30..h - h / 30).step_by(step) {
        for x in (w / 30..w - w / 30).step_by(step) {
            let p = small.full(x as f64, y as f64);
            if raw.get(y * w + x).copied().unwrap_or(true) || out.iter().any(|f| f.covers(p, 6.0 * px_per_mm)) {
                continue;
            }
            if let Some(v) = small.px.get(y * w + x) {
                samples.push((p, v.map(f64::from)));
            }
        }
    }
    (out, Lamp::fit(&samples))
}

/// Pearson correlation.
fn correlation(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len()) as f64;
    if n < 2.0 {
        return 0.0;
    }
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        ab += (x - ma) * (y - mb);
        aa += (x - ma) * (x - ma);
        bb += (y - mb) * (y - mb);
    }
    if aa <= 0.0 || bb <= 0.0 { 0.0 } else { ab / (aa * bb).sqrt() }
}

/// A rising curve through points, straight between them, carried on at 45° past the ends.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mono {
    xs: Vec<f64>,
    ys: Vec<f64>,
}

impl Mono {
    /// The best rising fit to (x, y) points (pool adjacent violators), points with the same x
    /// averaged.
    pub fn fit(mut pairs: Vec<(f64, f64)>) -> Self {
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Same x: one point, their average.
        let mut points: Vec<(f64, f64, f64)> = Vec::new();
        for (x, y) in pairs {
            match points.last_mut() {
                Some((sx, sy, n)) if (*sx / *n - x).abs() < 1e-9 => {
                    *sx += x;
                    *sy += y;
                    *n += 1.0;
                }
                _ => points.push((x, y, 1.0)),
            }
        }
        // Blocks of (sum y, count, xs), merged while they would fall.
        let mut blocks: Vec<(f64, f64, Vec<f64>)> = Vec::new();
        for (sx, sy, n) in points {
            blocks.push((sy, n, vec![sx / n]));
            while let [.., (ay, an, _), (by, bn, _)] = blocks.as_slice()
                && ay / an > by / bn
            {
                let Some((by, bn, bx)) = blocks.pop() else { break };
                if let Some(a) = blocks.last_mut() {
                    a.0 += by;
                    a.1 += bn;
                    a.2.extend(bx);
                }
            }
        }
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        for (sy, n, bx) in blocks {
            for x in bx {
                xs.push(x);
                ys.push(sy / n);
            }
        }
        Self { xs, ys }
    }

    pub fn eval(&self, x: f64) -> f64 {
        let n = self.xs.len();
        let at = |v: &[f64], i: usize| v.get(i).copied().unwrap_or(0.0);
        if n == 0 {
            return x;
        }
        if x <= at(&self.xs, 0) {
            return at(&self.ys, 0) + (x - at(&self.xs, 0));
        }
        if x >= at(&self.xs, n - 1) {
            return at(&self.ys, n - 1) + (x - at(&self.xs, n - 1));
        }
        let i = self.xs.partition_point(|v| *v <= x).clamp(1, n - 1);
        let (x0, x1, y0, y1) = (at(&self.xs, i - 1), at(&self.xs, i), at(&self.ys, i - 1), at(&self.ys, i));
        y0 + (y1 - y0) * (x - x0) / (x1 - x0).max(1e-9)
    }

    /// The x that gives `y`, inside the fitted range: the middle of any flat stretch.
    pub fn invert(&self, y: f64) -> f64 {
        let n = self.xs.len();
        let at = |v: &[f64], i: usize| v.get(i).copied().unwrap_or(0.0);
        if n == 0 {
            return y;
        }
        if y <= at(&self.ys, 0) {
            return at(&self.xs, 0);
        }
        if y >= at(&self.ys, n - 1) {
            return at(&self.xs, n - 1);
        }
        let lo = self.ys.partition_point(|v| *v < y);
        let hi = self.ys.partition_point(|v| *v <= y);
        if hi > lo {
            // Exactly on one or more points.
            return (at(&self.xs, lo) + at(&self.xs, hi - 1)) / 2.0;
        }
        let i = lo.clamp(1, n - 1);
        let (x0, x1, y0, y1) = (at(&self.xs, i - 1), at(&self.xs, i), at(&self.ys, i - 1), at(&self.ys, i));
        x0 + (x1 - x0) * (y - y0) / (y1 - y0).max(1e-12)
    }
}

/// What the scan of real cards beside the reference card showed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardsReading {
    /// For each proxy on the chart: the real card's colour in each of the proxy's squares,
    /// already brought into line with the chart's scan. None if it wasn't on the glass.
    pub cards: Vec<Option<Vec<[f64; 3]>>>,
    /// Cards on the glass that matched none of the chart's proxies.
    pub unmatched: usize,
    /// The most the two scans differed by, in levels, before the reference card evened it out.
    pub drift: f64,
    /// Whether the lid was too uneven to take the lamp out by.
    pub uneven_lid: bool,
    /// How much the lamp's light varied over the lid, as a share of it, when it was evened out.
    pub lid_unevenness: Option<f64>,
}

/// Read a scan of real cards with the reference card cut from the chart beside them, evening
/// out the lamp's light as [`read_chart`] does.
pub fn read_cards(img: &RgbImage, record: &ChartRecord, chart: &ChartReading, even_any: bool) -> Result<CardsReading, String> {
    let layout = record.page()?;
    let (w, h) = (layout.card.width, layout.card.height);
    let (found, lamp) = find_cards(img, w, h);
    let lamp = lamp.filter(|l| l.mean.iter().all(|m| *m > 0.05));
    let uneven_lid = lamp.is_some_and(|l| !l.usable(even_any));
    let lamp = lamp.filter(|l| l.usable(even_any));
    let lid_unevenness = lamp.map(|l| l.unevenness);
    let scan = Scan { img, lamp };
    // The reference card: its squares line up with the chart scan's.
    let flat = |v: &[[f64; 3]]| v.iter().flatten().copied().collect::<Vec<f64>>();
    let want = flat(&chart.reference);
    let squares = |map: &Affine| -> Option<Vec<[f64; 3]>> { (0..PATCHES).map(|i| scan.read(map, &patch_rect(w, h, i), 0.5)).collect() };
    let mut reference: Option<(f64, usize, Vec<[f64; 3]>)> = None;
    for (i, f) in found.iter().enumerate() {
        for flipped in [false, true] {
            let Some(got) = f.map(w, h, flipped).and_then(|m| squares(&m)) else { continue };
            let r = correlation(&flat(&got), &want);
            if r > 0.9 && reference.as_ref().is_none_or(|(best, _, _)| r > *best) {
                reference = Some((r, i, got));
            }
        }
    }
    let Some((_, ref_index, ref_squares)) = reference else {
        return Err("Couldn't find the reference card on the second scan. It's the card of coloured squares, cut from the chart: put it on the glass with the real cards, a little apart.".into());
    };
    // Per channel, from what the second scan saw to what the first saw.
    let mut maps: [Mono; 3] = Default::default();
    let mut drift: f64 = 0.0;
    for (c, map) in maps.iter_mut().enumerate() {
        let pairs: Vec<(f64, f64)> =
            ref_squares.iter().zip(&chart.reference).map(|(a, b)| (a.get(c).copied().unwrap_or(0.0), b.get(c).copied().unwrap_or(0.0))).collect();
        *map = Mono::fit(pairs);
        for v in (0..=255).step_by(5) {
            let v = f64::from(v);
            drift = drift.max((map.eval(v) - v).abs());
        }
    }
    let ref_long = found.get(ref_index).map_or(1.0, |f| f.half_long);
    let look_at = look_points(w, h);
    let mut cards: Vec<Option<(f64, Vec<[f64; 3]>)>> = vec![None; chart.proxies.len()];
    let mut unmatched = 0;
    for (i, f) in found.iter().enumerate() {
        if i == ref_index || (f.half_long / ref_long - 1.0).abs() > 0.06 {
            continue;
        }
        // Which proxy it is, and which way up: (correlation, proxy, map) for each.
        let mut tries: Vec<(f64, usize, Affine)> = Vec::new();
        for flipped in [false, true] {
            let Some(map) = f.map(w, h, flipped) else { continue };
            let look: Vec<f64> =
                look_at.iter().map(|&(u, v)| scan.read(&map, &Rect::new(u - 1.5, v - 1.5, 3.0, 3.0), 0.8).map_or(0.0, luma64)).collect();
            for (k, l) in chart.looks.iter().enumerate() {
                tries.push((correlation(&look, l), k, map));
            }
        }
        tries.sort_by(|a, b| b.0.total_cmp(&a.0));
        let Some(&(r, k, map)) = tries.first() else { continue };
        let runner_up = tries.iter().find(|t| t.1 != k).map_or(0.0, |t| t.0);
        if r < 0.7 || r - runner_up < 0.1 {
            unmatched += 1;
            continue;
        }
        let Some(cells) = chart.proxies.get(k) else { continue };
        let seen: Option<Vec<[f64; 3]>> = cells
            .iter()
            .map(|c| {
                let rect = Rect::new(c.at.0 - CELL_MM / 2.0, c.at.1 - CELL_MM / 2.0, CELL_MM, CELL_MM);
                scan.read(&map, &rect, 0.7).map(|p| {
                    let mut out = [0.0; 3];
                    for ((o, v), m) in out.iter_mut().zip(p).zip(&maps) {
                        *o = m.eval(v).max(0.0);
                    }
                    out
                })
            })
            .collect();
        let Some(seen) = seen else { continue };
        if let Some(slot) = cards.get_mut(k)
            && slot.as_ref().is_none_or(|(old, _)| r > *old)
        {
            *slot = Some((r, seen));
        }
    }
    Ok(CardsReading { cards: cards.into_iter().map(|c| c.map(|(_, v)| v)).collect(), unmatched, drift, uneven_lid, lid_unevenness })
}

/// sRGB levels (0 to 255) to light (0 to 1), and back. Light past the paper's white (after
/// the lamp is evened out) carries on along the same curve.
fn lin(v: f64) -> f64 {
    let v = (v / 255.0).max(0.0);
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn enc(l: f64) -> f64 {
    let l = l.max(0.0);
    255.0 * if l <= 0.003_130_8 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 }
}

/// Perceived lightness, 0 (black) to 100 (white), of a relative luminance.
fn lightness(y: f64) -> f64 {
    let y = y.clamp(0.0, 1.0);
    if y > 0.008_856 { 116.0 * y.cbrt() - 16.0 } else { 903.3 * y }
}

/// How far a colour is from grey, in levels.
fn chroma(v: [f64; 3]) -> f64 {
    let [r, g, b] = v;
    let grey = luma64(v);
    ((r - grey).powi(2) + (g - grey).powi(2) + (b - grey).powi(2)).sqrt()
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied()
}

/// What `adjust` sends the printer for a colour.
fn sent(adjust: &ColorAdjust, rgb: [u8; 3]) -> [f64; 3] {
    let mut img = RgbImage::from_pixel(1, 1, Rgb(rgb));
    adjust.apply(&mut img);
    img.get_pixel_checked(0, 0).map_or([0.0; 3], |p| p.0.map(f64::from))
}

/// What the last colour measurement on a paper found: how the paper looked under the
/// scanner's lamp, and what was wrong before correcting.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaperReading {
    /// When it was measured: seconds since 1970.
    pub at: u64,
    /// The bare paper under the scanner's lamp, red, green and blue (0 to 255).
    pub white: [f64; 3],
    /// How much the lamp's light varied over the paper, as a share of it (0.02 for 2%).
    pub unevenness: f64,
    /// How many real cards the proxies were matched to.
    pub cards: usize,
    /// What was found, in plain words.
    pub report: Vec<String>,
}

/// The measured colour settings, and what was found.
#[derive(Clone, Debug, PartialEq)]
pub struct Measurement {
    pub color: ColorAdjust,
    pub reading: PaperReading,
}

/// What the printer does to each channel on this paper: light out (relative to the paper,
/// with the lamp taken out) for each level in.
struct Printer {
    response: [Mono; 3],
}

impl Printer {
    fn black(&self, c: usize) -> f64 {
        self.response.get(c).map_or(0.0, |m| m.eval(0.0))
    }

    fn white(&self, c: usize) -> f64 {
        self.response.get(c).map_or(1.0, |m| m.eval(255.0))
    }

    /// What the scan would see for levels sent, if the channels didn't affect each other.
    fn predict(&self, sent: [f64; 3]) -> [f64; 3] {
        let mut out = [0.0; 3];
        for ((o, s), m) in out.iter_mut().zip(sent).zip(&self.response) {
            *o = enc(m.eval(s.clamp(0.0, 255.0)));
        }
        out
    }

    /// The level to send for light `y` in channel `c`.
    fn needed(&self, c: usize, y: f64) -> f64 {
        self.response.get(c).map_or(0.0, |m| m.invert(y)).clamp(0.0, 255.0)
    }

    /// Light wanted for level `u`: the same share of the way from the ink's black to the
    /// paper's white as `u` is in sRGB. Being relative to the paper is what takes the lamp's
    /// colour, and the paper's tint, out.
    fn wanted(&self, c: usize, u: f64) -> f64 {
        let (k, w) = (self.black(c), self.white(c));
        k + (w - k) * lin(u)
    }

    /// Each channel's share of the way from the ink's black to the paper's white.
    fn relative(&self, light: [f64; 3]) -> [f64; 3] {
        let mut rel = [0.0; 3];
        for (c, (r, l)) in rel.iter_mut().zip(light).enumerate() {
            *r = (l - self.black(c)) / (self.white(c) - self.black(c)).max(1e-6);
        }
        rel
    }

    /// Lightness (0 to 100) of measured light, relative to the paper and ink.
    fn relative_lightness(&self, light: [f64; 3]) -> f64 {
        let [r, g, b] = self.relative(light);
        lightness(0.2126 * r + 0.7152 * g + 0.0722 * b)
    }

    /// How far a grey leans from neutral, per channel.
    fn lean(&self, light: [f64; 3]) -> [f64; 3] {
        let rel = self.relative(light);
        let mean = rel.iter().sum::<f64>() / 3.0;
        rel.map(|r| r - mean)
    }
}

/// "slightly yellow": the colour a lean points to.
fn lean_words(d: [f64; 3]) -> Option<String> {
    let size = d.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    if size < 0.015 {
        return None;
    }
    const DIRECTIONS: [(&str, [f64; 3]); 6] = [
        ("red", [1.0, -0.5, -0.5]),
        ("green", [-0.5, 1.0, -0.5]),
        ("blue", [-0.5, -0.5, 1.0]),
        ("cyan", [-1.0, 0.5, 0.5]),
        ("magenta", [0.5, -1.0, 0.5]),
        ("yellow", [0.5, 0.5, -1.0]),
    ];
    let dot = |a: [f64; 3]| a.iter().zip(d).map(|(x, y)| x * y).sum::<f64>();
    let (name, _) = DIRECTIONS.iter().max_by(|a, b| dot(a.1).total_cmp(&dot(b.1)))?;
    Some(if size < 0.04 { format!("slightly {name}") } else { (*name).to_owned() })
}

/// Light measured for each grey step of the reference and check cards, with the levels sent.
fn grey_samples(record: &ChartRecord, chart: &ChartReading) -> [Vec<(f64, f64)>; 3] {
    let mut out: [Vec<(f64, f64)>; 3] = Default::default();
    for (i, colour) in patch_colours().iter().take(GREY_STEPS).enumerate() {
        let sources = [(colour.map(f64::from), chart.reference.get(i)), (sent(&record.check, *colour), chart.check.get(i))];
        for (levels, seen) in sources {
            let Some(seen) = seen else { continue };
            for ((o, l), s) in out.iter_mut().zip(levels).zip(seen) {
                o.push((l, lin(*s)));
            }
        }
    }
    out
}

fn through(table: &[f64; 256], v: f64) -> f64 {
    table.get(v.round().clamp(0.0, 255.0) as usize).copied().unwrap_or(v)
}

fn lightness_of(v: &[f64; 3]) -> f64 {
    let [r, g, b] = v.map(lin);
    lightness(0.2126 * r + 0.7152 * g + 0.0722 * b)
}

/// "12% less vivid", "about as vivid".
fn ratio_words(r: f64, what: &str) -> String {
    if r < 0.95 {
        format!("{:.0}% less {what}", (1.0 - r) * 100.0)
    } else if r > 1.05 {
        format!("{:.0}% more {what}", (r - 1.0) * 100.0)
    } else {
        format!("about as {what}")
    }
}

/// Work out the colour settings from the readings. `previous` is the paper's last reading, to
/// say if the paper looks different to the scanner now; `now` is the time, in seconds since
/// 1970.
pub fn fit(
    record: &ChartRecord,
    chart: &ChartReading,
    cards: Option<&CardsReading>,
    previous: Option<&PaperReading>,
    now: u64,
) -> Result<Measurement, String> {
    let printer = Printer { response: grey_samples(record, chart).map(Mono::fit) };
    if (0..3).any(|c| printer.white(c) - printer.black(c) < 0.15) {
        return Err(
            "The grey squares on the scan hardly change from white to black. Turn off the scanner's automatic adjustments and scan again.".into()
        );
    }
    let mut report = Vec::new();
    // The paper under the lamp.
    let [r, g, b] = chart.paper.map(f64::round);
    report.push(format!(
        "Under the scanner's lamp the bare paper read {r}, {g}, {b} (red, green, blue). Everything else was measured relative to it, so the lamp's light and the paper's own tint drop out."
    ));
    if chart.paper.iter().any(|v| *v >= 252.0) {
        report.push("The paper read at the very top of the scale, so the scanner may be brightening its scans. Turn off its automatic adjustments, or scan from MagicCraft, which turns them off.".into());
    }
    let pct = chart.unevenness * 100.0;
    if !chart.evened {
        report.push(format!(
            "The light across the paper varied by {pct:.0}%, more than a lamp usually does, so it was left alone. Check the lid was closed and the sheet lay flat, or choose to even out any amount."
        ));
    } else if chart.unevenness > MAX_UNEVENNESS {
        report.push(format!(
            "The light across the paper varied by {pct:.0}%, more than a lamp usually does, and was evened out. If the lid was open or the sheet wasn't flat, scanning again will measure better."
        ));
    } else if chart.unevenness >= 0.02 {
        report.push(format!("The lamp's light varied by {pct:.0}% across the glass, and was evened out."));
    }
    if chart.evened && chart.patchiness > 0.015 {
        report.push(format!(
            "The light was patchy too, by about {:.0}% from place to place, which evening out can't follow. A sheet that doesn't lie flat on the glass does this.",
            chart.patchiness * 100.0
        ));
    }
    if let Some(p) = previous {
        let change = p.white.iter().zip(chart.paper).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        if change >= 6.0 {
            report.push(format!(
                "The paper read up to {change:.0} levels different from last time. If the scanner's settings or the paper changed, that's why; the measurement allows for it either way."
            ));
        }
    }

    // How the chart printed before any correction.
    let mid_step = GREY_STEPS / 2;
    let wanted_mid = lightness(lin(f64::from(grey_level(mid_step))));
    if let Some(seen) = chart.reference.get(mid_step) {
        let got = printer.relative_lightness(seen.map(lin));
        report.push(if got < wanted_mid - 2.5 {
            format!("Midtones printed too dark: mid grey came out at {got:.0} on a 0 to 100 scale, where {wanted_mid:.0} was wanted.")
        } else if got > wanted_mid + 2.5 {
            format!("Midtones printed too light: mid grey came out at {got:.0} on a 0 to 100 scale, where {wanted_mid:.0} was wanted.")
        } else {
            "Midtones printed about right.".into()
        });
    }
    let lean_of = |squares: &[[f64; 3]]| {
        let mut sum = [0.0; 3];
        let mut n = 0.0;
        for (i, seen) in squares.iter().enumerate().take(GREY_STEPS) {
            if !(40..=215).contains(&grey_level(i)) {
                continue;
            }
            for (s, d) in sum.iter_mut().zip(printer.lean(seen.map(lin))) {
                *s += d;
            }
            n += 1.0;
        }
        sum.map(|s| s / f64::max(n, 1.0))
    };
    report.push(match lean_words(lean_of(&chart.reference)) {
        Some(w) => format!("Greys leaned {w}, next to the paper's white."),
        None => "Greys printed neutral, next to the paper's white.".into(),
    });

    // The curves that would make greys come out as wanted.
    let mut tables = [[0.0f64; 256]; 3];
    for (c, t) in tables.iter_mut().enumerate() {
        for (u, out) in t.iter_mut().enumerate() {
            *out = printer.needed(c, printer.wanted(c, u as f64));
        }
    }

    // How much colour the printer loses on top of what each channel does alone.
    let mut loss = Vec::new();
    for (i, colour) in patch_colours().iter().enumerate().skip(GREY_STEPS) {
        for (levels, seen) in [(colour.map(f64::from), chart.reference.get(i)), (sent(&record.check, *colour), chart.check.get(i))] {
            let Some(seen) = seen else { continue };
            let model = printer.predict(levels);
            if chroma(model) >= 12.0 {
                loss.push(chroma(*seen) / chroma(model));
            }
        }
    }
    for cell in chart.proxies.iter().flatten() {
        let model = printer.predict(cell.source);
        if chroma(model) >= 12.0 {
            loss.push(chroma(cell.scan) / chroma(model));
        }
    }
    let loss = median(loss).unwrap_or(1.0).clamp(0.3, 2.0);
    report.push(if (0.95..=1.05).contains(&loss) {
        "Colours printed about as vivid as they should.".into()
    } else {
        format!("Colours printed {} than they should.", ratio_words(loss, "vivid"))
    });

    // With real cards: aim for them rather than for the ideal.
    let mut target_vivid = 1.0;
    let mut matched = 0;
    if let Some(cards) = cards {
        let pairs: Vec<(&Cell, &[f64; 3])> =
            chart.proxies.iter().zip(&cards.cards).filter_map(|(cells, real)| real.as_ref().map(|r| cells.iter().zip(r))).flatten().collect();
        matched = cards.cards.iter().filter(|c| c.is_some()).count();
        if cards.uneven_lid {
            report.push("The scanner's lid wasn't evenly white round the cards, so the lamp wasn't evened out on the second scan.".into());
        } else if let Some(u) = cards.lid_unevenness.filter(|u| *u > MAX_UNEVENNESS) {
            report.push(format!("The light on the lid round the cards varied by {:.0}%, and was evened out.", u * 100.0));
        }
        if matched == 0 {
            report.push("None of the real cards matched the chart's proxies, so they were left out. Check they're the same printings.".into());
        } else {
            let names = if matched == 1 { "1 real card".to_owned() } else { format!("{matched} real cards") };
            if cards.drift >= 3.0 {
                report.push(format!("The two scans differed by up to {:.0} levels; the reference card evened that out.", cards.drift));
            }
            // How the proxies compared with the real cards before correcting.
            let darker = pairs.iter().map(|(cell, real)| lightness_of(real) - lightness_of(&cell.scan)).sum::<f64>() / pairs.len().max(1) as f64;
            let vivid = median(pairs.iter().filter(|(_, r)| chroma(**r) >= 10.0).map(|(cell, real)| chroma(cell.scan) / chroma(**real)).collect())
                .unwrap_or(1.0);
            let tone = if darker > 2.5 {
                format!("darker by about {darker:.0} on the 0 to 100 scale")
            } else if darker < -2.5 {
                format!("lighter by about {:.0} on the 0 to 100 scale", -darker)
            } else {
                "about as light".to_owned()
            };
            report.push(format!("Next to {names}, the proxies printed {tone}, and {}.", ratio_words(vivid, "vivid")));
            // Per channel, how far the real cards want each level moved from the ideal curve.
            for (c, table) in tables.iter_mut().enumerate() {
                let mut bins: Vec<Vec<f64>> = vec![Vec::new(); 16];
                for (cell, real) in &pairs {
                    let (Some(s), Some(r)) = (cell.source.get(c), real.get(c)) else { continue };
                    let want = printer.needed(c, lin(*r).clamp(printer.black(c), printer.white(c)));
                    if let Some(b) = bins.get_mut((s / 16.0) as usize) {
                        b.push(want - through(table, *s));
                    }
                }
                // Points (level, shift): black and white stay put; bins need enough squares.
                let mut points = vec![(0.0, 0.0)];
                for (i, b) in bins.into_iter().enumerate() {
                    if b.len() >= 12
                        && let Some(m) = median(b)
                    {
                        points.push((i as f64 * 16.0 + 8.0, m));
                    }
                }
                points.push((255.0, 0.0));
                // Smooth neighbouring shifts a little.
                let smooth: Vec<(f64, f64)> = points
                    .iter()
                    .enumerate()
                    .map(|(i, &(x, y))| {
                        if i == 0 || i + 1 == points.len() {
                            return (x, y);
                        }
                        let prev = points.get(i - 1).map_or(y, |p| p.1);
                        let next = points.get(i + 1).map_or(y, |p| p.1);
                        (x, 0.25 * prev + 0.5 * y + 0.25 * next)
                    })
                    .collect();
                let (xs, ys): (Vec<f64>, Vec<f64>) = smooth.into_iter().unzip();
                for (u, out) in table.iter_mut().enumerate() {
                    *out += images::monotone_cubic(&xs, &ys, u as f64);
                }
            }
            // Then how vivid the real cards are, next to what those curves would print.
            let vivid_target = median(
                pairs
                    .iter()
                    .filter_map(|(cell, real)| {
                        let mut s = [0.0; 3];
                        for ((o, v), t) in s.iter_mut().zip(cell.source).zip(&tables) {
                            *o = through(t, v);
                        }
                        let model = printer.predict(s);
                        (chroma(model) >= 12.0 && chroma(**real) >= 8.0).then(|| chroma(**real) / chroma(model))
                    })
                    .collect(),
            );
            target_vivid = vivid_target.unwrap_or(1.0).clamp(0.5, 2.0);
        }
        if cards.unmatched > 0 {
            report.push(if cards.unmatched == 1 {
                "1 card on the glass didn't match any of the chart's proxies: it may be a different printing.".into()
            } else {
                format!("{} cards on the glass didn't match any of the chart's proxies: they may be different printings.", cards.unmatched)
            });
        }
    }

    // Keep every curve rising, inside 0 to 255.
    for t in &mut tables {
        let mut floor = 0.0f64;
        for v in t.iter_mut() {
            *v = v.clamp(0.0, 255.0).max(floor);
            floor = *v;
        }
    }
    let limit = f64::from(ColorAdjust::LIMIT);
    let saturation = ((target_vivid / loss - 1.0) * 100.0).round().clamp(-limit, limit) as i32;

    // How the check card, printed with the paper's settings then, came out.
    if !record.check.is_identity()
        && let Some(seen) = chart.check.get(mid_step)
    {
        let got = printer.relative_lightness(seen.map(lin));
        let lean = lean_words(lean_of(&chart.check)).map_or("were neutral".to_owned(), |w| format!("leaned {w}"));
        report.push(format!("With the paper's colour settings then, mid grey came out at {got:.0} (wanted {wanted_mid:.0}) and greys {lean}."));
    }
    let color = ColorAdjust { measured: Some(Measured::from_tables(&tables, saturation)), ..ColorAdjust::default() };
    // The middle grey, through the new settings, as a check on the whole thing.
    let predicted = printer.relative_lightness(printer.predict(sent(&color, [grey_level(mid_step); 3])).map(lin));
    let vivid = match saturation {
        0 => String::new(),
        s if s > 0 => format!(", with colours made {s}% more vivid"),
        s => format!(", with colours made {}% less vivid", -s),
    };
    report.push(format!("New settings: measured curves for red, green and blue{vivid}. Mid grey should now print at about {predicted:.0}."));
    let reading = PaperReading { at: now, white: chart.paper, unevenness: chart.unevenness, cards: matched, report };
    Ok(Measurement { color, reading })
}

/// "12 Dec 2026", for seconds since 1970 (UTC).
pub fn date_label(secs: u64) -> String {
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let name = MONTHS.get((month - 1).clamp(0, 11) as usize).copied().unwrap_or("");
    format!("{day} {name} {year}")
}

/// Seconds since 1970, now.
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    /// A printer that darkens the midtones, a little differently per channel (so greys come
    /// out tinted), loses colour where inks mix, and prints on cream paper.
    struct Printer {
        gamma: [f64; 3],
        black: [f64; 3],
        white: [f64; 3],
        crosstalk: f64,
    }

    const PRINTER: Printer = Printer { gamma: [2.6, 2.4, 2.8], black: [0.03, 0.035, 0.04], white: [0.92, 0.90, 0.82], crosstalk: 0.15 };

    impl Printer {
        /// Light reflected for levels sent.
        fn print(&self, levels: [f64; 3]) -> [f64; 3] {
            let mut t = [0.0; 3];
            for ((t, l), g) in t.iter_mut().zip(levels).zip(self.gamma) {
                *t = (l / 255.0).clamp(0.0, 1.0).powf(g);
            }
            let mean = t.iter().sum::<f64>() / 3.0;
            let mut out = [0.0; 3];
            for (c, o) in out.iter_mut().enumerate() {
                let t = t[c] + self.crosstalk * (mean - t[c]);
                *o = self.black[c] + (self.white[c] - self.black[c]) * t;
            }
            out
        }
    }

    /// A real card: printed well, on white stock.
    fn real(levels: [f64; 3]) -> [f64; 3] {
        levels.map(|l| 0.02 + 0.88 * lin(l))
    }

    /// A scanner: its lamp's colour, its light falling off across the glass, and its own
    /// processing, with a little noise.
    struct Scanner {
        lamp: [f64; 3],
        /// Light lost from one side of the glass to the other.
        falloff: f64,
        /// Light lost towards the corners, as well.
        bowl: f64,
        curve: f64,
    }

    /// An evenly lit scanner, with a lamp a little blue.
    const EVEN: Scanner = Scanner { lamp: [1.0, 0.97, 1.04], falloff: 0.0, bowl: 0.0, curve: 1.0 };

    impl Scanner {
        fn read(&self, light: [f64; 3], (x_mm, y_mm): (f64, f64), noise: u32) -> Rgb<u8> {
            let (dx, dy) = ((x_mm - 108.0) / 108.0, (y_mm - 148.5) / 148.5);
            let fall = 1.0 - self.falloff * x_mm / 216.0 - self.bowl * (dx * dx + dy * dy) / 2.0;
            let jitter = f64::from(noise % 3) - 1.0;
            let mut out = [0u8; 3];
            for ((o, l), lamp) in out.iter_mut().zip(light).zip(self.lamp) {
                let v = enc(l * lamp * fall) / 255.0;
                *o = (255.0 * v.clamp(0.0, 1.0).powf(self.curve) + jitter).round().clamp(0.0, 255.0) as u8;
            }
            Rgb(out)
        }
    }

    fn hash(x: u32, y: u32) -> u32 {
        let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
        h ^= h >> 15;
        h.wrapping_mul(0x2C1B_3C6D)
    }

    /// Card art: a black border round blocks of flat colour, and a gradient strip.
    fn art(seed: u32) -> RgbaImage {
        let (w, h) = (488u32, 680u32);
        let border = 23;
        RgbaImage::from_fn(w, h, |x, y| {
            if x < border || y < border || x >= w - border || y >= h - border {
                return image::Rgba([10, 10, 12, 255]);
            }
            if y > h - 120 {
                let v = (x * 255 / w) as u8;
                return image::Rgba([v, 255 - v, 128, 255]);
            }
            let (bx, by) = ((x - border) * 4 / (w - 2 * border), (y - border) * 6 / (h - 120 - border));
            let r = hash(bx + seed * 17, by + seed * 31);
            let c = |s: u32| (20 + (r >> s) % 216) as u8;
            image::Rgba([c(0), c(8), c(16), 255])
        })
    }

    struct Placed<'a> {
        centre: (f64, f64),
        angle: f64,
        light: &'a dyn Fn(f64, f64) -> Option<[f64; 3]>,
    }

    /// Scan of a glass `w` × `h` mm at `ppm` pixels per mm, with things placed on it over a
    /// white lid.
    fn scan(scanner: &Scanner, ppm: f64, things: &[Placed], lid: [f64; 3]) -> RgbImage {
        let (w, h) = (216.0, 297.0);
        RgbImage::from_fn((w * ppm) as u32, (h * ppm) as u32, |px, py| {
            let (gx, gy) = ((f64::from(px) + 0.5) / ppm, (f64::from(py) + 0.5) / ppm);
            let mut light = lid;
            for t in things {
                let (dx, dy) = (gx - t.centre.0, gy - t.centre.1);
                let (s, c) = t.angle.to_radians().sin_cos();
                if let Some(l) = (t.light)(c * dx + s * dy, -s * dx + c * dy) {
                    light = l;
                }
            }
            scanner.read(light, (gx, gy), hash(px, py))
        })
    }

    fn at_px(img: &RgbImage, u: f64, v: f64, ppm: f64) -> Option<[f64; 3]> {
        img.get_pixel_checked((u * ppm) as u32, (v * ppm) as u32).map(|p| p.0.map(f64::from))
    }

    struct Fixture {
        record: ChartRecord,
        chart: RgbImage,
        cards: Option<RgbImage>,
    }

    /// The chart as `lamp1` scans it, and the real cards as `lamp2` does.
    fn fixture(dir: &Path, lamp1: &Scanner, lamp2: Option<&Scanner>) -> Fixture {
        std::fs::create_dir_all(dir).unwrap();
        let mut cards = Vec::new();
        for (i, name) in ["Alpha", "Beta", "Gamma"].iter().enumerate() {
            let path = dir.join(format!("{name}.png"));
            art(i as u32 + 1).save(&path).unwrap();
            cards.push(ChartCard { name: (*name).into(), image: path });
        }
        let stranger = cards.pop().unwrap();
        let record = ChartRecord { layout: LayoutSettings::default(), check: ColorAdjust { brightness: 10, ..Default::default() }, cards };
        let layout = record.page().unwrap();
        let (cw, chh, bleed) = (layout.card.width, layout.card.height, layout.bleed);
        // What went to the printer in each slot.
        let ref_img = reference_image(cw, chh, bleed, REFERENCE_PX_PER_MM);
        let mut check_img = ref_img.clone();
        record.check.apply(&mut check_img);
        let mut slots: Vec<(RgbImage, f64)> = vec![(ref_img.clone(), REFERENCE_PX_PER_MM), (check_img, REFERENCE_PX_PER_MM)];
        for c in &record.cards {
            let img = images::prepare(&images::load(&c.image).unwrap(), cw, chh, bleed);
            let ppm = f64::from(img.width()) / (cw + 2.0 * bleed);
            slots.push((img, ppm));
        }
        let marks = layout.marks.rects();
        let page = |x: f64, y: f64| -> Option<[f64; 3]> {
            let (x, y) = (x + layout.width / 2.0, y + layout.height / 2.0);
            if x < 0.0 || y < 0.0 || x > layout.width || y > layout.height {
                return None;
            }
            if marks.iter().any(|r| r.contains_point(x, y)) {
                return Some(PRINTER.print([0.0; 3]));
            }
            for (slot, (img, ppm)) in layout.slots.iter().zip(&slots) {
                if slot.bleed.contains_point(x, y) {
                    let p = img.get_pixel_checked(((x - slot.bleed.x) * ppm) as u32, ((y - slot.bleed.y) * ppm) as u32)?;
                    return Some(PRINTER.print(p.0.map(f64::from)));
                }
            }
            Some(PRINTER.white)
        };
        // The chart (a landscape page), on its side and a little crooked on the glass.
        let chart = scan(lamp1, 4.8, &[Placed { centre: (108.0, 145.0), angle: 270.4, light: &page }], [0.88; 3]);

        // The reference card cut from the chart, two of the real cards and a stranger, on the
        // glass under a brighter, bluer lamp with its own processing.
        let card_at = |img: RgbImage, light: Box<dyn Fn([f64; 3]) -> [f64; 3]>, ppm: f64, bleed: f64| {
            move |u: f64, v: f64| -> Option<[f64; 3]> {
                let (u, v) = (u + cw / 2.0, v + chh / 2.0);
                if u < 0.0 || v < 0.0 || u > cw || v > chh {
                    return None;
                }
                at_px(&img, u + bleed, v + bleed, ppm).map(&light)
            }
        };
        let source = |path: &Path| {
            let img = images::prepare(&images::load(path).unwrap(), cw, chh, 0.0);
            let ppm = f64::from(img.width()) / cw;
            (img, ppm)
        };
        let reference = card_at(ref_img, Box::new(|l| PRINTER.print(l)), REFERENCE_PX_PER_MM, bleed);
        let (a_img, a_ppm) = source(&record.cards[0].image);
        let alpha = card_at(a_img, Box::new(real), a_ppm, 0.0);
        let (b_img, b_ppm) = source(&record.cards[1].image);
        let beta = card_at(b_img, Box::new(real), b_ppm, 0.0);
        let (s_img, s_ppm) = source(&stranger.image);
        let other = card_at(s_img, Box::new(real), s_ppm, 0.0);
        let cards = lamp2.map(|lamp2| {
            scan(
                lamp2,
                4.8,
                &[
                    Placed { centre: (60.0, 60.0), angle: 92.0, light: &reference },
                    Placed { centre: (150.0, 72.0), angle: 181.0, light: &alpha },
                    Placed { centre: (78.0, 200.0), angle: -2.0, light: &beta },
                    Placed { centre: (166.0, 222.0), angle: 1.0, light: &other },
                ],
                [0.86; 3],
            )
        });
        Fixture { record, chart, cards }
    }

    #[test]
    fn patches_fill_the_card_inside_its_frame() {
        let colours = patch_colours();
        assert_eq!((colours.len(), colours.first(), colours.get(GREY_STEPS - 1)), (32, Some(&[255; 3]), Some(&[0; 3])));
        let last = patch_rect(63.0, 88.0, 31);
        assert!((last.x2() - 60.0).abs() < 1e-9 && (last.y2() - 85.0).abs() < 1e-9);
        let img = reference_image(63.0, 88.0, 1.0, 10.0);
        assert_eq!(img.get_pixel(5, 5).0, [0, 0, 0], "the bleed and frame are black");
        assert_eq!(img.get_pixel(50, 50).0, [255; 3], "the first square is bare paper");
    }

    #[test]
    fn rising_fits_and_their_inverse() {
        let m = Mono::fit(vec![(0.0, 0.1), (100.0, 0.5), (50.0, 0.6), (200.0, 0.9), (255.0, 0.95)]);
        assert!((m.eval(50.0) - 0.55).abs() < 1e-9 && (m.eval(100.0) - 0.55).abs() < 1e-9, "the dip is pooled");
        assert!((m.invert(0.9) - 200.0).abs() < 1e-9);
        assert!((m.invert(m.eval(150.0)) - 150.0).abs() < 1e-6);
        assert_eq!(m.invert(2.0), 255.0);
        assert!((Mono::fit(vec![(10.0, 20.0), (20.0, 30.0)]).eval(40.0) - 50.0).abs() < 1e-9, "45° past the end");
    }

    #[test]
    fn dates_read_plainly() {
        assert_eq!(date_label(0), "1 Jan 1970");
        assert_eq!(date_label(1_796_000_000), "30 Nov 2026");
        assert_eq!(date_label(951_782_400), "29 Feb 2000");
    }

    #[test]
    fn the_chart_needs_the_scanner_glass() {
        let mut r = ChartRecord::default();
        r.layout.paper = "legal".into();
        assert!(r.page().unwrap_err().contains("Letter or A4"));
        r.layout.paper = "letter".into();
        let room = ChartRecord::room(&r.page().unwrap());
        r.cards = vec![ChartCard::default(); room + 1];
        assert!(r.page().unwrap_err().contains(&format!("Only {room} real cards")));
    }

    #[test]
    fn measures_the_printer_from_scans_and_matches_real_cards() {
        let dir = std::env::temp_dir().join(format!("mtgpp-colorcal-{}", std::process::id()));
        let lamp1 = Scanner { falloff: 0.03, ..EVEN };
        let lamp2 = Scanner { lamp: [1.02, 1.04, 1.1], falloff: 0.02, bowl: 0.0, curve: 0.93 };
        let f = fixture(&dir, &lamp1, Some(&lamp2));
        let cards_scan = f.cards.unwrap();
        if let Ok(out) = std::env::var("COLORCAL_DEBUG") {
            f.chart.save(format!("{out}/chart.png")).unwrap();
            cards_scan.save(format!("{out}/cards.png")).unwrap();
        }
        let chart = read_chart(&f.chart, &f.record, false).unwrap();
        assert_eq!((chart.reference.len(), chart.check.len(), chart.proxies.len()), (32, 32, 2));
        assert!(chart.proxies.iter().all(|cells| cells.len() > 300), "the flat parts of the art are measured");
        assert!((0.015..0.05).contains(&chart.unevenness), "the lamp's fall-off is seen: {}", chart.unevenness);
        assert!(chart.evened && chart.patchiness < 0.01, "{}", chart.patchiness);
        // The paper reads cream under a lamp that's a little blue: relative to it, the bare
        // paper and the lamp's colour drop out.
        let [r, g, b] = chart.paper;
        assert!(r > b && g > b, "{:?}", chart.paper);

        // Without real cards: greys come out neutral and even, relative to the paper.
        let m = fit(&f.record, &chart, None, None, 0).unwrap();
        let report = m.reading.report.join("\n");
        assert!(report.contains("Greys leaned") && report.contains("too dark"), "{report}");
        for u in [32.0, 64.0, 96.0, 128.0, 160.0, 192.0, 224.0] {
            let printed = PRINTER.print(sent(&m.color, [u as u8; 3]));
            for (c, p) in printed.iter().enumerate() {
                let rel = (p - PRINTER.black[c]) / (PRINTER.white[c] - PRINTER.black[c]);
                assert!((rel - lin(u)).abs() < 0.025, "grey {u}, channel {c}: {rel} for {}", lin(u));
            }
        }
        let measured = m.color.measured.unwrap();
        assert!((5..=40).contains(&measured.saturation), "lost colour is made up: {}", measured.saturation);

        // With real cards: the reference card ties the second scan to the first, and the
        // proxies come out closer to the real cards.
        let cards = read_cards(&cards_scan, &f.record, &chart, false).unwrap();
        assert!(cards.cards.iter().all(Option::is_some), "both real cards are found");
        assert_eq!(cards.unmatched, 1, "the card that isn't on the chart");
        assert!(cards.drift >= 3.0 && !cards.uneven_lid);
        let previous = PaperReading { white: chart.paper.map(|v| v - 10.0), ..Default::default() };
        let m = fit(&f.record, &chart, Some(&cards), Some(&previous), 1_796_000_000).unwrap();
        let report = m.reading.report.join("\n");
        assert!(report.contains("Next to 2 real cards") && report.contains("different from last time"), "{report}");
        assert_eq!((m.reading.cards, m.reading.at), (2, 1_796_000_000));
        let (mut before, mut after, mut n) = (0.0, 0.0, 0.0);
        for cell in chart.proxies.iter().flatten() {
            let want = real(cell.source);
            // Only where the paper and ink can reach.
            if (0..3).any(|c| want[c] > PRINTER.white[c] * 0.97 || want[c] < PRINTER.black[c] * 1.5) {
                continue;
            }
            let raw = PRINTER.print(cell.source);
            let src = to_u8(cell.source);
            let fixed = PRINTER.print(sent(&m.color, src));
            for c in 0..3 {
                before += (enc(raw[c]) - enc(want[c])).abs();
                after += (enc(fixed[c]) - enc(want[c])).abs();
                n += 1.0;
            }
        }
        let (before, after) = (before / n, after / n);
        if std::env::var("COLORCAL_DEBUG").is_ok() {
            eprintln!("{report}\nproxies off by {before:.1} levels before, {after:.1} after, over {n} channel readings");
        }
        assert!(after < 0.5 * before, "proxies off by {before:.1} levels before, {after:.1} after");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_lamp_is_followed_however_far_it_fades() {
        // Bare paper round a block of cards, under a lamp that loses a third of its light
        // towards one corner, with specks of dust and a shadow on it.
        let truth = |x: f64, y: f64| {
            let (u, v) = (x / 1000.0, y / 1300.0);
            0.85 * (1.0 - 0.18 * u - 0.12 * v - 0.25 * u * u * v)
        };
        let mut samples = Vec::new();
        for y in (0..=1300).step_by(20) {
            for x in (0..=1000).step_by(20) {
                let inside = (100..900).contains(&x) && (120..1180).contains(&y);
                if inside {
                    continue;
                }
                let (xf, yf) = (f64::from(x), f64::from(y));
                let k = hash(x as u32, y as u32);
                let dirt = if k.is_multiple_of(13) {
                    0.55
                } else if x < 60 && (400..600).contains(&y) {
                    0.8
                } else {
                    1.0
                };
                let l = truth(xf, yf) * dirt * (1.0 + (f64::from(k % 7) - 3.0) * 0.001);
                samples.push(((xf, yf), [enc(l), enc(l * 0.98), enc(l * 0.95)]));
            }
        }
        let lamp = Lamp::fit(&samples).unwrap();
        assert!(lamp.unevenness > 0.3, "{}", lamp.unevenness);
        assert!(!lamp.usable(false) && lamp.usable(true));
        assert!(lamp.patchiness < 0.01, "{}", lamp.patchiness);
        // In the middle, where there were no samples, as well as round the edge.
        for (x, y) in [(500.0, 650.0), (200.0, 300.0), (800.0, 1100.0), (980.0, 1280.0), (20.0, 20.0)] {
            let got = lamp.light((x, y));
            let want = truth(x, y);
            assert!((got[0] / want - 1.0).abs() < 0.015, "at {x}, {y}: {} for {want}", got[0]);
            assert!((got[2] / got[0] - 0.95).abs() < 0.005);
        }
        // Evened out, a grey reads the same in the dim corner as in the bright one.
        let grey = |x: f64, y: f64| lamp.even((x, y), [enc(truth(x, y) * 0.2); 3]);
        assert!((grey(980.0, 1280.0)[0] - grey(20.0, 20.0)[0]).abs() < 1.5);
    }

    #[test]
    fn evens_out_any_amount_when_asked() {
        let dir = std::env::temp_dir().join(format!("mtgpp-colorcal-uneven-{}", std::process::id()));
        let even = fixture(&dir, &EVEN, None);
        // A third of the light lost towards the far corner, partly across and partly round.
        let dim = Scanner { falloff: 0.15, bowl: 0.3, ..EVEN };
        let lid = Scanner { lamp: [1.02, 1.04, 1.1], falloff: 0.1, bowl: 0.35, curve: 0.93 };
        let uneven = fixture(&dir, &dim, Some(&lid));
        if let Ok(out) = std::env::var("COLORCAL_DEBUG") {
            uneven.chart.save(format!("{out}/uneven-chart.png")).unwrap();
            uneven.cards.as_ref().unwrap().save(format!("{out}/uneven-cards.png")).unwrap();
        }
        let base = read_chart(&even.chart, &even.record, false).unwrap();
        // Each square relative to the reference card's bare paper square.
        let relative = |r: &ChartReading| -> Vec<f64> {
            let white = r.reference.first().unwrap().map(lin);
            r.reference.iter().flat_map(|v| (0..3).map(move |c| lin(v[c]) / white[c])).collect()
        };
        let off = |r: &ChartReading| relative(r).iter().zip(relative(&base)).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);

        let left = read_chart(&uneven.chart, &uneven.record, false).unwrap();
        assert!(!left.evened && left.unevenness > MAX_UNEVENNESS, "{}", left.unevenness);
        let report = fit(&uneven.record, &left, None, None, 0).unwrap().reading.report.join("\n");
        assert!(report.contains("left alone"), "{report}");

        let evened = read_chart(&uneven.chart, &uneven.record, true).unwrap();
        assert!(evened.evened && evened.unevenness > 0.2, "{}", evened.unevenness);
        assert!(off(&evened) < 0.012 && off(&left) > 2.0 * off(&evened), "evened {} vs left {}", off(&evened), off(&left));
        let report = fit(&uneven.record, &evened, None, None, 0).unwrap().reading.report.join("\n");
        assert!(report.contains("more than a lamp usually does, and was evened out"), "{report}");

        // The cards still stand out from a lid that fades as far, and are read evenly.
        let cards = read_cards(uneven.cards.as_ref().unwrap(), &uneven.record, &evened, true).unwrap();
        assert!(cards.cards.iter().all(Option::is_some) && cards.unmatched == 1, "{:?}", cards.cards.iter().map(Option::is_some).collect::<Vec<_>>());
        assert!(cards.lid_unevenness.is_some_and(|u| u > MAX_UNEVENNESS) && !cards.uneven_lid);
        let not_evened = read_cards(uneven.cards.as_ref().unwrap(), &uneven.record, &evened, false).unwrap();
        assert!(not_evened.uneven_lid && not_evened.lid_unevenness.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn to_u8(v: [f64; 3]) -> [u8; 3] {
        v.map(|x| x.round().clamp(0.0, 255.0) as u8)
    }

    #[test]
    fn blank_and_unrelated_scans_are_refused() {
        let record = ChartRecord::default();
        let blank = RgbImage::from_pixel(400, 550, Rgb([240, 240, 240]));
        assert!(read_chart(&blank, &record, true).unwrap_err().contains("almost blank"));
        let noise = RgbImage::from_fn(400, 550, |x, y| {
            let v = (hash(x / 7, y / 7) % 256) as u8;
            Rgb([v, v, v])
        });
        assert!(read_chart(&noise, &record, true).unwrap_err().contains("registration marks"));
    }
}
