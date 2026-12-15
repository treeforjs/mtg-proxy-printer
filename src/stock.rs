//! How much of each material and paper you have: sheets, counted, or a roll, by the length
//! left. Each real cut or print takes off what it used, so the app can say when you're
//! running low, and when a job needs more than there is.
//!
//! Kept with the settings: a material's under its id in `settings.stock`, a paper's with the
//! paper.

use serde::{Deserialize, Serialize};

use crate::settings::Settings;

/// A cut from the roll uses this much more than the cut itself, at the start: the edge
/// squared off and fed in before the cut begins.
pub const ROLL_LEAD_MM: f64 = 10.0;
/// And this much at the end, left below the cut where it's cut off the roll.
pub const ROLL_MARGIN_MM: f64 = 10.0;

/// Sheets at or below this many are running low, unless you say otherwise.
pub const LOW_SHEETS: f64 = 5.0;
/// A roll with this much or less left is running low, unless you say otherwise: half a metre.
pub const LOW_ROLL_MM: f64 = 500.0;

/// How much of a material or paper there is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "StockFile", into = "StockFile")]
pub struct Stock {
    /// The material's id; empty for a paper's, which is kept with the paper.
    pub id: String,
    pub left: Left,
    /// At or below this it's running low, in sheets or millimetres of the roll; None for
    /// [`LOW_SHEETS`] or [`LOW_ROLL_MM`].
    pub low: Option<f64>,
}

/// What's left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Left {
    Sheets(u32),
    /// A roll: millimetres left on it, and how wide it is.
    Roll {
        length: f64,
        width: f64,
    },
}

/// A stock as it's saved: `{"id", "sheets"}` or `{"id", "roll": {"length", "width"}}`, and
/// `low` when it isn't the usual.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct StockFile {
    #[serde(skip_serializing_if = "String::is_empty")]
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    sheets: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    roll: Option<RollFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    low: Option<f64>,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
struct RollFile {
    length: f64,
    width: f64,
}

impl From<StockFile> for Stock {
    fn from(f: StockFile) -> Self {
        let left = match f.roll {
            Some(r) => Left::Roll { length: r.length.max(0.0), width: r.width.max(0.0) },
            None => Left::Sheets(f.sheets.unwrap_or(0)),
        };
        Self { id: f.id, left, low: f.low.filter(|l| l.is_finite() && *l >= 0.0) }
    }
}

impl From<Stock> for StockFile {
    fn from(s: Stock) -> Self {
        let (sheets, roll) = match s.left {
            Left::Sheets(n) => (Some(n), None),
            Left::Roll { length, width } => (None, Some(RollFile { length, width })),
        };
        Self { id: s.id, sheets, roll, low: s.low }
    }
}

/// What a job takes from one stock.
#[derive(Clone, Debug, PartialEq)]
pub struct Take {
    pub from: Source,
    /// Sheets used, when it comes in sheets.
    pub sheets: u32,
    /// Millimetres used, when it comes on a roll: the length of each piece cut off it.
    pub length: f64,
}

/// Where a job takes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A material, by id.
    Material(String),
    /// A paper, by name.
    Paper(String),
}

impl Take {
    /// A sheet of material `id`, or a piece `length` long off its roll: a mat, or a tile.
    pub fn mat(id: &str, length: f64) -> Self {
        Self { from: Source::Material(id.to_owned()), sheets: 1, length }
    }

    /// A cut from the roll of material `id`, reaching `cut` down it: what it reaches, and the
    /// lead and margin either side.
    pub fn roll(id: &str, cut: f64) -> Self {
        Self { from: Source::Material(id.to_owned()), sheets: 1, length: cut.max(0.0) + ROLL_LEAD_MM + ROLL_MARGIN_MM }
    }

    /// `sheets` of the paper called `name`, each `length` long.
    pub fn paper(name: &str, sheets: u32, length: f64) -> Self {
        Self { from: Source::Paper(name.to_owned()), sheets, length: f64::from(sheets) * length }
    }
}

impl Stock {
    pub fn sheets(id: &str, n: u32) -> Self {
        Self { id: id.to_owned(), left: Left::Sheets(n), low: None }
    }

    pub fn roll(id: &str, length: f64, width: f64) -> Self {
        Self { id: id.to_owned(), left: Left::Roll { length, width }, low: None }
    }

    /// How much is left, in its own measure: sheets, or millimetres of the roll.
    pub fn amount(&self) -> f64 {
        match self.left {
            Left::Sheets(n) => f64::from(n),
            Left::Roll { length, .. } => length,
        }
    }

    /// At or below this it's running low.
    pub fn low_at(&self) -> f64 {
        self.low.unwrap_or(match self.left {
            Left::Sheets(_) => LOW_SHEETS,
            Left::Roll { .. } => LOW_ROLL_MM,
        })
    }

    pub fn is_low(&self) -> bool {
        self.amount() <= self.low_at()
    }

    pub fn is_roll(&self) -> bool {
        matches!(self.left, Left::Roll { .. })
    }

    /// What `take` uses of it, in its own measure.
    pub fn used_by(&self, take: &Take) -> f64 {
        match self.left {
            Left::Sheets(_) => f64::from(take.sheets),
            Left::Roll { .. } => take.length,
        }
    }

    /// Take off what a job used. Never less than none.
    pub fn take(&mut self, take: &Take) {
        match &mut self.left {
            Left::Sheets(n) => *n = n.saturating_sub(take.sheets),
            Left::Roll { length, .. } => *length = (*length - take.length).max(0.0),
        }
    }

    /// Add what you bought: `amount` sheets, or millimetres of roll.
    pub fn add(&mut self, amount: f64) {
        match &mut self.left {
            Left::Sheets(n) => *n = n.saturating_add(amount.max(0.0).round().min(f64::from(u32::MAX)) as u32),
            Left::Roll { length, .. } => *length += amount.max(0.0),
        }
    }

    /// "12 sheets", "1 sheet", "1.45 m of the 305 mm roll", "none".
    pub fn text(&self) -> String {
        match self.left {
            Left::Sheets(0) => "no sheets".to_owned(),
            Left::Sheets(1) => "1 sheet".to_owned(),
            Left::Sheets(n) => format!("{n} sheets"),
            Left::Roll { length, width } if length <= 0.0 => format!("none of the {} roll", mm_text(width)),
            Left::Roll { length, width } => format!("{} of the {} roll", length_text(length), mm_text(width)),
        }
    }

    /// What `amount` of it is, in words: "3 sheets", "820 mm".
    pub fn amount_text(&self, amount: f64) -> String {
        match self.left {
            Left::Sheets(_) => {
                let n = amount.ceil().max(0.0);
                if n == 1.0 { "1 sheet".to_owned() } else { format!("{n:.0} sheets") }
            }
            Left::Roll { .. } => length_text(amount),
        }
    }
}

/// A length of roll: "820 mm", or "1.45 m" from a metre up.
pub fn length_text(mm: f64) -> String {
    if mm >= 1000.0 { format!("{:.2} m", mm / 1000.0) } else { mm_text(mm) }
}

fn mm_text(mm: f64) -> String {
    format!("{mm:.0} mm")
}

/// The stock of material `id`, if you keep count of it.
pub fn of_material<'a>(stock: &'a [Stock], id: &str) -> Option<&'a Stock> {
    stock.iter().find(|s| s.id == id)
}

/// Keep count of material `id` as `s`, or stop counting it.
pub fn set_material(stock: &mut Vec<Stock>, id: &str, s: Option<Stock>) {
    match s {
        Some(mut s) => {
            s.id = id.to_owned();
            match stock.iter_mut().find(|o| o.id == id) {
                Some(o) => *o = s,
                None => stock.push(s),
            }
        }
        None => stock.retain(|o| o.id != id),
    }
}

/// The stock a job takes from, if you keep count of it.
pub fn find<'a>(settings: &'a Settings, from: &Source) -> Option<&'a Stock> {
    match from {
        Source::Material(id) => of_material(&settings.stock, id),
        Source::Paper(name) => papers(settings).find(|p| p.name == *name).and_then(|p| p.stock.as_ref()),
    }
}

fn find_mut<'a>(settings: &'a mut Settings, from: &Source) -> Option<&'a mut Stock> {
    match from {
        Source::Material(id) => settings.stock.iter_mut().find(|s| s.id == *id),
        Source::Paper(name) => std::iter::once(&mut settings.print.paper)
            .chain(settings.print.papers.iter_mut())
            .find(|p| p.name == *name)
            .and_then(|p| p.stock.as_mut()),
    }
}

fn papers(settings: &Settings) -> impl Iterator<Item = &crate::printing::Paper> {
    std::iter::once(&settings.print.paper).chain(settings.print.papers.iter())
}

/// What a stock is called: the material's name, or the paper's.
pub fn name(settings: &Settings, from: &Source) -> String {
    match from {
        Source::Material(id) => crate::materials::find(&settings.materials, id).map_or_else(|| id.clone(), |m| m.name),
        Source::Paper(name) => name.clone(),
    }
}

/// The takes put together, one for each stock.
pub fn combine(takes: &[Take]) -> Vec<Take> {
    let mut out: Vec<Take> = Vec::new();
    for t in takes {
        match out.iter_mut().find(|o| o.from == t.from) {
            Some(o) => {
                o.sheets = o.sheets.saturating_add(t.sheets);
                o.length += t.length;
            }
            None => out.push(t.clone()),
        }
    }
    out
}

/// What's short for a job that takes `takes`: for each stock that hasn't enough, what to
/// say. Nothing for stocks you don't keep count of.
pub fn short(settings: &Settings, takes: &[Take]) -> Vec<String> {
    combine(takes)
        .iter()
        .filter_map(|t| {
            let s = find(settings, &t.from)?;
            let need = s.used_by(t);
            (need > s.amount() + 1e-6).then(|| {
                let left = if s.amount() <= 0.0 { "none left".to_owned() } else { format!("only {} left", s.amount_text(s.amount())) };
                format!("This takes {} of {}, and there's {left}.", s.amount_text(need), name(settings, &t.from))
            })
        })
        .collect()
}

/// Take what a job used off each stock it came from. Returns what to say about any stock
/// that's now running low.
pub fn take_off(settings: &mut Settings, takes: &[Take]) -> Vec<String> {
    let mut low = Vec::new();
    for t in combine(takes) {
        let label = name(settings, &t.from);
        let Some(s) = find_mut(settings, &t.from) else { continue };
        let (was_low, had) = (s.is_low(), s.amount());
        s.take(&t);
        if s.amount() <= 0.0 && had > 0.0 {
            low.push(format!("That's the last of the {label}."));
        } else if s.is_low() && !was_low {
            low.push(format!("{label} is running low: {} left.", s.text()));
        }
    }
    low
}

/// Every stock running low, by name, with what's left: materials in the library's order,
/// then papers.
pub fn running_low(settings: &Settings) -> Vec<(String, String)> {
    let materials = crate::materials::library(&settings.materials)
        .into_iter()
        .filter_map(|m| of_material(&settings.stock, &m.id).filter(|s| s.is_low()).map(|s| (m.name.clone(), s.text())));
    // A count kept of a material no longer in the library has nothing to show.
    let papers = papers(settings).filter_map(|p| p.stock.as_ref().filter(|s| s.is_low()).map(|s| (p.name.clone(), s.text())));
    materials.chain(papers).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_saves_as_sheets_or_a_roll() {
        let sheets = Stock::sheets("card-stock", 40);
        assert_eq!(serde_json::to_string(&sheets).unwrap(), r#"{"id":"card-stock","sheets":40}"#);
        let mut roll = Stock::roll("vinyl", 1450.0, 304.8);
        roll.low = Some(600.0);
        let json = serde_json::to_string(&roll).unwrap();
        assert_eq!(json, r#"{"id":"vinyl","roll":{"length":1450.0,"width":304.8},"low":600.0}"#);
        assert_eq!(serde_json::from_str::<Stock>(&json).unwrap(), roll);
        // A paper's has no id, and anything missing reads as none.
        let paper = Stock::sheets("", 3);
        assert_eq!(serde_json::to_string(&paper).unwrap(), r#"{"sheets":3}"#);
        assert_eq!(serde_json::from_str::<Stock>("{}").unwrap(), Stock::sheets("", 0));
        let odd: Stock = serde_json::from_str(r#"{"roll": {"length": -5}, "low": -1}"#).unwrap();
        assert_eq!((odd.left, odd.low), (Left::Roll { length: 0.0, width: 0.0 }, None));
    }

    #[test]
    fn jobs_take_off_sheets_or_length() {
        let mut sheets = Stock::sheets("vinyl", 7);
        let mut roll = Stock::roll("vinyl", 1000.0, 304.8);
        let mat = Take::mat("vinyl", 304.8);
        sheets.take(&mat);
        roll.take(&mat);
        assert_eq!((sheets.left, roll.amount()), (Left::Sheets(6), 1000.0 - 304.8));
        // From the roll, the lead and the margin are used too.
        let cut = Take::roll("vinyl", 400.0);
        assert_eq!(cut.length, 400.0 + ROLL_LEAD_MM + ROLL_MARGIN_MM);
        roll.take(&cut);
        assert!((roll.amount() - (1000.0 - 304.8 - 420.0)).abs() < 1e-9);
        // Never below none.
        roll.take(&cut);
        sheets.take(&Take { sheets: 10, ..mat.clone() });
        assert_eq!((roll.amount(), sheets.amount()), (0.0, 0.0));
        sheets.add(25.4);
        roll.add(1524.0);
        assert_eq!((sheets.text(), roll.text()), ("25 sheets".to_owned(), "1.52 m of the 305 mm roll".to_owned()));
    }

    #[test]
    fn running_low_is_said_once_and_short_jobs_are_caught() {
        let mut s = Settings::default();
        set_material(&mut s.stock, "vinyl", Some(Stock::sheets("", 7)));
        s.print.paper.stock = Some(Stock::sheets("", 2));
        let takes = [Take::mat("vinyl", 304.8), Take::mat("vinyl", 304.8), Take::paper("Card stock", 3, 279.4)];
        // Three sheets of paper wanted, two there; the vinyl has plenty.
        assert_eq!(short(&s, &takes), ["This takes 3 sheets of Card stock, and there's only 2 sheets left."]);
        // A material no one counts is never short.
        assert!(short(&s, &[Take::mat("felt", 304.8)]).is_empty());
        assert!(running_low(&s).iter().any(|(name, left)| name == "Card stock" && left == "2 sheets"));
        assert!(!running_low(&s).iter().any(|(name, _)| name.starts_with("Adhesive vinyl")));
        let said = take_off(&mut s, &takes[..2]);
        assert_eq!(said, ["Adhesive vinyl is running low: 5 sheets left."]);
        assert_eq!(of_material(&s.stock, "vinyl").map(Stock::amount), Some(5.0));
        assert!(take_off(&mut s, &[Take::mat("vinyl", 304.8)]).is_empty(), "said once, as it went low");
        s.print.paper.stock.as_mut().unwrap().low = Some(0.0);
        assert_eq!(take_off(&mut s, &takes[2..]), ["That's the last of the Card stock."]);
        assert_eq!(s.print.paper.stock.as_ref().map(|p| p.left), Some(Left::Sheets(0)));
        set_material(&mut s.stock, "vinyl", None);
        assert!(s.stock.is_empty());
    }
}
