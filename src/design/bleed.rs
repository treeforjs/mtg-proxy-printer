//! Bleed for printed designs: each printed piece prints a little past the line it's cut
//! along, so a cut a little off leaves no white edge, as card images do.
//!
//! The bleed is drawn under the pieces, from their edge pixels: each pixel round a piece
//! takes the colour of the nearest pixel of it, so a solid colour grows outward, and a
//! picture or a flattened piece carries its edge on (as a card image's edge is mirrored on).
//! A pattern goes on as it is. Where two pieces are closer than twice the bleed, the gap is
//! shared out down the middle, each taking the half nearer it, and neither prints on the
//! other: the pieces themselves are drawn over it. On a sticker sheet the cut goes round
//! each sticker's border, so it's the border that prints past it. Text that prints isn't cut
//! round, so it has none. The cut lines don't move.

use tiny_skia::{FillRule, Paint, Pixmap, PixmapPaint, PremultipliedColorU8, Transform};

use super::geom::{self, Affine, Bounds, Poly};
use super::{Design, Kind, Shape, pattern, print, render, sticker};

/// How far printed shapes print past their outline, unless the design says otherwise.
pub const DEFAULT_MM: f64 = 1.0;
/// The most a design's bleed can be.
pub const MAX_MM: f64 = 3.0;

/// Whether a bleed is the usual one, which isn't saved.
pub fn is_default(mm: &f64) -> bool {
    *mm == DEFAULT_MM
}

/// The design's bleed, in millimetres, kept to what can be printed.
pub fn of(design: &Design) -> f64 {
    if design.bleed.is_finite() { design.bleed.clamp(0.0, MAX_MM) } else { 0.0 }
}

/// A printed piece the bleed spreads from: the shape, and on a sticker sheet the border cut
/// round it, in its colour.
struct Source<'a> {
    shape: &'a Shape,
    border: Option<(Vec<Poly>, [u8; 3])>,
}

impl Source<'_> {
    /// What it covers on the mat.
    fn bounds(&self) -> Option<Bounds> {
        match &self.border {
            Some((polys, _)) => Bounds::of_polys(polys),
            None => self.shape.bounds(),
        }
    }

    /// Whether its pattern goes on into the bleed, rather than its edge pixels.
    fn repeats(&self) -> bool {
        self.border.is_none() && self.shape.pattern.is_some() && self.shape.parts.is_empty() && !matches!(self.shape.kind, Kind::Image(_))
    }
}

/// The pieces the bleed spreads from, in drawing order.
fn sources(design: &Design) -> Vec<Source<'_>> {
    let st = sticker::active(design).filter(|st| st.border > 0.0);
    print::printed(design)
        .filter_map(|s| match st {
            Some(st) => Some(Source { shape: s, border: Some((sticker::border(s, st.border), st.border_colour)) }),
            None if matches!(s.kind, Kind::Text(_)) => None,
            None => Some(Source { shape: s, border: None }),
        })
        .collect()
}

/// The pixels a box on the mat covers through `m`, inside a pixmap `w` × `h`: (x0, y0, x1, y1).
fn pixel_box(b: &Bounds, m: &Affine, grow_px: f64, w: u32, h: u32) -> Option<(u32, u32, u32, u32)> {
    let corners = [(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1)].map(|p| m.apply(p));
    let pb = Bounds::of_points(corners.iter())?.expand(grow_px);
    let clamp = |v: f64, most: u32| v.clamp(0.0, f64::from(most)) as u32;
    let (x0, y0, x1, y1) = (clamp(pb.x0.floor(), w), clamp(pb.y0.floor(), h), clamp(pb.x1.ceil(), w), clamp(pb.y1.ceil(), h));
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1, y1))
}

/// For every pixel within `reach` pixels of a pixel of `src` that's covered all over, which
/// of those it's nearest (by its index); `None` past that. Two sweeps over the picture, each
/// pixel passing on its nearest to its neighbours.
fn nearest(src: &Pixmap, reach: f64) -> Vec<Option<u32>> {
    let (w, h) = (src.width() as usize, src.height() as usize);
    let mut near: Vec<Option<u32>> = src.pixels().iter().enumerate().map(|(i, p)| (p.alpha() == 255).then_some(i as u32)).collect();
    let far = |i: usize, s: u32| -> i64 {
        let s = s as usize;
        let (dx, dy) = ((i % w) as i64 - (s % w) as i64, (i / w) as i64 - (s / w) as i64);
        dx * dx + dy * dy
    };
    // Take the neighbour's nearest when it's nearer than this pixel's own.
    let take = |near: &mut Vec<Option<u32>>, i: usize, j: usize| {
        let Some(Some(c)) = near.get(j).copied() else { return };
        if let Some(slot) = near.get_mut(i)
            && slot.is_none_or(|own| far(i, c) < far(i, own))
        {
            *slot = Some(c);
        }
    };
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if x > 0 {
                take(&mut near, i, i - 1);
            }
            if y > 0 {
                take(&mut near, i, i - w);
                if x > 0 {
                    take(&mut near, i, i - w - 1);
                }
                if x + 1 < w {
                    take(&mut near, i, i - w + 1);
                }
            }
        }
        for x in (0..w.saturating_sub(1)).rev() {
            take(&mut near, y * w + x, y * w + x + 1);
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            let i = y * w + x;
            if x + 1 < w {
                take(&mut near, i, i + 1);
            }
            if y + 1 < h {
                take(&mut near, i, i + w);
                if x + 1 < w {
                    take(&mut near, i, i + w + 1);
                }
                if x > 0 {
                    take(&mut near, i, i + w - 1);
                }
            }
        }
        for x in 1..w {
            take(&mut near, y * w + x, y * w + x - 1);
        }
    }
    let most = reach * reach;
    near.iter().enumerate().map(|(i, n)| n.filter(|&c| far(i, c) as f64 <= most + 1e-9)).collect()
}

/// The bleed of the design's printed pieces, `width` × `height` pixels drawn through `m` (from
/// the mat to pixels, `reach` pixels to the bleed), to draw them over: solid round each
/// piece, clear everywhere else. None when there's no bleed or nothing for it to spread from.
pub fn layer(design: &Design, m: &Affine, width: u32, height: u32, reach: f64) -> Option<Pixmap> {
    if reach.is_nan() || reach <= 0.0 {
        return None;
    }
    let sources = sources(design);
    if sources.is_empty() {
        return None;
    }
    let (w, h) = (width.max(1), height.max(1));
    let mut src = Pixmap::new(w, h)?;
    // Which piece is on top at each pixel, by its number from 1.
    let mut owner = vec![0u32; w as usize * h as usize];
    let per_mm = m.scale_factor().max(1e-9);
    for (k, s) in sources.iter().enumerate() {
        let Some(b) = s.bounds() else { continue };
        let Some((x0, y0, x1, y1)) = pixel_box(&b, m, per_mm * 0.5 + 2.0, w, h) else { continue };
        let Some(mut piece) = Pixmap::new(x1 - x0, y1 - y0) else { continue };
        let here = m.then(&Affine::translate(-f64::from(x0), -f64::from(y0)));
        if let Some((polys, [r, g, b])) = &s.border
            && let Some(path) = render::skia_path(&geom::from_polys(polys), &here)
        {
            let mut paint = Paint::default();
            paint.set_color_rgba8(*r, *g, *b, 255);
            paint.anti_alias = true;
            piece.fill_path(&path, &paint, FillRule::EvenOdd, Transform::identity(), None);
        }
        render::draw_through(&mut piece, s.shape, &here, 1.0);
        src.draw_pixmap(x0 as i32, y0 as i32, piece.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        let pw = piece.width() as usize;
        for (j, p) in piece.pixels().iter().enumerate() {
            if p.alpha() >= 128 {
                let i = (y0 as usize + j / pw) * w as usize + x0 as usize + j % pw;
                if let Some(o) = owner.get_mut(i) {
                    *o = k as u32 + 1;
                }
            }
        }
    }
    let near = nearest(&src, reach);
    let mut out = Pixmap::new(w, h)?;
    let from = src.pixels();
    let mut any = false;
    for ((px, n), own) in out.pixels_mut().iter_mut().zip(&near).zip(from) {
        let Some(c) = n.and_then(|n| from.get(n as usize)) else { continue };
        if own.alpha() == 255 {
            continue;
        }
        let c = c.demultiply();
        if let Some(solid) = PremultipliedColorU8::from_rgba(c.red(), c.green(), c.blue(), 255) {
            *px = solid;
            any = true;
        }
    }
    if !any {
        return None;
    }
    // A pattern goes on past the outline, rather than its edge pixels.
    for (k, s) in sources.iter().enumerate().filter(|(_, s)| s.repeats()) {
        let Some(b) = s.bounds() else { continue };
        let Some((x0, y0, x1, y1)) = pixel_box(&b, m, reach + 2.0, w, h) else { continue };
        let Some(mut fill) = Pixmap::new(x1 - x0, y1 - y0) else { continue };
        let here = m.then(&Affine::translate(-f64::from(x0), -f64::from(y0)));
        let Some(rect) = tiny_skia::Rect::from_xywh(0.0, 0.0, fill.width() as f32, fill.height() as f32) else { continue };
        let path = tiny_skia::PathBuilder::from_rect(rect);
        let [r, g, bl] = s.shape.colour;
        let mut paint = Paint::default();
        paint.set_color_rgba8(r, g, bl, 255);
        fill.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        pattern::paint(&mut fill, &path, FillRule::Winding, s.shape, &here);
        let fw = fill.width() as usize;
        let mine = k as u32 + 1;
        for (j, p) in fill.pixels().iter().enumerate() {
            let i = (y0 as usize + j / fw) * w as usize + x0 as usize + j % fw;
            let owned = near.get(i).copied().flatten().and_then(|n| owner.get(n as usize)).is_some_and(|o| *o == mine);
            let bare = from.get(i).is_some_and(|c| c.alpha() < 255);
            if owned
                && bare
                && let Some(px) = out.pixels_mut().get_mut(i)
            {
                *px = *p;
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::pattern::{Pattern, Style};
    use crate::design::render::Placement;
    use crate::design::sticker::Stickers;
    use crate::design::{Material, Shape, cut};
    use crate::layout::LayoutSettings;

    const RED: [u8; 3] = [200, 20, 20];
    const BLUE: [u8; 3] = [20, 20, 200];

    fn letter(bleed: f64) -> Design {
        Design { material: Material { w: 215.9, h: 279.4 }, bleed, ..Design::default() }
    }

    fn printed(d: &mut Design, kind: Kind, at: (f64, f64), colour: [u8; 3]) -> u64 {
        let id = d.add(Shape { print: true, ..Shape::new(kind, at) });
        d.get_mut(id).unwrap().colour = colour;
        id
    }

    fn square(size: f64) -> Kind {
        Kind::Rect { w: size, h: size, corner: 0.0 }
    }

    /// The page drawn at 10 pixels a millimetre, from 0 to 130 mm across and from 30 to 160
    /// down, and a pixel's colour and alpha by where it is in millimetres.
    fn drawn(d: &Design) -> impl Fn(f64, f64) -> [u8; 4] + use<> {
        let page = print::page(d, &LayoutSettings::default()).unwrap();
        let at = Placement { scale: 10.0, origin: (0.0, -300.0) };
        let px = print::render(d, &page, 1300, 1300, &at).unwrap();
        move |x: f64, y: f64| {
            let c = px.pixel((x * 10.0) as u32, ((y - 30.0) * 10.0) as u32).unwrap().demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        }
    }

    #[test]
    fn a_printed_square_prints_past_its_cut_line_all_round() {
        let mut d = letter(1.0);
        printed(&mut d, square(20.0), (100.0, 100.0), RED);
        let at = drawn(&d);
        let red = [RED[0], RED[1], RED[2], 255];
        // The square is 90..110 each way; its ink reaches 1 mm further on every side.
        for (x, y) in [(89.4, 100.0), (110.6, 100.0), (100.0, 89.4), (100.0, 110.6), (89.6, 89.6), (110.4, 110.4)] {
            assert_eq!(at(x, y), red, "inside the bleed at {x}, {y}");
        }
        for (x, y) in [(88.6, 100.0), (111.4, 100.0), (100.0, 88.6), (100.0, 111.4), (89.1, 89.1)] {
            assert_eq!(at(x, y)[3], 0, "past the bleed at {x}, {y}");
        }
        // More bleed, further out.
        d.bleed = 2.5;
        let at = drawn(&d);
        assert_eq!(at(87.7, 100.0), red);
        assert_eq!(at(87.3, 100.0)[3], 0);
    }

    #[test]
    fn the_cut_lines_dont_move() {
        let layout = LayoutSettings::default();
        let settings = crate::cutter::gpgl::CutSettings::default();
        let mut d = letter(0.0);
        printed(&mut d, square(20.0), (100.0, 100.0), RED);
        printed(&mut d, Kind::Ellipse { w: 30.0, h: 20.0 }, (60.0, 160.0), BLUE);
        let paths = |d: &Design| print::job(d, &layout, &settings).unwrap().into_iter().map(|s| s.job.paths).collect::<Vec<_>>();
        let plain = paths(&d);
        d.bleed = 2.0;
        assert_eq!(paths(&d), plain);
        assert_eq!(cut::pieces(&d).len(), 2);
    }

    #[test]
    fn neighbours_share_the_gap_and_neither_prints_on_the_other() {
        // 1 mm apart, with 1 mm of bleed each: red 80..100, blue 101..121.
        let mut d = letter(1.0);
        printed(&mut d, square(20.0), (90.0, 100.0), RED);
        printed(&mut d, square(20.0), (111.0, 100.0), BLUE);
        let at = drawn(&d);
        let (red, blue) = ([RED[0], RED[1], RED[2], 255], [BLUE[0], BLUE[1], BLUE[2], 255]);
        assert_eq!(at(99.95, 100.0), red, "the red square's own edge");
        assert_eq!(at(101.05, 100.0), blue, "the blue square's own edge");
        assert_eq!(at(100.3, 100.0), red, "the half of the gap nearer red");
        assert_eq!(at(100.7, 100.0), blue, "the half nearer blue");
        // Each bleeds as far as it likes on its other sides.
        assert_eq!(at(79.3, 100.0), red);
        assert_eq!(at(121.7, 100.0), blue);
        // Overlapping, each keeps its own colour where it shows: red 80..100, blue over it
        // from 89.
        let mut over = letter(1.0);
        printed(&mut over, square(20.0), (90.0, 100.0), RED);
        printed(&mut over, square(20.0), (99.0, 100.0), BLUE);
        let at = drawn(&over);
        assert_eq!(at(85.0, 100.0), red);
        assert_eq!(at(95.0, 100.0), blue);
        assert_eq!((at(79.3, 100.0), at(109.7, 100.0)), (red, blue));
    }

    #[test]
    fn a_picture_carries_its_edge_on() {
        // Red on the left half, blue on the right, 20 × 10 mm.
        let img = image::RgbaImage::from_fn(20, 10, |x, _| image::Rgba(if x < 10 { [200, 20, 20, 255] } else { [20, 20, 200, 255] }));
        let p = crate::design::picture::Picture::from_bytes(crate::design::picture::tests::png(&img, Some(crate::design::MM_PER_INCH))).unwrap();
        let mut d = letter(1.0);
        d.add(Shape::new(Kind::Image(p), (100.0, 100.0)));
        let at = drawn(&d);
        assert_eq!(at(89.5, 100.0), [200, 20, 20, 255], "past the left edge, its red");
        assert_eq!(at(110.5, 100.0), [20, 20, 200, 255], "past the right edge, its blue");
        assert_eq!(at(95.0, 94.6), [200, 20, 20, 255], "above the red half, red");
        assert_eq!(at(105.0, 105.4), [20, 20, 200, 255], "below the blue half, blue");
        assert_eq!(at(88.5, 100.0)[3], 0);
    }

    #[test]
    fn a_pattern_goes_on_into_the_bleed() {
        // Stripes 5 mm wide, from the square's middle: white from 50 to 55, red from 55 to
        // 60, and so on, so the square's left edge, at 30, has red just past it.
        let mut d = letter(1.0);
        let id = printed(&mut d, square(40.0), (50.0, 100.0), RED);
        d.get_mut(id).unwrap().pattern = Some(Pattern { style: Style::Stripes, colour: [255, 255, 255], size: 10.0, angle: 0.0, picture: None });
        let at = drawn(&d);
        assert_eq!(at(30.5, 100.0), [255, 255, 255, 255], "the white stripe at the edge");
        assert_eq!(at(29.5, 100.0), [RED[0], RED[1], RED[2], 255], "the red one past it, as the pattern goes");
        assert_eq!(at(52.0, 79.5), [255, 255, 255, 255], "a stripe goes on above");
        assert_eq!(at(28.5, 100.0)[3], 0);
    }

    #[test]
    fn a_stickers_border_prints_past_its_kiss_cut() {
        let mut d = letter(1.0);
        printed(&mut d, square(20.0), (100.0, 100.0), RED);
        d.stickers = Some(Stickers { border: 3.0, border_colour: [0, 0, 200], ..Stickers::default() });
        let at = drawn(&d);
        assert_eq!(at(100.0, 100.0), [RED[0], RED[1], RED[2], 255]);
        assert_eq!(at(87.5, 100.0), [0, 0, 200, 255], "the border, cut round at 87");
        assert_eq!(at(86.5, 100.0), [0, 0, 200, 255], "and its bleed");
        assert_eq!(at(85.5, 100.0)[3], 0);
    }

    #[test]
    fn printed_text_has_none_and_none_prints_over_the_marks() {
        let mut d = letter(1.0);
        let id = printed(&mut d, Kind::Text(crate::design::text::Text::new("I")), (100.0, 100.0), RED);
        let b = d.get(id).unwrap().bounds().unwrap();
        let at = drawn(&d);
        assert_eq!(at(b.x0 - 0.5, b.center().1)[3], 0, "no bleed round text");
        // A square by the mark in the top-left corner, which is 8..13 mm with 2 mm kept clear
        // round it: its bleed stops at that space, and at the edge of the marks.
        let mut d = letter(2.0);
        printed(&mut d, square(20.0), (25.5, 25.5), RED);
        let page = print::page(&d, &LayoutSettings::default()).unwrap();
        let px = print::render(&d, &page, 400, 400, &Placement { scale: 10.0, origin: (0.0, 0.0) }).unwrap();
        let alpha = |x: f64, y: f64| px.pixel((x * 10.0) as u32, (y * 10.0) as u32).unwrap().alpha();
        assert_eq!(alpha(14.5, 16.0), 255, "the bleed");
        assert_eq!(alpha(14.5, 14.8), 0, "the space kept clear round the mark");
        let mut d = letter(2.0);
        printed(&mut d, square(20.0), (8.0 + 10.5, 140.0), RED);
        let at = drawn(&d);
        assert_eq!(at(8.2, 140.0)[3], 255);
        assert_eq!(at(7.8, 140.0)[3], 0, "outside the marks");
    }

    #[test]
    fn no_bleed_prints_as_before() {
        let mut d = letter(0.0);
        printed(&mut d, square(20.0), (100.0, 100.0), RED);
        let at = drawn(&d);
        assert_eq!(at(89.6, 100.0)[3], 0);
        assert_eq!(at(90.2, 100.0), [RED[0], RED[1], RED[2], 255]);
        let page = print::page(&d, &LayoutSettings::default()).unwrap();
        let (_, b) = print::image(&d, &page, print::DPI).unwrap();
        assert!(b.x0 > 89.9 && b.x0 <= 90.0, "the picture is no bigger than the square: {b:?}");
        d.bleed = 1.0;
        let (_, b) = print::image(&d, &page, print::DPI).unwrap();
        assert!(b.x0 > 88.9 && b.x0 <= 89.0, "and takes the bleed in: {b:?}");
    }

    #[test]
    fn the_bleed_saves_only_when_its_changed() {
        let mut d = letter(DEFAULT_MM);
        printed(&mut d, square(20.0), (100.0, 100.0), RED);
        let json = serde_json::to_string(&d).unwrap();
        assert!(!json.contains("bleed"), "{json}");
        // An old design, saved before there was a bleed, has the usual one, and saves as it was.
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back.bleed, DEFAULT_MM);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
        d.bleed = 0.0;
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"bleed\":0.0"), "{json}");
        assert_eq!(serde_json::from_str::<Design>(&json).unwrap().bleed, 0.0);
        assert_eq!(of(&Design { bleed: f64::NAN, ..Design::default() }), 0.0);
        assert_eq!(of(&Design { bleed: 50.0, ..Design::default() }), MAX_MM);
    }
}
