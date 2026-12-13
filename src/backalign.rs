//! The back alignment test: a cross near each corner of the front of a sheet, and a small grid
//! behind each cross on its back. Where a cross shows through (held up to a light, or found
//! with a pin) tells how far the printer puts the backs off, and so the nudge that lines
//! them up.

use crate::calibration::card_area;
use crate::layout::PageLayout;
use crate::pdf::Flip;

/// The grids in reading order, as seen on the back.
pub const TARGET_NAMES: [&str; 4] = ["Top left", "Top right", "Bottom left", "Bottom right"];
/// Each grid reaches this far either side of its zero: as far as the nudge goes.
pub const GRID_MM: f64 = 5.0;
/// The grid's small squares.
pub const GRID_STEP_MM: f64 = 0.5;
/// Each arm of a cross: longer than the grid, so its lines cross the whole grid even when
/// the back is well off.
pub const CROSS_MM: f64 = 8.0;
/// How far the grids sit in from the corners of the card area.
const INSET_MM: f64 = 12.0;
/// Readings further than this from the rest mean the paper went in at an angle, or the
/// printer stretches the sheet. The grid's small squares are 0.5 mm, so less is reading noise.
pub const AGREE_MM: f64 = 0.75;
/// The most the nudge moves the backs, as in the app.
pub const MAX_NUDGE_MM: f64 = 5.0;

/// Where a point on one side of the sheet is on the other side, once the sheet is turned
/// over the way `flip` says.
pub fn turn(layout: &PageLayout, flip: Flip, (x, y): (f64, f64)) -> (f64, f64) {
    match flip {
        Flip::SideToSide => (layout.width - x, y),
        Flip::TopToBottom => (x, layout.height - y),
    }
}

/// The grids' zeros on the back, before any nudge, in reading order.
pub fn grid_centres(layout: &PageLayout, flip: Flip) -> Vec<(f64, f64)> {
    if layout.slots.is_empty() {
        return Vec::new();
    }
    let (x0, y0, x1, y1) = card_area(layout);
    // The card area seen from the back.
    let (a, b) = (turn(layout, flip, (x0, y0)), turn(layout, flip, (x1, y1)));
    let (left, right) = (a.0.min(b.0) + INSET_MM, a.0.max(b.0) - INSET_MM);
    let (top, bottom) = (a.1.min(b.1) + INSET_MM, a.1.max(b.1) - INSET_MM);
    vec![(left, top), (right, top), (left, bottom), (right, bottom)]
}

/// The crosses on the front, each behind the grid with the same number.
pub fn cross_centres(layout: &PageLayout, flip: Flip) -> Vec<(f64, f64)> {
    grid_centres(layout, flip).into_iter().map(|p| turn(layout, flip, p)).collect()
}

/// The nudge that lines the backs up, from the test's readings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// The nudge to use from now on (mm, right and down positive), to the nearest 0.05 mm.
    pub nudge: (f64, f64),
    /// How far the farthest reading is from the rest, in mm. More than a little means the
    /// paper went in at an angle, or the printer stretches the sheet, which a nudge can't
    /// put right everywhere.
    pub spread_mm: f64,
}

/// Fold the readings, where each cross landed on its grid (mm, right and down positive as
/// seen on the back), into the nudge the test was printed with.
///
/// Each grid was printed where the nudge put it, so the cross landing `r` from its zero
/// means the back needs to move `r` further: the readings add to the nudge.
pub fn fit(nudge: (f64, f64), readings: &[(f64, f64)]) -> Result<Fit, String> {
    if readings.is_empty() {
        return Err("Enter where each cross landed on its grid.".into());
    }
    let n = readings.len() as f64;
    let mean = (readings.iter().map(|r| r.0).sum::<f64>() / n, readings.iter().map(|r| r.1).sum::<f64>() / n);
    let spread_mm = readings.iter().map(|r| (r.0 - mean.0).hypot(r.1 - mean.1)).fold(0.0, f64::max);
    let step = |v: f64| (v / 0.05).round() * 0.05 + 0.0;
    let new = (step(nudge.0 + mean.0), step(nudge.1 + mean.1));
    if new.0.abs() > MAX_NUDGE_MM || new.1.abs() > MAX_NUDGE_MM {
        return Err(format!(
            "That would move the backs more than {MAX_NUDGE_MM:.0} mm. Check that the sheet was turned over the way chosen under Turn paper, \
             then print the test again."
        ));
    }
    Ok(Fit { nudge: new, spread_mm })
}

/// The nudge in words: "0.50 mm right and 0.25 mm up".
pub fn describe(nudge: (f64, f64)) -> String {
    let mut parts = Vec::new();
    let mm = |v: f64, pos: &str, neg: &str| format!("{:.2} mm {}", v.abs(), if v >= 0.0 { pos } else { neg });
    if nudge.0.abs() >= 0.005 {
        parts.push(mm(nudge.0, "right", "left"));
    }
    if nudge.1.abs() >= 0.005 {
        parts.push(mm(nudge.1, "down", "up"));
    }
    if parts.is_empty() { "not at all".into() } else { parts.join(" and ") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{LayoutSettings, compute_layout};

    fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    #[test]
    fn each_cross_sits_behind_its_grid() {
        for paper in ["letter", "a4"] {
            let l = compute_layout(&LayoutSettings { paper: paper.into(), ..Default::default() }).unwrap();
            for flip in [Flip::SideToSide, Flip::TopToBottom] {
                let grids = grid_centres(&l, flip);
                let crosses = cross_centres(&l, flip);
                assert_eq!(grids.len(), TARGET_NAMES.len());
                // Grids read top left, top right, bottom left, bottom right on the back.
                assert!(grids[0].0 < grids[1].0 && grids[0].1 < grids[2].1 && close((grids[1].0, grids[2].1), grids[3]));
                for (g, c) in grids.iter().zip(&crosses) {
                    // Turning the sheet back over brings each grid onto its cross...
                    assert!(close(turn(&l, flip, *g), *c));
                    // ...and everything stays on the paper, clear of the printer's edge.
                    for (x, y) in [*g, *c] {
                        assert!(x - CROSS_MM > 3.0 && x + CROSS_MM < l.width - 3.0, "{paper} {flip:?} x {x}");
                        assert!(y - CROSS_MM > 3.0 && y + CROSS_MM < l.height - 3.0, "{paper} {flip:?} y {y}");
                    }
                }
            }
            // Cards' backs turn the same way.
            for flip in [Flip::SideToSide, Flip::TopToBottom] {
                let (front, (back, _)) = (l.slots[0].bleed, crate::pdf::back_place(&l, 0, flip, (0.0, 0.0)).unwrap());
                let middle = |r: crate::layout::Rect| (r.x + r.w / 2.0, r.y + r.h / 2.0);
                assert!(close(turn(&l, flip, middle(front)), middle(back)));
            }
            // Side to side, the back's top left is behind the front's top right.
            let (g, c) = (grid_centres(&l, Flip::SideToSide), cross_centres(&l, Flip::SideToSide));
            assert!(c[0].0 > l.width / 2.0 && g[0].0 < l.width / 2.0 && (c[0].1 - g[0].1).abs() < 1e-9);
            // Top to bottom, it's behind the front's bottom left.
            let (g, c) = (grid_centres(&l, Flip::TopToBottom), cross_centres(&l, Flip::TopToBottom));
            assert!(c[0].1 > l.height / 2.0 && g[0].1 < l.height / 2.0 && (c[0].0 - g[0].0).abs() < 1e-9);
        }
    }

    #[test]
    fn readings_add_to_the_nudge_the_test_was_printed_with() {
        // The crosses landed 0.5 mm right of zero and 0.25 mm above it on every grid.
        let f = fit((0.25, 0.0), &[(0.5, -0.25); 4]).unwrap();
        assert!(close(f.nudge, (0.75, -0.25)), "{f:?}");
        assert!(f.spread_mm < 1e-9);
        assert_eq!(describe(f.nudge), "0.75 mm right and 0.25 mm up");
        // Readings that differ average out, and their spread says by how much.
        let f = fit((0.0, 0.0), &[(1.0, 0.0), (1.0, 0.0), (0.0, 0.0), (0.0, 0.0)]).unwrap();
        assert!(close(f.nudge, (0.5, 0.0)) && (f.spread_mm - 0.5).abs() < 1e-9, "{f:?}");
        // All zeros: already lined up.
        assert_eq!(describe(fit((0.0, 0.0), &[(0.0, 0.0); 4]).unwrap().nudge), "not at all");
        // Past what the nudge allows, the sheet was most likely turned the other way.
        assert!(fit((3.0, 0.0), &[(3.0, 0.0); 4]).unwrap_err().contains("Turn paper"));
        assert!(fit((0.0, 0.0), &[]).is_err());
    }
}
