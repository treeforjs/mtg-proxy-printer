//! Shadow boxes: a picture cut from layers of card stacked in a box, spacers between them, so
//! its parts stand at different depths. The picture is split by how dark it is into as many
//! levels as there are layers. The back layer is a whole sheet, and each layer in front of it
//! keeps only the parts at its level or nearer, so each is less of the one behind it and they
//! nest. Every layer has a frame round its edge to stack by, and a part that isn't joined to
//! the frame is joined to it by a thin bridge, so nothing falls out. Spacer frames as wide as
//! the layers' hold them apart. They're numbered from the back, in the order they stack.
//!
//! The work is done on a grid over the box, a quarter of a millimetre a pixel: card too thin
//! to cut is taken off each layer, specks and pinholes go, what's left loose is bridged to
//! the frame, and the holes left are traced into outlines as a picture is.

use super::geom::{Affine, El, Point};
use super::picture::{self, Trace};
use super::separation::distances;
use super::template::{self, GAP_MM};
use super::text::{Text, TextAlign};
use super::{Design, Kind, Op, Shape, render};

/// The fewest and most layers.
pub const FEWEST: usize = 2;
pub const MOST: usize = 8;
/// The most spacers between two layers.
pub const MOST_SPACERS: u32 = 3;
/// The narrowest a frame or a bridge can be, in millimetres.
pub const MIN_FRAME_MM: f64 = 3.0;
pub const MIN_BRIDGE_MM: f64 = 1.0;
/// The colour spacers are shown in: card, plain.
pub const SPACER_COLOUR: [u8; 3] = [0xD2, 0xC8, 0xB4];
/// Pixels to the millimetre on the grid, when there's room.
const PX_PER_MM: f64 = 4.0;
/// The most pixels across or down.
const MAX_PX: f64 = 1600.0;
/// Card thinner than this is taken off a layer: too thin to cut, or to hold.
const THINNEST_MM: f64 = 1.0;
/// Bits of card, and holes, smaller than this go.
const SPECK_MM2: f64 = 2.0;

/// Which parts of the picture come nearest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Nearest {
    #[default]
    Dark,
    Light,
}

impl Nearest {
    pub const ALL: [Nearest; 2] = [Nearest::Dark, Nearest::Light];

    pub fn label(self) -> &'static str {
        match self {
            Nearest::Dark => "Dark parts",
            Nearest::Light => "Light parts",
        }
    }
}

/// A shadow box's settings. Lengths in millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct ShadowBox {
    /// The inside of the box, across and down: each layer's size.
    pub size: (f64, f64),
    pub layers: usize,
    /// How wide the frame round each layer is, and each spacer.
    pub frame: f64,
    /// How many spacers between each two layers.
    pub spacers: u32,
    /// How wide a bridge joining a loose part to the rest is.
    pub bridge: f64,
    pub nearest: Nearest,
    /// Whether the pen writes each piece's number in its frame.
    pub numbers: bool,
    /// The picture it's made from: the one selected.
    pub picture: Option<Shape>,
}

impl Default for ShadowBox {
    fn default() -> Self {
        Self { size: (152.4, 152.4), layers: 4, frame: 10.0, spacers: 1, bridge: 2.0, nearest: Nearest::Dark, numbers: false, picture: None }
    }
}

/// One piece of a shadow box: a layer (the first is the back), or a spacer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Layer(usize),
    Spacer,
}

impl ShadowBox {
    /// The pieces, from the back, in the order they stack.
    pub fn pieces(&self) -> Vec<Piece> {
        let n = self.layers.clamp(FEWEST, MOST);
        let mut out = Vec::new();
        for k in 0..n {
            if k > 0 {
                out.extend((0..self.spacers.min(MOST_SPACERS)).map(|_| Piece::Spacer));
            }
            out.push(Piece::Layer(k));
        }
        out
    }

    fn check(&self) -> Result<(), String> {
        let (w, h) = self.size;
        if !(FEWEST..=MOST).contains(&self.layers) {
            return Err(format!("A shadow box has {FEWEST} to {MOST} layers."));
        }
        if self.frame.is_nan() || self.frame < MIN_FRAME_MM {
            return Err(format!("The frame needs to be at least {MIN_FRAME_MM} mm wide."));
        }
        if !(w >= 2.0 * self.frame + 10.0 && h >= 2.0 * self.frame + 10.0) {
            return Err("The box needs to be bigger than its frame, with at least 10 mm inside it each way.".into());
        }
        if !(self.bridge >= MIN_BRIDGE_MM && self.bridge <= self.frame) {
            return Err(format!("A bridge needs to be at least {MIN_BRIDGE_MM} mm wide, and no wider than the frame."));
        }
        Ok(())
    }
}

/// What the layers are on the grid: whether each pixel is card, a layer at a time from the
/// back, and the colour each layer shows where it isn't covered.
struct Layers {
    w: usize,
    h: usize,
    card: Vec<Vec<bool>>,
    colours: Vec<[u8; 3]>,
}

/// The neighbours of pixel `i` across and down, on a grid `w` × `h`.
fn beside(i: usize, w: usize, h: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (i % w, i / w);
    [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), (y > 0).then(|| i - w), (y + 1 < h).then_some(i + w)].into_iter().flatten()
}

/// The pieces the pixels that are `on` make, joined across and down: a number for each
/// pixel's piece (usize::MAX for those that aren't on), and how big each piece is.
fn label(on: &[bool], w: usize, h: usize) -> (Vec<usize>, Vec<usize>) {
    let mut labels = vec![usize::MAX; on.len()];
    let mut sizes = Vec::new();
    for start in 0..on.len() {
        if !on.get(start).copied().unwrap_or(false) || labels.get(start) != Some(&usize::MAX) {
            continue;
        }
        let k = sizes.len();
        let mut size = 0;
        let mut todo = vec![start];
        if let Some(l) = labels.get_mut(start) {
            *l = k;
        }
        while let Some(i) = todo.pop() {
            size += 1;
            for j in beside(i, w, h) {
                if on.get(j).copied().unwrap_or(false) && labels.get(j) == Some(&usize::MAX) {
                    if let Some(l) = labels.get_mut(j) {
                        *l = k;
                    }
                    todo.push(j);
                }
            }
        }
        sizes.push(size);
    }
    (labels, sizes)
}

/// The card with anything thinner than `r` pixels each side of a line taken off: shrunk by
/// `r`, then grown back by as much.
fn open(card: &[bool], w: usize, h: usize, r: f64) -> Vec<bool> {
    let gaps: Vec<bool> = card.iter().map(|c| !c).collect();
    let shrunk: Vec<bool> = distances(&gaps, w, h).iter().map(|&d| d > r * r).collect();
    distances(&shrunk, w, h).iter().map(|&d| d <= r * r).collect()
}

/// Loose bits of card smaller than `speck` pixels left out, and holes smaller than it
/// filled. The frame's piece is never loose.
fn despeck(card: &mut [bool], w: usize, h: usize, frame: usize, speck: usize) {
    let (labels, sizes) = label(card, w, h);
    let main = labels.get(frame).copied();
    for (c, l) in card.iter_mut().zip(&labels) {
        if *c && Some(*l) != main && sizes.get(*l).is_some_and(|&s| s < speck) {
            *c = false;
        }
    }
    let gaps: Vec<bool> = card.iter().map(|c| !c).collect();
    let (labels, sizes) = label(&gaps, w, h);
    for (c, l) in card.iter_mut().zip(&labels) {
        if !*c && sizes.get(*l).is_some_and(|&s| s < speck) {
            *c = true;
        }
    }
}

/// Card along the line from pixel `a` to pixel `b`, `width` pixels wide.
fn bar(card: &mut [bool], w: usize, h: usize, a: usize, b: usize, width: f64) {
    let (ax, ay) = ((a % w) as f64, (a / w) as f64);
    let (bx, by) = ((b % w) as f64, (b / w) as f64);
    let r = width / 2.0;
    let (x0, x1) = ((ax.min(bx) - r).floor().max(0.0) as usize, ((ax.max(bx) + r).ceil() as usize).min(w.saturating_sub(1)));
    let (y0, y1) = ((ay.min(by) - r).floor().max(0.0) as usize, ((ay.max(by) + r).ceil() as usize).min(h.saturating_sub(1)));
    let (dx, dy) = (bx - ax, by - ay);
    let len2 = dx * dx + dy * dy;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (px, py) = (x as f64 - ax, y as f64 - ay);
            let t = if len2 > 0.0 { ((px * dx + py * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
            let (ex, ey) = (px - t * dx, py - t * dy);
            if ex * ex + ey * ey <= r * r
                && let Some(c) = card.get_mut(y * w + x)
            {
                *c = true;
            }
        }
    }
}

/// Every loose part of the card joined to the frame's piece by a bridge `width` pixels wide:
/// a straight one, from the part's pixel nearest to the frame's piece (going out from it a
/// pixel at a time) to the pixel of it that's nearest.
fn bridge(card: &mut [bool], w: usize, h: usize, frame: usize, width: f64) {
    let (labels, sizes) = label(card, w, h);
    let Some(main) = labels.get(frame).copied() else { return };
    if sizes.len() < 2 {
        return;
    }
    // Out from the frame's piece, each pixel reached from the pixel of it it's nearest.
    let mut from = vec![usize::MAX; card.len()];
    let mut queue = std::collections::VecDeque::new();
    for (i, l) in labels.iter().enumerate() {
        if *l == main {
            if let Some(f) = from.get_mut(i) {
                *f = i;
            }
            queue.push_back(i);
        }
    }
    let mut bridged = vec![false; sizes.len()];
    let mut bridges = Vec::new();
    while let Some(i) = queue.pop_front() {
        let source = from.get(i).copied().unwrap_or(i);
        for j in beside(i, w, h) {
            if from.get(j) != Some(&usize::MAX) {
                continue;
            }
            if let Some(f) = from.get_mut(j) {
                *f = source;
            }
            if let Some(&l) = labels.get(j)
                && l != usize::MAX
                && l != main
                && !bridged.get(l).copied().unwrap_or(true)
            {
                if let Some(b) = bridged.get_mut(l) {
                    *b = true;
                }
                bridges.push((j, source));
            }
            queue.push_back(j);
        }
    }
    for (a, b) in bridges {
        bar(card, w, h, a, b, width);
    }
}

/// No two pixels of card touching only at a corner, with the two beside them both gaps: one
/// of those is made card. Then card is joined only where it's joined across or down, and
/// traced the same way.
fn unpinch(card: &mut [bool], w: usize, h: usize) {
    loop {
        let mut changed = false;
        for y in 0..h.saturating_sub(1) {
            for x in 0..w.saturating_sub(1) {
                let i = y * w + x;
                let at = |k: usize| card.get(k).copied().unwrap_or(false);
                let (a, b, c, d) = (at(i), at(i + 1), at(i + w), at(i + w + 1));
                let gap = if a && d && !b && !c {
                    Some(i + 1)
                } else if b && c && !a && !d {
                    Some(i)
                } else {
                    None
                };
                if let Some(g) = gap.and_then(|g| card.get_mut(g)) {
                    *g = true;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

/// Where the picture's lightnesses (0 to 1) divide into `n` tones: the `n - 1` lightnesses
/// between them, darkest first. The tones are found as k-means finds them, over a histogram:
/// `n` evenly spaced from the darkest to the lightest to start with, then each moved to the
/// middle of the lightnesses nearer to it than to the others, until they settle. When the
/// picture has fewer tones than that, some are the same.
fn tones(light: impl Iterator<Item = f64>, n: usize) -> Vec<f64> {
    const BINS: usize = 256;
    let mut hist = [0usize; BINS];
    for l in light {
        if let Some(h) = hist.get_mut(((l.clamp(0.0, 1.0) * (BINS - 1) as f64).round()) as usize) {
            *h += 1;
        }
    }
    let value = |b: usize| b as f64 / (BINS - 1) as f64;
    let lo = hist.iter().position(|&c| c > 0).map_or(0.0, value);
    let hi = hist.iter().rposition(|&c| c > 0).map_or(1.0, value);
    let mut centres: Vec<f64> = (0..n).map(|i| lo + (hi - lo) * (i as f64 + 0.5) / n as f64).collect();
    for _ in 0..50 {
        let mut sums = vec![(0.0, 0usize); n];
        for (b, &c) in hist.iter().enumerate() {
            let v = value(b);
            let near = (0..n).min_by(|&i, &j| {
                let d = |k: usize| centres.get(k).map_or(f64::INFINITY, |m| (m - v).abs());
                d(i).total_cmp(&d(j))
            });
            if let Some(sum) = near.and_then(|k| sums.get_mut(k)) {
                sum.0 += v * c as f64;
                sum.1 += c;
            }
        }
        let mut moved: Vec<f64> = centres.iter().zip(&sums).map(|(&m, &(sum, count))| if count > 0 { sum / count as f64 } else { m }).collect();
        // A tone nothing's nearest goes to the lightness furthest from the tone it's nearest,
        // to split that one.
        for k in (0..n).filter(|&k| sums.get(k).is_some_and(|s| s.1 == 0)) {
            let gap = |b: usize| moved.iter().map(|m| (m - value(b)).abs()).fold(f64::INFINITY, f64::min);
            let far = (0..BINS).filter(|&b| hist.get(b).is_some_and(|&c| c > 0)).max_by(|&a, &b| gap(a).total_cmp(&gap(b)));
            if let Some(b) = far.filter(|&b| gap(b) > 1e-9)
                && let Some(m) = moved.get_mut(k)
            {
                *m = value(b);
            }
        }
        let settled = moved.iter().zip(&centres).all(|(a, b)| (a - b).abs() < 1e-9);
        centres = moved;
        if settled {
            break;
        }
    }
    centres.sort_by(f64::total_cmp);
    centres.windows(2).map(|w| w.iter().sum::<f64>() / 2.0).collect()
}

/// The layers worked out on the grid.
fn layers(s: &ShadowBox) -> Result<Layers, String> {
    s.check()?;
    let pic = s.picture.as_ref().ok_or("Select the picture to make a shadow box of.")?;
    let Kind::Image(p) = &pic.kind else { return Err("Select the picture to make a shadow box of.".into()) };
    let img = p.small().ok_or("This picture can't be read.")?;
    let removed = p.small_removed(&img);
    let (bw, bh) = s.size;
    let scale = PX_PER_MM.min(MAX_PX / bw.max(bh));
    let (w, h) = (((bw * scale).round() as usize).max(4), ((bh * scale).round() as usize).max(4));
    let (sx, sy) = (bw / w as f64, bh / h as f64);
    let n = s.layers;

    // The picture as it shows, turned and stretched, covering the opening in the frame.
    let shown = Affine::scale(pic.sx, pic.sy).then(&Affine::rotate(pic.rotation));
    let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].map(|(u, v)| shown.apply((u * p.w, v * p.h)));
    let span = |f: fn(&Point) -> f64| corners.iter().map(f).fold(f64::NEG_INFINITY, f64::max) - corners.iter().map(f).fold(f64::INFINITY, f64::min);
    let (ow, oh) = (bw - 2.0 * s.frame, bh - 2.0 * s.frame);
    let fit = (ow / span(|c| c.0)).max(oh / span(|c| c.1));
    let back = shown.invert().ok_or("The picture is squashed flat.")?;
    let (iw, ih) = img.dimensions();
    let inside = |x: usize, y: usize| {
        let (mx, my) = ((x as f64 + 0.5) * sx, (y as f64 + 0.5) * sy);
        mx > s.frame && mx < bw - s.frame && my > s.frame && my < bh - s.frame
    };
    // How light each pixel of the opening is, 0 to 1, or None where the background's taken out.
    let light: Vec<Option<(f64, [u8; 3])>> = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            if !inside(x, y) {
                return None;
            }
            let (u, v) = back.apply((((x as f64 + 0.5) * sx - bw / 2.0) / fit, ((y as f64 + 0.5) * sy - bh / 2.0) / fit));
            let px = (((u / p.w + 0.5) * f64::from(iw)).floor().max(0.0) as u32).min(iw.saturating_sub(1));
            let py = (((v / p.h + 0.5) * f64::from(ih)).floor().max(0.0) as u32).min(ih.saturating_sub(1));
            let k = (py * iw + px) as usize;
            let [r, g, b, a] = img.get_pixel_checked(px, py)?.0;
            if removed.get(k).copied().unwrap_or(false) || a == 0 {
                return None;
            }
            let alpha = f64::from(a) / 255.0;
            let over = |c: u8| f64::from(c) * alpha + 255.0 * (1.0 - alpha);
            let rgb = [over(r), over(g), over(b)];
            Some(((0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2]) / 255.0, rgb.map(|c| c.round() as u8)))
        })
        .collect();
    if light.iter().all(Option::is_none) {
        return Err("There's nothing left of the picture with its background taken out.".into());
    }
    // Each pixel's level, 0 at the back to n - 1 at the front, its darkest or its lightest
    // nearest. The background taken out is at the back.
    let groups = tones(light.iter().flatten().map(|(l, _)| *l), n);
    let level: Vec<usize> = light
        .iter()
        .map(|l| match l {
            None => 0,
            Some((l, _)) => {
                let lighter = groups.iter().filter(|&&m| *l > m).count();
                if s.nearest == Nearest::Dark { n - 1 - lighter } else { lighter }
            }
        })
        .collect();
    // The colour each layer shows: the picture's, on average, where it's the layer in front.
    let mut sums = vec![([0.0f64; 3], 0usize); n];
    for (l, k) in light.iter().zip(&level) {
        if let (Some((_, c)), Some(sum)) = (l, sums.get_mut(*k)) {
            for (s, v) in sum.0.iter_mut().zip(c) {
                *s += f64::from(*v);
            }
            sum.1 += 1;
        }
    }
    let colours = sums
        .iter()
        .enumerate()
        .map(|(k, (sum, count))| match *count {
            0 => [(230.0 - 160.0 * k as f64 / (n - 1).max(1) as f64) as u8; 3],
            c => sum.map(|v| (v / c as f64).round() as u8),
        })
        .collect();

    // From the front back, each layer its own parts and everything in front of it.
    let frame: Vec<bool> = (0..w * h).map(|i| !inside(i % w, i / w)).collect();
    let corner = 0;
    let speck = (SPECK_MM2 * scale * scale).ceil() as usize;
    let mut ahead = frame.clone();
    let mut card = vec![Vec::new(); n];
    for k in (0..n).rev() {
        let own: Vec<bool> = level.iter().zip(&frame).map(|(&l, &f)| f || l >= k).collect();
        let mut c: Vec<bool> = open(&own, w, h, THINNEST_MM / 2.0 * scale).iter().zip(&ahead).map(|(&o, &a)| o || a).collect();
        despeck(&mut c, w, h, corner, speck);
        bridge(&mut c, w, h, corner, s.bridge * scale);
        unpinch(&mut c, w, h);
        ahead.clone_from(&c);
        if let Some(slot) = card.get_mut(k) {
            *slot = c;
        }
    }
    Ok(Layers { w, h, card, colours })
}

/// The holes in a layer, traced: outlines in millimetres from the middle of the box.
fn holes(card: &[bool], (w, h): (usize, usize), size: (f64, f64)) -> Vec<El> {
    let field: Vec<f32> = card.iter().map(|&c| if c { -0.5 } else { 0.5 }).collect();
    let t = Trace { detail: 80.0, smoothing: 40.0, ..Trace::default() };
    let px = size.0 / w as f64;
    let speck = SPECK_MM2 / (px * px);
    picture::outlines(&field, (w as u32, h as u32), &t, size, speck).d
}

/// A rectangle's outline from (x0, y0) to (x1, y1).
fn rect((x0, y0): Point, (x1, y1): Point) -> Vec<El> {
    vec![El::Move((x0, y0)), El::Line((x1, y0)), El::Line((x1, y1)), El::Line((x0, y1)), El::Close]
}

/// The piece's number for the pen to write in the top of its frame, at the top-left of a
/// piece whose top-left corner is the origin.
fn number(n: usize, frame: f64) -> Option<Shape> {
    let tall = (frame * 0.6).min(6.0);
    let text = Text { font: super::dice::PEN_FONT.to_owned(), align: TextAlign::Centre, size: 10.0, ..Text::new(&n.to_string()) };
    let (tw, th) = text.laid().size;
    if th <= 0.0 {
        return None;
    }
    let size = 10.0 * tall / th;
    let at = (frame * 0.3 + tw * size / 10.0 / 2.0, frame / 2.0);
    let strokes = Shape::new(Kind::Text(Text { size, ..text }), at).world();
    (!strokes.is_empty()).then(|| Shape { op: Op::Draw, ..Shape::from_path(&strokes, &format!("Number {n}")) })
}

/// The shadow box made: each piece a part, the layers in their colours and the spacers
/// plain, from the back, in rows as wide as `material_w` takes. Each is named with its number
/// from the back, which the pen writes in its frame when asked to.
pub fn make(s: &ShadowBox, material_w: f64) -> Result<Vec<Vec<Shape>>, String> {
    let made = layers(s)?;
    let (bw, bh) = s.size;
    let f = s.frame;
    let across = (((material_w + GAP_MM) / (bw + GAP_MM)).floor() as usize).max(1);
    let n = s.layers;
    let mut parts = Vec::new();
    for (i, piece) in s.pieces().into_iter().enumerate() {
        let at = ((i % across) as f64 * (bw + GAP_MM), (i / across) as f64 * (bh + GAP_MM));
        let (d, name, colour) = match piece {
            Piece::Layer(k) => {
                let card = made.card.get(k).map_or(&[][..], Vec::as_slice);
                let mut d = rect((0.0, 0.0), (bw, bh));
                d.extend(super::geom::transform(&holes(card, (made.w, made.h), s.size), &Affine::translate(bw / 2.0, bh / 2.0)));
                let colour = made.colours.get(k).copied().unwrap_or(SPACER_COLOUR);
                let place = match k {
                    0 => "back layer".to_owned(),
                    k if k + 1 == n => "front layer".to_owned(),
                    k => format!("layer {}", k + 1),
                };
                (d, format!("{}. {}, {}", i + 1, place, super::separation::colour_name(colour)), colour)
            }
            Piece::Spacer => {
                let mut d = rect((0.0, 0.0), (bw, bh));
                d.extend(rect((f, f), (bw - f, bh - f)));
                (d, format!("{}. Spacer", i + 1), SPACER_COLOUR)
            }
        };
        let mut part = vec![Shape { colour, ..Shape::from_path(&super::geom::transform(&d, &Affine::translate(at.0, at.1)), &name) }];
        if s.numbers
            && let Some(num) = number(i + 1, f)
        {
            part.push(Shape { x: num.x + at.0, y: num.y + at.1, colour: render::fold_colour(colour), ..num });
        }
        parts.push(part);
    }
    Ok(parts)
}

impl Design {
    /// Add a shadow box's pieces in the middle of the material (from its top-left corner when
    /// they're bigger), each in its own colour and grouped with its number, if it has one.
    /// The picture they're made from, `picture`, is hidden, so it doesn't print, but stays to
    /// make them again from. Returns the pieces' ids.
    pub fn add_shadow_box(&mut self, parts: Vec<Vec<Shape>>, picture: Option<u64>) -> Vec<u64> {
        let Some(b) = template::bounds(&parts) else { return Vec::new() };
        let (mx, my) = self.middle();
        let dx = if b.w() <= self.material.w { mx - b.center().0 } else { -b.x0 };
        let dy = if b.h() <= self.material.h { my - b.center().1 } else { -b.y0 };
        let mut out = Vec::new();
        for part in parts {
            let mut ids = Vec::new();
            for s in part {
                let colour = s.colour;
                let id = self.add(Shape { x: s.x + dx, y: s.y + dy, ..s });
                if let Some(s) = self.get_mut(id) {
                    s.colour = colour;
                }
                ids.push(id);
            }
            if ids.len() > 1 {
                self.group(&ids);
            }
            out.extend(ids);
        }
        if let Some(p) = picture.and_then(|id| self.get_mut(id)) {
            p.hidden = true;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::boolean;
    use crate::design::geom;
    use crate::design::{Material, cut};

    const WHITE: [u8; 4] = [255, 255, 255, 255];
    const GREY: [u8; 4] = [128, 128, 128, 255];
    const BLACK: [u8; 4] = [0, 0, 0, 255];

    /// A target 40 mm across at five pixels to the millimetre, on white: a grey ring, and a
    /// black dot in the middle of it with white between, so neither touches the edge.
    fn target() -> Shape {
        let img = image::RgbaImage::from_fn(200, 200, |x, y| {
            let r = (f64::from(x) - 99.5).hypot(f64::from(y) - 99.5);
            image::Rgba(if r < 25.0 {
                BLACK
            } else if (45.0..75.0).contains(&r) {
                GREY
            } else {
                WHITE
            })
        });
        let p = picture::Picture::from_bytes(picture::tests::png(&img, Some(127.0))).unwrap();
        Shape { id: 3, x: 100.0, y: 100.0, ..picture::shape(p, "Target") }
    }

    fn settings() -> ShadowBox {
        ShadowBox { size: (60.0, 60.0), layers: 3, frame: 5.0, picture: Some(target()), ..ShadowBox::default() }
    }

    fn layer_shapes(parts: &[Vec<Shape>]) -> Vec<&Shape> {
        parts.iter().map(|p| &p[0]).filter(|s| s.name.contains("layer")).collect()
    }

    #[test]
    fn each_layer_is_one_piece_with_its_frame() {
        let s = settings();
        let parts = make(&s, 304.8).unwrap();
        let shapes = layer_shapes(&parts);
        assert_eq!(shapes.len(), 3);
        for l in &shapes {
            // Nothing comes loose: the dot and the ring are bridged to the frame.
            assert_eq!(template::loose_pieces(l), 0, "{}", l.name);
            let b = l.bounds().unwrap();
            assert!((b.w() - 60.0).abs() < 1e-6 && (b.h() - 60.0).abs() < 1e-6, "{b:?}");
            // The frame is whole all round.
            let polys = l.polys();
            for t in 0..40 {
                let along = 1.0 + 58.0 * f64::from(t) / 39.0;
                for p in [(along, 2.5), (along, 57.5), (2.5, along), (57.5, along)] {
                    assert!(geom::inside(&polys, (b.x0 + p.0, b.y0 + p.1)), "{} at {p:?}", l.name);
                }
            }
        }
        // The back is whole; the middle keeps the ring and the dot; the front only the dot.
        // The picture covers the opening, 50 mm, so the dot is 6.25 mm round, the white
        // round it reaches to 11.25 mm, and the ring to 18.75 mm. A bridge may cross the white
        // and the ring, so it's most of the way round that counts.
        let card = |k: usize, r: f64| -> usize {
            let b = shapes[k].bounds().unwrap();
            let polys = shapes[k].polys();
            (0..36)
                .filter(|&i| {
                    let a = f64::from(i) * 10.0_f64.to_radians();
                    geom::inside(&polys, (b.x0 + 30.0 + r * a.cos(), b.y0 + 30.0 + r * a.sin()))
                })
                .count()
        };
        assert_eq!(shapes[0].polys().len(), 1, "the back has no holes");
        let (dot, gap, ring) = (3.0, 8.75, 15.0);
        assert_eq!((card(0, dot), card(0, gap), card(0, ring)), (36, 36, 36));
        assert!(card(1, dot) == 36 && card(1, gap) <= 3 && card(1, ring) == 36);
        assert!(card(2, dot) == 36 && card(2, gap) <= 3 && card(2, ring) <= 3);
        // On the grid, the front layer is one piece only because the dot is bridged: without
        // the bridge it's two.
        let raw = layers(&s).unwrap();
        let (_, sizes) = label(&raw.card[2], raw.w, raw.h);
        assert_eq!(sizes.len(), 1);
        let ahead = raw.card[2].clone();
        let dot_only: Vec<bool> = (0..raw.w * raw.h)
            .map(|i| {
                let (x, y) = ((i % raw.w) as f64 / 4.0 - 30.0, (i / raw.w) as f64 / 4.0 - 30.0);
                ahead[i] && (x.hypot(y) < 7.0 || x.abs() > 25.0 || y.abs() > 25.0)
            })
            .collect();
        assert_eq!(label(&dot_only, raw.w, raw.h).1.len(), 2);
    }

    #[test]
    fn the_layers_nest_from_the_back() {
        let s = ShadowBox { layers: 4, ..settings() };
        let raw = layers(&s).unwrap();
        for k in 1..4 {
            assert!(raw.card[k].iter().zip(&raw.card[k - 1]).all(|(&front, &back)| !front || back), "layer {k}");
        }
        let count = |k: usize| raw.card[k].iter().filter(|&&c| c).count();
        assert!(count(3) < count(1) && count(1) < count(0));
        // Traced, each is inside the one behind it, but for a hair where their outlines follow
        // the same pixels.
        let parts = make(&s, 304.8).unwrap();
        let areas: Vec<boolean::Area> = layer_shapes(&parts)
            .iter()
            .map(|l| {
                let b = l.bounds().unwrap();
                boolean::area(&Shape { x: l.x - b.x0, y: l.y - b.y0, ..(*l).clone() })
            })
            .collect();
        for k in 1..areas.len() {
            let over = boolean::size(&boolean::difference(&areas[k], &areas[k - 1]));
            assert!(over < 3.0, "layer {k} reaches {over} mm² past the one behind");
            assert!(boolean::size(&areas[k]) <= boolean::size(&areas[k - 1]) + 3.0);
        }
    }

    #[test]
    fn spacers_go_between_the_layers_numbered_from_the_back() {
        let s = ShadowBox { spacers: 2, numbers: true, ..settings() };
        let parts = make(&s, 200.0).unwrap();
        let names: Vec<&str> = parts.iter().map(|p| p[0].name.as_str()).collect();
        assert_eq!(names.len(), 3 + 2 * 2);
        assert!(names[0].starts_with("1. back layer, "), "{names:?}");
        assert_eq!(&names[1..3], ["2. Spacer", "3. Spacer"]);
        assert!(names[3].starts_with("4. layer 2, "));
        assert!(names[6].starts_with("7. front layer, "));
        for (i, part) in parts.iter().enumerate() {
            let piece = part[0].bounds().unwrap();
            // Each piece the size of the box, in rows across 200 mm: three to a row.
            assert!((piece.w() - 60.0).abs() < 1e-6 && (piece.h() - 60.0).abs() < 1e-6);
            assert!((piece.x0 - (i % 3) as f64 * 70.0).abs() < 1e-6 && (piece.y0 - (i / 3) as f64 * 70.0).abs() < 1e-6);
            // Its number drawn with the pen, in the top of its frame.
            let num = &part[1];
            assert_eq!((num.op, num.name.as_str()), (Op::Draw, format!("Number {}", i + 1).as_str()));
            let nb = num.bounds().unwrap();
            assert!(nb.x0 > piece.x0 && nb.y0 > piece.y0 && nb.y1 < piece.y0 + 5.0, "{nb:?} {piece:?}");
        }
        // A spacer is a frame, as wide as the layers'.
        let spacer = &parts[1][0];
        assert_eq!(spacer.colour, SPACER_COLOUR);
        let area = boolean::size(&boolean::area(spacer));
        assert!((area - (60.0 * 60.0 - 50.0 * 50.0)).abs() < 1e-6, "{area}");
    }

    #[test]
    fn light_parts_can_come_nearest_instead() {
        let s = ShadowBox { nearest: Nearest::Light, ..settings() };
        let parts = make(&s, 304.8).unwrap();
        let front = layer_shapes(&parts)[2];
        let (b, polys) = (front.bounds().unwrap(), front.polys());
        let at = |p: Point| geom::inside(&polys, (b.x0 + p.0, b.y0 + p.1));
        assert!(!at((30.0, 30.0)) && !at((40.6, 40.6)) && at((46.0, 46.0)), "the white, not the dot or the ring");
        assert_eq!(template::loose_pieces(front), 0);
    }

    #[test]
    fn a_picture_and_sizes_that_work_are_needed() {
        assert!(make(&ShadowBox::default(), 304.8).unwrap_err().contains("Select the picture"));
        let heart = Shape::new(Kind::Heart { w: 20.0, h: 20.0 }, (0.0, 0.0));
        assert!(make(&ShadowBox { picture: Some(heart), ..settings() }, 304.8).is_err());
        assert!(make(&ShadowBox { frame: 30.0, ..settings() }, 304.8).unwrap_err().contains("bigger than its frame"));
        assert!(make(&ShadowBox { layers: 9, ..settings() }, 304.8).is_err());
        assert!(make(&ShadowBox { bridge: 0.5, ..settings() }, 304.8).is_err());
    }

    #[test]
    fn adding_it_hides_the_picture_and_keeps_each_piece_s_colour() {
        let mut d = Design { material: Material { w: 304.8, h: 304.8 }, ..Design::default() };
        let pic = d.add(target());
        let s = ShadowBox { picture: d.get(pic).cloned(), numbers: true, ..settings() };
        let parts = make(&s, d.material.w).unwrap();
        let colours: Vec<[u8; 3]> = parts.iter().map(|p| p[0].colour).collect();
        let ids = d.add_shadow_box(parts, Some(pic));
        assert!(d.get(pic).unwrap().hidden);
        let pieces: Vec<&Shape> = d.shapes.iter().filter(|s| ids.contains(&s.id) && s.op == Op::Cut).collect();
        assert_eq!(pieces.iter().map(|s| s.colour).collect::<Vec<_>>(), colours);
        // The layers go from light at the back to dark at the front, as the picture is.
        let luma = |c: [u8; 3]| u32::from(c[0]) + u32::from(c[1]) + u32::from(c[2]);
        let layer_colours: Vec<u32> = pieces.iter().filter(|s| s.name.contains("layer")).map(|s| luma(s.colour)).collect();
        assert!(layer_colours.windows(2).all(|w| w[0] > w[1]), "{layer_colours:?}");
        // Each piece is grouped with its number, and is a piece of its own to cut.
        assert!(pieces.iter().all(|s| s.group.is_some()));
        assert_eq!(pieces.iter().map(|s| s.group).collect::<std::collections::HashSet<_>>().len(), pieces.len());
        assert!(!cut::pieces(&d).is_empty());
    }
}
