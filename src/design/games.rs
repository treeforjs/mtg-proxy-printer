//! Things for card games: a deck box sized for a deck and the sleeves it's in, card
//! dividers with tabs, labelled by set or colour, and counters and tokens to punch out.
//! Dividers and counters print, then cut: each is a piece made as Flatten makes one, its
//! face and words printed and only its outline cut, laid out inside the registration marks
//! of a page, page after page.

use std::collections::BTreeSet;

use serde_json::Value;

use super::geom::{self, Affine, Bounds, Point};
use super::template::{self, BoxSize, GAP_MM, MIN_MM, Templates, Which};
use super::text::{self, Text, TextAlign};
use super::{Design, Kind, Material, Shape, print};
use crate::cutter::gpgl::Mat;
use crate::layout::LayoutSettings;
use crate::project::CardEntry;

/// A bare card's thickness. Magic cards are printed on card of about 0.3 mm (12 pt), so
/// 100 of them stack to about 31 mm.
pub const CARD_MM: f64 = 0.31;
/// A card in a penny sleeve: the film is thin, about 0.04 mm a side, so 100 stack to about
/// 40 mm.
pub const PENNY_MM: f64 = 0.40;
/// A card in a standard sleeve (Dragon Shield, Ultra Pro and the like, about 0.15 mm a
/// side): 100 stack to about 62 mm, as measured decks of 100 do (60 to 65 mm).
pub const STANDARD_MM: f64 = 0.62;
/// A card in a perfect-fit inner sleeve inside a standard one: 100 stack to about 75 mm.
pub const DOUBLE_MM: f64 = 0.75;
/// How much bigger a penny sleeve is than its card, across and down: they're sold as
/// 2⅝ × 3⅝ in (about 66.5 × 92 mm) for 63 × 88 mm cards.
pub const PENNY_GROWS_MM: (f64, f64) = (3.5, 4.0);
/// How much bigger a standard sleeve is: 66 × 91 mm for 63 × 88 mm cards.
pub const STANDARD_GROWS_MM: (f64, f64) = (3.0, 3.0);
/// How much bigger the outer sleeve of a double-sleeved card is: about 67 × 92 mm.
pub const DOUBLE_GROWS_MM: (f64, f64) = (4.0, 4.0);
/// Room left round the deck, across and down, so it slides in and out.
pub const ROOM_MM: f64 = 2.0;
/// Room left for this many cards more than the deck, so it isn't a squeeze.
pub const SPARE_CARDS: u32 = 5;

/// What the cards are in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sleeves {
    None,
    Penny,
    #[default]
    Standard,
    Double,
}

impl Sleeves {
    pub const ALL: [Sleeves; 4] = [Sleeves::None, Sleeves::Penny, Sleeves::Standard, Sleeves::Double];

    pub fn label(self) -> &'static str {
        match self {
            Sleeves::None => "No sleeves",
            Sleeves::Penny => "Penny sleeves",
            Sleeves::Standard => "Standard sleeves",
            Sleeves::Double => "Double-sleeved",
        }
    }

    /// One card's thickness in them, in millimetres.
    pub fn thickness(self) -> f64 {
        match self {
            Sleeves::None => CARD_MM,
            Sleeves::Penny => PENNY_MM,
            Sleeves::Standard => STANDARD_MM,
            Sleeves::Double => DOUBLE_MM,
        }
    }

    /// The size of a card `w` × `h` in them.
    pub fn sleeved(self, (w, h): (f64, f64)) -> (f64, f64) {
        let (gw, gh) = match self {
            Sleeves::None => (0.0, 0.0),
            Sleeves::Penny => PENNY_GROWS_MM,
            Sleeves::Standard => STANDARD_GROWS_MM,
            Sleeves::Double => DOUBLE_GROWS_MM,
        };
        (w + gw, h + gh)
    }
}

/// How a deck box closes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeckStyle {
    /// A tuck box, the cards standing up in it, taken out at the top.
    #[default]
    Tuck,
    /// A box with a lid that slips over it, the cards lying flat in it.
    Lid,
}

impl DeckStyle {
    pub const ALL: [DeckStyle; 2] = [DeckStyle::Tuck, DeckStyle::Lid];

    pub fn label(self) -> &'static str {
        match self {
            DeckStyle::Tuck => "Tuck box",
            DeckStyle::Lid => "With a lid",
        }
    }
}

/// A deck: the size of its cards, how many there are, and what they're in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Deck {
    /// A card's width and height, in millimetres, unsleeved.
    pub card: (f64, f64),
    pub cards: u32,
    pub sleeves: Sleeves,
    pub style: DeckStyle,
}

impl Default for Deck {
    fn default() -> Self {
        Self { card: (63.0, 88.0), cards: 60, sleeves: Sleeves::Standard, style: DeckStyle::Tuck }
    }
}

impl Deck {
    /// How thick the deck is, with room for [`SPARE_CARDS`] more.
    pub fn stack(&self) -> f64 {
        f64::from(self.cards.saturating_add(SPARE_CARDS)) * self.sleeves.thickness()
    }

    /// The inside of a box it slides into, with [`ROOM_MM`] to spare round the cards: a tuck
    /// box as wide as a card, as deep as the deck and as tall as a card; a box with a lid as
    /// wide and deep as a card lying flat, and as tall as the deck.
    pub fn inside(&self) -> BoxSize {
        let (w, h) = self.sleeves.sleeved(self.card);
        let stack = self.stack().max(MIN_MM);
        match self.style {
            DeckStyle::Tuck => BoxSize { w: w + ROOM_MM, d: stack, h: h + ROOM_MM },
            DeckStyle::Lid => BoxSize { w: w + ROOM_MM, d: h + ROOM_MM, h: stack },
        }
    }

    /// How deep a box with a lid's lid is: half as deep as the box, to lift off easily.
    pub fn lid(&self) -> f64 {
        (self.inside().h / 2.0).max(10.0)
    }

    /// Whether a box can be made for it: it has cards, of a size a box can be.
    pub fn check(&self) -> Result<(), String> {
        if self.cards == 0 {
            return Err("A deck box needs at least one card in it.".into());
        }
        let (w, h) = self.card;
        if w.is_nan() || h.is_nan() || w < 20.0 || h < 20.0 {
            return Err("A card needs to be at least 20 mm each way.".into());
        }
        Ok(())
    }
}

/// A box for the deck, as a tuck box or a box with a lid, turned or with the lid below the
/// box when that fits `material_w` and side by side doesn't.
pub fn deck_box(deck: &Deck, material_w: f64) -> Result<Vec<Vec<Shape>>, String> {
    deck.check()?;
    let inside = deck.inside();
    let wide = |parts: &[Vec<Shape>]| template::bounds(parts).is_some_and(|b| b.w() > material_w + 1e-6);
    match deck.style {
        DeckStyle::Tuck => {
            let part: Vec<Shape> =
                template::tuck_box(&inside)?.into_iter().map(|s| Shape { name: s.name.replacen("Tuck box", "Deck box", 1), ..s }).collect();
            let turned = vec![turned(&part)];
            let parts = vec![part];
            Ok(if wide(&parts) && !wide(&turned) { turned } else { parts })
        }
        DeckStyle::Lid => {
            let mut parts = template::lid_box(&inside, deck.lid())?;
            if wide(&parts)
                && let (Some(b), Some(l)) =
                    (template::bounds(parts.get(..1).unwrap_or_default()), template::bounds(parts.get(1..).unwrap_or_default()))
            {
                let (dx, dy) = (b.x0 - l.x0, b.y1 + GAP_MM - l.y0);
                for s in parts.iter_mut().skip(1).flatten() {
                    s.x += dx;
                    s.y += dy;
                }
            }
            Ok(parts)
        }
    }
}

/// The shapes turned a quarter, as outlines (and folds) of their own.
fn turned(part: &[Shape]) -> Vec<Shape> {
    part.iter().map(|s| Shape { op: s.op, ..Shape::from_path(&geom::transform(&s.world(), &Affine::rotate(90.0)), &s.name) }).collect()
}

/// Where printed pieces go: inside a page's registration marks, clear of the space kept
/// round each mark.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub area: Bounds,
    pub zones: Vec<Bounds>,
    /// The material and mat a design takes to print the page; None for rows across the
    /// material, which aren't a page.
    pub page: Option<(Material, Mat)>,
    /// What it is, to say what doesn't fit on it: "a Letter portrait page".
    pub label: String,
}

impl Sheet {
    /// The page a design prints: its own material when that's a sheet the printer takes, on
    /// a mat, or else a page of the paper the layout names, on a mat it fits, since what's
    /// printed is cut from the page on a mat rather than from the roll.
    pub fn for_design(design: &Design, layout: &LayoutSettings) -> Result<Sheet, String> {
        let on = |material: Material, mat: Mat| Design { material, mat, ..Design::default() };
        let (d, page) = match print::page(&on(design.material, design.mat), layout) {
            Ok(page) => (on(design.material, design.mat), page),
            Err(_) => {
                let paper = crate::layout::paper_size(&layout.paper)
                    .or_else(|| crate::layout::paper_size("letter"))
                    .ok_or("There's no paper size to print on.")?;
                // Legal is longer than the 12 in mat.
                let mat = if paper.height > 304.8 { Mat::Mat12x24 } else { Mat::Mat12x12 };
                let d = on(Material { w: paper.width, h: paper.height }, mat);
                let page = print::page(&d, layout)?;
                (d, page)
            }
        };
        Ok(Sheet {
            area: page.area().expand(-0.5),
            zones: page.clear_zones(),
            page: Some((d.material, d.mat)),
            label: format!("a {} page", page.label()),
        })
    }

    /// Rows as wide as the material, as long as they need to be.
    pub fn across(material_w: f64) -> Sheet {
        Sheet { area: Bounds::new(0.0, 0.0, material_w, f64::INFINITY), zones: Vec::new(), page: None, label: "the material".into() }
    }
}

/// Printed pieces laid out a page at a time.
#[derive(Clone, Debug, PartialEq)]
pub struct Pages {
    /// The pieces, a page full at a time, each where it goes on its page. Shapes with the
    /// same group go together, as a part (a piece and its folds), and are grouped when
    /// they're added.
    pub pages: Vec<Vec<Shape>>,
    /// How many fit on a page, and how many there are in all.
    pub per_page: usize,
    pub total: usize,
    /// What's to know about how they went on the pages, if anything: a box made in two
    /// pieces to fit, say.
    pub note: Option<String>,
}

impl Pages {
    /// Each piece a part of its own (with what's grouped with it), page after page, as
    /// templates are made.
    pub fn parts(self) -> Vec<Vec<Shape>> {
        let mut parts: Vec<(Option<u64>, Vec<Shape>)> = Vec::new();
        for page in self.pages {
            let first = parts.len();
            for s in page {
                match parts.iter_mut().skip(first).find(|(g, _)| g.is_some() && *g == s.group) {
                    Some((_, part)) => part.push(Shape { group: None, ..s }),
                    None => parts.push((s.group, vec![Shape { group: None, ..s }])),
                }
            }
        }
        parts.into_iter().map(|(_, part)| part).collect()
    }

    /// How many pages they take.
    pub fn count(&self) -> usize {
        self.pages.len()
    }
}

/// The room left between printed pieces on a page.
pub const PRINTED_GAP_MM: f64 = 4.0;

/// Lay `pieces` out in rows `gap` apart, in the middle of the sheet clear of its marks, a
/// page full at a time. `what` names one, to say when not even one fits.
pub(super) fn lay_out(pieces: Vec<Shape>, sheet: &Sheet, gap: f64, what: &str) -> Result<Pages, String> {
    lay_out_parts(pieces.into_iter().map(|p| vec![p]).collect(), sheet, gap, what)
}

/// [`lay_out`] for parts of more than one shape (a piece and its folds, say), each moved as
/// one and grouped, when it's more than one shape, when it's added.
pub(super) fn lay_out_parts(parts: Vec<Vec<Shape>>, sheet: &Sheet, gap: f64, what: &str) -> Result<Pages, String> {
    let total = parts.len();
    let boxes: Vec<Option<Bounds>> = parts.iter().map(|p| geom::union_all(p.iter().filter_map(Shape::bounds))).collect();
    let (cw, ch) = boxes.iter().flatten().fold((0.0_f64, 0.0_f64), |(w, h), b| (w.max(b.w()), h.max(b.h())));
    let a = sheet.area;
    let inside = if sheet.page.is_some() { " inside the registration marks" } else { "" };
    let too_big = || format!("{what} doesn't fit on {}{inside}. Make it smaller.", sheet.label);
    let long = a.h().is_finite();
    let cols = ((a.w() + gap) / (cw + gap)).floor();
    let rows = if long { ((a.h() + gap) / (ch + gap)).floor() } else { (total as f64 / cols).ceil().max(1.0) };
    if !(cols >= 1.0 && rows >= 1.0) {
        return Err(too_big());
    }
    let (cols, rows) = (cols as usize, rows as usize);
    let x0 = a.x0 + (a.w() - (cols as f64 * (cw + gap) - gap)) / 2.0;
    let y0 = if long { a.y0 + (a.h() - (rows as f64 * (ch + gap) - gap)) / 2.0 } else { a.y0 };
    let cells: Vec<Point> = (0..rows)
        .flat_map(|r| (0..cols).map(move |c| (x0 + c as f64 * (cw + gap), y0 + r as f64 * (ch + gap))))
        .filter(|&(x, y)| !sheet.zones.iter().any(|z| Bounds::new(x, y, x + cw, y + ch).intersects(z)))
        .collect();
    if cells.is_empty() {
        return Err(too_big());
    }
    let per_page = cells.len();
    let mut pages: Vec<Vec<Shape>> = Vec::new();
    for (k, (part, b)) in parts.into_iter().zip(boxes).enumerate() {
        let Some(&(x, y)) = cells.get(k % per_page) else { continue };
        let (dx, dy) = b.map_or((0.0, 0.0), |b| (x + (cw - b.w()) / 2.0 - b.x0, y + (ch - b.h()) / 2.0 - b.y0));
        let group = (part.len() > 1).then_some(k as u64 + 1);
        let moved = part.into_iter().map(|s| Shape { x: s.x + dx, y: s.y + dy, group: group.or(s.group), ..s });
        match pages.last_mut() {
            Some(page) if k % per_page != 0 => page.extend(moved),
            _ => pages.push(moved.collect()),
        }
    }
    Ok(Pages { pages, per_page, total, note: None })
}

impl Design {
    /// Add printed pieces where they are on the sheet, page after page, the design taking
    /// the sheet's page and mat so it prints them, in one go. In a design that prints
    /// already, they go on the pages after the last with something on it, so they don't
    /// land on what's there. Shapes on a page with the same group are grouped, in a group
    /// of their own. Returns their ids.
    pub fn add_printed(&mut self, pages: Vec<Vec<Shape>>, sheet: &Sheet) -> Vec<u64> {
        if pages.iter().all(Vec::is_empty) {
            return Vec::new();
        }
        if let Some((material, mat)) = sheet.page {
            self.material = material;
            self.mat = mat;
        }
        let first = if sheet.page.is_some() && print::prints(self) { super::pages::next_free(self) } else { 0 };
        let mut ids = Vec::new();
        for (k, page) in pages.into_iter().enumerate() {
            let along = super::pages::offset(self, first + k);
            let mut parts: Vec<(u64, Vec<u64>)> = Vec::new();
            for s in page {
                let part = s.group;
                let id = self.add(Shape { x: s.x + along, group: None, ..s });
                ids.push(id);
                match (part, part.and_then(|g| parts.iter_mut().find(|(p, _)| *p == g))) {
                    (_, Some((_, with))) => with.push(id),
                    (Some(g), None) => parts.push((g, vec![id])),
                    (None, None) => {}
                }
            }
            for (_, part) in parts {
                self.group(&part);
            }
            if sheet.page.is_some() {
                self.pages = self.pages.max(first + k + 1);
            }
        }
        ids
    }
}

/// The label laid out in a bold face, its lines centred, on one line or (when it's two
/// words or more) on two, whichever comes out bigger: as big as `scale` lets it be (the most
/// a box `w` × `h` can be scaled by to fit), and no bigger than `max_em` (a font size).
pub(super) fn fitted(label: &str, max_em: f64, scale: impl Fn(f64, f64) -> f64) -> Option<Text> {
    let one = label.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.is_empty() {
        return None;
    }
    let mut tries = vec![one.clone()];
    // Two lines, broken at the space nearest the middle.
    if let Some(at) = one.match_indices(' ').map(|(i, _)| i).min_by_key(|i| i.abs_diff(one.len() / 2))
        && let Some((a, b)) = one.split_at_checked(at)
    {
        tries.push(format!("{a}\n{}", b.trim_start()));
    }
    let base = Text { bold: text::styles(text::FALLBACK).0, align: TextAlign::Centre, size: 10.0, ..Text::new("") };
    let mut best: Option<Text> = None;
    for words in tries {
        let t = Text { text: words, ..base.clone() };
        let (w, h) = t.laid().size;
        if !(w > 0.0 && h > 0.0) {
            continue;
        }
        let size = (t.size * scale(w, h)).min(max_em);
        if size > 0.0 && best.as_ref().is_none_or(|b| size > b.size + 1e-9) {
            best = Some(Text { size, ..t });
        }
    }
    best
}

/// Black or white, whichever reads better on `ink`.
pub(super) fn lettering(ink: [u8; 3]) -> [u8; 3] {
    let luma = 0.299 * f64::from(ink[0]) + 0.587 * f64::from(ink[1]) + 0.114 * f64::from(ink[2]);
    if luma > 150.0 { [0x1C, 0x1C, 0x1E] } else { [0xFF, 0xFF, 0xFF] }
}

/// `ink` mixed with plenty of white, for a face that takes little ink.
fn pale(ink: [u8; 3]) -> [u8; 3] {
    ink.map(|c| (f64::from(c) + (255.0 - f64::from(c)) * 0.8).round() as u8)
}

/// How tall a divider's tab is, above the card.
pub const TAB_MM: f64 = 10.0;
/// The band of the tab's colour across the top of a divider, under its tab.
const BAND_MM: f64 = 4.0;
/// A divider's bottom corners, rounded like a card's.
const DIVIDER_CORNER_MM: f64 = 3.0;
/// The biggest a tab's label is, as a font size.
const TAB_EM_MM: f64 = 5.0;

/// Magic's colours as cards are sorted by them, and the ink a divider for each prints in:
/// a cream that shows on white paper, the usual blue, black, red and green, gold for cards
/// of more than one colour, and grey for those of none.
pub const COLOURS: [(&str, [u8; 3]); 7] = [
    ("White", [0xF3, 0xEA, 0xCB]),
    ("Blue", [0x1E, 0x6B, 0xB8]),
    ("Black", [0x2B, 0x2B, 0x2E]),
    ("Red", [0xC8, 0x37, 0x2D]),
    ("Green", [0x2F, 0x80, 0x46]),
    ("Multicolour", [0xD2, 0xA6, 0x3C]),
    ("Colourless", [0xB4, 0xB8, 0xBE]),
];
/// The ink of a divider whose label isn't one of the colours.
pub const PLAIN_INK: [u8; 3] = [0xD5, 0xDA, 0xE0];
/// The letters Magic writes its colours with, in the order of [`COLOURS`].
const COLOUR_LETTERS: &str = "WUBRG";

/// The ink of a divider with this label: its colour when the label names one of Magic's
/// (spelt "colour" or "color", or as "gold" or "multi"), or plain.
pub fn ink_of(label: &str) -> [u8; 3] {
    let l = label.trim().to_lowercase().replace("color", "colour");
    let name = match l.as_str() {
        "gold" | "multi" | "multicoloured" | "multi-colour" | "multi-coloured" => "multicolour",
        other => other,
    };
    COLOURS.iter().find(|(n, _)| n.to_lowercase() == name).map_or(PLAIN_INK, |(_, c)| *c)
}

/// Card dividers: their labels, a line each, and how their tabs step across.
#[derive(Clone, Debug, PartialEq)]
pub struct Dividers {
    pub labels: String,
    /// How many places across the top the tabs step through.
    pub tabs: u32,
    /// The sets and colours of the deck they were made for, to label them by.
    pub deck: Option<DeckLabels>,
}

impl Default for Dividers {
    fn default() -> Self {
        Self { labels: all_colours(), tabs: 3, deck: None }
    }
}

impl Dividers {
    /// The labels, a divider each: the lines typed, trimmed, blank ones left out.
    pub fn labels(&self) -> Vec<&str> {
        self.labels.lines().map(str::trim).filter(|l| !l.is_empty()).collect()
    }
}

/// Every colour, a line each.
pub fn all_colours() -> String {
    COLOURS.iter().map(|(n, _)| *n).collect::<Vec<_>>().join("\n")
}

/// One divider for cards `w` × `h`, its tab in place `at` of `tabs` across the top. It
/// prints a pale face, its tab and a band under it in its ink, and its label on the tab,
/// and is cut round its outline.
pub fn divider(label: &str, (w, h): (f64, f64), at: u32, tabs: u32) -> Shape {
    let tw = w / f64::from(tabs.max(1));
    let (tx0, tx1) = (tw * f64::from(at), tw * f64::from(at + 1));
    let slant = (TAB_MM * 0.25).min(tw * 0.15);
    let t = TAB_MM;
    // Across the top from the left, up over the tab, its sides slanting in.
    let mut top = vec![(0.0, t)];
    if tx0 > 1e-9 {
        top.push((tx0, t));
    }
    top.extend([(tx0 + slant, 0.0), (tx1 - slant, 0.0)]);
    if tx1 < w - 1e-9 {
        top.push((tx1, t));
    }
    top.push((w, t));
    let r = DIVIDER_CORNER_MM.min(w / 4.0).min(h / 4.0);
    let mut pts = top.clone();
    pts.push((w, t + h - r));
    pts.extend(template::arc((w - r, t + h - r), r, 0.0, 90.0));
    pts.push((r, t + h));
    pts.extend(template::arc((r, t + h - r), r, 90.0, 180.0));
    let mut band = top;
    band.extend([(w, t + BAND_MM), (0.0, t + BAND_MM)]);
    let ink = ink_of(label);
    let mut piece = template::cut(&format!("{label} divider"), &pts);
    let (cx, cy) = (piece.x, piece.y);
    let here = |s: Shape| Shape { x: s.x - cx, y: s.y - cy, ..s };
    let mut parts =
        vec![here(Shape { colour: pale(ink), ..template::cut("Face", &pts) }), here(Shape { colour: ink, ..template::cut("Tab", &band) })];
    let (room_w, room_h) = (tx1 - tx0 - 2.0 * slant - 2.0, t - 3.0);
    if let Some(words) = fitted(label, TAB_EM_MM, |lw, lh| (room_w / lw).min(room_h / lh)) {
        parts.push(here(Shape { colour: lettering(ink), ..Shape::new(Kind::Text(words), ((tx0 + tx1) / 2.0, t / 2.0)) }));
    }
    piece.parts = parts;
    piece.colour = ink;
    piece.print = true;
    piece
}

/// A divider for each label, the size of a sleeved card of the deck, laid out on the sheet.
pub fn dividers(deck: &Deck, d: &Dividers, sheet: &Sheet) -> Result<Pages, String> {
    let labels = d.labels();
    if labels.is_empty() {
        return Err("Type a label for each divider, a line each.".into());
    }
    let (w, h) = deck.sleeves.sleeved(deck.card);
    if w.is_nan() || h.is_nan() || w < 20.0 || h < 20.0 {
        return Err("A card needs to be at least 20 mm each way.".into());
    }
    let tabs = d.tabs.clamp(3, 5);
    let pieces = labels.iter().enumerate().map(|(k, l)| divider(l, (w, h), k as u32 % tabs, tabs)).collect();
    lay_out(pieces, sheet, PRINTED_GAP_MM, "A divider")
}

/// What a deck's cards say about their sets and colours, to label dividers by.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeckLabels {
    /// The deck's name.
    pub name: String,
    /// Its sets, by name where Scryfall gave one and by code where not, in alphabetical
    /// order.
    pub sets: Vec<String>,
    /// Its colours, in the order of [`COLOURS`].
    pub colours: Vec<String>,
    /// How many of its cards' colours aren't known: pictures of your own, or cards Scryfall
    /// didn't find.
    pub unknown: usize,
}

/// The printings of a deck's cards to look up: the set and collector number of each that
/// has them, tokens and playtest cards left out.
pub fn printings(cards: &[CardEntry]) -> Vec<(String, String)> {
    cards.iter().filter(|c| !c.token && c.playtest.is_none() && c.copies > 0).filter_map(|c| Some((c.set.clone()?, c.number.clone()?))).collect()
}

/// A deck's sets and colours, from its cards and the card objects Scryfall gave for them
/// (`found`). A playtest card's colours come from its mana cost. Tokens are left out.
pub fn deck_labels(name: &str, cards: &[CardEntry], found: &[Value]) -> DeckLabels {
    let field = |c: &Value, k: &str| c.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let card_of =
        |set: &str, number: &str| found.iter().find(|c| field(c, "set").eq_ignore_ascii_case(set) && field(c, "collector_number") == number);
    let mut sets = BTreeSet::new();
    let mut have = [false; 7];
    let mut unknown = 0;
    for c in cards.iter().filter(|c| !c.token && c.copies > 0) {
        let card = c.set.as_deref().zip(c.number.as_deref()).and_then(|(s, n)| card_of(s, n));
        if let Some(set) = &c.set {
            sets.insert(card.map(|v| field(v, "set_name")).filter(|n| !n.is_empty()).unwrap_or_else(|| set.to_uppercase()));
        }
        let letters = match (&c.playtest, card) {
            (Some(p), _) => Some(crate::playtest::symbols(&p.cost).concat()),
            (None, Some(v)) => colours_of(v),
            (None, None) => None,
        };
        match letters.and_then(|l| have.get_mut(colour_index(&l))) {
            Some(h) => *h = true,
            None => unknown += 1,
        }
    }
    let colours = COLOURS.iter().zip(have).filter(|(_, h)| *h).map(|((n, _), _)| (*n).to_owned()).collect();
    DeckLabels { name: name.to_owned(), sets: sets.into_iter().collect(), colours, unknown }
}

/// A card object's colours, as letters: its own, or its front face's for a card of two
/// faces.
fn colours_of(card: &Value) -> Option<String> {
    let list = card.get("colors").or_else(|| card.get("card_faces")?.as_array()?.first()?.get("colors"))?.as_array()?;
    Some(list.iter().filter_map(Value::as_str).collect())
}

/// Which of [`COLOURS`] a card whose colours are these letters goes under.
fn colour_index(letters: &str) -> usize {
    let mut found: Vec<usize> = letters.chars().filter_map(|c| COLOUR_LETTERS.find(c)).collect();
    found.sort_unstable();
    found.dedup();
    match found.as_slice() {
        [] => 6,
        [one] => *one,
        _ => 5,
    }
}

/// The counters and markers there are, and the ink each prints in: words and plain colours,
/// nothing of any game's artwork or symbols.
pub const COUNTERS: [(&str, [u8; 3]); 21] = [
    ("+1/+1", [0x2F, 0x80, 0x46]),
    ("\u{2212}1/\u{2212}1", [0x8E, 0x2B, 0x2B]),
    ("Poison", [0x4A, 0x6B, 0x22]),
    ("Life", [0xC8, 0x37, 0x4F]),
    ("Loyalty", [0x4B, 0x4F, 0x5C]),
    ("Energy", [0xF2, 0xC1, 0x2E]),
    ("Experience", [0x6B, 0x4C, 0x9A]),
    ("Charge", [0x1E, 0x6B, 0xB8]),
    ("Shield", [0x9A, 0xA9, 0xB8]),
    ("Stun", [0xE0, 0x7B, 0x26]),
    ("Oil", [0x33, 0x3A, 0x40]),
    ("Lore", [0xC8, 0xA9, 0x6E]),
    ("Treasure", [0xD2, 0xA6, 0x3C]),
    ("Food", [0xC9, 0x8B, 0x4B]),
    ("Clue", [0x5B, 0x7C, 0x99]),
    ("Blood", [0x8B, 0x1A, 0x2B]),
    ("Map", [0x7F, 0xA9, 0x8B]),
    ("Monarch", [0x7A, 0x3E, 0x9D]),
    ("Initiative", [0x2F, 0x4F, 0x6F]),
    ("City\u{2019}s Blessing", [0xF0, 0xE6, 0xC8]),
    ("Day/Night", [0xF4, 0xD3, 0x5E]),
];
/// The ink of a counter of your own.
pub const OWN_INK: [u8; 3] = [0x5B, 0x63, 0x70];
/// The most of each counter there can be.
pub const MOST_OF_EACH: u32 = 99;
/// The room left between counters on the page: enough for the blade to go round each.
const COUNTER_GAP_MM: f64 = 3.0;

/// A counter's shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CounterShape {
    #[default]
    Round,
    Square,
}

impl CounterShape {
    pub const ALL: [CounterShape; 2] = [CounterShape::Round, CounterShape::Square];

    pub fn label(self) -> &'static str {
        match self {
            CounterShape::Round => "Round",
            CounterShape::Square => "Rounded square",
        }
    }
}

/// Counters and tokens to punch out: how many of each, and how big they are.
#[derive(Clone, Debug, PartialEq)]
pub struct Counters {
    /// How many of each of [`COUNTERS`].
    pub counts: [u32; COUNTERS.len()],
    /// A counter of your own: its words, and how many.
    pub own: String,
    pub own_count: u32,
    /// How big each is across, in millimetres.
    pub size: f64,
    pub shape: CounterShape,
}

impl Default for Counters {
    fn default() -> Self {
        let mut counts = [0; COUNTERS.len()];
        // Ten +1/+1 counters, to start with.
        if let Some(n) = counts.first_mut() {
            *n = 10;
        }
        Self { counts, own: String::new(), own_count: 0, size: 18.0, shape: CounterShape::Round }
    }
}

impl Counters {
    /// How many there are in all.
    pub fn total(&self) -> u32 {
        let own = if self.own.trim().is_empty() { 0 } else { self.own_count.min(MOST_OF_EACH) };
        self.counts.iter().map(|n| (*n).min(MOST_OF_EACH)).sum::<u32>() + own
    }
}

/// One counter `size` across: its face printed in `ink`, its words printed as big as fits
/// inside it, and cut round its edge.
pub fn counter(label: &str, ink: [u8; 3], size: f64, shape: CounterShape) -> Shape {
    let kind = match shape {
        CounterShape::Round => Kind::Ellipse { w: size, h: size },
        CounterShape::Square => Kind::Rect { w: size, h: size, corner: size * 0.2 },
    };
    let mut piece = Shape { name: label.to_owned(), ..Shape::new(kind.clone(), (0.0, 0.0)) };
    let mut parts = vec![Shape { colour: ink, ..Shape::new(kind, (0.0, 0.0)) }];
    // The words keep a little in from the edge: inside a circle, or a square, this wide.
    let room = size * 0.78;
    let scale = |w: f64, h: f64| match shape {
        CounterShape::Round => room / w.hypot(h),
        CounterShape::Square => (room / w).min(room / h),
    };
    if let Some(words) = fitted(label, size * 0.3, scale) {
        parts.push(Shape { colour: lettering(ink), ..Shape::new(Kind::Text(words), (0.0, 0.0)) });
    }
    piece.parts = parts;
    piece.colour = ink;
    piece.print = true;
    piece
}

/// As many of each counter as asked for, in rows on the sheet.
pub fn counters(c: &Counters, sheet: &Sheet) -> Result<Pages, String> {
    if c.size.is_nan() || c.size < 8.0 {
        return Err("A counter needs to be at least 8 mm across.".into());
    }
    let own = c.own.trim();
    let wanted =
        COUNTERS.iter().zip(c.counts).map(|(&(label, ink), n)| (label, ink, n)).chain((!own.is_empty()).then_some((own, OWN_INK, c.own_count)));
    let mut pieces = Vec::new();
    for (label, ink, n) in wanted.filter(|w| w.2 > 0) {
        let one = counter(label, ink, c.size, c.shape);
        pieces.extend(std::iter::repeat_n(one, n.min(MOST_OF_EACH) as usize));
    }
    if pieces.is_empty() {
        return Err("Choose how many of each counter to make.".into());
    }
    lay_out(pieces, sheet, COUNTER_GAP_MM, "A counter")
}

impl Templates {
    /// A printed template (card dividers, counters, a deck box printed on the outside, a QR
    /// code or barcode to print, dice, papercraft or a life counter), laid out on the sheet,
    /// page after page. Other templates are made with [`Templates::make`]; dice and
    /// papercraft that don't print are laid out in rows across the material here too.
    pub fn make_on(&self, sheet: &Sheet) -> Result<Pages, String> {
        match self.which {
            Which::Dividers => dividers(&self.deck, &self.dividers, sheet),
            Which::Counters => counters(&self.counters, sheet),
            Which::DeckBox if self.face.print => super::deck_box::printed(&self.deck, &self.face, sheet),
            Which::QrCode => super::codes::on_sheet(&self.codes, super::codes::Code::Qr, sheet),
            Which::Barcode => super::codes::on_sheet(&self.codes, super::codes::Code::Bar, sheet),
            Which::Dice => super::dice::on_sheet(&self.dice, sheet),
            Which::Papercraft => super::papercraft::on_sheet(&self.papercraft, sheet),
            Which::LifeCounter => super::dial::on_sheet(&self.dial, sheet),
            _ => Err("This template isn't printed.".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutter::gpgl::CutSettings;
    use crate::design::{Op, cut};

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn sleeved_decks_of_60_and_100_fit_their_box_with_room() {
        for cards in [60, 100] {
            let deck = Deck { cards, ..Deck::default() };
            let inside = deck.inside();
            let (w, h) = Sleeves::Standard.sleeved((63.0, 88.0));
            assert_eq!((w, h), (66.0, 91.0));
            assert!(near(inside.w, w + ROOM_MM) && near(inside.h, h + ROOM_MM), "{inside:?}");
            // The deck, with room for a few more.
            let deck_mm = f64::from(cards) * STANDARD_MM;
            assert!(inside.d > deck_mm + 2.0 && inside.d < deck_mm + 5.0, "{cards}: {}", inside.d);
            // 100 standard-sleeved cards stack to 60 to 65 mm.
            if cards == 100 {
                assert!((60.0..=65.0).contains(&deck_mm));
            }
            // The tuck box made to it: its front as wide as the inside, and as tall.
            let parts = deck_box(&deck, 304.8).unwrap();
            let [outline, creases] = parts[0].as_slice() else { panic!("{parts:?}") };
            assert!(outline.op == Op::Cut && creases.op == Op::Score && outline.name == "Deck box");
            let lines = creases.polys();
            let tall = lines.iter().filter(|p| near((p.pts[1].1 - p.pts[0].1).abs(), inside.h)).count();
            assert_eq!(tall, 4, "the walls fold at the card's height and a little more");
            assert!(template::bounds(&parts).unwrap().w() <= 304.8, "fits a 12 in mat");
        }
    }

    #[test]
    fn double_sleeves_make_a_bigger_box_than_none() {
        let bare = Deck { cards: 100, sleeves: Sleeves::None, ..Deck::default() }.inside();
        let double = Deck { cards: 100, sleeves: Sleeves::Double, ..Deck::default() }.inside();
        assert!(double.w > bare.w && double.h > bare.h && double.d > bare.d * 2.0, "{bare:?} {double:?}");
        // A hundred bare cards stack to about 31 mm, double-sleeved to about 75.
        assert!(near(100.0 * CARD_MM, 31.0) && near(100.0 * DOUBLE_MM, 75.0));
        // Too wide for 12 in side by side, a box for 100 double-sleeved cards is turned.
        let parts = deck_box(&Deck { cards: 100, sleeves: Sleeves::Double, ..Deck::default() }, 304.8).unwrap();
        let b = template::bounds(&parts).unwrap();
        assert!(b.w() <= 304.8 && b.h() > 304.8, "{b:?}");
        assert!(parts[0].iter().any(|s| s.op == Op::Score));
    }

    #[test]
    fn a_deck_box_with_a_lid_holds_the_cards_flat() {
        let deck = Deck { style: DeckStyle::Lid, ..Deck::default() };
        let inside = deck.inside();
        assert!(near(inside.w, 68.0) && near(inside.d, 93.0) && near(inside.h, 65.0 * STANDARD_MM), "{inside:?}");
        let parts = deck_box(&deck, 304.8).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[1][0].name, "Lid");
        // A bigger deck: the lid goes below the box rather than beside it.
        let big = deck_box(&Deck { cards: 100, sleeves: Sleeves::Double, ..deck }, 304.8).unwrap();
        let (b, l) = (template::bounds(&big[..1]).unwrap(), template::bounds(&big[1..]).unwrap());
        assert!(l.y0 >= b.y1 && near(l.x0, b.x0), "{b:?} {l:?}");
        // A few cards still make a box: it's never less than the smallest a box can be.
        assert!(deck_box(&Deck { cards: 3, ..deck }, 304.8).is_ok());
        assert!(deck_box(&Deck { cards: 0, ..deck }, 304.8).is_err());
        assert!(deck_box(&Deck { card: (10.0, 88.0), ..deck }, 304.8).is_err());
    }

    #[test]
    fn a_deck_box_is_a_template() {
        let t = Templates { which: Which::DeckBox, ..Templates::default() };
        let parts = t.make(304.8).unwrap();
        let mut d = Design::default();
        let ids = d.add_template(parts);
        assert_eq!(ids.len(), 2);
        assert!(d.get(ids[0]).unwrap().group.is_some());
    }

    fn letter() -> Design {
        Design { material: Material { w: 215.9, h: 279.4 }, ..Design::default() }
    }

    fn sheet_of(d: &Design) -> Sheet {
        Sheet::for_design(d, &LayoutSettings::default()).unwrap()
    }

    /// Which of `tabs` places across a divider's tab is in.
    fn tab_place(p: &Shape, tabs: f64) -> f64 {
        let b = p.bounds().unwrap();
        let top: Vec<f64> = p.polys()[0].pts.iter().filter(|q| (q.1 - b.y0).abs() < 1e-6).map(|q| q.0).collect();
        let mid = top.iter().sum::<f64>() / top.len() as f64;
        ((mid - b.x0) / (b.w() / tabs)).floor()
    }

    #[test]
    fn divider_tabs_step_across_and_start_again() {
        let d = Dividers { labels: "Alpha\nBeta\n\n  Unlimited \nIce Age\nMirage".into(), ..Dividers::default() };
        assert_eq!(d.labels(), ["Alpha", "Beta", "Unlimited", "Ice Age", "Mirage"]);
        let pages = dividers(&Deck::default(), &d, &Sheet::across(1000.0)).unwrap();
        let [pieces] = pages.pages.as_slice() else { panic!("rows across the material are one page: {pages:?}") };
        assert_eq!(pieces.len(), 5);
        let places: Vec<f64> = pieces.iter().map(|p| tab_place(p, 3.0)).collect();
        assert_eq!(places, [0.0, 1.0, 2.0, 0.0, 1.0]);
        let five = dividers(&Deck::default(), &Dividers { tabs: 5, ..d.clone() }, &Sheet::across(1000.0)).unwrap();
        let places: Vec<f64> = five.pages[0].iter().map(|p| tab_place(p, 5.0)).collect();
        assert_eq!(places, [0.0, 1.0, 2.0, 3.0, 4.0]);
        // The size of a sleeved card, with the tab above it.
        let b = pieces[0].bounds().unwrap();
        assert!(near(b.w(), 66.0) && near(b.h(), 91.0 + TAB_MM), "{b:?}");
        let bare = dividers(&Deck { sleeves: Sleeves::None, ..Deck::default() }, &d, &Sheet::across(1000.0)).unwrap();
        assert!(near(bare.pages[0][0].bounds().unwrap().w(), 63.0));
        assert!(dividers(&Deck::default(), &Dividers { labels: " \n".into(), ..d }, &Sheet::across(1000.0)).is_err());
    }

    #[test]
    fn dividers_print_their_colour_and_label_and_cut_round_them() {
        let layout = LayoutSettings::default();
        let mut d = letter();
        let sheet = sheet_of(&d);
        let t = Dividers { labels: "Blue\nmulticolor\nModern Horizons 2".into(), ..Dividers::default() };
        let ids = d.add_printed(dividers(&Deck::default(), &t, &sheet).unwrap().pages, &sheet);
        assert_eq!(ids.len(), 3);
        assert!(print::prints(&d));
        assert_eq!(print::check(&d, &layout).unwrap().label(), "Letter portrait");
        // Each is cut once, round its outline: not round its label.
        assert_eq!(cut::pieces(&d).len(), 3);
        let stages = print::job(&d, &layout, &CutSettings::default()).unwrap();
        assert!(stages.iter().all(|s| s.job.marks.is_some()), "found by the marks, where they printed");
        for (k, (id, ink)) in ids.iter().zip([COLOURS[1].1, COLOURS[5].1, PLAIN_INK]).enumerate() {
            let s = d.get(*id).unwrap();
            assert!(s.print && s.parts.len() == 3, "{s:?}");
            assert_eq!((s.colour, s.parts[1].colour), (ink, ink));
            let Kind::Text(words) = &s.parts[2].kind else { panic!("{:?}", s.parts[2]) };
            // The label is inside the tab.
            let (b, l) = (s.bounds().unwrap(), s.parts[2].bounds().unwrap());
            let (x0, y0, x1, y1) = (l.x0 + s.x, l.y0 + s.y, l.x1 + s.x, l.y1 + s.y);
            let tw = b.w() / 3.0;
            let (tx0, tx1) = (b.x0 + tw * k as f64, b.x0 + tw * (k + 1) as f64);
            assert!(y0 > b.y0 && y1 < b.y0 + TAB_MM && x0 > tx0 && x1 < tx1, "{:?} in {tx0}..{tx1}", words.text);
        }
        // A long label goes on two lines, to be bigger.
        let Kind::Text(long) = &d.get(ids[2]).unwrap().parts[2].kind else { panic!() };
        assert_eq!(long.text, "Modern\nHorizons 2");
        // White on the dark ones, black on the light ones.
        assert_eq!(lettering(COLOURS[2].1), [0xFF; 3]);
        assert_eq!(lettering(COLOURS[0].1), [0x1C, 0x1C, 0x1E]);
    }

    #[test]
    fn printed_pieces_go_on_a_page_on_a_mat() {
        let layout = LayoutSettings::default();
        let letter_page = Material { w: 215.9, h: 279.4 };
        // The 12 × 12 in material isn't paper: they go on a Letter page instead.
        assert_eq!(sheet_of(&Design::default()).page, Some((letter_page, Mat::Mat12x12)));
        // Nor is a page cut from the roll: it goes on a mat.
        let mut roll = Design { mat: Mat::None, ..letter() };
        assert!(print::page(&roll, &layout).is_err());
        let sheet = sheet_of(&roll);
        assert_eq!(sheet.page, Some((letter_page, Mat::Mat12x12)));
        roll.add_printed(dividers(&Deck::default(), &Dividers::default(), &sheet).unwrap().pages, &sheet);
        assert!(print::check(&roll, &layout).is_ok() && roll.mat == Mat::Mat12x12);
        assert_eq!(roll.pages, 2, "seven dividers, four to a page");
        // The paper the layout prints on, and Legal on the longer mat.
        for (paper, material, mat) in
            [("a4", Material { w: 210.0, h: 297.0 }, Mat::Mat12x12), ("legal", Material { w: 215.9, h: 355.6 }, Mat::Mat12x24)]
        {
            let s = Sheet::for_design(&Design::default(), &LayoutSettings { paper: paper.into(), ..LayoutSettings::default() }).unwrap();
            assert_eq!(s.page, Some((material, mat)), "{paper}");
        }
        // A design on paper already keeps it: A4 the long way across, here.
        let own = Design { material: Material { w: 297.0, h: 210.0 }, ..Design::default() };
        assert_eq!(sheet_of(&own).page, Some((own.material, Mat::Mat12x12)));
        assert_eq!(sheet_of(&own).label, "a A4 landscape page");
        // Adding nothing changes nothing.
        let mut d = Design::default();
        assert!(d.add_printed(Vec::new(), &sheet).is_empty() && d == Design::default());
    }

    #[test]
    fn dividers_that_dont_fit_on_a_page_take_more() {
        let d = Dividers::default();
        assert_eq!(d.labels().len(), 7, "the colours, to start with");
        let sheet = sheet_of(&letter());
        let all = dividers(&Deck::default(), &d, &sheet).unwrap();
        assert_eq!((all.total, all.per_page, all.count()), (7, 4, 2));
        for p in all.pages.iter().flatten() {
            let b = p.bounds().unwrap();
            assert!(sheet.area.contains_bounds(&b) && !sheet.zones.iter().any(|z| z.intersects(&b)), "{b:?}");
        }
        let [first, second] = all.pages.as_slice() else { panic!() };
        assert_eq!((first.len(), second.len()), (4, 3));
        assert_eq!(second[0].name, "Green divider");
        assert_eq!((second[0].x, second[0].y), (first[0].x, first[0].y), "in the same place on its page");
        let err = dividers(&Deck { card: (300.0, 88.0), ..Deck::default() }, &d, &sheet).unwrap_err();
        assert_eq!(err, "A divider doesn't fit on a Letter portrait page inside the registration marks. Make it smaller.");
        // Added, they fill a page and go on to the next, which prints and cuts on its own.
        let layout = LayoutSettings::default();
        let mut design = letter();
        let ids = design.add_printed(all.pages.clone(), &sheet);
        assert_eq!((ids.len(), design.pages, crate::design::pages::filled(&design)), (7, 2, vec![0, 1]));
        assert!(print::check(&design, &layout).is_ok());
        let on_second = crate::design::pages::on_page(&design, 1).unwrap();
        assert_eq!(
            on_second.shapes.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            ["Green divider", "Multicolour divider", "Colourless divider"]
        );
        assert!(print::job(&on_second, &layout, &CutSettings::default()).unwrap().iter().all(|s| s.job.marks.is_some()));
        // More of them go on after the last page, not over what's there.
        let more = design.add_printed(all.pages, &sheet);
        assert_eq!((more.len(), design.pages), (7, 4));
        assert_eq!(crate::design::pages::page_of(&design, more[0]), 2);
    }

    #[test]
    fn labels_come_from_the_decks_sets_and_colours() {
        use crate::playtest::PlaytestCard;
        use crate::project::CardEntry;
        use serde_json::json;
        let card = |name: &str, set: &str, number: &str| CardEntry {
            set: Some(set.into()),
            number: Some(number.into()),
            ..CardEntry::from_image(std::path::Path::new(name))
        };
        let cards = vec![
            card("Counterspell.png", "mh2", "267"),
            card("Brainstorm.png", "ice", "61"),
            card("Island.png", "lea", "289"),
            card("Fire // Ice.png", "apc", "128"),
            card("Delver of Secrets.png", "isd", "51"),
            CardEntry { token: true, ..card("Treasure.png", "tmh2", "21") },
            CardEntry { copies: 0, ..card("Sol Ring.png", "c21", "263") },
            card("Lost.png", "zzz", "1"),
            CardEntry {
                playtest: Some(PlaytestCard { cost: "{1}{W}".into(), ..PlaytestCard::default() }),
                ..CardEntry::from_image(std::path::Path::new("Homebrew.png"))
            },
            CardEntry::from_image(std::path::Path::new("My own.png")),
        ];
        assert_eq!(printings(&cards).len(), 6, "tokens, playtest cards and those with no copies left out");
        let found = vec![
            json!({ "set": "mh2", "set_name": "Modern Horizons 2", "collector_number": "267", "colors": ["U"] }),
            json!({ "set": "ice", "set_name": "Ice Age", "collector_number": "61", "colors": ["U"] }),
            json!({ "set": "lea", "set_name": "Limited Edition Alpha", "collector_number": "289", "colors": [] }),
            json!({ "set": "apc", "set_name": "Apocalypse", "collector_number": "128", "colors": ["R", "U"] }),
            json!({ "set": "isd", "set_name": "Innistrad", "collector_number": "51",
                    "card_faces": [{ "colors": ["U"] }, { "colors": ["U"] }] }),
        ];
        let l = deck_labels("Mono Blue", &cards, &found);
        assert_eq!(l.name, "Mono Blue");
        assert_eq!(l.sets, ["Apocalypse", "Ice Age", "Innistrad", "Limited Edition Alpha", "Modern Horizons 2", "ZZZ"]);
        assert_eq!(l.colours, ["White", "Blue", "Multicolour", "Colourless"]);
        assert_eq!(l.unknown, 2, "the card Scryfall didn't find, and the picture of your own");
        // Labels that name a colour print in it.
        assert_eq!(ink_of(" Blue "), COLOURS[1].1);
        assert_eq!(ink_of("Colorless"), COLOURS[6].1);
        assert_eq!(ink_of("Gold"), COLOURS[5].1);
        assert_eq!(ink_of("Ice Age"), PLAIN_INK);
        // Offline, sets are known by their codes, and the colours only of playtest cards.
        let offline = deck_labels("Mono Blue", &cards, &[]);
        assert_eq!(offline.sets, ["APC", "ICE", "ISD", "LEA", "MH2", "ZZZ"]);
        assert_eq!((offline.colours.as_slice(), offline.unknown), (&["White".to_owned()][..], 7));
    }

    #[test]
    fn dividers_are_a_printed_template() {
        let t = Templates { which: Which::Dividers, ..Templates::default() };
        assert!(Which::Dividers.prints() && !Which::DeckBox.prints());
        // Made for the material alone, they're in rows across it.
        assert_eq!(t.make(304.8).unwrap().len(), 7);
        let on = t.make_on(&sheet_of(&letter())).unwrap();
        assert_eq!(on.pages.iter().map(Vec::len).collect::<Vec<_>>(), [4, 3]);
        assert!(Templates { which: Which::DeckBox, ..t }.make_on(&sheet_of(&letter())).is_err());
    }

    #[test]
    fn counters_come_as_many_as_asked_with_their_words_inside() {
        let mut c = Counters { counts: [0; COUNTERS.len()], own: " Rad ".into(), own_count: 2, ..Counters::default() };
        c.counts[0] = 3;
        c.counts[2] = 2;
        c.counts[19] = 1;
        assert_eq!(c.total(), 8);
        let pages = counters(&c, &Sheet::across(304.8)).unwrap();
        assert_eq!(pages.total, 8);
        let names: Vec<&str> = pages.pages[0].iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["+1/+1", "+1/+1", "+1/+1", "Poison", "Poison", "City\u{2019}s Blessing", "Rad", "Rad"]);
        for shape in CounterShape::ALL {
            let all = Counters { counts: [1; COUNTERS.len()], shape, ..c.clone() };
            for p in counters(&all, &Sheet::across(304.8)).unwrap().pages.into_iter().flatten() {
                let b = p.bounds().unwrap();
                assert!(near(b.w(), 18.0) && near(b.h(), 18.0), "{}: {b:?}", p.name);
                let [face, words] = p.parts.as_slice() else { panic!("{}: {:?}", p.name, p.parts) };
                assert_eq!(face.colour, p.colour);
                let Kind::Text(t) = &words.kind else { panic!() };
                // Every point of the words is inside the counter, clear of its edge.
                let polys = words.polys();
                assert!(!polys.is_empty(), "{}", t.text);
                for q in polys.iter().flat_map(|poly| &poly.pts) {
                    let inside = match shape {
                        CounterShape::Round => q.0.hypot(q.1) < 9.0 * 0.8,
                        CounterShape::Square => q.0.abs() < 9.0 * 0.8 && q.1.abs() < 9.0 * 0.8,
                    };
                    assert!(inside, "{} reaches {q:?}", t.text);
                }
                // Short words are kept a sensible size.
                assert!(t.size <= 18.0 * 0.3 + 1e-9);
            }
        }
        let Kind::Text(blessing) = &pages.pages[0][5].parts[1].kind else { panic!() };
        assert_eq!(blessing.text, "City\u{2019}s\nBlessing");
        // Nothing to make, or too small to cut.
        assert!(counters(&Counters { counts: [0; COUNTERS.len()], ..Counters::default() }, &Sheet::across(304.8)).is_err());
        assert!(
            counters(&Counters { own_count: 5, own: "  ".into(), counts: [0; COUNTERS.len()], ..Counters::default() }, &Sheet::across(304.8))
                .is_err()
        );
        assert!(counters(&Counters { size: 5.0, ..c }, &Sheet::across(304.8)).is_err());
    }

    #[test]
    fn counters_print_and_cut_a_page_at_a_time() {
        let layout = LayoutSettings::default();
        let sheet = sheet_of(&letter());
        let mut c = Counters::default();
        c.counts[12] = 190;
        assert_eq!(c.total(), 10 + MOST_OF_EACH);
        c.counts[12] = 95;
        c.counts[13] = 95;
        let all = counters(&c, &sheet).unwrap();
        assert_eq!(all.total, 200);
        let per_page = all.per_page;
        assert!(all.count() >= 2 && all.pages[0].len() == per_page, "{per_page} a page");
        // Every page of them, all on the page clear of the marks, and all of them in the end.
        for p in all.pages.iter().flatten() {
            let b = p.bounds().unwrap();
            assert!(sheet.area.contains_bounds(&b) && !sheet.zones.iter().any(|z| z.intersects(&b)), "{b:?}");
        }
        assert_eq!(all.pages.iter().map(Vec::len).sum::<usize>(), 200);
        // Rows of them, packed: across the page and down it.
        let first = &all.pages[0];
        let rows: BTreeSet<i64> = first.iter().map(|p| p.y.round() as i64).collect();
        let across = first.iter().filter(|p| (p.y - first[0].y).abs() < 1e-6).count();
        assert!(rows.len() > 5 && across > 5, "{} rows, {across} across", rows.len());
        // They print, every page at once, each page cut on its own, each counter round once.
        let pages = all.count();
        let mut d = letter();
        let ids = d.add_printed(all.pages, &sheet);
        assert_eq!((ids.len(), d.pages), (200, pages));
        assert!(print::check(&d, &layout).is_ok());
        assert!(print::job(&d, &layout, &CutSettings::default()).is_err(), "a page at a time");
        let first = crate::design::pages::on_page(&d, 0).unwrap();
        assert_eq!(cut::pieces(&first).len(), per_page);
        assert!(print::job(&first, &layout, &CutSettings::default()).unwrap().iter().all(|s| s.job.marks.is_some()));
        // A treasure is gold, with dark words; a +1/+1 counter green, with white ones.
        let treasure = d.shapes.iter().find(|s| s.name.starts_with("Treasure")).unwrap();
        assert_eq!((treasure.parts[0].colour, treasure.parts[1].colour), (COUNTERS[12].1, [0x1C, 0x1C, 0x1E]));
        assert_eq!(d.shapes[0].parts[1].colour, [0xFF; 3]);
        assert!(Which::Counters.prints());
        assert_eq!(Templates { which: Which::Counters, ..Templates::default() }.make(304.8).unwrap().len(), 10);
    }
}
