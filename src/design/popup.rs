//! Pop-up cards: a card cut and scored so that pop-ups stand up out of it as it opens. It's
//! cut as one piece, as wide as the card and twice as tall, and folds across the middle;
//! standing open at a right angle, its top half is the back and its bottom half the floor.
//!
//! A box (a parallel fold) is a strip between two cuts across the fold, folded into a step:
//! up from the floor, then back to the back. Its top is as long as it stands out from the
//! back and its front as tall as it stands up, so with the back and the floor it makes a
//! parallelogram, which folds flat as the card shuts. A V-fold is a slit across the fold with
//! folds from each end of it to the fold on either side: the beak between them is turned
//! inside out and pops out towards you. A picture, or any shape, stands on a box: its bottom
//! on the box's front, and the rest of it cut free above the box, so it rises with the front.
//!
//! Looking at the side that faced up as it was cut, valley folds fold towards you and
//! mountain folds away. Valley folds are scored; mountain folds are cut in dashes, so
//! they're told apart on the card, and fold the other way as easily.

use super::boolean::{self, Area};
use super::geom::{Bounds, El, Point};
use super::picture::{self, Trace, TraceBy};
use super::template::{self, EASE_MM, GAP_MM};
use super::{Design, Kind, Op, Shape, geom};

/// The most pop-ups on a card.
pub const MOST_POPS: usize = 4;
/// The smallest a pop-up's width, height or depth can be, in millimetres.
pub const MIN_MM: f64 = 5.0;
/// The smallest a card can be each way, folded.
pub const MIN_CARD_MM: f64 = 40.0;
/// Mountain folds: cut in dashes, as for a fold in thick card, so they fold either way.
pub const MOUNTAIN: Op = super::ops::DASHED;
/// The room left inside the card's edge by what's folded inside it when it's shut.
const ROOM_MM: f64 = 3.0;
/// The least room between pop-ups along the fold, and between them and the card's sides.
const SPACE_MM: f64 = 5.0;
/// How far the box a picture stands on reaches past it on each side.
const SIDE_MM: f64 = 5.0;
/// How far a picture's bottom is above the fold along the front of its box.
const FOOT_MM: f64 = 2.0;
/// The least a part of a picture standing clear of its box is held by.
const HELD_MM: f64 = 3.0;
/// How near a point is to a line to be on it, in millimetres.
const ON_MM: f64 = 1e-3;

/// A kind of pop-up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pop {
    /// A step: a strip between two cuts, folded up from the floor and back to the back.
    #[default]
    Box,
    /// A beak: a slit across the fold, with folds from its ends to the fold.
    V,
    /// The picture or shape selected, standing on a box.
    Picture,
}

impl Pop {
    pub const ALL: [Pop; 3] = [Pop::Box, Pop::V, Pop::Picture];

    pub fn label(self) -> &'static str {
        match self {
            Pop::Box => "Box",
            Pop::V => "V-fold",
            Pop::Picture => "Picture or shape",
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Pop::Box => "box",
            Pop::V => "V-fold",
            Pop::Picture => "picture",
        }
    }
}

/// One pop-up, its sizes in millimetres. A box is `width` along the fold, its top `height`
/// above the floor and its front `depth` out from the back. A V-fold is `width` along the
/// fold, its slit reaching `height` each side of it. A picture stands `height` tall and
/// `depth` out from the back, as wide as that makes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopUp {
    pub kind: Pop,
    pub width: f64,
    pub height: f64,
    pub depth: f64,
}

impl PopUp {
    /// One of the kind, at a size that suits it.
    pub fn new(kind: Pop) -> Self {
        match kind {
            Pop::Box => Self { kind, width: 30.0, height: 25.0, depth: 20.0 },
            Pop::V => Self { kind, width: 40.0, height: 15.0, depth: 20.0 },
            Pop::Picture => Self { kind, width: 30.0, height: 50.0, depth: 25.0 },
        }
    }
}

/// A pop-up card's settings. Lengths in millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct PopUpCard {
    /// Its size folded: how wide it is along the fold, and how tall from the fold.
    pub size: (f64, f64),
    /// The pop-ups, left to right along the fold, spaced evenly.
    pub pops: Vec<PopUp>,
    /// A plain folded card a little bigger to glue it into, covering the holes the pop-ups
    /// leave.
    pub cover: bool,
    /// The picture or shape a picture pop-up stands up: the one selected.
    pub figure: Option<Shape>,
}

impl Default for PopUpCard {
    fn default() -> Self {
        Self {
            size: (139.7, 107.95),
            pops: vec![PopUp::new(Pop::Box), PopUp::new(Pop::V), PopUp { height: 15.0, depth: 25.0, ..PopUp::new(Pop::Box) }],
            cover: true,
            figure: None,
        }
    }
}

/// How far from the fold a pop-up reaches when the card's shut and it's folded flat inside.
pub fn shut_reach(p: &PopUp) -> f64 {
    match p.kind {
        // The box's top folds out beyond its front.
        Pop::Box => p.height + p.depth,
        // The beak folds over onto the card, its point where it lands across the fold from
        // its slit's end.
        Pop::V => {
            let (a, s) = (p.width / 2.0, p.height);
            s.max(2.0 * a * a * s / (a * a + s * s))
        }
        // The picture rises from the box's front, which folds out beyond the box's depth.
        Pop::Picture => p.depth + p.height + FOOT_MM,
    }
}

/// The card made, from the top-left of the whole: the card itself, its cuts, its valley
/// folds and its mountain folds, with the picture it stands up (moved and sized to stand
/// where it does, and keeping its id) in the same part; then the cover, if there is one.
pub fn make(c: &PopUpCard) -> Result<Vec<Vec<Shape>>, String> {
    let (w, h) = c.size;
    if !(w >= MIN_CARD_MM && h >= MIN_CARD_MM) {
        return Err(format!("A pop-up card needs to be at least {MIN_CARD_MM} mm each way, folded."));
    }
    if c.pops.len() > MOST_POPS {
        return Err(format!("A card can have up to {MOST_POPS} pop-ups."));
    }
    let pictures = c.pops.iter().filter(|p| p.kind == Pop::Picture).count();
    if pictures > 1 {
        return Err("Only one pop-up can be the picture.".into());
    }
    let figure = match (pictures, &c.figure) {
        (0, _) => None,
        (_, None) => return Err("Select the picture or shape to stand up on the card.".into()),
        (_, Some(s)) => Some(Figure::of(s)?),
    };
    let room = h - ROOM_MM;
    let mut widths = Vec::new();
    for (i, p) in c.pops.iter().enumerate() {
        let what = format!("Pop-up {} (the {})", i + 1, p.kind.noun());
        let small = match p.kind {
            Pop::Box => p.width < MIN_MM || p.height < MIN_MM || p.depth < MIN_MM,
            Pop::V => p.width < 2.0 * MIN_MM || p.height < MIN_MM,
            Pop::Picture => p.height < 2.0 * MIN_MM || p.depth < MIN_MM,
        };
        if small || ![p.width, p.height, p.depth].iter().all(|v| v.is_finite()) {
            return Err(match p.kind {
                Pop::Box => format!("{what} needs to be at least {MIN_MM} mm wide, tall and deep."),
                Pop::V => format!("{what} needs to be at least {} mm wide, and to reach at least {MIN_MM} mm.", 2.0 * MIN_MM),
                Pop::Picture => format!("{what} needs to be at least {} mm tall and {MIN_MM} mm out.", 2.0 * MIN_MM),
            });
        }
        if p.kind == Pop::V && p.height > p.width / 2.0 {
            return Err(format!(
                "{what} reaches further than half its width, so its beak would stick out past its sides with the card shut. Make it wider, or reach less."
            ));
        }
        let reach = shut_reach(p);
        if reach > room {
            return Err(format!(
                "{what} reaches {reach:.0} mm from the fold with the card shut, past the card's edge. Make it smaller, or the card taller."
            ));
        }
        widths.push(match (p.kind, &figure) {
            (Pop::Picture, Some(f)) => f.width_at(p.height) + 2.0 * SIDE_MM,
            _ => p.width,
        });
    }
    let total: f64 = widths.iter().sum();
    let space = (w - total) / (widths.len() + 1) as f64;
    if space < SPACE_MM {
        return Err(format!(
            "The pop-ups take {total:.0} mm along the fold, too much for a card {w:.0} mm wide with room round each. Make them narrower or fewer, or the card wider."
        ));
    }

    // The card's top edge is level with the cover's, the two folds in line.
    let top = if c.cover { EASE_MM } else { 0.0 };
    let spine = top + h;
    let mut lines = Lines::default();
    let mut taken = Vec::new();
    let mut stood = None;
    let mut x = space;
    for (p, pw) in c.pops.iter().zip(widths) {
        let along = (x, x + pw);
        match (p.kind, &figure) {
            (Pop::V, _) => lines.beak(x + pw / 2.0, spine, p.width / 2.0, p.height),
            (Pop::Picture, Some(f)) => {
                let (area, shape) = f.placed(p.height, (x + pw / 2.0, spine + p.depth - FOOT_MM));
                lines.step(along, spine, p.height / 2.0, p.depth, Some(&area))?;
                stood = Some(shape);
            }
            _ => lines.step(along, spine, p.height, p.depth, None)?,
        }
        taken.push(along);
        x += pw + space;
    }
    // The fold across the card is a valley between the pop-ups.
    let mut from = 0.0;
    for (x0, x1) in taken.into_iter().chain([(w, w)]) {
        if x0 - from > 1e-9 {
            lines.valleys.push(((from, spine), (x0, spine)));
        }
        from = x1;
    }

    let mut card = vec![Shape { name: "Pop-up card".to_owned(), ..Shape::new(Kind::Rect { w, h: 2.0 * h, corner: 0.0 }, (w / 2.0, spine)) }];
    if !lines.cuts.is_empty() {
        let d: Vec<El> = lines.cuts.iter().flat_map(|l| polyline(l)).collect();
        card.push(Shape { op: Op::Cut, ..Shape::from_path(&d, "Pop-up cuts") });
    }
    card.push(template::folds("Valley folds", &lines.valleys));
    if !lines.mountains.is_empty() {
        card.push(Shape { op: MOUNTAIN, ..template::folds("Mountain folds", &lines.mountains) });
    }
    card.extend(stood);
    let mut parts = vec![card];
    if c.cover {
        let (cw, ch) = (w + 2.0 * EASE_MM, h + EASE_MM);
        let x0 = w + GAP_MM;
        parts.push(vec![
            Shape { name: "Cover".to_owned(), ..Shape::new(Kind::Rect { w: cw, h: 2.0 * ch, corner: 0.0 }, (x0 + cw / 2.0, spine)) },
            template::folds("Cover fold", &[((x0, spine), (x0 + cw, spine))]),
        ]);
    }
    Ok(parts)
}

fn polyline(pts: &[Point]) -> Vec<El> {
    pts.iter().enumerate().map(|(i, &p)| if i == 0 { El::Move(p) } else { El::Line(p) }).collect()
}

/// The lines cut and folded across the card.
#[derive(Default)]
struct Lines {
    cuts: Vec<Vec<Point>>,
    valleys: Vec<(Point, Point)>,
    mountains: Vec<(Point, Point)>,
}

impl Lines {
    /// A box from `x0` to `x1` along the fold at `spine`, its top `h` above the floor and its
    /// front `d` out from the back: folded up from the floor at `d` past the fold, over at its
    /// top, and back into the back at `h` before the fold. With a picture standing on it, the
    /// picture's outline is cut where it stands clear of the box, and the folds stop at it.
    fn step(&mut self, (x0, x1): (f64, f64), spine: f64, h: f64, d: f64, figure: Option<&Area>) -> Result<(), String> {
        let (back, top, floor) = (spine - h, spine + d - h, spine + d);
        self.cuts.push(vec![(x0, back), (x0, floor)]);
        self.cuts.push(vec![(x1, back), (x1, floor)]);
        let none = Area::new();
        let fig = figure.unwrap_or(&none);
        for (a, b) in without((x0, x1), &across(fig, back)) {
            self.valleys.push(((a, back), (b, back)));
        }
        self.valleys.push(((x0, floor), (x1, floor)));
        for (a, b) in without((x0, x1), &across(fig, top)) {
            self.mountains.push(((a, top), (b, top)));
        }
        if let Some(fig) = figure {
            self.cuts.extend(free(fig, (x0, x1), top)?);
        }
        Ok(())
    }

    /// A V-fold at `x` on the fold at `spine`: a slit reaching `reach` each side of the
    /// fold, and valley folds from its ends to the fold `half` either side of it, where the
    /// fold between turns to a mountain.
    fn beak(&mut self, x: f64, spine: f64, half: f64, reach: f64) {
        self.cuts.push(vec![(x, spine - reach), (x, spine + reach)]);
        for end in [spine - reach, spine + reach] {
            for side in [x - half, x + half] {
                self.valleys.push(((x, end), (side, spine)));
            }
        }
        self.mountains.push(((x - half, spine), (x, spine)));
        self.mountains.push(((x, spine), (x + half, spine)));
    }
}

/// Where the line across at `y` is inside the area (loops that don't overlap): the
/// stretches, left to right.
fn across(area: &Area, y: f64) -> Vec<(f64, f64)> {
    let mut xs: Vec<f64> = Vec::new();
    for c in area {
        for (p, q) in c.iter().zip(c.iter().cycle().skip(1)) {
            if (p[1] <= y) != (q[1] <= y) {
                xs.push(p[0] + (y - p[1]) / (q[1] - p[1]) * (q[0] - p[0]));
            }
        }
    }
    xs.sort_by(f64::total_cmp);
    xs.as_chunks::<2>().0.iter().map(|&[a, b]| (a, b)).collect()
}

/// The stretch from `x0` to `x1` with the stretches `out` taken out of it, leaving out bits
/// too short to fold.
fn without((x0, x1): (f64, f64), out: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut left = vec![(x0, x1)];
    for &(a, b) in out {
        left = left.into_iter().flat_map(|(p, q)| [(p, q.min(a)), (p.max(b), q)]).filter(|(p, q)| q - p > 0.5).collect();
    }
    left
}

/// A loop's point `i`, going round.
fn point(c: &[[f64; 2]], i: usize) -> Point {
    c.get(i % c.len().max(1)).map_or((0.0, 0.0), |p| (p[0], p[1]))
}

/// The cuts round what of a picture is above the line across at `line`, between `x0` and
/// `x1`: each part's outline, but not where it crosses the line, where it carries on into
/// the box's front, which holds it up. An error when a part is held by too little.
fn free(fig: &Area, (x0, x1): (f64, f64), line: f64) -> Result<Vec<Vec<Point>>, String> {
    let Some(b) = bounds_of(fig) else { return Ok(Vec::new()) };
    let above: Area = vec![vec![[x0, b.y0 - 1.0], [x1, b.y0 - 1.0], [x1, line], [x0, line]]];
    let mut out = Vec::new();
    for c in boolean::intersection(fig, &above) {
        let n = c.len();
        let on = |i: usize| (point(&c, i).1 - line).abs() < ON_MM && (point(&c, i + 1).1 - line).abs() < ON_MM;
        let held: f64 = (0..n).filter(|&i| on(i)).map(|i| (point(&c, i + 1).0 - point(&c, i).0).abs()).sum();
        let Some(start) = (0..n).find(|&i| on(i)).filter(|_| held >= HELD_MM) else {
            return Err(
                "Part of the picture stands clear of its box, held by too little or nothing, and would come loose. Make it taller, or join its pieces into one."
                    .into(),
            );
        };
        // Round from the end of a stretch along the line, a new cut after each.
        let mut run: Vec<Point> = Vec::new();
        for k in 1..=n {
            let i = start + k;
            if on(i) {
                if run.len() >= 2 {
                    out.push(std::mem::take(&mut run));
                }
                run.clear();
            } else {
                if run.is_empty() {
                    run.push(point(&c, i));
                }
                run.push(point(&c, i + 1));
            }
        }
        if run.len() >= 2 {
            out.push(run);
        }
    }
    Ok(out)
}

fn bounds_of(area: &Area) -> Option<Bounds> {
    let pts: Vec<Point> = area.iter().flatten().map(|p| (p[0], p[1])).collect();
    Bounds::of_points(&pts)
}

fn twice_area(c: &[[f64; 2]]) -> f64 {
    c.iter().zip(c.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum()
}

/// What a shape covers on the mat, its holes filled: a picture what's left with its
/// background taken out, and anything else its outline.
fn silhouette(s: &Shape) -> Area {
    let loops = match &s.kind {
        Kind::Image(p) => {
            let Some(img) = p.small() else { return Area::new() };
            let removed = p.small_removed(&img);
            let t = Trace { by: TraceBy::Shape, outer: true, ..Trace::default() };
            let d = geom::transform(&picture::trace(&img, &removed, &t, p.w, p.h).d, &s.matrix());
            geom::flatten(&d, geom::TOLERANCE_MM)
                .into_iter()
                .filter(|p| p.closed && p.pts.len() >= 3)
                .map(|p| p.pts.iter().map(|&(x, y)| [x, y]).collect())
                .collect()
        }
        _ => boolean::area(s),
    };
    let all = boolean::union(&[loops]);
    // Outsides go one way round and holes the other: the biggest is an outside.
    let Some(outside) = all.iter().map(|c| twice_area(c)).max_by(|a, b| a.abs().total_cmp(&b.abs())) else { return Area::new() };
    boolean::union(&[all.into_iter().filter(|c| twice_area(c).signum() == outside.signum()).collect()])
}

/// The picture or shape a pop-up stands up: the shape, what it covers, and how big that is.
struct Figure {
    shape: Shape,
    area: Area,
    b: Bounds,
}

impl Figure {
    fn of(s: &Shape) -> Result<Figure, String> {
        let area = silhouette(s);
        let b = bounds_of(&area)
            .filter(|b| b.w() > 1e-6 && b.h() > 1e-6)
            .ok_or("The selected shape has nothing inside it to stand up: choose a picture, or a shape that's closed.")?;
        Ok(Figure { shape: s.clone(), area, b })
    }

    /// How wide it is made `height` tall.
    fn width_at(&self, height: f64) -> f64 {
        self.b.w() * height / self.b.h()
    }

    /// Made `height` tall with the middle of its bottom at `foot`: what it covers there, and
    /// the shape moved and sized to match. A shape stands up by its outline being cut, so
    /// it's hidden rather than cut out itself; a picture prints.
    fn placed(&self, height: f64, foot: Point) -> (Area, Shape) {
        let f = height / self.b.h();
        let (cx, cy) = self.b.center();
        let to = (foot.0, foot.1 - height / 2.0);
        let area = self.area.iter().map(|c| c.iter().map(|p| [to.0 + (p[0] - cx) * f, to.1 + (p[1] - cy) * f]).collect()).collect();
        let mut s = self.shape.clone();
        let (w, h) = s.size();
        s.set_size(w * f, h * f);
        s.x = to.0 + (self.shape.x - cx) * f;
        s.y = to.1 + (self.shape.y - cy) * f;
        s.hidden = !matches!(s.kind, Kind::Image(_));
        (area, s)
    }
}

impl Design {
    /// Add a pop-up card's parts in the middle of the material (from its top-left corner
    /// when they're bigger), each part grouped, all in one colour, the card's cuts and
    /// mountain folds drawn a shade darker so they show on it. The picture or shape it
    /// stands up, `figure`, is in the design already: it's moved onto the card, in front of
    /// it, and grouped with it. The card's own shapes are attached, so a mat for each colour
    /// keeps them together. Returns the ids of what was added and the figure's.
    pub fn add_pop_up(&mut self, parts: Vec<Vec<Shape>>, figure: Option<u64>) -> Vec<u64> {
        let Some(b) = template::bounds(&parts) else { return Vec::new() };
        let (mx, my) = self.middle();
        let dx = if b.w() <= self.material.w { mx - b.center().0 } else { -b.x0 };
        let dy = if b.h() <= self.material.h { my - b.center().1 } else { -b.y0 };
        let mut colour = None;
        let mut out = Vec::new();
        for part in parts {
            let mut ids = Vec::new();
            let mut card = Vec::new();
            for s in part {
                let s = Shape { x: s.x + dx, y: s.y + dy, ..s };
                if figure.is_some_and(|f| f == s.id) {
                    if let Some(t) = self.get_mut(s.id) {
                        (t.kind, t.x, t.y, t.sx, t.sy, t.hidden) = (s.kind, s.x, s.y, s.sx, s.sy, s.hidden);
                        ids.push(t.id);
                    }
                    continue;
                }
                let darker = !s.is_closed() && s.op.cuts();
                let id = self.add(s);
                // The first takes the next colour, and the rest take the same.
                match colour {
                    None => colour = self.get(id).map(|s| s.colour),
                    Some(c) => {
                        if let Some(s) = self.get_mut(id) {
                            s.colour = c;
                        }
                    }
                }
                if darker && let (Some(c), Some(s)) = (colour, self.get_mut(id)) {
                    s.colour = super::render::fold_colour(c);
                }
                ids.push(id);
                card.push(id);
            }
            if ids.len() > 1 {
                self.group(&ids);
            }
            if card.len() > 1 {
                self.attach(&card);
            }
            // The picture in front of the card, and the lines on the card in front of it.
            if let (Some(f), Some(&first)) = (figure.filter(|f| ids.contains(f)), card.first())
                && let Some(i) = self.shapes.iter().position(|s| s.id == f)
            {
                let s = self.shapes.remove(i);
                let at = self.shapes.iter().position(|s| s.id == first).map_or(self.shapes.len(), |k| k + 1);
                self.shapes.insert(at, s);
            }
            out.extend(ids);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::geom::Poly;
    use crate::design::{Material, cut};

    fn near(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() < tol
    }

    fn named<'a>(part: &'a [Shape], name: &str) -> &'a Shape {
        part.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no {name}"))
    }

    /// Each straight line of a shape, where it is.
    fn segments(s: &Shape) -> Vec<(Point, Point)> {
        s.polys().iter().flat_map(|p| p.pts.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>()).collect()
    }

    /// How many pieces the card comes in once it's cut, from a picture of it a fifth of a
    /// millimetre a pixel with its cuts drawn across it. Pieces smaller than a square
    /// millimetre, where cuts meet, don't count. Perforations don't part what they're in.
    fn pieces(part: &[Shape]) -> usize {
        const PX: f64 = 0.2;
        let card = named(part, "Pop-up card").bounds().unwrap();
        let (w, h) = ((card.w() / PX).ceil() as usize, (card.h() / PX).ceil() as usize);
        let mut wall = vec![false; w * h];
        // What's hidden isn't cut, and nor is a picture.
        let cut = |s: &&Shape| s.op == Op::Cut && s.name != "Pop-up card" && !s.hidden && !matches!(s.kind, Kind::Image(_));
        for s in part.iter().filter(cut) {
            for (a, b) in segments(s) {
                let steps = (geom::dist(a, b) / 0.05).ceil().max(1.0) as usize;
                for k in 0..=steps {
                    let t = k as f64 / steps as f64;
                    let (x, y) = (a.0 + (b.0 - a.0) * t - card.x0, a.1 + (b.1 - a.1) * t - card.y0);
                    let (px, py) = ((x / PX) as usize, (y / PX) as usize);
                    if px < w && py < h {
                        wall[py * w + px] = true;
                    }
                }
            }
        }
        let mut seen = wall.clone();
        let mut count = 0;
        for start in 0..w * h {
            if seen[start] {
                continue;
            }
            let (mut size, mut todo) = (0, vec![start]);
            seen[start] = true;
            while let Some(i) = todo.pop() {
                size += 1;
                let (x, y) = (i % w, i / w);
                for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                    if nx < w && ny < h && !seen[ny * w + nx] {
                        seen[ny * w + nx] = true;
                        todo.push(ny * w + nx);
                    }
                }
            }
            if size as f64 * PX * PX >= 1.0 {
                count += 1;
            }
        }
        count
    }

    /// The folds meeting at each point inside the card that isn't on a cut, mountain or
    /// not, and the way each leaves it.
    fn creases(part: &[Shape]) -> Vec<(Point, Vec<(f64, bool)>)> {
        let card = named(part, "Pop-up card").bounds().unwrap();
        let cuts: Vec<Poly> = named(part, "Pop-up cuts").polys();
        let mut at: Vec<(Point, Vec<(f64, bool)>)> = Vec::new();
        let folds = [("Valley folds", false), ("Mountain folds", true)];
        for (name, mountain) in folds {
            for (a, b) in segments(named(part, name)) {
                for (p, q) in [(a, b), (b, a)] {
                    let inside = p.0 > card.x0 + 1e-6 && p.0 < card.x1 - 1e-6 && p.1 > card.y0 + 1e-6 && p.1 < card.y1 - 1e-6;
                    if !inside || geom::distance_to(&cuts, p) < 1e-6 {
                        continue;
                    }
                    let dir = (q.1 - p.1).atan2(q.0 - p.0);
                    match at.iter_mut().find(|(v, _)| geom::dist(*v, p) < 1e-6) {
                        Some((_, list)) => list.push((dir, mountain)),
                        None => at.push((p, vec![(dir, mountain)])),
                    }
                }
            }
        }
        // A fold carrying straight on through a point isn't a corner of anything.
        at.retain(|(_, list)| list.len() > 2);
        at
    }

    /// Each box's folds where they cross it, from the back to the floor: (back, top, floor).
    fn box_folds(part: &[Shape], x: f64) -> (f64, f64, f64) {
        let at_x = |name: &str| -> Vec<f64> {
            let mut ys: Vec<f64> = segments(named(part, name))
                .into_iter()
                .filter(|(a, b)| near(a.1, b.1, 1e-9) && a.0.min(b.0) < x && a.0.max(b.0) > x)
                .map(|(a, _)| a.1)
                .collect();
            ys.sort_by(f64::total_cmp);
            ys
        };
        let (valleys, mountains) = (at_x("Valley folds"), at_x("Mountain folds"));
        assert_eq!((valleys.len(), mountains.len()), (2, 1), "{valleys:?} {mountains:?}");
        (valleys[0], mountains[0], valleys[1])
    }

    #[test]
    fn the_card_is_one_piece_its_pop_ups_held_by_their_folds() {
        let c = PopUpCard::default();
        let parts = make(&c).unwrap();
        assert_eq!(parts.len(), 2, "the card and its cover");
        let card = &parts[0];
        assert_eq!(pieces(card), 1);
        let b = named(card, "Pop-up card").bounds().unwrap();
        assert!(near(b.w(), 139.7, 1e-6) && near(b.h(), 215.9, 1e-6), "{b:?}");
        // Valley folds are scored and mountain folds cut in dashes, so they look different
        // on the card and fold either way.
        assert_eq!(named(card, "Valley folds").op, Op::Score);
        assert_eq!(named(card, "Mountain folds").op, MOUNTAIN);
        assert!(matches!(MOUNTAIN, Op::Perforate { .. }));
        // The cover is a little bigger all round but the fold, which lines up with the card's.
        let cover = named(&parts[1], "Cover").bounds().unwrap();
        assert!(near(cover.w(), 139.7 + 2.0 * EASE_MM, 1e-6) && near(cover.h(), 215.9 + 2.0 * EASE_MM, 1e-6));
        assert!(near(cover.center().1, b.center().1, 1e-6) && cover.x0 > b.x1);
        assert_eq!(named(&parts[1], "Cover fold").op, Op::Score);
    }

    #[test]
    fn each_box_folds_up_as_a_parallelogram_that_folds_flat_inside_the_card() {
        let c = PopUpCard {
            pops: vec![
                PopUp { kind: Pop::Box, width: 25.0, height: 30.0, depth: 20.0 },
                PopUp { kind: Pop::Box, width: 25.0, height: 15.0, depth: 35.0 },
                PopUp { kind: Pop::Box, width: 25.0, height: 20.0, depth: 20.0 },
            ],
            cover: false,
            ..PopUpCard::default()
        };
        let parts = make(&c).unwrap();
        let card = &parts[0];
        let (w, h) = c.size;
        let spine = h;
        let space = (w - 75.0) / 4.0;
        for (i, p) in c.pops.iter().enumerate() {
            let x = space + (25.0 + space) * i as f64 + 12.5;
            let (back, top, floor) = box_folds(card, x);
            // Up from the floor as tall as it stands, then back to the back as far as it's out:
            // opposite sides of the four the same, so it stays a parallelogram all the way shut.
            assert!(near(floor - top, spine - back, 1e-9) && near(top - back, floor - spine, 1e-9), "{back} {top} {floor}");
            assert!(near(spine - back, p.height, 1e-9) && near(floor - spine, p.depth, 1e-9));
            // Shut, its top lands as far from the fold as the box is tall and deep, inside the card.
            assert!(near(shut_reach(p), p.height + p.depth, 1e-9) && shut_reach(p) <= h - ROOM_MM);
            // The fold across the card doesn't go through the box.
            assert!(
                !segments(named(card, "Valley folds"))
                    .iter()
                    .any(|(a, b)| near(a.1, spine, 1e-9) && near(b.1, spine, 1e-9) && a.0.min(b.0) < x && a.0.max(b.0) > x)
            );
        }
        assert_eq!(pieces(card), 1);
    }

    #[test]
    fn a_v_fold_folds_flat_where_its_folds_meet() {
        let c = PopUpCard { pops: vec![PopUp { kind: Pop::V, width: 60.0, height: 20.0, depth: 0.0 }], cover: false, ..PopUpCard::default() };
        let card = &make(&c).unwrap()[0];
        assert_eq!(pieces(card), 1);
        let corners = creases(card);
        // Where the beak's folds meet the fold across, either side of the slit.
        assert_eq!(corners.len(), 2, "{corners:?}");
        for (p, mut list) in corners {
            // Maekawa: mountains and valleys differ by two.
            let m = list.iter().filter(|(_, m)| *m).count() as i64;
            let v = list.len() as i64 - m;
            assert_eq!((m - v).abs(), 2, "at {p:?}");
            // Kawasaki: every other angle round the point adds up to a straight line.
            list.sort_by(|a, b| a.0.total_cmp(&b.0));
            let n = list.len();
            let angle = |i: usize| (list[(i + 1) % n].0 - list[i].0).rem_euclid(2.0 * std::f64::consts::PI);
            let odd: f64 = (0..n).step_by(2).map(angle).sum();
            assert!(near(odd, std::f64::consts::PI, 1e-9), "at {p:?}: {odd}");
        }
        // Shut, the beak folds inside its own width and inside the card.
        let p = c.pops[0];
        let (a, s) = (p.width / 2.0, p.height);
        // The point of the beak, reflected over its fold from the slit's end.
        let (x, y) = (2.0 * a * s * s / (a * a + s * s), 2.0 * a * a * s / (a * a + s * s));
        assert!(x <= a && near(shut_reach(&p), y, 1e-9) && y <= c.size.1 - ROOM_MM);
        // Reaching past half its width, its beak would stick out past its sides.
        let wide = PopUpCard { pops: vec![PopUp { kind: Pop::V, width: 30.0, height: 20.0, depth: 0.0 }], ..c.clone() };
        assert!(make(&wide).unwrap_err().contains("half its width"));
    }

    #[test]
    fn pop_ups_too_big_for_the_card_are_turned_down() {
        let tall = PopUpCard { pops: vec![PopUp { kind: Pop::Box, width: 30.0, height: 60.0, depth: 50.0 }], ..PopUpCard::default() };
        assert!(make(&tall).unwrap_err().contains("past the card's edge"));
        let wide = PopUpCard { pops: vec![PopUp { width: 70.0, ..PopUp::new(Pop::Box) }; 2], ..PopUpCard::default() };
        assert!(make(&wide).unwrap_err().contains("too much for a card"));
        let many = PopUpCard { pops: vec![PopUp { width: 10.0, ..PopUp::new(Pop::Box) }; MOST_POPS + 1], ..PopUpCard::default() };
        assert!(make(&many).is_err());
        let tiny = PopUpCard { size: (30.0, 30.0), ..PopUpCard::default() };
        assert!(make(&tiny).is_err());
    }

    #[test]
    fn a_shape_stands_up_on_a_box_cut_free_above_it() {
        let heart = Shape { id: 7, ..Shape::new(Kind::Heart { w: 40.0, h: 36.0 }, (250.0, 40.0)) };
        let c = PopUpCard {
            pops: vec![PopUp { kind: Pop::Picture, width: 0.0, height: 60.0, depth: 30.0 }],
            cover: false,
            figure: Some(heart.clone()),
            ..PopUpCard::default()
        };
        let card = &make(&c).unwrap()[0];
        // The shape comes too, moved and sized, and hidden: its outline is cut into the card.
        let stood = card.iter().find(|s| s.id == 7).unwrap();
        assert!(stood.hidden);
        let sb = stood.bounds().unwrap();
        assert!(near(sb.h(), 60.0, 0.05) && near(sb.w(), 60.0 * 40.0 / 36.0, 0.5), "{sb:?}");
        let (w, h) = c.size;
        assert!(near(sb.center().0, w / 2.0, 0.05) && near(sb.y1, h + 30.0 - FOOT_MM, 0.05), "{sb:?}");
        // It stands on a box half as tall as it, as wide as it and a bit.
        let (back, top, floor) = box_folds(card, w / 2.0 - sb.w() / 2.0 - SIDE_MM / 2.0);
        assert!(near(h - back, 30.0, 1e-9) && near(floor - h, 30.0, 1e-9) && near(top, h, 1e-9));
        // Its outline is cut above the box's top, and nowhere below it...
        let cuts = named(card, "Pop-up cuts");
        let half = sb.w() / 2.0 + SIDE_MM;
        let side = |x: f64| near(x, w / 2.0 - half, 0.1) || near(x, w / 2.0 + half, 0.1);
        let outline: Vec<(Point, Point)> = segments(cuts).into_iter().filter(|(a, b)| !(near(a.0, b.0, 1e-9) && side(a.0))).collect();
        assert!(outline.len() > 10 && outline.iter().all(|(a, b)| a.1 <= top + 1e-6 && b.1 <= top + 1e-6));
        assert!(segments(cuts).iter().any(|(a, _)| near(a.1, sb.y0, 0.1)), "round its top");
        // ...and the box's top folds either side of it but not across it, so it stays up.
        let mountains = segments(named(card, "Mountain folds"));
        assert_eq!(mountains.len(), 2);
        let middle = across(&silhouette(stood), top);
        assert!(!middle.is_empty());
        for (a, b) in &mountains {
            assert!(middle.iter().all(|&(m0, m1)| a.0.max(b.0) <= m0 + 1e-6 || a.0.min(b.0) >= m1 - 1e-6), "{a:?} {b:?} {middle:?}");
        }
        assert_eq!(pieces(card), 1);
        // Cut right round, it would come out.
        let mut round = card.clone();
        round.iter_mut().filter(|s| s.id == 7).for_each(|s| s.hidden = false);
        assert_eq!(pieces(&round), 2);
        // Shut, it reaches no further than the card.
        assert!(shut_reach(&c.pops[0]) <= h - ROOM_MM);
    }

    #[test]
    fn a_picture_stands_up_on_its_box_and_comes_onto_the_card() {
        // A round picture, its background clear.
        let img = image::RgbaImage::from_fn(200, 200, |x, y| {
            let (dx, dy) = (f64::from(x) - 99.5, f64::from(y) - 99.5);
            if dx * dx + dy * dy < 90.0 * 90.0 { image::Rgba([200, 40, 40, 255]) } else { image::Rgba([0, 0, 0, 0]) }
        });
        let p = picture::Picture::from_bytes(picture::tests::png(&img, Some(127.0))).unwrap();
        let mut d = Design { material: Material { w: 304.8, h: 304.8 }, ..Design::default() };
        let pic = d.add(Shape { x: 250.0, y: 250.0, ..picture::shape(p, "Balloon") });
        let before = d.shapes.len();
        let c = PopUpCard {
            pops: vec![PopUp::new(Pop::Box), PopUp { kind: Pop::Picture, width: 0.0, height: 50.0, depth: 25.0 }],
            figure: d.get(pic).cloned(),
            ..PopUpCard::default()
        };
        let parts = make(&c).unwrap();
        assert_eq!(pieces(&parts[0]), 1);
        let ids = d.add_pop_up(parts, Some(pic));
        // Four shapes for the card and two for the cover are added; the picture is moved.
        assert_eq!(d.shapes.len(), before + 6);
        assert!(ids.contains(&pic));
        let shown = d.get(pic).unwrap();
        // What's left of it is 50 mm tall: the picture round it a little more.
        assert!(!shown.hidden && near(shown.size().1, 50.0 * 200.0 / 180.0, 0.6), "{:?}", shown.size());
        let card = d.shapes.iter().find(|s| s.name == "Pop-up card").unwrap();
        assert!(card.bounds().unwrap().contains_bounds(&shown.bounds().unwrap()));
        // The card behind the picture and its lines in front, grouped with it and attached,
        // the cuts and mountain folds a shade darker to show on it.
        let order: Vec<&str> = d.shapes.iter().take(5).map(|s| s.name.as_str()).collect();
        assert_eq!(order, ["Pop-up card", "Balloon", "Pop-up cuts", "Valley folds", "Mountain folds"]);
        let g = card.group;
        assert!(g.is_some() && d.shapes.iter().take(5).all(|s| s.group == g));
        assert!(d.shapes.iter().take(5).filter(|s| s.id != pic).all(|s| s.attach.is_some() && s.attach == card.attach));
        let dark = crate::design::render::fold_colour(card.colour);
        assert_eq!(d.shapes[2].colour, dark);
        assert_eq!(d.shapes[4].colour, dark);
        assert_eq!(d.shapes[3].colour, card.colour);
        // The cover is a group of its own.
        assert!(d.shapes[5].group.is_some() && d.shapes[5].group != g);
        // It all cuts: the cuts before the card's outline round them.
        let order: Vec<u64> = cut::plan(&d).iter().map(|p| p.shape).collect();
        let card_at = order.iter().position(|&id| id == card.id).unwrap();
        assert!(order.iter().position(|&id| id == d.shapes[2].id).unwrap() < card_at);
    }

    #[test]
    fn a_picture_needs_choosing_and_its_parts_need_holding() {
        let c = PopUpCard { pops: vec![PopUp::new(Pop::Picture)], ..PopUpCard::default() };
        assert!(make(&c).unwrap_err().contains("Select the picture"));
        let line = Shape::new(Kind::Line { length: 40.0 }, (50.0, 50.0));
        assert!(make(&PopUpCard { figure: Some(line), ..c.clone() }).unwrap_err().contains("nothing inside"));
        // Two dots one above the other: the top one would come loose.
        let dots = Shape::from_path(
            &[geom::ellipse(10.0, 10.0), geom::transform(&geom::ellipse(10.0, 10.0), &geom::Affine::translate(0.0, -30.0))].concat(),
            "Dots",
        );
        assert!(make(&PopUpCard { figure: Some(dots), ..c.clone() }).unwrap_err().contains("come loose"));
        let two = PopUpCard { pops: vec![PopUp::new(Pop::Picture); 2], figure: Some(Shape::new(Kind::Heart { w: 20.0, h: 20.0 }, (0.0, 0.0))), ..c };
        assert!(make(&two).unwrap_err().contains("Only one"));
    }
}
