//! Playtest cards: a name, mana cost, type line and rules text in a plain frame, drawn as a card
//! image, for spoilers, custom cube cards and cards you're still designing. Low-ink cards are
//! the same text in black on white, with no frame or art box: real cards from Scryfall's text
//! (see [`PlaytestCard::from_scryfall`]), to playtest a deck for a fraction of the ink.

use std::path::{Path, PathBuf};

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use image::{Rgba, RgbaImage, imageops::FilterType};
use serde::{Deserialize, Serialize};

use crate::project::CardEntry;

/// The card image's resolution, dots per inch.
pub const DPI: f64 = 300.0;

/// What a playtest card says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaytestCard {
    pub name: String,
    /// The mana cost: "{2}{U}{U}", or just "2UU".
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cost: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub type_line: String,
    /// The rules text, a paragraph a line, with symbols in braces: "{T}: Add {G}."
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub flavor: String,
    /// Power and toughness ("2/3"), or loyalty or defense.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pt: String,
    /// A picture for the art box.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub art: Option<PathBuf>,
    /// Drawn in black on white, with no frame or art box, to save ink.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub low_ink: bool,
}

/// The symbols of a mana cost or of a symbol in rules text: "{2}{U}{U}" and "2UU" are both 2,
/// U, U; "{W/U}" is one hybrid symbol.
pub fn symbols(cost: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = cost.trim().chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                let s: String = chars.by_ref().take_while(|c| *c != '}').collect();
                if !s.trim().is_empty() {
                    out.push(s.trim().to_uppercase());
                }
            }
            c if c.is_ascii_digit() => {
                let mut s = c.to_string();
                while let Some(d) = chars.next_if(char::is_ascii_digit) {
                    s.push(d);
                }
                out.push(s);
            }
            c if c.is_whitespace() || c == '}' => {}
            c => out.push(c.to_uppercase().collect()),
        }
    }
    out
}

/// The colours a symbol is, in WUBRG order: none for generic mana, two for a hybrid.
fn symbol_colors(symbol: &str) -> Vec<char> {
    "WUBRG".chars().filter(|c| symbol.contains(*c)).collect()
}

/// What's written in a symbol's circle: its number or letter, or nothing for a two-colour hybrid.
fn symbol_label(symbol: &str) -> String {
    let rest: String = symbol.chars().filter(|c| !"WUBRG/".contains(*c)).collect();
    match symbol_colors(symbol).as_slice() {
        [one] if rest.is_empty() => one.to_string(),
        _ => rest,
    }
}

/// The fill of a mana symbol of one colour, or of generic mana.
fn mana_color(color: Option<char>) -> [u8; 3] {
    match color {
        Some('W') => [248, 243, 210],
        Some('U') => [168, 205, 232],
        Some('B') => [182, 172, 168],
        Some('R') => [235, 158, 124],
        Some('G') => [156, 199, 146],
        _ => [206, 202, 198],
    }
}

/// The frame of a card in `colors`: its colour, gold for more than one, grey for none.
fn frame_color(colors: &[char]) -> [u8; 3] {
    match colors {
        ['W'] => [232, 226, 200],
        ['U'] => [186, 210, 230],
        ['B'] => [164, 158, 156],
        ['R'] => [230, 182, 160],
        ['G'] => [178, 206, 172],
        [] => [208, 206, 202],
        _ => [226, 206, 146],
    }
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round().clamp(0.0, 255.0) as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

const WHITE: [u8; 3] = [255, 255, 255];
const INK: [u8; 3] = [24, 22, 20];
const BORDER: [u8; 3] = [21, 21, 21];
/// A low-ink card's outlines and rules, and its small print.
const RULE: [u8; 3] = [168, 168, 168];
const SMALL_PRINT: [u8; 3] = [120, 120, 120];

impl PlaytestCard {
    /// The card's colours, from its mana cost, in WUBRG order.
    pub fn colors(&self) -> Vec<char> {
        let syms = symbols(&self.cost);
        "WUBRG".chars().filter(|c| syms.iter().any(|s| s.contains(*c))).collect()
    }

    /// The project entry for the card drawn at `image`.
    pub fn entry(&self, image: PathBuf, copies: u32) -> CardEntry {
        CardEntry { name: self.display_name(), copies, playtest: Some(self.clone()), ..CardEntry::from_image(&image) }
    }

    fn display_name(&self) -> String {
        let n = self.name.trim();
        if n.is_empty() { "Untitled card".to_owned() } else { n.to_owned() }
    }

    /// Draw the card `size` mm (width, height) at `dpi`, with `art` (already open) in its art box.
    pub fn render(&self, size: (f64, f64), dpi: f64, art: Option<&RgbaImage>) -> Result<RgbaImage, String> {
        let fonts = Fonts::load()?;
        let px = |mm: f64| (mm / 25.4 * dpi).round().max(1.0) as u32;
        let (w, h) = (px(size.0), px(size.1));
        // Laid out on a 63 × 88 mm card and stretched to the size asked for.
        let background = if self.low_ink { WHITE } else { BORDER };
        let mut c = Canvas {
            img: RgbaImage::from_pixel(w, h, Rgba([background[0], background[1], background[2], 255])),
            sx: f64::from(w) / 63.0,
            sy: f64::from(h) / 88.0,
            low_ink: self.low_ink,
        };
        if self.low_ink {
            self.draw_low_ink(&mut c, &fonts);
            return Ok(c.img);
        }
        let frame = frame_color(&self.colors());
        let bar = mix(frame, WHITE, 0.8);
        let edge = mix(frame, INK, 0.55);
        let line = 0.22;

        c.fill(Mm::new(2.6, 2.6, 60.4, 85.4), 1.4, frame);
        // Name and mana cost.
        let name_bar = Mm::new(3.6, 3.7, 59.4, 9.7);
        c.boxed(name_bar, 0.9, bar, edge, line);
        let cost = symbols(&self.cost);
        let (d, gap) = (3.5, 0.35);
        let cost_w = cost.len() as f64 * (d + gap);
        let mut x = name_bar.x1 - 1.0 - cost_w + gap;
        for s in &cost {
            c.symbol(&fonts, x + d / 2.0, name_bar.mid_y(), d, s);
            x += d + gap;
        }
        let name_room = name_bar.width() - 3.0 - cost_w;
        c.text_fitted(&fonts.semibold, &self.display_name(), name_bar.x0 + 1.2, name_bar, name_room, 3.3, INK);
        // Art.
        let art_box = Mm::new(4.3, 10.5, 58.7, 46.4);
        c.fill(art_box.grow(line), 0.0, edge);
        match art {
            Some(a) => c.picture(art_box, a),
            None => c.fill(art_box, 0.0, mix(frame, WHITE, 0.35)),
        }
        // Type line.
        let type_bar = Mm::new(3.6, 47.1, 59.4, 52.6);
        c.boxed(type_bar, 0.9, bar, edge, line);
        c.text_fitted(&fonts.medium, self.type_line.trim(), type_bar.x0 + 1.2, type_bar, type_bar.width() - 2.4, 2.9, INK);
        // Rules and flavour text.
        let text_box = Mm::new(4.3, 53.4, 58.7, 80.4);
        c.boxed(text_box, 0.0, mix(frame, WHITE, 0.88), edge, line);
        // Power and toughness sit over the text box's corner, so the text stops short of them.
        let pt = self.pt.trim();
        let text_area = text_box.shrink(1.5, 1.3);
        let text_area = if pt.is_empty() { text_area } else { Mm { y1: text_area.y1 - 0.9, ..text_area } };
        c.rules(&fonts, text_area, &self.text, &self.flavor, 2.9, true);
        if !pt.is_empty() {
            let em = 3.3;
            let tw = c.text_width_mm(&fonts.semibold, em, pt);
            let bw = (tw + 3.2).max(10.5);
            let pt_box = Mm::new(59.4 - bw, 79.0, 59.4, 84.2);
            c.boxed(pt_box, 0.9, bar, edge, line);
            c.text(&fonts.semibold, em, pt_box.mid_x() - tw / 2.0, pt_box.baseline(em), pt, INK, 0.0);
        }
        // Said on every card, so none passes for a real one.
        c.text(&fonts.regular, 1.75, 4.4, 83.9, "Playtest card", mix(frame, INK, 0.6), 0.0);
        Ok(c.img)
    }

    /// The low-ink card: hairlines and text on white, the rules text with all the room the art
    /// box would take.
    fn draw_low_ink(&self, c: &mut Canvas, fonts: &Fonts) {
        let line = 0.2;
        c.boxed(Mm::new(2.4, 2.4, 60.6, 85.6), 1.8, WHITE, RULE, line);
        // Name and mana cost.
        let name_bar = Mm::new(4.2, 3.6, 58.8, 10.2);
        let cost = symbols(&self.cost);
        let (d, gap) = (3.4, 0.35);
        let cost_w = cost.len() as f64 * (d + gap);
        let mut x = name_bar.x1 - cost_w + gap;
        for s in &cost {
            c.symbol(fonts, x + d / 2.0, name_bar.mid_y(), d, s);
            x += d + gap;
        }
        c.text_fitted(&fonts.semibold, &self.display_name(), name_bar.x0, name_bar, name_bar.width() - cost_w - 1.0, 3.4, INK);
        c.fill(Mm::new(4.2, 10.4, 58.8, 10.4 + line), 0.0, RULE);
        // Type line.
        let type_bar = Mm::new(4.2, 10.8, 58.8, 16.0);
        c.text_fitted(&fonts.medium, self.type_line.trim(), type_bar.x0, type_bar, type_bar.width(), 2.8, INK);
        c.fill(Mm::new(4.2, 16.2, 58.8, 16.2 + line), 0.0, RULE);
        // Rules text, from the top, and power and toughness in the corner below it.
        let pt = self.pt.trim();
        let text_area = Mm::new(4.6, 17.6, 58.4, if pt.is_empty() { 82.0 } else { 77.6 });
        c.rules(fonts, text_area, &self.text, &self.flavor, 3.5, false);
        if !pt.is_empty() {
            let em = 3.3;
            let tw = c.text_width_mm(&fonts.semibold, em, pt);
            let bw = (tw + 3.2).max(10.0);
            let pt_box = Mm::new(58.8 - bw, 78.4, 58.8, 83.4);
            c.boxed(pt_box, 0.9, WHITE, RULE, line);
            c.text(&fonts.semibold, em, pt_box.mid_x() - tw / 2.0, pt_box.baseline(em), pt, INK, 0.0);
        }
        c.text(&fonts.regular, 1.75, 4.4, 83.6, "Playtest card", SMALL_PRINT, 0.0);
    }

    /// A low-ink card from a Scryfall card object: the face called `name` of a card printed on
    /// both sides, or every half of a split, adventure or flip card. Flavour text is left out.
    pub fn from_scryfall(card: &serde_json::Value, name: &str) -> PlaytestCard {
        use serde_json::Value;
        let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().trim().to_owned();
        let pt = |v: &Value| {
            let (p, t) = (s(v, "power"), s(v, "toughness"));
            if !p.is_empty() || !t.is_empty() {
                format!("{p}/{t}")
            } else if !s(v, "loyalty").is_empty() {
                s(v, "loyalty")
            } else {
                s(v, "defense")
            }
        };
        let one = |v: &Value| PlaytestCard {
            name: s(v, "name"),
            cost: s(v, "mana_cost"),
            type_line: s(v, "type_line"),
            text: s(v, "oracle_text"),
            pt: pt(v),
            low_ink: true,
            ..PlaytestCard::default()
        };
        let faces = card.get("card_faces").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        let Some(first) = faces.first().filter(|_| faces.len() > 1) else { return one(card) };
        // Printed on both sides: the side this entry is.
        if card.get("image_uris").is_none() {
            let key = crate::scryfall::name_key(name);
            let face = faces.iter().find(|f| crate::scryfall::name_key(&s(f, "name")) == key).unwrap_or(first);
            return one(face);
        }
        // Halves on one side: the first on top, unless they're equals (a split card), then each
        // half's name, cost and type before its text.
        let split = matches!(s(card, "layout").as_str(), "split" | "aftermath");
        let mut out = PlaytestCard { name: s(card, "name"), ..one(first) };
        let mut text: Vec<String> = Vec::new();
        let head = |f: &Value| {
            [s(f, "name"), s(f, "mana_cost"), s(f, "type_line")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" \u{b7} ")
        };
        if split {
            out.cost = String::new();
            out.type_line = s(card, "type_line");
            out.pt = String::new();
        }
        for (i, f) in faces.iter().enumerate() {
            if split || i > 0 {
                text.push(head(f));
            }
            text.push(s(f, "oracle_text"));
        }
        out.text = text.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
        out
    }

    /// Draw the card `size` mm at [`DPI`] and save it in `dir`, named after what it says, so a
    /// changed card gets a new image. Returns the image's path.
    pub fn save(&self, size: (f64, f64), dir: &Path) -> Result<PathBuf, String> {
        let art = self.art.as_deref().map(load_art).transpose()?;
        let img = self.render(size, DPI, art.as_ref())?;
        std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't make {}: {e}", dir.display()))?;
        let path = dir.join(format!("{}-{:016x}.png", slug(&self.name), self.fingerprint(size)));
        img.save_with_format(&path, image::ImageFormat::Png).map_err(|e| format!("Couldn't save the card: {e}"))?;
        Ok(path)
    }

    /// A number that changes with anything the image shows, the art file's contents included.
    pub fn fingerprint(&self, size: (f64, f64)) -> u64 {
        let mut text = serde_json::to_string(self).unwrap_or_default();
        text.push_str(&format!("{:.2}x{:.2}", size.0, size.1));
        if let Some(m) = self.art.as_deref().and_then(|a| std::fs::metadata(a).ok()) {
            let modified = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
            text.push_str(&format!("{}:{modified}", m.len()));
        }
        // FNV-1a.
        text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
    }
}

/// Where playtest card images are kept.
pub fn dir() -> Option<PathBuf> {
    crate::paths::data_dir().map(|d| d.join("playtest"))
}

/// Open a picture for a card's art box.
pub fn load_art(path: &Path) -> Result<RgbaImage, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(image::open(path).map_err(|e| format!("Couldn't open the art, {name}: {e}"))?.into_rgba8())
}

/// A file name from a card's name: "Llanowar Elves" is "llanowar-elves".
fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s: String = s.trim_end_matches('-').chars().take(40).collect();
    if s.is_empty() { "card".to_owned() } else { s }
}

struct Fonts {
    regular: FontRef<'static>,
    medium: FontRef<'static>,
    semibold: FontRef<'static>,
}

impl Fonts {
    fn load() -> Result<Self, String> {
        let open = |bytes: &'static [u8]| FontRef::try_from_slice(bytes).map_err(|e| format!("Couldn't read the card font: {e}"));
        Ok(Fonts { regular: open(crate::fonts::INTER)?, medium: open(crate::fonts::INTER_MEDIUM)?, semibold: open(crate::fonts::INTER_SEMIBOLD)? })
    }
}

/// A rectangle in millimetres on the 63 × 88 mm card.
#[derive(Clone, Copy, Debug)]
struct Mm {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

impl Mm {
    fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        Mm { x0, y0, x1, y1 }
    }
    fn width(self) -> f64 {
        self.x1 - self.x0
    }
    fn height(self) -> f64 {
        self.y1 - self.y0
    }
    fn mid_x(self) -> f64 {
        (self.x0 + self.x1) / 2.0
    }
    fn mid_y(self) -> f64 {
        (self.y0 + self.y1) / 2.0
    }
    fn grow(self, d: f64) -> Self {
        Mm::new(self.x0 - d, self.y0 - d, self.x1 + d, self.y1 + d)
    }
    fn shrink(self, dx: f64, dy: f64) -> Self {
        Mm::new(self.x0 + dx, self.y0 + dy, self.x1 - dx, self.y1 - dy)
    }
    /// Where text `em` high sits centred in the rectangle.
    fn baseline(self, em: f64) -> f64 {
        self.mid_y() + em * 0.36
    }
}

/// A run of rules text: words, or a symbol in braces.
#[derive(Clone, Debug, PartialEq)]
enum Piece {
    Text(String),
    Symbol(String),
}

/// One word of rules text, which may hold symbols: "{T}:" is a symbol and a colon.
fn pieces(word: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut rest = word;
    while let Some(start) = rest.find('{') {
        let Some(len) = rest.get(start..).and_then(|r| r.find('}')) else { break };
        if start > 0 {
            out.push(Piece::Text(rest.get(..start).unwrap_or_default().to_owned()));
        }
        out.push(Piece::Symbol(rest.get(start + 1..start + len).unwrap_or_default().trim().to_uppercase()));
        rest = rest.get(start + len + 1..).unwrap_or_default();
    }
    if !rest.is_empty() {
        out.push(Piece::Text(rest.to_owned()));
    }
    out
}

struct Canvas {
    img: RgbaImage,
    /// Pixels per millimetre across and down.
    sx: f64,
    sy: f64,
    /// Symbols lighter and without their shadow, to save ink.
    low_ink: bool,
}

impl Canvas {
    /// Pixels per millimetre for text, which isn't stretched.
    fn s(&self) -> f64 {
        self.sx.min(self.sy)
    }

    fn blend(&mut self, x: i64, y: i64, c: [u8; 3], a: f32) {
        let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else { return };
        let Some(p) = self.img.get_pixel_mut_checked(x, y) else { return };
        let a = a.clamp(0.0, 1.0);
        let m = |old: u8, new: u8| (f32::from(old) * (1.0 - a) + f32::from(new) * a).round() as u8;
        *p = Rgba([m(p.0[0], c[0]), m(p.0[1], c[1]), m(p.0[2], c[2]), 255]);
    }

    /// Fill a rectangle with corners rounded `radius` mm, its edges smoothed.
    fn fill(&mut self, r: Mm, radius: f64, c: [u8; 3]) {
        let (x0, y0, x1, y1) = (r.x0 * self.sx, r.y0 * self.sy, r.x1 * self.sx, r.y1 * self.sy);
        let rad = (radius * self.s()).min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
        let (cx, cy, hw, hh) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0, (y1 - y0) / 2.0);
        for py in (y0.floor() as i64)..(y1.ceil() as i64) {
            for px in (x0.floor() as i64)..(x1.ceil() as i64) {
                // Signed distance from the pixel's centre to the rounded rectangle's edge.
                let (qx, qy) = ((px as f64 + 0.5 - cx).abs() - (hw - rad), (py as f64 + 0.5 - cy).abs() - (hh - rad));
                let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad;
                self.blend(px, py, c, (0.5 - d) as f32);
            }
        }
    }

    /// A box filled with `fill` and outlined `line` mm wide in `edge`.
    fn boxed(&mut self, r: Mm, radius: f64, fill: [u8; 3], edge: [u8; 3], line: f64) {
        self.fill(r.grow(line), radius + line, edge);
        self.fill(r, radius, fill);
    }

    /// A circle `d` mm across at (`cx`, `cy`) mm, in one colour or split down the middle in two.
    fn circle(&mut self, cx: f64, cy: f64, d: f64, left: [u8; 3], right: [u8; 3]) {
        let (cx, cy, r) = (cx * self.sx, cy * self.sy, d / 2.0 * self.s());
        for py in ((cy - r).floor() as i64)..((cy + r).ceil() as i64) {
            for px in ((cx - r).floor() as i64)..((cx + r).ceil() as i64) {
                let (x, y) = (px as f64 + 0.5, py as f64 + 0.5);
                let d = (x - cx).hypot(y - cy) - r;
                // A hybrid's colours meet on the diagonal, top right to bottom left.
                let c = if (x - cx) + (y - cy) < 0.0 { left } else { right };
                self.blend(px, py, c, (0.5 - d) as f32);
            }
        }
    }

    /// A mana or other symbol `d` mm across, centred on (`cx`, `cy`) mm.
    fn symbol(&mut self, fonts: &Fonts, cx: f64, cy: f64, d: f64, symbol: &str) {
        let colors = symbol_colors(symbol);
        let mut left = mana_color(colors.first().copied());
        let mut right = mana_color(colors.get(1).or(colors.first()).copied());
        if self.low_ink {
            (left, right) = (mix(left, WHITE, 0.35), mix(right, WHITE, 0.35));
            self.circle(cx, cy, d + 0.3, RULE, RULE);
        } else {
            self.circle(cx + d * 0.04, cy + d * 0.07, d, [40, 38, 36], [40, 38, 36]);
        }
        self.circle(cx, cy, d, left, right);
        let label = symbol_label(symbol);
        if label.is_empty() {
            return;
        }
        let mut em = d * 0.72;
        let fits = |c: &Canvas, em: f64| c.text_width_mm(&fonts.semibold, em, &label) <= d * 0.8;
        while em > d * 0.35 && !fits(self, em) {
            em *= 0.9;
        }
        let w = self.text_width_mm(&fonts.semibold, em, &label);
        self.text(&fonts.semibold, em, cx - w / 2.0, cy + em * 0.36, &label, INK, 0.0);
    }

    fn text_width_mm(&self, font: &FontRef, em: f64, s: &str) -> f64 {
        let scaled = font.as_scaled(PxScale::from((em * self.s()) as f32));
        let mut w = 0.0;
        let mut prev = None;
        for ch in s.chars() {
            let id = scaled.glyph_id(ch);
            if let Some(p) = prev {
                w += scaled.kern(p, id);
            }
            w += scaled.h_advance(id);
            prev = Some(id);
        }
        f64::from(w) / self.s()
    }

    /// Text `em` mm high from `x` mm along the baseline at `y` mm, leaning by `slant`.
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, font: &FontRef, em: f64, x: f64, y: f64, s: &str, c: [u8; 3], slant: f32) {
        let scale = PxScale::from((em * self.s()) as f32);
        let scaled = font.as_scaled(scale);
        let (mut caret, baseline) = ((x * self.sx) as f32, (y * self.sy) as f32);
        let mut prev = None;
        for ch in s.chars() {
            let id = scaled.glyph_id(ch);
            if let Some(p) = prev {
                caret += scaled.kern(p, id);
            }
            let glyph = id.with_scale_and_position(scale, point(caret, baseline));
            caret += scaled.h_advance(id);
            prev = Some(id);
            let Some(outline) = font.outline_glyph(glyph) else { continue };
            let b = outline.px_bounds();
            outline.draw(|gx, gy, cover| {
                let py = b.min.y + gy as f32;
                let px = b.min.x + gx as f32 + (baseline - py) * slant;
                self.blend(px.round() as i64, py.round() as i64, c, cover);
            });
        }
    }

    /// One line of text in a bar, shrunk until it's no wider than `room` mm.
    #[allow(clippy::too_many_arguments)]
    fn text_fitted(&mut self, font: &FontRef, s: &str, x: f64, bar: Mm, room: f64, em: f64, c: [u8; 3]) {
        let mut em = em;
        while em > 1.6 && self.text_width_mm(font, em, s) > room {
            em -= 0.05;
        }
        self.text(font, em, x, bar.baseline(em), s, c, 0.0);
    }

    /// Fill the art box with a picture, cropped to fit.
    fn picture(&mut self, r: Mm, art: &RgbaImage) {
        let (x0, y0) = ((r.x0 * self.sx).round() as i64, (r.y0 * self.sy).round() as i64);
        let (w, h) = (((r.x1 * self.sx).round() as i64 - x0).max(1) as u32, ((r.y1 * self.sy).round() as i64 - y0).max(1) as u32);
        let (aw, ah) = art.dimensions();
        if aw == 0 || ah == 0 {
            return;
        }
        // The largest part of the picture with the box's shape, from its middle.
        let box_aspect = f64::from(w) / f64::from(h);
        let (cw, ch) = if f64::from(aw) / f64::from(ah) > box_aspect {
            ((f64::from(ah) * box_aspect).round() as u32, ah)
        } else {
            (aw, (f64::from(aw) / box_aspect).round() as u32)
        };
        let crop = image::imageops::crop_imm(art, (aw - cw.min(aw)) / 2, (ah - ch.min(ah)) / 2, cw.min(aw), ch.min(ah)).to_image();
        let fitted = image::imageops::resize(&crop, w, h, FilterType::CatmullRom);
        for (px, py, p) in fitted.enumerate_pixels() {
            let a = f32::from(p.0[3]) / 255.0;
            self.blend(x0 + i64::from(px), y0 + i64::from(py), [p.0[0], p.0[1], p.0[2]], a);
        }
    }

    /// The rules text, then the flavour text leaning in grey, as large as fits in `r` mm up to
    /// `em` mm, centred up and down or from the top.
    fn rules(&mut self, fonts: &Fonts, r: Mm, text: &str, flavor: &str, em: f64, centred: bool) {
        let paragraphs = |s: &str, flavor: bool| -> Vec<(Vec<Vec<Piece>>, bool)> {
            s.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| (l.split_whitespace().map(pieces).collect(), flavor)).collect()
        };
        let mut paras = paragraphs(text, false);
        let first_flavor = paras.len();
        paras.extend(paragraphs(flavor, true));
        if paras.is_empty() {
            return;
        }
        let mut em = em;
        let (lines, height) = loop {
            let (lines, height) = self.wrap(fonts, &paras, first_flavor, r.width(), em);
            if height <= r.height() || em <= 1.6 {
                break (lines, height);
            }
            em -= 0.05;
        };
        let mut y = if centred { r.y0 + (r.height() - height).max(0.0) / 2.0 } else { r.y0 };
        let line_h = em * 1.22;
        for line in lines {
            y += line.gap_before;
            let base = y + em * 0.95;
            let (font, color, slant) = if line.flavor { (&fonts.regular, [84, 80, 76], 0.18) } else { (&fonts.regular, INK, 0.0) };
            let mut x = r.x0;
            for (i, word) in line.words.iter().enumerate() {
                if i > 0 {
                    x += self.text_width_mm(font, em, " ");
                }
                for p in word {
                    match p {
                        Piece::Text(t) => {
                            self.text(font, em, x, base, t, color, slant);
                            x += self.text_width_mm(font, em, t);
                        }
                        Piece::Symbol(s) => {
                            let d = em * 0.92;
                            self.symbol(fonts, x + d / 2.0 + em * 0.04, base - em * 0.34, d, s);
                            x += d + em * 0.08;
                        }
                    }
                }
            }
            y += line_h;
        }
    }

    /// Break paragraphs into lines `width` mm wide; returns them and their height in mm.
    fn wrap(&self, fonts: &Fonts, paras: &[(Vec<Vec<Piece>>, bool)], first_flavor: usize, width: f64, em: f64) -> (Vec<Line>, f64) {
        let word_w = |word: &[Piece]| -> f64 {
            word.iter()
                .map(|p| match p {
                    Piece::Text(t) => self.text_width_mm(&fonts.regular, em, t),
                    Piece::Symbol(_) => em * 1.0,
                })
                .sum()
        };
        let space = self.text_width_mm(&fonts.regular, em, " ");
        let mut lines: Vec<Line> = Vec::new();
        let mut height = 0.0;
        for (n, (words, flavor)) in paras.iter().enumerate() {
            // A little room between paragraphs, and a line's worth before the flavour text.
            let gap = match n {
                0 => 0.0,
                n if n == first_flavor => em * 0.7,
                _ => em * 0.35,
            };
            let mut line = Line { words: Vec::new(), flavor: *flavor, gap_before: gap };
            let mut used = 0.0;
            for word in words {
                let w = word_w(word);
                if !line.words.is_empty() && used + space + w > width {
                    height += line.gap_before + em * 1.22;
                    lines.push(std::mem::replace(&mut line, Line { words: Vec::new(), flavor: *flavor, gap_before: 0.0 }));
                    used = 0.0;
                }
                used += if line.words.is_empty() { w } else { space + w };
                line.words.push(word.clone());
            }
            height += line.gap_before + em * 1.22;
            lines.push(line);
        }
        (lines, height)
    }
}

struct Line {
    words: Vec<Vec<Piece>>,
    flavor: bool,
    /// Room above it, between paragraphs.
    gap_before: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mana_costs_read_with_or_without_braces() {
        assert_eq!(symbols("{2}{U}{U}"), ["2", "U", "U"]);
        assert_eq!(symbols("2UU"), ["2", "U", "U"]);
        assert_eq!(symbols("10r"), ["10", "R"]);
        assert_eq!(symbols("{W/U}{X}"), ["W/U", "X"]);
        assert_eq!(symbol_label("W/U"), "");
        assert_eq!(symbol_label("2/W"), "2");
        assert_eq!(symbol_label("G"), "G");
        let card = PlaytestCard { cost: "{1}{G}{W/U}".into(), ..PlaytestCard::default() };
        assert_eq!(card.colors(), ['W', 'U', 'G']);
        assert_eq!(pieces("{T}:"), [Piece::Symbol("T".into()), Piece::Text(":".into())]);
        assert_eq!(pieces("{g}."), [Piece::Symbol("G".into()), Piece::Text(".".into())]);
        assert_eq!(slug("Jace, the Mind Sculptor"), "jace-the-mind-sculptor");
    }

    #[test]
    fn a_card_draws_at_card_size_with_its_text() {
        let card = PlaytestCard {
            name: "Grove Keeper".into(),
            cost: "{1}{G}".into(),
            type_line: "Creature \u{2014} Elf Druid".into(),
            text: "{T}: Add {G}.\nWhen this creature enters, look at the top three cards of your library.".into(),
            flavor: "The forest remembers.".into(),
            pt: "1/2".into(),
            art: None,
            low_ink: false,
        };
        let img = card.render((63.0, 88.0), DPI, None).unwrap();
        assert_eq!(img.dimensions(), (744, 1039));
        // Black border, green frame, and dark text in the text box.
        assert_eq!(img.get_pixel(5, 500).0[..3], BORDER);
        assert_eq!(img.get_pixel(40, 500).0[..3], frame_color(&['G']));
        let text_box = (60..680).flat_map(|x| (640..940).map(move |y| (x, y)));
        assert!(text_box.filter(|&(x, y)| img.get_pixel(x, y).0[0] < 80).count() > 500, "rules text is drawn");
        // Something changed in what it says changes its file name.
        let other = PlaytestCard { pt: "2/2".into(), ..card.clone() };
        assert_ne!(card.fingerprint((63.0, 88.0)), other.fingerprint((63.0, 88.0)));
        let dir = std::env::temp_dir().join(format!("magiccraft-playtest-{}", std::process::id()));
        let path = card.save((63.0, 88.0), &dir).unwrap();
        assert!(path.file_name().unwrap().to_string_lossy().starts_with("grove-keeper-"));
        assert_eq!(image::image_dimensions(&path).unwrap(), (744, 1039));
        // A project keeps what the card says, to change it later.
        let entry = card.entry(path, 2);
        let back: CardEntry = serde_json::from_str(&serde_json::to_string(&entry).unwrap()).unwrap();
        assert_eq!((back.name.as_str(), back.copies, back.playtest.as_ref()), ("Grove Keeper", 2, Some(&card)));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Scryfall's text: every half of a split or adventure card, a planeswalker's loyalty.
    #[test]
    fn real_cards_read_from_scryfall() {
        use serde_json::json;
        let bolt = json!({ "name": "Lightning Bolt", "mana_cost": "{R}", "type_line": "Instant",
                           "oracle_text": "Lightning Bolt deals 3 damage to any target.", "flavor_text": "Not drawn." });
        let card = PlaytestCard::from_scryfall(&bolt, "Lightning Bolt");
        assert_eq!((card.cost.as_str(), card.type_line.as_str(), card.flavor.as_str(), card.low_ink), ("{R}", "Instant", "", true));
        let jace = json!({ "name": "Jace Beleren", "mana_cost": "{1}{U}{U}", "type_line": "Legendary Planeswalker \u{2014} Jace",
                           "oracle_text": "+2: Each player draws a card.", "loyalty": "3" });
        assert_eq!(PlaytestCard::from_scryfall(&jace, "Jace Beleren").pt, "3");
        let fire_ice = json!({ "name": "Fire // Ice", "layout": "split", "mana_cost": "{1}{R} // {1}{U}", "type_line": "Instant // Instant",
            "image_uris": { "png": "x" },
            "card_faces": [
                { "name": "Fire", "mana_cost": "{1}{R}", "type_line": "Instant", "oracle_text": "Fire deals 2 damage divided as you choose." },
                { "name": "Ice", "mana_cost": "{1}{U}", "type_line": "Instant", "oracle_text": "Tap target permanent.\nDraw a card." }
            ] });
        let card = PlaytestCard::from_scryfall(&fire_ice, "Fire // Ice");
        assert_eq!((card.name.as_str(), card.cost.as_str(), card.type_line.as_str()), ("Fire // Ice", "", "Instant // Instant"));
        assert_eq!(
            card.text,
            "Fire \u{b7} {1}{R} \u{b7} Instant\nFire deals 2 damage divided as you choose.\nIce \u{b7} {1}{U} \u{b7} Instant\nTap target permanent.\nDraw a card."
        );
        let giant = json!({ "name": "Bonecrusher Giant // Stomp", "layout": "adventure", "image_uris": { "png": "x" },
            "card_faces": [
                { "name": "Bonecrusher Giant", "mana_cost": "{2}{R}", "type_line": "Creature \u{2014} Giant", "oracle_text": "Whenever this creature becomes the target of a spell, it deals 2 damage to that spell's controller.", "power": "4", "toughness": "3" },
                { "name": "Stomp", "mana_cost": "{1}{R}", "type_line": "Instant \u{2014} Adventure", "oracle_text": "Stomp deals 2 damage to any target." }
            ] });
        let card = PlaytestCard::from_scryfall(&giant, "Bonecrusher Giant // Stomp");
        assert_eq!((card.name.as_str(), card.cost.as_str(), card.pt.as_str()), ("Bonecrusher Giant // Stomp", "{2}{R}", "4/3"));
        assert!(card.text.ends_with("Stomp \u{b7} {1}{R} \u{b7} Instant \u{2014} Adventure\nStomp deals 2 damage to any target."));
    }

    /// A low-ink card is mostly white, and takes a small part of the ink of a framed one.
    #[test]
    fn a_low_ink_card_takes_little_ink() {
        let card = PlaytestCard {
            name: "Thragtusk".into(),
            cost: "{4}{G}".into(),
            type_line: "Creature \u{2014} Beast".into(),
            text: "When this creature enters, you gain 5 life.\nWhen this creature leaves the battlefield, create a 3/3 green Beast creature token."
                .into(),
            pt: "5/3".into(),
            ..PlaytestCard::default()
        };
        let ink = |img: &RgbaImage| img.pixels().map(|p| crate::images::pixel_ink(p.0[0], p.0[1], p.0[2])).sum::<f64>() / img.pixels().len() as f64;
        let framed = card.render((63.0, 88.0), 100.0, None).unwrap();
        let low = PlaytestCard { low_ink: true, ..card }.render((63.0, 88.0), 100.0, None).unwrap();
        assert_eq!(low.dimensions(), framed.dimensions());
        assert_eq!(low.get_pixel(2, 2).0[..3], WHITE);
        let (framed, low) = (ink(&framed), ink(&low));
        assert!(low < 0.06 && low < framed / 8.0, "low ink {low:.3}, framed {framed:.3}");
    }

    #[test]
    fn long_rules_text_shrinks_to_fit() {
        let fonts = Fonts::load().unwrap();
        let c = Canvas { img: RgbaImage::new(1, 1), sx: 300.0 / 25.4, sy: 300.0 / 25.4, low_ink: false };
        let long = "Flying, vigilance. Whenever this creature attacks, draw a card, then discard a card. ".repeat(6);
        let paras = vec![(long.split_whitespace().map(pieces).collect::<Vec<_>>(), false)];
        let (_, big) = c.wrap(&fonts, &paras, 1, 51.4, 3.1);
        let (_, small) = c.wrap(&fonts, &paras, 1, 51.4, 2.0);
        assert!(big > 24.4 && small < big, "{big} {small}");
    }
}
