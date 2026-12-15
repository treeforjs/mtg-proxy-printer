//! Marks to line up layered vinyl. A decal of several colours is cut a colour at a time, on a
//! mat of its own (see [`super::mats`]), weeded, and the layers stacked with transfer tape.
//! With the marks on, every colour is cut where it is in the design, the design moved into
//! the corner of the material as a whole, and the same small marks are cut at three of its
//! corners on every mat. Weed each layer leaving its marks, and lay each on the next with the
//! marks matched: the layers line up.
//!
//! The marks are only more shapes cut on each mat (see [`super::mats::on_mat`]), so the mat
//! shows them, the weeding box takes them in and the job cuts them like the rest.

use serde::{Deserialize, Serialize};

use super::geom::{Bounds, El, Point};
use super::mats::{self, GAP_MM};
use super::{Design, Shape};

/// How big the marks are across when nothing else is chosen: a quarter of an inch.
pub const DEFAULT_SIZE_MM: f64 = 6.35;
/// How far out from the design they are when nothing else is chosen.
pub const DEFAULT_DISTANCE_MM: f64 = 6.35;
/// The smallest a mark can be made: any smaller and it's lost in the weeding.
pub const SMALLEST_MM: f64 = 2.0;

/// What the marks look like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MarkShape {
    /// Small squares: the easiest to weed and to lay one on another.
    #[default]
    Square,
    /// Crosses, their arms a third as wide as they're long: the slightest turn shows.
    Cross,
}

impl MarkShape {
    pub const ALL: [MarkShape; 2] = [MarkShape::Square, MarkShape::Cross];

    pub fn label(self) -> &'static str {
        match self {
            MarkShape::Square => "Squares",
            MarkShape::Cross => "Crosses",
        }
    }

    /// Its outline, `size` across, round `(x, y)`.
    fn outline(self, (x, y): Point, size: f64) -> Vec<El> {
        let h = size / 2.0;
        let corners: Vec<Point> = match self {
            MarkShape::Square => vec![(-h, -h), (h, -h), (h, h), (-h, h)],
            MarkShape::Cross => {
                let a = size / 6.0;
                vec![(-a, -h), (a, -h), (a, -a), (h, -a), (h, a), (a, a), (a, h), (-a, h), (-a, a), (-h, a), (-h, -a), (-a, -a)]
            }
        };
        let mut out: Vec<El> =
            corners.iter().enumerate().map(|(i, &(px, py))| if i == 0 { El::Move((x + px, y + py)) } else { El::Line((x + px, y + py)) }).collect();
        out.push(El::Close);
        out
    }
}

/// The marks, kept with the design.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Marks {
    /// Cut the marks on every colour's mat.
    pub on: bool,
    pub shape: MarkShape,
    /// How big each mark is across, in millimetres.
    pub size: f64,
    /// How far out they are from the design, across and down, in millimetres.
    pub distance: f64,
}

impl Default for Marks {
    fn default() -> Self {
        Self { on: false, shape: MarkShape::Square, size: DEFAULT_SIZE_MM, distance: DEFAULT_DISTANCE_MM }
    }
}

impl Marks {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    fn size(&self) -> f64 {
        self.size.max(SMALLEST_MM)
    }

    /// How far the marks reach out from the design.
    fn reach(&self) -> f64 {
        self.distance.max(0.0) + self.size()
    }
}

/// Whether the design is cut with the marks: they're turned on, and it's cut on a mat for
/// each colour. A design cut in tiles, or printed first, is cut as it's laid out, on one mat.
pub fn on(design: &Design) -> bool {
    design.layer_marks.on && mats::split(design)
}

/// The box round the shapes shown, every colour together, where it is on the canvas.
fn extent(design: &Design) -> Option<Bounds> {
    let shown: Vec<u64> = design.shapes.iter().filter(|s| !s.hidden).map(|s| s.id).collect();
    design.bounds(&shown)
}

/// How far the design is moved on every mat: so the box round it and its marks is a gap in
/// from the corner of the material. None when there's nothing to cut.
pub fn shift(design: &Design) -> Option<Point> {
    extent(design).map(|b| shift_from(&design.layer_marks, &b))
}

/// How far a design whose box is `b` is moved on every mat.
fn shift_from(m: &Marks, b: &Bounds) -> Point {
    (GAP_MM - (b.x0 - m.reach()), GAP_MM - (b.y0 - m.reach()))
}

/// The marks to cut on a mat of `colour`, where they go on it: the same on every mat. One is
/// off each of the design's top-left, top-right and bottom-left corners, `distance` out from
/// it both ways; three rather than four, so a layer can't go on the wrong way round.
pub fn shapes(design: &Design, colour: [u8; 3]) -> Vec<Shape> {
    let Some(b) = extent(design) else { return Vec::new() };
    let m = design.layer_marks;
    let (dx, dy) = shift_from(&m, &b);
    let out = m.reach() - m.size() / 2.0;
    let middles = [(b.x0 - out, b.y0 - out), (b.x1 + out, b.y0 - out), (b.x0 - out, b.y1 + out)];
    middles.into_iter().map(|(x, y)| Shape { colour, ..Shape::from_path(&m.shape.outline((x + dx, y + dy), m.size()), "Line-up mark") }).collect()
}

/// Whether the design and its marks fit on the material, a gap in from its edges.
pub fn fits(design: &Design) -> bool {
    let Some(b) = extent(design) else { return true };
    let (mw, mh) = design.mat_size();
    let reach = 2.0 * (design.layer_marks.reach() + GAP_MM);
    b.w() + reach <= design.material.w.min(mw) + 1e-6 && b.h() + reach <= design.material.h.min(mh) + 1e-6
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutter::gpgl::{CutSettings, Mat};
    use crate::design::mats::{MatPlan, layout, on_mat};
    use crate::design::{Basic, Kind, Material, cut, weed};

    const RED: [u8; 3] = [0xE0, 0x5A, 0x47];
    const BLUE: [u8; 3] = [0x4F, 0x5B, 0xD5];
    const GREEN: [u8; 3] = [0x2E, 0x9E, 0x6B];

    fn add(d: &mut Design, kind: Kind, at: Point, colour: [u8; 3]) -> u64 {
        let id = d.add(Shape::new(kind, at));
        d.get_mut(id).unwrap().colour = colour;
        id
    }

    /// A decal in three layers: a red circle, a blue star on it and a green heart on that,
    /// with a loose blue dot beside them, in the middle of the mat.
    fn layered() -> Design {
        let mut d = Design { by_colour: true, ..Design::default() };
        add(&mut d, Kind::Ellipse { w: 100.0, h: 100.0 }, (150.0, 160.0), RED);
        add(&mut d, Basic::Star.kind(), (150.0, 160.0), BLUE);
        add(&mut d, Kind::Heart { w: 20.0, h: 20.0 }, (150.0, 160.0), GREEN);
        add(&mut d, Kind::Ellipse { w: 10.0, h: 10.0 }, (230.0, 120.0), BLUE);
        d.layer_marks.on = true;
        d
    }

    /// The marks on mat `k`: the shapes there that aren't the design's.
    fn marks_on(d: &Design, mats: &[MatPlan], k: usize) -> Vec<Shape> {
        on_mat(d, mats, k).unwrap().shapes.into_iter().filter(|s| d.get(s.id).is_none()).collect()
    }

    #[test]
    fn every_colour_is_cut_with_the_same_marks_in_the_same_places() {
        let d = layered();
        let mats = layout(&d);
        assert_eq!(mats.iter().map(|m| m.colour).collect::<Vec<_>>(), [RED, BLUE, GREEN]);
        let first = marks_on(&d, &mats, 0);
        assert_eq!(first.len(), 3);
        let boxes = |marks: &[Shape]| marks.iter().map(|s| s.bounds().unwrap()).collect::<Vec<_>>();
        for k in 0..mats.len() {
            let marks = marks_on(&d, &mats, k);
            assert_eq!(boxes(&marks), boxes(&first), "mat {k}'s marks are where mat 1's are");
            assert!(marks.iter().all(|s| s.colour == mats[k].colour && s.op == crate::design::Op::Cut));
            for b in boxes(&marks) {
                assert!((b.w() - DEFAULT_SIZE_MM).abs() < 1e-6 && (b.h() - DEFAULT_SIZE_MM).abs() < 1e-6, "{b:?}");
            }
        }
        // The top-left mark is a gap in from the corner, and they're all outside the design,
        // the distance out from it.
        let on: Vec<Design> = (0..mats.len()).map(|k| on_mat(&d, &mats, k).unwrap()).collect();
        let design = geom_union(on.iter().flat_map(|o| o.shapes.iter().filter(|s| d.get(s.id).is_some()).map(|s| s.bounds().unwrap())));
        let marks = boxes(&first);
        assert!((marks[0].x0 - GAP_MM).abs() < 1e-6 && (marks[0].y0 - GAP_MM).abs() < 1e-6, "{:?}", marks[0]);
        for b in &marks {
            assert!(!b.intersects(&design), "{b:?} is on the design at {design:?}");
        }
        assert!((design.x0 - marks[0].x1 - DEFAULT_DISTANCE_MM).abs() < 1e-6 && (design.y0 - marks[0].y1 - DEFAULT_DISTANCE_MM).abs() < 1e-6);
        assert!((marks[1].x0 - design.x1 - DEFAULT_DISTANCE_MM).abs() < 1e-6, "to the right: {:?}", marks[1]);
        assert!((marks[2].y0 - design.y1 - DEFAULT_DISTANCE_MM).abs() < 1e-6, "below: {:?}", marks[2]);
    }

    fn geom_union(bounds: impl IntoIterator<Item = Bounds>) -> Bounds {
        crate::design::geom::union_all(bounds).unwrap()
    }

    #[test]
    fn every_piece_keeps_its_place_in_the_design() {
        let d = layered();
        let mats = layout(&d);
        let (dx, dy) = shift(&d).unwrap();
        let mut seen = 0;
        for k in 0..mats.len() {
            for s in on_mat(&d, &mats, k).unwrap().shapes.iter().filter(|s| d.get(s.id).is_some()) {
                let was = d.get(s.id).unwrap();
                assert!((s.x - was.x - dx).abs() < 1e-9 && (s.y - was.y - dy).abs() < 1e-9, "{} moved differently", s.name);
                seen += 1;
            }
        }
        assert_eq!(seen, d.shapes.len(), "every shape on a mat");
        // Moved by hand onto another mat, a piece keeps its place there, and isn't nudged.
        let dot = d.shapes[3].id;
        let moved = mats::move_piece(&d, &mats, dot, 0);
        let (m, i) = mats::find(&moved, dot).unwrap();
        assert_eq!(m, 0);
        let b = d.bounds(&[dot]).unwrap();
        assert_eq!((moved[m].pieces[i].x, moved[m].pieces[i].y), (b.x0 + dx, b.y0 + dy));
        let mut by_hand = d.clone();
        by_hand.mats = mats::nudge_piece(&layout(&d), dot, 40.0, 40.0);
        assert_eq!(layout(&by_hand), mats, "where it is in the design, whatever was stored");
        // Turned off, the layout is as it was without the marks: packed, and as placed by hand.
        let mut off = by_hand.clone();
        off.layer_marks.on = false;
        let packed = layout(&off);
        assert_ne!(packed, mats);
        assert!(mats::find(&packed, dot).is_some_and(|(m, i)| packed[m].pieces[i].x != b.x0 + dx));
        assert!((0..packed.len()).all(|k| marks_on(&off, &packed, k).is_empty()));
    }

    #[test]
    fn without_a_mat_for_each_colour_nothing_changes() {
        let mut d = layered();
        let mut plain = d.clone();
        plain.layer_marks = Marks::default();
        d.by_colour = false;
        plain.by_colour = false;
        assert!(!on(&d));
        assert_eq!(layout(&d), layout(&plain));
        assert_eq!(cut::plan(&d), cut::plan(&plain));
        // Cut in tiles, the tiles have their own marks; printed first, the printer's.
        let mut tiled = layered();
        tiled.tiling.on = true;
        assert!(!on(&tiled));
        let mut printed = layered();
        printed.shapes[0].print = true;
        assert!(!on(&printed));
        assert!(on(&layered()));
    }

    #[test]
    fn the_marks_are_cut_with_each_mat() {
        let d = layered();
        let mats = layout(&d);
        let settings = CutSettings { passes: 1, overcut_mm: 0.0, ..CutSettings::default() };
        for k in 0..mats.len() {
            let on = on_mat(&d, &mats, k).unwrap();
            let job = cut::job(&on, &settings).unwrap();
            let paths: Vec<&Vec<Point>> = job.iter().flat_map(|s| s.job.paths.iter()).collect();
            for mark in marks_on(&d, &mats, k) {
                let corners = mark.polys()[0].cut_points();
                assert!(paths.iter().any(|p| **p == corners), "mat {k}'s job cuts {}", mark.name);
            }
            let own = on.shapes.iter().filter(|s| d.get(s.id).is_some()).map(|s| s.polys().len()).sum::<usize>();
            assert_eq!(paths.len(), own + 3, "mat {k}: its own pieces and the three marks");
        }
        // Crosses are cut as crosses, the same size.
        let mut crosses = d.clone();
        crosses.layer_marks.shape = MarkShape::Cross;
        let cross = marks_on(&crosses, &mats, 0).remove(0);
        assert_eq!(cross.polys()[0].pts.len(), 12);
        assert!((cross.bounds().unwrap().w() - DEFAULT_SIZE_MM).abs() < 1e-6);
    }

    #[test]
    fn the_weeding_box_takes_in_the_marks() {
        let mut d = layered();
        d.weeding = weed::Weeding { boxed: true, lines: true, ..weed::Weeding::default() };
        let mats = layout(&d);
        for k in 0..mats.len() {
            let on = on_mat(&d, &mats, k).unwrap();
            let area = weed::area(&on).unwrap();
            for mark in marks_on(&d, &mats, k) {
                assert!(area.contains_bounds(&mark.bounds().unwrap()), "mat {k}: {} is outside the box {area:?}", mark.name);
            }
            // The lines keep clear of the marks, as of every outline.
            let pieces = cut::pieces(&on);
            for line in weed::cuts(&on, &pieces).iter().filter(|p| !p.poly.closed) {
                for mark in marks_on(&d, &mats, k) {
                    let b = mark.bounds().unwrap();
                    assert!(line.poly.pts.iter().all(|p| !b.contains(*p)), "a weeding line runs into {}", mark.name);
                }
            }
        }
    }

    #[test]
    fn each_roll_has_the_marks_at_its_top() {
        let mut d = layered();
        d.set_mat(Mat::None);
        let mats = layout(&d);
        assert_eq!(mats.len(), 3);
        let first: Vec<Bounds> = marks_on(&d, &mats, 0).iter().map(|s| s.bounds().unwrap()).collect();
        assert!((first[0].y0 - GAP_MM).abs() < 1e-6, "at the top of the roll: {first:?}");
        for k in 1..mats.len() {
            assert_eq!(marks_on(&d, &mats, k).iter().map(|s| s.bounds().unwrap()).collect::<Vec<_>>(), first);
        }
        let on = on_mat(&d, &mats, 0).unwrap();
        assert!((mats::roll_used(&on) - first[2].y1).abs() < 1e-6, "as far down as the lowest mark");
    }

    #[test]
    fn the_marks_have_to_fit_on_the_material() {
        let mut d = layered();
        assert!(fits(&d));
        // The design is 135 mm across: it fits, but not with the marks round it.
        d.material = Material { w: 160.0, h: 160.0 };
        assert!(!fits(&d));
        d.layer_marks.distance = 2.0;
        d.layer_marks.size = 3.0;
        assert!(fits(&d));
    }

    #[test]
    fn the_marks_save_with_the_design_and_old_designs_load() {
        let plain = Design::default();
        let json = serde_json::to_string(&plain).unwrap();
        assert!(!json.contains("layer_marks"), "nothing saved until they're turned on: {json}");
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back.layer_marks, Marks::default());
        // A design saved before there were marks.
        let old = r#"{"shapes":[],"mat":"12x12","material":{"w":304.8,"h":304.8},"snap":true,"next_id":1,"by_colour":true}"#;
        let old: Design = serde_json::from_str(old).unwrap();
        assert!(old.by_colour && !old.layer_marks.on);
        let mut d = layered();
        d.layer_marks.shape = MarkShape::Cross;
        d.layer_marks.size = 5.0;
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains(r#""layer_marks":{"on":true,"shape":"cross","size":5.0,"distance":6.35}"#), "{json}");
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back, d);
        let partial: Marks = serde_json::from_str(r#"{"on":true}"#).unwrap();
        assert_eq!(partial, Marks { on: true, ..Marks::default() });
    }
}
