//! Text set along a path: the outline of any shape, not only a circle. Each letter goes as
//! far along the path as it is along its line, turned to the way the path runs there, and
//! the text keeps its own copy of the path, so the shape it came from can be hidden,
//! changed or deleted.

use std::ops::Not;

use serde::{Deserialize, Serialize};

use super::{Letter, Text};
use crate::design::geom::{self, Affine, Bounds, El, Point};
use crate::design::{Design, Kind, Shape};

/// Which side of the path the letters are on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// Standing on it, as on a line.
    #[default]
    Above,
    /// With the path through their middles.
    On,
    /// Hanging from it.
    Below,
}

impl Side {
    pub const ALL: [Side; 3] = [Side::Above, Side::On, Side::Below];

    pub fn label(self) -> &'static str {
        match self {
            Side::Above => "Above",
            Side::On => "On",
            Side::Below => "Below",
        }
    }
}

/// The path a piece of text follows, and where on it the text goes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextPath {
    /// The path, in the space the letters are laid out in: the text's own, before it's
    /// centred (see [`super::Laid::offset`]).
    #[serde(with = "geom::svg_data")]
    pub d: Vec<El>,
    /// How far along the path the text starts, or has its middle when it's centred, as a
    /// percentage of the path's length.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub at: f64,
    #[serde(default, skip_serializing_if = "Not::not")]
    pub centred: bool,
    #[serde(default, skip_serializing_if = "is_above")]
    pub side: Side,
    /// The letters go the other way along the path, on its other side.
    #[serde(default, skip_serializing_if = "Not::not")]
    pub flip: bool,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn is_above(s: &Side) -> bool {
    *s == Side::Above
}

impl TextPath {
    /// How long the path is, in millimetres.
    pub fn length(&self) -> f64 {
        Track::of(&self.d, false).map_or(0.0, |t| t.length())
    }

    /// Whether the path comes back round to where it starts, so the text can run on past it.
    pub fn closed(&self) -> bool {
        Track::of(&self.d, false).is_some_and(|t| t.closed)
    }
}

/// The path's numbers, for the layout cache.
pub(super) fn key(p: &TextPath) -> Vec<u64> {
    let mut out = vec![p.at.to_bits(), u64::from(p.centred), p.side as u64, u64::from(p.flip)];
    let mut push = |tag: u64, pts: &[Point]| {
        out.push(tag);
        out.extend(pts.iter().flat_map(|(x, y)| [x.to_bits(), y.to_bits()]));
    };
    for el in &p.d {
        match *el {
            El::Move(a) => push(0, &[a]),
            El::Line(a) => push(1, &[a]),
            El::Quad(c, a) => push(2, &[c, a]),
            El::Cubic(c1, c2, a) => push(3, &[c1, c2, a]),
            El::Close => push(4, &[]),
        }
    }
    out
}

/// A path flattened, and measured along its length.
struct Track {
    pts: Vec<Point>,
    /// How far along the path each point is.
    at: Vec<f64>,
    closed: bool,
}

impl Track {
    /// The longest piece of the outline, run backwards when `flip`; nothing when it has no
    /// length.
    fn of(d: &[El], flip: bool) -> Option<Track> {
        let poly = geom::flatten(d, geom::TOLERANCE_MM).into_iter().max_by(|a, b| a.length().total_cmp(&b.length()))?;
        let mut pts = poly.cut_points();
        if flip {
            pts.reverse();
        }
        pts.dedup_by(|a, b| geom::dist(*a, *b) < 1e-9);
        let mut at = Vec::with_capacity(pts.len());
        let mut total = 0.0;
        for (i, &p) in pts.iter().enumerate() {
            if let Some(&before) = i.checked_sub(1).and_then(|j| pts.get(j)) {
                total += geom::dist(before, p);
            }
            at.push(total);
        }
        (total > 1e-6).then_some(Track { pts, at, closed: poly.closed })
    }

    fn length(&self) -> f64 {
        self.at.last().copied().unwrap_or(0.0)
    }

    /// The point `s` along the path. Round a closed path it goes on round; past the ends of
    /// an open one it carries on straight.
    fn point(&self, s: f64) -> Point {
        let len = self.length();
        let s = if self.closed { s.rem_euclid(len) } else { s };
        let last = self.pts.len().saturating_sub(2);
        let i = self.at.partition_point(|&a| a <= s).saturating_sub(1).min(last);
        let (Some(&a), Some(&b), Some(&sa), Some(&sb)) = (self.pts.get(i), self.pts.get(i + 1), self.at.get(i), self.at.get(i + 1)) else {
            return self.pts.first().copied().unwrap_or_default();
        };
        let f = (s - sa) / (sb - sa).max(1e-12);
        (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)
    }

    /// Twice the area inside, more than nothing when it goes round clockwise on the page.
    fn area2(&self) -> f64 {
        geom::Poly::closed(self.pts.clone()).area2()
    }

    /// How far along the topmost point is.
    fn top(&self) -> f64 {
        self.pts.iter().zip(&self.at).min_by(|a, b| a.0.1.total_cmp(&b.0.1)).map_or(0.0, |(_, &s)| s)
    }
}

/// Set the letters, laid out in lines `width` long, along the path: each letter as far along
/// it as its middle is along its line, turned to the way the path runs there. Says whether
/// the text is longer than the path: past an open path's ends, or round a closed one and
/// into itself.
pub(super) fn place(letters: &mut [Letter], width: f64, p: &TextPath) -> bool {
    let Some(track) = Track::of(&p.d, p.flip) else { return false };
    let len = track.length();
    let boxes: Vec<Option<Bounds>> = letters.iter().map(|l| Bounds::of_polys(&geom::flatten(&l.outline, geom::TOLERANCE_MM))).collect();
    let (top, bottom) = boxes.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(t, b), x| (t.min(x.y0), b.max(x.y1)));
    if !top.is_finite() {
        return false;
    }
    // How far above the first line's baseline the path goes through the letters.
    let rise = match p.side {
        Side::Above => 0.0,
        Side::On => (top + bottom) / 2.0,
        Side::Below => top,
    };
    let start = p.at / 100.0 * len - if p.centred { width / 2.0 } else { 0.0 };
    let mut too_long = track.closed && width > len + 1e-6;
    for (l, b) in letters.iter_mut().zip(boxes) {
        let Some(b) = b else { continue };
        let middle = (b.x0 + b.x1) / 2.0;
        let half = (b.w() / 2.0).max(0.05);
        let s = start + middle;
        if !track.closed && (s - half < -1e-6 || s + half > len + 1e-6) {
            too_long = true;
        }
        // Turned along the path from one side of the letter to the other, so a letter on a
        // corner leans halfway round it.
        let (from, to) = (track.point(s - half), track.point(s + half));
        let turn = (to.1 - from.1).atan2(to.0 - from.0).to_degrees();
        let (x, y) = track.point(s);
        let m = Affine::translate(-middle, -rise).then(&Affine::rotate(turn)).then(&Affine::translate(x, y));
        l.outline = geom::transform(&l.outline, &m);
    }
    too_long
}

impl Design {
    /// The text and the shape for it to follow, when those two are what's selected.
    pub fn text_and_path(&self, ids: &[u64]) -> Option<(u64, u64)> {
        let [a, b] = ids else { return None };
        let (sa, sb) = (self.get(*a)?, self.get(*b)?);
        let follows = |s: &Shape| !matches!(s.kind, Kind::Text(_) | Kind::Image(_)) && Track::of(&s.world(), false).is_some();
        match (&sa.kind, &sb.kind) {
            (Kind::Text(_), _) if follows(sb) => Some((*a, *b)),
            (_, Kind::Text(_)) if follows(sa) => Some((*b, *a)),
            _ => None,
        }
    }

    /// Set the text along the outline of the shape `path`, where it is on the mat, its middle
    /// at the top of a closed outline or halfway along an open one. The shape stays as it is.
    /// False when it can't be done.
    pub fn put_text_on_path(&mut self, text: u64, path: u64) -> bool {
        let Some(world) = self.get(path).filter(|s| !matches!(s.kind, Kind::Text(_) | Kind::Image(_))).map(Shape::world) else {
            return false;
        };
        let Some(s) = self.get_mut(text) else { return false };
        let Kind::Text(t) = &s.kind else { return false };
        let m = s.matrix();
        let Some(d) = m.invert().map(|inv| geom::transform(&world, &inv)) else { return false };
        let Some(track) = Track::of(&d, false) else { return false };
        // Clockwise round a loop and left to right along a line, so the letters stand up on top.
        let (first, last) = (track.pts.first().copied().unwrap_or_default(), track.pts.last().copied().unwrap_or_default());
        let flip = if track.closed { track.area2() < 0.0 } else { last.0 < first.0 };
        let Some(track) = Track::of(&d, flip) else { return false };
        let at = if track.closed { track.top() / track.length() * 100.0 } else { 50.0 };
        let new = Text { path: Some(TextPath { d, at, centred: true, side: Side::Above, flip }), ..t.clone() };
        let offset = new.laid().offset;
        s.kind = Kind::Text(new);
        // The path where it was on the mat.
        (s.x, s.y) = m.apply((-offset.0, -offset.1));
        true
    }

    /// Set the texts in straight lines again, each where it is.
    pub fn take_text_off_path(&mut self, ids: &[u64]) {
        for s in self.shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            if let Kind::Text(t) = &mut s.kind {
                t.path = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Text {
        Text::new(s)
    }

    fn bounds(outline: &[El]) -> Bounds {
        Bounds::of_polys(&geom::flatten(outline, geom::TOLERANCE_MM)).unwrap()
    }

    /// The text along `d`, laid out.
    fn along(t: &Text, d: Vec<El>, at: f64, centred: bool, side: Side, flip: bool) -> Text {
        Text { path: Some(TextPath { d, at, centred, side, flip }), ..t.clone() }
    }

    fn line(x0: f64, x1: f64) -> Vec<El> {
        vec![El::Move((x0, 0.0)), El::Line((x1, 0.0))]
    }

    /// Each letter's box where the path is, before the text's centred.
    fn on_path(t: &Text) -> Vec<Bounds> {
        let l = t.laid();
        l.letters.iter().map(|x| bounds(&geom::transform(&x.outline, &Affine::translate(-l.offset.0, -l.offset.1)))).collect()
    }

    #[test]
    fn along_a_straight_path_letters_sit_as_straight_text_does() {
        let plain = text("Hello there");
        let straight = plain.laid();
        let laid = along(&plain, line(-100.0, 150.0), 0.0, false, Side::Above, false).laid();
        assert_eq!(laid.letters.len(), straight.letters.len());
        for (a, b) in laid.letters.iter().zip(&straight.letters) {
            let (a, b) = (bounds(&a.outline), bounds(&b.outline));
            assert!((a.x0 - b.x0).abs() < 1e-6 && (a.y0 - b.y0).abs() < 1e-6 && (a.x1 - b.x1).abs() < 1e-6, "{a:?} {b:?}");
        }
        assert!(!laid.too_long);
        // Where the path is: on the baseline, from the start of the path.
        let boxes = on_path(&along(&plain, line(-100.0, 150.0), 0.0, false, Side::Above, false));
        assert!(boxes.iter().all(|b| b.y1.abs() < 0.3), "{boxes:?}");
        assert!((boxes[0].x0 + 100.0).abs() < 3.0, "{:?}", boxes[0]);
    }

    #[test]
    fn round_an_arc_it_matches_the_curve() {
        let plain = text("HHHHHHHH");
        let curved = Text { curve: 90.0, ..plain.clone() }.laid();
        // The circle the curve bends round, the text's middle at its top.
        let r = curved.advance / 90f64.to_radians();
        let laid = along(&plain, geom::ellipse(2.0 * r, 2.0 * r), 0.0, true, Side::Above, false).laid();
        // The curve bends each letter as well, a little wider at its top; along a path each
        // letter keeps its shape. They sit in the same places on the same circle.
        assert!((laid.size.0 - curved.size.0).abs() < 2.0 && (laid.size.1 - curved.size.1).abs() < 0.5, "{:?} {:?}", laid.size, curved.size);
        // Where each letter's weight is, measured from the top of the circle.
        let middles = |l: &crate::design::text::Laid, top: Point| -> Vec<Point> {
            let to = Affine::translate(-l.offset.0 - top.0, -l.offset.1 - top.1);
            l.letters.iter().map(|x| centroid(&geom::transform(&x.outline, &to))).collect()
        };
        let (a, b) = (middles(&laid, (0.0, -r)), middles(&curved, (curved.advance / 2.0, 0.0)));
        for (a, b) in a.iter().zip(&b) {
            assert!(geom::dist(*a, *b) < 0.1, "{a:?} {b:?}");
        }
    }

    /// The middle of the area inside an outline.
    fn centroid(outline: &[El]) -> Point {
        let (mut a, mut x, mut y) = (0.0, 0.0, 0.0);
        for p in geom::flatten(outline, geom::TOLERANCE_MM) {
            for (p, q) in p.edges() {
                let cross = p.0 * q.1 - q.0 * p.1;
                a += cross;
                x += (p.0 + q.0) * cross;
                y += (p.1 + q.1) * cross;
            }
        }
        (x / (3.0 * a), y / (3.0 * a))
    }

    #[test]
    fn where_it_starts_and_its_side_move_it() {
        let plain = text("HHH");
        let d = line(0.0, 200.0);
        let at = |at, centred| on_path(&along(&plain, d.clone(), at, centred, Side::Above, false))[0].x0;
        assert!((at(50.0, false) - at(0.0, false) - 100.0).abs() < 1e-6);
        // Centred, its middle is at the point.
        let boxes = on_path(&along(&plain, d.clone(), 50.0, true, Side::Above, false));
        let middle = (boxes[0].x0 + boxes[2].x1) / 2.0;
        assert!((middle - 100.0).abs() < 1.0, "{middle}");
        // Above stands on the line, below hangs from it, and on has it through the middle.
        let side = |side| {
            let b = on_path(&along(&plain, d.clone(), 0.0, false, side, false));
            (b[0].y0, b[0].y1)
        };
        let (above, on, below) = (side(Side::Above), side(Side::On), side(Side::Below));
        assert!(above.1.abs() < 1e-6 && above.0 < -10.0, "{above:?}");
        assert!(below.0.abs() < 1e-6 && below.1 > 10.0, "{below:?}");
        assert!((on.0 + on.1).abs() < 1e-6, "{on:?}");
        // Flipped, it runs the other way, upside down below the line.
        let flipped = on_path(&along(&plain, d.clone(), 0.0, false, Side::Above, true));
        assert!(flipped[0].x0 > flipped[2].x1 && flipped[0].x1 > 180.0, "{flipped:?}");
        assert!(flipped[0].y0.abs() < 1e-6 && flipped[0].y1 > 10.0, "{:?}", flipped[0]);
    }

    #[test]
    fn text_longer_than_the_path_is_pointed_out() {
        let plain = text("A long line of words");
        assert!(along(&plain, line(0.0, 30.0), 0.0, false, Side::Above, false).laid().too_long);
        assert!(!along(&plain, line(0.0, 400.0), 0.0, false, Side::Above, false).laid().too_long);
        // Round a small loop it runs past the start, into itself.
        let small = along(&plain, geom::ellipse(20.0, 20.0), 0.0, true, Side::Above, false);
        assert!(small.laid().too_long);
        assert!(small.path.as_ref().unwrap().closed());
        assert!(!along(&plain, geom::ellipse(200.0, 200.0), 0.0, true, Side::Above, false).laid().too_long);
    }

    #[test]
    fn a_path_saves_with_the_text_and_old_text_loads() {
        let t = along(&text("Hi"), line(0.0, 50.0), 25.0, true, Side::Below, false);
        let json = serde_json::to_string(&t).unwrap();
        assert!(json.contains(r#""path":{"d":"M0 0L50 0","at":25.0,"centred":true,"side":"below"}"#), "{json}");
        assert_eq!(serde_json::from_str::<Text>(&json).unwrap(), t);
        let old: Text = serde_json::from_str(r#"{"text":"Hi","font":"Inter","size":20.0,"curve":30.0}"#).unwrap();
        assert!(old.path.is_none() && old.curve == 30.0);
    }

    fn words_of(d: &Design, id: u64) -> Text {
        let Kind::Text(t) = &d.get(id).unwrap().kind else { panic!("not text") };
        t.clone()
    }

    /// How far each letter's middle is from the point, on the mat.
    fn radii(d: &Design, id: u64, c: Point) -> Vec<f64> {
        let m = d.get(id).unwrap().matrix();
        words_of(d, id).laid().letters.iter().map(|l| geom::dist(bounds(&geom::transform(&l.outline, &m)).center(), c)).collect()
    }

    #[test]
    fn text_goes_on_a_shape_where_it_is_and_stays_there() {
        let mut d = Design::default();
        let circle = d.add(Shape::new(Kind::Ellipse { w: 120.0, h: 120.0 }, (150.0, 150.0)));
        let words = d.add(Shape::new(Kind::Text(Text { size: 10.0, ..text("Round and round") }), (40.0, 40.0)));
        assert_eq!(d.text_and_path(&[circle, words]), Some((words, circle)));
        assert_eq!(d.text_and_path(&[words]), None);
        assert!(d.put_text_on_path(words, circle));
        // Its letters stand round the top of the circle, just outside it.
        let b = d.get(words).unwrap().bounds().unwrap();
        assert!((b.center().0 - 150.0).abs() < 1.0 && b.y1 < 150.0, "{b:?}");
        let r = radii(&d, words, (150.0, 150.0));
        assert!(r.iter().all(|r| (60.0..68.0).contains(r)), "{r:?}");
        // Other words and size, and another place along it, leave the path where it was.
        let t = words_of(&d, words);
        d.set_text(words, Text { text: "Round and round we go".into(), size: 12.0, ..t.clone() });
        let r = radii(&d, words, (150.0, 150.0));
        assert!(r.iter().all(|r| (60.0..69.0).contains(r)), "{r:?}");
        let path = TextPath { at: 25.0, side: Side::Below, ..t.path.clone().unwrap() };
        d.set_text(words, Text { path: Some(path), ..words_of(&d, words) });
        let b = d.get(words).unwrap().bounds().unwrap();
        assert!(b.center().0 > 185.0 && (b.center().1 - 150.0).abs() < 10.0, "round to the right: {b:?}");
        let r = radii(&d, words, (150.0, 150.0));
        assert!(r.iter().all(|r| (51.0..60.0).contains(r)), "hanging inside: {r:?}");
        // Into a shape, it's the same outline, where it was.
        let before = d.get(words).unwrap().world();
        let mut shaped = d.clone();
        shaped.text_to_shapes(&[words]);
        let s = shaped.get(words).unwrap();
        assert!(matches!(s.kind, Kind::Path { .. }));
        assert_eq!(s.world(), before);
        // Off the path, it's in a straight line again, in the same place.
        let (x, y) = (d.get(words).unwrap().x, d.get(words).unwrap().y);
        d.take_text_off_path(&[words]);
        let s = d.get(words).unwrap();
        assert!(words_of(&d, words).path.is_none() && s.x == x && s.y == y);
        assert!(s.size().1 < 20.0, "{:?}", s.size());
    }
}
