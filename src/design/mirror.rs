//! Mirroring, for iron-on and sublimation. Iron-on vinyl is cut from the back, and
//! sublimation and transfer paper are pressed on face down, so what's cut or printed has to
//! be the other way round to come out right. It's mirrored across the material, about its
//! middle, so it stays on the material where it was.

use std::borrow::Cow;

use super::geom::Affine;
use super::{Design, Kind, print};

/// Left for right across the material.
pub fn matrix(design: &Design) -> Affine {
    Affine::scale(-1.0, 1.0).then(&Affine::translate(design.material.w, 0.0))
}

/// The design seen from the back: every shape mirrored across the material.
pub fn across(design: &Design) -> Design {
    let mut d = design.clone();
    let w = d.material.w;
    for s in &mut d.shapes {
        s.x = w - s.x;
        s.sx = -s.sx;
        s.rotation = (-s.rotation).rem_euclid(360.0);
    }
    d
}

/// Whether the page prints mirrored: Mirror is on in the Print step, and something prints.
pub fn print_mirrored(design: &Design) -> bool {
    design.mirror_print && print::prints(design)
}

/// Whether the cut is mirrored. A design that prints is cut where it printed, so it's
/// mirrored when the print is; one that doesn't, when Mirror is on in the Cut step.
pub fn cut_mirrored(design: &Design) -> bool {
    if print::prints(design) { design.mirror_print } else { design.mirror_cut }
}

/// The design as it lands on the page.
pub fn as_printed(design: &Design) -> Cow<'_, Design> {
    if print_mirrored(design) { Cow::Owned(across(design)) } else { Cow::Borrowed(design) }
}

/// The design as the blade cuts it.
pub fn as_cut(design: &Design) -> Cow<'_, Design> {
    if cut_mirrored(design) { Cow::Owned(across(design)) } else { Cow::Borrowed(design) }
}

/// Words that name the design as one for iron-on.
const IRON_ON: [&str; 7] = ["iron", "htv", "heat transfer", "shirt", "tee", "tote", "hoodie"];

/// Whether to remind that iron-on is cut mirrored: the design is cut as it is, nothing
/// prints, and it has words in it (which would read backwards once ironed on) or its name
/// says it's for iron-on.
pub fn iron_on_reminder(design: &Design, title: &str) -> bool {
    if design.mirror_cut || print::prints(design) {
        return false;
    }
    let title = title.to_lowercase();
    let named = IRON_ON.iter().any(|w| title.split(|c: char| !c.is_alphanumeric()).any(|word| word == *w) || (w.contains(' ') && title.contains(w)));
    named || design.shapes.iter().any(|s| !s.hidden && matches!(s.kind, Kind::Text(_)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutter::gpgl::CutSettings;
    use crate::design::geom::{self, Bounds, Point};
    use crate::design::render::{self, Placement};
    use crate::design::{Material, Shape};
    use crate::layout::LayoutSettings;

    /// A right-angled triangle, its square corner at the bottom left: not the same mirrored.
    fn wedge(d: &mut Design, at: Point, print: bool) -> u64 {
        let outline = geom::from_polys(&[geom::Poly::closed(vec![(0.0, 0.0), (0.0, 20.0), (20.0, 20.0)])]);
        let mut s = Shape::from_path(&outline, "Wedge");
        (s.x, s.y, s.print) = (at.0, at.1, print);
        s.rotation = 10.0;
        d.add(s)
    }

    fn letter() -> Design {
        Design { material: Material { w: 215.9, h: 279.4 }, ..Design::default() }
    }

    fn mirrored(p: Point, w: f64) -> Point {
        (w - p.0, p.1)
    }

    #[test]
    fn a_mirrored_design_is_the_same_shapes_seen_from_the_back() {
        let mut d = letter();
        let id = wedge(&mut d, (40.0, 60.0), false);
        let m = across(&d);
        let (before, after) = (d.get(id).unwrap().polys(), m.get(id).unwrap().polys());
        assert_eq!(before.len(), after.len());
        for (p, q) in before[0].pts.iter().zip(&after[0].pts) {
            let want = mirrored(*p, 215.9);
            assert!(geom::dist(want, *q) < 1e-9, "{q:?} should be {want:?}");
        }
        // Twice is back where it was.
        assert_eq!(across(&m).get(id).unwrap().polys().len(), 1);
        let back = across(&m);
        let (s, o) = (back.get(id).unwrap(), d.get(id).unwrap());
        assert!((s.x - o.x).abs() < 1e-9 && s.sx == o.sx && (s.rotation - o.rotation).abs() < 1e-9);
    }

    #[test]
    fn iron_on_is_cut_mirrored_across_the_material() {
        let mut d = letter();
        wedge(&mut d, (40.0, 60.0), false);
        let settings = CutSettings { passes: 1, overcut_mm: 0.0, ..CutSettings::default() };
        let plain = print::job(&d, &LayoutSettings::default(), &settings).unwrap().remove(0).job;
        assert!(!cut_mirrored(&d));
        d.mirror_cut = true;
        assert!(cut_mirrored(&d) && !print_mirrored(&d), "nothing prints, so only the cut");
        let flipped = print::job(&d, &LayoutSettings::default(), &settings).unwrap().remove(0).job;
        assert!(flipped.marks.is_none());
        let b = |paths: &[Vec<Point>]| Bounds::of_points(paths.iter().flatten()).unwrap();
        let (pb, fb) = (b(&plain.paths), b(&flipped.paths));
        assert!((fb.x0 - (215.9 - pb.x1)).abs() < 1e-9 && (fb.x1 - (215.9 - pb.x0)).abs() < 1e-9 && fb.y0 == pb.y0, "{pb:?} {fb:?}");
        for p in &flipped.paths[0] {
            let original = mirrored(*p, 215.9);
            assert!(plain.paths[0].iter().any(|q| geom::dist(*q, original) < 1e-9), "every point is a mirrored one");
        }
    }

    #[test]
    fn sublimation_prints_mirrored_and_is_cut_where_it_printed() {
        // Without bleed, so the page is drawn as the shapes are, pixel for pixel.
        let mut d = Design { bleed: 0.0, ..letter() };
        let id = wedge(&mut d, (40.0, 60.0), true);
        d.get_mut(id).unwrap().colour = [200, 0, 0];
        let layout = LayoutSettings::default();
        let page = print::page(&d, &layout).unwrap();
        let (_, plain) = print::image(&d, &page, 100.0).unwrap();
        d.mirror_cut = true;
        assert!(!cut_mirrored(&d), "a printed design is cut as it printed, whatever the Cut step says");
        d.mirror_print = true;
        assert!(print_mirrored(&d) && cut_mirrored(&d));
        let (img, flipped) = print::image(&d, &page, 100.0).unwrap();
        assert!((flipped.x0 - (215.9 - plain.x1)).abs() < 0.3 && (flipped.y0 - plain.y0).abs() < 1e-9, "{plain:?} {flipped:?}");
        // The picture itself is mirrored: ink where the mirrored wedge is.
        let per_mm = 100.0 / 25.4;
        let wedge_at = |x: f64, y: f64| img.pixel(((x - flipped.x0) * per_mm) as u32, ((y - flipped.y0) * per_mm) as u32).map_or(0, |p| p.alpha());
        let s = across(&d);
        let inside = s.get(id).unwrap().polys();
        let c = Bounds::of_polys(&inside).unwrap().center();
        assert!(geom::inside(&inside, c) == (wedge_at(c.0, c.1) > 128));
        // The registration marks don't move: the cutter looks for them where they always are.
        assert_eq!(print::page(&d, &layout).unwrap().marks, page.marks);
        let job = print::job(&d, &layout, &CutSettings { passes: 1, overcut_mm: 0.0, ..CutSettings::default() }).unwrap().remove(0).job;
        assert_eq!(job.marks, Some(page.marks));
        let jb = Bounds::of_points(job.paths.iter().flatten()).unwrap();
        assert!((jb.x0 - Bounds::of_polys(&inside).unwrap().x0).abs() < 1e-9, "cut where it printed, mirrored");
        // Drawn the same as the mirrored shapes, pixel for pixel.
        let at = Placement { scale: 1.0, origin: (0.0, 0.0) };
        let page_px = print::render(&d, &page, 216, 280, &at).unwrap();
        let shapes_px = render::render(&s, 216, 280, &at, 1.0).unwrap();
        assert_eq!(page_px.pixel(178, 62), shapes_px.pixel(178, 62));
        assert!(page_px.pixels().iter().zip(shapes_px.pixels()).filter(|(a, b)| a != b).count() < 40, "only where marks are cleared");
    }

    #[test]
    fn words_or_a_name_for_iron_on_bring_the_reminder() {
        let mut d = letter();
        wedge(&mut d, (40.0, 60.0), false);
        assert!(!iron_on_reminder(&d, "Party stickers"));
        assert!(iron_on_reminder(&d, "Team shirt") && iron_on_reminder(&d, "HTV logo") && iron_on_reminder(&d, "heat transfer test"));
        assert!(!iron_on_reminder(&d, "Ironic"), "whole words only");
        d.add(Shape::new(Kind::Text(crate::design::text::Text::new("Hi")), (100.0, 100.0)));
        assert!(iron_on_reminder(&d, "Party stickers"), "words read backwards once ironed on");
        d.mirror_cut = true;
        assert!(!iron_on_reminder(&d, "Team shirt"), "already mirrored");
    }

    #[test]
    fn mirroring_saves_only_when_its_on() {
        let mut d = letter();
        let json = serde_json::to_string(&d).unwrap();
        assert!(!json.contains("mirror"), "{json}");
        d.mirror_print = true;
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"mirror_print\":true") && !json.contains("mirror_cut"), "{json}");
        let back: Design = serde_json::from_str(&json).unwrap();
        assert!(back.mirror_print && !back.mirror_cut);
    }
}
