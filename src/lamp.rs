//! The scanner's lamp: how its light falls across the glass, so scans can be read as if it lit
//! everything evenly.
//!
//! A flatbed's lamp is a bar that spans the glass's short side and travels down its long side,
//! one row of the scan at a time. So the light is modelled the way it arises:
//!
//! - **across** the glass, along the bar: the bar's own pattern, the same on every row (its
//!   LEDs, its light guide fading towards the ends);
//! - **down** the glass, as the bar travels: the lamp warming or dimming, and the sheet's
//!   distance from the glass, which the lid's pressure sets (a lamp like this loses light
//!   quickly where paper lifts);
//! - a small **twist** for what neither covers alone, such as one corner lifting more than
//!   the others. A bowl pressed in from the middle splits into an across part and a down part,
//!   so it needs no more than that.
//!
//! Across and down are smoothing cubic splines, the twist a few low-order terms, all fitted
//! to the logarithm of the light so the three multiply. The white seen round what's being
//! measured (the bare paper round a chart's cards, the lid round cards on the glass) settles
//! all three: its top and bottom edges cross every point along the bar, and its sides every
//! point down the glass. A [calibration](LampMap) from a blank sheet over the whole glass
//! measures the across pattern far more finely, averaged over every row; with it, each scan
//! only measures down and twist afresh, since the lamp's warmth and the sheet's flatness
//! change from scan to scan.

use serde::{Deserialize, Serialize};

use crate::colorcal::{EIGHT_BITS, ScanImage, bits_of, enc, level, lin, median, trimmed_mean};

/// Light that varies more than this over the glass is more than a lamp's own: usually an open
/// lid or a sheet that isn't flat. Without a calibration it's left alone unless asked to even
/// out any amount.
pub const MAX_UNEVENNESS: f64 = 0.08;

/// Knots of the across spline: this many over the glass's width when measured from a scan's
/// edges, and twice as many from a blank sheet.
const ACROSS_KNOTS: f64 = 36.0;
/// Knots of the down spline over the glass's length: what's down the glass changes slowly.
const DOWN_KNOTS: f64 = 12.0;

/// Solves `a`·x = `b` by elimination, largest pivot first. None when `a` is singular.
fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    let size = a.iter().enumerate().map(|(k, row)| row.get(k).copied().unwrap_or(0.0).abs()).fold(0.0, f64::max);
    if size <= 0.0 || a.len() != n {
        return None;
    }
    for k in 0..n {
        let at = |a: &[Vec<f64>], r: usize| a.get(r).and_then(|row| row.get(k)).copied().unwrap_or(0.0).abs();
        let p = (k..n).max_by(|&i, &j| at(&a, i).total_cmp(&at(&a, j)))?;
        a.swap(k, p);
        b.swap(k, p);
        let (done, rest) = a.split_at_mut(k + 1);
        let (b_done, b_rest) = b.split_at_mut(k + 1);
        let (prow, pb) = (done.last()?, *b_done.last()?);
        let pivot = *prow.get(k)?;
        if pivot.abs() < 1e-12 * size {
            return None;
        }
        for (row, rb) in rest.iter_mut().zip(b_rest.iter_mut()) {
            let f = row.get(k).copied().unwrap_or(0.0) / pivot;
            if f != 0.0 {
                for (x, p) in row.iter_mut().zip(prow).skip(k) {
                    *x -= f * p;
                }
                *rb -= f * pb;
            }
        }
    }
    let mut x = vec![0.0; n];
    for k in (0..n).rev() {
        let row = a.get(k)?;
        let known: f64 = row.iter().zip(&x).skip(k + 1).map(|(r, v)| r * v).sum();
        *x.get_mut(k)? = (b.get(k)? - known) / row.get(k)?;
    }
    Some(x)
}

/// The cubic B-spline basis over knots `step` apart from 0, `count` functions in all: the
/// first of the four that are non-zero at `x`, and their values. Past the ends, the end values.
fn basis(step: f64, count: usize, x: f64) -> (usize, [f64; 4]) {
    let spans = count.saturating_sub(3).max(1);
    let t = (x / step.max(1e-9)).clamp(0.0, spans as f64);
    let i = (t.floor() as usize).min(spans - 1);
    let u = t - i as f64;
    let (u2, u3) = (u * u, u * u * u);
    (i, [(1.0 - u).powi(3) / 6.0, (3.0 * u3 - 6.0 * u2 + 4.0) / 6.0, (-3.0 * u3 + 3.0 * u2 + 3.0 * u + 1.0) / 6.0, u3 / 6.0])
}

/// How many spline functions cover `0..=length` with knots `step` apart.
fn spline_count(length: f64, step: f64) -> usize {
    (length / step.max(1e-9)).ceil().max(1.0) as usize + 3
}

/// A cubic spline along one direction of the glass, per channel: the log of the light.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// Knots this many scan pixels apart, from 0.
    pub step: f64,
    /// Per channel, the spline's coefficients.
    pub coef: [Vec<f64>; 3],
}

impl Profile {
    fn at(&self, x: f64) -> [f64; 3] {
        let mut out = [0.0; 3];
        for (o, coef) in out.iter_mut().zip(&self.coef) {
            let (i, w) = basis(self.step, coef.len(), x);
            *o = coef.iter().skip(i).zip(w).map(|(c, w)| c * w).sum();
        }
        out
    }
}

/// Scan positions for the twist, measured from the middle of the samples in units of their
/// spread, so its terms stay in proportion.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Frame {
    origin: (f64, f64),
    scale: (f64, f64),
}

impl Frame {
    fn of(points: &[(f64, f64)]) -> Self {
        let (lo, hi) = points
            .iter()
            .fold(((f64::MAX, f64::MAX), (f64::MIN, f64::MIN)), |(lo, hi), p| ((lo.0.min(p.0), lo.1.min(p.1)), (hi.0.max(p.0), hi.1.max(p.1))));
        let origin = ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0);
        Self { origin, scale: (((hi.0 - lo.0) / 2.0).max(1.0), ((hi.1 - lo.1) / 2.0).max(1.0)) }
    }

    /// The twist's terms at `p`: 1, u·v, u²·v, u·v², u²·v² (a bowl falls further in its corners
    /// than across and down alone give), and, when the across pattern is fixed by a
    /// calibration, u and u² too, for a bar a little brighter at one end than it was then.
    fn twist(&self, p: (f64, f64), fixed_across: bool) -> Vec<f64> {
        let (u, v) = ((p.0 - self.origin.0) / self.scale.0, (p.1 - self.origin.1) / self.scale.1);
        let mut t = vec![1.0, u * v, u * u * v, u * v * v, u * u * v * v];
        if fixed_across {
            t.extend([u, u * u]);
        }
        t
    }
}

/// The across pattern: fitted with knots `step` apart, or fixed by a calibration (scan x
/// times `scale` is the calibration's x).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Across<'a> {
    Fit { step: f64 },
    Fixed { profile: &'a Profile, scale: f64 },
}

impl Across<'_> {
    /// Fitted from the white round the edges of a scan `width` pixels wide.
    pub(crate) fn from_edges(width: f64) -> Self {
        Self::Fit { step: width / ACROSS_KNOTS }
    }
}

/// The second differences of `n` spline coefficients, as a penalty matrix (Dᵀ·D) added at
/// `offset` with weight `weight`, plus a trace of `ridge` so a level shared with another
/// spline is settled.
fn add_penalty(m: &mut [Vec<f64>], offset: usize, n: usize, weight: f64, ridge: f64) {
    for j in 0..n.saturating_sub(2) {
        let d = [(j, 1.0), (j + 1, -2.0), (j + 2, 1.0)];
        for &(a, da) in &d {
            for &(b, db) in &d {
                if let Some(v) = m.get_mut(offset + a).and_then(|row| row.get_mut(offset + b)) {
                    *v += weight * da * db;
                }
            }
        }
    }
    for j in 0..n {
        if let Some(v) = m.get_mut(offset + j).and_then(|row| row.get_mut(offset + j)) {
            *v += ridge;
        }
    }
}

/// A scan wider than it's tall was turned after scanning: the glass is taller than it's wide,
/// and its lamp's bar spans the width. Positions and sizes as the glass has them.
fn upright(p: (f64, f64), turned: bool) -> (f64, f64) {
    if turned { (p.1, p.0) } else { p }
}

/// The scanner's lamp as it falls on something evenly white, across a scan.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Lamp {
    /// Whether the scan was turned (see [`upright`]); everything else is as the glass has it.
    turned: bool,
    frame: Frame,
    across: Profile,
    /// Scan x to `across`'s x.
    across_scale: f64,
    down: Profile,
    /// Per channel, the twist's weights.
    twist: [Vec<f64>; 3],
    fixed_across: bool,
    /// Each channel's average light over the samples: what an even lamp would give.
    pub mean: [f64; 3],
    /// Each channel's least and most light over the samples. The light elsewhere is held to
    /// half as much again either side, rather than trusted to carry on curving where there
    /// were no samples at all.
    range: [(f64, f64); 3],
    /// The white as scanned (levels, 0 to 255): the middle of the samples.
    pub white: [f64; 3],
    /// How much the light varies over the samples, as a share of it.
    pub unevenness: f64,
    /// How far the samples typically stray from the model, as a share of the light: patchy
    /// light that evening out can't follow.
    pub patchiness: f64,
    /// The share of the samples left out as not the white (specks, shadows, the lid).
    pub left_out: f64,
}

impl Lamp {
    /// From samples of the white, (scan pixel, levels), on a scan `size` pixels (width,
    /// height). Specks, shadows and anything else that isn't the white are found by how far
    /// they stray from the light round them, so a lamp that fades a long way is still followed
    /// all the way.
    pub(crate) fn fit(samples: &[((f64, f64), [f64; 3])], size: (f64, f64), across: Across) -> Option<Self> {
        const MIN_SAMPLES: usize = 12;
        if samples.len() < MIN_SAMPLES {
            return None;
        }
        let turned = size.0 > size.1;
        let size = upright(size, turned);
        let points: Vec<(f64, f64)> = samples.iter().map(|(p, _)| upright(*p, turned)).collect();
        let light: Vec<[f64; 3]> = samples.iter().map(|(_, v)| v.map(lin)).collect();
        let frame = Frame::of(&points);
        let (fixed, across_scale, mut across_profile) = match across {
            Across::Fixed { profile, scale } => (true, scale, profile.clone()),
            Across::Fit { step } => (false, 1.0, Profile { step, coef: [vec![0.0; spline_count(size.0, step)], vec![], vec![]] }),
        };
        let na = if fixed { 0 } else { across_profile.coef.first().map_or(0, Vec::len) };
        let down_step = size.1 / DOWN_KNOTS;
        let nb = spline_count(size.1, down_step);
        let nt = frame.twist((0.0, 0.0), fixed).len();
        let n = na + nb + nt;
        // Each sample's row: its non-zero entries (index, value).
        let rows: Vec<Vec<(usize, f64)>> = points
            .iter()
            .map(|&(x, y)| {
                let mut row = Vec::with_capacity(12);
                if !fixed {
                    let (i, w) = basis(across_profile.step, na, x);
                    row.extend(w.iter().enumerate().map(|(k, w)| (i + k, *w)));
                }
                let (i, w) = basis(down_step, nb, y);
                row.extend(w.iter().enumerate().map(|(k, w)| (na + i + k, *w)));
                row.extend(frame.twist((x, y), fixed).into_iter().enumerate().map(|(k, t)| (na + nb + k, t)));
                row
            })
            .collect();
        // What the fit is asked to give: the log of the light, less a fixed across pattern.
        let targets: Vec<[f64; 3]> = points
            .iter()
            .zip(&light)
            .map(|(p, l)| {
                let known = if fixed { across_profile.at(p.0 * across_scale) } else { [0.0; 3] };
                let mut t = [0.0; 3];
                for ((t, l), k) in t.iter_mut().zip(l).zip(known) {
                    *t = l.max(1e-4).ln() - k;
                }
                t
            })
            .collect();

        let mut keep = vec![true; samples.len()];
        let mut solution: [Vec<f64>; 3] = Default::default();
        let mut patchiness = 0.0;
        for round in 0..4 {
            let kept = keep.iter().filter(|k| **k).count();
            if kept < MIN_SAMPLES {
                return None;
            }
            let mut m = vec![vec![0.0; n]; n];
            let mut rhs = [vec![0.0; n], vec![0.0; n], vec![0.0; n]];
            for ((row, t), _) in rows.iter().zip(&targets).zip(&keep).filter(|(_, k)| **k) {
                for &(a, va) in row {
                    if let Some(m_row) = m.get_mut(a) {
                        for &(b, vb) in row {
                            if let Some(v) = m_row.get_mut(b) {
                                *v += va * vb;
                            }
                        }
                    }
                    for (r, t) in rhs.iter_mut().zip(t) {
                        if let Some(v) = r.get_mut(a) {
                            *v += va * t;
                        }
                    }
                }
            }
            // Smooth splines, held where the samples leave them free; the level is the twist's.
            let block = |from: usize, len: usize| -> f64 {
                (from..from + len).map(|i| m.get(i).and_then(|r| r.get(i)).copied().unwrap_or(0.0)).sum::<f64>() / len.max(1) as f64
            };
            let (wa, wb) = (block(0, na).max(1e-9), block(na, nb).max(1e-9));
            add_penalty(&mut m, 0, na, 0.002 * wa, 1e-6 * wa);
            add_penalty(&mut m, na, nb, 0.002 * wb, 1e-6 * wb);
            for (s, r) in solution.iter_mut().zip(rhs) {
                *s = solve(m.clone(), r)?;
            }
            // Each sample's stray from the model, as a share of the light there.
            let model = |row: &[(usize, f64)], p: (f64, f64)| -> f64 {
                solution
                    .iter()
                    .enumerate()
                    .map(|(c, s)| {
                        let known = if fixed { across_profile.at(p.0 * across_scale).get(c).copied().unwrap_or(0.0) } else { 0.0 };
                        (row.iter().map(|&(i, v)| s.get(i).copied().unwrap_or(0.0) * v).sum::<f64>() + known).exp()
                    })
                    .sum()
            };
            let strays: Vec<f64> =
                rows.iter().zip(&points).zip(&light).map(|((r, p), l)| l.iter().sum::<f64>() / model(r, *p).max(1e-9) - 1.0).collect();
            let centre = median(strays.clone())?;
            let typical = 1.4826 * median(strays.iter().map(|r| (r - centre).abs()).collect())?;
            if round == 3 {
                patchiness = typical;
            } else {
                let limit = (3.0 * typical).max(0.015);
                keep = strays.iter().map(|r| (r - centre).abs() <= limit).collect();
            }
        }
        let split = |s: &[f64], from: usize, len: usize| s.iter().skip(from).take(len).copied().collect::<Vec<f64>>();
        if !fixed {
            across_profile.coef = solution.clone().map(|s| split(&s, 0, na));
        }
        let down = Profile { step: down_step, coef: solution.clone().map(|s| split(&s, na, nb)) };
        let twist = solution.map(|s| split(&s, na + nb, nt));
        let mut lamp = Self {
            turned,
            frame,
            across: across_profile,
            across_scale,
            down,
            twist,
            fixed_across: fixed,
            mean: [0.0; 3],
            range: [(f64::MIN, f64::MAX); 3],
            white: [0.0; 3],
            unevenness: 0.0,
            patchiness,
            left_out: keep.iter().filter(|k| !**k).count() as f64 / keep.len().max(1) as f64,
        };
        let kept_light: Vec<[f64; 3]> = points.iter().zip(&keep).filter(|(_, k)| **k).map(|(p, _)| lamp.light(upright(*p, turned))).collect();
        for (c, ((m, r), w)) in lamp.mean.iter_mut().zip(lamp.range.iter_mut()).zip(lamp.white.iter_mut()).enumerate() {
            let values: Vec<f64> = kept_light.iter().map(|l| l.get(c).copied().unwrap_or(0.0)).collect();
            *m = values.iter().sum::<f64>() / values.len().max(1) as f64;
            *r = values.iter().fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
            *w = enc(median(light.iter().zip(&keep).filter(|(_, k)| **k).map(|(l, _)| l.get(c).copied().unwrap_or(0.0)).collect()).unwrap_or(1.0));
            lamp.unevenness = lamp.unevenness.max((r.1 - r.0) / m.max(1e-6));
        }
        Some(lamp)
    }

    /// Whether to even the light out by this: always when the across pattern is calibrated or
    /// when asked to even out any amount, and otherwise when it varies no more than a lamp's
    /// light does.
    pub(crate) fn usable(&self, any_amount: bool) -> bool {
        let lit = self.mean.iter().all(|m| *m > 0.05) && self.range.iter().all(|(lo, _)| *lo > 0.01);
        lit && (self.fixed_across || any_amount || self.unevenness <= MAX_UNEVENNESS)
    }

    /// Linear light at scan point `p`, per channel.
    pub(crate) fn light(&self, p: (f64, f64)) -> [f64; 3] {
        let p = upright(p, self.turned);
        let across = self.across.at(p.0 * self.across_scale);
        let down = self.down.at(p.1);
        let t = self.frame.twist(p, self.fixed_across);
        let mut out = [0.0; 3];
        for (c, o) in out.iter_mut().enumerate() {
            let twist: f64 = self.twist.get(c).map_or(0.0, |w| w.iter().zip(&t).map(|(w, t)| w * t).sum());
            let l = (across.get(c).copied().unwrap_or(0.0) + down.get(c).copied().unwrap_or(0.0) + twist).exp();
            let (lo, hi) = self.range.get(c).copied().unwrap_or((0.0, f64::MAX));
            let span = (hi - lo).max(0.0) / 2.0;
            *o = if lo <= hi { l.clamp((lo - span).max(lo / 2.0), hi + span) } else { l }.max(1e-6);
        }
        out
    }

    /// A reading at scan point `p`, as it would be if the lamp gave the same light everywhere.
    pub(crate) fn even(&self, p: (f64, f64), v: [f64; 3]) -> [f64; 3] {
        let mut out = v;
        for ((o, l), m) in out.iter_mut().zip(self.light(p)).zip(self.mean) {
            *o = enc(lin(*o) * m / l);
        }
        out
    }

    /// How much the light varies along the bar alone, as a share of it, over `0..width`.
    fn across_unevenness(&self, width: f64) -> f64 {
        let xs: Vec<f64> = (0..=200).map(|i| width * f64::from(i) / 200.0).collect();
        (0..3)
            .map(|c| {
                let v: Vec<f64> = xs.iter().map(|x| self.across.at(x * self.across_scale).get(c).copied().unwrap_or(0.0).exp()).collect();
                let (lo, hi) = v.iter().fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(*x), hi.max(*x)));
                (hi - lo) / (v.iter().sum::<f64>() / v.len() as f64).max(1e-9)
            })
            .fold(0.0, f64::max)
    }
}

/// The lamp's pattern across the glass, measured from a blank sheet of a paper laid over the
/// whole glass. Kept with the paper, and used for every scan of it the same size.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LampMap {
    /// When it was made (seconds since 1970).
    pub at: u64,
    /// The blank scan's size in pixels. Scans the same shape line up with it.
    pub width: u32,
    pub height: u32,
    /// The light along the bar, the same on every row: log of the light, its average 0.
    pub across: Profile,
    /// The blank paper as scanned (levels, 0 to 255).
    pub white: [f64; 3],
    /// How much the light varied along the bar, as a share of it.
    pub unevenness: f64,
    /// How much more it varied down the glass on the blank scan.
    pub down: f64,
    /// How patchy the sheet's light was beyond the model.
    pub patchiness: f64,
    /// The share of the scan that wasn't bare paper.
    pub left_out: f64,
}

impl LampMap {
    /// How to read a scan `width` × `height` pixels by this: the calibration's across pattern
    /// and the scale from the scan to it. None when the scan isn't the same shape, as a scan
    /// cropped or of only part of the glass isn't.
    pub(crate) fn across_for(&self, width: f64, height: f64) -> Option<Across<'_>> {
        let (width, height) = upright((width, height), width > height);
        let (w, h) = (f64::from(self.width), f64::from(self.height));
        if w < 1.0 || h < 1.0 || width < 1.0 || height < 1.0 || self.across.coef.iter().any(Vec::is_empty) {
            return None;
        }
        ((width / height) / (w / h) - 1.0).abs().lt(&0.01).then_some(Across::Fixed { profile: &self.across, scale: w / width })
    }
}

/// Measure the lamp from a scan of a blank sheet over the whole glass. Returns the calibration
/// and what it found, in plain sentences.
pub fn calibrate(img: &ScanImage, now: u64) -> Result<(LampMap, Vec<String>), String> {
    let (w, h) = img.dimensions();
    if w < 100 || h < 100 {
        return Err("That scan is too small to calibrate the lamp from.".into());
    }
    // Narrow cells across the glass, where the bar's pattern is, and taller ones down it.
    let (cols, rows) = (144u32, 50u32);
    let mut samples = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let (x0, x1) = (c * w / cols, (c + 1) * w / cols);
            let (y0, y1) = (r * h / rows, (r + 1) * h / rows);
            let mut ch: [Vec<f64>; 3] = Default::default();
            for y in (y0..y1).step_by(2) {
                for x in (x0..x1).step_by(2) {
                    if let Some(p) = img.get_pixel_checked(x, y) {
                        for (v, p) in ch.iter_mut().zip(p.0) {
                            v.push(level(p));
                        }
                    }
                }
            }
            let mut levels = [0.0; 3];
            let mut ok = true;
            for (l, v) in levels.iter_mut().zip(ch.iter_mut()) {
                match trimmed_mean(v) {
                    Some(m) => *l = m,
                    None => ok = false,
                }
            }
            if ok {
                samples.push(((f64::from(x0 + x1) / 2.0, f64::from(y0 + y1) / 2.0), levels));
            }
        }
    }
    let typical = median(samples.iter().map(|(_, v)| v.iter().sum::<f64>() / 3.0).collect()).unwrap_or(0.0);
    if typical < 90.0 {
        return Err("The scan is dark. Lay a blank sheet of the paper over the whole glass, close the lid, and scan again.".into());
    }
    let size = (f64::from(w), f64::from(h));
    let glass = upright(size, w > h);
    let lamp = Lamp::fit(&samples, size, Across::Fit { step: glass.0 / (2.0 * ACROSS_KNOTS) })
        .ok_or("Couldn't make out the lamp's light on that scan. Lay a blank sheet of the paper over the whole glass and scan again.")?;
    if lamp.left_out > 0.4 || lamp.patchiness > 0.05 {
        return Err(
            "Much of the scan isn't evenly white. Lay one blank sheet of the paper over the whole glass, close the lid, and scan again.".into()
        );
    }
    // The across pattern, its average brought to 0: the level is each scan's own.
    let mut across = lamp.across.clone();
    let xs: Vec<f64> = (0..=200).map(|i| glass.0 * f64::from(i) / 200.0).collect();
    for (c, coef) in across.coef.iter_mut().enumerate() {
        let mean = (xs.iter().map(|x| lamp.across.at(*x).get(c).copied().unwrap_or(0.0).exp()).sum::<f64>() / xs.len() as f64).ln();
        for v in coef.iter_mut() {
            *v -= mean;
        }
    }
    let along = lamp.across_unevenness(glass.0);
    let down = (lamp.unevenness - along).max(0.0);
    let map = LampMap {
        at: now,
        width: glass.0 as u32,
        height: glass.1 as u32,
        across,
        white: lamp.white,
        unevenness: along,
        down,
        patchiness: lamp.patchiness,
        left_out: lamp.left_out,
    };
    let [r, g, b] = lamp.white.map(f64::round);
    let mut report = vec![format!("The blank sheet read {r}, {g}, {b} (red, green, blue) under the lamp.")];
    if bits_of(img) < 16 {
        report.push(EIGHT_BITS.into());
    }
    if lamp.white.iter().any(|v| *v >= 252.0) {
        report.push("It read at the very top of the scale, so the scanner may be brightening its scans. Turn off its automatic adjustments, or scan from MagicCraft, which turns them off.".into());
    }
    report.push(format!(
        "Along the scanner's lamp, across the glass, the light varied by {:.1}%. That pattern is the same on every scan, so it's evened out exactly on every scan of this paper from now on.",
        along * 100.0
    ));
    if down >= 0.005 {
        report.push(format!(
            "Down the glass it varied by {:.1}% more, from the lamp warming as it travelled and the sheet's distance from the glass. That changes from scan to scan, so it's measured afresh from the paper round the cards each time.",
            down * 100.0
        ));
    }
    if lamp.patchiness > 0.01 {
        report.push(format!(
            "The light was also patchy, by about {:.0}% from place to place, which usually means the sheet didn't lie flat. Scanning it again, flat, makes a better calibration.",
            lamp.patchiness * 100.0
        ));
    }
    if lamp.left_out >= 0.02 {
        report.push(format!(
            "{:.0}% of the scan wasn't bare paper (the lid past the end of the sheet, or marks on the glass), and was left out.",
            lamp.left_out * 100.0
        ));
    }
    Ok((map, report))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(x: u32, y: u32) -> u32 {
        let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
        h ^= h >> 15;
        h.wrapping_mul(0x2C1B_3C6D)
    }

    /// A lamp bar with a pattern no low-order curve follows: brighter towards one end, fading
    /// at both, with a dim LED partway along.
    fn bar(x: f64, width: f64) -> f64 {
        let u = x / width;
        let ends = 1.0 - 0.12 * (-u / 0.04).exp() - 0.09 * (-(1.0 - u) / 0.05).exp();
        let dim = 1.0 - 0.05 * (-((u - 0.62) / 0.03).powi(2)).exp();
        (1.0 - 0.06 * u) * ends * dim
    }

    /// Down the glass: warming as it goes, and a sheet pressed flat in the middle and lifting
    /// towards its ends, one corner more than the others.
    fn down(x: f64, y: f64, width: f64, height: f64) -> f64 {
        let (u, v) = (2.0 * x / width - 1.0, 2.0 * y / height - 1.0);
        (1.0 + 0.03 * (y / height)) * (1.0 - 0.04 * (u * u + v * v) - 0.02 * u * v * v.max(0.0))
    }

    #[test]
    fn solves_and_refuses_singular_systems() {
        let x = solve(vec![vec![2.0, 1.0], vec![1.0, 3.0]], vec![3.0, 5.0]).unwrap();
        assert!((x[0] - 0.8).abs() < 1e-12 && (x[1] - 1.4).abs() < 1e-12);
        assert!(solve(vec![vec![1.0, 2.0], vec![2.0, 4.0]], vec![1.0, 2.0]).is_none());
    }

    #[test]
    fn the_lamp_is_followed_round_the_edges_however_far_it_fades() {
        // Bare paper round a block of cards, the light fading by a third, with specks of dust
        // and a shadow.
        let (w, h) = (1000.0, 1300.0);
        let truth = |x: f64, y: f64| 0.85 * bar(x, w) * down(x, y, w, h) * (1.0 - 0.2 * x / w);
        let mut samples = Vec::new();
        for y in (10..=1290).step_by(15) {
            for x in (10..=990).step_by(15) {
                let inside = (80..920).contains(&x) && (100..1200).contains(&y);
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
        let lamp = Lamp::fit(&samples, (w, h), Across::Fit { step: w / ACROSS_KNOTS }).unwrap();
        assert!(lamp.unevenness > 0.25, "{}", lamp.unevenness);
        assert!(!lamp.usable(false) && lamp.usable(true));
        assert!(lamp.patchiness < 0.006, "{}", lamp.patchiness);
        // In the middle, where there were no samples, as well as round the edge.
        for (x, y) in [(500.0, 650.0), (620.0, 300.0), (200.0, 1000.0), (980.0, 1280.0), (20.0, 20.0), (620.0, 650.0)] {
            let got = lamp.light((x, y));
            let want = truth(x, y);
            assert!((got[0] / want - 1.0).abs() < 0.01, "at {x}, {y}: {} for {want}", got[0]);
            assert!((got[2] / got[0] - 0.95).abs() < 0.003);
        }
        let grey = |x: f64, y: f64| lamp.even((x, y), [enc(truth(x, y) * 0.2); 3]);
        assert!((grey(980.0, 1280.0)[0] - grey(20.0, 20.0)[0]).abs() < 1.0);
    }

    #[test]
    fn a_blank_sheet_calibrates_the_bar_and_each_scan_measures_the_rest() {
        let (w, h) = (700u32, 960u32);
        let (wf, hf) = (f64::from(w), f64::from(h));
        // A blank sheet a little short of the glass: the lid shows past its end. Dust on the
        // glass.
        let blank = ScanImage::from_fn(w, h, |x, y| {
            let (xf, yf) = (f64::from(x), f64::from(y));
            let k = hash(x, y);
            let mut l = 0.86 * bar(xf, wf) * down(xf, yf, wf, hf);
            if yf > 0.94 * hf {
                l *= 0.8;
            }
            if (300..306).contains(&x) && (200..206).contains(&y) {
                l *= 0.3;
            }
            let jitter = f64::from(k % 3) - 1.0;
            let px = |f: f64| (257.0 * (enc(l * f) + jitter)).round().clamp(0.0, 65535.0) as u16;
            image::Rgb([px(1.0), px(0.97), px(0.93)])
        });
        let (map, report) = calibrate(&blank, 1_796_000_000).unwrap();
        let report = report.join("\n");
        assert!((0.1..0.25).contains(&map.unevenness), "{}", map.unevenness);
        assert!(report.contains("Along the scanner's lamp") && report.contains("wasn't bare paper") && !report.contains("8 bits"), "{report}");
        // The bar's pattern everywhere along it, give or take a smooth bowl across the glass
        // (the blank sheet's own, which each later scan measures afresh).
        let xs: Vec<f64> = (0..=60).map(|i| wf * (0.004 + 0.992 * f64::from(i) / 60.0)).collect();
        let ratio: Vec<f64> = xs.iter().map(|&x| map.across.at(x)[0] - bar(x, wf).ln()).collect();
        let mut m = vec![vec![0.0; 3]; 3];
        let mut r = vec![0.0; 3];
        for (&x, &y) in xs.iter().zip(&ratio) {
            let t = [1.0, x / wf, (x / wf).powi(2)];
            for i in 0..3 {
                for j in 0..3 {
                    m[i][j] += t[i] * t[j];
                }
                r[i] += t[i] * y;
            }
        }
        let q = solve(m, r).unwrap();
        for (&x, &y) in xs.iter().zip(&ratio) {
            let bowl = q[0] + q[1] * x / wf + q[2] * (x / wf).powi(2);
            assert!((y - bowl).abs() < 0.006, "at {x}: {:.4} off the bar's pattern", y - bowl);
        }

        // A later scan, same size, brighter and lifting differently: only the edges are seen.
        let later = |x: f64, y: f64| 0.8 * bar(x, wf) * (1.0 + 0.05 * y / hf) * (1.0 - 0.05 * ((2.0 * x / wf - 1.0).powi(2)));
        let mut edges = Vec::new();
        for y in (5..h).step_by(12) {
            for x in (5..w).step_by(12) {
                let (xf, yf) = (f64::from(x), f64::from(y));
                if (40.0..wf - 40.0).contains(&xf) && (50.0..hf - 60.0).contains(&yf) {
                    continue;
                }
                let l = later(xf, yf);
                edges.push(((xf, yf), [enc(l); 3]));
            }
        }
        let across = map.across_for(wf, hf).unwrap();
        let lamp = Lamp::fit(&edges, (wf, hf), across).unwrap();
        assert!(lamp.usable(false), "a calibrated lamp is always evened out");
        for (x, y) in [(350.0, 480.0), (0.62 * wf, 300.0), (10.0, 900.0), (690.0, 20.0)] {
            let got = lamp.light((x, y))[0];
            assert!((got / later(x, y) - 1.0).abs() < 0.008, "at {x}, {y}: {got} for {}", later(x, y));
        }
        // A scan of another shape can't use it; one at another resolution can.
        assert!(map.across_for(wf, wf).is_none());
        assert!(map.across_for(wf / 2.0, hf / 2.0).is_some());
    }

    #[test]
    fn blank_scans_that_arent_are_refused() {
        let widen = |img: image::RgbImage| image::DynamicImage::ImageRgb8(img).into_rgb16();
        let dark = widen(image::RgbImage::from_pixel(400, 500, image::Rgb([20, 20, 20])));
        assert!(calibrate(&dark, 0).unwrap_err().contains("dark"));
        let busy = widen(image::RgbImage::from_fn(400, 500, |x, y| {
            let v = if (x / 40 + y / 40) % 2 == 0 { 240 } else { 120 };
            image::Rgb([v, v, v])
        }));
        // An 8-bit blank sheet still calibrates, and says it could be finer.
        let even = widen(image::RgbImage::from_pixel(400, 500, image::Rgb([230, 226, 220])));
        assert!(calibrate(&even, 0).unwrap().1.join("\n").contains("8 bits"));
        assert!(calibrate(&busy, 0).is_err());
    }
}
