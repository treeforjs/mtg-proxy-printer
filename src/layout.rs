//! Page geometry: where cards and registration marks go on a printed sheet.
//!
//! All values are millimetres in *page coordinates*: origin at the top-left corner of the sheet,
//! x to the right, y down. The sheet goes into the cutter in exactly the orientation shown on
//! screen (top-left corner of the page at the top-left corner of the mat), so page coordinates map
//! straight onto the cutter's once the registration marks have been read.
//!
//! Registration marks are the cutter's "type 1" marks, which its optical sensor looks for:
//! a filled 5 × 5 mm square at the top-left, and L-shaped brackets at the top-right and
//! bottom-left. [`RegMarks::x`]/[`RegMarks::y`] is the top-left corner of the square; `width` and
//! `height` run from there to the *outer* edges of the brackets. After the cutter finds the marks,
//! the top-left corner of the square becomes its coordinate origin.

use serde::{Deserialize, Serialize};

const EPS: f64 = 1e-6;

/// Size of the filled square in the top-left registration mark (fixed by the cutter).
pub const REG_SQUARE_MM: f64 = 5.0;
/// Longest bracket arm we print.
pub const REG_LENGTH_MAX_MM: f64 = 20.0;
/// Shortest bracket arm the automatic layout may choose.
pub const REG_LENGTH_MIN_MM: f64 = 5.0;
/// Widest sheet the Cameo 5 takes across its carriage (12 in cutting width).
pub const CUTTER_MAX_WIDTH_MM: f64 = 304.8;
/// Length of the standard 12 × 12 in mat.
pub const MAT_12_LENGTH_MM: f64 = 304.8;

/// A card format.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardSize {
    pub key: &'static str,
    pub label: &'static str,
    pub width: f64,
    pub height: f64,
    pub corner_radius: f64,
}

pub const CARD_SIZES: [CardSize; 3] = [
    CardSize { key: "mtg", label: "Standard (63 × 88 mm)", width: 63.0, height: 88.0, corner_radius: 3.0 },
    CardSize { key: "poker", label: "Poker (2.5 × 3.5 in)", width: 63.5, height: 88.9, corner_radius: 3.0 },
    CardSize { key: "japanese", label: "Japanese small (59 × 86 mm)", width: 59.0, height: 86.0, corner_radius: 1.5 },
];

pub fn card_size(key: &str) -> Option<CardSize> {
    CARD_SIZES.iter().copied().find(|c| c.key == key)
}

/// A paper size, described in portrait orientation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaperSize {
    pub key: &'static str,
    pub label: &'static str,
    /// Short side.
    pub width: f64,
    /// Long side.
    pub height: f64,
    /// The media name CUPS uses.
    pub cups_media: &'static str,
}

pub const PAPER_SIZES: [PaperSize; 3] = [
    PaperSize { key: "letter", label: "Letter (8.5 × 11 in)", width: 215.9, height: 279.4, cups_media: "Letter" },
    PaperSize { key: "a4", label: "A4 (210 × 297 mm)", width: 210.0, height: 297.0, cups_media: "A4" },
    PaperSize { key: "legal", label: "Legal (8.5 × 14 in)", width: 215.9, height: 355.6, cups_media: "Legal" },
];

pub fn paper_size(key: &str) -> Option<PaperSize> {
    PAPER_SIZES.iter().copied().find(|p| p.key == key)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    #[default]
    Auto,
    Portrait,
    Landscape,
}

impl Orientation {
    pub const ALL: [Orientation; 3] = [Orientation::Auto, Orientation::Portrait, Orientation::Landscape];

    pub fn label(self) -> &'static str {
        match self {
            Orientation::Auto => "Auto",
            Orientation::Portrait => "Portrait",
            Orientation::Landscape => "Landscape",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    pub fn x2(&self) -> f64 {
        self.x + self.w
    }

    pub fn y2(&self) -> f64 {
        self.y + self.h
    }

    pub fn expanded(&self, d: f64) -> Rect {
        Rect::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }

    /// True if the rectangles overlap by more than a hair (touching is fine).
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.x2() - EPS && o.x < self.x2() - EPS && self.y < o.y2() - EPS && o.y < self.y2() - EPS
    }

    pub fn contains(&self, o: &Rect) -> bool {
        o.x >= self.x - EPS && o.y >= self.y - EPS && o.x2() <= self.x2() + EPS && o.y2() <= self.y2() + EPS
    }

    pub fn contains_point(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x2() && y >= self.y && y <= self.y2()
    }
}

/// The cutter's type 1 registration marks (see the module docs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegMarks {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub thickness: f64,
    pub length: f64,
}

impl RegMarks {
    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    /// The rectangle spanned by the marks. Every cut must stay inside it.
    pub fn area(&self) -> Rect {
        Rect::new(self.x, self.y, self.width, self.height)
    }

    /// Filled rectangles that make up the printed marks.
    pub fn rects(&self) -> [Rect; 5] {
        let (s, t, arm) = (REG_SQUARE_MM, self.thickness, self.length);
        [
            Rect::new(self.x, self.y, s, s),                // top-left square
            Rect::new(self.right() - arm, self.y, arm, t),  // top-right, horizontal arm
            Rect::new(self.right() - t, self.y, t, arm),    // top-right, vertical arm
            Rect::new(self.x, self.bottom() - arm, t, arm), // bottom-left, vertical arm
            Rect::new(self.x, self.bottom() - t, arm, t),   // bottom-left, horizontal arm
        ]
    }

    /// Areas that must stay white so the sensor can find the marks.
    pub fn keepout_zones(&self, clearance: f64) -> [Rect; 5] {
        self.rects().map(|r| r.expanded(clearance))
    }
}

/// What the person chose in the Layout section.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutSettings {
    pub paper: String,
    pub orientation: Orientation,
    pub card: String,
    /// None: the card size's own corner radius.
    pub corner_radius_mm: Option<f64>,
    pub bleed_mm: f64,
    pub gap_mm: f64,
    pub reg_inset_mm: f64,
    pub reg_thickness_mm: f64,
    /// 0: automatic (the longest arm that fits, up to 20 mm).
    pub reg_length_mm: f64,
    pub reg_clearance_mm: f64,
    pub printer_margin_mm: f64,
}

impl Default for LayoutSettings {
    fn default() -> Self {
        Self {
            paper: "letter".into(),
            orientation: Orientation::Auto,
            card: "mtg".into(),
            corner_radius_mm: None,
            bleed_mm: 1.0,
            gap_mm: 2.0,
            reg_inset_mm: 8.0,
            reg_thickness_mm: 0.5,
            reg_length_mm: 0.0,
            reg_clearance_mm: 2.0,
            printer_margin_mm: 3.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardSlot {
    pub index: usize,
    pub row: usize,
    pub col: usize,
    /// The card itself, where the blade cuts.
    pub trim: Rect,
    /// The printed area: card plus bleed.
    pub bleed: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageLayout {
    pub paper: PaperSize,
    pub landscape: bool,
    pub width: f64,
    pub height: f64,
    pub card: CardSize,
    pub corner_radius: f64,
    pub bleed: f64,
    pub gap: f64,
    pub cols: usize,
    pub rows: usize,
    pub slots: Vec<CardSlot>,
    pub marks: RegMarks,
    pub clearance: f64,
    pub warnings: Vec<String>,
}

impl PageLayout {
    pub fn per_page(&self) -> usize {
        self.slots.len()
    }

    pub fn sheets_needed(&self, cards: usize) -> usize {
        if cards == 0 || self.per_page() == 0 { 0 } else { cards.div_ceil(self.per_page()) }
    }

    pub fn orientation_label(&self) -> &'static str {
        if self.landscape { "landscape" } else { "portrait" }
    }

    /// The card indices (into the flat card list) that land on `sheet`.
    pub fn cards_on_sheet(&self, sheet: usize, total_cards: usize) -> std::ops::Range<usize> {
        let start = (sheet * self.per_page()).min(total_cards);
        start..(start + self.per_page()).min(total_cards)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutError(pub String);

impl std::fmt::Display for LayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for LayoutError {}

fn arm_lengths(requested: f64) -> Vec<f64> {
    if requested > 0.0 {
        return vec![requested];
    }
    let steps = ((REG_LENGTH_MAX_MM - REG_LENGTH_MIN_MM) * 10.0).round() as usize;
    (0..=steps).map(|i| ((REG_LENGTH_MAX_MM * 10.0 - i as f64).round()) / 10.0).collect()
}

fn candidate(s: &LayoutSettings, paper: PaperSize, card: CardSize, landscape: bool, cols: usize, rows: usize) -> Option<PageLayout> {
    let (w, h) = if landscape { (paper.height, paper.width) } else { (paper.width, paper.height) };
    let (ins, t, c, b, g) = (s.reg_inset_mm, s.reg_thickness_mm, s.reg_clearance_mm, s.bleed_mm, s.gap_mm);
    let block_w = cols as f64 * card.width + (cols as f64 - 1.0) * g;
    let block_h = rows as f64 * card.height + (rows as f64 - 1.0) * g;
    let trim_block = Rect::new((w - block_w) / 2.0, (h - block_h) / 2.0, block_w, block_h);
    let bleed_block = trim_block.expanded(b);

    let base = RegMarks { x: ins, y: ins, width: w - 2.0 * ins, height: h - 2.0 * ins, thickness: t, length: REG_LENGTH_MAX_MM };
    if base.width <= REG_SQUARE_MM || base.height <= REG_SQUARE_MM {
        return None;
    }
    // Every cut must lie inside the area spanned by the marks, and the cards must be printable.
    if !base.area().contains(&trim_block) || !Rect::new(0.0, 0.0, w, h).expanded(-s.printer_margin_mm).contains(&trim_block) {
        return None;
    }
    for arm in arm_lengths(s.reg_length_mm) {
        let marks = RegMarks { length: arm, ..base };
        if marks.keepout_zones(c).iter().any(|z| z.intersects(&bleed_block)) {
            continue;
        }
        let mut slots = Vec::with_capacity(cols * rows);
        for row in 0..rows {
            for col in 0..cols {
                let trim =
                    Rect::new(trim_block.x + col as f64 * (card.width + g), trim_block.y + row as f64 * (card.height + g), card.width, card.height);
                slots.push(CardSlot { index: slots.len(), row, col, trim, bleed: trim.expanded(b) });
            }
        }
        let mut layout = PageLayout {
            paper,
            landscape,
            width: w,
            height: h,
            card,
            corner_radius: s.corner_radius_mm.unwrap_or(card.corner_radius),
            bleed: b,
            gap: g,
            cols,
            rows,
            slots,
            marks,
            clearance: c,
            warnings: Vec::new(),
        };
        layout.warnings = warnings(s, &layout);
        return Some(layout);
    }
    None
}

fn warnings(s: &LayoutSettings, l: &PageLayout) -> Vec<String> {
    let mut out = Vec::new();
    if s.reg_inset_mm < s.printer_margin_mm {
        out.push("The registration marks sit in the printer's unprintable margin. Turn on borderless printing or move the marks in.".into());
    }
    if l.width > CUTTER_MAX_WIDTH_MM + EPS {
        out.push(format!("This sheet is {:.0} mm wide this way round, wider than the cutter's {:.0} mm.", l.width, CUTTER_MAX_WIDTH_MM));
    }
    if l.height > MAT_12_LENGTH_MM + EPS {
        out.push("This sheet is longer than 12 in. Use a 12 × 24 in mat.".into());
    }
    if s.bleed_mm > s.gap_mm + EPS && l.per_page() > 1 {
        out.push("Bleed is wider than the gap between cards, so each card's bleed is trimmed to half the gap.".into());
    }
    if l.marks.length < 7.0 {
        out.push(format!(
            "The registration arms are short ({:.1} mm). If the cutter can't find the marks, reduce the bleed, the gap or the mark inset.",
            l.marks.length
        ));
    }
    out
}

/// Find the arrangement that fits the most cards on one sheet.
pub fn compute_layout(s: &LayoutSettings) -> Result<PageLayout, LayoutError> {
    let paper = paper_size(&s.paper).ok_or_else(|| LayoutError(format!("Unknown paper size {}", s.paper)))?;
    let card = card_size(&s.card).ok_or_else(|| LayoutError(format!("Unknown card size {}", s.card)))?;
    if !(s.bleed_mm >= 0.0 && s.gap_mm >= 0.0 && s.reg_clearance_mm >= 0.0 && s.printer_margin_mm >= 0.0) {
        return Err(LayoutError("Bleed, gap, clearance and margin can't be negative.".into()));
    }
    if !(s.reg_thickness_mm > 0.0 && s.reg_inset_mm >= 0.0) {
        return Err(LayoutError("The registration marks need a positive thickness.".into()));
    }
    let orientations: &[bool] = match s.orientation {
        Orientation::Auto => &[false, true],
        Orientation::Portrait => &[false],
        Orientation::Landscape => &[true],
    };
    let mut best: Option<PageLayout> = None;
    let score = |l: &PageLayout| (l.per_page(), (l.marks.length * 10.0).round() as i64, !l.landscape);
    for &landscape in orientations {
        let (w, h) = if landscape { (paper.height, paper.width) } else { (paper.width, paper.height) };
        if s.orientation == Orientation::Auto && w > CUTTER_MAX_WIDTH_MM + EPS {
            continue; // would not fit across the cutter
        }
        let max_cols = ((w + s.gap_mm) / (card.width + s.gap_mm)).floor().max(0.0) as usize;
        let max_rows = ((h + s.gap_mm) / (card.height + s.gap_mm)).floor().max(0.0) as usize;
        for cols in (1..=max_cols).rev() {
            for rows in (1..=max_rows).rev() {
                if best.as_ref().is_some_and(|b| cols * rows < b.per_page()) {
                    break;
                }
                if let Some(l) = candidate(s, paper, card, landscape, cols, rows)
                    && best.as_ref().is_none_or(|b| score(&l) > score(b))
                {
                    best = Some(l);
                }
            }
        }
    }
    best.ok_or_else(|| LayoutError("No card fits on the sheet with these settings. Reduce the bleed, the gap or the mark inset.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(paper: &str, o: Orientation) -> PageLayout {
        compute_layout(&LayoutSettings { paper: paper.into(), orientation: o, ..Default::default() }).unwrap()
    }

    #[test]
    fn letter_fits_eight_standard_cards_in_landscape() {
        let l = layout("letter", Orientation::Auto);
        assert!(l.landscape);
        assert_eq!((l.cols, l.rows), (4, 2));
        assert!((l.marks.length - 7.9).abs() < 1e-9, "arm {}", l.marks.length);
    }

    #[test]
    fn a4_gets_full_length_marks() {
        let l = layout("a4", Orientation::Auto);
        assert_eq!(l.per_page(), 8);
        assert_eq!(l.marks.length, 20.0);
    }

    #[test]
    fn auto_never_picks_a_sheet_wider_than_the_cutter() {
        let l = layout("legal", Orientation::Auto);
        assert!(!l.landscape);
        assert_eq!(l.per_page(), 9);
        assert!(l.warnings.iter().any(|w| w.contains("12 × 24")));
    }

    #[test]
    fn cards_stay_clear_of_the_marks_and_inside_their_area() {
        for paper in ["letter", "a4", "legal"] {
            for o in Orientation::ALL {
                let s = LayoutSettings { paper: paper.into(), orientation: o, ..Default::default() };
                let Ok(l) = compute_layout(&s) else { continue };
                for slot in &l.slots {
                    assert!(l.marks.area().contains(&slot.trim));
                    for z in l.marks.keepout_zones(l.clearance) {
                        assert!(!z.intersects(&slot.bleed), "{paper} {o:?} slot {}", slot.index);
                    }
                }
            }
        }
    }

    #[test]
    fn small_inset_fits_nine_on_letter_portrait() {
        let s = LayoutSettings { reg_inset_mm: 3.5, gap_mm: 1.5, ..Default::default() };
        let l = compute_layout(&s).unwrap();
        assert_eq!((l.cols, l.rows, l.landscape), (3, 3, false));
        assert!(!l.warnings.is_empty());
    }

    #[test]
    fn impossible_settings_explain_themselves() {
        let s = LayoutSettings { reg_inset_mm: 80.0, ..Default::default() };
        assert!(compute_layout(&s).is_err());
        let s = LayoutSettings { paper: "tabloid".into(), ..Default::default() };
        assert!(compute_layout(&s).is_err());
    }

    #[test]
    fn sheets_split_cards_in_order() {
        let l = layout("letter", Orientation::Auto);
        assert_eq!(l.sheets_needed(17), 3);
        assert_eq!(l.cards_on_sheet(2, 17), 16..17);
        assert_eq!(l.cards_on_sheet(5, 17), 17..17);
    }
}
