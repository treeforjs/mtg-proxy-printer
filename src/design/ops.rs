//! What the cutter does with each shape: cut it out, score a fold along it, draw it with a
//! pen, or cut it in dashes; and the dashes themselves.

use super::Op;
use super::geom::{Point, dist};

/// Short cuts close together, to tear along.
pub const PERFORATED: Op = Op::Perforate { cut: 2.0, gap: 1.0 };
/// Longer cuts, for a stitched look or a fold in thick card.
pub const DASHED: Op = Op::Perforate { cut: 5.0, gap: 2.5 };
/// The shortest dash or bridge there can be, in millimetres: shorter than this, the blade
/// barely moves.
pub const MIN_DASH_MM: f64 = 0.2;

impl Op {
    /// The operations to choose from, in the order the inspector lists them.
    pub const CHOICES: [Op; 4] = [Op::Cut, Op::Score, Op::Draw, PERFORATED];

    pub fn label(self) -> &'static str {
        match self {
            Op::Cut => "Cut",
            Op::Score => "Score a fold",
            Op::Draw => "Draw with a pen",
            Op::Perforate { .. } => "Perforate",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Op::Cut => "Cut the outline out with the blade.",
            Op::Score => "Press a crease along the line to fold it neatly, without cutting through.",
            Op::Draw => "Draw the outline with a pen instead of cutting it.",
            Op::Perforate { .. } => "Cut in dashes, leaving bridges, so it tears or folds along the line.",
        }
    }

    /// Whether the shape shows filled: only what's cut out. A fold or a pen line is its line.
    pub fn fills(self) -> bool {
        self == Op::Cut
    }

    /// Whether the blade goes through the material along it.
    pub fn cuts(self) -> bool {
        matches!(self, Op::Cut | Op::Perforate { .. })
    }

    /// The same operation, whatever its settings.
    pub fn same_as(self, other: Op) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }
}

/// The dashes to cut along a line (`closed` when it's a loop), `cut` mm each with `gap` mm
/// left uncut between them. The lengths stretch or shrink a little to fit evenly: a loop gets
/// whole dashes and bridges all the way round, and a line starts and ends with a cut, so its
/// ends don't hang on a bridge.
pub fn dashes(pts: &[Point], closed: bool, cut: f64, gap: f64) -> Vec<Vec<Point>> {
    let segs: Vec<(Point, Point, f64)> =
        pts.windows(2).filter_map(|w| if let [a, b] = w { Some((*a, *b, dist(*a, *b))) } else { None }).filter(|s| s.2 > 0.0).collect();
    let total: f64 = segs.iter().map(|s| s.2).sum();
    if total <= 0.0 {
        return Vec::new();
    }
    let (cut, gap) = (cut.max(MIN_DASH_MM), gap.max(0.0));
    if gap < MIN_DASH_MM {
        return vec![pts.to_vec()];
    }
    let n = if closed { (total / (cut + gap)).round() } else { ((total + gap) / (cut + gap)).round() }.max(1.0);
    let scale = if closed { total / (n * (cut + gap)) } else { total / (n * cut + (n - 1.0) * gap) };
    let (cut, gap) = (cut * scale, gap * scale);
    // The point `d` along the line, in segment `i`, which starts `start` along it.
    let at = |i: usize, start: f64, d: f64| -> Option<Point> {
        let ((x0, y0), (x1, y1), len) = *segs.get(i).or(segs.last())?;
        let f = ((d - start) / len).clamp(0.0, 1.0);
        Some((x0 + (x1 - x0) * f, y0 + (y1 - y0) * f))
    };
    let mut out = Vec::with_capacity(n as usize);
    let (mut i, mut start) = (0, 0.0);
    for k in 0..n as usize {
        let a = k as f64 * (cut + gap);
        let b = (a + cut).min(total);
        while let Some(s) = segs.get(i)
            && start + s.2 < a
            && i + 1 < segs.len()
        {
            start += s.2;
            i += 1;
        }
        let mut dash: Vec<Point> = at(i, start, a).into_iter().collect();
        let (mut j, mut js) = (i, start);
        while let Some(s) = segs.get(j)
            && js + s.2 < b
            && j + 1 < segs.len()
        {
            if dash.last() != Some(&s.1) {
                dash.push(s.1);
            }
            js += s.2;
            j += 1;
        }
        dash.extend(at(j, js, b));
        out.push(dash);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{Design, Kind, Shape};

    #[test]
    fn old_designs_cut_and_new_operations_save() {
        // Saved before there were operations, or with the only one there was.
        let old = r#"{"shapes":[{"id":1,"name":"Line","type":"line","length":20.0,"x":10.0,"y":10.0,"colour":[0,0,0]},
            {"id":2,"name":"Square","type":"rect","w":5.0,"h":5.0,"x":10.0,"y":10.0,"colour":[0,0,0],"op":"cut"}]}"#;
        let d: Design = serde_json::from_str(old).unwrap();
        assert!(d.shapes.iter().all(|s| s.op == Op::Cut));
        let mut d = Design::default();
        for op in [Op::Cut, Op::Score, Op::Draw, Op::Perforate { cut: 2.0, gap: 1.0 }] {
            d.add(Shape { op, ..Shape::new(Kind::Line { length: 20.0 }, (50.0, 50.0)) });
        }
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains(r#""op":"cut""#) && json.contains(r#""op":"score""#) && json.contains(r#""op":"draw""#), "{json}");
        assert!(json.contains(r#""op":{"perforate":{"cut":2.0,"gap":1.0}}"#), "{json}");
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back, d);
    }

    #[test]
    fn only_cut_shapes_fill_and_are_hit_inside() {
        let mut d = Design::default();
        let id = d.add(Shape::new(Kind::Rect { w: 20.0, h: 20.0, corner: 0.0 }, (50.0, 50.0)));
        assert_eq!(d.hit((50.0, 50.0), 0.5), Some(id));
        d.get_mut(id).unwrap().op = Op::Score;
        assert_eq!(d.hit((50.0, 50.0), 0.5), None, "a fold is only its line");
        assert_eq!(d.hit((60.0, 50.0), 0.5), Some(id));
        assert!(Op::Perforate { cut: 1.0, gap: 1.0 }.cuts() && !Op::Score.cuts());
        assert!(Op::Perforate { cut: 1.0, gap: 1.0 }.same_as(Op::Perforate { cut: 3.0, gap: 2.0 }));
    }

    fn length(p: &[Point]) -> f64 {
        p.windows(2).map(|w| dist(w[0], w[1])).sum()
    }

    #[test]
    fn a_line_is_cut_in_even_dashes_from_end_to_end() {
        // 100 mm: 2 mm cuts and 1 mm bridges make 33⅔ periods, so 34 cuts, a little shorter.
        let d = dashes(&[(0.0, 0.0), (100.0, 0.0)], false, 2.0, 1.0);
        assert_eq!(d.len(), 34);
        assert_eq!(d.first().unwrap().first(), Some(&(0.0, 0.0)), "starts with a cut");
        let end = *d.last().unwrap().last().unwrap();
        assert!(dist(end, (100.0, 0.0)) < 1e-9, "and ends with one: {end:?}");
        let cuts: Vec<f64> = d.iter().map(|p| length(p)).collect();
        assert!(cuts.iter().all(|c| (c - cuts[0]).abs() < 1e-9 && (c - 2.0).abs() < 0.05), "{cuts:?}");
        let gap = d[1][0].0 - d[0][1].0;
        assert!((gap - 1.0).abs() < 0.05 && (cuts[0] * 34.0 + gap * 33.0 - 100.0).abs() < 1e-9);
        // Shorter than a dash, it's one cut all along.
        assert_eq!(dashes(&[(0.0, 0.0), (1.0, 0.0)], false, 2.0, 1.0), [vec![(0.0, 0.0), (1.0, 0.0)]]);
        // No bridges, no dashes.
        assert_eq!(dashes(&[(0.0, 0.0), (9.0, 0.0)], false, 2.0, 0.0).len(), 1);
    }

    #[test]
    fn a_loop_gets_whole_dashes_round_its_corners() {
        // A 41 mm square, from its corner and back: 164 mm makes 32.8 periods of 5 mm, so 33
        // of them, each a little shorter.
        let square = [(0.0, 0.0), (41.0, 0.0), (41.0, 41.0), (0.0, 41.0), (0.0, 0.0)];
        let d = dashes(&square, true, 3.0, 2.0);
        assert_eq!(d.len(), 33);
        let scale = 164.0 / 165.0;
        let total: f64 = d.iter().map(|p| length(p)).sum();
        assert!((total - 33.0 * 3.0 * scale).abs() < 1e-9, "{total}");
        // The dash over the first corner turns it, and every point is on the square.
        let corner = d.iter().find(|p| p.contains(&(41.0, 0.0))).unwrap();
        assert_eq!(corner.len(), 3, "{corner:?}");
        for p in d.iter().flatten() {
            assert!(p.0.abs() < 1e-9 || p.1.abs() < 1e-9 || (p.0 - 41.0).abs() < 1e-9 || (p.1 - 41.0).abs() < 1e-9, "{p:?}");
        }
        // The last bridge comes back to the start.
        let last = *d.last().unwrap().last().unwrap();
        assert!((dist(last, (0.0, 0.0)) - 2.0 * scale).abs() < 1e-9, "{last:?}");
    }
}
