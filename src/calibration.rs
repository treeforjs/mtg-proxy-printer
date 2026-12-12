//! The print-and-cut calibration sheet.
//!
//! The sheet carries the usual registration marks plus five targets. Each target has a printed
//! X ruler and Y ruler (ticks every 0.5 mm, from −4 to +4 mm). The cutter slices one line through
//! each ruler exactly where the zero tick would be if printer and cutter agreed. The tick a slit
//! actually crosses is the error: a slit at +0.5 on the X ruler means the cut landed 0.5 mm to the
//! right, so the X offset changes by −0.5 mm.

use crate::cutpaths::Path;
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

/// New offsets after reading where the slits crossed the rulers.
pub fn corrected_offsets(current: (f64, f64), read: (f64, f64)) -> (f64, f64) {
    let round = |v: f64| (v * 100.0).round() / 100.0;
    (round(current.0 - read.0), round(current.1 - read.1))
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

    #[test]
    fn reading_moves_the_offset_the_other_way() {
        assert_eq!(corrected_offsets((0.2, 0.0), (0.5, -0.25)), (-0.3, 0.25));
    }
}
