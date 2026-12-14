//! Contour: leaving out some of the separate outlines a shape is drawn with, such as the
//! hole in a letter or one piece of an imported drawing, without changing the shape itself.
//! The pieces are counted in the order the outline draws them, each starting where the pen
//! is put down, so the count stays the same however the shape is moved, sized or turned.

use super::geom::{El, Point, Poly, distance_to, inside};
use super::text::Text;
use super::{Design, Shape};

/// Where each piece starts in the outline.
fn starts(d: &[El]) -> Vec<usize> {
    d.iter().enumerate().filter(|(i, e)| *i == 0 || matches!(e, El::Move(_))).map(|(i, _)| i).collect()
}

/// How many separate pieces the outline is drawn in.
pub fn count(d: &[El]) -> usize {
    starts(d).len()
}

/// The outline in its separate pieces.
pub fn pieces(d: &[El]) -> Vec<&[El]> {
    let s = starts(d);
    s.iter().enumerate().map(|(k, &a)| d.get(a..s.get(k + 1).copied().unwrap_or(d.len())).unwrap_or_default()).collect()
}

/// The outline without the pieces left out.
pub fn shown<'a>(d: &'a [El], left_out: &'a [usize]) -> impl Iterator<Item = &'a El> + 'a {
    pieces(d).into_iter().enumerate().filter(move |(i, _)| !left_out.contains(i)).flat_map(|(_, p)| p.iter())
}

/// The outline without the pieces left out, as a new outline.
pub fn leave_out(d: Vec<El>, left_out: &[usize]) -> Vec<El> {
    if left_out.is_empty() {
        return d;
    }
    shown(&d, left_out).copied().collect()
}

/// Of the pieces left out, those among the `count` from `first` on, counted from there: what
/// a part of an outline taken out on its own (a letter of some text) leaves out.
pub fn within(left_out: &[usize], first: usize, count: usize) -> Vec<usize> {
    left_out.iter().filter(|&&i| i >= first && i < first + count).map(|&i| i - first).collect()
}

/// Whether text changed from `old` to `new` is still drawn in the same pieces, in the same
/// order: it is unless its letters or their font changed. Spacing, size and curve only move
/// the pieces about.
pub fn same_pieces(old: &Text, new: &Text) -> bool {
    old.text == new.text && old.font == new.font && old.bold == new.bold && old.italic == new.italic
}

/// The piece at `p`: the smallest with `p` inside it, so the hole in a letter can be picked
/// rather than the letter round it; or else the nearest within `slop` of its line.
pub fn pick(pieces: &[Vec<Poly>], p: Point, slop: f64) -> Option<usize> {
    let area = |polys: &[Poly]| polys.iter().filter(|q| q.closed).map(|q| q.area2().abs()).sum::<f64>();
    let within_it = pieces.iter().enumerate().filter(|(_, polys)| inside(polys, p)).min_by(|a, b| area(a.1).total_cmp(&area(b.1)));
    if let Some((i, _)) = within_it {
        return Some(i);
    }
    pieces
        .iter()
        .enumerate()
        .map(|(i, polys)| (i, distance_to(polys, p)))
        .filter(|(_, d)| *d <= slop)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

impl Shape {
    /// How many separate pieces the outline is drawn in, those left out too.
    pub fn piece_count(&self) -> usize {
        count(&self.full_outline())
    }

    pub fn is_left_out(&self, piece: usize) -> bool {
        self.left_out.contains(&piece)
    }
}

impl Design {
    /// Leave a piece of a shape's outline out, or bring it back when it's left out already.
    /// One piece is always kept, so there's still a shape to select. Returns whether anything
    /// changed.
    pub fn toggle_piece(&mut self, id: u64, piece: usize) -> bool {
        let Some(s) = self.get_mut(id) else { return false };
        if let Some(at) = s.left_out.iter().position(|&i| i == piece) {
            s.left_out.remove(at);
            return true;
        }
        let n = s.piece_count();
        let showing = (0..n).filter(|i| !s.is_left_out(*i)).count();
        if piece >= n || showing <= 1 {
            return false;
        }
        s.left_out.push(piece);
        s.left_out.sort_unstable();
        true
    }

    /// Bring back every piece left out of the shapes' outlines.
    pub fn show_every_piece(&mut self, ids: &[u64]) {
        for s in self.shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            s.left_out.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::Kind;
    use crate::design::boolean::{self, Combine};
    use crate::design::cut;
    use crate::design::geom::{self, TOLERANCE_MM};
    use crate::design::render::{Placement, render};

    /// A 40 mm square with a 20 mm square hole and a 6 mm square island in the hole.
    fn target(d: &mut Design) -> u64 {
        let mut outline = geom::rect(40.0, 40.0, 0.0);
        outline.extend(geom::rect(20.0, 20.0, 0.0));
        outline.extend(geom::rect(6.0, 6.0, 0.0));
        d.add(Shape::new(Kind::Path { d: outline }, (50.0, 50.0)))
    }

    fn area(d: &Design, id: u64) -> f64 {
        boolean::size(&boolean::area(d.get(id).unwrap()))
    }

    /// Each piece of the shape's outline on the mat, flattened.
    fn on_mat(s: &Shape) -> Vec<Vec<Poly>> {
        let m = s.matrix();
        pieces(&s.full_outline()).iter().map(|p| geom::flatten(&geom::transform(p, &m), TOLERANCE_MM)).collect()
    }

    #[test]
    fn outlines_split_into_the_pieces_they_are_drawn_in() {
        let mut d = Design::default();
        let id = target(&mut d);
        let s = d.get(id).unwrap();
        assert_eq!(s.piece_count(), 3);
        let all = s.full_outline();
        assert_eq!(pieces(&all).iter().map(|p| p.len()).sum::<usize>(), all.len(), "every part of the outline is in a piece");
        assert_eq!(leave_out(all.clone(), &[]), all);
        assert_eq!(leave_out(all.clone(), &[1]).len(), all.len() - pieces(&all)[1].len());
        assert_eq!(count(&[]), 0);
        assert_eq!(Shape::new(Kind::Rect { w: 10.0, h: 10.0, corner: 2.0 }, (0.0, 0.0)).piece_count(), 1);
        assert_eq!(within(&[0, 3, 4, 9], 3, 2), vec![0, 1]);
    }

    #[test]
    fn a_hole_left_out_fills_in_and_an_island_left_out_goes() {
        let mut d = Design::default();
        let id = target(&mut d);
        assert!((area(&d, id) - (1600.0 - 400.0 + 36.0)).abs() < 1e-6);
        assert!(d.toggle_piece(id, 1), "the hole");
        assert!((area(&d, id) - (1600.0 - 36.0)).abs() < 1e-6, "{}: the island is a hole in the square now", area(&d, id));
        assert!(d.toggle_piece(id, 2), "the island");
        assert!((area(&d, id) - 1600.0).abs() < 1e-6);
        assert!(geom::inside(&d.get(id).unwrap().polys(), (50.0, 50.0)));
        assert_eq!(d.get(id).unwrap().left_out, vec![1, 2]);
        // Clicking again brings it back.
        assert!(d.toggle_piece(id, 1));
        assert!((area(&d, id) - (1600.0 - 400.0)).abs() < 1e-6);
        d.show_every_piece(&[id]);
        assert!(d.get(id).unwrap().left_out.is_empty());
    }

    #[test]
    fn one_piece_is_always_kept() {
        let mut d = Design::default();
        let id = target(&mut d);
        assert!(d.toggle_piece(id, 0) && d.toggle_piece(id, 2));
        assert!(!d.toggle_piece(id, 1), "the last piece showing");
        assert!(!d.toggle_piece(id, 7), "no such piece");
        assert_eq!(d.get(id).unwrap().left_out, vec![0, 2]);
        assert!(d.get(id).unwrap().bounds().is_some());
        let square = d.add(Shape::new(Kind::Rect { w: 10.0, h: 10.0, corner: 0.0 }, (10.0, 10.0)));
        assert!(!d.toggle_piece(square, 0));
    }

    #[test]
    fn what_is_left_out_is_not_cut_drawn_or_hit() {
        let mut d = Design::default();
        let id = target(&mut d);
        let (hole, island) = ((50.0, 45.0), (50.0, 50.0));
        assert_eq!(cut::pieces(&d).len(), 3);
        assert!(!d.get(id).unwrap().hit(hole, 0.1) && d.get(id).unwrap().hit(island, 0.1));
        // Leave the outside out: the hole is a shape on its own, the island a hole in it.
        d.toggle_piece(id, 0);
        let s = d.get(id).unwrap();
        assert_eq!(cut::pieces(&d).len(), 2, "only what's left is cut");
        let b = s.bounds().unwrap();
        assert!((b.w() - 20.0).abs() < 1e-9 && (b.h() - 20.0).abs() < 1e-9, "the box is round what's left");
        assert!(s.hit(hole, 0.1) && !s.hit(island, 0.1) && !s.hit((50.0, 33.0), 0.1));
        let at = Placement { scale: 1.0, origin: (0.0, 0.0) };
        let px = render(&d, 100, 100, &at, 1.0).unwrap();
        let alpha = |x: u32, y: u32| px.pixel(x, y).map_or(0, |p| p.alpha());
        assert_eq!(alpha(50, 33), 0, "the outside isn't drawn");
        assert_eq!(alpha(50, 44), 255, "what was the hole is");
        assert_eq!(alpha(50, 50), 0, "and the island is a hole in it");
        // Its size and place don't change, so bringing the piece back puts it where it was.
        assert_eq!((s.x, s.y), (50.0, 50.0));
        assert!((s.size().0 - 40.0).abs() < 1e-9);
    }

    #[test]
    fn leaving_out_an_open_line_lets_a_drawing_fill() {
        let mut outline = geom::rect(20.0, 20.0, 0.0);
        outline.extend([El::Move((-10.0, 15.0)), El::Line((10.0, 15.0))]);
        let mut d = Design::default();
        let id = d.add(Shape::new(Kind::Path { d: outline }, (50.0, 50.0)));
        assert!(!d.get(id).unwrap().is_closed());
        d.toggle_piece(id, 1);
        assert!(d.get(id).unwrap().is_closed(), "a closed outline is all that's left");
    }

    #[test]
    fn the_smallest_piece_under_the_pointer_is_picked() {
        let mut d = Design::default();
        let id = target(&mut d);
        let mut s = d.get(id).unwrap().clone();
        s.rotation = 90.0;
        let pieces = on_mat(&s);
        assert_eq!(pick(&pieces, (50.0, 50.0), 0.5), Some(2), "the island, not the hole or the square");
        assert_eq!(pick(&pieces, (50.0, 45.0), 0.5), Some(1), "inside the hole");
        assert_eq!(pick(&pieces, (50.0, 35.0), 0.5), Some(0));
        assert_eq!(pick(&pieces, (50.0, 29.8), 0.5), Some(0), "near the outside's edge");
        assert_eq!(pick(&pieces, (0.0, 0.0), 0.5), None);
        // Lines are picked by their line.
        let line = Shape::new(Kind::Line { length: 20.0 }, (10.0, 10.0));
        assert_eq!(pick(&on_mat(&line), (12.0, 10.3), 0.5), Some(0));
    }

    #[test]
    fn letters_keep_their_pieces_through_edits_and_turning_into_letters() {
        let mut d = Design::default();
        let id = d.add(Shape::new(Kind::Text(Text { size: 40.0, ..Text::new("OO") }), (100.0, 100.0)));
        assert_eq!(d.get(id).unwrap().piece_count(), 4, "two outsides and two holes");
        let full = area(&d, id);
        // Fill in the second O's hole: which piece that is, by where it is.
        let pieces = on_mat(d.get(id).unwrap());
        let b = geom::union_all(pieces.iter().filter_map(|p| geom::Bounds::of_polys(p))).unwrap();
        let second_hole = (0..4).filter(|i| pieces[*i].iter().all(|p| p.pts.iter().all(|q| q.0 > b.center().0))).min_by(|x, y| {
            let a = |i: &usize| pieces[*i].iter().map(|p| p.area2().abs()).sum::<f64>();
            a(x).total_cmp(&a(y))
        });
        let hole = second_hole.unwrap();
        d.toggle_piece(id, hole);
        let filled = area(&d, id);
        assert!(filled > full + 10.0, "{filled} {full}");
        // Spacing and size keep it; other letters don't.
        let Kind::Text(t) = d.get(id).unwrap().kind.clone() else { panic!("not text") };
        d.set_text(id, Text { letter: 3.0, size: 30.0, ..t.clone() });
        assert_eq!(d.get(id).unwrap().left_out, vec![hole]);
        // Turned into letters, the second O keeps its hole filled and the first doesn't.
        let mut letters_of = d.clone();
        let letters = letters_of.text_to_letters(&[id]);
        assert_eq!(letters.len(), 2);
        let holes: Vec<usize> = letters.iter().map(|l| letters_of.get(*l).unwrap().left_out.len()).collect();
        assert_eq!(holes, vec![0, 1]);
        let each: f64 = letters.iter().map(|l| area(&letters_of, *l)).sum();
        assert!((each - area(&d, id)).abs() < 0.5, "{each} {}", area(&d, id));
        // As one shape, the same pieces are left out.
        let mut shape_of = d.clone();
        shape_of.text_to_shapes(&[id]);
        assert!((area(&shape_of, id) - area(&d, id)).abs() < 0.5);
        d.set_text(id, Text { text: "QO".into(), ..t });
        assert!(d.get(id).unwrap().left_out.is_empty(), "other letters start with every piece");
    }

    #[test]
    fn combining_uses_what_is_shown_and_uncombining_keeps_it() {
        let mut d = Design::default();
        let id = target(&mut d);
        d.toggle_piece(id, 1);
        d.get_mut(id).unwrap().rotation = 30.0;
        let other = d.add(Shape::new(Kind::Rect { w: 10.0, h: 10.0, corner: 0.0 }, (100.0, 50.0)));
        let both = d.combine(&[id, other], Combine::Unite).unwrap();
        assert!((area(&d, both) - (1600.0 - 36.0 + 100.0)).abs() < 0.01, "{}", area(&d, both));
        // Taken apart as it was, the piece is still left out, ready to bring back.
        let mut plain = d.clone();
        let back = plain.uncombine(&[both]);
        let again = back.iter().filter_map(|b| plain.get(*b)).find(|s| s.piece_count() == 3).unwrap();
        assert_eq!(again.left_out, vec![1]);
        // Stretched askew, it comes back as an outline of what was shown, twice the area.
        let s = d.get_mut(both).unwrap();
        s.sx = 2.0;
        s.rotation = 20.0;
        let back = d.uncombine(&[both]);
        let target = back.iter().filter_map(|b| d.get(*b)).find(|s| s.piece_count() == 2).unwrap();
        assert!(target.left_out.is_empty() && matches!(target.kind, Kind::Path { .. }));
        assert!((area(&d, target.id) - 2.0 * (1600.0 - 36.0)).abs() < 0.01, "{}", area(&d, target.id));
    }

    #[test]
    fn what_is_left_out_saves_and_reads_back() {
        let mut d = Design::default();
        let id = target(&mut d);
        let plain = serde_json::to_string(&d).unwrap();
        assert!(!plain.contains("left_out"), "nothing is saved when nothing is left out");
        d.toggle_piece(id, 2);
        let json = serde_json::to_string(&d).unwrap();
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back.get(id).unwrap().left_out, vec![2]);
        let old: Design = serde_json::from_str(&plain).unwrap();
        assert!(old.get(id).unwrap().left_out.is_empty());
    }
}
