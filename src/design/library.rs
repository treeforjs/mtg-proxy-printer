//! A starter library of shapes to add to a design: basic shapes, arrows, hearts, stars,
//! badges and labels, banners, speech bubbles, frames, flowers and leaves, and holiday shapes.
//! Every one is drawn here, in code. Those with a setting worth changing afterwards (an
//! arrow's thickness, a ring's width, a flower's petals) are figures or shapes of their own
//! kind, so they stay editable; the rest are outlines.

use std::f64::consts::{PI, TAU};

use super::figure::{self, Figure, Form, Pen, bumps};
use super::geom::{self, Affine, Bounds, El, Point};
use super::{Basic, Kind, Shape};
use Category::{Arrows, Badges, Banners, Basic as Basics, Bubbles, Flowers, Frames, Hearts, Holidays, Stars};

/// What the library's shapes are grouped under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Basic,
    Arrows,
    Hearts,
    Stars,
    Badges,
    Banners,
    Bubbles,
    Frames,
    Flowers,
    Holidays,
}

impl Category {
    pub const ALL: [Category; 10] = [
        Category::Basic,
        Category::Arrows,
        Category::Hearts,
        Category::Stars,
        Category::Badges,
        Category::Banners,
        Category::Bubbles,
        Category::Frames,
        Category::Flowers,
        Category::Holidays,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Basic => "Basic shapes",
            Category::Arrows => "Arrows",
            Category::Hearts => "Hearts",
            Category::Stars => "Stars and bursts",
            Category::Badges => "Badges and labels",
            Category::Banners => "Banners and ribbons",
            Category::Bubbles => "Speech bubbles",
            Category::Frames => "Frames",
            Category::Flowers => "Flowers and leaves",
            Category::Holidays => "Holiday shapes",
        }
    }
}

/// One shape in the library.
pub struct Entry {
    pub name: &'static str,
    pub category: Category,
    /// Other words it's found by.
    pub words: &'static str,
    make: fn() -> Kind,
}

/// What adding a library shape is asked for as: this, then the shape's key.
const COMMAND: &str = "design.add_shape.";

impl Entry {
    pub fn kind(&self) -> Kind {
        (self.make)()
    }

    /// A new shape of this kind with its middle at `at`, named after it.
    pub fn shape(&self, at: Point) -> Shape {
        Shape { name: self.name.to_owned(), ..Shape::new(self.kind(), at) }
    }

    pub fn command(&self) -> String {
        format!("{COMMAND}{}", self.key())
    }

    fn key(&self) -> String {
        self.name.to_lowercase().replace(' ', "_")
    }

    /// Whether every word searched for is in its name, its category or its other words.
    pub fn matches(&self, search: &str) -> bool {
        let hay = format!("{} {} {}", self.name, self.category.label(), self.words).to_lowercase();
        search.to_lowercase().split_whitespace().all(|w| hay.contains(w))
    }
}

/// The library shape a command adds, if it's one.
pub fn find(command: &str) -> Option<&'static Entry> {
    let key = command.strip_prefix(COMMAND)?;
    LIBRARY.iter().find(|e| e.key() == key)
}

const fn e(name: &'static str, category: Category, words: &'static str, make: fn() -> Kind) -> Entry {
    Entry { name, category, words, make }
}

pub static LIBRARY: &[Entry] = &[
    e("Square", Basics, "box", || Basic::Square.kind()),
    e("Rectangle", Basics, "box oblong", || Kind::Rect { w: 70.0, h: 40.0, corner: 0.0 }),
    e("Rounded rectangle", Basics, "box soft corners square", || Kind::Rect { w: 70.0, h: 40.0, corner: 8.0 }),
    e("Pill", Basics, "stadium capsule lozenge rounded", || Kind::Rect { w: 70.0, h: 30.0, corner: 15.0 }),
    e("Circle", Basics, "round dot disc", || Basic::Circle.kind()),
    e("Oval", Basics, "ellipse", || Kind::Ellipse { w: 60.0, h: 40.0 }),
    e("Triangle", Basics, "", || Basic::Triangle.kind()),
    e("Right triangle", Basics, "corner set square", || path(right_triangle(), 50.0)),
    e("Diamond", Basics, "rhombus lozenge", || Kind::Polygon { w: 40.0, h: 56.0, sides: 4 }),
    e("Pentagon", Basics, "polygon", || Basic::Pentagon.kind()),
    e("Hexagon", Basics, "polygon honeycomb", || Basic::Hexagon.kind()),
    e("Octagon", Basics, "polygon stop sign", || Basic::Octagon.kind()),
    e("Parallelogram", Basics, "slant", || fig(Form::Parallelogram, 70.0, 40.0, 0.3, 0)),
    e("Trapezoid", Basics, "trapezium", || fig(Form::Trapezoid, 60.0, 40.0, 0.55, 0)),
    e("Semicircle", Basics, "half circle dome", || path(semicircle(), 50.0)),
    e("Arch", Basics, "door window tombstone", || path(arch(1.0, 1.3), 50.0)),
    e("Ring", Basics, "donut doughnut washer annulus", || fig(Form::Ring, 50.0, 50.0, 0.4, 0)),
    e("Crescent", Basics, "moon", || fig(Form::Crescent, 36.0, 50.0, 0.4, 0)),
    e("Cross", Basics, "plus add", || fig(Form::Cross, 50.0, 50.0, 0.34, 0)),
    e("Teardrop", Basics, "drop raindrop water", || path(teardrop(), 50.0)),
    e("Egg", Basics, "easter oval", || path(egg(), 50.0)),
    e("Arrow", Arrows, "right direction pointer", || fig(Form::Arrow, 70.0, 40.0, 0.45, 0)),
    e("Double arrow", Arrows, "both ways left right", || fig(Form::DoubleArrow, 80.0, 34.0, 0.45, 0)),
    e("Chevron", Arrows, "caret angle next", || fig(Form::Chevron, 34.0, 50.0, 0.4, 0)),
    e("Signpost", Arrows, "pointer tag sign", || path(poly(&[(0.0, 0.0), (1.6, 0.0), (2.1, 0.5), (1.6, 1.0), (0.0, 1.0)]), 60.0)),
    e("Curved arrow", Arrows, "bend arc over", || path(curved_arrow(), 60.0)),
    e("U-turn arrow", Arrows, "back return", || path(u_turn(), 50.0)),
    e("Round arrow", Arrows, "circle refresh repeat cycle loop", || path(round_arrow(), 50.0)),
    e("Four-way arrow", Arrows, "move cross directions", || path(four_way(), 50.0)),
    e("Turn arrow", Arrows, "bend corner right", || path(turn_arrow(), 50.0)),
    e("Heart", Hearts, "love valentine", || Basic::Heart.kind()),
    e("Plump heart", Hearts, "love valentine round", || path(plump_heart(), 50.0)),
    e("Heart outline", Hearts, "love valentine frame hollow", || path(heart_outline(), 50.0)),
    e("Broken heart", Hearts, "love split crack", || path(broken_heart(), 50.0)),
    e("Two hearts", Hearts, "love valentine pair couple", || path(two_hearts(), 60.0)),
    e("Star", Stars, "five point", || Basic::Star.kind()),
    e("Four-point star", Stars, "twinkle", || Kind::Star { w: 50.0, h: 50.0, points: 4, inner: 0.35 }),
    e("Six-point star", Stars, "hexagram", || Kind::Star { w: 43.3, h: 50.0, points: 6, inner: 0.577 }),
    e("Sparkle", Stars, "twinkle shine glint", || path(sparkle(), 50.0)),
    e("Soft star", Stars, "rounded", || path(soft_star(), 50.0)),
    e("Star outline", Stars, "frame hollow", || path(star_outline(), 50.0)),
    e("Starburst seal", Stars, "badge sticker sale price", || Kind::Star { w: 50.0, h: 50.0, points: 30, inner: 0.86 }),
    e("Bang", Stars, "explosion comic pow boom", || path(bang(), 60.0)),
    e("Sparkles", Stars, "twinkles magic", || path(sparkles(), 50.0)),
    e("Shooting star", Stars, "comet wish", || path(shooting_star(), 60.0)),
    e("Scalloped circle", Badges, "badge seal label", || fig(Form::Scallop, 50.0, 50.0, 0.5, 16)),
    e("Scalloped square", Badges, "badge label", || path(scalloped_square(), 50.0)),
    e("Stamp", Badges, "postage perforated", || path(stamp(), 50.0)),
    e("Ticket", Badges, "admit raffle", || path(plaque(2.4, 1.2, 0.2, 0.16, 0.0), 70.0)),
    e("Plaque", Badges, "label sign", || path(plaque(2.4, 1.4, 0.3, 0.0, 0.0), 70.0)),
    e("Gift tag", Badges, "label luggage hang", || path(gift_tag(), 60.0)),
    e("Bracket label", Badges, "brace", || path(bracket_label(), 70.0)),
    e("Cut-corner label", Badges, "chamfer", || path(cut_corner(), 70.0)),
    e("Shield", Badges, "crest badge", || path(shield(), 50.0)),
    e("Rosette", Badges, "award prize ribbon medal", || path(rosette(), 60.0)),
    e("Cog", Badges, "gear wheel", || fig(Form::Gear, 50.0, 50.0, 0.3, 12)),
    e("Banner", Banners, "ribbon notch", || fig(Form::Banner, 80.0, 25.0, 0.5, 0)),
    e("Swallowtail flag", Banners, "pennant", || path(poly(&[(0.0, 0.0), (2.0, 0.0), (1.6, 0.5), (2.0, 1.0), (0.0, 1.0)]), 60.0)),
    e("Pennant", Banners, "flag triangle", || path(poly(&[(0.0, 0.0), (2.6, 0.5), (0.0, 1.0)]), 60.0)),
    e("Bookmark", Banners, "ribbon tag", || path(poly(&[(0.0, 0.0), (1.0, 0.0), (1.0, 3.2), (0.5, 2.75), (0.0, 3.2)]), 60.0)),
    e("Ribbon banner", Banners, "folded scroll", || path(poly(&RIBBON), 80.0)),
    e("Curved banner", Banners, "arched ribbon", || path(curved_banner(), 80.0)),
    e("Wavy banner", Banners, "flag wave", || path(wavy_banner(), 70.0)),
    e("Speech bubble", Bubbles, "talk say comic", || fig(Form::Bubble, 60.0, 45.0, 0.25, 0)),
    e("Round speech bubble", Bubbles, "talk say chat", || path(round_bubble(), 50.0)),
    e("Square speech bubble", Bubbles, "talk say chat message", || path(square_bubble(), 60.0)),
    e("Callout", Bubbles, "label note talk", || {
        path(poly(&[(-1.0, -0.6), (1.0, -0.6), (1.0, 0.4), (0.2, 0.4), (0.0, 0.8), (-0.2, 0.4), (-1.0, 0.4)]), 60.0)
    }),
    e("Thought bubble", Bubbles, "think dream cloud", || path(thought_bubble(), 60.0)),
    e("Shout", Bubbles, "yell exclaim comic burst", || path(shout(), 60.0)),
    e("Cloud", Bubbles, "sky weather", || path(cloud(), 60.0)),
    e("Square frame", Frames, "border photo window", || fig(Form::Frame, 50.0, 50.0, 0.2, 0)),
    e("Rounded frame", Frames, "border photo", || path([geom::rect(2.0, 2.0, 0.4), geom::rect(1.64, 1.64, 0.22)].concat(), 50.0)),
    e("Round frame", Frames, "circle border photo", || fig(Form::Ring, 50.0, 50.0, 0.18, 0)),
    e("Oval frame", Frames, "ellipse cameo border portrait", || fig(Form::Ring, 44.0, 60.0, 0.2, 0)),
    e("Scalloped frame", Frames, "border", || path(scalloped_frame(), 50.0)),
    e("Plaque frame", Frames, "border label", || path([plaque(2.4, 1.6, 0.3, 0.0, 0.0), plaque(2.4, 1.6, 0.3, 0.0, 0.16)].concat(), 70.0)),
    e("Arch frame", Frames, "window border", || path([arch(1.0, 1.3), arch(0.82, 1.12)].concat(), 50.0)),
    e("Instant photo", Frames, "polaroid snapshot picture", || {
        path(
            [poly(&[(0.0, 0.0), (0.88, 0.0), (0.88, 1.07), (0.0, 1.07)]), poly(&[(0.06, 0.06), (0.82, 0.06), (0.82, 0.82), (0.06, 0.82)])].concat(),
            60.0,
        )
    }),
    e("Flower", Flowers, "blossom petals", || fig(Form::Flower, 50.0, 50.0, 0.85, 5)),
    e("Daisy", Flowers, "petals", || path(daisy(), 50.0)),
    e("Sunflower", Flowers, "petals", || path(sunflower(), 50.0)),
    e("Tulip", Flowers, "spring", || path(tulip(), 60.0)),
    e("Leaf", Flowers, "", || path(leaf(), 50.0)),
    e("Maple leaf", Flowers, "autumn fall canada", || path(maple_leaf(), 50.0)),
    e("Clover", Flowers, "shamrock three leaf irish", || path(clover(3), 50.0)),
    e("Four-leaf clover", Flowers, "lucky shamrock", || path(clover(4), 50.0)),
    e("Christmas tree", Holidays, "fir pine xmas", || path(christmas_tree(), 60.0)),
    e("Snowflake", Holidays, "winter snow christmas", || path(snowflake(), 50.0)),
    e("Bauble", Holidays, "ornament christmas xmas ball", || path(bauble(), 50.0)),
    e("Bell", Holidays, "christmas jingle wedding", || path(bell(), 50.0)),
    e("Candy cane", Holidays, "christmas sweet", || path(candy_cane(), 60.0)),
    e("Gift", Holidays, "present box bow birthday christmas", || path(gift(), 50.0)),
    e("Stocking", Holidays, "christmas sock", || path(stocking(), 60.0)),
    e("Gingerbread man", Holidays, "christmas cookie biscuit", || path(gingerbread(), 60.0)),
    e("Snowman", Holidays, "winter christmas", || path(snowman(), 60.0)),
    e("Pumpkin", Holidays, "halloween autumn fall", || path(pumpkin(), 50.0)),
    e("Ghost", Holidays, "halloween spooky", || path(ghost(), 50.0)),
    e("Bat", Holidays, "halloween", || path(bat(), 60.0)),
    e("Bunny", Holidays, "easter rabbit", || path(bunny(), 50.0)),
    e("Moon and star", Holidays, "eid ramadan night", || path(moon_and_star(), 50.0)),
];

/// An outline as a shape of its own, its longer side `size` millimetres.
fn path(d: Vec<El>, size: f64) -> Kind {
    let Some(b) = Bounds::of_polys(&geom::flatten(&d, 1e-4)) else { return Kind::Path { d } };
    let k = size / b.w().max(b.h()).max(1e-9);
    let (cx, cy) = b.center();
    Kind::Path { d: geom::transform(&d, &Affine::translate(-cx, -cy).then(&Affine::scale(k, k))) }
}

fn fig(form: Form, w: f64, h: f64, amount: f64, number: u32) -> Kind {
    Kind::Figure(Figure { form, w, h, amount, number })
}

fn poly(pts: &[Point]) -> Vec<El> {
    let mut p = Pen::new();
    p.polygon(pts);
    p.finish()
}

/// The point `r` out from the origin at `deg` degrees, clockwise on screen from the right.
fn at(r: f64, deg: f64) -> Point {
    let t = deg.to_radians();
    (r * t.cos(), r * t.sin())
}

fn around(c: Point, r: f64, deg: f64) -> Point {
    let (x, y) = at(r, deg);
    (c.0 + x, c.1 + y)
}

fn angle(c: Point, p: Point) -> f64 {
    (p.1 - c.1).atan2(p.0 - c.0).to_degrees()
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

fn moved(d: &[El], m: &Affine) -> Vec<El> {
    geom::transform(d, m)
}

/// A right half drawn from a point on the middle line at the top to one at the bottom, and
/// the left half the same the other way round.
fn mirrored(right: &[Point]) -> Vec<Point> {
    let inner = right.get(1..right.len().saturating_sub(1)).unwrap_or_default();
    right.iter().copied().chain(inner.iter().rev().map(|&(x, y)| (-x, y))).collect()
}

/// Corners cut off by `f` of each side and rounded off with a curve.
fn rounded(pts: &[Point], f: f64) -> Vec<El> {
    let n = pts.len();
    let get = |i: usize| pts.get(i % n.max(1)).copied().unwrap_or_default();
    let mut p = Pen::new();
    p.start(lerp(get(0), get(1), f));
    for i in 1..=n {
        let (prev, v, next) = (get(i - 1), get(i), get(i + 1));
        p.line(lerp(v, prev, f));
        p.quad(v, lerp(v, next, f));
    }
    p.finish()
}

/// Round from `from` to `to` degrees, `r(deg)` out from the origin, with a sharp corner
/// wherever `corners` (or any whole turn from them) say.
fn polar(p: &mut Pen, r: impl Fn(f64) -> f64, from: f64, to: f64, corners: &[f64]) {
    let mut cuts: Vec<f64> =
        corners.iter().flat_map(|&c| (-3..=3).map(move |k| c + 360.0 * f64::from(k))).filter(|&c| c > from + 1e-6 && c < to - 1e-6).collect();
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let mut a = from;
    for b in cuts.into_iter().chain([to]) {
        let n = ((b - a) / 12.0).ceil().max(2.0) as usize;
        p.curve(|deg| at(r(deg), deg), a, b, n);
        a = b;
    }
}

fn star_points(points: u32, outer: f64, inner: f64) -> Vec<Point> {
    (0..2 * points).map(|i| at(if i % 2 == 0 { outer } else { inner }, -90.0 + 180.0 * f64::from(i) / f64::from(points))).collect()
}

fn right_triangle() -> Vec<El> {
    poly(&[(0.0, 0.0), (0.0, 1.0), (1.0, 1.0)])
}

fn semicircle() -> Vec<El> {
    let mut p = Pen::new();
    p.start((-1.0, 0.0)).arc((0.0, 0.0), 1.0, 180.0, 360.0);
    p.finish()
}

/// A round-topped arch `r` wide each side of the middle, its sides down to `bottom`.
fn arch(r: f64, bottom: f64) -> Vec<El> {
    let mut p = Pen::new();
    p.start((-r, bottom)).line((-r, 0.0)).arc((0.0, 0.0), r, 180.0, 360.0).line((r, bottom));
    p.finish()
}

fn teardrop() -> Vec<El> {
    // Straight sides from the point that just touch the round bottom.
    let b = (1.0f64 / 2.6).acos().to_degrees();
    let mut p = Pen::new();
    p.start((0.0, -2.6)).line(at(1.0, b - 90.0)).arc((0.0, 0.0), 1.0, b - 90.0, 270.0 - b);
    p.finish()
}

fn egg() -> Vec<El> {
    let mut p = Pen::new();
    p.curve(|t| (0.76 * t.cos() * (1.0 + 0.14 * t.sin()), t.sin()), 0.0, TAU, 16);
    p.finish()
}

/// An arrow bent round part of a circle, the head on its clockwise end.
fn bent_arrow(inner: f64, outer: f64, from: f64, to: f64, head: f64) -> Vec<El> {
    let (o, mid, e) = ((0.0, 0.0), (inner + outer) / 2.0, (outer - inner) * 0.65);
    let mut p = Pen::new();
    p.start(at(outer, from)).arc(o, outer, from, to);
    p.line(at(outer + e, to)).line(at(mid, to + head)).line(at(inner - e, to)).line(at(inner, to));
    p.arc(o, inner, to, from);
    p.finish()
}

fn curved_arrow() -> Vec<El> {
    bent_arrow(1.0, 1.32, 200.0, 318.0, 22.0)
}

fn round_arrow() -> Vec<El> {
    bent_arrow(0.72, 1.0, -60.0, 215.0, 30.0)
}

fn u_turn() -> Vec<El> {
    let o = (0.0, 0.0);
    let mut p = Pen::new();
    p.start((-1.35, 1.5)).line((-1.35, 0.0)).arc(o, 1.35, 180.0, 360.0);
    p.lines(&[(1.35, 0.6), (1.62, 0.6), (1.175, 1.45), (0.73, 0.6), (1.0, 0.6), (1.0, 0.0)]);
    p.arc(o, 1.0, 360.0, 180.0).line((-1.0, 1.5));
    p.finish()
}

fn four_way() -> Vec<El> {
    let (s, neck, head) = (0.13, 0.62, 0.32);
    let arm = [(s, -s), (neck, -s), (neck, -head), (1.0, 0.0), (neck, head), (neck, s)];
    // Each arm a quarter turn on from the last, clockwise.
    let pts: Vec<Point> = (0..4).flat_map(|k| arm.iter().map(move |&p| (0..k).fold(p, |(x, y), _| (-y, x)))).collect();
    poly(&pts)
}

fn turn_arrow() -> Vec<El> {
    let mut p = Pen::new();
    p.start((0.0, 2.0)).line((0.0, 0.7)).arc((0.4, 0.7), 0.4, 180.0, 270.0);
    p.lines(&[(1.2, 0.3), (1.2, 0.0), (1.8, 0.5), (1.2, 1.0), (1.2, 0.7), (0.4, 0.7), (0.4, 2.0)]);
    p.finish()
}

/// The well-known heart curve: from the dip at the top (t = 0) round the right to the point
/// at the bottom (t = π), and back round the left.
fn heart_curve(t: f64) -> Point {
    (16.0 * t.sin().powi(3), -(13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos()))
}

fn plump_heart() -> Vec<El> {
    let mut p = Pen::new();
    p.curve(heart_curve, 0.0, PI, 12).curve(heart_curve, PI, TAU, 12);
    p.finish()
}

fn heart_outline() -> Vec<El> {
    let outer = geom::heart(2.0, 1.8);
    let inner = moved(&outer, &Affine::scale(0.7, 0.7).then(&Affine::translate(0.0, 0.02)));
    [outer, inner].concat()
}

fn broken_heart() -> Vec<El> {
    // The heart comes to its dip and its point straight up and down, so the crack leaves them so.
    let crack = [(0.0, -5.0), (0.0, -2.5), (-2.2, 0.5), (2.0, 4.0), (-2.0, 8.0), (1.4, 11.0), (0.0, 13.5), (0.0, 17.0)];
    let gap = 1.3;
    let shift = |d: f64| move |(x, y): Point| (x + d, y);
    let mut p = Pen::new();
    p.curve(|t| shift(-gap)(heart_curve(t)), PI, TAU, 12);
    p.lines(&crack.iter().copied().map(shift(-gap)).collect::<Vec<_>>());
    p.close();
    p.curve(|t| shift(gap)(heart_curve(t)), 0.0, PI, 12);
    p.lines(&crack.iter().rev().copied().map(shift(gap)).collect::<Vec<_>>());
    p.finish()
}

fn two_hearts() -> Vec<El> {
    let big = moved(&geom::heart(1.4, 1.26), &Affine::translate(-0.4, 0.2));
    let small = moved(&geom::heart(0.8, 0.72), &Affine::rotate(18.0).then(&Affine::translate(0.75, -0.45)));
    [big, small].concat()
}

fn sparkle() -> Vec<El> {
    let k = 0.13;
    let mut p = Pen::new();
    p.start((0.0, -1.0)).quad((k, -k), (1.0, 0.0)).quad((k, k), (0.0, 1.0)).quad((-k, k), (-1.0, 0.0)).quad((-k, -k), (0.0, -1.0));
    p.finish()
}

fn soft_star() -> Vec<El> {
    rounded(&star_points(5, 1.0, 0.45), 0.28)
}

fn star_outline() -> Vec<El> {
    [poly(&star_points(5, 1.0, 0.42)), poly(&star_points(5, 0.62, 0.26))].concat()
}

fn bang() -> Vec<El> {
    let outer = [1.0, 0.8, 0.96, 0.84, 1.0, 0.76, 0.93, 0.86, 1.0, 0.8, 0.9, 0.78, 0.98, 0.84, 0.92, 0.8];
    let inner = [0.58, 0.63, 0.55, 0.6, 0.62, 0.56, 0.6, 0.64, 0.57, 0.61, 0.55, 0.6, 0.63, 0.57, 0.6, 0.56];
    let nudge = [0.0, 3.0, -2.0, 4.0, -3.0, 2.0, -4.0, 1.0, 3.0, -2.0, 2.0, -3.0, 4.0, -1.0, 2.0, -2.0];
    let n = outer.len() as f64;
    let pts: Vec<Point> = outer
        .iter()
        .zip(inner)
        .zip(nudge)
        .enumerate()
        .flat_map(|(i, ((&o, r), d))| {
            let a = -90.0 + 360.0 * i as f64 / n + d;
            [at(o, a), at(r, a + 180.0 / n)]
        })
        .map(|(x, y)| (x * 1.25, y))
        .collect();
    poly(&pts)
}

fn sparkles() -> Vec<El> {
    let one = sparkle();
    [(1.0, (-0.35, 0.25)), (0.45, (0.85, -0.55)), (0.3, (0.75, 0.75))]
        .iter()
        .flat_map(|&(s, (x, y))| moved(&one, &Affine::scale(s, s).then(&Affine::translate(x, y))))
        .collect()
}

fn shooting_star() -> Vec<El> {
    let c = (0.55, -0.35);
    let star = moved(&poly(&star_points(5, 0.6, 0.25)), &Affine::rotate(-12.0).then(&Affine::translate(c.0, c.1)));
    // Three streaks trailing off down to the left, tapering to points.
    let len = (1.0f64 + 0.62 * 0.62).sqrt();
    let d = (-1.0 / len, 0.62 / len);
    let n = (-d.1, d.0);
    let w = 0.09;
    let mut p = Pen::new();
    for (off, long) in [(-0.25, 1.2), (0.0, 1.6), (0.25, 1.0)] {
        let s = (c.0 + d.0 * 0.75 + n.0 * off, c.1 + d.1 * 0.75 + n.1 * off);
        let end = (s.0 + d.0 * long, s.1 + d.1 * long);
        p.start((s.0 + n.0 * w, s.1 + n.1 * w)).line(end).line((s.0 - n.0 * w, s.1 - n.1 * w));
        p.quad((s.0 - d.0 * w * 2.0, s.1 - d.1 * w * 2.0), (s.0 + n.0 * w, s.1 + n.1 * w));
        p.close();
    }
    [star, p.finish()].concat()
}

fn scalloped_square() -> Vec<El> {
    let step = 0.4;
    let side = |i: u32| -1.0 + step * f64::from(i);
    let centres: Vec<Point> = (0..5)
        .map(|i| (side(i), -1.0))
        .chain((0..5).map(|i| (1.0, side(i))))
        .chain((0..5).map(|i| (-side(i), 1.0)))
        .chain((0..5).map(|i| (-1.0, -side(i))))
        .collect();
    let circles: Vec<(Point, f64)> = centres.into_iter().map(|c| (c, 0.26)).collect();
    let mut p = Pen::new();
    bumps(&mut p, &circles);
    p.finish()
}

fn stamp() -> Vec<El> {
    let corners = [(-1.0, -1.2), (1.0, -1.2), (1.0, 1.2), (-1.0, 1.2)];
    let r = 0.085;
    let mut p = Pen::new();
    p.start((-1.0, -1.2));
    for (&a, &b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let len = geom::dist(a, b);
        let u = ((b.0 - a.0) / len, (b.1 - a.1) / len);
        let dir = angle((0.0, 0.0), u);
        // Round bites out of each edge, as if torn along the perforations.
        let n = (len / 0.3).round().max(1.0);
        for j in 0..n as u32 {
            let m = lerp(a, b, (f64::from(j) + 0.5) / n);
            p.line((m.0 - u.0 * r, m.1 - u.1 * r));
            p.arc(m, r, dir + 180.0, dir);
        }
        p.line(b);
    }
    p.finish()
}

/// A rectangle `w` × `h` with round bites of radius `r` out of its corners and, if `notch`
/// isn't 0, out of the middle of each end, drawn `inset` in from that outline.
fn plaque(w: f64, h: f64, r: f64, notch: f64, inset: f64) -> Vec<El> {
    let (x0, x1, y0, y1, ym) = (-w / 2.0, w / 2.0, -h / 2.0, h / 2.0, 0.0);
    let b = inset;
    let big = r + b;
    let s = (big * big - b * b).max(0.0).sqrt();
    let beta = b.atan2(s).to_degrees();
    let rn = notch + b;
    let sn = (rn * rn - b * b).max(0.0).sqrt();
    let gamma = b.atan2(sn).to_degrees();
    let mut p = Pen::new();
    p.start((x0 + s, y0 + b)).line((x1 - s, y0 + b));
    p.arc((x1, y0), big, 180.0 - beta, 90.0 + beta);
    if notch > 0.0 {
        p.line((x1 - b, ym - sn)).arc((x1, ym), rn, 270.0 - gamma, 90.0 + gamma);
    }
    p.line((x1 - b, y1 - s)).arc((x1, y1), big, 270.0 - beta, 180.0 + beta);
    p.line((x0 + s, y1 - b)).arc((x0, y1), big, 360.0 - beta, 270.0 + beta);
    if notch > 0.0 {
        p.line((x0 + b, ym + sn)).arc((x0, ym), rn, 90.0 - gamma, gamma - 90.0);
    }
    p.line((x0 + b, y0 + s)).arc((x0, y0), big, 90.0 - beta, beta);
    p.finish()
}

fn gift_tag() -> Vec<El> {
    let mut p = Pen::new();
    p.polygon(&[(0.25, 0.0), (2.0, 0.0), (2.0, 1.0), (0.25, 1.0), (0.0, 0.75), (0.0, 0.25)]);
    p.circle((0.32, 0.5), 0.1);
    p.finish()
}

fn bracket_label() -> Vec<El> {
    let r = 0.15;
    let mut p = Pen::new();
    p.start((-1.0, -0.5)).line((1.0, -0.5));
    // Each end curls out to a point in the middle, like a brace.
    p.arc((1.0, -0.5 + r), r, 270.0, 360.0).line((1.0 + r, -r));
    p.arc((1.0 + 2.0 * r, -r), r, 180.0, 90.0).arc((1.0 + 2.0 * r, r), r, 270.0, 180.0);
    p.line((1.0 + r, 0.5 - r)).arc((1.0, 0.5 - r), r, 0.0, 90.0);
    p.line((-1.0, 0.5)).arc((-1.0, 0.5 - r), r, 90.0, 180.0).line((-1.0 - r, r));
    p.arc((-1.0 - 2.0 * r, r), r, 0.0, -90.0).arc((-1.0 - 2.0 * r, -r), r, 90.0, 0.0);
    p.line((-1.0 - r, -0.5 + r)).arc((-1.0, -0.5 + r), r, 180.0, 270.0);
    p.finish()
}

fn cut_corner() -> Vec<El> {
    let c = 0.22;
    poly(&[(c, 0.0), (2.0 - c, 0.0), (2.0, c), (2.0, 1.2 - c), (2.0 - c, 1.2), (c, 1.2), (0.0, 1.2 - c), (0.0, c)])
}

fn shield() -> Vec<El> {
    let mut p = Pen::new();
    p.start((-1.0, -1.0)).quad((0.0, -0.82), (1.0, -1.0)).line((1.0, 0.0));
    p.cubic((1.0, 0.62), (0.5, 1.02), (0.0, 1.35)).cubic((-0.5, 1.02), (-1.0, 0.62), (-1.0, 0.0));
    p.finish()
}

fn rosette() -> Vec<El> {
    // A scalloped circle of 20 bumps, with two tails hanging from the bottom in place of four
    // of them.
    let (n, rb) = (20u32, 0.25);
    let step = 360.0 / f64::from(n);
    let centre = |i: u32| at(1.0, -90.0 + step * f64::from(i));
    let reach = (step / 2.0).to_radians().cos() + (rb * rb - (step / 2.0).to_radians().sin().powi(2)).sqrt();
    let valley = |i: u32| at(reach, -90.0 + step * (f64::from(i) + 0.5));
    let bump = |p: &mut Pen, i: u32| {
        let c = centre(i);
        let a0 = angle(c, valley((i + n - 1) % n));
        let mut a1 = angle(c, valley(i));
        while a1 <= a0 {
            a1 += 360.0;
        }
        p.arc(c, rb, a0, a1);
    };
    let mut p = Pen::new();
    p.start(valley(9));
    bump(&mut p, 10);
    p.lines(&[(-0.5, 2.5), (-0.78, 2.22), (-1.05, 2.5), valley(12)]);
    for i in (13..n).chain(0..8) {
        bump(&mut p, i);
    }
    p.lines(&[(1.05, 2.5), (0.78, 2.22), (0.5, 2.5)]);
    p.finish()
}

/// A banner across the front with its two ends folded behind.
const RIBBON: [Point; 14] = [
    (-1.5, 0.0),
    (1.5, 0.0),
    (1.5, 0.3),
    (2.1, 0.3),
    (1.82, 0.68),
    (2.1, 1.05),
    (1.2, 1.05),
    (1.2, 0.75),
    (-1.2, 0.75),
    (-1.2, 1.05),
    (-2.1, 1.05),
    (-1.82, 0.68),
    (-2.1, 0.3),
    (-1.5, 0.3),
];

fn curved_banner() -> Vec<El> {
    // The ribbon banner bent over a circle, so it arches up in the middle.
    let big = 4.0;
    let bend = |(x, y): Point| {
        let (a, r) = (x / big, big - y);
        (r * a.sin(), big - r * a.cos())
    };
    let mut p = Pen::new();
    for (&a, &b) in RIBBON.iter().zip(RIBBON.iter().cycle().skip(1)) {
        p.curve(|t| bend(lerp(a, b, t)), 0.0, 1.0, 2);
    }
    p.finish()
}

fn wavy_banner() -> Vec<El> {
    let wave = |x: f64, y: f64| (x, y + 0.12 * (x * TAU / 1.5).sin());
    let mut p = Pen::new();
    p.curve(|x| wave(x, 0.0), 0.0, 3.0, 12).line(wave(3.0, 1.0)).curve(|x| wave(x, 1.0), 3.0, 0.0, 12);
    p.finish()
}

fn round_bubble() -> Vec<El> {
    let o = (0.0, 0.0);
    let mut p = Pen::new();
    p.start(at(1.0, 145.0)).arc(o, 1.0, 145.0, 115.0 + 360.0);
    p.quad((-0.6, 1.05), (-1.1, 1.1)).quad((-0.85, 0.85), at(1.0, 145.0));
    p.finish()
}

fn square_bubble() -> Vec<El> {
    let (r, top, bottom) = (0.2, -0.7, 0.5);
    let mut p = Pen::new();
    p.start((-1.0 + r, top)).line((1.0 - r, top)).arc((1.0 - r, top + r), r, 270.0, 360.0);
    p.line((1.0, bottom - r)).arc((1.0 - r, bottom - r), r, 0.0, 90.0);
    p.lines(&[(-0.25, bottom), (-0.7, 0.95), (-0.55, bottom)]);
    p.line((-1.0 + r, bottom)).arc((-1.0 + r, bottom - r), r, 90.0, 180.0);
    p.line((-1.0, top + r)).arc((-1.0 + r, top + r), r, 180.0, 270.0);
    p.finish()
}

fn thought_bubble() -> Vec<El> {
    let circles: Vec<(Point, f64)> = (0..10u32)
        .map(|i| {
            let a = (-90.0 + 36.0 * f64::from(i)).to_radians();
            ((1.1 * a.cos(), 0.72 * a.sin()), 0.38 + 0.05 * (f64::from(i) * 2.1).sin())
        })
        .collect();
    let mut p = Pen::new();
    bumps(&mut p, &circles);
    p.circle((-1.05, 1.05), 0.15).circle((-1.4, 1.38), 0.09);
    p.finish()
}

fn shout() -> Vec<El> {
    let outer = [1.0, 0.86, 0.97, 0.82, 1.0, 0.88, 0.95, 1.75, 0.9, 0.84, 1.0, 0.8, 0.94];
    let inner = [0.66, 0.7, 0.64, 0.68, 0.7, 0.65, 0.68, 0.66, 0.7, 0.64, 0.69, 0.66, 0.7];
    let n = outer.len() as f64;
    let pts: Vec<Point> = outer
        .iter()
        .zip(inner)
        .enumerate()
        .flat_map(|(i, (&o, r))| {
            let a = -90.0 + 360.0 * i as f64 / n;
            [at(o, a), at(r, a + 180.0 / n)]
        })
        .map(|(x, y)| (x * 1.3, y))
        .collect();
    poly(&pts)
}

fn cloud() -> Vec<El> {
    let circles = [
        ((-1.05, 0.12), 0.42),
        ((-0.6, -0.3), 0.5),
        ((0.02, -0.5), 0.62),
        ((0.66, -0.25), 0.5),
        ((1.08, 0.14), 0.4),
        ((0.6, 0.42), 0.34),
        ((0.0, 0.46), 0.36),
        ((-0.58, 0.42), 0.34),
    ];
    let mut p = Pen::new();
    bumps(&mut p, &circles);
    p.finish()
}

fn scalloped_frame() -> Vec<El> {
    let outer = Figure { form: Form::Scallop, w: 2.5, h: 2.5, amount: 0.45, number: 18 }.outline();
    let mut p = Pen::new();
    p.circle((0.0, 0.0), 0.85);
    [outer, p.finish()].concat()
}

fn daisy() -> Vec<El> {
    let n = 12.0;
    let r = |deg: f64| 0.3 + 0.7 * (n * (deg + 90.0).to_radians() / 2.0).cos().abs();
    let corners: Vec<f64> = (0..12).map(|k| (180.0 + 360.0 * f64::from(k)) / n - 90.0).collect();
    let first = corners.first().copied().unwrap_or(0.0);
    let mut p = Pen::new();
    polar(&mut p, r, first, first + 360.0, &corners);
    p.finish()
}

fn sunflower() -> Vec<El> {
    let n = 18.0;
    let r = |deg: f64| 0.6 + 0.4 * (1.0 - (n * (deg + 90.0).to_radians() / 2.0).sin().abs());
    let corners: Vec<f64> = (0..18).map(|k| 360.0 * f64::from(k) / n - 90.0).collect();
    let mut p = Pen::new();
    polar(&mut p, r, -90.0, 270.0, &corners);
    p.finish()
}

fn tulip() -> Vec<El> {
    let mut p = Pen::new();
    p.start((0.0, -1.22));
    p.cubic((0.06, -1.05), (0.12, -0.92), (0.2, -0.86)).cubic((0.28, -0.95), (0.36, -1.08), (0.46, -1.16));
    p.cubic((0.6, -0.8), (0.52, -0.4), (0.07, -0.32)).line((0.07, 0.1));
    // A leaf off to the right of the stem.
    p.cubic((0.25, -0.05), (0.5, -0.15), (0.62, -0.35)).cubic((0.55, 0.05), (0.3, 0.25), (0.07, 0.35));
    p.lines(&[(0.07, 1.0), (-0.07, 1.0), (-0.07, -0.32)]);
    p.cubic((-0.52, -0.4), (-0.6, -0.8), (-0.46, -1.16)).cubic((-0.36, -1.08), (-0.28, -0.95), (-0.2, -0.86));
    p.cubic((-0.12, -0.92), (-0.06, -1.05), (0.0, -1.22));
    p.finish()
}

fn leaf() -> Vec<El> {
    let mut p = Pen::new();
    p.start((0.04, 1.05)).line((0.04, 0.74)).cubic((0.62, 0.42), (0.6, -0.5), (0.0, -1.0));
    p.cubic((-0.6, -0.5), (-0.62, 0.42), (-0.04, 0.74)).line((-0.04, 1.05));
    moved(&p.finish(), &Affine::rotate(35.0))
}

fn maple_leaf() -> Vec<El> {
    poly(&mirrored(&[
        (0.0, -1.0),
        (0.13, -0.7),
        (0.3, -0.82),
        (0.27, -0.42),
        (0.62, -0.62),
        (0.56, -0.4),
        (0.86, -0.36),
        (0.64, -0.16),
        (0.72, -0.04),
        (0.4, 0.04),
        (0.5, 0.3),
        (0.2, 0.2),
        (0.05, 0.32),
        (0.05, 0.75),
        (0.0, 0.75),
    ]))
}

/// Heart-shaped leaves round the middle, `leaves` of them, with a stem at the bottom.
fn clover(leaves: u32) -> Vec<El> {
    let span = 360.0 / f64::from(leaves);
    let first = if leaves % 2 == 1 { -90.0 } else { -90.0 + span / 2.0 };
    let r = move |deg: f64| {
        let rel = (deg - first).rem_euclid(span);
        let off = if rel <= span / 2.0 { rel } else { span - rel };
        let u = off / (span / 2.0);
        0.2 + 0.8 * (PI * (u + 0.3) / 1.3).sin()
    };
    let corners: Vec<f64> = (0..2 * leaves).map(|k| first + span / 2.0 * f64::from(k)).collect();
    let mut p = Pen::new();
    polar(&mut p, r, 98.0, 442.0, &corners);
    p.lines(&[(0.05, 1.3), (-0.05, 1.3)]);
    p.finish()
}

fn christmas_tree() -> Vec<El> {
    poly(&mirrored(&[(0.0, -1.0), (0.36, -0.45), (0.2, -0.45), (0.56, 0.05), (0.36, 0.05), (0.76, 0.6), (0.12, 0.6), (0.12, 0.9), (0.0, 0.9)]))
}

fn snowflake() -> Vec<El> {
    let hw = 0.06;
    // One arm pointing right, along its top edge from where it meets the arm before, with
    // two branches off it, then back along its bottom edge.
    let mut top = vec![(hw / 30f64.to_radians().tan(), -hw)];
    for (x, len) in [(0.42, 0.3), (0.7, 0.2)] {
        let tip = (x + len * 50f64.to_radians().cos(), -hw - len * 50f64.to_radians().sin());
        top.extend([(x - 0.05, -hw), tip, (x + 0.05, -hw)]);
    }
    top.extend([(0.88, -hw), (1.0, 0.0)]);
    let bottom = top.iter().rev().skip(1).map(|&(x, y)| (x, -y));
    let arm: Vec<Point> = top.iter().copied().chain(bottom).collect();
    // Six of them, each a sixth of a turn on; the last point of each is the first of the next.
    let pts: Vec<Point> = (0..6)
        .flat_map(|k| {
            let m = Affine::rotate(60.0 * f64::from(k));
            arm.iter().take(arm.len().saturating_sub(1)).map(move |&p| m.apply(p)).collect::<Vec<_>>()
        })
        .collect();
    poly(&pts)
}

fn bauble() -> Vec<El> {
    let (ball, r): (Point, f64) = ((0.0, 0.15), 1.0);
    let side: f64 = 0.25;
    let y = ball.1 - (r * r - side * side).sqrt();
    let (lc, lr, top): (Point, f64, f64) = ((0.0, -1.33), 0.2, -1.15);
    let lx = (lr * lr - (top - lc.1) * (top - lc.1)).sqrt();
    let mut p = Pen::new();
    p.start((side, y)).arc(ball, r, angle(ball, (side, y)), angle(ball, (-side, y)) + 360.0);
    p.lines(&[(-side, top), (-lx, top)]).arc(lc, lr, angle(lc, (-lx, top)), angle(lc, (lx, top)) + 360.0);
    p.line((side, top));
    p.circle(lc, lr / 2.0);
    p.finish()
}

fn bell() -> Vec<El> {
    let (knob, kr, top): (Point, f64, f64) = ((0.0, -0.92), 0.13, -0.82);
    let kx = (kr * kr - (top - knob.1) * (top - knob.1)).sqrt();
    let mut p = Pen::new();
    p.start((kx, top)).line((0.12, top));
    p.cubic((0.48, -0.8), (0.52, -0.3), (0.56, 0.08)).cubic((0.6, 0.42), (0.84, 0.46), (0.86, 0.56));
    p.line((-0.86, 0.56));
    p.cubic((-0.84, 0.46), (-0.6, 0.42), (-0.56, 0.08)).cubic((-0.52, -0.3), (-0.48, -0.8), (-0.12, top));
    p.line((-kx, top)).arc(knob, kr, angle(knob, (-kx, top)), angle(knob, (kx, top)) + 360.0);
    p.circle((0.0, 0.74), 0.15);
    p.finish()
}

fn candy_cane() -> Vec<El> {
    let hook = (-0.3, 0.0);
    let mut p = Pen::new();
    p.start((0.3, 0.0)).line((0.3, 2.0)).arc((0.15, 2.0), 0.15, 0.0, 180.0).line((0.0, 0.0));
    p.arc(hook, 0.3, 0.0, -180.0).line((-0.6, 0.3)).arc((-0.75, 0.3), 0.15, 0.0, 180.0).line((-0.9, 0.0));
    p.arc(hook, 0.6, 180.0, 360.0);
    p.finish()
}

fn gift() -> Vec<El> {
    let mut p = Pen::new();
    p.start((-0.9, -0.45)).line((-0.1, -0.45));
    // A bow of two loops, meeting in the middle of the lid.
    p.cubic((-0.5, -0.5), (-0.7, -1.0), (-0.35, -0.95)).cubic((-0.15, -0.92), (-0.05, -0.7), (0.0, -0.45));
    p.cubic((0.05, -0.7), (0.15, -0.92), (0.35, -0.95)).cubic((0.7, -1.0), (0.5, -0.5), (0.1, -0.45));
    p.lines(&[(0.9, -0.45), (0.9, -0.2), (0.8, -0.2), (0.8, 1.0), (-0.8, 1.0), (-0.8, -0.2), (-0.9, -0.2)]);
    p.finish()
}

fn stocking() -> Vec<El> {
    let mut p = Pen::new();
    p.start((-0.18, -1.0)).lines(&[(0.63, -1.0), (0.63, -0.72), (0.55, -0.72), (0.55, 0.3)]);
    p.cubic((0.55, 0.82), (0.2, 1.0), (-0.3, 0.98)).cubic((-0.72, 0.96), (-0.86, 0.6), (-0.62, 0.42));
    p.cubic((-0.45, 0.3), (-0.2, 0.28), (-0.1, 0.12)).lines(&[(-0.1, -0.72), (-0.18, -0.72)]);
    p.finish()
}

fn gingerbread() -> Vec<El> {
    let (head, hr, neck): (Point, f64, f64) = ((0.0, -0.72), 0.3, -0.45);
    let nx = (hr * hr - (neck - head.1) * (neck - head.1)).sqrt();
    let mut p = Pen::new();
    p.start((nx, neck)).line((0.72, -0.42)).arc((0.72, -0.29), 0.13, 270.0, 450.0);
    p.lines(&[(0.3, -0.16), (0.32, 0.25), (0.34, 0.85)]).arc((0.19, 0.85), 0.15, 0.0, 180.0);
    p.line((0.04, 0.32)).arc((0.0, 0.32), 0.04, 0.0, -180.0);
    p.line((-0.04, 0.85)).arc((-0.19, 0.85), 0.15, 0.0, 180.0);
    p.lines(&[(-0.32, 0.25), (-0.3, -0.16), (-0.72, -0.16)]).arc((-0.72, -0.29), 0.13, 90.0, 270.0);
    p.line((-nx, neck)).arc(head, hr, angle(head, (-nx, neck)), angle(head, (nx, neck)) + 360.0);
    p.finish()
}

fn snowman() -> Vec<El> {
    let middle = ((0.0, -0.3), 0.45);
    let mut p = Pen::new();
    bumps(&mut p, &[((0.0, 0.6), 0.6), middle, ((0.0, -0.95), 0.3), middle]);
    p.finish()
}

fn pumpkin() -> Vec<El> {
    // A wide round body creased where its ribs meet the edge, and a stem.
    let creases = [-140.0, -40.0, 40.0, 90.0, 140.0];
    let r = |deg: f64| {
        let t = deg.to_radians();
        let oval = 1.0 / ((t.cos() / 1.25).powi(2) + t.sin().powi(2)).sqrt();
        let dent: f64 = creases
            .iter()
            .map(|c| {
                let x = ((deg - c + 180.0).rem_euclid(360.0) - 180.0).abs() / 22.0;
                if x < 1.0 { 0.09 * (1.0 - x).powi(2) } else { 0.0 }
            })
            .sum();
        oval * (1.0 - dent)
    };
    let mut p = Pen::new();
    polar(&mut p, r, -83.0, 263.0, &creases);
    p.lines(&[(-0.07, -1.32), (0.2, -1.38)]);
    p.finish()
}

fn ghost() -> Vec<El> {
    let (r, foot) = (0.7, 0.85);
    let mut p = Pen::new();
    p.start((-r, foot)).line((-r, -0.2)).arc((0.0, -0.2), r, 180.0, 360.0).line((r, foot));
    // A wavy hem of three round bumps.
    let bump = 2.0 * r / 3.0;
    for j in 0..3 {
        p.arc((r - bump / 2.0 - bump * f64::from(j), foot), bump / 2.0, 0.0, 180.0);
    }
    p.close();
    p.ellipse((-0.24, -0.22), 0.09, 0.14).ellipse((0.24, -0.22), 0.09, 0.14);
    p.finish()
}

fn bat() -> Vec<El> {
    let mut p = Pen::new();
    p.start((0.0, -0.22)).lines(&[(0.1, -0.46), (0.16, -0.2)]);
    p.cubic((0.42, -0.42), (0.78, -0.6), (1.1, -0.42)).cubic((1.02, -0.2), (0.98, 0.0), (1.0, 0.12));
    // Scalloped along the bottom of each wing.
    p.quad((0.86, -0.06), (0.7, 0.05)).quad((0.58, -0.06), (0.42, 0.1)).quad((0.3, 0.0), (0.14, 0.2)).quad((0.08, 0.36), (0.0, 0.42));
    p.quad((-0.08, 0.36), (-0.14, 0.2)).quad((-0.3, 0.0), (-0.42, 0.1)).quad((-0.58, -0.06), (-0.7, 0.05)).quad((-0.86, -0.06), (-1.0, 0.12));
    p.cubic((-0.98, 0.0), (-1.02, -0.2), (-1.1, -0.42)).cubic((-0.78, -0.6), (-0.42, -0.42), (-0.16, -0.2));
    p.line((-0.1, -0.46));
    p.finish()
}

fn bunny() -> Vec<El> {
    let (c, r) = ((0.0, 0.35), 0.5);
    let mut p = Pen::new();
    p.start(around(c, r, -100.0)).arc(c, r, -100.0, -80.0);
    p.cubic((0.02, -0.55), (0.1, -1.08), (0.3, -1.08)).cubic((0.5, -1.08), (0.46, -0.5), around(c, r, -55.0));
    p.arc(c, r, -55.0, 235.0);
    p.cubic((-0.46, -0.5), (-0.5, -1.08), (-0.3, -1.08)).cubic((-0.1, -1.08), (-0.02, -0.55), around(c, r, -100.0));
    p.finish()
}

fn moon_and_star() -> Vec<El> {
    let star = moved(&poly(&star_points(5, 0.35, 0.15)), &Affine::translate(0.85, -0.15));
    [figure::crescent(0.35), star].concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::geom::Poly;

    /// Whether two edges cross each other, rather than only touching.
    fn cross(a: Point, b: Point, c: Point, d: Point) -> bool {
        let side = |p: Point, q: Point, r: Point| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
        let eps = 1e-9;
        let (d1, d2, d3, d4) = (side(a, b, c), side(a, b, d), side(c, d, a), side(c, d, b));
        ((d1 > eps && d2 < -eps) || (d1 < -eps && d2 > eps)) && ((d3 > eps && d4 < -eps) || (d3 < -eps && d4 > eps))
    }

    /// Edges of the outlines that cross one another or themselves, as (outline, edge) pairs.
    fn crossings(polys: &[Poly]) -> Vec<((usize, usize), (usize, usize))> {
        struct Edge {
            a: Point,
            b: Point,
            poly: usize,
            i: usize,
            n: usize,
        }
        let mut edges: Vec<Edge> = Vec::new();
        for (pi, p) in polys.iter().enumerate() {
            let mut pts = p.pts.clone();
            pts.dedup_by(|a, b| geom::dist(*a, *b) < 1e-9);
            if pts.len() > 1 && geom::dist(pts[0], pts[pts.len() - 1]) < 1e-9 {
                pts.pop();
            }
            let n = pts.len();
            for i in 0..n {
                edges.push(Edge { a: pts[i], b: pts[(i + 1) % n], poly: pi, i, n });
            }
        }
        edges.sort_by(|e, f| e.a.0.min(e.b.0).total_cmp(&f.a.0.min(f.b.0)));
        let mut out = Vec::new();
        for (k, e) in edges.iter().enumerate() {
            let right = e.a.0.max(e.b.0);
            for f in edges.iter().skip(k + 1) {
                if f.a.0.min(f.b.0) > right {
                    break;
                }
                let next = |x: &Edge, y: &Edge| x.poly == y.poly && ((x.i + 1) % x.n == y.i || (y.i + 1) % y.n == x.i);
                if !next(e, f) && cross(e.a, e.b, f.a, f.b) {
                    out.push(((e.poly, e.i), (f.poly, f.i)));
                }
            }
        }
        out
    }

    #[test]
    fn every_shape_is_whole_closed_and_a_sensible_size() {
        assert!((80..=110).contains(&LIBRARY.len()), "{} shapes", LIBRARY.len());
        for c in Category::ALL {
            assert!(LIBRARY.iter().filter(|e| e.category == c).count() >= 5, "{c:?}");
        }
        for (i, e) in LIBRARY.iter().enumerate() {
            assert!(LIBRARY.iter().skip(i + 1).all(|f| f.name != e.name && f.key() != e.key()), "{} twice", e.name);
            assert_eq!(find(&e.command()).map(|f| f.name), Some(e.name));
            let s = e.shape((100.0, 100.0));
            assert_eq!(s.name, e.name);
            assert!(s.is_closed(), "{} isn't closed", e.name);
            let polys = geom::flatten(&s.world(), 0.05);
            assert!(!polys.is_empty() && polys.iter().all(|p| p.closed && p.pts.len() >= 3), "{}", e.name);
            for p in &polys {
                assert!(p.area2().abs() / 2.0 > 1.0, "{} has a sliver of {} mm²", e.name, p.area2().abs() / 2.0);
            }
            let b = Bounds::of_polys(&polys).unwrap();
            let (long, short) = (b.w().max(b.h()), b.w().min(b.h()));
            assert!((30.0..=90.0).contains(&long) && short >= 10.0, "{} is {:.1} × {:.1}", e.name, b.w(), b.h());
            assert!(geom::dist(b.center(), (100.0, 100.0)) < 0.5, "{} isn't in the middle: {:?}", e.name, b.center());
            // What the inspector shows as its size is the size it is.
            let (w, h) = s.size();
            assert!((w - b.w()).abs() < 0.3 && (h - b.h()).abs() < 0.3, "{}: {w} × {h} against {:?}", e.name, b);
            let crossed = crossings(&polys);
            assert!(crossed.is_empty(), "{} crosses itself: {:?}", e.name, crossed.first());
        }
    }

    #[test]
    fn shapes_are_found_by_name_category_and_other_words() {
        let names = |q: &str| LIBRARY.iter().filter(|e| e.matches(q)).map(|e| e.name).collect::<Vec<_>>();
        assert_eq!(names("").len(), LIBRARY.len());
        assert!(names("speech").contains(&"Thought bubble"), "by category");
        assert!(names("CHRISTMAS").contains(&"Bauble"), "by other words, in any case");
        assert_eq!(names("round arrow"), ["Round arrow"]);
        assert!(names("heart").len() >= 5);
        assert!(names("zebra").is_empty());
        assert!(find("design.add_shape.speech_bubble").is_some() && find("design.add_square").is_none());
    }

    #[test]
    fn figures_save_with_their_settings() {
        let s = LIBRARY.iter().find(|e| e.name == "Arrow").unwrap().shape((50.0, 50.0));
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains(r#""type":"figure","form":"arrow""#), "{json}");
        let back: Shape = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
        // Stretching a figure draws it again at the new size, rather than stretching its head.
        let mut wide = s.clone();
        wide.set_size(140.0, 40.0);
        assert!(matches!(&wide.kind, Kind::Figure(f) if f.w == 140.0 && f.h == 40.0) && wide.sx == 1.0);
    }
}
