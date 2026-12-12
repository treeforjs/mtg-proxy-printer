//! The print-and-cut calibration sheet.
//!
//! The sheet carries the usual registration marks plus five targets. Each target has a printed
//! X ruler and Y ruler (ticks every 0.5 mm, from −4 to +4 mm). The cutter slices one line through
//! each ruler exactly where the zero tick would be if printer and cutter agreed. The tick a slit
//! actually crosses is the error: a slit at +0.5 on the X ruler means the cut landed 0.5 mm to the
//! right, so the X offset changes by −0.5 mm.
//!
//! Reading all five targets shows more than one shift: if cuts land right at the top but low at
//! the bottom, the mat's feed is stretching them. A least-squares fit turns the ten readings into
//! a shift plus stretch and skew, which is corrected too when it clearly beats reading noise.

use crate::cutpaths::{Correction, Path};
use crate::layout::PageLayout;

pub const RULER_RANGE_MM: f64 = 4.0;
pub const TICK_STEP_MM: f64 = 0.5;
/// Distance from a target's centre to the start of its ticks.
pub const RULER_GAP_MM: f64 = 5.0;
pub const TICK_LEN_MM: f64 = 2.0;
pub const TICK_LEN_MAJOR_MM: f64 = 3.0;
/// The slit runs from here...
pub const SLIT_START_MM: f64 = 3.5;
/// ...to here, crossing the ticks.
pub const SLIT_END_MM: f64 = 9.5;
/// Rough size of one target, for placement.
pub const TARGET_EXTENT_MM: f64 = 15.0;

/// The card area: the bounding box of every slot's trim.
pub fn card_area(layout: &PageLayout) -> (f64, f64, f64, f64) {
    let x0 = layout.slots.iter().map(|s| s.trim.x).fold(f64::INFINITY, f64::min);
    let y0 = layout.slots.iter().map(|s| s.trim.y).fold(f64::INFINITY, f64::min);
    let x1 = layout.slots.iter().map(|s| s.trim.x2()).fold(f64::NEG_INFINITY, f64::max);
    let y1 = layout.slots.iter().map(|s| s.trim.y2()).fold(f64::NEG_INFINITY, f64::max);
    (x0, y0, x1, y1)
}

/// Five target centres: near the corners of the card area, and its middle.
pub fn target_centres(layout: &PageLayout) -> Vec<(f64, f64)> {
    if layout.slots.is_empty() {
        return Vec::new();
    }
    let (x0, y0, x1, y1) = card_area(layout);
    let inset = 8.0;
    let (left, right) = (x0 + inset, x1 - inset - TARGET_EXTENT_MM);
    let (top, bottom) = (y0 + inset, y1 - inset - TARGET_EXTENT_MM);
    let (cx, cy) = ((x0 + x1) / 2.0 - TARGET_EXTENT_MM / 2.0, (y0 + y1) / 2.0 - TARGET_EXTENT_MM / 2.0);
    vec![(left, top), (right, top), (cx, cy), (left, bottom), (right, bottom)]
}

/// Tick positions relative to a target centre.
pub fn ticks() -> Vec<f64> {
    let n = (RULER_RANGE_MM / TICK_STEP_MM).round() as i32;
    (-n..=n).map(|i| f64::from(i) * TICK_STEP_MM).collect()
}

/// The slits the cutter makes: one through each X ruler, one through each Y ruler.
pub fn target_cut_paths(layout: &PageLayout) -> Vec<Path> {
    let mut paths = Vec::new();
    for (cx, cy) in target_centres(layout) {
        paths.push(vec![(cx, cy + SLIT_START_MM), (cx, cy + SLIT_END_MM)]);
        paths.push(vec![(cx + SLIT_START_MM, cy), (cx + SLIT_END_MM, cy)]);
    }
    paths
}

/// The targets in reading order, as numbered on the sheet.
pub const TARGET_NAMES: [&str; 5] = ["Top left", "Top right", "Middle", "Bottom left", "Bottom right"];

/// Stretch is corrected only when it moves cuts at least this much from one side of the targets
/// to the other. Smaller differences are reading noise (the ticks are 0.5 mm apart).
const STRETCH_THRESHOLD_MM: f64 = 0.3;
/// More than 2% isn't a printer or cutter error: a misread ruler, or a page printed to fit.
const MAX_STRETCH: f64 = 0.02;

/// Where each target is read, in page mm: the X ruler under the vertical slit, the Y ruler
/// beside the horizontal one.
pub fn reading_points(layout: &PageLayout) -> Vec<((f64, f64), (f64, f64))> {
    let mid = (SLIT_START_MM + SLIT_END_MM) / 2.0;
    target_centres(layout).into_iter().map(|(cx, cy)| ((cx, cy + mid), (cx + mid, cy))).collect()
}

/// The result of reading a calibration sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// The calibration to use from now on.
    pub correction: Correction,
    /// Whether stretch or skew was corrected, not only a shift.
    pub stretched: bool,
    /// The largest disagreement the fit can't explain, in mm: what's left after correcting.
    pub leftover_mm: f64,
}

/// Least squares of `values` over `points` as a + b·u + c·v. Without enough spread for a slope,
/// or when the slope is noise, just the average.
fn plane(points: &[(f64, f64)], values: &[f64]) -> (f64, f64, f64) {
    let n = points.len().min(values.len()) as f64;
    if n < 1.0 {
        return (0.0, 0.0, 0.0);
    }
    let pairs = || points.iter().zip(values);
    let (mu, mv, mr) =
        (pairs().map(|(p, _)| p.0).sum::<f64>() / n, pairs().map(|(p, _)| p.1).sum::<f64>() / n, pairs().map(|(_, r)| *r).sum::<f64>() / n);
    let (mut suu, mut suv, mut svv, mut sur, mut svr) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (p, r) in pairs() {
        let (du, dv, dr) = (p.0 - mu, p.1 - mv, r - mr);
        suu += du * du;
        suv += du * dv;
        svv += dv * dv;
        sur += du * dr;
        svr += dv * dr;
    }
    let det = suu * svv - suv * suv;
    if n < 3.0 || det.abs() < 1e-6 {
        return (mr, 0.0, 0.0);
    }
    let (b, c) = ((sur * svv - svr * suv) / det, (svr * suu - sur * suv) / det);
    let reach = pairs().map(|(p, _)| (b * (p.0 - mu) + c * (p.1 - mv)).abs()).fold(0.0, f64::max);
    if reach * 2.0 < STRETCH_THRESHOLD_MM {
        return (mr, 0.0, 0.0);
    }
    (mr - b * mu - c * mv, b, c)
}

/// The new calibration after reading every target: `readings` are (X, Y) per target in the
/// order of `TARGET_NAMES`, right and down positive, taken from a sheet cut with `current`.
pub fn fit_readings(layout: &PageLayout, current: &Correction, readings: &[(f64, f64)]) -> Result<Fit, String> {
    let points = reading_points(layout);
    if points.is_empty() || readings.len() != points.len() {
        return Err("Enter a reading for every target on the calibration sheet.".into());
    }
    // From the registration origin, where the cutter measures from.
    let origin = |(x, y): (f64, f64)| (x - layout.marks.x, y - layout.marks.y);
    let x_points: Vec<(f64, f64)> = points.iter().map(|p| origin(p.0)).collect();
    let y_points: Vec<(f64, f64)> = points.iter().map(|p| origin(p.1)).collect();
    let xs: Vec<f64> = readings.iter().map(|r| r.0).collect();
    let ys: Vec<f64> = readings.iter().map(|r| r.1).collect();
    let (ax, bx, cx) = plane(&x_points, &xs);
    let (ay, by, cy) = plane(&y_points, &ys);
    if [bx, cx, by, cy].iter().any(|s| s.abs() > MAX_STRETCH) {
        return Err("The readings disagree too much between targets to be printer or cutter error. \
                    Check each reading, and that the sheet printed at 100%."
            .into());
    }
    let leftover = |pts: &[(f64, f64)], vals: &[f64], (a, b, c): (f64, f64, f64)| {
        pts.iter().zip(vals).map(|(p, r)| (r - (a + b * p.0 + c * p.1)).abs()).fold(0.0, f64::max)
    };
    let leftover_mm = leftover(&x_points, &xs, (ax, bx, cx)).max(leftover(&y_points, &ys, (ay, by, cy)));
    let round = |v: f64, places: i32| {
        let k = 10f64.powi(places);
        (v * k).round() / k
    };
    let [sxx, sxy, syx, syy] = current.stretch;
    let correction = Correction {
        dx: round(current.dx - ax, 2),
        dy: round(current.dy - ay, 2),
        stretch: [round(sxx - bx, 5), round(sxy - cx, 5), round(syx - by, 5), round(syy - cy, 5)],
    };
    Ok(Fit { correction, stretched: [bx, cx, by, cy].iter().any(|s| *s != 0.0), leftover_mm: round(leftover_mm, 2) })
}

/// "0.40 mm left, 0.20 mm up, stretched 0.15% down the sheet".
pub fn describe(c: &Correction) -> String {
    let mut parts = Vec::new();
    let mm = |v: f64, pos: &str, neg: &str| format!("{:.2} mm {}", v.abs(), if v >= 0.0 { pos } else { neg });
    if c.dx.abs() >= 0.005 {
        parts.push(mm(c.dx, "right", "left"));
    }
    if c.dy.abs() >= 0.005 {
        parts.push(mm(c.dy, "down", "up"));
    }
    let [xx, xy, yx, yy] = c.stretch;
    let pct = |v: f64, axis: &str| format!("{} {:.2}% {axis}", if v >= 0.0 { "stretched" } else { "shrunk" }, v.abs() * 100.0);
    if xx.abs() >= 5e-5 {
        parts.push(pct(xx, "across"));
    }
    if yy.abs() >= 5e-5 {
        parts.push(pct(yy, "down the sheet"));
    }
    if xy.abs() >= 5e-5 || yx.abs() >= 5e-5 {
        parts.push("skewed slightly".into());
    }
    if parts.is_empty() { "no correction".into() } else { parts.join(", ") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{LayoutSettings, compute_layout};

    #[test]
    fn targets_and_slits_stay_inside_the_marks() {
        let l = compute_layout(&LayoutSettings::default()).unwrap();
        assert_eq!(target_centres(&l).len(), 5);
        for p in target_cut_paths(&l) {
            for (x, y) in p {
                assert!(l.marks.area().contains_point(x, y));
            }
        }
        assert_eq!(ticks().len(), 17);
    }

    fn layout() -> PageLayout {
        compute_layout(&LayoutSettings::default()).unwrap()
    }

    /// Readings a sheet would show if cuts landed off by `err` at each reading point.
    fn readings(l: &PageLayout, err: impl Fn(f64, f64) -> (f64, f64)) -> Vec<(f64, f64)> {
        reading_points(l)
            .iter()
            .map(|(px, py)| {
                let ex = err(px.0 - l.marks.x, px.1 - l.marks.y).0;
                let ey = err(py.0 - l.marks.x, py.1 - l.marks.y).1;
                // Read to the nearest quarter millimetre, as a person would.
                ((ex * 4.0).round() / 4.0, (ey * 4.0).round() / 4.0)
            })
            .collect()
    }

    #[test]
    fn a_plain_shift_is_corrected_as_a_shift() {
        let l = layout();
        let fit = fit_readings(&l, &Correction::shift(0.2, 0.0), &readings(&l, |_, _| (0.5, -0.25))).unwrap();
        assert_eq!(fit.correction, Correction::shift(-0.3, 0.25));
        assert!(!fit.stretched);
        assert_eq!(fit.leftover_mm, 0.0);
    }

    #[test]
    fn feed_stretch_is_corrected_too() {
        let l = layout();
        // Cuts land 0.3% long down the sheet, plus a shift.
        let err = |_: f64, v: f64| (0.25, 0.5 + 0.003 * v);
        let fit = fit_readings(&l, &Correction::default(), &readings(&l, err)).unwrap();
        assert!(fit.stretched);
        let [_, _, _, yy] = fit.correction.stretch;
        assert!((yy + 0.003).abs() < 0.0008, "{yy}");
        // Where it matters, the new correction cancels the error to within reading precision.
        for (_, p) in reading_points(&l) {
            let (u, v) = (p.0 - l.marks.x, p.1 - l.marks.y);
            let (_, cy) = fit.correction.apply(u, v);
            let landed = cy + err(u, cy).1;
            assert!((landed - v).abs() < 0.2, "{landed} vs {v}");
        }
    }

    #[test]
    fn noise_alone_isnt_called_stretch() {
        let l = layout();
        let r = vec![(0.25, 0.0), (0.0, 0.25), (0.25, 0.0), (0.0, 0.0), (0.25, 0.25)];
        let fit = fit_readings(&l, &Correction::default(), &r).unwrap();
        assert!(!fit.stretched);
        assert_eq!(fit.correction.dx, -0.15);
        assert!(fit.leftover_mm > 0.0);
    }

    #[test]
    fn wild_readings_are_refused() {
        let l = layout();
        let r = vec![(-4.0, 0.0), (4.0, 0.0), (0.0, 0.0), (-4.0, 0.0), (4.0, 0.0)];
        assert!(fit_readings(&l, &Correction::default(), &r).is_err());
        assert!(fit_readings(&l, &Correction::default(), &r[..2]).is_err());
    }

    #[test]
    fn corrections_read_plainly() {
        assert_eq!(describe(&Correction::default()), "no correction");
        let c = Correction { dx: -0.4, dy: 0.2, stretch: [0.0, 0.0, 0.0, 0.0015] };
        assert_eq!(describe(&c), "0.40 mm left, 0.20 mm down, stretched 0.15% down the sheet");
    }
}
