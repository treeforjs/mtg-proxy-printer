//! Pattern fills for printed shapes: stripes, dots, checks, plaid, zigzags and glitter drawn
//! in code, or a picture of your own, repeated over the shape's colour. One repeat is drawn
//! at the resolution it's shown or printed at, then tiled across the shape, sized and turned
//! with it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use tiny_skia::{FillRule, FilterQuality, Paint, PathBuilder, Pixmap, SpreadMode, Stroke, Transform};

use super::Shape;
use super::geom::Affine;

/// What repeats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    Stripes,
    Dots,
    Checks,
    Plaid,
    Zigzag,
    Glitter,
    /// A picture of your own, repeated.
    Picture,
}

impl Style {
    pub const ALL: [Style; 7] = [Style::Stripes, Style::Dots, Style::Checks, Style::Plaid, Style::Zigzag, Style::Glitter, Style::Picture];

    pub fn label(self) -> &'static str {
        match self {
            Style::Stripes => "Stripes",
            Style::Dots => "Dots",
            Style::Checks => "Checks",
            Style::Plaid => "Plaid",
            Style::Zigzag => "Zigzag",
            Style::Glitter => "Glitter",
            Style::Picture => "Picture",
        }
    }
}

/// A pattern over a shape's colour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    pub style: Style,
    /// The pattern's own colour, over the shape's.
    pub colour: [u8; 3],
    /// How far one repeat goes across, in millimetres.
    pub size: f64,
    /// Turned clockwise, in degrees, on top of the shape's own turn.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub angle: f64,
    /// For a picture: the file it's in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<PathBuf>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// The smallest and largest repeat, in millimetres.
pub const SIZES: std::ops::RangeInclusive<f64> = 1.0..=300.0;
/// The most pixels across one repeat drawn in code: past this it's drawn smaller and
/// stretched, which a smooth pattern doesn't show.
const MAX_TILE_PX: f64 = 1024.0;
/// The most pixels across a picture is kept at.
const MAX_PICTURE_PX: u32 = 2048;

impl Pattern {
    /// A new pattern of this style, in white over the shape's colour unless that's light.
    pub fn new(style: Style, under: [u8; 3]) -> Self {
        let light = under.iter().map(|&c| u32::from(c)).sum::<u32>() > 600;
        let colour = if light { [0x2E, 0x36, 0x3A] } else { [255, 255, 255] };
        let size = match style {
            Style::Stripes | Style::Checks | Style::Zigzag => 10.0,
            Style::Dots => 8.0,
            Style::Plaid => 24.0,
            Style::Glitter => 15.0,
            Style::Picture => 30.0,
        };
        Self { style, colour, size, angle: 0.0, picture: None }
    }
}

fn paint_of(colour: [u8; 3], alpha: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(colour[0], colour[1], colour[2], alpha);
    p.anti_alias = true;
    p
}

/// A little random number generator (SplitMix64), so glitter sparkles the same every time.
struct Sparkle(u64);

impl Sparkle {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// One repeat of a pattern drawn in code, `px` pixels square, clear where the shape's own
/// colour shows through.
pub fn tile(style: Style, colour: [u8; 3], px: u32) -> Option<Pixmap> {
    let mut pm = Pixmap::new(px.max(2), px.max(2))?;
    let s = f64::from(pm.width());
    let id = Transform::identity();
    let rect = |pm: &mut Pixmap, x: f64, y: f64, w: f64, h: f64, alpha: u8| {
        if let Some(r) = tiny_skia::Rect::from_xywh((x * s) as f32, (y * s) as f32, (w * s) as f32, (h * s) as f32) {
            pm.fill_rect(r, &paint_of(colour, alpha), id, None);
        }
    };
    let dot = |pm: &mut Pixmap, x: f64, y: f64, r: f64, c: [u8; 3], alpha: u8| {
        if let Some(path) = PathBuilder::from_circle((x * s) as f32, (y * s) as f32, (r * s) as f32) {
            pm.fill_path(&path, &paint_of(c, alpha), FillRule::Winding, id, None);
        }
    };
    match style {
        Style::Stripes => rect(&mut pm, 0.0, 0.0, 0.5, 1.0, 255),
        Style::Dots => {
            // A dot in the middle and a quarter in each corner: rows of dots, each row half
            // a dot along from the last.
            for (x, y) in [(0.5, 0.5), (0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                dot(&mut pm, x, y, 0.2, colour, 255);
            }
        }
        Style::Checks => {
            rect(&mut pm, 0.0, 0.0, 0.5, 0.5, 255);
            rect(&mut pm, 0.5, 0.5, 0.5, 0.5, 255);
        }
        Style::Plaid => {
            // Wide bands across and down, see-through so they cross darker, and a thin line
            // each way between them.
            rect(&mut pm, 0.1, 0.0, 0.3, 1.0, 110);
            rect(&mut pm, 0.0, 0.1, 1.0, 0.3, 110);
            rect(&mut pm, 0.68, 0.0, 0.04, 1.0, 200);
            rect(&mut pm, 0.0, 0.68, 1.0, 0.04, 200);
        }
        Style::Zigzag => {
            let mut pb = PathBuilder::new();
            pb.move_to(-0.25 * s as f32, 0.6 * s as f32);
            for (k, y) in
                [(0.0, 0.35), (0.25, 0.6), (0.5, 0.35), (0.75, 0.6), (1.0, 0.35), (1.25, 0.6)].map(|(x, y)| ((x * s) as f32, (y * s) as f32))
            {
                pb.line_to(k, y);
            }
            if let Some(path) = pb.finish() {
                let stroke = Stroke { width: (0.12 * s) as f32, line_join: tiny_skia::LineJoin::Miter, ..Stroke::default() };
                pm.stroke_path(&path, &paint_of(colour, 255), &stroke, id, None);
            }
        }
        Style::Glitter => {
            // Specks of the colour and of white, big and small, some faint; each drawn again
            // across the edges it overlaps, so the repeat doesn't show.
            let mut rng = Sparkle(0x5EED);
            for _ in 0..420 {
                let (x, y) = (rng.next(), rng.next());
                let r = 0.006 + 0.022 * rng.next() * rng.next();
                let white = rng.next() < 0.3;
                let alpha = (120.0 + 135.0 * rng.next()) as u8;
                let c = if white { [255, 255, 255] } else { colour };
                for dx in [-1.0, 0.0, 1.0] {
                    for dy in [-1.0, 0.0, 1.0] {
                        dot(&mut pm, x + dx, y + dy, r, c, alpha);
                    }
                }
            }
        }
        Style::Picture => return None,
    }
    Some(pm)
}

/// A picture file, read once and kept, made smaller if it's huge. None when it can't be
/// read: the shape then shows its colour alone.
pub fn picture(path: &Path) -> Option<Arc<Pixmap>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Option<Arc<Pixmap>>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Mutex::default);
    if let Some(p) = cache.lock().ok().and_then(|c| c.get(path).cloned()) {
        return p;
    }
    let read = || -> Option<Arc<Pixmap>> {
        let mut img = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
        if img.width().max(img.height()) > MAX_PICTURE_PX {
            img = img.resize(MAX_PICTURE_PX, MAX_PICTURE_PX, image::imageops::FilterType::Triangle);
        }
        let rgba = img.to_rgba8();
        let mut pm = Pixmap::new(rgba.width(), rgba.height())?;
        for (px, src) in pm.pixels_mut().iter_mut().zip(rgba.pixels()) {
            let [r, g, b, a] = src.0;
            *px = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
        }
        Some(Arc::new(pm))
    };
    let p = read();
    if let Ok(mut c) = cache.lock() {
        c.insert(path.to_owned(), p.clone());
    }
    p
}

/// Whether the pattern's picture can't be read (moved or deleted, say).
pub fn picture_missing(p: &Pattern) -> bool {
    p.style == Style::Picture && p.picture.as_deref().is_none_or(|f| picture(f).is_none())
}

/// Paint the shape's pattern over `path`, already filled with its colour. `m` takes the
/// shape's place (on the mat, or on what it was flattened into) to pixels.
pub fn paint(pixmap: &mut Pixmap, path: &tiny_skia::Path, rule: FillRule, shape: &Shape, m: &Affine) {
    let Some(p) = &shape.pattern else { return };
    let size = p.size.clamp(*SIZES.start(), *SIZES.end());
    let drawn: Arc<Pixmap>;
    let tile = match (p.style, &p.picture) {
        (Style::Picture, Some(file)) => match picture(file) {
            Some(pic) => pic,
            None => return,
        },
        (Style::Picture, None) => return,
        (style, _) => {
            let px = (size * m.scale_factor()).clamp(4.0, MAX_TILE_PX).round() as u32;
            let Some(t) = tile(style, p.colour, px) else { return };
            drawn = Arc::new(t);
            drawn
        }
    };
    // Pixels of the repeat to millimetres, turned, then to the shape's middle.
    let per_px = size / f64::from(tile.width().max(1));
    let to_px = Affine::scale(per_px, per_px).then(&Affine::rotate(shape.rotation + p.angle)).then(&Affine::translate(shape.x, shape.y)).then(m);
    let [a, b, c, d, e, f] = to_px.0;
    let shader = tiny_skia::Pattern::new(
        tile.as_ref().as_ref(),
        SpreadMode::Repeat,
        FilterQuality::Bilinear,
        1.0,
        Transform::from_row(a as f32, b as f32, c as f32, d as f32, e as f32, f as f32),
    );
    let paint = Paint { shader, anti_alias: true, ..Paint::default() };
    pixmap.fill_path(path, &paint, rule, Transform::identity(), None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::render::{self, Placement};
    use crate::design::{Design, Kind};

    const RED: [u8; 3] = [200, 20, 20];
    const WHITE: [u8; 3] = [255, 255, 255];

    fn square_with(pattern: Pattern) -> Design {
        let mut d = Design::default();
        let id = d.add(Shape::new(Kind::Rect { w: 40.0, h: 40.0, corner: 0.0 }, (50.0, 50.0)));
        let s = d.get_mut(id).unwrap();
        s.colour = RED;
        s.pattern = Some(pattern);
        d
    }

    fn rgb(px: &Pixmap, x: u32, y: u32) -> [u8; 3] {
        let c = px.pixel(x, y).unwrap().demultiply();
        [c.red(), c.green(), c.blue()]
    }

    #[test]
    fn every_pattern_draws_something_and_leaves_room_for_the_colour() {
        for style in Style::ALL.into_iter().filter(|s| *s != Style::Picture) {
            let t = tile(style, WHITE, 64).unwrap();
            let covered = t.pixels().iter().filter(|p| p.alpha() > 0).count();
            assert!(covered > 64 * 64 / 20, "{style:?} draws: {covered}");
            assert!(covered < 64 * 64, "{style:?} leaves gaps");
        }
        assert!(tile(Style::Picture, WHITE, 64).is_none());
    }

    #[test]
    fn stripes_repeat_at_their_size_and_turn_with_their_angle() {
        let mut p = Pattern::new(Style::Stripes, RED);
        assert_eq!(p.colour, WHITE, "white shows on red");
        p.size = 10.0;
        let at = Placement { scale: 2.0, origin: (0.0, 0.0) };
        let px = render::render(&square_with(p.clone()), 200, 200, &at, 1.0).unwrap();
        // The square's middle is at 100 px; a stripe 5 mm (10 px) wide starts there.
        assert_eq!(rgb(&px, 104, 100), WHITE);
        assert_eq!(rgb(&px, 114, 100), RED);
        assert_eq!(rgb(&px, 124, 100), WHITE);
        assert_eq!(rgb(&px, 104, 130), WHITE, "the same all the way down");
        // Outside the square, nothing.
        assert_eq!(px.pixel(20, 20).unwrap().alpha(), 0);
        // Turned a quarter, the stripes go across.
        p.angle = 90.0;
        let px = render::render(&square_with(p), 200, 200, &at, 1.0).unwrap();
        assert_ne!(rgb(&px, 100, 104), rgb(&px, 100, 114));
        assert_eq!(rgb(&px, 90, 104), rgb(&px, 120, 104));
    }

    #[test]
    fn a_picture_repeats_and_a_missing_one_leaves_the_colour() {
        let dir = std::env::temp_dir().join(format!("pattern-picture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tile.png");
        // Green on the left half, blue on the right.
        let img = image::RgbaImage::from_fn(20, 10, |x, _| if x < 10 { image::Rgba([0, 200, 0, 255]) } else { image::Rgba([0, 0, 200, 255]) });
        img.save(&file).unwrap();
        let mut p = Pattern::new(Style::Picture, RED);
        p.picture = Some(file.clone());
        p.size = 20.0;
        assert!(!picture_missing(&p));
        let at = Placement { scale: 1.0, origin: (0.0, 0.0) };
        let px = render::render(&square_with(p.clone()), 100, 100, &at, 1.0).unwrap();
        assert_eq!(rgb(&px, 55, 52), [0, 200, 0]);
        assert_eq!(rgb(&px, 65, 52), [0, 0, 200]);
        assert_eq!(rgb(&px, 35, 52), [0, 200, 0], "and again 20 mm before");
        p.picture = Some(dir.join("gone.png"));
        assert!(picture_missing(&p));
        let px = render::render(&square_with(p), 100, 100, &at, 1.0).unwrap();
        assert_eq!(rgb(&px, 55, 52), RED);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn patterns_print() {
        let mut d = square_with(Pattern { style: Style::Checks, colour: WHITE, size: 10.0, angle: 0.0, picture: None });
        d.material = crate::design::Material { w: 215.9, h: 279.4 };
        d.shapes[0].print = true;
        let page = crate::design::print::page(&d, &crate::layout::LayoutSettings::default()).unwrap();
        let (img, b) = crate::design::print::image(&d, &page, crate::design::print::DPI).unwrap();
        let per_mm = crate::design::print::DPI / 25.4;
        let at = |x: f64, y: f64| rgb(&img, ((x - b.x0) * per_mm) as u32, ((y - b.y0) * per_mm) as u32);
        assert_eq!(at(52.0, 52.0), WHITE);
        assert_eq!(at(57.0, 52.0), RED);
        assert_eq!(at(57.0, 57.0), WHITE);
    }

    #[test]
    fn a_pattern_saves_and_loads_and_plain_shapes_dont_mention_it() {
        let mut p = Pattern::new(Style::Glitter, [250, 240, 200]);
        assert_ne!(p.colour, WHITE, "a dark pattern on a light colour");
        p.angle = 30.0;
        let d = square_with(p);
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"style\":\"glitter\""), "{json}");
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back, d);
        let plain = serde_json::to_string(&Shape::new(Kind::Ellipse { w: 1.0, h: 1.0 }, (0.0, 0.0))).unwrap();
        assert!(!plain.contains("pattern"), "{plain}");
    }
}
