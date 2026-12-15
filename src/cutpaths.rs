//! Cut paths: rounded card outlines, cutting order, and conversion to cutter coordinates.

use crate::layout::{PageLayout, Rect, RegMarks};

pub type Point = (f64, f64);
pub type Path = Vec<Point>;

/// Largest gap between a true arc and the straight segments that approximate it.
pub const ARC_TOLERANCE_MM: f64 = 0.02;

/// Points on an arc from angle `a0` to `a1` (degrees, y axis down), excluding the start point.
fn arc(cx: f64, cy: f64, r: f64, a0: f64, a1: f64, tol: f64) -> Vec<Point> {
    if r <= 0.0 {
        return vec![(cx, cy)];
    }
    let sweep = (a1 - a0).abs().to_radians();
    let step = if tol < r { 2.0 * (1.0 - tol / r).acos() } else { sweep };
    let n = if step > 0.0 { ((sweep / step).ceil() as usize).max(2) } else { 2 };
    (1..=n)
        .map(|i| {
            let a = (a0 + (a1 - a0) * i as f64 / n as f64).to_radians();
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// A closed, clockwise rounded rectangle starting in the middle of the top edge.
///
/// Starting on a straight edge hides the seam where the blade goes in and comes out; `overcut`
/// carries on past the start so the outline is fully closed.
pub fn rounded_rect(rect: Rect, radius: f64, overcut: f64) -> Path {
    let r = radius.min(rect.w / 2.0).min(rect.h / 2.0).max(0.0);
    let (x, y, x2, y2) = (rect.x, rect.y, rect.x2(), rect.y2());
    let tol = ARC_TOLERANCE_MM;
    let mut pts: Path = vec![(x + rect.w / 2.0, y), (x2 - r, y)];
    pts.extend(arc(x2 - r, y + r, r, -90.0, 0.0, tol));
    pts.push((x2, y2 - r));
    pts.extend(arc(x2 - r, y2 - r, r, 0.0, 90.0, tol));
    pts.push((x + r, y2));
    pts.extend(arc(x + r, y2 - r, r, 90.0, 180.0, tol));
    pts.push((x, y + r));
    pts.extend(arc(x + r, y + r, r, 180.0, 270.0, tol));
    pts.push((x + rect.w / 2.0, y));
    let mut pts = dedupe(pts);
    if overcut > 0.0 {
        let extra = walk(&pts, overcut);
        pts.extend(extra);
    }
    pts
}

fn dedupe(pts: Path) -> Path {
    let mut out: Path = Vec::with_capacity(pts.len());
    for p in pts {
        if out.last().is_none_or(|q| (p.0 - q.0).abs() > 1e-9 || (p.1 - q.1).abs() > 1e-9) {
            out.push(p);
        }
    }
    out
}

/// Points following `path` from its start for `distance` mm (start point excluded).
pub fn walk(path: &[Point], distance: f64) -> Path {
    let mut out = Vec::new();
    let mut remaining = distance;
    for pair in path.windows(2) {
        let [(x0, y0), (x1, y1)] = pair else { continue };
        let seg = (x1 - x0).hypot(y1 - y0);
        if seg <= 0.0 {
            continue;
        }
        if seg >= remaining {
            let f = remaining / seg;
            out.push((x0 + (x1 - x0) * f, y0 + (y1 - y0) * f));
            return out;
        }
        out.push((*x1, *y1));
        remaining -= seg;
    }
    out
}

/// Serpentine order (left to right, then right to left) to keep travel short.
pub fn card_order(layout: &PageLayout, slots: &[usize]) -> Vec<usize> {
    let mut order = Vec::new();
    for row in 0..layout.rows {
        let cols: Box<dyn Iterator<Item = usize>> = if row % 2 == 0 { Box::new(0..layout.cols) } else { Box::new((0..layout.cols).rev()) };
        for col in cols {
            let idx = row * layout.cols + col;
            if slots.contains(&idx) {
                order.push(idx);
            }
        }
    }
    order
}

/// How far in from the paper's top and left edges a test cut's card sits.
pub const TEST_CUT_INSET_MM: f64 = 10.0;

/// One card outline near the top-left corner of blank paper, `passes` times, for a test cut
/// without registration marks. Measured from the paper's corner, where the cutter starts.
pub fn test_cut_paths(width: f64, height: f64, corner_radius: f64, passes: u32, overcut: f64) -> Vec<Path> {
    let outline = rounded_rect(Rect::new(TEST_CUT_INSET_MM, TEST_CUT_INSET_MM, width, height), corner_radius, overcut);
    vec![outline; passes.max(1) as usize]
}

/// The side of a test kiss cut's square, in mm: big enough to peel off and see the backing.
pub const TEST_KISS_MM: f64 = 25.0;

/// A small rounded square near the top-left corner, `passes` times, for a test kiss cut:
/// where a test cut's card would be.
pub fn test_kiss_paths(passes: u32, overcut: f64) -> Vec<Path> {
    let outline = rounded_rect(Rect::new(TEST_CUT_INSET_MM, TEST_CUT_INSET_MM, TEST_KISS_MM, TEST_KISS_MM), 3.0, overcut);
    vec![outline; passes.max(1) as usize]
}

/// Outlines of the given card slots, each repeated `passes` times in a row.
pub fn sheet_cut_paths(layout: &PageLayout, slots: &[usize], passes: u32, overcut: f64) -> Vec<Path> {
    let mut paths = Vec::new();
    for idx in card_order(layout, slots) {
        let Some(slot) = layout.slots.get(idx) else { continue };
        let outline = rounded_rect(slot.trim, layout.corner_radius, overcut);
        for _ in 0..passes.max(1) {
            paths.push(outline.clone());
        }
    }
    paths
}

/// A cut point that the cutter can't reach after registration.
#[derive(Debug, Clone, PartialEq)]
pub struct OutOfBounds {
    pub x: f64,
    pub y: f64,
}

impl std::fmt::Display for OutOfBounds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "A cut at ({:.1}, {:.1}) mm lies outside the registration marks, where the cutter can't reach.", self.x, self.y)
    }
}

impl std::error::Error for OutOfBounds {}

/// The calibration: where cuts are moved to make up for printer and cutter error, measured from
/// the registration origin (where the cutter measures from). A shift, plus a little stretch and
/// skew: `stretch` is [across per across, across per down, down per across, down per down], so
/// 0.001 in the last place stretches cuts by 0.1% down the sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Correction {
    /// Positive moves cuts right.
    pub dx: f64,
    /// Positive moves cuts down.
    pub dy: f64,
    pub stretch: [f64; 4],
}

impl Correction {
    pub fn shift(dx: f64, dy: f64) -> Self {
        Self { dx, dy, stretch: [0.0; 4] }
    }

    pub fn has_stretch(&self) -> bool {
        self.stretch.iter().any(|s| s.abs() > 1e-9)
    }

    /// Where to cut, from the registration origin, for a cut meant at (u, v).
    pub fn apply(&self, u: f64, v: f64) -> (f64, f64) {
        let [xx, xy, yx, yy] = self.stretch;
        (u + self.dx + xx * u + xy * v, v + self.dy + yx * u + yy * v)
    }

    /// The same for a point in page coordinates.
    pub fn apply_on_page(&self, marks: &RegMarks, x: f64, y: f64) -> (f64, f64) {
        let (u, v) = self.apply(x - marks.x, y - marks.y);
        (u + marks.x, v + marks.y)
    }
}

/// Express page-coordinate paths relative to the registration origin, with the calibration applied.
pub fn to_cutter_coords(paths: &[Path], marks: &RegMarks, correction: &Correction) -> Result<Vec<Path>, OutOfBounds> {
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let mut converted = Vec::with_capacity(path.len());
        for &(x, y) in path {
            let (cx, cy) = correction.apply(x - marks.x, y - marks.y);
            if cx < -1e-6 || cy < -1e-6 || cx > marks.width + 1e-6 || cy > marks.height + 1e-6 {
                return Err(OutOfBounds { x: cx + marks.x, y: cy + marks.y });
            }
            converted.push((cx, cy));
        }
        out.push(converted);
    }
    Ok(out)
}

/// Total cutting length in mm.
pub fn paths_length(paths: &[Path]) -> f64 {
    paths.iter().map(|p| p.windows(2).map(|w| if let [a, b] = w { (b.0 - a.0).hypot(b.1 - a.1) } else { 0.0 }).sum::<f64>()).sum()
}

/// An SVG (mm units) of the paths over the registration marks, for checking a job by eye.
pub fn paths_to_svg(paths: &[Path], width: f64, height: f64, marks: Option<&RegMarks>) -> String {
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.3}mm\" height=\"{height:.3}mm\" viewBox=\"0 0 {width:.3} {height:.3}\">\n"
    );
    if let Some(m) = marks {
        for r in m.rects() {
            s.push_str(&format!("<rect x=\"{:.3}\" y=\"{:.3}\" width=\"{:.3}\" height=\"{:.3}\" fill=\"black\"/>\n", r.x, r.y, r.w, r.h));
        }
    }
    for p in paths {
        let d: Vec<String> = p.iter().enumerate().map(|(i, (x, y))| format!("{}{x:.3},{y:.3}", if i == 0 { 'M' } else { 'L' })).collect();
        s.push_str(&format!("<path d=\"{}\" fill=\"none\" stroke=\"red\" stroke-width=\"0.2\"/>\n", d.join(" ")));
    }
    s.push_str("</svg>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_cut_is_one_card_near_the_corner() {
        let paths = test_cut_paths(63.0, 88.0, 3.0, 2, 1.0);
        assert_eq!(paths.len(), 2, "one outline per pass");
        assert_eq!(paths.first(), paths.last());
        let pts = paths.first().unwrap();
        let (xs, ys): (Vec<f64>, Vec<f64>) = pts.iter().copied().unzip();
        let span = |v: &[f64]| (v.iter().copied().fold(f64::MAX, f64::min), v.iter().copied().fold(f64::MIN, f64::max));
        let ((x0, x1), (y0, y1)) = (span(&xs), span(&ys));
        assert!((x0 - TEST_CUT_INSET_MM).abs() < 1e-9 && (x1 - (TEST_CUT_INSET_MM + 63.0)).abs() < 1e-9, "{x0}..{x1}");
        assert!((y0 - TEST_CUT_INSET_MM).abs() < 1e-9 && (y1 - (TEST_CUT_INSET_MM + 88.0)).abs() < 1e-9, "{y0}..{y1}");
        assert_eq!(test_cut_paths(63.0, 88.0, 3.0, 0, 0.0).len(), 1, "at least one pass");
    }
    use crate::layout::{LayoutSettings, compute_layout};

    #[test]
    fn rounded_rect_closes_and_stays_on_the_card() {
        let r = Rect::new(10.0, 20.0, 63.0, 88.0);
        let p = rounded_rect(r, 3.0, 0.0);
        assert_eq!(p.first(), p.last());
        for &(x, y) in &p {
            assert!(r.expanded(1e-9).contains_point(x, y));
        }
        let perimeter = 2.0 * (63.0 + 88.0) - 8.0 * 3.0 + 2.0 * std::f64::consts::PI * 3.0;
        assert!((paths_length(&[p]) - perimeter).abs() < 0.05);
    }

    #[test]
    fn overcut_continues_past_the_start() {
        let r = Rect::new(0.0, 0.0, 63.0, 88.0);
        let closed = rounded_rect(r, 3.0, 0.0);
        let over = rounded_rect(r, 3.0, 1.0);
        assert!((paths_length(std::slice::from_ref(&over)) - paths_length(&[closed]) - 1.0).abs() < 1e-6);
        assert_eq!(over.last().copied(), Some((32.5, 0.0)));
    }

    #[test]
    fn serpentine_order_and_passes() {
        let l = compute_layout(&LayoutSettings::default()).unwrap();
        assert_eq!(card_order(&l, &[0, 1, 2, 3, 4, 5, 6, 7]), vec![0, 1, 2, 3, 7, 6, 5, 4]);
        assert_eq!(sheet_cut_paths(&l, &[0, 5], 3, 1.0).len(), 6);
    }

    #[test]
    fn cutter_coordinates_start_at_the_square() {
        let l = compute_layout(&LayoutSettings::default()).unwrap();
        let paths = sheet_cut_paths(&l, &[0], 1, 0.0);
        let c = to_cutter_coords(&paths, &l.marks, &Correction::shift(0.5, -0.25)).unwrap();
        let (x, y) = c[0][0];
        let slot = l.slots[0];
        assert!((x - (slot.trim.x + 31.5 - l.marks.x + 0.5)).abs() < 1e-9);
        assert!((y - (slot.trim.y - l.marks.y - 0.25)).abs() < 1e-9);
        assert!(to_cutter_coords(&paths, &l.marks, &Correction::shift(-50.0, 0.0)).is_err());
    }
}
