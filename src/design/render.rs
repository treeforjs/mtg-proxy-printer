//! Drawing a design as pixels: filled shapes in their colours, for the canvas and for print.

use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, StrokeDash, Transform};

use super::geom::{Affine, El, Point};
use super::{Design, Kind, Op, Shape};

/// From millimetres on the mat to pixels: `scale` pixels per millimetre, the mat's corner at
/// `origin`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub scale: f64,
    pub origin: (f64, f64),
}

impl Placement {
    pub fn matrix(&self) -> Affine {
        Affine::scale(self.scale, self.scale).then(&Affine::translate(self.origin.0, self.origin.1))
    }
}

/// The outline as a path for tiny-skia, through `m`.
pub fn skia_path(path: &[El], m: &Affine) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    let p = |pt| {
        let (x, y) = m.apply(pt);
        (x as f32, y as f32)
    };
    for el in path {
        match *el {
            El::Move(a) => {
                let (x, y) = p(a);
                pb.move_to(x, y);
            }
            El::Line(a) => {
                let (x, y) = p(a);
                pb.line_to(x, y);
            }
            El::Quad(c, a) => {
                let ((cx, cy), (x, y)) = (p(c), p(a));
                pb.quad_to(cx, cy, x, y);
            }
            El::Cubic(c1, c2, a) => {
                let ((x1, y1), (x2, y2), (x, y)) = (p(c1), p(c2), p(a));
                pb.cubic_to(x1, y1, x2, y2, x, y);
            }
            El::Close => pb.close(),
        }
    }
    pb.finish()
}

/// A line through the points, as a path for tiny-skia, through `m`.
fn polyline(pts: &[Point], m: &Affine) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    for (i, &p) in pts.iter().enumerate() {
        let (x, y) = m.apply(p);
        if i == 0 {
            pb.move_to(x as f32, y as f32);
        } else {
            pb.line_to(x as f32, y as f32);
        }
    }
    pb.finish()
}

fn paint(colour: [u8; 3]) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(colour[0], colour[1], colour[2], 255);
    paint.anti_alias = true;
    paint
}

/// A fold is drawn a darker shade of its colour (a lighter one when the colour is dark), so it
/// shows over the piece it folds, which is usually the same colour.
pub fn fold_colour(c: [u8; 3]) -> [u8; 3] {
    let luma = 0.299 * f64::from(c[0]) + 0.587 * f64::from(c[1]) + 0.114 * f64::from(c[2]);
    c.map(|v| {
        let v = f64::from(v);
        (if luma > 90.0 { v * 0.4 } else { v + (255.0 - v) * 0.6 }).round() as u8
    })
}

/// Draw one shape: filled when it's cut out and has an inside, as a line of `line_px` when
/// it hasn't. A fold to score is dashed, a pen line thin (as are the lines a pen fills a
/// shape with), and a perforation dotted.
pub fn draw_shape(pixmap: &mut Pixmap, shape: &Shape, at: &Placement, line_px: f32) {
    draw_through(pixmap, shape, &at.matrix(), line_px);
}

/// Draw one shape through `m`, from where it is (on the mat, or on the shape it was
/// flattened into) to pixels.
pub fn draw_through(pixmap: &mut Pixmap, shape: &Shape, m: &Affine, line_px: f32) {
    if !shape.parts.is_empty() {
        // A flattened shape shows the shapes it was made of.
        let m = shape.matrix().then(m);
        for part in shape.parts.iter().filter(|p| !p.hidden) {
            draw_through(pixmap, part, &m, line_px);
        }
        return;
    }
    if let Kind::Image(p) = &shape.kind {
        p.draw(pixmap, &shape.matrix().then(m));
        return;
    }
    let Some(path) = skia_path(&shape.world(), m) else { return };
    let paint = paint(if shape.op == Op::Score { fold_colour(shape.colour) } else { shape.colour });
    if shape.op.fills() && shape.is_closed() {
        // Fonts mark their holes by the way round they go, so letters fill by winding.
        let rule = if matches!(shape.kind, Kind::Text(_)) { FillRule::Winding } else { FillRule::EvenOdd };
        pixmap.fill_path(&path, &paint, rule, Transform::identity(), None);
        super::pattern::paint(pixmap, &path, rule, shape, m);
        return;
    }
    // The lines filling it, thin as the pen draws them; and its outline only if that's drawn too.
    if let Some(h) = shape.pen_fill() {
        let stroke = Stroke { width: (line_px * 0.6).max(1.0), ..Stroke::default() };
        for line in super::hatch::lines(shape) {
            if let Some(path) = polyline(&line, m) {
                pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
        if !h.outline {
            return;
        }
    }
    let (width, dash) = match shape.op {
        Op::Cut => (line_px, None),
        Op::Score => (line_px, StrokeDash::new(vec![line_px * 4.0, line_px * 2.5], 0.0)),
        Op::Draw => ((line_px * 0.6).max(1.0), None),
        Op::Perforate { cut, gap } => {
            // The very dashes the blade will cut, bridges and all.
            let stroke = Stroke { width: line_px, ..Stroke::default() };
            for poly in shape.polys() {
                for dash in super::ops::dashes(&poly.cut_points(), poly.closed, cut, gap) {
                    if let Some(path) = polyline(&dash, m) {
                        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                    }
                }
            }
            return;
        }
    };
    let stroke = Stroke { width, dash, ..Stroke::default() };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

/// The shapes shown, `width` × `height` pixels, on a clear background.
pub fn render(design: &Design, width: u32, height: u32, at: &Placement, line_px: f32) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width.max(1), height.max(1))?;
    for s in design.shapes.iter().filter(|s| !s.hidden) {
        draw_shape(&mut pixmap, s, at, line_px);
    }
    Some(pixmap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_are_drawn_where_they_are_with_holes_left_open() {
        let mut d = Design::default();
        let mut ring = crate::design::geom::ellipse(40.0, 40.0);
        ring.extend(crate::design::geom::ellipse(20.0, 20.0));
        let id = d.add(Shape::new(Kind::Path { d: ring }, (50.0, 50.0)));
        d.add(Shape::new(Kind::Line { length: 20.0 }, (50.0, 90.0)));
        let at = Placement { scale: 1.0, origin: (0.0, 0.0) };
        let px = render(&d, 100, 100, &at, 2.0).unwrap();
        let alpha = |x: u32, y: u32| px.pixel(x, y).map_or(0, |p| p.alpha());
        assert_eq!(alpha(50, 35), 255, "the ring");
        assert_eq!(alpha(50, 50), 0, "the hole");
        assert_eq!(alpha(5, 5), 0);
        assert_eq!(alpha(50, 90), 255, "the line");
        d.get_mut(id).unwrap().hidden = true;
        let px = render(&d, 100, 100, &at, 2.0).unwrap();
        assert_eq!(px.pixel(50, 35).map_or(0, |p| p.alpha()), 0, "hidden shapes aren't drawn");
    }

    #[test]
    fn folds_are_dashed_and_only_cut_shapes_are_filled() {
        let mut d = Design::default();
        let square = d.add(Shape::new(Kind::Rect { w: 40.0, h: 40.0, corner: 0.0 }, (50.0, 50.0)));
        let fold = d.add(Shape { op: Op::Score, ..Shape::new(Kind::Line { length: 80.0 }, (50.0, 90.0)) });
        let at = Placement { scale: 1.0, origin: (0.0, 0.0) };
        let px = render(&d, 100, 100, &at, 2.0).unwrap();
        let alpha = |px: &Pixmap, x: u32, y: u32| px.pixel(x, y).map_or(0, |p| p.alpha());
        assert_eq!(alpha(&px, 50, 50), 255, "cut out, so filled");
        // Along the fold, some of the line is drawn and some left out.
        let along: Vec<u8> = (12..88).map(|x| alpha(&px, x, 90)).collect();
        assert!(along.contains(&255) && along.contains(&0), "{along:?}");
        // A fold over the piece it folds still shows, in a darker shade of the same colour.
        let mut over = Design::default();
        let card = over.add(Shape::new(Kind::Rect { w: 80.0, h: 80.0, corner: 0.0 }, (50.0, 50.0)));
        let crease = over.add(Shape { op: Op::Score, ..Shape::new(Kind::Line { length: 80.0 }, (50.0, 50.0)) });
        over.get_mut(crease).unwrap().colour = over.get(card).unwrap().colour;
        let px = render(&over, 100, 100, &at, 2.0).unwrap();
        let rgb = |x: u32, y: u32| px.pixel(x, y).map(|p| (p.red(), p.green(), p.blue())).unwrap();
        assert!((12..88).any(|x| rgb(x, 50) != rgb(x, 30)), "the fold shows over the card");
        assert_eq!(fold_colour([255, 255, 255]), [102, 102, 102]);
        assert_eq!(fold_colour([0, 0, 0]), [153, 153, 153]);
        d.get_mut(square).unwrap().op = Op::Score;
        d.get_mut(fold).unwrap().op = Op::Draw;
        let px = render(&d, 100, 100, &at, 2.0).unwrap();
        assert_eq!(alpha(&px, 50, 50), 0, "a fold round a square leaves it empty");
        assert!((12..88).all(|x| alpha(&px, x, 90) > 0), "a pen line is whole");
    }

    #[test]
    fn perforations_show_the_dashes_that_are_cut() {
        let mut d = Design::default();
        // 50 mm from x = 25 to 75, in 4 mm cuts and 2 mm bridges: 9 cuts, each a little shorter.
        d.add(Shape { op: Op::Perforate { cut: 4.0, gap: 2.0 }, ..Shape::new(Kind::Line { length: 50.0 }, (50.0, 50.0)) });
        let at = Placement { scale: 4.0, origin: (0.0, 0.0) };
        let px = render(&d, 400, 400, &at, 2.0).unwrap();
        let alpha = |x: f64| px.pixel((x * 4.0) as u32, 200).map_or(0, |p| p.alpha());
        assert!(alpha(27.0) > 0 && alpha(30.0) == 0 && alpha(33.0) > 0, "cut, bridge, cut");
        assert!(alpha(73.0) > 0 && alpha(70.0) == 0, "and a cut at the far end");
    }

    #[test]
    fn pictures_are_drawn_where_they_are_without_their_background() {
        use crate::design::picture::{self, Background, Picture, Removal};
        // 40 × 20 pixels at 1 mm each: white, with red on the right.
        let red = |x: u32, y: u32| (22..38).contains(&x) && (2..18).contains(&y);
        let img = image::RgbaImage::from_fn(40, 20, |x, y| image::Rgba(if red(x, y) { [200, 0, 0, 255] } else { [255, 255, 255, 255] }));
        let mut p = Picture::from_bytes(picture::tests::png(&img, Some(crate::design::MM_PER_INCH))).unwrap();
        p.background = Background { remove: Removal::Edges, ..Background::default() };
        let mut d = Design::default();
        let id = d.add(Shape::new(Kind::Image(p), (50.0, 50.0)));
        // Drawn at 2 pixels a millimetre: the picture covers 60–140 across and 80–120 down.
        let at = Placement { scale: 2.0, origin: (0.0, 0.0) };
        let px = render(&d, 200, 200, &at, 2.0).unwrap();
        let rgba = |x: u32, y: u32| px.pixel(x, y).map(|p| (p.red(), p.alpha()));
        assert_eq!(rgba(120, 100), Some((200, 255)), "the red half");
        assert_eq!(rgba(70, 100), Some((0, 0)), "the white is taken out");
        assert_eq!(rgba(120, 130), Some((0, 0)), "nothing below it");
        // Turned a quarter, it stands up.
        d.get_mut(id).unwrap().rotation = 90.0;
        let px = render(&d, 200, 200, &at, 2.0).unwrap();
        assert_eq!(px.pixel(100, 130).map(|p| p.alpha()), Some(255));
        // Drawn small, it comes from a smaller copy, and still shows.
        let small = Placement { scale: 0.1, origin: (0.0, 0.0) };
        let px = render(&d, 20, 20, &small, 1.0).unwrap();
        assert!(px.pixel(5, 6).is_some_and(|p| p.alpha() > 0));
    }
}
