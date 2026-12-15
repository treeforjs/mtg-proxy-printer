//! A deck box that prints: the deck's name in a bold face and a card's art on its front,
//! the name on its spine or its top too if asked, and the whole of it in a colour that
//! prints past its outline by the design's bleed. It's cut round its outline and its folds
//! scored just as the plain one is (see [`games::deck_box`]); the outside is what prints, so
//! it folds with the print outwards. It goes on the page the design prints, turned a quarter
//! if it only fits that way. A tuck box too big for the page comes in two pieces, the front
//! and the back, glued together at the side; a box with a lid has its lid on a page of its
//! own when the two don't fit on one.

use std::path::{Path, PathBuf};

use image::RgbaImage;

use super::games::{self, Deck, DeckStyle, PRINTED_GAP_MM, Pages, Sheet};
use super::geom::{self, Bounds, Point};
use super::picture::Picture;
use super::template::{self, TuckNet};
use super::{Kind, Shape};
use crate::images;

/// Where else the name goes, besides the front.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NameAlso {
    #[default]
    Nowhere,
    /// Along the side, reading down it.
    Spine,
    /// On the flap that closes the top of a tuck box, to read from the front.
    Top,
}

impl NameAlso {
    pub const ALL: [NameAlso; 3] = [NameAlso::Nowhere, NameAlso::Spine, NameAlso::Top];

    pub fn label(self) -> &'static str {
        match self {
            NameAlso::Nowhere => "Front only",
            NameAlso::Spine => "Spine too",
            NameAlso::Top => "Top too",
        }
    }

    /// The places a box of this style has: a box with a lid has no top flap, its lid being
    /// its front.
    pub fn of(style: DeckStyle) -> &'static [NameAlso] {
        match style {
            DeckStyle::Tuck => &Self::ALL,
            DeckStyle::Lid => &[NameAlso::Nowhere, NameAlso::Spine],
        }
    }
}

/// Which part of a card's picture goes on the box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Crop {
    /// The art box of the card's frame.
    #[default]
    Art,
    /// The card from its top down to the bottom of the art, its name and all.
    Top,
}

impl Crop {
    pub const ALL: [Crop; 2] = [Crop::Art, Crop::Top];

    pub fn label(self) -> &'static str {
        match self {
            Crop::Art => "The art",
            Crop::Top => "The top of the card",
        }
    }

    /// The part of a card `w` × `h` it takes, in millimetres from the card's top-left corner.
    pub fn rect(self, (w, h): (f64, f64)) -> Bounds {
        let (x0, y0, x1, y1) = crate::texture::art_box(w, h);
        match self {
            Crop::Art => Bounds::new(x0, y0, x1, y1),
            Crop::Top => Bounds::new(0.0, 0.0, w, y1),
        }
    }
}

/// A card's art, taken from its picture for the front of a deck box.
#[derive(Clone, Debug, PartialEq)]
pub struct CardArt {
    /// The card it's from, and its picture file.
    pub name: String,
    pub path: PathBuf,
    pub crop: Crop,
    /// The part of the picture the crop takes, as big as it is on the card.
    pub picture: Picture,
}

impl CardArt {
    /// The art of a card `card` big (in millimetres), from its picture file: the part `crop`
    /// takes, allowing for the bleed some pictures have round the card.
    pub fn read(name: &str, path: &Path, crop: Crop, card: (f64, f64)) -> Result<CardArt, String> {
        let img = images::load(path).map_err(|e| e.to_string())?;
        Ok(CardArt { name: name.to_owned(), path: path.to_owned(), crop, picture: cropped(&img, crop, card)? })
    }
}

/// The part of a card's picture `crop` takes, as a picture as big as that part of the card.
fn cropped(img: &RgbaImage, crop: Crop, card: (f64, f64)) -> Result<Picture, String> {
    let (pw, ph) = img.dimensions();
    let bleed = if images::has_source_bleed(pw, ph, card.0, card.1) { images::SOURCE_BLEED_MM } else { 0.0 };
    let (sx, sy) = (f64::from(pw) / (card.0 + 2.0 * bleed), f64::from(ph) / (card.1 + 2.0 * bleed));
    let r = crop.rect(card);
    let px = |mm: f64, per_mm: f64, most: u32| ((mm + bleed) * per_mm).round().clamp(0.0, f64::from(most)) as u32;
    let (x0, y0, x1, y1) = (px(r.x0, sx, pw), px(r.y0, sy, ph), px(r.x1, sx, pw), px(r.y1, sy, ph));
    if x1 <= x0 || y1 <= y0 {
        return Err("This card's picture is too small to take its art from.".into());
    }
    // The corners a card's picture leaves see-through, filled in, so they print.
    let filled = images::fill_transparent_corners(img);
    let part = image::imageops::crop_imm(&filled, x0, y0, x1 - x0, y1 - y0).to_image();
    let mut picture = Picture::from_bytes(images::encode_jpeg(&part).map_err(|e| e.to_string())?)?;
    (picture.w, picture.h) = (r.w(), r.h());
    Ok(picture)
}

/// A card project's cards to take the art from: each card of the deck once, with its
/// picture, in the deck's order; not tokens, nor the backs printed behind their fronts.
pub fn cards_of(project: &crate::project::Project) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    for (i, c) in project.cards.iter().enumerate() {
        if !c.token && !project.prints_behind(i) && !out.iter().any(|(n, _)| *n == c.name) {
            out.push((c.name.clone(), c.image.clone()));
        }
    }
    out
}

/// The colour a deck box prints in unless another is chosen: a deep slate, the name in
/// white on it.
pub const COLOUR: [u8; 3] = [0x26, 0x2E, 0x3D];

/// What a deck box prints on its outside.
#[derive(Clone, Debug, PartialEq)]
pub struct DeckFace {
    /// Whether it prints at all: if not, it's only cut and scored.
    pub print: bool,
    /// The deck's name, on the front.
    pub name: String,
    pub also: NameAlso,
    /// The colour the whole box prints in.
    pub colour: [u8; 3],
    /// The cards whose art can go on the front: each one's name and picture file.
    pub cards: Vec<(String, PathBuf)>,
    /// The art on the front, if any.
    pub art: Option<CardArt>,
}

impl Default for DeckFace {
    fn default() -> Self {
        Self { print: false, name: String::new(), also: NameAlso::Nowhere, colour: COLOUR, cards: Vec::new(), art: None }
    }
}

/// The biggest the name is on the front, and on the spine or the top, as a font size.
const NAME_EM_MM: f64 = 12.0;
const SPINE_EM_MM: f64 = 9.0;

/// The room left round what's printed on a wall, inside its folds.
fn margin(r: &Bounds) -> f64 {
    (r.w().min(r.h()) * 0.07).clamp(3.0, 6.0)
}

/// What prints on the front, a wall `r` the right way up: the name across the top, as big
/// as fits, and the art as big as fits in the middle of what's left.
fn front(face: &DeckFace, r: Bounds) -> Vec<Shape> {
    let m = margin(&r);
    let (w, mut top) = (r.w() - 2.0 * m, r.y0 + m);
    let mut out = Vec::new();
    let band = (r.h() * 0.17).clamp(8.0, 20.0);
    if let Some(words) = games::fitted(&face.name, NAME_EM_MM, |lw, lh| (w / lw).min(band / lh)) {
        out.push(Shape { colour: games::lettering(face.colour), ..Shape::new(Kind::Text(words), (r.center().0, top + band / 2.0)) });
        top += band + m;
    }
    if let Some(art) = &face.art {
        let (room_w, room_h) = (w, r.y1 - m - top);
        let mut p = art.picture.clone();
        let f = (room_w / p.w).min(room_h / p.h);
        if f.is_finite() && f > 0.0 {
            (p.w, p.h) = (p.w * f, p.h * f);
            let at = (r.center().0, (top + r.y1 - m) / 2.0);
            out.push(Shape { name: format!("{} art", art.name), ..Shape::new(Kind::Image(p), at) });
        }
    }
    out
}

/// The name along a wall `r`, turned `rotation` degrees clockwise, as big as fits.
fn along(face: &DeckFace, r: Bounds, rotation: f64) -> Option<Shape> {
    let m = margin(&r);
    let (long, across) = if (rotation.rem_euclid(180.0) - 90.0).abs() < 1e-9 { (r.h(), r.w()) } else { (r.w(), r.h()) };
    let words = games::fitted(&face.name, SPINE_EM_MM, |lw, lh| ((long - 2.0 * m) / lw).min((across - 2.0 * m) / lh))?;
    Some(Shape { colour: games::lettering(face.colour), rotation, ..Shape::new(Kind::Text(words), r.center()) })
}

/// A piece that prints, cut round `outline`: all of it in the face's colour, with `on`
/// printed on it (placed as `outline` is).
fn printed_piece(outline: Shape, face: &DeckFace, on: Vec<Shape>) -> Shape {
    let (cx, cy) = (outline.x, outline.y);
    let here = |s: Shape| Shape { x: s.x - cx, y: s.y - cy, ..s };
    let mut parts = vec![here(Shape { name: "Background".into(), colour: face.colour, ..outline.clone() })];
    parts.extend(on.into_iter().map(here));
    Shape { parts, colour: face.colour, print: true, ..outline }
}

/// A part of a tuck box: a printed piece cut round `outline` and its folds, from the net.
fn tuck_part(name: &str, outline: &[Point], folds: &[(Point, Point)], face: &DeckFace, on: Vec<Shape>) -> Vec<Shape> {
    let piece = printed_piece(template::cut(name, outline), face, on);
    vec![piece, Shape { colour: face.colour, ..template::folds(&format!("{name} folds"), folds) }]
}

/// A piece of a box laid flat: the outline round it, and its folds.
type Flat = (Vec<Point>, Vec<(Point, Point)>);

/// The tuck box in two pieces, split at the fold between the first side and the back: the
/// glue tab, the front and that side; and the back and the other side, with a glue tab of
/// its own where it was split, to glue inside the first piece's side. Each piece's outline
/// and folds, front first.
fn halves(net: &TuckNet, h: f64) -> Option<[Flat; 2]> {
    let x = *net.walls.get(2)?;
    let at = |p: Point| net.outline.iter().position(|q| geom::dist(*q, p) < 1e-9);
    let (top, bottom) = (at((x, 0.0))?, at((x, h))?);
    let mut back: Vec<Point> = net.outline.get(top..=bottom)?.to_vec();
    back.extend([(x - net.tab, h - net.taper), (x - net.tab, net.taper)]);
    let mut front: Vec<Point> = net.outline.get(bottom..)?.to_vec();
    front.extend(net.outline.get(..=top)?);
    // The folds either side of the split; the one along it folds the back's new glue tab.
    let (mut front_folds, mut back_folds) = (Vec::new(), Vec::new());
    for &(a, b) in &net.folds {
        let (lo, hi) = (a.0.min(b.0), a.0.max(b.0));
        let clip = |p: Point, min: f64, max: f64| (p.0.clamp(min, max), p.1);
        if lo < x - 1e-9 {
            front_folds.push((clip(a, f64::NEG_INFINITY, x), clip(b, f64::NEG_INFINITY, x)));
        }
        if hi > x + 1e-9 || (lo - x).abs() < 1e-9 && (hi - x).abs() < 1e-9 {
            back_folds.push((clip(a, x, f64::INFINITY), clip(b, x, f64::INFINITY)));
        }
    }
    Some([(front, front_folds), (back, back_folds)])
}

/// A tuck box's parts, with the face printed on them: the whole net, or the two halves of
/// it when `split`.
fn tuck_parts(deck: &Deck, face: &DeckFace, split: bool) -> Result<Vec<Vec<Shape>>, String> {
    let inside = deck.inside();
    let net = template::tuck_net(&inside)?;
    let (h, d) = (inside.h, inside.d);
    let [x0, x1, x2, x3, _] = net.walls;
    let mut on = front(face, Bounds::new(x0, 0.0, x1, h));
    match face.also {
        NameAlso::Nowhere => {}
        NameAlso::Spine => on.extend(along(face, Bounds::new(x1, 0.0, x2, h), 90.0)),
        // The flap folds over from the back, so it's upside down in the net.
        NameAlso::Top => on.extend(along(face, Bounds::new(x2, -d, x3, 0.0), 180.0)),
    }
    if !split {
        return Ok(vec![tuck_part("Deck box", &net.outline, &net.folds, face, on)]);
    }
    let [(front_outline, front_folds), (back_outline, back_folds)] = halves(&net, h).ok_or("The deck box can't be split in two.")?;
    let (on_front, on_back): (Vec<Shape>, Vec<Shape>) = on.into_iter().partition(|s| s.x < x2);
    Ok(vec![
        tuck_part("Deck box front", &front_outline, &front_folds, face, on_front),
        tuck_part("Deck box back", &back_outline, &back_folds, face, on_back),
    ])
}

/// A box with a lid's parts, the box and the lid, with the face printed on them: the lid's
/// top is the front, and its side the spine.
fn lid_parts(deck: &Deck, face: &DeckFace) -> Result<Vec<Vec<Shape>>, String> {
    let lid = deck.lid();
    let trays = template::lid_box(&deck.inside(), lid)?;
    let mut parts = Vec::new();
    for (k, tray) in trays.into_iter().enumerate() {
        let mut on = Vec::new();
        if k == 1
            && let Some(b) = template::bounds(std::slice::from_ref(&tray))
        {
            // The lid's top, inside its walls, and the wall down its left side.
            on = front(face, Bounds::new(b.x0 + lid, b.y0 + lid, b.x1 - lid, b.y1 - lid));
            if face.also != NameAlso::Nowhere {
                on.extend(along(face, Bounds::new(b.x0, b.y0 + lid, b.x0 + lid, b.y1 - lid), 90.0));
            }
        }
        let mut shapes = tray.into_iter();
        let (Some(outline), folds) = (shapes.next(), shapes) else { continue };
        let mut part = vec![printed_piece(outline, face, on)];
        part.extend(folds.map(|f| Shape { colour: face.colour, ..f }));
        parts.push(part);
    }
    Ok(parts)
}

fn bounds_of(part: &[Shape]) -> Option<Bounds> {
    geom::union_all(part.iter().filter_map(Shape::bounds))
}

/// The part turned a quarter, clockwise, round its middle.
fn turned(part: &[Shape]) -> Vec<Shape> {
    let Some((cx, cy)) = bounds_of(part).map(|b| b.center()) else { return part.to_vec() };
    part.iter().map(|s| Shape { x: cx - (s.y - cy), y: cy + (s.x - cx), rotation: (s.rotation + 90.0).rem_euclid(360.0), ..s.clone() }).collect()
}

/// The part moved so its top-left corner is at `at`.
fn placed(part: &[Shape], at: Point) -> Vec<Shape> {
    let Some(b) = bounds_of(part) else { return part.to_vec() };
    part.iter().map(|s| Shape { x: s.x + at.0 - b.x0, y: s.y + at.1 - b.y0, ..s.clone() }).collect()
}

/// The parts side by side (or one above the other), [`PRINTED_GAP_MM`] apart, all
/// together in the middle of the sheet.
fn arranged(parts: &[Vec<Shape>], sheet: &Sheet, across: bool) -> Vec<Vec<Shape>> {
    let sizes: Vec<(f64, f64)> = parts.iter().map(|p| bounds_of(p).map_or((0.0, 0.0), |b| (b.w(), b.h()))).collect();
    let gaps = PRINTED_GAP_MM * sizes.len().saturating_sub(1) as f64;
    let (sum_w, sum_h) = sizes.iter().fold((0.0, 0.0), |(w, h), s| (w + s.0, h + s.1));
    let (max_w, max_h) = sizes.iter().fold((0.0_f64, 0.0_f64), |(w, h), s| (w.max(s.0), h.max(s.1)));
    let (tw, th) = if across { (sum_w + gaps, max_h) } else { (max_w, sum_h + gaps) };
    let a = sheet.area;
    let (cx, cy) = (a.center().0, if a.h().is_finite() { a.center().1 } else { a.y0 + th / 2.0 });
    let (mut x, mut y) = (cx - tw / 2.0, cy - th / 2.0);
    let mut out = Vec::new();
    for (p, (w, h)) in parts.iter().zip(sizes) {
        if across {
            out.push(placed(p, (x, cy - h / 2.0)));
            x += w + PRINTED_GAP_MM;
        } else {
            out.push(placed(p, (cx - w / 2.0, y)));
            y += h + PRINTED_GAP_MM;
        }
    }
    out
}

/// Whether every part is inside the sheet's marks, clear of the space round them.
fn fits(parts: &[Vec<Shape>], sheet: &Sheet) -> bool {
    parts.iter().all(|p| bounds_of(p).is_some_and(|b| sheet.area.contains_bounds(&b) && !sheet.zones.iter().any(|z| z.intersects(&b))))
}

/// Parts laid out on pages, and whether any had to be turned to fit.
struct Laid {
    pages: Vec<Vec<Vec<Shape>>>,
    turned: bool,
}

/// The parts on as few pages as they go on: all on one, side by side or one above the
/// other, as they are or turned a quarter; or else a page each. None when one doesn't fit
/// on a page even alone.
fn on_pages(parts: &[Vec<Shape>], sheet: &Sheet) -> Option<Laid> {
    let mut turns: Vec<u32> = (0..1_u32 << parts.len().min(8)).collect();
    turns.sort_by_key(|t| t.count_ones());
    for t in turns {
        let oriented: Vec<Vec<Shape>> = parts.iter().enumerate().map(|(k, p)| if t >> k & 1 == 1 { turned(p) } else { p.clone() }).collect();
        for across in [true, false] {
            let laid = arranged(&oriented, sheet, across);
            if fits(&laid, sheet) {
                return Some(Laid { pages: vec![laid], turned: t != 0 });
            }
        }
    }
    let mut laid = Laid { pages: Vec::new(), turned: false };
    for p in parts {
        let (page, turn) = [false, true].into_iter().find_map(|turn| {
            let page = arranged(&[if turn { turned(p) } else { p.clone() }], sheet, true);
            fits(&page, sheet).then_some((page, turn))
        })?;
        laid.pages.push(page);
        laid.turned |= turn;
    }
    (parts.len() > 1).then_some(laid)
}

/// A deck box printed on the outside, laid out on the sheet's pages: the whole of it on a
/// page if it fits, or else in two pieces (a tuck box) or with its lid on a page of its own
/// (a box with a lid).
pub fn printed(deck: &Deck, face: &DeckFace, sheet: &Sheet) -> Result<Pages, String> {
    deck.check()?;
    let doesnt_fit = |how: &str| {
        let inside = if sheet.page.is_some() { " inside the registration marks" } else { "" };
        format!("The deck box doesn't fit on {}{inside}{how}. Make it for fewer cards or thinner sleeves, or print on bigger paper.", sheet.label)
    };
    let mut notes = Vec::new();
    let laid = match deck.style {
        DeckStyle::Tuck => match on_pages(&tuck_parts(deck, face, false)?, sheet) {
            Some(laid) => laid,
            None => {
                let laid = on_pages(&tuck_parts(deck, face, true)?, sheet).ok_or_else(|| doesnt_fit(", even in two pieces"))?;
                notes.push(format!(
                    "It's too big for {} in one piece, so it's in two: the front, and the back with a glue tab of its own. Glue that tab inside the free edge of the front's side.",
                    sheet.label
                ));
                laid
            }
        },
        DeckStyle::Lid => {
            let laid = on_pages(&lid_parts(deck, face)?, sheet).ok_or_else(|| doesnt_fit(""))?;
            if laid.pages.len() > 1 {
                notes.push(format!("The box and its lid don't fit on {} together, so the lid is on a page of its own.", sheet.label));
            }
            laid
        }
    };
    if laid.turned {
        notes.push("It's turned a quarter to fit.".into());
    }
    let per_page = laid.pages.iter().map(Vec::len).max().unwrap_or(0);
    let mut k = 0_u64;
    let mut pages = Vec::new();
    for page in laid.pages {
        let mut shapes = Vec::new();
        for part in page {
            k += 1;
            // Each part grouped, when it's added.
            shapes.extend(part.into_iter().map(|s| Shape { group: Some(k), ..s }));
        }
        pages.push(shapes);
    }
    Ok(Pages { pages, per_page, total: k as usize, note: (!notes.is_empty()).then(|| notes.join(" ")) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::games::{Sleeves, deck_box};
    use crate::design::template::{Templates, Which};
    use crate::design::{Design, Material, Op, cut, print};
    use crate::layout::LayoutSettings;

    fn letter() -> Design {
        Design { material: Material { w: 215.9, h: 279.4 }, ..Design::default() }
    }

    fn sheet() -> Sheet {
        Sheet::for_design(&letter(), &LayoutSettings::default()).unwrap()
    }

    /// A card's picture, `w` × `h` pixels: black, with the art box (on a 63 × 88 card, with
    /// `bleed` mm round it) red and a white band across the very top.
    fn card_picture(w: u32, h: u32, bleed: f64) -> RgbaImage {
        let (sx, sy) = (f64::from(w) / (63.0 + 2.0 * bleed), f64::from(h) / (88.0 + 2.0 * bleed));
        let r = Crop::Art.rect((63.0, 88.0));
        RgbaImage::from_fn(w, h, |x, y| {
            let (mx, my) = (f64::from(x) / sx - bleed, f64::from(y) / sy - bleed);
            if r.contains((mx, my)) {
                image::Rgba([220, 20, 20, 255])
            } else if (0.0..4.0).contains(&my) {
                image::Rgba([250, 250, 250, 255])
            } else {
                image::Rgba([10, 10, 10, 255])
            }
        })
    }

    fn art(crop: Crop) -> CardArt {
        let picture = cropped(&card_picture(630, 880, 0.0), crop, (63.0, 88.0)).unwrap();
        CardArt { name: "Island".into(), path: PathBuf::from("island.png"), crop, picture }
    }

    fn face() -> DeckFace {
        DeckFace { print: true, name: "Mono Blue".into(), art: Some(art(Crop::Art)), ..DeckFace::default() }
    }

    /// A small deck, whose tuck box fits a Letter page whole.
    fn small() -> Deck {
        Deck { cards: 30, sleeves: Sleeves::None, ..Deck::default() }
    }

    /// The part's pieces and their folds, by name.
    fn part<'a>(shapes: &'a [Shape], name: &str) -> (&'a Shape, &'a Shape) {
        let piece = shapes.iter().find(|s| s.name == name).unwrap();
        let folds = shapes.iter().find(|s| s.name == format!("{name} folds")).unwrap();
        (piece, folds)
    }

    /// The fold lines in the piece's own frame, as it was in the net (not turned or moved).
    fn folds_on(piece: &Shape, folds: &Shape) -> Vec<(Point, Point)> {
        let back = piece.matrix().invert().unwrap();
        folds.polys().iter().map(|p| (back.apply(p.pts[0]), back.apply(p.pts[1]))).collect()
    }

    /// Where a part printed on a piece is, in the piece's own frame.
    fn on_piece(part: &Shape) -> Bounds {
        Bounds::of_polys(&geom::flatten(&geom::transform(&part.outline(), &part.matrix()), geom::TOLERANCE_MM)).unwrap()
    }

    /// The walls between the vertical folds, left to right, and how tall they are.
    fn walls(lines: &[(Point, Point)]) -> (Vec<f64>, f64, f64) {
        let mut xs: Vec<f64> = lines.iter().filter(|(a, b)| (a.0 - b.0).abs() < 1e-6).map(|(a, _)| a.0).collect();
        xs.sort_by(f64::total_cmp);
        let tall = lines.iter().find(|(a, b)| (a.0 - b.0).abs() < 1e-6).unwrap();
        (xs, tall.0.1.min(tall.1.1), tall.0.1.max(tall.1.1))
    }

    #[test]
    fn the_front_sits_on_the_front_panel_inside_its_folds() {
        let pages = printed(&small(), &face(), &sheet()).unwrap();
        assert_eq!((pages.count(), pages.total), (1, 1));
        let (piece, folds) = part(&pages.pages[0], "Deck box");
        assert!(piece.print && piece.op == Op::Cut && folds.op == Op::Score);
        let (xs, top, bottom) = walls(&folds_on(piece, folds));
        let panel = Bounds::new(xs[0], top, xs[1], bottom);
        // The colour under it all, then the name and the art, inside the front's folds.
        assert_eq!(piece.parts[0].colour, COLOUR);
        let [_, name, picture] = piece.parts.as_slice() else { panic!("{:?}", piece.parts) };
        assert!(matches!(&name.kind, Kind::Text(t) if t.text.replace('\n', " ") == "Mono Blue" && t.bold));
        assert_eq!(name.colour, [0xFF, 0xFF, 0xFF], "white on the dark slate");
        assert!(matches!(picture.kind, Kind::Image(_)));
        let (n, p) = (on_piece(name), on_piece(picture));
        assert!(panel.contains_bounds(&n.expand(2.9)) && panel.contains_bounds(&p.expand(2.9)), "{panel:?} {n:?} {p:?}");
        assert!(n.y1 < p.y0, "the name above the art");
        // The art as big as the front's width lets it be, the card's art box's shape.
        assert!((p.w() - (panel.w() - 2.0 * margin(&panel))).abs() < 0.01, "{p:?}");
        assert!((p.w() / p.h() - 52.4 / 38.5).abs() < 0.01);
        // On the spine, it reads down the side; on the top, from the front.
        for (also, wall) in [(NameAlso::Spine, Bounds::new(xs[1], top, xs[2], bottom)), (NameAlso::Top, Bounds::new(xs[2], top - 1e3, xs[3], top))] {
            let pages = printed(&small(), &DeckFace { also, ..face() }, &sheet()).unwrap();
            let (piece, _) = part(&pages.pages[0], "Deck box");
            let words = piece.parts.last().unwrap();
            assert!(matches!(words.kind, Kind::Text(_)) && words.rotation == if also == NameAlso::Spine { 90.0 } else { 180.0 });
            assert!(wall.contains_bounds(&on_piece(words)), "{also:?}");
        }
    }

    #[test]
    fn the_printed_box_cuts_and_scores_as_the_plain_one_does() {
        let deck = small();
        let plain = deck_box(&deck, 304.8).unwrap();
        let pages = printed(&deck, &face(), &sheet()).unwrap();
        let (piece, folds) = part(&pages.pages[0], "Deck box");
        // The same outline and folds, moved: as the cutter sees them.
        let (outline, creases) = (&plain[0][0], &plain[0][1]);
        let (dx, dy) = (piece.x - outline.x, piece.y - outline.y);
        let moved = |s: &Shape| -> Vec<Vec<Point>> { s.polys().iter().map(|p| p.pts.iter().map(|&(x, y)| (x + dx, y + dy)).collect()).collect() };
        let pts = |s: &Shape| -> Vec<Vec<Point>> { s.polys().iter().map(|p| p.pts.clone()).collect() };
        let near = |a: &[Vec<Point>], b: &[Vec<Point>]| {
            a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.len() == q.len() && p.iter().zip(q).all(|(u, v)| geom::dist(*u, *v) < 1e-6))
        };
        assert!(near(&pts(piece), &moved(outline)));
        assert!(near(&pts(folds), &moved(creases)), "the folds are where they were on it");
        // On its page, the folds scored first and then the outline cut, as a design that prints.
        let mut d = letter();
        d.add_printed(pages.pages, &sheet());
        assert_eq!(d.shapes.iter().filter_map(|s| s.group).collect::<std::collections::BTreeSet<_>>().len(), 1, "grouped");
        let layout = LayoutSettings::default();
        assert!(print::check(&d, &layout).is_ok(), "{:?}", print::check(&d, &layout).err());
        let steps = cut::steps(&d);
        assert_eq!(
            steps.iter().map(|(s, p)| (*s, p.len())).collect::<Vec<_>>(),
            [(cut::Step::Score, 9), (cut::Step::Cut, 1)],
            "nine folds, then the outline"
        );
    }

    #[test]
    fn a_box_too_big_for_the_page_comes_in_two_pieces_that_fold_the_same() {
        let deck = Deck::default();
        let sheet = sheet();
        // Sixty sleeved cards' tuck box is wider than a Letter page, either way round.
        let plain = template::bounds(&deck_box(&deck, 1000.0).unwrap()).unwrap();
        assert!(plain.w().min(plain.h()) > sheet.area.w(), "{plain:?}");
        let pages = printed(&deck, &DeckFace { also: NameAlso::Top, ..face() }, &sheet).unwrap();
        assert_eq!(pages.total, 2);
        assert!(pages.note.as_deref().is_some_and(|n| n.contains("in two")), "{:?}", pages.note);
        let shapes: Vec<Shape> = pages.pages.iter().flatten().cloned().collect();
        let (front, front_folds) = part(&shapes, "Deck box front");
        let (back, back_folds) = part(&shapes, "Deck box back");
        // Between them, the walls of the whole box, each as tall: the front and a side on
        // one, and the back, its new glue tab's fold and the other side on the other.
        let (fx, ft, fb) = walls(&folds_on(front, front_folds));
        let (bx, bt, bb) = walls(&folds_on(back, back_folds));
        let inside = deck.inside();
        assert_eq!((fx.len(), bx.len()), (2, 2));
        assert!((fx[1] - fx[0] - inside.w).abs() < 1e-6 && (bx[1] - bx[0] - inside.w).abs() < 1e-6);
        assert!(((fb - ft) - inside.h).abs() < 1e-6 && ((bb - bt) - inside.h).abs() < 1e-6);
        // The front's art on the front, and the name on the top flap of the back.
        assert!(front.parts.iter().any(|p| matches!(p.kind, Kind::Image(_))));
        assert!(back.parts.iter().any(|p| matches!(&p.kind, Kind::Text(_)) && p.rotation == 180.0));
        // On one page, or a page each; either way inside the marks, and cut by them.
        let mut d = letter();
        d.add_printed(pages.pages.clone(), &sheet);
        assert_eq!(crate::design::pages::count(&d), pages.count());
        let layout = LayoutSettings::default();
        for k in 0..pages.count() {
            let on = crate::design::pages::on_page(&d, k).unwrap();
            assert!(print::check(&on, &layout).is_ok(), "{:?}", print::check(&on, &layout).err());
        }
        // Grouped piece by piece.
        let group = |s: &Shape| d.shapes.iter().find(|t| t.name == s.name).and_then(|t| t.group);
        assert_eq!(group(front), group(front_folds));
        assert_ne!(group(front), group(back));
        // A box no page could take says so.
        let huge = Deck { cards: 1000, sleeves: Sleeves::Double, ..deck };
        assert!(printed(&huge, &face(), &sheet).unwrap_err().contains("even in two pieces"));
    }

    #[test]
    fn a_box_with_a_lid_has_its_front_on_the_lid_and_the_lid_on_a_page_of_its_own() {
        let deck = Deck { style: DeckStyle::Lid, ..Deck::default() };
        let pages = printed(&deck, &DeckFace { also: NameAlso::Spine, ..face() }, &sheet()).unwrap();
        assert_eq!((pages.total, pages.count()), (2, 2));
        assert!(pages.note.as_deref().is_some_and(|n| n.contains("a page of its own")));
        let (lid, lid_folds) = part(&pages.pages[1], "Lid");
        let (b, _) = part(&pages.pages[0], "Box");
        assert_eq!(b.parts.len(), 1, "the box is only its colour");
        // The lid's top between its folds, the art and the name on it; the name on its side.
        let (xs, top, bottom) = walls(&folds_on(lid, lid_folds));
        let panel = Bounds::new(xs[0], top, xs[1], bottom);
        let ys: Vec<f64> = folds_on(lid, lid_folds).iter().filter(|(a, b)| (a.1 - b.1).abs() < 1e-6).map(|(a, _)| a.1).collect();
        let panel =
            Bounds::new(panel.x0, ys.iter().copied().fold(f64::INFINITY, f64::min), panel.x1, ys.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        for p in lid.parts.iter().skip(1).filter(|p| p.rotation == 0.0) {
            assert!(panel.contains_bounds(&on_piece(p)), "{} {panel:?}", p.name);
        }
        let side = lid.parts.iter().find(|p| p.rotation == 90.0).unwrap();
        assert!(on_piece(side).x1 <= panel.x0 + 1e-6, "on the wall left of the top");
        // A smaller deck's box and lid go on one page.
        let few = Deck { cards: 20, sleeves: Sleeves::None, ..deck };
        assert_eq!(printed(&few, &face(), &sheet()).unwrap().count(), 1);
    }

    #[test]
    fn a_card_s_art_is_taken_from_its_art_box_bleed_or_not() {
        let red = |p: &Picture| {
            let img = p.image().unwrap();
            let (w, h) = img.dimensions();
            [(w / 2, h / 2), (2, 2), (w - 3, h - 3)].iter().all(|&(x, y)| {
                let [r, g, b, _] = img.get_pixel(x, y).0;
                r > 180 && g < 70 && b < 70
            })
        };
        for (w, h, bleed) in [(630, 880, 0.0), (694, 944, images::SOURCE_BLEED_MM)] {
            let p = cropped(&card_picture(w, h, bleed), Crop::Art, (63.0, 88.0)).unwrap();
            assert!(red(&p), "{w} × {h}");
            assert!((p.w - 52.4).abs() < 1e-9 && (p.h - 38.5).abs() < 1e-9);
        }
        // The top of the card takes its name too: the white band, and the art under it.
        let top = cropped(&card_picture(630, 880, 0.0), Crop::Top, (63.0, 88.0)).unwrap();
        assert!((top.w - 63.0).abs() < 1e-9 && (top.h - 48.5).abs() < 1e-9);
        let img = top.image().unwrap();
        assert!(img.get_pixel(315, 10).0[1] > 200, "the band across the top");
        assert!(img.get_pixel(315, 300).0[0] > 180, "the art");
        // From a file, as a project's card is.
        let dir = std::env::temp_dir().join(format!("deck-box-art-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("island.png");
        card_picture(630, 880, 0.0).save(&file).unwrap();
        let read = CardArt::read("Island", &file, Crop::Art, (63.0, 88.0)).unwrap();
        assert!(red(&read.picture) && read.name == "Island");
        assert!(CardArt::read("Gone", &dir.join("gone.png"), Crop::Art, (63.0, 88.0)).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_deck_box_prints_when_its_front_does() {
        let t = Templates { which: Which::DeckBox, ..Templates::default() };
        assert!(!t.prints() && t.make_on(&sheet()).is_err(), "plain, it's cut and scored");
        let t = Templates { face: face(), deck: small(), ..t };
        assert!(t.prints());
        let pages = t.make_on(&sheet()).unwrap();
        // Made as templates are, a piece and its folds is a part.
        let parts = pages.parts();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].len(), 2);
        assert!(parts[0].iter().all(|s| s.group.is_none()));
    }
}
