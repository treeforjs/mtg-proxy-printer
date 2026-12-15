//! Jigsaw puzzles: pieces with round tabs, cut as lines across and down the puzzle and a
//! border round it, so no edge between two pieces is cut twice. Each tab goes in or out and
//! differs a little from the next, from a seed, so the same seed always makes the same
//! puzzle. Over a picture, the picture prints and the pieces are cut where it printed.

use std::f64::consts::PI;

use super::geom::{Affine, El, Point};
use super::{Design, Kind, Shape};

/// The smallest a piece can be each way, in millimetres: the tabs of smaller pieces tear.
pub const MIN_PIECE_MM: f64 = 10.0;
/// The most pieces there can be across, or down.
pub const MOST_PIECES: u32 = 40;
/// How far a tab reaches into the next piece, as a share of the piece, in percent.
pub const TAB_RANGE: (f64, f64) = (18.0, 34.0);

/// A jigsaw puzzle's settings. Lengths in millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct Jigsaw {
    /// How big it is, when it isn't over a picture.
    pub size: (f64, f64),
    /// How many pieces across, and down.
    pub across: u32,
    pub down: u32,
    /// How far a tab reaches into the piece next to it, as a share of the piece, in percent.
    pub tab: f64,
    /// How much the tabs differ from each other, 0–100.
    pub vary: f64,
    /// How round the border's corners are.
    pub corner: f64,
    /// Which puzzle of all those these settings could make.
    pub seed: u64,
}

impl Default for Jigsaw {
    fn default() -> Self {
        Self { size: (180.0, 120.0), across: 6, down: 4, tab: 28.0, vary: 50.0, corner: 0.0, seed: 1 }
    }
}

impl Jigsaw {
    /// Another puzzle, with the same settings.
    pub fn shuffle(&mut self) {
        self.seed = Rng(self.seed).next_u64();
    }

    /// How big each piece is.
    pub fn piece(&self) -> (f64, f64) {
        (self.size.0 / f64::from(self.across.max(1)), self.size.1 / f64::from(self.down.max(1)))
    }

    /// How many pieces there are.
    pub fn pieces(&self) -> u32 {
        self.across.saturating_mul(self.down)
    }
}

/// A little random number generator (SplitMix64): the same seed, the same tabs.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// From -1 to 1.
    fn spread(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }

    fn coin(&mut self) -> bool {
        self.next_u64() >> 63 == 1
    }
}

/// One edge between two pieces, `len` long, its tab sized for pieces `k` across at their
/// narrowest. Made along the u axis from (0, 0) to (len, 0), the tab reaching up, to v more
/// than 0.
struct Edge {
    len: f64,
    /// Where the middle of the tab's head is along the edge.
    centre: f64,
    /// The head's radius, and how far above the edge its middle is.
    r: f64,
    above: f64,
    /// Where the neck meets the head each side, as an angle below the head's middle.
    left: f64,
    right: f64,
    /// How far the neck reaches in under the head each side.
    pull: (f64, f64),
    /// How far the edge rises near its ends, which the edges either side match so a line
    /// runs on smoothly from one edge to the next.
    rise: (f64, f64),
}

/// Where the curves near an edge's ends are pulled to, as a share of its length.
const HANDLE: f64 = 0.3;

impl Edge {
    fn new(len: f64, k: f64, tab: f64, vary: f64, rng: &mut Rng) -> Edge {
        // A tab reaching `tab` of the piece: a gap above the edge, then the round head.
        let reach = k * tab;
        let r = reach / 2.4 * (1.0 + 0.12 * vary * rng.spread());
        let above = r * (1.0 + 0.4 * (1.0 + 0.3 * vary * rng.spread()));
        let centre = len * (0.5 + 0.05 * vary * rng.spread());
        let angle = |rng: &mut Rng| (30.0 + 8.0 * vary * rng.spread()).to_radians();
        let (left, right) = (angle(rng), angle(rng));
        let pull = |rng: &mut Rng| r * (0.7 + 0.15 * vary * rng.spread());
        let pull = (pull(rng), pull(rng));
        Edge { len, centre, r, above, left, right, pull, rise: (0.0, 0.0) }
    }

    /// The edge as curves, from where it starts (not included) to its end.
    fn curves(&self) -> Vec<(Point, Point, Point)> {
        let (c, r, len) = (self.centre, self.r, self.len);
        let head = (c, self.above);
        let on_head = |a: f64| (head.0 + r * a.cos(), head.1 + r * a.sin());
        // Over the top, the other way round from the way angles grow: from the lower left of
        // the head, where the neck meets it, to its lower right.
        let (a0, a1) = (PI + self.left, -self.right);
        let (b, d) = (on_head(a0), on_head(a1));
        let along = |a: f64| (a.sin(), -a.cos());
        let (tb, td) = (along(a0), along(a1));
        let mut out = vec![((len * HANDLE, self.rise.0), (b.0 - tb.0 * self.pull.0, b.1 - tb.1 * self.pull.0), b)];
        const STEPS: usize = 4;
        let step = (a1 - a0) / STEPS as f64;
        let handle = 4.0 / 3.0 * (step / 4.0).abs().tan() * r;
        for i in 0..STEPS {
            let (from, to) = (a0 + step * i as f64, a0 + step * (i + 1) as f64);
            let (p, q) = (on_head(from), on_head(to));
            let (tp, tq) = (along(from), along(to));
            out.push(((p.0 + tp.0 * handle, p.1 + tp.1 * handle), (q.0 - tq.0 * handle, q.1 - tq.1 * handle), q));
        }
        out.push(((d.0 + td.0 * self.pull.1, d.1 + td.1 * self.pull.1), (len * (1.0 - HANDLE), self.rise.1), (len, 0.0)));
        out
    }
}

/// The edges of a line of pieces, `count` of them each `len` long, each tab going one way
/// or the other: the edges, and which way each tab goes (1 or -1).
fn line(count: u32, len: f64, k: f64, j: &Jigsaw, rng: &mut Rng) -> Vec<(Edge, f64)> {
    let (tab, vary) = (j.tab.clamp(TAB_RANGE.0, TAB_RANGE.1) / 100.0, j.vary.clamp(0.0, 100.0) / 100.0);
    let mut out: Vec<(Edge, f64)> = Vec::new();
    for _ in 0..count {
        let mut e = Edge::new(len, k, tab, vary, rng);
        let way = if rng.coin() { 1.0 } else { -1.0 };
        // Where the last edge ended, this one starts the same way on, so there's no corner
        // where they meet.
        let before = out.last().map_or(0.0, |(prev, w): &(Edge, f64)| -prev.rise.1 * w);
        e.rise = (before * way, 0.03 * len * vary * rng.spread());
        out.push((e, way));
    }
    if let Some((last, _)) = out.last_mut() {
        last.rise.1 = 0.0;
    }
    out
}

/// The puzzle: its border, then the lines between its pieces (one shape of open lines, each
/// from the border to the border), placed from its top-left corner.
pub fn make(j: &Jigsaw) -> Result<Vec<Shape>, String> {
    let (w, h) = j.size;
    if !(1..=MOST_PIECES).contains(&j.across) || !(1..=MOST_PIECES).contains(&j.down) {
        return Err(format!("A jigsaw can have from 1 to {MOST_PIECES} pieces across, and down."));
    }
    if j.pieces() < 2 {
        return Err("A jigsaw needs at least two pieces.".into());
    }
    let (pw, ph) = j.piece();
    if pw.is_nan() || ph.is_nan() || pw < MIN_PIECE_MM || ph < MIN_PIECE_MM {
        return Err(format!(
            "Each piece would be {} × {} mm. Make the puzzle bigger, or have fewer pieces, so each is at least {MIN_PIECE_MM} mm each way.",
            super::geom::short(pw),
            super::geom::short(ph)
        ));
    }
    let k = pw.min(ph);
    let mut rng = Rng(j.seed);
    let mut d = Vec::new();
    // Across: a line under each row but the last, each edge's tab reaching up or down.
    for row in 1..j.down {
        let y = ph * f64::from(row);
        d.push(El::Move((0.0, y)));
        for (col, (e, way)) in line(j.across, pw, k, j, &mut rng).iter().enumerate() {
            let m = Affine([1.0, 0.0, 0.0, -way, pw * col as f64, y]);
            d.extend(e.curves().into_iter().map(|(a, b, c)| El::Cubic(m.apply(a), m.apply(b), m.apply(c))));
        }
    }
    // Down: a line right of each column but the last.
    for col in 1..j.across {
        let x = pw * f64::from(col);
        d.push(El::Move((x, 0.0)));
        for (row, (e, way)) in line(j.down, ph, k, j, &mut rng).iter().enumerate() {
            let m = Affine([0.0, 1.0, *way, 0.0, x, ph * row as f64]);
            d.extend(e.curves().into_iter().map(|(a, b, c)| El::Cubic(m.apply(a), m.apply(b), m.apply(c))));
        }
    }
    let corner = j.corner.clamp(0.0, k / 2.0);
    let border = Shape { name: "Jigsaw".to_owned(), ..Shape::new(Kind::Rect { w, h, corner }, (w / 2.0, h / 2.0)) };
    Ok(vec![border, Shape::from_path(&d, "Jigsaw pieces")])
}

impl Design {
    /// Add a jigsaw (its border, then the lines between its pieces) as one group, over the
    /// picture `over` when there's one, or in the middle of the material. Over a picture it
    /// takes the picture's place and turn, the border just behind it (so the picture shows)
    /// and the lines just in front, grouped with it. The lines are a shade darker than the
    /// border, to show on it. Returns their ids.
    pub fn add_jigsaw(&mut self, parts: Vec<Shape>, over: Option<u64>) -> Vec<u64> {
        let mut parts = parts.into_iter();
        let (Some(border), Some(lines)) = (parts.next(), parts.next()) else { return Vec::new() };
        let Some(b) = border.bounds() else { return Vec::new() };
        let picture = over.and_then(|id| self.get(id)).filter(|s| matches!(s.kind, Kind::Image(_))).cloned();
        let place = match &picture {
            Some(p) => Affine::translate(-b.center().0, -b.center().1).then(&Affine::rotate(p.rotation)).then(&Affine::translate(p.x, p.y)),
            None => {
                let (mx, my) = self.middle();
                let dx = if b.w() <= self.material.w { mx - b.center().0 } else { -b.x0 };
                let dy = if b.h() <= self.material.h { my - b.center().1 } else { -b.y0 };
                Affine::translate(dx, dy)
            }
        };
        let turn = picture.as_ref().map_or(0.0, |p| p.rotation);
        let placed = |s: Shape| {
            let (x, y) = place.apply((s.x, s.y));
            Shape { x, y, rotation: turn, ..s }
        };
        let border = self.add(placed(border));
        let colour = self.get(border).map(|s| s.colour).unwrap_or(super::COLOURS[0]);
        let lines = self.add(Shape { colour: super::render::fold_colour(colour), ..placed(lines) });
        let Some(pic) = picture else {
            self.group(&[border, lines]);
            return vec![border, lines];
        };
        // The border behind the picture and the lines in front of it.
        let take = |shapes: &mut Vec<Shape>, id: u64| shapes.iter().position(|s| s.id == id).map(|i| shapes.remove(i));
        let (Some(bs), Some(ls)) = (take(&mut self.shapes, border), take(&mut self.shapes, lines)) else { return Vec::new() };
        let at = self.shapes.iter().position(|s| s.id == pic.id).unwrap_or(self.shapes.len());
        self.shapes.insert(at.min(self.shapes.len()), bs);
        self.shapes.insert((at + 2).min(self.shapes.len()), ls);
        match pic.group {
            Some(g) => {
                for id in [border, lines] {
                    if let Some(s) = self.get_mut(id) {
                        s.group = Some(g);
                    }
                }
            }
            None => {
                self.group(&[pic.id, border, lines]);
            }
        }
        vec![border, lines]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutter::gpgl::CutSettings;
    use crate::design::geom::{self, Bounds, Poly};
    use crate::design::{Material, boolean, cut, picture, print};
    use crate::layout::LayoutSettings;

    fn near(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() < tol
    }

    /// The lines between the pieces, flattened, where they are.
    fn lines(parts: &[Shape]) -> Vec<Poly> {
        parts[1].polys()
    }

    /// Where segments `a`–`b` and `c`–`d` cross or touch, if they do.
    fn meet(a: Point, b: Point, c: Point, d: Point) -> Option<Point> {
        let (r, s) = ((b.0 - a.0, b.1 - a.1), (d.0 - c.0, d.1 - c.1));
        let den = r.0 * s.1 - r.1 * s.0;
        if den.abs() < 1e-12 {
            return None;
        }
        let t = ((c.0 - a.0) * s.1 - (c.1 - a.1) * s.0) / den;
        let u = ((c.0 - a.0) * r.1 - (c.1 - a.1) * r.0) / den;
        let on = |v: f64| (-1e-9..=1.0 + 1e-9).contains(&v);
        (on(t) && on(u)).then_some((a.0 + r.0 * t, a.1 + r.1 * t))
    }

    /// Every point where two lines meet, or a line meets itself other than where one of its
    /// segments runs on into the next. The lines are split into runs of segments with a box
    /// round each, and only runs whose boxes meet are compared.
    fn crossings(polys: &[Poly]) -> Vec<(usize, usize, Point)> {
        const RUN: usize = 12;
        let runs: Vec<(usize, usize, Bounds)> = polys
            .iter()
            .enumerate()
            .flat_map(|(k, p)| {
                (0..p.pts.len() - 1).step_by(RUN).map(move |i| (k, i, Bounds::of_points(&p.pts[i..(i + RUN + 1).min(p.pts.len())]).unwrap()))
            })
            .collect();
        let mut out = Vec::new();
        for (n, (ka, ia, ba)) in runs.iter().enumerate() {
            for (kb, ib, bb) in runs.iter().skip(n) {
                if !ba.expand(1e-6).intersects(bb) {
                    continue;
                }
                let (pa, pb) = (&polys[*ka].pts, &polys[*kb].pts);
                for i in *ia..(*ia + RUN).min(pa.len() - 1) {
                    for j in *ib..(*ib + RUN).min(pb.len() - 1) {
                        if ka == kb && j <= i + 1 {
                            continue;
                        }
                        if let Some(p) = meet(pa[i], pa[i + 1], pb[j], pb[j + 1]) {
                            out.push((*ka, *kb, p));
                        }
                    }
                }
            }
        }
        out
    }

    #[test]
    fn the_lines_cut_the_puzzle_into_its_pieces() {
        for (across, down) in [(6, 4), (3, 5), (2, 1), (1, 3), (7, 7)] {
            let j = Jigsaw { size: (210.0, 190.0), across, down, ..Jigsaw::default() };
            let parts = make(&j).unwrap();
            assert_eq!(parts.len(), 2);
            assert!(parts[0].is_closed() && !parts[1].is_closed(), "the pieces are cut as lines");
            // A line across under each row but the last, and down beside each column but the
            // last: each cut once, from one side of the border to the other.
            let polys = lines(&parts);
            assert_eq!(polys.len() as u32, (down - 1) + (across - 1), "{across} × {down}");
            assert!(polys.iter().all(|p| !p.closed));
            let mut d = Design::default();
            let ids = d.add_jigsaw(parts, None);
            let pieces = d.slice(&ids).unwrap();
            assert_eq!(pieces.len() as u32, across * down, "{across} × {down}");
            // Each piece is about its share of the puzzle, the tabs it gains and loses near
            // enough evening out, and together they're the whole of it.
            let (pw, ph) = j.piece();
            let areas: Vec<f64> = pieces.iter().map(|id| boolean::size(&boolean::area(d.get(*id).unwrap()))).collect();
            assert!(areas.iter().all(|a| *a > pw * ph * 0.7 && *a < pw * ph * 1.3), "{areas:?} for {pw} × {ph}");
            assert!(near(areas.iter().sum::<f64>(), 210.0 * 190.0, 1.0));
        }
    }

    fn on_edge(p: Point, (w, h): (f64, f64)) -> bool {
        near(p.0, 0.0, 1e-9) || near(p.0, w, 1e-9) || near(p.1, 0.0, 1e-9) || near(p.1, h, 1e-9)
    }

    #[test]
    fn the_lines_meet_each_other_and_the_border_only_where_they_cross() {
        let mut all = vec![Jigsaw::default()];
        for seed in 0..24 {
            all.push(Jigsaw { tab: TAB_RANGE.1, vary: 100.0, seed, ..Jigsaw::default() });
        }
        // Long, thin pieces too, and a rounded border.
        let most = Jigsaw { tab: TAB_RANGE.1, vary: 100.0, ..Jigsaw::default() };
        all.push(Jigsaw { size: (200.0, 60.0), across: 5, down: 4, corner: 6.0, seed: 3, ..most.clone() });
        all.push(Jigsaw { size: (60.0, 200.0), across: 4, down: 5, corner: 50.0, seed: 4, ..most });
        for j in all {
            let parts = make(&j).unwrap();
            let polys = lines(&parts);
            let (pw, ph) = j.piece();
            let across = (j.down - 1) as usize;
            let mut corners = std::collections::BTreeSet::new();
            for (a, b, p) in crossings(&polys) {
                // Only a line across and a line down meet, and only where they cross, at the
                // corner of four pieces.
                let (col, row) = ((p.0 / pw).round(), (p.1 / ph).round());
                let corner = near(p.0, col * pw, 1e-6) && near(p.1, row * ph, 1e-6);
                assert!((a < across) != (b < across) && corner, "seed {}: lines {a} and {b} meet at {p:?}", j.seed);
                corners.insert((col as u32, row as u32));
            }
            assert_eq!(corners.len() as u32, (j.across - 1) * (j.down - 1));
            // Each runs from the border to the border, inside it all the way.
            let border = parts[0].polys();
            for p in &polys {
                for end in [p.pts[0], p.pts[p.pts.len() - 1]] {
                    assert!(on_edge(end, j.size) && geom::distance_to(&border, end) < 1e-6, "{end:?}");
                }
                for q in &p.pts[1..p.pts.len() - 1] {
                    assert!(geom::inside(&border, *q) && geom::distance_to(&border, *q) > 0.1, "seed {}: {q:?}", j.seed);
                }
            }
        }
    }

    #[test]
    fn the_same_seed_makes_the_same_puzzle() {
        let j = Jigsaw::default();
        assert_eq!(make(&j).unwrap(), make(&j).unwrap());
        let mut other = j.clone();
        other.shuffle();
        assert_ne!(other.seed, j.seed);
        assert_ne!(make(&other).unwrap()[1], make(&j).unwrap()[1], "shuffled, the tabs change");
        assert_eq!(make(&other).unwrap()[0], make(&j).unwrap()[0], "but not the border");
        // With nothing varied, every tab is the same, going one way or the other.
        let plain = lines(&make(&Jigsaw { vary: 0.0, across: 2, down: 2, size: (100.0, 100.0), ..j }).unwrap());
        let reach = |p: &Poly| Bounds::of_points(&p.pts).unwrap();
        let (a, d) = (reach(&plain[0]), reach(&plain[1]));
        assert!(near(a.h(), d.w(), 1e-9), "{a:?} {d:?}");
    }

    #[test]
    fn pieces_too_small_or_too_many_are_refused() {
        let j = Jigsaw::default();
        let err = make(&Jigsaw { size: (50.0, 30.0), ..j.clone() }).unwrap_err();
        assert!(err.starts_with("Each piece would be 8.33 × 7.5 mm."), "{err}");
        assert!(make(&Jigsaw { across: 1, down: 1, ..j.clone() }).is_err());
        assert!(make(&Jigsaw { across: 0, ..j.clone() }).is_err());
        assert!(make(&Jigsaw { across: MOST_PIECES + 1, size: (2000.0, 120.0), ..j.clone() }).is_err());
        assert!(make(&Jigsaw { size: (f64::NAN, 120.0), ..j }).is_err());
    }

    #[test]
    fn the_lines_are_cut_before_the_border() {
        let mut d = Design::default();
        d.add_jigsaw(make(&Jigsaw::default()).unwrap(), None);
        let steps = cut::steps(&d);
        let [(cut::Step::Cut, pieces)] = steps.as_slice() else { panic!("{steps:?}") };
        assert_eq!(pieces.len(), 3 + 5 + 1);
        assert_eq!(pieces.iter().filter(|p| p.poly.closed).count(), 1);
        assert!(pieces.last().is_some_and(|p| p.poly.closed), "the border is cut last, freeing the puzzle");
        // The lines are a shade darker than the border, so they show on it, and it's all one
        // group in the middle of the material.
        assert_eq!(d.shapes[1].colour, crate::design::render::fold_colour(d.shapes[0].colour));
        assert!(d.shapes[0].group.is_some() && d.shapes[0].group == d.shapes[1].group);
        let b = d.bounds(&[d.shapes[0].id]).unwrap();
        assert!(near(b.center().0, 152.4, 1e-6) && near(b.center().1, 152.4, 1e-6) && near(b.w(), 180.0, 1e-6));
    }

    #[test]
    fn over_a_picture_the_picture_prints_and_the_pieces_are_cut_where_it_printed() {
        let layout = LayoutSettings::default();
        let mut d = Design { material: Material { w: 215.9, h: 279.4 }, ..Design::default() };
        let img = image::RgbaImage::from_fn(300, 200, |x, y| image::Rgba([(x % 256) as u8, (y % 256) as u8, 128, 255]));
        let p = picture::Picture::from_bytes(picture::tests::png(&img, Some(50.8))).unwrap();
        let pic = d.add(Shape { x: 108.0, y: 140.0, rotation: 90.0, ..picture::shape(p, "Holiday") });
        let before = d.get(pic).unwrap().bounds().unwrap();
        let j = Jigsaw { size: d.get(pic).unwrap().size(), across: 5, down: 3, ..Jigsaw::default() };
        let ids = d.add_jigsaw(make(&j).unwrap(), Some(pic));
        // It covers the picture exactly, turned as it is.
        let b = d.bounds(&ids).unwrap();
        assert!(
            [(b.x0, before.x0), (b.y0, before.y0), (b.x1, before.x1), (b.y1, before.y1)].iter().all(|(a, c)| near(*a, *c, 1e-6)),
            "{b:?} {before:?}"
        );
        assert!(d.shapes.iter().all(|s| s.rotation == 90.0));
        // The border behind the picture and the lines in front, all grouped.
        let order: Vec<u64> = d.shapes.iter().map(|s| s.id).collect();
        assert_eq!(order, [ids[0], pic, ids[1]]);
        assert!(d.shapes.iter().all(|s| s.group.is_some() && s.group == d.shapes[0].group));
        // The picture prints, then the border and the lines are cut where it printed.
        assert!(print::prints(&d));
        assert!(print::check(&d, &layout).is_ok());
        assert_eq!(cut::pieces(&d).len(), 1 + 2 + 4);
        let stages = print::job(&d, &layout, &CutSettings::default()).unwrap();
        assert!(!stages.is_empty() && stages.iter().all(|s| s.job.marks.is_some()));
        // Over a picture already in a group, it joins that group.
        let mut grouped = d.clone();
        grouped.delete(&ids);
        grouped.ungroup(&[pic]);
        let dot = grouped.add(Shape::new(Kind::Ellipse { w: 5.0, h: 5.0 }, (10.0, 10.0)));
        let g = grouped.group(&[pic, dot]).unwrap();
        let more = grouped.add_jigsaw(make(&j).unwrap(), Some(pic));
        assert!(more.iter().all(|id| grouped.get(*id).unwrap().group == Some(g)));
    }
}
