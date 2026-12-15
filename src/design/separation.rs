//! A picture into layers of vinyl, a colour each. The picture's colours are flattened to a
//! few: found by median cut and then k-means over its pixels, the background and see-through
//! pixels left out, with nothing left to chance, so the same picture always gives the same
//! colours. Each colour is then traced into a layer of its own, to cut from vinyl of that
//! colour and stack on the others.
//!
//! Stacked, each layer also goes under the pieces of the layers above that sit on it,
//! reaching the overlap past their edges, so no gaps show between the colours when a layer
//! goes down a little off. Side by side, each colour is only where it is.

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use super::geom::{self, El};
use super::picture::{self, Picture, Trace};
use super::{Design, Kind, Shape};

/// The fewest and the most colours a picture is flattened to.
pub const FEWEST: usize = 2;
pub const MOST: usize = 8;
/// The furthest a stacked layer reaches past the edges of the ones above it, in millimetres.
pub const MOST_OVERLAP_MM: f64 = 5.0;

/// A pixel in no layer: taken out with the background, or see-through.
const NONE: u8 = u8::MAX;
const NO_BIN: u16 = u16::MAX;
/// The pixels' colours are put in bins by the top five bits of each channel.
const BITS: u32 = 5;
/// Further than any pixel is from another, squared.
const FAR: f64 = 1e20;

/// How a picture is made into layers. Kept with the picture, so making them again starts from
/// the same place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layers {
    /// How many colours the picture is flattened to, 2–8.
    pub colours: usize,
    /// Each layer also goes under the ones above it, rather than each colour only where it is.
    pub stacked: bool,
    /// How far a stacked layer reaches past the edges of the ones above it, in millimetres.
    pub overlap: f64,
    /// Pieces smaller than this, in square millimetres, go to the colour round them: they're
    /// too small to weed.
    pub smallest: f64,
    /// Colours found that are left out: their pixels go to the nearest colour kept.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dropped: Vec<[u8; 3]>,
    /// Colours found that go into another's layer: the colour, then the one it goes into.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub merged: Vec<([u8; 3], [u8; 3])>,
    /// The layers' colours from the bottom up, once they've been put in an order of your own.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<[u8; 3]>,
}

impl Default for Layers {
    fn default() -> Self {
        Self { colours: 4, stacked: true, overlap: 0.5, smallest: 2.0, dropped: Vec::new(), merged: Vec::new(), order: Vec::new() }
    }
}

impl Layers {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// How many colours to find, within the fewest and the most.
    pub fn count(&self) -> usize {
        self.colours.clamp(FEWEST, MOST)
    }
}

/// A colour found in a picture, and how many of its pixels are nearest it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    pub colour: [u8; 3],
    pub pixels: usize,
}

/// Pixels of nearly the same colour: how many there are, and their colours added up.
struct Bin {
    count: usize,
    sum: [u64; 3],
    lab: [f64; 3],
}

impl Bin {
    fn rgb(&self) -> [f64; 3] {
        self.sum.map(|s| s as f64 / self.count.max(1) as f64)
    }
}

/// The colours found in a picture, and which bin each of its pixels is in.
pub struct Palette {
    /// The colours found, the commonest first.
    pub found: Vec<Found>,
    /// Each colour found in Lab, where how far apart colours are is how different they look.
    lab: Vec<[f64; 3]>,
    bins: Vec<Bin>,
    /// For each pixel of the copy tracing works on, row by row, its bin; none where it's
    /// taken out with the background or see-through.
    cells: Vec<u16>,
    w: u32,
    h: u32,
}

impl Palette {
    /// The pixels with a colour: all but the background and the see-through ones.
    pub fn total(&self) -> usize {
        self.found.iter().map(|f| f.pixels).sum()
    }
}

/// A colour in Lab (D65), from sRGB 0–255.
fn lab(rgb: [f64; 3]) -> [f64; 3] {
    let [r, g, b] = rgb.map(|c| {
        let c = c / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    });
    let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
    let f = |t: f64| if t > 216.0 / 24389.0 { t.cbrt() } else { (24389.0 / 27.0 * t + 16.0) / 116.0 };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn dist2(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum()
}

/// The nearest of `centres` to `c`: the first of any as near.
fn nearest(centres: &[[f64; 3]], c: [f64; 3]) -> Option<usize> {
    centres.iter().enumerate().min_by(|a, b| dist2(*a.1, c).total_cmp(&dist2(*b.1, c))).map(|(i, _)| i)
}

/// A picture's colours (`removed` being what its background settings take out), flattened to
/// `n` at most: fewer when it hasn't that many.
pub fn palette(img: &RgbaImage, removed: &[bool], n: usize) -> Palette {
    let mut index = vec![NO_BIN; 1 << (3 * BITS)];
    let mut bins: Vec<Bin> = Vec::new();
    let mut cells = Vec::with_capacity(img.as_raw().len() / 4);
    for (p, gone) in img.pixels().zip(removed.iter().copied().chain(std::iter::repeat(false))) {
        let [r, g, b, a] = p.0;
        if gone || a < 128 {
            cells.push(NO_BIN);
            continue;
        }
        // As it would look printed on white.
        let over = |c: u8| ((u32::from(c) * u32::from(a) + 255 * (255 - u32::from(a)) + 127) / 255).min(255) as u8;
        let c = [over(r), over(g), over(b)];
        let key = c.iter().fold(0usize, |k, &v| (k << BITS) | usize::from(v >> (8 - BITS)));
        let Some(slot) = index.get_mut(key) else {
            cells.push(NO_BIN);
            continue;
        };
        if *slot == NO_BIN {
            *slot = bins.len() as u16;
            bins.push(Bin { count: 0, sum: [0; 3], lab: [0.0; 3] });
        }
        if let Some(bin) = bins.get_mut(usize::from(*slot)) {
            bin.count += 1;
            for (s, v) in bin.sum.iter_mut().zip(c) {
                *s += u64::from(v);
            }
        }
        cells.push(*slot);
    }
    for b in &mut bins {
        b.lab = lab(b.rgb());
    }
    let centres = centres(&bins, n.clamp(1, MOST));
    // How many pixels are nearest each colour, and their colours added up.
    let mut counts = vec![(0usize, [0u64; 3]); centres.len()];
    for b in &bins {
        if let Some(slot) = nearest(&centres, b.lab).and_then(|c| counts.get_mut(c)) {
            slot.0 += b.count;
            for (s, v) in slot.1.iter_mut().zip(b.sum) {
                *s += v;
            }
        }
    }
    let mut order: Vec<usize> = (0..centres.len()).filter(|&c| counts.get(c).is_some_and(|x| x.0 > 0)).collect();
    let pixels = |c: usize| counts.get(c).map_or(0, |x| x.0);
    order.sort_by(|&a, &b| pixels(b).cmp(&pixels(a)).then(a.cmp(&b)));
    let (mut found, mut labs): (Vec<Found>, Vec<[f64; 3]>) = (Vec::new(), Vec::new());
    for c in order {
        let (Some((count, sum)), Some(&l)) = (counts.get(c), centres.get(c)) else { continue };
        let colour = sum.map(|s| (s as f64 / (*count).max(1) as f64).round().clamp(0.0, 255.0) as u8);
        // Two colours that come out the same are one: they'd be left out or merged together.
        match found.iter_mut().find(|f| f.colour == colour) {
            Some(f) => f.pixels += count,
            None => {
                found.push(Found { colour, pixels: *count });
                labs.push(l);
            }
        }
    }
    let (w, h) = img.dimensions();
    Palette { found, lab: labs, bins, cells, w, h }
}

/// `n` colours for the bins, or as many as there are: boxes of them split in two, half their
/// pixels either side, along the way their colours spread most, until there are `n` (median
/// cut); then each colour moved to the middle of the bins nearest it until none changes
/// (k-means). Nothing is left to chance, so the same pixels always give the same colours.
fn centres(bins: &[Bin], n: usize) -> Vec<[f64; 3]> {
    let mut boxes: Vec<Vec<usize>> = Vec::new();
    if !bins.is_empty() {
        boxes.push((0..bins.len()).collect());
    }
    while boxes.len() < n {
        let widest = boxes
            .iter()
            .enumerate()
            .map(|(i, b)| (i, spread(bins, b)))
            .filter(|(_, s)| *s > 1e-9)
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
        let Some((i, _)) = widest else { break };
        let b = boxes.remove(i);
        let (lo, hi) = halve(bins, b);
        boxes.push(lo);
        boxes.push(hi);
    }
    let mut centres: Vec<[f64; 3]> = boxes.iter().map(|b| middle(bins, b)).collect();
    let mut of_bin: Vec<Option<usize>> = vec![None; bins.len()];
    for _ in 0..50 {
        let mut changed = false;
        for (b, slot) in bins.iter().zip(of_bin.iter_mut()) {
            let c = nearest(&centres, b.lab);
            if *slot != c {
                *slot = c;
                changed = true;
            }
        }
        if !changed {
            break;
        }
        let mut sums = vec![([0.0f64; 3], 0usize); centres.len()];
        for (b, c) in bins.iter().zip(&of_bin) {
            if let Some(s) = c.and_then(|c| sums.get_mut(c)) {
                for (t, v) in s.0.iter_mut().zip(b.lab) {
                    *t += v * b.count as f64;
                }
                s.1 += b.count;
            }
        }
        // A colour no bin is nearest stays where it is.
        for (c, (sum, count)) in centres.iter_mut().zip(sums) {
            if count > 0 {
                *c = sum.map(|v| v / count as f64);
            }
        }
    }
    centres
}

/// The middle of the bins' colours, each counted for its pixels.
fn middle(bins: &[Bin], b: &[usize]) -> [f64; 3] {
    let (mut sum, mut count) = ([0.0f64; 3], 0usize);
    for bin in b.iter().filter_map(|&i| bins.get(i)) {
        for (s, v) in sum.iter_mut().zip(bin.lab) {
            *s += v * bin.count as f64;
        }
        count += bin.count;
    }
    sum.map(|s| s / count.max(1) as f64)
}

/// How far the bins' colours are from their middle, all told: what splitting them saves.
fn spread(bins: &[Bin], b: &[usize]) -> f64 {
    let m = middle(bins, b);
    b.iter().filter_map(|&i| bins.get(i)).map(|bin| bin.count as f64 * dist2(bin.lab, m)).sum()
}

/// A box of bins split in two, half its pixels either side, along the way its colours spread
/// most.
fn halve(bins: &[Bin], mut b: Vec<usize>) -> (Vec<usize>, Vec<usize>) {
    let m = middle(bins, &b);
    let along = |axis: usize, i: usize| bins.get(i).and_then(|bin| bin.lab.get(axis)).copied().unwrap_or(0.0);
    let count = |i: usize| bins.get(i).map_or(0, |bin| bin.count);
    let var = |axis: usize| -> f64 {
        let mid = m.get(axis).copied().unwrap_or(0.0);
        b.iter().map(|&i| count(i) as f64 * (along(axis, i) - mid).powi(2)).sum()
    };
    let axis = (0..3).max_by(|&x, &y| var(x).total_cmp(&var(y))).unwrap_or(0);
    b.sort_by(|&x, &y| along(axis, x).total_cmp(&along(axis, y)).then(x.cmp(&y)));
    let total: usize = b.iter().map(|&i| count(i)).sum();
    let mut seen = 0;
    let mut cut = b.len();
    for (k, &i) in b.iter().enumerate() {
        seen += count(i);
        if 2 * seen >= total {
            cut = k + 1;
            break;
        }
    }
    let cut = cut.clamp(1, b.len().saturating_sub(1).max(1));
    let hi = b.split_off(cut);
    (b, hi)
}

/// Which layer each colour found goes in, as the settings have it.
struct Plan {
    /// Each layer's colours found, by their place among them, its own first: the bottom layer
    /// first.
    layers: Vec<Vec<usize>>,
    /// For each bin, the layer its pixels go in.
    of_bin: Vec<u8>,
    /// The colours left out, by their place among those found.
    dropped: Vec<usize>,
    /// In an order of your own, rather than the colour covering most at the bottom.
    ordered: bool,
}

fn plan(pal: &Palette, s: &Layers) -> Plan {
    let found = &pal.found;
    let n = found.len();
    let at = |c: &[u8; 3]| found.iter().position(|f| f.colour == *c);
    let mut kept: Vec<bool> = found.iter().map(|f| !s.dropped.contains(&f.colour)).collect();
    // Leaving every colour out leaves none out.
    if !kept.contains(&true) {
        kept.iter_mut().for_each(|k| *k = true);
    }
    let is_kept = |i: usize| kept.get(i).copied().unwrap_or(false);
    // The colour whose layer each colour is in: its own, or the one it's merged into.
    let mut owner: Vec<usize> = (0..n).collect();
    for (from, into) in &s.merged {
        let (Some(f), Some(i)) = (at(from), at(into)) else { continue };
        if !is_kept(f) || !is_kept(i) {
            continue;
        }
        let (Some(&rf), Some(&ri)) = (owner.get(f), owner.get(i)) else { continue };
        for o in owner.iter_mut().filter(|o| **o == rf) {
            *o = ri;
        }
    }
    let roots: Vec<usize> = (0..n).filter(|&i| is_kept(i) && owner.get(i) == Some(&i)).collect();
    let root_of = |f: usize| owner.get(f).and_then(|o| roots.iter().position(|r| r == o));
    // Each bin's pixels go to the nearest colour kept, and so to its layer.
    let kept_labs: Vec<(usize, [f64; 3])> = (0..n).filter(|&i| is_kept(i)).filter_map(|i| Some((i, *pal.lab.get(i)?))).collect();
    let labs: Vec<[f64; 3]> = kept_labs.iter().map(|(_, l)| *l).collect();
    let bin_root: Vec<Option<usize>> =
        pal.bins.iter().map(|b| nearest(&labs, b.lab).and_then(|k| kept_labs.get(k)).and_then(|(f, _)| root_of(*f))).collect();
    let mut pixels = vec![0usize; roots.len()];
    for (b, r) in pal.bins.iter().zip(&bin_root) {
        if let Some(p) = r.and_then(|r| pixels.get_mut(r)) {
            *p += b.count;
        }
    }
    // The colour covering most at the bottom, then each covering less; or the order chosen,
    // with any colours it doesn't name after.
    let chosen = |k: usize| roots.get(k).and_then(|&r| found.get(r)).and_then(|f| s.order.iter().position(|c| *c == f.colour));
    let px = |k: usize| pixels.get(k).copied().unwrap_or(0);
    let mut order: Vec<usize> = (0..roots.len()).collect();
    order.sort_by(|&a, &b| match (chosen(a), chosen(b)) {
        (Some(x), Some(y)) => x.cmp(&y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => px(b).cmp(&px(a)).then(a.cmp(&b)),
    });
    let place = |r: usize| order.iter().position(|&k| k == r);
    let of_bin = bin_root.iter().map(|r| r.and_then(place).map_or(NONE, |p| p as u8)).collect();
    let layers = order
        .iter()
        .filter_map(|&k| {
            let root = *roots.get(k)?;
            Some(std::iter::once(root).chain((0..n).filter(|&i| i != root && is_kept(i) && owner.get(i) == Some(&root))).collect())
        })
        .collect();
    Plan { layers, of_bin, dropped: (0..n).filter(|&i| !is_kept(i)).collect(), ordered: order.iter().any(|&k| chosen(k).is_some()) }
}

/// One layer of a picture: its colour, what it covers and its outline.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub colour: [u8; 3],
    /// The colours found that make it up, its own first.
    pub found: Vec<[u8; 3]>,
    /// The picture's pixels in its colour, once the specks have gone to the colours round them.
    pub pixels: usize,
    /// Its outline, in millimetres from the picture's middle.
    pub d: Vec<El>,
    /// How many separate outlines it has, holes and all.
    pub outlines: usize,
}

/// A picture made into layers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Separated {
    /// The layers, the bottom one first.
    pub layers: Vec<Layer>,
    /// The colours left out, and how much of the picture each was.
    pub dropped: Vec<Found>,
    /// The picture's pixels with a colour: all but the background and the see-through ones.
    pub total: usize,
    /// In an order of your own, rather than the colour covering most at the bottom.
    pub ordered: bool,
}

/// A picture made into layers as its settings have it. `scale` is how much it's stretched
/// across and down on the mat, so the overlap and the smallest piece are millimetres there.
pub fn separate(p: &Picture, (sx, sy): (f64, f64)) -> Separated {
    let Some(pal) = p.palette() else { return Separated::default() };
    let (w, h) = (pal.w as usize, pal.h as usize);
    if w == 0 || h == 0 {
        return Separated::default();
    }
    let s = &p.layers;
    let plan = plan(&pal, s);
    let mut labels: Vec<u8> =
        pal.cells.iter().map(|&c| if c == NO_BIN { NONE } else { plan.of_bin.get(usize::from(c)).copied().unwrap_or(NONE) }).collect();
    // Millimetres a pixel on the mat, across and down.
    let (mx, my) = (p.w * sx.abs() / w as f64, p.h * sy.abs() / h as f64);
    let t = Trace { detail: p.trace.detail, smoothing: p.trace.smoothing, ..Trace::default() };
    let smallest = picture::speck(pal.w, pal.h, t.detail).max(s.smallest.max(0.0) / (mx * my).max(1e-12));
    despeckle(&mut labels, w, h, smallest);
    let reach = s.overlap.clamp(0.0, MOST_OVERLAP_MM) / ((mx + my) / 2.0).max(1e-12);
    let layers = plan
        .layers
        .iter()
        .enumerate()
        .map(|(k, members)| {
            let field = field(&labels, w, h, k, s.stacked.then_some(reach));
            let traced = picture::outlines(&field, (pal.w, pal.h), &t, (p.w, p.h), smallest);
            let found: Vec<[u8; 3]> = members.iter().filter_map(|&i| pal.found.get(i)).map(|f| f.colour).collect();
            Layer {
                colour: found.first().copied().unwrap_or([0, 0, 0]),
                found,
                pixels: labels.iter().filter(|&&l| usize::from(l) == k).count(),
                d: traced.d,
                outlines: traced.outlines,
            }
        })
        .collect();
    Separated {
        layers,
        dropped: plan.dropped.iter().filter_map(|&i| pal.found.get(i)).copied().collect(),
        total: labels.iter().filter(|&&l| l != NONE).count(),
        ordered: plan.ordered,
    }
}

/// The pixels beside pixel `i` across and down, in a picture `w` wide and `h` down: none for
/// a side past its edge.
fn beside(i: usize, w: usize, h: usize) -> [Option<usize>; 4] {
    let (x, y) = (i % w.max(1), i / w.max(1));
    [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)]
}

/// Pieces of a colour smaller than `smallest` square pixels go to the colour round them: the
/// one they share the most edge with, a layer before the background when it's a tie. Small
/// pieces of background go too, but not where they reach the picture's edge.
fn despeckle(labels: &mut [u8], w: usize, h: usize, smallest: f64) {
    let mut seen = vec![false; labels.len()];
    let mut small: Vec<Vec<usize>> = Vec::new();
    let mut stack = Vec::new();
    for start in 0..labels.len() {
        let (Some(false), Some(&label)) = (seen.get(start).copied(), labels.get(start)) else { continue };
        if let Some(s) = seen.get_mut(start) {
            *s = true;
        }
        stack.push(start);
        let (mut piece, mut edge) = (Vec::new(), false);
        while let Some(i) = stack.pop() {
            piece.push(i);
            for j in beside(i, w, h) {
                let Some(j) = j else {
                    edge = true;
                    continue;
                };
                if labels.get(j) == Some(&label)
                    && let Some(s) = seen.get_mut(j).filter(|s| !**s)
                {
                    *s = true;
                    stack.push(j);
                }
            }
        }
        if (piece.len() as f64) < smallest && !(label == NONE && edge) {
            small.push(piece);
        }
    }
    for piece in small {
        let Some(&label) = piece.first().and_then(|&i| labels.get(i)) else { continue };
        let mut counts = [0usize; 256];
        for &i in &piece {
            for l in beside(i, w, h).into_iter().flatten().filter_map(|j| labels.get(j).copied()) {
                if l != label
                    && let Some(c) = counts.get_mut(usize::from(l))
                {
                    *c += 1;
                }
            }
        }
        let best = counts.iter().enumerate().filter(|(_, c)| **c > 0).max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(&a.0)));
        if let Some((l, _)) = best {
            for &i in &piece {
                if let Some(x) = labels.get_mut(i) {
                    *x = l as u8;
                }
            }
        }
    }
}

/// How far each pixel is into layer `k`: more than nothing inside it, less outside. Stacked,
/// the layer also takes in the pieces of the layers above that touch it, grown by `reach`
/// pixels.
fn field(labels: &[u8], w: usize, h: usize, k: usize, reach: Option<f64>) -> Vec<f32> {
    let own = |l: u8| l != NONE && usize::from(l) == k;
    let mut out: Vec<f32> = labels.iter().map(|&l| if own(l) { 0.5 } else { -0.5 }).collect();
    let Some(reach) = reach else { return out };
    let above = |l: u8| l != NONE && usize::from(l) > k;
    let on = touching(labels, w, h, &own, &above);
    if !on.contains(&true) {
        return out;
    }
    // Half a pixel from a pixel's middle to its edge, where an outline round it runs.
    for (f, d) in out.iter_mut().zip(distances(&on, w, h)) {
        let grown = (reach + 0.5 - d.sqrt()) as f32;
        *f = f.max(grown).clamp(-0.5, 0.5);
    }
    out
}

/// The pieces of the pixels `above` that touch a pixel `own`.
fn touching(labels: &[u8], w: usize, h: usize, own: &dyn Fn(u8) -> bool, above: &dyn Fn(u8) -> bool) -> Vec<bool> {
    let is = |i: usize, f: &dyn Fn(u8) -> bool| labels.get(i).is_some_and(|&l| f(l));
    let mut on = vec![false; labels.len()];
    let mut stack: Vec<usize> = (0..labels.len()).filter(|&i| is(i, above) && beside(i, w, h).into_iter().flatten().any(|j| is(j, own))).collect();
    for &i in &stack {
        if let Some(o) = on.get_mut(i) {
            *o = true;
        }
    }
    while let Some(i) = stack.pop() {
        for j in beside(i, w, h).into_iter().flatten() {
            if is(j, above)
                && let Some(o) = on.get_mut(j).filter(|o| !**o)
            {
                *o = true;
                stack.push(j);
            }
        }
    }
    on
}

/// How far each pixel's middle is from the nearest pixel that's `on`, squared, in pixels:
/// down each column, then along each row (Felzenszwalb and Huttenlocher's distance transform).
pub(super) fn distances(on: &[bool], w: usize, h: usize) -> Vec<f64> {
    let mut d: Vec<f64> = on.iter().map(|&o| if o { 0.0 } else { FAR }).collect();
    let (mut line, mut out) = (Vec::with_capacity(h.max(w)), Vec::with_capacity(h.max(w)));
    for x in 0..w {
        line.clear();
        line.extend((0..h).map(|y| d.get(y * w + x).copied().unwrap_or(FAR)));
        envelope(&line, &mut out);
        for (y, v) in out.iter().enumerate() {
            if let Some(s) = d.get_mut(y * w + x) {
                *s = *v;
            }
        }
    }
    for row in d.chunks_mut(w.max(1)) {
        envelope(row, &mut out);
        for (s, v) in row.iter_mut().zip(&out) {
            *s = *v;
        }
    }
    d
}

/// One line of the distance transform: for each place q, the least of (q − p)² + f(p) over
/// every place p, from the parabolas under all the others.
fn envelope(f: &[f64], out: &mut Vec<f64>) {
    out.clear();
    let at = |p: usize| f.get(p).copied().unwrap_or(FAR);
    // The parabolas underneath, by where each is lowest, and from where on along the line.
    let mut v: Vec<usize> = Vec::with_capacity(f.len());
    let mut z: Vec<f64> = Vec::with_capacity(f.len());
    for q in 0..f.len() {
        let qf = q as f64;
        loop {
            let Some(&p) = v.last() else {
                v.push(q);
                z.push(f64::NEG_INFINITY);
                break;
            };
            let pf = p as f64;
            let s = ((at(q) + qf * qf) - (at(p) + pf * pf)) / (2.0 * (qf - pf));
            if z.last().is_some_and(|&from| s <= from) && v.len() > 1 {
                v.pop();
                z.pop();
                continue;
            }
            v.push(q);
            z.push(s);
            break;
        }
    }
    let mut k = 0;
    for q in 0..f.len() {
        let qf = q as f64;
        while z.get(k + 1).is_some_and(|&next| next < qf) {
            k += 1;
        }
        let p = v.get(k).copied().unwrap_or(q);
        out.push((qf - p as f64).powi(2) + at(p));
    }
}

/// A colour's everyday name, with how dark or light it is: "dark blue", "light green".
pub fn colour_name(c: [u8; 3]) -> String {
    let base = super::mats::colour_name(c);
    let [r, g, b] = c.map(|v| f64::from(v) / 255.0);
    let l = (r.max(g).max(b) + r.min(g).min(b)) / 2.0;
    match base {
        "black" | "white" | "brown" => base.to_owned(),
        _ if base.starts_with("light ") => base.to_owned(),
        _ if l < 0.3 => format!("dark {base}"),
        _ if l > 0.75 => format!("light {base}"),
        _ => base.to_owned(),
    }
}

/// A layer's name, by its place from the bottom: "Layer 1, dark blue".
pub fn layer_name(k: usize, colour: [u8; 3]) -> String {
    format!("Layer {}, {}", k + 1, colour_name(colour))
}

impl Design {
    /// Make a picture into layers of vinyl, as its layer settings have it: a shape for each
    /// layer, in its colour and named after it, over the picture and just in front of it, the
    /// bottom layer first. They're grouped with the picture, which is hidden so it doesn't
    /// print but stays to make them again from. Returns the layers' ids, the bottom one first,
    /// or None when there's nothing to make.
    pub fn picture_layers(&mut self, id: u64) -> Option<Vec<u64>> {
        let pic = self.get(id)?.clone();
        let Kind::Image(p) = &pic.kind else { return None };
        let made = separate(p, (pic.sx, pic.sy));
        let m = pic.matrix();
        let mut ids = Vec::new();
        for layer in made.layers.iter().filter(|l| !l.d.is_empty()) {
            let (d, c) = geom::centred(&layer.d);
            let name = layer_name(ids.len(), layer.colour);
            let shape = Shape { name, rotation: pic.rotation, sx: pic.sx, sy: pic.sy, group: pic.group, ..Shape::new(Kind::Path { d }, m.apply(c)) };
            let new = self.add(shape);
            if let Some(s) = self.get_mut(new) {
                s.colour = layer.colour;
            }
            ids.push(new);
        }
        if ids.is_empty() {
            return None;
        }
        let (layers, rest): (Vec<Shape>, Vec<Shape>) = std::mem::take(&mut self.shapes).into_iter().partition(|s| ids.contains(&s.id));
        self.shapes = rest;
        let at = self.shapes.iter().position(|s| s.id == id).map_or(self.shapes.len(), |i| i + 1);
        self.shapes.splice(at..at, layers);
        if let Some(s) = self.get_mut(id) {
            s.hidden = true;
        }
        if pic.group.is_none() {
            let all: Vec<u64> = std::iter::once(id).chain(ids.iter().copied()).collect();
            self.group(&all);
        }
        Some(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::MM_PER_INCH;
    use crate::design::geom::{Point, Poly};
    use crate::design::picture::tests::png;
    use crate::design::picture::{Background, Removal};

    const WHITE: [u8; 4] = [255, 255, 255, 255];
    const NAVY: [u8; 4] = [20, 30, 90, 255];
    const YELLOW: [u8; 4] = [240, 200, 40, 255];
    const RED: [u8; 4] = [200, 30, 30, 255];

    fn rgb(c: [u8; 4]) -> [u8; 3] {
        [c[0], c[1], c[2]]
    }

    /// A badge of three flat colours on white, 24 × 16 mm at ten pixels to the millimetre: a
    /// navy panel 22 × 14 mm, a yellow square 10 mm across on it, and a red bar 6 × 4 mm half
    /// on the yellow and half on the navy. The white round it is taken out.
    fn badge() -> Picture {
        let img = RgbaImage::from_fn(240, 160, |x, y| {
            image::Rgba(if (110..170).contains(&x) && (60..100).contains(&y) {
                RED
            } else if (30..130).contains(&x) && (30..130).contains(&y) {
                YELLOW
            } else if (10..230).contains(&x) && (10..150).contains(&y) {
                NAVY
            } else {
                WHITE
            })
        });
        let mut p = Picture::from_bytes(png(&img, Some(MM_PER_INCH * 10.0))).unwrap();
        p.background = Background { remove: Removal::Edges, ..Background::default() };
        p.layers.colours = 3;
        p
    }

    /// The area inside an outline, holes taken away.
    fn area(d: &[El]) -> f64 {
        geom::flatten(d, 0.01).iter().map(|p| p.area2() / 2.0).sum()
    }

    fn polys(l: &Layer) -> Vec<Poly> {
        geom::flatten(&l.d, 0.01)
    }

    fn inside(l: &Layer, p: Point) -> bool {
        geom::inside(&polys(l), p)
    }

    fn near(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn three_flat_colours_make_three_layers_of_their_own_areas() {
        let mut p = badge();
        let pal = p.palette().unwrap();
        assert_eq!(pal.found.iter().map(|f| (f.colour, f.pixels)).collect::<Vec<_>>(), [(rgb(NAVY), 19200), (rgb(YELLOW), 9200), (rgb(RED), 2400)]);
        assert_eq!(pal.total(), 30800, "the white round it is left out");
        p.layers.stacked = false;
        let s = separate(&p, (1.0, 1.0));
        assert_eq!(s.total, 30800);
        assert!(!s.ordered && s.dropped.is_empty());
        // The colour covering most at the bottom.
        assert_eq!(s.layers.iter().map(|l| l.colour).collect::<Vec<_>>(), [rgb(NAVY), rgb(YELLOW), rgb(RED)]);
        assert_eq!(s.layers.iter().map(|l| l.pixels).collect::<Vec<_>>(), [19200, 9200, 2400]);
        // Each only where it is: the navy round a hole where the others are.
        for (l, want) in s.layers.iter().zip([308.0 - 116.0, 100.0 - 8.0, 24.0]) {
            assert!(near(area(&l.d), want, want * 0.01), "{:?}: {} mm², not {want}", l.colour, area(&l.d));
        }
        assert_eq!(s.layers.iter().map(|l| l.outlines).collect::<Vec<_>>(), [2, 1, 1]);
        // Asked for more colours than it has, it still has three.
        p.layers.colours = 6;
        assert_eq!(separate(&p, (1.0, 1.0)).layers.len(), 3);
        assert_eq!(layer_name(0, rgb(NAVY)), "Layer 1, dark blue");
        assert_eq!(colour_name(rgb(YELLOW)), "yellow");
    }

    #[test]
    fn stacked_layers_go_under_the_ones_above_them_and_past_their_edges() {
        let p = badge();
        assert!(p.layers.stacked && p.layers.overlap == 0.5, "stacked, half a millimetre over, unless changed");
        let s = separate(&p, (1.0, 1.0));
        let [navy, yellow, red] = &s.layers[..] else { panic!("{} layers", s.layers.len()) };
        // The red is as it is. The yellow takes in the red bar, grown by half a millimetre with
        // round corners where it's off the yellow; the navy all of the panel, in one piece.
        assert!(near(area(&red.d), 24.0, 0.3), "{}", area(&red.d));
        let grown = 4.5 * 5.0 - 2.0 * (1.0 - std::f64::consts::FRAC_PI_4) * 0.25;
        assert!(near(area(&yellow.d), 100.0 + grown, 1.0), "{}", area(&yellow.d));
        assert!(near(area(&navy.d), 308.0, 1.5) && navy.outlines == 1, "{} in {}", area(&navy.d), navy.outlines);
        // The bar's corners and edges are under the yellow and the navy, and the yellow reaches
        // the overlap past its edges, but no further. The picture's middle is (0, 0): the bar
        // runs from -1 to 5 mm across and -2 to 2 down.
        for corner in [(-1.0, -2.0), (5.0, -2.0), (5.0, 2.0), (-1.0, 2.0)] {
            assert!(inside(yellow, corner) && inside(navy, corner), "{corner:?}");
        }
        for (under, past) in [((5.4, 0.0), (5.7, 0.0)), ((3.0, -2.4), (3.0, -2.7)), ((3.0, 2.4), (3.0, 2.7))] {
            assert!(inside(yellow, under) && !inside(yellow, past), "{under:?} {past:?}");
        }
        for p in polys(red).iter().chain(&polys(yellow)).flat_map(|p| &p.pts) {
            assert!(inside(navy, *p), "{p:?} is off the navy");
        }
        // With no overlap, it's only the bar.
        let mut exact = p.clone();
        exact.layers.overlap = 0.0;
        let s = separate(&exact, (1.0, 1.0));
        assert!(near(area(&s.layers[1].d), 100.0 + 16.0, 1.0), "{}", area(&s.layers[1].d));
        assert!(!inside(&s.layers[1], (5.4, 0.0)));
        // The overlap is in millimetres on the mat: the picture made twice as big reaches the
        // same half a millimetre past the bar, half as many pixels.
        let big = separate(&p, (2.0, 2.0));
        let b = geom::Bounds::of_polys(&polys(&big.layers[1])).unwrap();
        assert!(near(b.x1 * 2.0, 10.5, 0.1), "{b:?}");
        // A piece of a layer above that doesn't touch a layer isn't put under it: a red spot on
        // the navy is under the navy but not the yellow.
        let img = RgbaImage::from_fn(240, 160, |x, y| {
            image::Rgba(if (180..200).contains(&x) && (110..130).contains(&y) {
                RED
            } else if (30..130).contains(&x) && (30..130).contains(&y) {
                YELLOW
            } else if (10..230).contains(&x) && (10..150).contains(&y) {
                NAVY
            } else {
                WHITE
            })
        });
        let mut spot = Picture::from_bytes(png(&img, Some(MM_PER_INCH * 10.0))).unwrap();
        spot.background = Background { remove: Removal::Edges, ..Background::default() };
        spot.layers.colours = 3;
        let s = separate(&spot, (1.0, 1.0));
        assert_eq!(s.layers.iter().map(|l| l.colour).collect::<Vec<_>>(), [rgb(NAVY), rgb(YELLOW), rgb(RED)]);
        assert!(near(area(&s.layers[1].d), 100.0, 0.5) && s.layers[1].outlines == 1, "{}", area(&s.layers[1].d));
        assert!(inside(&s.layers[0], (7.0, 4.0)) && near(area(&s.layers[0].d), 308.0, 1.5));
    }

    #[test]
    fn side_by_side_layers_meet_without_overlapping() {
        let mut p = badge();
        p.layers.stacked = false;
        let s = separate(&p, (1.0, 1.0));
        // Every pixel's middle, in one layer and no more: the right one.
        let (mut doubled, mut wrong, mut count) = (0, 0, 0);
        let want = |x: u32, y: u32| {
            if (110..170).contains(&x) && (60..100).contains(&y) {
                Some(2)
            } else if (30..130).contains(&x) && (30..130).contains(&y) {
                Some(1)
            } else if (10..230).contains(&x) && (10..150).contains(&y) {
                Some(0)
            } else {
                None
            }
        };
        let all: Vec<Vec<Poly>> = s.layers.iter().map(polys).collect();
        for y in 0..160 {
            for x in 0..240 {
                let at = (f64::from(x) / 10.0 + 0.05 - 12.0, f64::from(y) / 10.0 + 0.05 - 8.0);
                let ins: Vec<usize> = all.iter().enumerate().filter(|(_, p)| geom::inside(p, at)).map(|(k, _)| k).collect();
                count += 1;
                if ins.len() > 1 {
                    doubled += 1;
                }
                if ins.first().copied() != want(x, y) || ins.len() > 1 {
                    wrong += 1;
                }
            }
        }
        assert_eq!(doubled, 0, "no pixel is in two layers");
        assert!(wrong * 1000 < count, "{wrong} of {count} pixels in the wrong layer");
        let sum: f64 = s.layers.iter().map(|l| area(&l.d)).sum();
        assert!(near(sum, 308.0, 1.0), "together they're the panel: {sum}");
    }

    #[test]
    fn colours_can_be_left_out_merged_and_put_in_order() {
        let mut p = badge();
        p.layers.stacked = false;
        // The yellow left out: its pixels go to the nearest colour kept, the red.
        p.layers.dropped = vec![rgb(YELLOW)];
        let s = separate(&p, (1.0, 1.0));
        assert_eq!(s.dropped, [Found { colour: rgb(YELLOW), pixels: 9200 }]);
        assert_eq!(s.layers.iter().map(|l| (l.colour, l.pixels)).collect::<Vec<_>>(), [(rgb(NAVY), 19200), (rgb(RED), 11600)]);
        assert!(near(area(&s.layers[1].d), 116.0, 1.0), "{}", area(&s.layers[1].d));
        // The red merged into the navy: one layer of both, in the navy.
        p.layers.dropped.clear();
        p.layers.merged = vec![(rgb(RED), rgb(NAVY))];
        let s = separate(&p, (1.0, 1.0));
        assert_eq!(s.layers.len(), 2);
        assert_eq!((s.layers[0].colour, s.layers[0].found.clone(), s.layers[0].pixels), (rgb(NAVY), vec![rgb(NAVY), rgb(RED)], 21600));
        assert!(near(area(&s.layers[0].d), 308.0 - 100.0 + 8.0, 1.5), "{}", area(&s.layers[0].d));
        // And the yellow into that: one layer, the whole panel.
        p.layers.merged.push((rgb(YELLOW), rgb(RED)));
        let s = separate(&p, (1.0, 1.0));
        assert_eq!(s.layers.len(), 1);
        assert!(near(area(&s.layers[0].d), 308.0, 1.5) && s.layers[0].outlines == 1);
        // In an order of your own: the yellow at the bottom, then the red, then the rest.
        p.layers.merged.clear();
        p.layers.order = vec![rgb(YELLOW), rgb(RED)];
        let s = separate(&p, (1.0, 1.0));
        assert!(s.ordered);
        assert_eq!(s.layers.iter().map(|l| l.colour).collect::<Vec<_>>(), [rgb(YELLOW), rgb(RED), rgb(NAVY)]);
        // Leaving every colour out leaves none out; colours the picture hasn't are no matter.
        p.layers.order.clear();
        p.layers.dropped = vec![rgb(NAVY), rgb(YELLOW), rgb(RED)];
        p.layers.merged = vec![([1, 2, 3], rgb(NAVY))];
        let s = separate(&p, (1.0, 1.0));
        assert_eq!(s.layers.len(), 3);
        assert!(s.dropped.is_empty());
    }

    #[test]
    fn specks_go_to_the_colour_round_them() {
        // The badge with a scatter of red dots, two pixels square, on the navy.
        let img = RgbaImage::from_fn(240, 160, |x, y| {
            let dot = (200..220).contains(&x) && (20..140).contains(&y) && x % 6 < 2 && y % 6 < 2;
            image::Rgba(if dot || (110..170).contains(&x) && (60..100).contains(&y) {
                RED
            } else if (30..130).contains(&x) && (30..130).contains(&y) {
                YELLOW
            } else if (10..230).contains(&x) && (10..150).contains(&y) {
                NAVY
            } else {
                WHITE
            })
        });
        let mut p = Picture::from_bytes(png(&img, Some(MM_PER_INCH * 10.0))).unwrap();
        p.background = Background { remove: Removal::Edges, ..Background::default() };
        p.layers = Layers { colours: 3, stacked: false, ..Layers::default() };
        let s = separate(&p, (1.0, 1.0));
        assert_eq!(s.layers[2].colour, rgb(RED));
        assert_eq!((s.layers[2].outlines, s.layers[2].pixels), (1, 2400), "only the bar");
        assert_eq!(s.layers[0].outlines, 2, "the navy has no holes where the dots were");
        // Allowed pieces that small, the dots are kept.
        p.layers.smallest = 0.0;
        p.trace.detail = 100.0;
        let s = separate(&p, (1.0, 1.0));
        assert!(s.layers[2].outlines > 20, "{}", s.layers[2].outlines);
    }

    #[test]
    fn the_same_picture_gives_the_same_layers_every_time() {
        let a = separate(&badge(), (1.0, 1.0));
        assert_eq!(separate(&badge(), (1.0, 1.0)), a);
        // A busier picture: soft shading and a fixed scatter of noise, in five colours.
        let img = RgbaImage::from_fn(300, 200, |x, y| {
            let noise = ((x * 7919 + y * 104_729) % 61) as u8;
            let r = (x * 255 / 300) as u8;
            let g = (y * 255 / 200) as u8;
            let b = (((x + y) * 97) % 256) as u8;
            image::Rgba([r.saturating_add(noise), g.saturating_sub(noise / 2), b, 255])
        });
        let file = png(&img, None);
        let make = || {
            let mut p = Picture::from_bytes(file.clone()).unwrap();
            p.layers.colours = 5;
            separate(&p, (1.0, 1.0))
        };
        let first = make();
        assert_eq!(first.layers.len(), 5);
        for _ in 0..3 {
            assert_eq!(make(), first);
        }
    }

    #[test]
    fn made_layers_go_over_the_picture_grouped_with_it_and_it_hidden() {
        let mut d = Design::default();
        let before = d.add(Shape::new(Kind::Ellipse { w: 5.0, h: 5.0 }, (10.0, 10.0)));
        let pic = d.add(picture::shape(badge(), "Badge"));
        let after = d.add(Shape::new(Kind::Ellipse { w: 5.0, h: 5.0 }, (200.0, 10.0)));
        {
            let s = d.get_mut(pic).unwrap();
            (s.x, s.y) = (100.0, 80.0);
        }
        let layers = d.picture_layers(pic).unwrap();
        assert_eq!(layers.len(), 3);
        let order: Vec<u64> = d.shapes.iter().map(|s| s.id).collect();
        assert_eq!(order, [before, pic, layers[0], layers[1], layers[2], after], "just in front of the picture, the bottom first");
        let names: Vec<&str> = layers.iter().map(|id| d.get(*id).unwrap().name.as_str()).collect();
        assert_eq!(names, ["Layer 1, dark blue", "Layer 2, yellow", "Layer 3, red"]);
        let colours: Vec<[u8; 3]> = layers.iter().map(|id| d.get(*id).unwrap().colour).collect();
        assert_eq!(colours, [rgb(NAVY), rgb(YELLOW), rgb(RED)]);
        assert!(d.get(pic).unwrap().hidden, "the picture is hidden, not deleted");
        assert_eq!(d.units(&[pic]).len(), 1);
        assert_eq!(d.with_groups(&[pic]).len(), 4, "grouped with the picture");
        // Where the colours are in the picture: the panel's 22 × 14 mm in its middle.
        let b = d.get(layers[0]).unwrap().bounds().unwrap();
        assert!(near(b.w(), 22.0, 0.1) && near(b.h(), 14.0, 0.1) && near(b.center().0, 100.0, 0.1) && near(b.center().1, 80.0, 0.1), "{b:?}");
        let bar = d.get(layers[2]).unwrap().bounds().unwrap();
        assert!(near(bar.x0, 99.0, 0.1) && near(bar.y1, 82.0, 0.1), "{bar:?}");
        // The layers are cut as they are: the hidden picture isn't printed.
        assert!(!crate::design::print::prints(&d));
        // A picture that's all background makes nothing.
        let blank = Picture::from_bytes(png(&RgbaImage::from_pixel(10, 10, image::Rgba(WHITE)), None)).unwrap();
        let mut blank_shape = picture::shape(blank, "Blank");
        if let Kind::Image(p) = &mut blank_shape.kind {
            p.background = Background { remove: Removal::Edges, ..Background::default() };
        }
        let blank = d.add(blank_shape);
        assert!(d.picture_layers(blank).is_none());
        assert!(!d.get(blank).unwrap().hidden);
    }

    #[test]
    fn the_layer_settings_save_with_the_picture() {
        let mut p = badge();
        p.layers = Layers::default();
        let json = serde_json::to_string(&p).unwrap();
        assert!(!json.contains("layers"), "nothing saved until they're changed");
        p.layers = Layers { colours: 3, stacked: false, dropped: vec![rgb(RED)], order: vec![rgb(YELLOW)], ..Layers::default() };
        let json = serde_json::to_string(&p).unwrap();
        assert!(
            json.contains(r#""layers":{"colours":3,"stacked":false,"overlap":0.5,"smallest":2.0,"dropped":[[200,30,30]],"order":[[240,200,40]]}"#),
            "{json}"
        );
        let back: Picture = serde_json::from_str(&json).unwrap();
        assert_eq!(back, p);
        let partial: Layers = serde_json::from_str(r#"{"colours":5}"#).unwrap();
        assert_eq!(partial, Layers { colours: 5, ..Layers::default() });
    }

    #[test]
    fn distances_are_to_the_nearest_pixel_on() {
        let (w, h) = (9, 7);
        let mut on = vec![false; w * h];
        on[3 * w + 4] = true;
        on[w] = true;
        let d = distances(&on, w, h);
        for y in 0..h {
            for x in 0..w {
                let want = [(4i64, 3i64), (0, 1)].iter().map(|&(px, py)| (x as i64 - px).pow(2) + (y as i64 - py).pow(2)).min().unwrap();
                assert_eq!(d[y * w + x], want as f64, "({x}, {y})");
            }
        }
        assert!(distances(&[false; 4], 2, 2).iter().all(|&v| v >= FAR));
    }
}
