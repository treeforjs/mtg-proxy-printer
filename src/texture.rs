//! Textured foil: grooves pressed into foil card stock by a stylus (or an empty pen) in the
//! cutter's pen holder, lined up with the print by the registration marks, so the foil
//! catches the light the way a textured foil card does. The grooves follow the shapes in each
//! card's art, or make a pattern of their own, or both, over the whole card or only part of
//! it, such as its gold.

use std::collections::HashMap;
use std::path::Path as FilePath;

use image::{RgbaImage, imageops};
use serde::{Deserialize, Serialize};

use crate::cutpaths::{self, Path, Point};
use crate::cutter::CutJob;
use crate::cutter::gpgl::CutSettings;
use crate::layout::PageLayout;
use crate::materials::{self, Material};
use crate::project::Project;

/// Pixels per millimetre the art is read at: finer than a stylus groove.
const RES: f64 = 5.0;
/// How finely pattern lines are followed, in millimetres.
const STEP: f64 = 0.25;
/// Grooves shorter than this aren't worth the stylus going down.
const MIN_GROOVE_MM: f64 = 1.2;

/// A pattern pressed over the area, as well as (or instead of) the art's shapes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pattern {
    #[default]
    None,
    Lines,
    Crosshatch,
    Waves,
    Rings,
    Rays,
    Swirl,
    /// Little curves that wind into each other, like hammered metal.
    Hammered,
}

impl Pattern {
    pub const ALL: [Pattern; 8] =
        [Pattern::None, Pattern::Lines, Pattern::Crosshatch, Pattern::Waves, Pattern::Rings, Pattern::Rays, Pattern::Swirl, Pattern::Hammered];

    pub fn label(self) -> &'static str {
        match self {
            Pattern::None => "None",
            Pattern::Lines => "Lines",
            Pattern::Crosshatch => "Crosshatch",
            Pattern::Waves => "Waves",
            Pattern::Rings => "Rings",
            Pattern::Rays => "Rays",
            Pattern::Swirl => "Swirl",
            Pattern::Hammered => "Hammered",
        }
    }

    /// Whether the pattern runs at an angle that can be changed.
    pub fn has_angle(self) -> bool {
        matches!(self, Pattern::Lines | Pattern::Crosshatch | Pattern::Waves)
    }
}

/// Which part of the card the grooves go in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Area {
    #[default]
    Card,
    /// Where the card's colour is gold, such as a gleaming gold frame.
    Gold,
    /// Inside the art box of a standard frame.
    Art,
    /// Outside the art box: the frame.
    Frame,
}

impl Area {
    pub const ALL: [Area; 4] = [Area::Card, Area::Gold, Area::Art, Area::Frame];

    pub fn label(self) -> &'static str {
        match self {
            Area::Card => "Whole card",
            Area::Gold => "Gold areas",
            Area::Art => "Art box",
            Area::Frame => "Frame",
        }
    }
}

/// How a foil goes on the cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// A clear self-adhesive laminate smoothed over the printed cards, which show through it.
    Laminate,
    /// The cards printed straight onto the foil.
    Stock,
    /// Foil card pressed and cut on its own, from the mat's corner, with each card printed
    /// on clear sticker paper and stuck on top.
    Sticker,
}

impl Method {
    pub const ALL: [Method; 3] = [Method::Laminate, Method::Stock, Method::Sticker];

    /// The heading the foils that go on this way are listed under.
    pub fn heading(self) -> &'static str {
        match self {
            Method::Laminate => "Over the print",
            Method::Stock => "Printed on",
            Method::Sticker => "Under a clear sticker",
        }
    }

    /// Whether the texture is lined up with marks printed on the sheet, rather than pressed
    /// from the mat's corner.
    pub fn reads_marks(self) -> bool {
        self != Method::Sticker
    }
}

/// The foil the cards are textured on. The stylus settings each starts with, and the
/// material its cards are cut as, are places to start from: try them on a spare piece.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Foil {
    /// Projects from before there was a choice of foils named only how it went on: they're
    /// read as this, `MetallicStock` or `GoldMirror` (see `crate::fileformat`).
    #[default]
    HoloLaminate,
    SparkleLaminate,
    ShatterLaminate,
    GoldLaminate,
    ClearLaminate,
    MetallicStock,
    HoloStickerPaper,
    GoldMirror,
    SilverMirror,
    HoloCard,
}

impl Foil {
    pub const ALL: [Foil; 10] = [
        Foil::HoloLaminate,
        Foil::SparkleLaminate,
        Foil::ShatterLaminate,
        Foil::GoldLaminate,
        Foil::ClearLaminate,
        Foil::MetallicStock,
        Foil::HoloStickerPaper,
        Foil::GoldMirror,
        Foil::SilverMirror,
        Foil::HoloCard,
    ];

    pub fn method(self) -> Method {
        match self {
            Foil::HoloLaminate | Foil::SparkleLaminate | Foil::ShatterLaminate | Foil::GoldLaminate | Foil::ClearLaminate => Method::Laminate,
            Foil::MetallicStock | Foil::HoloStickerPaper => Method::Stock,
            Foil::GoldMirror | Foil::SilverMirror | Foil::HoloCard => Method::Sticker,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Foil::HoloLaminate => "Holographic laminate",
            Foil::SparkleLaminate => "Sparkle laminate",
            Foil::ShatterLaminate => "Shattered glass laminate",
            Foil::GoldLaminate => "Gold laminate",
            Foil::ClearLaminate => "Clear gloss laminate",
            Foil::MetallicStock => "Metallic card stock",
            Foil::HoloStickerPaper => "Holographic sticker paper",
            Foil::GoldMirror => "Gold mirror card",
            Foil::SilverMirror => "Silver mirror card",
            Foil::HoloCard => "Holographic card",
        }
    }

    /// The name the command line takes.
    pub fn name(self) -> &'static str {
        match self {
            Foil::HoloLaminate => "holo-laminate",
            Foil::SparkleLaminate => "sparkle-laminate",
            Foil::ShatterLaminate => "shatter-laminate",
            Foil::GoldLaminate => "gold-laminate",
            Foil::ClearLaminate => "clear-laminate",
            Foil::MetallicStock => "metallic-stock",
            Foil::HoloStickerPaper => "holo-sticker-paper",
            Foil::GoldMirror => "gold-mirror",
            Foil::SilverMirror => "silver-mirror",
            Foil::HoloCard => "holo-card",
        }
    }

    /// What it is, in a sentence.
    pub fn about(self) -> &'static str {
        match self {
            Foil::HoloLaminate => {
                "A clear self-adhesive laminate with a rainbow sheen, over the printed cards: the art shows through, and the grooves flash with colour."
            }
            Foil::SparkleLaminate => "A clear self-adhesive laminate scattered with tiny glints, like glitter or stars, over the printed cards.",
            Foil::ShatterLaminate => "A clear self-adhesive laminate with a cracked-glass sparkle, over the printed cards.",
            Foil::GoldLaminate => {
                "A clear self-adhesive holographic laminate with a gold tint, over the printed cards: for gold frames and gleaming gold."
            }
            Foil::ClearLaminate => {
                "A plain clear gloss laminate with no rainbow, over the printed cards: only the grooves catch the light, like an etched foil."
            }
            Foil::MetallicStock => {
                "The cards printed straight onto metallic or pearl card stock made for inkjet printers: the pale parts of the art shimmer, and there's no foil to add."
            }
            Foil::HoloStickerPaper => {
                "The cards printed on inkjet holographic sticker paper, stuck whole onto plain card stock: the pale parts of the art turn holographic."
            }
            Foil::GoldMirror => "Gold mirror card pressed and cut on its own, with each card printed on clear sticker paper and stuck on top.",
            Foil::SilverMirror => "Silver mirror card pressed and cut on its own, with each card printed on clear sticker paper and stuck on top.",
            Foil::HoloCard => "Rainbow holographic card pressed and cut on its own, with each card printed on clear sticker paper and stuck on top.",
        }
    }

    /// The steps, in order.
    pub fn steps(self) -> Vec<String> {
        let noun = self.label().to_lowercase();
        let steps: Vec<String> = match self.method() {
            Method::Laminate => vec![
                "Print the sheet and let the ink dry.".into(),
                format!("Smooth the {noun} over the cards, trimmed to keep it off the marks."),
                "Press the texture.".into(),
                "Without moving the mat, cut the sheet.".into(),
            ],
            Method::Stock => {
                let mut steps = vec![format!("Print the sheet on the {noun} and let it dry well.")];
                if self == Foil::HoloStickerPaper {
                    steps.push("Stick it whole onto card stock the same size, smoothing out any bubbles.".into());
                }
                steps.push(format!("Press the texture. If the cutter can't read marks printed on the {noun}, this way won't do for it."));
                steps.push("Without moving the mat, cut the sheet.".into());
                steps
            }
            Method::Sticker => vec![
                format!("Put {noun} the size of the paper in the mat's top-left corner, against the guide."),
                "Press the texture.".into(),
                "Without moving the mat, cut the foil cards.".into(),
                "Print the sheet on clear sticker paper and cut it as usual.".into(),
                "Stick each card on its foil card, edges lined up.".into(),
            ],
        };
        steps
    }

    /// The stylus's force, speed and passes to start from, in tool holder `holder`.
    pub fn starting_stylus(self, holder: u32) -> Stylus {
        let (force, speed) = match self.method() {
            Method::Laminate if self == Foil::ClearLaminate => (11, 5),
            Method::Laminate => (10, 5),
            // The printed coat cracks if it's pressed hard and fast.
            Method::Stock if self == Foil::MetallicStock => (8, 4),
            Method::Stock => (10, 5),
            Method::Sticker if self == Foil::HoloCard => (14, 5),
            Method::Sticker => (16, 5),
        };
        Stylus { force, speed, tool_holder: holder, passes: 1 }
    }

    /// The material its cards are cut as: the sheet, for a foil over or under the print, or
    /// the foil cards, for one under a sticker.
    pub fn material(self) -> &'static str {
        match self {
            Foil::MetallicStock => "card-stock",
            Foil::GoldMirror | Foil::SilverMirror | Foil::HoloCard => "card-stock-foil",
            _ => "card-stock-laminated",
        }
    }

    /// A foil by its name on the command line, or by how it went on before there was a
    /// choice of foils.
    pub fn from_name(name: &str) -> Option<Foil> {
        match name {
            "laminate" => Some(Foil::HoloLaminate),
            "stock" => Some(Foil::MetallicStock),
            "sticker" => Some(Foil::GoldMirror),
            _ => Foil::ALL.into_iter().find(|f| f.name() == name),
        }
    }
}

/// The stylus's force, speed and passes as you've set them for one foil, kept with the
/// computer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tuned {
    pub foil: Foil,
    pub force: u32,
    pub speed: u32,
    pub passes: u32,
}

/// The stylus to press `foil` with: as you set it for that foil, or as it starts, in the tool
/// holder `stylus` is in.
pub fn stylus_for(foil: Foil, stylus: &Stylus, tuned: &[Tuned]) -> Stylus {
    let start = foil.starting_stylus(stylus.tool_holder);
    match tuned.iter().find(|t| t.foil == foil) {
        Some(t) => Stylus { force: t.force, speed: t.speed, passes: t.passes, ..start },
        None => start,
    }
}

/// Keep `s` as the stylus for `foil`, forgetting it once it's back to how the foil starts.
pub fn tune(tuned: &mut Vec<Tuned>, foil: Foil, s: &Stylus) {
    tuned.retain(|t| t.foil != foil);
    let start = foil.starting_stylus(s.tool_holder);
    if (s.force, s.speed, s.passes) != (start.force, start.speed, start.passes) {
        tuned.push(Tuned { foil, force: s.force, speed: s.speed, passes: s.passes });
    }
}

/// How a project's cards are textured.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Texture {
    /// How the foil goes on.
    pub foil: Foil,
    /// Grooves along the edges of the shapes in the art.
    pub follow_art: bool,
    /// How many of the art's edges: 1, only the strongest, to 10.
    pub detail: u32,
    pub pattern: Pattern,
    /// Between the pattern's lines, in millimetres.
    pub spacing: f64,
    /// The pattern's angle, in degrees anticlockwise.
    pub angle: f64,
    pub area: Area,
    /// Kept clear inside the cut line, in millimetres.
    pub margin: f64,
}

impl Default for Texture {
    fn default() -> Self {
        Self::textured_foil()
    }
}

impl Texture {
    /// Like a gleaming gold card: the gold hammered, with the frame's shapes picked out.
    pub fn gleaming_gold() -> Self {
        Self {
            foil: Foil::default(),
            follow_art: true,
            detail: 4,
            pattern: Pattern::Hammered,
            spacing: 1.4,
            angle: 0.0,
            area: Area::Gold,
            margin: 1.0,
        }
    }

    /// Like a textured foil card: the shapes of the art raised all over the card.
    pub fn textured_foil() -> Self {
        Self { foil: Foil::default(), follow_art: true, detail: 6, pattern: Pattern::None, spacing: 1.5, angle: 45.0, area: Area::Card, margin: 1.0 }
    }

    /// `look`, keeping the foil this one goes on.
    pub fn with_look(&self, look: Texture) -> Texture {
        Texture { foil: self.foil, ..look }
    }

    /// A number that changes when anything about the texture does, to know when grooves
    /// worked out before are out of date.
    pub fn key(&self) -> u64 {
        let text = format!("{self:?}");
        crate::images::fnv1a(text.as_bytes(), 0x7e57)
    }
}

/// The stylus's settings, kept with the computer like the blade's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stylus {
    /// 1–33.
    pub force: u32,
    /// 1–30.
    pub speed: u32,
    pub tool_holder: u32,
    pub passes: u32,
}

impl Default for Stylus {
    fn default() -> Self {
        Self { force: 12, speed: 5, tool_holder: 2, passes: 1 }
    }
}

/// The cutter's settings for pressing: the stylus's force and speed, the blade's calibration
/// and mat, and nothing a blade needs (no offset for a trailing tip, no overcut).
pub fn job_settings(cut: &CutSettings, stylus: &Stylus) -> CutSettings {
    CutSettings {
        force: stylus.force,
        speed: stylus.speed,
        tool_holder: stylus.tool_holder,
        passes: 1,
        autoblade: false,
        blade_offset_mm: 0.0,
        overcut_mm: 0.0,
        ..cut.clone()
    }
}

// ---- reading the card ----

/// A grid of values over the card, `RES` to the millimetre.
#[derive(Clone, Debug)]
struct Grid<T> {
    w: usize,
    h: usize,
    v: Vec<T>,
}

impl<T: Copy + Default> Grid<T> {
    fn new(w: usize, h: usize) -> Self {
        Self { w, h, v: vec![T::default(); w * h] }
    }

    fn at(&self, x: i64, y: i64) -> T {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            return T::default();
        }
        self.v.get(y as usize * self.w + x as usize).copied().unwrap_or_default()
    }

    fn set(&mut self, x: usize, y: usize, value: T) {
        if x < self.w
            && let Some(c) = self.v.get_mut(y * self.w + x)
        {
            *c = value;
        }
    }

    /// The value at the nearest point on the grid: the edge carries on past it.
    fn near(&self, x: i64, y: i64) -> T {
        self.at(x.clamp(0, self.w as i64 - 1), y.clamp(0, self.h as i64 - 1))
    }

    /// The value under a point in millimetres.
    fn at_mm(&self, (x, y): Point) -> T {
        self.at((x * RES).floor() as i64, (y * RES).floor() as i64)
    }
}

/// A card's picture, read across the card itself (not its bleed).
#[derive(Clone, Debug)]
pub struct CardArt {
    rgba: Grid<[u8; 4]>,
}

impl CardArt {
    /// The picture at the card's size, `card_w` × `card_h` millimetres.
    pub fn new(src: &RgbaImage, card_w: f64, card_h: f64) -> Self {
        let (w, h) = src.dimensions();
        let card = if crate::images::has_source_bleed(w, h, card_w, card_h) {
            let bleed = crate::images::SOURCE_BLEED_MM;
            let (sx, sy) = (f64::from(w) / (card_w + 2.0 * bleed), f64::from(h) / (card_h + 2.0 * bleed));
            let (cx, cy) = ((bleed * sx).round() as u32, (bleed * sy).round() as u32);
            imageops::crop_imm(src, cx, cy, w.saturating_sub(2 * cx).max(1), h.saturating_sub(2 * cy).max(1)).to_image()
        } else {
            src.clone()
        };
        let (gw, gh) = (((card_w * RES).round() as u32).max(1), ((card_h * RES).round() as u32).max(1));
        let small = imageops::resize(&card, gw, gh, imageops::FilterType::Triangle);
        let mut rgba = Grid::new(gw as usize, gh as usize);
        for (x, y, p) in small.enumerate_pixels() {
            rgba.set(x as usize, y as usize, p.0);
        }
        Self { rgba }
    }

    pub fn load(path: &FilePath, card_w: f64, card_h: f64) -> Result<Self, String> {
        let img = crate::images::load(path).map_err(|e| e.to_string())?;
        Ok(Self::new(&img, card_w, card_h))
    }

    fn grey(&self) -> Grid<f32> {
        let mut g = Grid::new(self.rgba.w, self.rgba.h);
        for (c, p) in g.v.iter_mut().zip(&self.rgba.v) {
            let [r, gr, b, a] = p.map(f32::from);
            // Transparent corners read as white, outside the card.
            let k = a / 255.0;
            *c = (0.299 * r + 0.587 * gr + 0.114 * b) * k + 255.0 * (1.0 - k);
        }
        g
    }

    /// Where the card is gold: warm yellow, neither grey nor dark, smoothed so the speckles in
    /// a hammered gold don't break it up.
    fn gold(&self) -> Grid<bool> {
        let mut raw = Grid::<f32>::new(self.rgba.w, self.rgba.h);
        for (c, p) in raw.v.iter_mut().zip(&self.rgba.v) {
            *c = if is_gold(*p) { 1.0 } else { 0.0 };
        }
        let smooth = box_blur(&raw, 3);
        let mut out = Grid::new(smooth.w, smooth.h);
        for (c, v) in out.v.iter_mut().zip(&smooth.v) {
            *c = *v >= 0.5;
        }
        out
    }
}

/// Whether a colour is gold: hue between orange and yellow, some colour to it, and light
/// enough to shine.
fn is_gold([r, g, b, a]: [u8; 4]) -> bool {
    if a < 128 {
        return false;
    }
    let (r, g, b) = (f64::from(r) / 255.0, f64::from(g) / 255.0, f64::from(b) / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let chroma = max - min;
    if max < 0.3 || chroma < 0.12 || chroma / max < 0.2 {
        return false;
    }
    let hue = if max == r {
        60.0 * ((g - b) / chroma).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / chroma + 2.0)
    } else {
        60.0 * ((r - g) / chroma + 4.0)
    };
    (28.0..=62.0).contains(&hue)
}

/// Each value the mean of the square `radius` around it.
fn box_blur(g: &Grid<f32>, radius: i64) -> Grid<f32> {
    let pass = |src: &Grid<f32>, across: bool| {
        let mut out = Grid::new(src.w, src.h);
        let n = (2 * radius + 1) as f32;
        for y in 0..src.h as i64 {
            for x in 0..src.w as i64 {
                let sum: f32 = (-radius..=radius).map(|d| if across { src.at(x + d, y) } else { src.at(x, y + d) }).sum();
                out.set(x as usize, y as usize, sum / n);
            }
        }
        out
    };
    pass(&pass(g, true), false)
}

/// The art box of a standard card frame, in millimetres on a card `w` × `h`.
pub(crate) fn art_box(w: f64, h: f64) -> (f64, f64, f64, f64) {
    let (kx, ky) = (w / 63.0, h / 88.0);
    (5.3 * kx, 10.0 * ky, 57.7 * kx, 48.5 * ky)
}

/// Where grooves may go: inside the card by the margin, in the chosen area.
fn area_mask(art: Option<&CardArt>, w: f64, h: f64, radius: f64, t: &Texture) -> Grid<bool> {
    let (gw, gh) = (((w * RES).round() as usize).max(1), ((h * RES).round() as usize).max(1));
    let gold = match (t.area, art) {
        (Area::Gold, Some(a)) => Some(a.gold()),
        _ => None,
    };
    let (ax0, ay0, ax1, ay1) = art_box(w, h);
    let m = t.margin.max(0.0);
    let r = (radius - m).max(0.0);
    let mut out = Grid::new(gw, gh);
    for y in 0..gh {
        for x in 0..gw {
            let p = ((x as f64 + 0.5) / RES, (y as f64 + 0.5) / RES);
            if !in_rounded(p, m, m, w - m, h - m, r) {
                continue;
            }
            let in_art = (ax0..=ax1).contains(&p.0) && (ay0..=ay1).contains(&p.1);
            let ok = match t.area {
                Area::Card => true,
                Area::Gold => gold.as_ref().is_some_and(|g| g.at(x as i64, y as i64)),
                Area::Art => in_art,
                Area::Frame => !in_art,
            };
            out.set(x, y, ok);
        }
    }
    out
}

fn in_rounded((x, y): Point, x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> bool {
    if x < x0 || y < y0 || x > x1 || y > y1 {
        return false;
    }
    let cx = x.clamp(x0 + r, x1 - r);
    let cy = y.clamp(y0 + r, y1 - r);
    (x - cx).hypot(y - cy) <= r + 1e-9
}

// ---- the art's shapes ----

/// The edges of the shapes in the art, as lines in millimetres: Canny's method, with the
/// strongest `detail` tenths or so of the edges kept.
fn art_edges(art: &CardArt, detail: u32, mask: &Grid<bool>) -> Vec<Path> {
    let grey = art.grey();
    let blurred = gaussian(&grey);
    let (w, h) = (blurred.w, blurred.h);
    let mut mag = Grid::<f32>::new(w, h);
    let mut dir = Grid::<u8>::new(w, h);
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            let p = |dx: i64, dy: i64| blurred.near(x + dx, y + dy);
            let gx = (p(1, -1) + 2.0 * p(1, 0) + p(1, 1)) - (p(-1, -1) + 2.0 * p(-1, 0) + p(-1, 1));
            let gy = (p(-1, 1) + 2.0 * p(0, 1) + p(1, 1)) - (p(-1, -1) + 2.0 * p(0, -1) + p(1, -1));
            mag.set(x as usize, y as usize, gx.hypot(gy));
            // 0: across, 1: down-right diagonal, 2: down, 3: up-right diagonal.
            let a = gy.atan2(gx).to_degrees().rem_euclid(180.0);
            let d = if !(22.5..157.5).contains(&a) {
                0
            } else if a < 67.5 {
                1
            } else if a < 112.5 {
                2
            } else {
                3
            };
            dir.set(x as usize, y as usize, d);
        }
    }
    // Thin each edge to its crest.
    let mut thin = Grid::<f32>::new(w, h);
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            let m = mag.at(x, y);
            if m <= 0.0 || !mask.at(x, y) {
                continue;
            }
            let (dx, dy) = match dir.at(x, y) {
                0 => (1, 0),
                1 => (1, 1),
                2 => (0, 1),
                _ => (1, -1),
            };
            if m >= mag.at(x + dx, y + dy) && m >= mag.at(x - dx, y - dy) {
                thin.set(x as usize, y as usize, m);
            }
        }
    }
    // Keep the strongest: a share of the crests that grows with the detail, and never the
    // faint ones a flat picture's noise makes.
    let mut crests: Vec<f32> = thin.v.iter().copied().filter(|v| *v > 0.0).collect();
    if crests.is_empty() {
        return Vec::new();
    }
    crests.sort_by(f32::total_cmp);
    let keep = (0.03 * f64::from(detail.clamp(1, 10))).min(0.6);
    let at = ((crests.len() as f64) * (1.0 - keep)) as usize;
    let high = crests.get(at.min(crests.len() - 1)).copied().unwrap_or(f32::MAX).max(60.0);
    let low = high * 0.45;
    // Grow from the strong crests along the weaker ones they touch.
    let mut edge = Grid::<bool>::new(w, h);
    let mut stack: Vec<(i64, i64)> = Vec::new();
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            if thin.at(x, y) >= high && !edge.at(x, y) {
                edge.set(x as usize, y as usize, true);
                stack.push((x, y));
                while let Some((cx, cy)) = stack.pop() {
                    for (nx, ny) in neighbours(cx, cy) {
                        if !edge.at(nx, ny) && thin.at(nx, ny) >= low {
                            edge.set(nx as usize, ny as usize, true);
                            stack.push((nx, ny));
                        }
                    }
                }
            }
        }
    }
    trace(&edge).into_iter().map(|p| simplify(&smooth(&simplify(&p, 0.08)), 0.04)).filter(|p| length(p) >= MIN_GROOVE_MM).collect()
}

fn gaussian(g: &Grid<f32>) -> Grid<f32> {
    let k = [1.0, 4.0, 6.0, 4.0, 1.0];
    let pass = |src: &Grid<f32>, across: bool| {
        let mut out = Grid::new(src.w, src.h);
        for y in 0..src.h as i64 {
            for x in 0..src.w as i64 {
                let mut sum = 0.0;
                for (i, w) in k.iter().enumerate() {
                    let d = i as i64 - 2;
                    sum += w * if across { src.near(x + d, y) } else { src.near(x, y + d) };
                }
                out.set(x as usize, y as usize, sum / 16.0);
            }
        }
        out
    };
    pass(&pass(g, true), false)
}

fn neighbours(x: i64, y: i64) -> [(i64, i64); 8] {
    [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1), (x + 1, y + 1), (x - 1, y - 1), (x + 1, y - 1), (x - 1, y + 1)]
}

/// Edge pixels as lines through their middles, in millimetres: from each loose end first,
/// then round what's left (closed loops).
fn trace(edge: &Grid<bool>) -> Vec<Path> {
    let count = |x: i64, y: i64| neighbours(x, y).iter().filter(|(nx, ny)| edge.at(*nx, *ny)).count();
    let mut seen = Grid::<bool>::new(edge.w, edge.h);
    let mut out = Vec::new();
    let mm = |x: i64, y: i64| ((x as f64 + 0.5) / RES, (y as f64 + 0.5) / RES);
    for ends_only in [true, false] {
        for y in 0..edge.h as i64 {
            for x in 0..edge.w as i64 {
                if !edge.at(x, y) || seen.at(x, y) || (ends_only && count(x, y) != 1) {
                    continue;
                }
                let mut path = vec![mm(x, y)];
                seen.set(x as usize, y as usize, true);
                let (mut cx, mut cy) = (x, y);
                // Straight neighbours first, so corners aren't cut.
                while let Some((nx, ny)) = neighbours(cx, cy).into_iter().find(|&(nx, ny)| edge.at(nx, ny) && !seen.at(nx, ny)) {
                    seen.set(nx as usize, ny as usize, true);
                    path.push(mm(nx, ny));
                    (cx, cy) = (nx, ny);
                }
                if path.len() >= 2 {
                    out.push(path);
                }
            }
        }
    }
    out
}

/// Fewer points, none further than `tol` from the line (Ramer–Douglas–Peucker).
fn simplify(path: &[Point], tol: f64) -> Path {
    if path.len() < 3 {
        return path.to_vec();
    }
    let mut keep = vec![false; path.len()];
    if let Some(k) = keep.first_mut() {
        *k = true;
    }
    if let Some(k) = keep.last_mut() {
        *k = true;
    }
    let mut stack = vec![(0, path.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (Some(&pa), Some(&pb)) = (path.get(a), path.get(b)) else { continue };
        let mut worst = (0.0, a);
        for i in a + 1..b {
            if let Some(&p) = path.get(i) {
                let d = segment_distance(p, pa, pb);
                if d > worst.0 {
                    worst = (d, i);
                }
            }
        }
        if worst.0 > tol {
            if let Some(k) = keep.get_mut(worst.1) {
                *k = true;
            }
            stack.push((a, worst.1));
            stack.push((worst.1, b));
        }
    }
    path.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

fn segment_distance(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

/// Round off the pixel steps: one pass of Chaikin's corner cutting, ends kept.
fn smooth(path: &[Point]) -> Path {
    if path.len() < 3 {
        return path.to_vec();
    }
    let mut out = Vec::with_capacity(path.len() * 2);
    out.extend(path.first().copied());
    for w in path.windows(2) {
        if let [a, b] = w {
            out.push((0.75 * a.0 + 0.25 * b.0, 0.75 * a.1 + 0.25 * b.1));
            out.push((0.25 * a.0 + 0.75 * b.0, 0.25 * a.1 + 0.75 * b.1));
        }
    }
    out.extend(path.last().copied());
    out
}

pub fn length(path: &[Point]) -> f64 {
    path.windows(2).map(|w| if let [a, b] = w { (b.0 - a.0).hypot(b.1 - a.1) } else { 0.0 }).sum()
}

// ---- patterns ----

/// A pattern over a card `w` × `h`, before it's kept to the area.
fn pattern(t: &Texture, w: f64, h: f64, seed: u64) -> Vec<Path> {
    let s = t.spacing.clamp(0.5, 20.0);
    let c = (w / 2.0, h / 2.0);
    let reach = w.hypot(h) / 2.0 + s;
    let lines = |angle: f64, wave: bool| -> Vec<Path> {
        let (dx, dy) = (angle.to_radians().cos(), -angle.to_radians().sin());
        let (nx, ny) = (-dy, dx);
        let n = (reach / s).ceil() as i64;
        (-n..=n)
            .map(|k| {
                let o = k as f64 * s;
                let steps = (2.0 * reach / STEP).ceil() as usize;
                (0..=steps)
                    .map(|i| {
                        let along = -reach + i as f64 * STEP;
                        let off = if wave { o + s * 0.3 * (along / (s * 4.0) * std::f64::consts::TAU).sin() } else { o };
                        (c.0 + dx * along + nx * off, c.1 + dy * along + ny * off)
                    })
                    .collect()
            })
            .collect()
    };
    match t.pattern {
        Pattern::None => Vec::new(),
        Pattern::Lines => lines(t.angle, false),
        Pattern::Waves => lines(t.angle, true),
        Pattern::Crosshatch => {
            let mut out = lines(t.angle, false);
            out.extend(lines(t.angle + 90.0, false));
            out
        }
        Pattern::Rings => (1..=(reach / s).ceil() as usize)
            .map(|k| {
                let r = k as f64 * s;
                let n = ((std::f64::consts::TAU * r / STEP).ceil() as usize).max(12);
                (0..=n).map(|i| polar(c, r, i as f64 / n as f64 * std::f64::consts::TAU)).collect()
            })
            .collect(),
        Pattern::Rays => {
            let n = ((std::f64::consts::TAU * w.min(h) / 2.0 / s).ceil() as usize).max(8);
            (0..n)
                .map(|k| {
                    let a = k as f64 / n as f64 * std::f64::consts::TAU + t.angle.to_radians();
                    vec![polar(c, s, a), polar(c, reach, a)]
                })
                .collect()
        }
        Pattern::Swirl => {
            let mut pts = Vec::new();
            let mut a: f64 = 0.0;
            loop {
                let r = s * a / std::f64::consts::TAU;
                if r > reach {
                    break;
                }
                pts.push(polar(c, r, a));
                a += STEP / r.max(s);
            }
            vec![pts]
        }
        Pattern::Hammered => hammered(w, h, s, seed),
    }
}

fn polar(c: Point, r: f64, a: f64) -> Point {
    (c.0 + r * a.cos(), c.1 + r * a.sin())
}

/// Truchet tiles: each square of the grid holds two quarter circles joining the middles of its
/// sides, turned one of two ways at random. They meet their neighbours' and wind about.
fn hammered(w: f64, h: f64, s: f64, seed: u64) -> Vec<Path> {
    let mut rng = seed | 1;
    let mut next = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    let (cols, rows) = ((w / s).ceil() as i64 + 1, (h / s).ceil() as i64 + 1);
    let mut arcs = Vec::new();
    for row in 0..rows {
        for col in 0..cols {
            let (x, y) = (col as f64 * s, row as f64 * s);
            let corners = if next() & 1 == 0 { [(x, y), (x + s, y + s)] } else { [(x + s, y), (x, y + s)] };
            for (cx, cy) in corners {
                // The quarter of the circle about this corner that lies inside the square.
                let start = match ((cx - x) > 0.0, (cy - y) > 0.0) {
                    (false, false) => 0.0,
                    (true, false) => 90.0,
                    (true, true) => 180.0,
                    (false, true) => 270.0,
                };
                arcs.push((0..=6).map(|i| polar((cx, cy), s / 2.0, (start + 15.0 * f64::from(i)).to_radians())).collect::<Path>());
            }
        }
    }
    join(arcs, 1e-6)
}

/// Join lines that meet end to end into longer ones.
fn join(paths: Vec<Path>, tol: f64) -> Vec<Path> {
    let key = |p: Point| ((p.0 / tol.max(1e-9) / 1000.0).round() as i64, (p.1 / tol.max(1e-9) / 1000.0).round() as i64);
    let mut ends: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, p) in paths.iter().enumerate() {
        for end in [p.first(), p.last()].into_iter().flatten() {
            ends.entry(key(*end)).or_default().push(i);
        }
    }
    let mut pool: Vec<Option<Path>> = paths.into_iter().map(Some).collect();
    let mut out = Vec::new();
    for i in 0..pool.len() {
        let Some(mut path) = pool.get_mut(i).and_then(Option::take) else { continue };
        for forward in [true, false] {
            loop {
                let at = if forward { path.last() } else { path.first() };
                let Some(&at) = at else { break };
                let found = ends.get(&key(at)).and_then(|c| c.iter().copied().find(|&j| pool.get(j).is_some_and(Option::is_some)));
                let Some(next) = found.and_then(|j| pool.get_mut(j).and_then(Option::take)) else { break };
                let starts_here = next.first().is_some_and(|p| key(*p) == key(at));
                let mut next = next;
                match (forward, starts_here) {
                    (true, true) | (false, false) => {}
                    _ => next.reverse(),
                }
                if forward {
                    path.extend(next.into_iter().skip(1));
                } else {
                    next.pop();
                    next.extend(path);
                    path = next;
                }
            }
        }
        out.push(path);
    }
    out
}

/// The parts of the lines inside the mask.
fn clip(paths: &[Path], mask: &Grid<bool>) -> Vec<Path> {
    let mut out = Vec::new();
    for path in paths {
        let mut run: Path = Vec::new();
        let mut flush = |run: &mut Path| {
            if length(run) >= MIN_GROOVE_MM {
                out.push(simplify(run, 0.02));
            }
            run.clear();
        };
        let mut push = |p: Point, run: &mut Path| {
            if mask.at_mm(p) {
                run.push(p);
            } else {
                flush(run);
            }
        };
        let Some(&first) = path.first() else { continue };
        push(first, &mut run);
        for w in path.windows(2) {
            let [a, b] = w else { continue };
            let n = (((b.0 - a.0).hypot(b.1 - a.1)) / STEP).ceil().max(1.0) as usize;
            for i in 1..=n {
                let f = i as f64 / n as f64;
                push((a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f), &mut run);
            }
        }
        flush(&mut run);
    }
    out
}

/// The grooves in the order to press them: each next the nearest, from the card's corner,
/// either way round.
fn order(mut paths: Vec<Path>) -> Vec<Path> {
    let mut out = Vec::with_capacity(paths.len());
    let mut at = (0.0, 0.0);
    while !paths.is_empty() {
        let dist = |p: Option<&Point>| p.map_or(f64::MAX, |p| (p.0 - at.0).hypot(p.1 - at.1));
        let mut best = (f64::MAX, 0, false);
        for (i, p) in paths.iter().enumerate() {
            let (s, e) = (dist(p.first()), dist(p.last()));
            if s < best.0 {
                best = (s, i, false);
            }
            if e < best.0 {
                best = (e, i, true);
            }
        }
        let mut p = paths.swap_remove(best.1);
        if best.2 {
            p.reverse();
        }
        at = p.last().copied().unwrap_or(at);
        out.push(p);
    }
    out
}

/// The grooves for one card, in millimetres from its top-left corner, in pressing order.
/// Without its picture, only a pattern over the whole card (or its art box or frame) can go
/// on it.
pub fn card_grooves(art: Option<&CardArt>, w: f64, h: f64, radius: f64, t: &Texture, seed: u64) -> Vec<Path> {
    let mask = area_mask(art, w, h, radius, t);
    let mut paths = Vec::new();
    if t.follow_art
        && let Some(a) = art
    {
        paths.extend(art_edges(a, t.detail, &mask));
    }
    paths.extend(clip(&pattern(t, w, h, seed), &mask));
    order(paths)
}

/// How long and how many the grooves are: total millimetres, and stylus lifts.
pub fn measure(paths: &[Path]) -> (f64, usize) {
    (paths.iter().map(|p| length(p)).sum(), paths.len())
}

/// About how many minutes pressing takes at `speed` (centimetres a second), with a moment for
/// each lift.
pub fn minutes(length_mm: f64, lifts: usize, speed: u32, passes: u32) -> f64 {
    (length_mm / (f64::from(speed.max(1)) * 10.0) + lifts as f64 * 0.15) * f64::from(passes.max(1)) / 60.0
}

/// The grooves for every card on a sheet, on the page (millimetres), card by card in the
/// order the blade goes round them, each pressed `passes` times.
pub fn sheet_grooves(project: &Project, layout: &PageLayout, sheet: usize, t: &Texture, passes: u32) -> Vec<Path> {
    let flat = project.flat_cards();
    let range = layout.cards_on_sheet(sheet, flat.len());
    let slots: Vec<usize> = (0..range.len()).collect();
    let (w, h) = (layout.card.width, layout.card.height);
    let mut per_image: HashMap<std::path::PathBuf, Vec<Path>> = HashMap::new();
    let mut out = Vec::new();
    for idx in cutpaths::card_order(layout, &slots) {
        let (Some(slot), Some(entry)) = (layout.slots.get(idx), flat.get(range.start + idx).and_then(|e| project.cards.get(*e))) else {
            continue;
        };
        let grooves = per_image.entry(entry.image.clone()).or_insert_with(|| {
            let art = CardArt::load(&entry.image, w, h).ok();
            card_grooves(art.as_ref(), w, h, layout.corner_radius, t, seed_for(&entry.image))
        });
        for g in grooves.iter() {
            let placed: Path = g.iter().map(|&(x, y)| (x + slot.trim.x, y + slot.trim.y)).collect();
            for _ in 0..passes.max(1) {
                out.push(placed.clone());
            }
        }
    }
    out
}

/// A pattern's randomness for a card: the same each time for the same picture.
pub fn seed_for(image: &FilePath) -> u64 {
    crate::images::fnv1a(image.to_string_lossy().as_bytes(), 0x5eed)
}

/// The job that presses a sheet's texture.
pub fn sheet_job(project: &Project, sheet: usize, cut: &CutSettings, stylus: &Stylus) -> Result<CutJob, String> {
    let Some(t) = &project.texture else { return Err("Textured foil isn't on for this project.".into()) };
    let layout = project.layout().map_err(|e| e.to_string())?;
    if layout.cards_on_sheet(sheet, project.total_cards()).is_empty() {
        return Err(format!("There's no sheet {}.", sheet + 1));
    }
    let paths = sheet_grooves(project, &layout, sheet, t, stylus.passes);
    if paths.is_empty() {
        return Err("There's nothing to press on this sheet: no part of its cards is in the area chosen.".into());
    }
    // Foil stock under a sticker has nothing printed on it: pressed from the mat's corner.
    let marks = t.foil.method().reads_marks().then_some(layout.marks);
    Ok(CutJob { paths, marks, settings: job_settings(cut, stylus) })
}

/// The side of a test press's square swatch, in millimetres.
pub const SWATCH_MM: f64 = 30.0;

/// A test press: the texture of the sheet's first card (the project's, when the sheet has
/// none), the square of it with the most grooves, pressed into a spare piece from the mat's
/// corner, as far in as a test cut, with no marks to read. With the card's name.
pub fn test_press_job(project: &Project, sheet: usize, cut: &CutSettings, stylus: &Stylus) -> Result<(CutJob, String), String> {
    let Some(t) = &project.texture else { return Err("Textured foil isn't on for this project.".into()) };
    let layout = project.layout().map_err(|e| e.to_string())?;
    let flat = project.flat_cards();
    let first = layout.cards_on_sheet(sheet, flat.len()).start;
    let entry =
        flat.get(first).or(flat.first()).and_then(|e| project.cards.get(*e)).ok_or("Add a card first: the test press takes its texture from one.")?;
    let (w, h) = (layout.card.width, layout.card.height);
    let art = CardArt::load(&entry.image, w, h).ok();
    let grooves = card_grooves(art.as_ref(), w, h, layout.corner_radius, t, seed_for(&entry.image));
    let side = SWATCH_MM.min(w).min(h);
    let (x0, y0) = busiest(&grooves, w, h, side);
    let mut window = Grid::new(((w * RES).round() as usize).max(1), ((h * RES).round() as usize).max(1));
    for y in 0..window.h {
        for x in 0..window.w {
            let (px, py) = ((x as f64 + 0.5) / RES, (y as f64 + 0.5) / RES);
            window.set(x, y, (x0..=x0 + side).contains(&px) && (y0..=y0 + side).contains(&py));
        }
    }
    let inset = cutpaths::TEST_CUT_INSET_MM;
    let mut paths = Vec::new();
    for g in order(clip(&grooves, &window)) {
        let placed: Path = g.iter().map(|&(x, y)| (x - x0 + inset, y - y0 + inset)).collect();
        for _ in 0..stylus.passes.max(1) {
            paths.push(placed.clone());
        }
    }
    if paths.is_empty() {
        return Err(format!("There's nothing to press: no part of {} is in the area chosen.", entry.name));
    }
    Ok((CutJob { paths, marks: None, settings: job_settings(cut, stylus) }, entry.name.clone()))
}

/// Where the `side` millimetre square with the most groove in it starts, on a `w` × `h` card.
fn busiest(paths: &[Path], w: f64, h: f64, side: f64) -> Point {
    // How much groove there is in each millimetre square, summed from the corner.
    let (cw, ch) = (w.ceil() as usize, h.ceil() as usize);
    let mut sum: Grid<f64> = Grid::new(cw + 1, ch + 1);
    for seg in paths.iter().flat_map(|p| p.windows(2)) {
        let [a, b] = seg else { continue };
        let n = (a.0 - b.0).hypot(a.1 - b.1).ceil().max(1.0) as usize;
        let piece = (a.0 - b.0).hypot(a.1 - b.1) / n as f64;
        for i in 0..n {
            let f = (i as f64 + 0.5) / n as f64;
            let (x, y) = (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f);
            let (x, y) = ((x.max(0.0) as usize).min(cw - 1) + 1, (y.max(0.0) as usize).min(ch - 1) + 1);
            sum.set(x, y, sum.at(x as i64, y as i64) + piece);
        }
    }
    for y in 1..=ch {
        for x in 1..=cw {
            let (xi, yi) = (x as i64, y as i64);
            sum.set(x, y, sum.at(xi, yi) + sum.at(xi - 1, yi) + sum.at(xi, yi - 1) - sum.at(xi - 1, yi - 1));
        }
    }
    let n = side.round() as i64;
    let mut best = (f64::MIN, (0.0, 0.0));
    for y in 0..=((h - side).floor().max(0.0) as i64) {
        for x in 0..=((w - side).floor().max(0.0) as i64) {
            let (x1, y1) = ((x + n).min(cw as i64), (y + n).min(ch as i64));
            let total = sum.at(x1, y1) - sum.at(x, y1) - sum.at(x1, y) + sum.at(x, y);
            if total > best.0 + 1e-9 {
                best = (total, (x as f64, y as f64));
            }
        }
    }
    best.1
}

/// The job that cuts out the foil cards a sticker goes on: the sheet's cards, from the mat's
/// corner, with no marks to read, cut as the foil's material (with your changes to it, in
/// `own`).
pub fn foil_cards_job(project: &Project, sheet: usize, cut: &CutSettings, own: &[Material]) -> Result<CutJob, String> {
    let Some(foil) = project.texture.as_ref().map(|t| t.foil).filter(|f| f.method() == Method::Sticker) else {
        return Err("Only foil card under a sticker is cut on its own.".into());
    };
    let mut cut = cut.clone();
    if let Some(m) = materials::find(own, foil.material()) {
        m.apply_to(&mut cut);
    }
    let job = project.cut_job(sheet, &cut).map_err(|e| e.to_string())?;
    Ok(CutJob { marks: None, ..job })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    const W: f64 = 63.0;
    const H: f64 = 88.0;

    /// A card picture: a gold frame round a blue art box with a white disc in it.
    fn card() -> RgbaImage {
        let (w, h) = (630, 880);
        RgbaImage::from_fn(w, h, |x, y| {
            let (mx, my) = (f64::from(x) / 10.0, f64::from(y) / 10.0);
            let (ax0, ay0, ax1, ay1) = art_box(W, H);
            if (ax0..=ax1).contains(&mx) && (ay0..=ay1).contains(&my) {
                if (mx - 31.5).hypot(my - 29.0) < 10.0 { Rgba([250, 250, 250, 255]) } else { Rgba([30, 60, 160, 255]) }
            } else {
                Rgba([212, 175, 55, 255])
            }
        })
    }

    fn all_inside(paths: &[Path], f: impl Fn(Point) -> bool) -> bool {
        paths.iter().flatten().all(|p| f(*p))
    }

    #[test]
    fn gold_is_told_from_other_colours() {
        assert!(is_gold([212, 175, 55, 255]));
        assert!(is_gold([181, 148, 16, 255]));
        assert!(!is_gold([30, 60, 160, 255]));
        assert!(!is_gold([128, 128, 128, 255]), "grey");
        assert!(!is_gold([40, 32, 10, 255]), "too dark to shine");
        assert!(!is_gold([200, 40, 30, 255]), "red");
    }

    #[test]
    fn the_art_s_shapes_are_followed() {
        let art = CardArt::new(&card(), W, H);
        let t = Texture { pattern: Pattern::None, area: Area::Art, ..Texture::textured_foil() };
        let grooves = card_grooves(Some(&art), W, H, 3.0, &t, 1);
        assert!(!grooves.is_empty());
        // The disc's edge, 10 mm round its middle, is among them.
        let on_disc = grooves.iter().flatten().filter(|p| ((p.0 - 31.5).hypot(p.1 - 29.0) - 10.0).abs() < 0.6).count();
        assert!(on_disc > 50, "{on_disc}");
        let (ax0, ay0, ax1, ay1) = art_box(W, H);
        assert!(all_inside(&grooves, |p| p.0 >= ax0 && p.0 <= ax1 && p.1 >= ay0 && p.1 <= ay1), "kept to the art box");
        // Fewer edges at less detail, and none at all in a flat picture.
        let fewer = card_grooves(Some(&art), W, H, 3.0, &Texture { detail: 1, ..t.clone() }, 1);
        assert!(measure(&fewer).0 <= measure(&grooves).0);
        let flat = CardArt::new(&RgbaImage::from_pixel(63, 88, Rgba([200, 200, 200, 255])), W, H);
        assert!(card_grooves(Some(&flat), W, H, 3.0, &t, 1).is_empty());
    }

    #[test]
    fn gold_areas_take_the_pattern_and_the_rest_doesnt() {
        let art = CardArt::new(&card(), W, H);
        let t = Texture { follow_art: false, ..Texture::gleaming_gold() };
        let grooves = card_grooves(Some(&art), W, H, 3.0, &t, 7);
        assert!(measure(&grooves).0 > 1000.0, "the frame is covered: {}", measure(&grooves).0);
        let (ax0, ay0, ax1, ay1) = art_box(W, H);
        let inside_art = grooves.iter().flatten().filter(|p| p.0 > ax0 + 1.0 && p.0 < ax1 - 1.0 && p.1 > ay0 + 1.0 && p.1 < ay1 - 1.0).count();
        assert_eq!(inside_art, 0, "nothing in the blue art box");
        assert!(all_inside(&grooves, |p| p.0 >= 0.99 && p.1 >= 0.99 && p.0 <= W - 0.99 && p.1 <= H - 0.99), "the margin is kept clear");
        // The same picture gets the same pattern.
        assert_eq!(card_grooves(Some(&art), W, H, 3.0, &t, 7), grooves);
    }

    #[test]
    fn every_pattern_fills_a_card_without_its_picture() {
        for pattern in Pattern::ALL {
            let t = Texture { follow_art: true, pattern, area: Area::Card, ..Texture::textured_foil() };
            let grooves = card_grooves(None, W, H, 3.0, &t, 3);
            if pattern == Pattern::None {
                assert!(grooves.is_empty());
                continue;
            }
            let (len, _) = measure(&grooves);
            // Lines 1.5 mm apart over 61 × 86 mm come to about 3.5 m; rays and rings less.
            assert!(len > 1000.0 && len < 9000.0, "{pattern:?}: {len}");
            assert!(all_inside(&grooves, |p| p.0 >= 0.99 && p.1 >= 0.99 && p.0 <= W - 0.99 && p.1 <= H - 0.99), "{pattern:?}");
            assert!(grooves.iter().all(|g| length(g) >= MIN_GROOVE_MM - 1e-9));
        }
        // The art box or frame alone, without a picture.
        let art_only = card_grooves(None, W, H, 3.0, &Texture { pattern: Pattern::Lines, area: Area::Art, ..Texture::textured_foil() }, 3);
        let frame = card_grooves(None, W, H, 3.0, &Texture { pattern: Pattern::Lines, area: Area::Frame, ..Texture::textured_foil() }, 3);
        assert!(measure(&art_only).0 > 500.0 && measure(&frame).0 > measure(&art_only).0);
        // Gold needs the picture to find the gold.
        assert!(card_grooves(None, W, H, 3.0, &Texture::gleaming_gold(), 3).is_empty());
    }

    #[test]
    fn hammered_curves_join_up() {
        let pieces = hammered(20.0, 20.0, 2.0, 9);
        // Two quarter circles a square, 11 × 11 squares, joined into far fewer lines.
        assert!(pieces.len() < 242 / 2, "{}", pieces.len());
        let total: f64 = pieces.iter().map(|p| length(p)).sum();
        assert!((total - 242.0 * std::f64::consts::PI / 2.0).abs() < 5.0, "{total}");
    }

    #[test]
    fn grooves_are_pressed_nearest_first() {
        let paths = vec![vec![(50.0, 50.0), (60.0, 50.0)], vec![(10.0, 0.0), (1.0, 0.0)], vec![(12.0, 0.0), (20.0, 0.0)]];
        let o = order(paths);
        assert_eq!(o[0], vec![(1.0, 0.0), (10.0, 0.0)], "turned round to start at the near end");
        assert_eq!(o[1][0], (12.0, 0.0));
        assert_eq!(o[2][0], (50.0, 50.0));
        assert!((minutes(6000.0, 0, 10, 1) - 1.0).abs() < 1e-9, "6 m at 10 cm/s is a minute");
    }

    #[test]
    fn a_sheet_s_texture_is_a_job_for_the_stylus() {
        let mut p = Project::default();
        let dir = std::env::temp_dir().join(format!("texture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let image = dir.join("gold.png");
        card().save(&image).unwrap();
        p.cards.push(crate::project::CardEntry { copies: 2, ..crate::project::CardEntry::from_image(&image) });
        let cut = CutSettings::default();
        assert!(sheet_job(&p, 0, &cut, &Stylus::default()).is_err(), "not on");
        p.texture = Some(Texture::gleaming_gold());
        let job = sheet_job(&p, 0, &cut, &Stylus::default()).unwrap();
        assert!(job.marks.is_some());
        assert_eq!((job.settings.tool_holder, job.settings.force, job.settings.blade_offset_mm, job.settings.autoblade), (2, 12, 0.0, false));
        let layout = p.layout().unwrap();
        // Each card's grooves sit on that card.
        for slot in layout.slots.iter().take(2) {
            let r = slot.trim;
            assert!(job.paths.iter().any(|g| g.iter().all(|&(x, y)| x > r.x && x < r.x2() && y > r.y && y < r.y2())));
        }
        assert!(job.paths.iter().all(|g| {
            layout.slots.iter().take(2).any(|s| g.iter().all(|&(x, y)| x > s.trim.x && x < s.trim.x2() && y > s.trim.y && y < s.trim.y2()))
        }));
        assert!(sheet_job(&p, 1, &cut, &Stylus::default()).is_err(), "no second sheet");
        assert!(foil_cards_job(&p, 0, &cut, &[]).is_err(), "a laminate is cut with the sheet");

        // Foil card under a sticker: pressed and cut from the mat's corner, where the same
        // grooves land as on the printed sheet.
        p.texture = p.texture.map(|t| Texture { foil: Foil::SilverMirror, ..t });
        let from_corner = sheet_job(&p, 0, &cut, &Stylus::default()).unwrap();
        assert!(from_corner.marks.is_none());
        assert_eq!(from_corner.paths, job.paths);
        let cards = foil_cards_job(&p, 0, &cut, &[]).unwrap();
        assert!(cards.marks.is_none());
        assert_eq!(cards.paths, p.cut_job(0, &cut).unwrap().paths);
        // The blade cuts the foil cards, as foil card stock, with your changes to it.
        let mut foil_stock = materials::find(&[], "card-stock-foil").unwrap();
        assert_eq!((cards.settings.force, cards.settings.depth), (foil_stock.force, foil_stock.depth));
        foil_stock.force = 31;
        assert_eq!(foil_cards_job(&p, 0, &cut, &[foil_stock]).unwrap().settings.force, 31);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_test_press_is_a_small_swatch_of_the_first_card_from_the_corner() {
        let mut p = Project::default();
        let dir = std::env::temp_dir().join(format!("texture-swatch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let image = dir.join("gold.png");
        card().save(&image).unwrap();
        let cut = CutSettings::default();
        p.texture = Some(Texture::gleaming_gold());
        assert!(test_press_job(&p, 0, &cut, &Stylus::default()).is_err(), "no card to take it from");
        p.cards.push(crate::project::CardEntry { copies: 2, ..crate::project::CardEntry::from_image(&image) });
        let stylus = Stylus { force: 17, passes: 2, ..Stylus::default() };
        let (job, name) = test_press_job(&p, 0, &cut, &stylus).unwrap();
        assert_eq!(name, p.cards[0].name);
        assert!(job.marks.is_none(), "from the mat's corner, with nothing printed");
        assert_eq!((job.settings.force, job.settings.tool_holder, job.settings.blade_offset_mm), (17, 2, 0.0));
        // Inside the swatch, 10 mm in from the corner.
        let inset = cutpaths::TEST_CUT_INSET_MM;
        assert!(all_inside(&job.paths, |(x, y)| (inset - 0.3..=inset + SWATCH_MM + 0.3).contains(&x)
            && (inset - 0.3..=inset + SWATCH_MM + 0.3).contains(&y)));
        // The same grooves as on the card, moved, each pressed as many times as the stylus says.
        let (w, h) = (p.layout().unwrap().card.width, p.layout().unwrap().card.height);
        let whole = card_grooves(
            CardArt::load(&image, w, h).ok().as_ref(),
            w,
            h,
            p.layout().unwrap().corner_radius,
            &Texture::gleaming_gold(),
            seed_for(&image),
        );
        let (pressed, _) = measure(&job.paths);
        assert!(pressed > 0.0 && pressed / 2.0 < measure(&whole).0, "a part of the card, twice over");
        assert_eq!(job.paths.len() % 2, 0);
        // Only the texture is on: no sheet is needed, nor is the texture pressed anywhere else.
        p.texture = None;
        assert!(test_press_job(&p, 0, &cut, &stylus).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_busiest_square_is_found() {
        // Grooves only in the bottom-right: the swatch goes there.
        let paths = vec![vec![(40.0, 70.0), (60.0, 70.0)], vec![(40.0, 80.0), (60.0, 80.0)], vec![(2.0, 2.0), (4.0, 2.0)]];
        let (x, y) = busiest(&paths, 63.0, 88.0, 30.0);
        assert!(x <= 40.0 && x + 30.0 >= 60.0 && y <= 70.0 && y + 30.0 >= 80.0, "{x} {y}");
    }

    #[test]
    fn a_look_keeps_the_foil_and_old_projects_read_as_a_laminate() {
        let t = Texture { foil: Foil::GoldMirror, ..Texture::textured_foil() };
        assert_eq!(t.with_look(Texture::gleaming_gold()), Texture { foil: Foil::GoldMirror, ..Texture::gleaming_gold() });
        let old: Texture = serde_json::from_str(r#"{"follow_art":true,"pattern":"lines"}"#).unwrap();
        assert_eq!((old.foil, old.pattern), (Foil::HoloLaminate, Pattern::Lines));
        // Before there was a choice of foils, a project said only how the foil went on.
        for (was, now) in [("laminate", Foil::HoloLaminate), ("stock", Foil::MetallicStock), ("sticker", Foil::GoldMirror)] {
            let old = crate::project::Project::from_document(serde_json::json!({ "format": 1, "texture": { "foil": was } })).unwrap();
            assert_eq!(old.texture.map(|t| t.foil), Some(now));
            assert_eq!(Foil::from_name(was), Some(now));
        }
    }

    #[test]
    fn each_foil_has_its_steps_a_stylus_to_start_from_and_a_material_to_cut() {
        for f in Foil::ALL {
            let name = serde_json::to_string(&f).unwrap();
            assert_eq!(name.trim_matches('"'), f.name());
            assert_eq!(Foil::from_name(f.name()), Some(f));
            let steps = f.steps();
            assert!(steps.iter().any(|s| s == "Press the texture." || s.starts_with("Press the texture. ")), "{f:?}");
            assert_eq!(steps.iter().any(|s| s.contains("foil cards")), f.method() == Method::Sticker, "{f:?}");
            let s = f.starting_stylus(2);
            assert!((1..=33).contains(&s.force) && (1..=30).contains(&s.speed) && s.passes == 1 && s.tool_holder == 2);
            assert!(materials::find(&[], f.material()).is_some(), "{f:?}");
        }
        assert!(Foil::GoldMirror.starting_stylus(2).force > Foil::HoloLaminate.starting_stylus(2).force, "card takes more than a film");
        assert!(Foil::HoloStickerPaper.steps().iter().any(|s| s.starts_with("Stick it whole onto card stock")));
        for m in Method::ALL {
            assert!(Foil::ALL.iter().any(|f| f.method() == m));
        }
    }

    #[test]
    fn the_stylus_is_kept_for_each_foil_as_you_set_it() {
        let holder = Stylus { tool_holder: 1, ..Stylus::default() };
        let mut tuned = Vec::new();
        let start = stylus_for(Foil::GoldMirror, &holder, &tuned);
        assert_eq!(start, Foil::GoldMirror.starting_stylus(1));
        tune(&mut tuned, Foil::GoldMirror, &Stylus { force: 20, ..start.clone() });
        assert_eq!(stylus_for(Foil::GoldMirror, &holder, &tuned).force, 20);
        assert_eq!(stylus_for(Foil::HoloLaminate, &holder, &tuned), Foil::HoloLaminate.starting_stylus(1), "other foils as they start");
        // Set back to how it starts, it's forgotten.
        tune(&mut tuned, Foil::GoldMirror, &start);
        assert!(tuned.is_empty());
    }
}
