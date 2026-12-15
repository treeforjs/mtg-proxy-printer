//! Text in designs: laid out in any installed font, with the font's own kerning and
//! ligatures, as outlines to cut. Inter comes with the app, so there's always a font, and so
//! do the Hershey single-line fonts, whose letters are strokes for a pen.

mod hershey;
mod path;

pub use path::{Side, TextPath};

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder};
use serde::{Deserialize, Serialize};

use super::geom::{self, Bounds, El, Point};

/// The font that comes with the app, used when the one asked for isn't installed.
pub const FALLBACK: &str = "Inter";

/// How the lines of a piece of text line up with each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextAlign {
    #[default]
    Left,
    Centre,
    Right,
}

impl TextAlign {
    pub const ALL: [TextAlign; 3] = [TextAlign::Left, TextAlign::Centre, TextAlign::Right];

    pub fn label(self) -> &'static str {
        match self {
            TextAlign::Left => "Line up on the left",
            TextAlign::Centre => "Centre the lines",
            TextAlign::Right => "Line up on the right",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            TextAlign::Left => "align-left",
            TextAlign::Centre => "align-center",
            TextAlign::Right => "align-right",
        }
    }
}

/// A piece of text and everything that changes how it looks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub text: String,
    /// The font family's name.
    pub font: String,
    /// The font size: the height of the font's em, in millimetres.
    pub size: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    /// Space added between letters, in millimetres (less than nothing pulls them closer).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub letter: f64,
    /// Space between lines, as a multiple of the font's own.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub line: f64,
    #[serde(default, skip_serializing_if = "is_left")]
    pub align: TextAlign,
    /// Bent around a circle: the degrees of arc the text takes up, arching up when it's more
    /// than nothing and sagging down when it's less.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub curve: f64,
    /// Set along a path, any outline, rather than in straight lines or round a circle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<TextPath>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}

fn one() -> f64 {
    1.0
}

fn is_left(a: &TextAlign) -> bool {
    *a == TextAlign::Left
}

/// The most a piece of text can bend: all the way round.
pub const MAX_CURVE: f64 = 360.0;

impl Text {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            font: FALLBACK.to_owned(),
            size: 20.0,
            bold: false,
            italic: false,
            letter: 0.0,
            line: 1.0,
            align: TextAlign::Left,
            curve: 0.0,
            path: None,
        }
    }

    /// The text laid out, from the cache when it's been laid out before.
    pub fn laid(&self) -> Arc<Laid> {
        /// The layouts in use lately, and the ones before them: a full cache starts a new
        /// generation, so what was just laid out is never the thing forgotten.
        #[derive(Default)]
        struct Cache {
            now: HashMap<Key, Arc<Laid>>,
            before: HashMap<Key, Arc<Laid>>,
        }
        static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
        let key = Key::of(self);
        let cache = CACHE.get_or_init(Mutex::default);
        let found = cache.lock().ok().and_then(|mut c| {
            let l = c.now.get(&key).or_else(|| c.before.get(&key)).cloned()?;
            c.now.insert(key.clone(), l.clone());
            Some(l)
        });
        if let Some(l) = found {
            return l;
        }
        let laid = Arc::new(lay(self));
        let Ok(mut c) = cache.lock() else { return laid };
        if c.now.len() >= 512 {
            c.before = std::mem::take(&mut c.now);
        }
        // Laid out at the same moment on another thread: keep the one already there.
        if let Some(l) = c.before.get(&key).cloned() {
            c.now.insert(key.clone(), l);
        }
        c.now.entry(key).or_insert(laid).clone()
    }
}

/// A name for a piece of text in the layers: its first line, cut short.
pub fn label(text: &str) -> String {
    let first = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    if first.is_empty() {
        return "Text".to_owned();
    }
    if first.chars().count() <= 24 {
        return first.to_owned();
    }
    let short: String = first.chars().take(24).collect();
    let short = short.rsplit_once(' ').map_or(short.as_str(), |(a, _)| a).trim_end();
    format!("{short}…")
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    text: String,
    font: String,
    numbers: [u64; 4],
    bold: bool,
    italic: bool,
    align: TextAlign,
    path: Vec<u64>,
}

impl Key {
    fn of(t: &Text) -> Self {
        Self {
            text: t.text.clone(),
            font: t.font.clone(),
            numbers: [t.size.to_bits(), t.letter.to_bits(), t.line.to_bits(), t.curve.to_bits()],
            bold: t.bold,
            italic: t.italic,
            align: t.align,
            path: t.path.as_ref().map(path::key).unwrap_or_default(),
        }
    }
}

/// One letter's outline, and the text it stands for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Letter {
    pub text: String,
    pub outline: Vec<El>,
}

/// Text laid out: each letter's outline, the letters together centred on the origin.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    pub letters: Vec<Letter>,
    /// The width and height of the ink.
    pub size: (f64, f64),
    /// The font asked for isn't installed, so Inter took its place.
    pub missing: bool,
    /// Laid out in a single-line font: each letter is lines to draw along, not an outline.
    pub single_line: bool,
    /// How far the letters were moved to centre them on the origin.
    pub offset: Point,
    /// How long the widest line is, from where its first letter starts to where its last
    /// one ends, spaces between the letters and all.
    pub advance: f64,
    /// Set along a path, and longer than it: past the end of an open path, or round a closed
    /// one and into itself.
    pub too_long: bool,
}

impl Laid {
    pub fn outline(&self) -> Vec<El> {
        self.letters.iter().flat_map(|l| l.outline.iter().copied()).collect()
    }
}

/// The fonts: those installed, and Inter.
fn db() -> &'static fontdb::Database {
    shared()
}

/// The fonts, to share with the SVG reader.
pub fn font_db() -> Arc<fontdb::Database> {
    shared().clone()
}

fn shared() -> &'static Arc<fontdb::Database> {
    static DB: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = fontdb::Database::new();
        // Tests use Inter alone, so they measure the same everywhere.
        if !cfg!(test) {
            db.load_system_fonts();
        }
        for data in [crate::fonts::INTER, crate::fonts::INTER_MEDIUM, crate::fonts::INTER_SEMIBOLD] {
            db.load_font_data(data.to_vec());
        }
        // SVG text falls back to Inter too.
        db.set_sans_serif_family(FALLBACK);
        Arc::new(db)
    })
}

/// Find the installed fonts in the background, so the first text doesn't wait for them.
pub fn warm_up() {
    let _ = std::thread::Builder::new().name("fonts".into()).spawn(|| families().len());
}

/// Every font family there is, in alphabetical order.
pub fn families() -> &'static [String] {
    static FAMILIES: OnceLock<Vec<String>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let mut out: Vec<String> = db().faces().filter_map(|f| f.families.first().map(|(name, _)| name.clone())).collect();
        out.extend(hershey::FAMILIES.iter().map(|f| (*f).to_owned()));
        out.sort_by_key(|a| a.to_lowercase());
        out.dedup();
        out
    })
}

/// Whether the family has a bold face, and an italic one.
pub fn styles(family: &str) -> (bool, bool) {
    if let Some(s) = hershey::styles(family) {
        return s;
    }
    let faces = || db().faces().filter(|f| f.families.iter().any(|(n, _)| n == family));
    (faces().any(|f| f.weight.0 >= 600), faces().any(|f| f.style != fontdb::Style::Normal))
}

fn lay(t: &Text) -> Laid {
    if let Some(laid) = hershey::lay(t) {
        return laid;
    }
    let db = db();
    let query = |family: &str| {
        db.query(&fontdb::Query {
            families: &[fontdb::Family::Name(family)],
            weight: if t.bold { fontdb::Weight::BOLD } else { fontdb::Weight::NORMAL },
            stretch: fontdb::Stretch::Normal,
            style: if t.italic { fontdb::Style::Italic } else { fontdb::Style::Normal },
        })
    };
    let (id, missing) = match query(&t.font) {
        Some(id) => (id, false),
        None => match query(FALLBACK) {
            Some(id) => (id, true),
            None => return Laid::default(),
        },
    };
    let mut laid = db.with_face_data(id, |data, index| lay_in(t, data, index)).flatten().unwrap_or_default();
    laid.missing = missing;
    laid
}

/// Lay the text out in one font, then bend it and centre it.
fn lay_in(t: &Text, data: &[u8], index: u32) -> Option<Laid> {
    let face = rustybuzz::Face::from_slice(data, index)?;
    let k = t.size / f64::from(face.units_per_em().max(1));
    let line_height = f64::from(face.ascender()) - f64::from(face.descender()) + f64::from(face.line_gap());
    let line_step = line_height * k * t.line;
    // Spaced-out letters don't join up into ligatures.
    let features: Vec<rustybuzz::Feature> = if t.letter.abs() > 1e-9 {
        [b"liga", b"clig", b"dlig"].iter().map(|tag| rustybuzz::Feature::new(rustybuzz::ttf_parser::Tag::from_bytes(tag), 0, ..)).collect()
    } else {
        Vec::new()
    };
    let mut lines: Vec<(Vec<Letter>, f64)> = Vec::new();
    for (n, line) in t.text.split('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let baseline = n as f64 * line_step;
        let mut buffer = rustybuzz::UnicodeBuffer::new();
        buffer.push_str(line);
        buffer.guess_segment_properties();
        let glyphs = rustybuzz::shape(&face, &features, buffer);
        let mut starts: Vec<usize> = glyphs.glyph_infos().iter().map(|g| g.cluster as usize).collect();
        starts.sort_unstable();
        starts.dedup();
        let mut letters = Vec::new();
        let mut pen = 0.0;
        let mut width: f64 = 0.0;
        for (info, pos) in glyphs.glyph_infos().iter().zip(glyphs.glyph_positions()) {
            let at = (pen + f64::from(pos.x_offset) * k, baseline - f64::from(pos.y_offset) * k);
            let mut b = Builder { out: Vec::new(), at, k };
            if info.glyph_id != 0 && u16::try_from(info.glyph_id).ok().and_then(|g| face.outline_glyph(GlyphId(g), &mut b)).is_some() {
                let start = info.cluster as usize;
                let end = starts.iter().copied().find(|s| *s > start).unwrap_or(line.len());
                letters.push(Letter { text: line.get(start..end).unwrap_or("").to_owned(), outline: b.out });
            }
            pen += f64::from(pos.x_advance) * k;
            width = width.max(pen);
            if pos.x_advance != 0 {
                pen += t.letter;
            }
        }
        lines.push((letters, width));
    }
    Some(arrange(t, lines))
}

/// Line the lines up, each given with its width, then bend them (or set them along the
/// path) and centre them.
fn arrange(t: &Text, lines: Vec<(Vec<Letter>, f64)>) -> Laid {
    // Line the lines up with the widest.
    let widest = lines.iter().map(|(_, w)| *w).fold(0.0, f64::max);
    let mut letters = Vec::new();
    for (line, w) in lines {
        let shift = match t.align {
            TextAlign::Left => 0.0,
            TextAlign::Centre => (widest - w) / 2.0,
            TextAlign::Right => widest - w,
        };
        let m = geom::Affine::translate(shift, 0.0);
        letters.extend(line.into_iter().map(|l| Letter { outline: geom::transform(&l.outline, &m), ..l }));
    }
    let mut too_long = false;
    if let Some(p) = &t.path {
        too_long = path::place(&mut letters, widest, p);
    } else if t.curve.abs() > 0.01 && widest > 1e-6 {
        let radius = widest / t.curve.clamp(-MAX_CURVE, MAX_CURVE).to_radians();
        let step = t.size / 12.0;
        for l in &mut letters {
            l.outline = bend(&l.outline, widest / 2.0, radius, step);
        }
    }
    let polys: Vec<_> = letters.iter().flat_map(|l| geom::flatten(&l.outline, geom::TOLERANCE_MM)).collect();
    let Some(b) = Bounds::of_polys(&polys) else {
        return Laid::default();
    };
    let (cx, cy) = b.center();
    let m = geom::Affine::translate(-cx, -cy);
    for l in &mut letters {
        l.outline = geom::transform(&l.outline, &m);
    }
    Laid { letters, size: (b.w(), b.h()), offset: (-cx, -cy), advance: widest, too_long, ..Laid::default() }
}

/// Bend the outline around a circle of `radius` (more than nothing arches it up), the middle
/// of the text at `middle` along the baseline staying where it is. Straight lines are split
/// every `step` so they bend too.
fn bend(path: &[El], middle: f64, radius: f64, step: f64) -> Vec<El> {
    let warp = |(x, y): Point| -> Point {
        let a = (x - middle) / radius;
        let r = radius - y;
        (middle + r * a.sin(), radius - r * a.cos())
    };
    let mut out = Vec::with_capacity(path.len());
    let mut last = (0.0, 0.0);
    let mut start = (0.0, 0.0);
    for el in path {
        match *el {
            El::Move(p) => {
                out.push(El::Move(warp(p)));
                (last, start) = (p, p);
            }
            El::Line(p) => {
                let n = (geom::dist(last, p) / step.max(1e-3)).ceil().max(1.0) as usize;
                for i in 1..=n {
                    let f = i as f64 / n as f64;
                    out.push(El::Line(warp((last.0 + (p.0 - last.0) * f, last.1 + (p.1 - last.1) * f))));
                }
                last = p;
            }
            El::Quad(c, p) => {
                out.push(El::Quad(warp(c), warp(p)));
                last = p;
            }
            El::Cubic(c1, c2, p) => {
                out.push(El::Cubic(warp(c1), warp(c2), warp(p)));
                last = p;
            }
            El::Close => {
                out.push(El::Close);
                last = start;
            }
        }
    }
    out
}

/// Collects a glyph's outline in millimetres, down the page, from the pen at `at`.
struct Builder {
    out: Vec<El>,
    at: Point,
    k: f64,
}

impl Builder {
    fn p(&self, x: f32, y: f32) -> Point {
        (self.at.0 + f64::from(x) * self.k, self.at.1 - f64::from(y) * self.k)
    }
}

impl OutlineBuilder for Builder {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.p(x, y);
        self.out.push(El::Move(p));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.p(x, y);
        self.out.push(El::Line(p));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (c, p) = (self.p(x1, y1), self.p(x, y));
        self.out.push(El::Quad(c, p));
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (c1, c2, p) = (self.p(x1, y1), self.p(x2, y2), self.p(x, y));
        self.out.push(El::Cubic(c1, c2, p));
    }

    fn close(&mut self) {
        self.out.push(El::Close);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Text {
        Text::new(s)
    }

    #[test]
    fn text_is_laid_out_in_inter_and_centred() {
        let l = text("Hello").laid();
        assert!(!l.missing);
        assert_eq!(l.letters.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["H", "e", "l", "l", "o"]);
        let (w, h) = l.size;
        // Inter's capitals are about 0.73 em tall, and five letters are about 2.5 em across.
        assert!((13.0..16.5).contains(&h), "{h}");
        assert!((40.0..60.0).contains(&w), "{w}");
        let b = Bounds::of_polys(&geom::flatten(&l.outline(), geom::TOLERANCE_MM)).unwrap();
        assert!(b.center().0.abs() < 1e-6 && b.center().1.abs() < 1e-6);
        // Laid out again, it's the same.
        assert!(Arc::ptr_eq(&l, &text("Hello").laid()));
    }

    #[test]
    fn spacing_size_and_lines_change_the_layout() {
        let plain = text("Hello").laid().size;
        let spaced = Text { letter: 2.0, ..text("Hello") }.laid().size;
        assert!((spaced.0 - plain.0 - 8.0).abs() < 0.01, "four gaps of 2 mm: {spaced:?} {plain:?}");
        let big = Text { size: 40.0, ..text("Hello") }.laid().size;
        assert!((big.0 - plain.0 * 2.0).abs() < 0.01 && (big.1 - plain.1 * 2.0).abs() < 0.01);
        let two = text("Hello\nHello").laid().size;
        let wide = Text { line: 2.0, ..text("Hello\nHello") }.laid().size;
        assert!(two.1 > plain.1 * 2.0 && wide.1 > two.1 + 10.0, "{two:?} {wide:?}");
        assert!((two.0 - plain.0).abs() < 0.01);
    }

    #[test]
    fn lines_line_up_left_centre_or_right() {
        let left_of = |align| {
            let l = Text { align, ..text("Hello there\nHi") }.laid();
            // The H of the second line.
            let hi = l.letters.iter().rfind(|l| l.text == "H").unwrap();
            let b = Bounds::of_polys(&geom::flatten(&hi.outline, geom::TOLERANCE_MM)).unwrap();
            b.x0
        };
        let (l, c, r) = (left_of(TextAlign::Left), left_of(TextAlign::Centre), left_of(TextAlign::Right));
        assert!(l < c && c < r, "{l} {c} {r}");
    }

    #[test]
    fn curved_text_arches_up_or_sags_down() {
        // How far the first letter's top is below the middle letter's.
        let drop = |curve| {
            let l = Text { curve, ..text("HHHHHHHH") }.laid();
            let top = |i: usize| Bounds::of_polys(&geom::flatten(&l.letters[i].outline, geom::TOLERANCE_MM)).unwrap().y0;
            top(0) - top(4)
        };
        let (flat, up, down) = (drop(0.0), drop(90.0), drop(-90.0));
        assert!(flat.abs() < 1e-6);
        // Arching up, the ends drop below the middle; sagging, they rise above it.
        assert!(up > 10.0, "{up}");
        assert!(down < -10.0, "{down}");
        let size = Text { curve: 90.0, ..text("HHHHHHHH") }.laid().size;
        assert!(size.1 > text("HHHHHHHH").laid().size.1 + 10.0);
    }

    #[test]
    fn a_missing_font_falls_back_to_inter() {
        let l = Text { font: "No Such Font".into(), ..text("Hi") }.laid();
        assert!(l.missing);
        assert_eq!(l.letters.len(), 2);
        assert!(!text("Hi").laid().missing);
        assert!(families().iter().any(|f| f == "Inter"));
        assert_eq!(styles("Inter"), (true, false));
    }

    #[test]
    fn empty_text_has_nothing_to_cut() {
        let l = text(" \n ").laid();
        assert!(l.letters.is_empty());
        assert_eq!(l.size, (0.0, 0.0));
        assert_eq!(label(" \n "), "Text");
        assert_eq!(label("\n Happy birthday \nto you"), "Happy birthday");
        assert_eq!(label("A very long piece of text indeed"), "A very long piece of…");
    }

    #[test]
    fn text_saves_with_only_what_isnt_usual() {
        let t = Text { bold: true, curve: 30.0, ..text("Hi") };
        let json = serde_json::to_string(&t).unwrap();
        assert_eq!(json, r#"{"text":"Hi","font":"Inter","size":20.0,"bold":true,"curve":30.0}"#);
        let back: Text = serde_json::from_str(&json).unwrap();
        assert_eq!(back, t);
    }
}
