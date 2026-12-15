//! A design that prints over several pages. Each page is a sheet of the material on a mat
//! of its own, side by side along the canvas, so pieces are moved from page to page by
//! dragging them across or by choosing their page. A shape is on the page the middle of it
//! (or of its group) is over. Every page prints in one go, each with its own registration
//! marks, and is cut on its own, a page at a time, where it printed.
//!
//! Only a design that prints has pages: one that doesn't is cut on one mat (or a mat for each
//! colour, see [`super::mats`]).

use std::collections::HashMap;

use super::geom::{self, Bounds};
use super::{Design, Shape, print};

/// The room between one page's mat and the next, along the canvas: an inch and a half,
/// enough to see the mats apart past their borders.
pub const GAP_MM: f64 = 38.1;

/// Whether the design is on one page, so the count needn't be saved.
pub fn is_one(n: &usize) -> bool {
    *n <= 1
}

/// How many pages the design prints on: the pages it's been given when something in it
/// prints, and one otherwise (or when it's cut in tiles).
pub fn count(design: &Design) -> usize {
    if design.pages > 1 && !design.tiling.on && print::prints(design) { design.pages } else { 1 }
}

/// How far along the canvas each page is from the one before: its mat, and the gap after.
pub fn pitch(design: &Design) -> f64 {
    design.mat_size().0 + GAP_MM
}

/// How far along the canvas page `k` (from 0) is from the first.
pub fn offset(design: &Design, k: usize) -> f64 {
    k as f64 * pitch(design)
}

/// The page (from 0) of each shape, in drawing order: where the middle of it, or of its
/// group, is along the canvas. Shapes before the first page are on it, and those past the
/// last on that.
fn assign(design: &Design) -> Vec<usize> {
    let n = count(design);
    if n <= 1 {
        return vec![0; design.shapes.len()];
    }
    let mut groups: HashMap<u64, Bounds> = HashMap::new();
    for s in &design.shapes {
        if let (Some(g), Some(b)) = (s.group, s.bounds()) {
            let joined = groups.get(&g).map_or(b, |o| geom::union_all([*o, b]).unwrap_or(b));
            groups.insert(g, joined);
        }
    }
    let step = pitch(design);
    design
        .shapes
        .iter()
        .map(|s| {
            let b = s.group.and_then(|g| groups.get(&g).copied()).or_else(|| s.bounds());
            let k = b.map_or(0.0, |b| (b.center().0 / step).floor());
            if k.is_finite() && k > 0.0 { (k as usize).min(n - 1) } else { 0 }
        })
        .collect()
}

/// The page (from 0) the shape is on.
pub fn page_of(design: &Design, id: u64) -> usize {
    let pages = assign(design);
    design.shapes.iter().position(|s| s.id == id).and_then(|i| pages.get(i).copied()).unwrap_or(0)
}

/// Page `k` (from 0) as a design of its own, as it prints and is cut: its shapes moved from
/// where the page is along the canvas to where the first page is. None when there's no such
/// page.
pub fn on_page(design: &Design, k: usize) -> Option<Design> {
    let n = count(design);
    if k >= n {
        return None;
    }
    if n == 1 {
        return Some(Design { pages: 1, ..design.clone() });
    }
    let dx = offset(design, k);
    let pages = assign(design);
    let shapes = design.shapes.iter().zip(pages).filter(|(_, p)| *p == k).map(|(s, _)| Shape { x: s.x - dx, ..s.clone() }).collect();
    Some(Design { shapes, pages: 1, ..design.clone() })
}

/// The pages with something shown on them, from 0: those printed and cut. An empty page is
/// left out.
pub fn filled(design: &Design) -> Vec<usize> {
    let mut on = vec![false; count(design)];
    for (s, k) in design.shapes.iter().zip(assign(design)) {
        if !s.hidden
            && let Some(f) = on.get_mut(k)
        {
            *f = true;
        }
    }
    on.iter().enumerate().filter(|(_, f)| **f).map(|(k, _)| k).collect()
}

/// The page after the last with something shown on it, from 0: where new pieces go so they
/// don't land on what's there. The first page for an empty design.
pub fn next_free(design: &Design) -> usize {
    if design.shapes.iter().all(|s| s.hidden) {
        return 0;
    }
    filled(design).last().map_or(1, |k| k + 1)
}

/// Move the shapes (and those grouped with them) onto page `to` (from 0), each to the same
/// place on it as on the page it was on, and give the design that page if it hadn't it.
pub fn move_to(design: &mut Design, ids: &[u64], to: usize) {
    let ids = design.with_groups(ids);
    let pages = assign(design);
    let step = pitch(design);
    for (s, from) in design.shapes.iter_mut().zip(pages) {
        if ids.contains(&s.id) {
            s.x += (to as f64 - from as f64) * step;
        }
    }
    design.pages = design.pages.max(to + 1);
}

/// Whether the last page can be taken away: there's more than one, and nothing is on it.
pub fn can_remove_last(design: &Design) -> bool {
    let n = count(design);
    n > 1 && assign(design).iter().all(|k| *k + 1 < n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{Kind, Material};

    fn letter(pages: usize) -> Design {
        Design { material: Material { w: 215.9, h: 279.4 }, pages, ..Design::default() }
    }

    fn square(d: &mut Design, at: (f64, f64), print: bool) -> u64 {
        d.add(Shape { print, ..Shape::new(Kind::Rect { w: 20.0, h: 20.0, corner: 0.0 }, at) })
    }

    #[test]
    fn shapes_are_on_the_page_theyre_over() {
        let mut d = letter(3);
        let step = pitch(&d);
        assert!((step - (304.8 + GAP_MM)).abs() < 1e-9, "a 12 in mat and the gap");
        let a = square(&mut d, (100.0, 100.0), true);
        let b = square(&mut d, (step + 100.0, 100.0), true);
        let c = square(&mut d, (10.0 * step, 100.0), false);
        let early = square(&mut d, (-50.0, 100.0), false);
        assert_eq!(count(&d), 3);
        assert_eq!([a, b, c, early].map(|id| page_of(&d, id)), [0, 1, 2, 0], "past the last page is on it, before the first on that");
        assert_eq!(filled(&d), [0, 1, 2]);
        assert_eq!(next_free(&d), 3);
        // Page 2 as it prints: its own shapes, where they are on it.
        let two = on_page(&d, 1).unwrap();
        assert_eq!(two.shapes.len(), 1);
        assert_eq!((two.shapes[0].id, two.shapes[0].x, two.pages), (b, 100.0, 1));
        assert!(on_page(&d, 3).is_none());
        // Nothing printed: there's one page, whatever it's been given.
        for s in &mut d.shapes {
            s.print = false;
        }
        assert_eq!(count(&d), 1);
        assert_eq!(on_page(&d, 0).unwrap().shapes.len(), 4);
    }

    #[test]
    fn a_group_is_on_one_page_and_moves_whole() {
        let mut d = letter(2);
        let step = pitch(&d);
        let a = square(&mut d, (step - 40.0, 100.0), true);
        let b = square(&mut d, (step + 60.0, 100.0), true);
        let g = 99;
        for s in &mut d.shapes {
            s.group = Some(g);
        }
        // The group's middle is on the second page, so both are.
        assert_eq!((page_of(&d, a), page_of(&d, b)), (1, 1));
        move_to(&mut d, &[a], 0);
        assert_eq!((page_of(&d, a), page_of(&d, b)), (0, 0));
        assert!((d.get(b).unwrap().x - 60.0).abs() < 1e-9);
        // Moved to a page it hadn't, the design gets it.
        move_to(&mut d, &[b], 3);
        assert_eq!((d.pages, count(&d), page_of(&d, a)), (4, 4, 3));
    }

    #[test]
    fn an_empty_last_page_can_go() {
        let mut d = letter(1);
        assert!(!can_remove_last(&d));
        square(&mut d, (100.0, 100.0), true);
        assert_eq!(next_free(&d), 1);
        d.pages = 2;
        assert!(can_remove_last(&d));
        assert_eq!(filled(&d), [0], "the empty page isn't printed or cut");
        let along = pitch(&d) + 50.0;
        let id = square(&mut d, (along, 50.0), true);
        assert!(!can_remove_last(&d));
        d.get_mut(id).unwrap().hidden = true;
        assert!(!can_remove_last(&d), "a hidden shape is still on it");
        assert_eq!(next_free(&Design::default()), 0);
    }

    #[test]
    fn nesting_keeps_each_page_on_its_own() {
        let mut d = letter(2);
        let along = pitch(&d);
        let a = square(&mut d, (150.0, 200.0), true);
        let b = square(&mut d, (along + 120.0, 150.0), true);
        let report = d.nest(&[]);
        assert_eq!((report.placed, report.left_out), (2, 0));
        assert_eq!((page_of(&d, a), page_of(&d, b)), (0, 1));
        // Each in its page's top-left corner, as one alone would be.
        let (pa, pb) = (d.get(a).unwrap().bounds().unwrap(), d.get(b).unwrap().bounds().unwrap());
        assert!((pa.x0 - (pb.x0 - along)).abs() < 1e-6 && (pa.y0 - pb.y0).abs() < 1e-6, "{pa:?} {pb:?}");
        assert!(pa.x0 < 20.0, "{pa:?}");
        // The selection alone, on its page.
        d.get_mut(b).unwrap().y = 250.0;
        d.nest(&[b]);
        assert_eq!(page_of(&d, b), 1);
        assert!((d.get(b).unwrap().bounds().unwrap().y0 - pa.y0).abs() < 1e-6);
    }
}
