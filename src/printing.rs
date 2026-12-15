//! Printing through CUPS with the `lp` and `lpstat` commands.
//!
//! The sheet must come out at exactly 100%: scaling moves the registration marks relative to the
//! cards, and every cut would land off the card. So every job asks for no scaling.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::colorcal::{ChartRecord, PaperReading};
use crate::images::ColorAdjust;
use crate::pdf::{Flip, Sides};
use crate::project::{CardBack, SheetsOptions};

#[derive(Debug)]
pub struct PrintError(pub String);

impl std::fmt::Display for PrintError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PrintError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Draft,
    Normal,
    #[default]
    High,
}

impl Quality {
    pub const ALL: [Quality; 3] = [Quality::Draft, Quality::Normal, Quality::High];

    pub fn label(self) -> &'static str {
        match self {
            Quality::Draft => "Draft",
            Quality::Normal => "Normal",
            Quality::High => "Best",
        }
    }

    /// The IPP print-quality value.
    fn ipp(self) -> u8 {
        match self {
            Quality::Draft => 3,
            Quality::Normal => 4,
            Quality::High => 5,
        }
    }

    fn from_ipp(v: i32) -> Option<Self> {
        Quality::ALL.into_iter().find(|q| i32::from(q.ipp()) == v)
    }
}

/// Paper types as IPP media-type keywords, offered when the printer's own list can't be read.
pub const MEDIA_TYPES: [(&str, &str); 6] = [
    ("", "Printer default"),
    ("stationery", "Plain paper"),
    ("stationery-heavyweight", "Heavyweight paper"),
    ("photographic-matte", "Matte photo paper"),
    ("photographic-semi-gloss", "Semi-gloss photo paper"),
    ("photographic-glossy", "Glossy photo paper"),
];

/// Names for the IPP media-type keywords printers commonly report.
const MEDIA_TYPE_NAMES: [(&str, &str); 22] = [
    ("auto", "Automatic"),
    ("stationery", "Plain paper"),
    ("stationery-heavyweight", "Heavyweight paper"),
    ("stationery-lightweight", "Lightweight paper"),
    ("stationery-coated", "Coated paper"),
    ("stationery-inkjet", "Inkjet paper"),
    ("stationery-letterhead", "Letterhead"),
    ("stationery-preprinted", "Preprinted paper"),
    ("stationery-fine", "Fine paper"),
    ("stationery-recycled", "Recycled paper"),
    ("cardstock", "Card stock"),
    ("photographic", "Photo paper"),
    ("photographic-glossy", "Glossy photo paper"),
    ("photographic-high-gloss", "High-gloss photo paper"),
    ("photographic-semi-gloss", "Semi-gloss photo paper"),
    ("photographic-satin", "Satin photo paper"),
    ("photographic-matte", "Matte photo paper"),
    ("photographic-film", "Photo film"),
    ("envelope", "Envelope"),
    ("labels", "Labels"),
    ("transparency", "Transparency"),
    ("other", "Other"),
];

/// What to call an IPP media-type keyword: its usual name, or the keyword made readable
/// ("com.epson-ultra-glossy" → "Ultra glossy").
pub fn media_type_label(key: &str) -> String {
    if key.is_empty() {
        return "Printer default".to_owned();
    }
    if let Some((_, name)) = MEDIA_TYPE_NAMES.iter().find(|(k, _)| *k == key) {
        return (*name).to_owned();
    }
    let bare = if key.starts_with("com.") || key.starts_with("org.") { key.split_once('-').map_or(key, |(_, rest)| rest) } else { key };
    let words = bare.replace(['-', '_'], " ").to_lowercase();
    let mut chars = words.chars();
    chars.next().map_or_else(|| key.to_owned(), |first| first.to_uppercase().chain(chars).collect())
}

/// A paper or card stock you print on, and what suits it. Each takes ink, and reflects the
/// scanner's lamp, in its own way, so each has its own colour settings and is measured on its
/// own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Paper {
    pub name: String,
    /// The paper type the printer is told: one of the printer's own (an IPP media-type keyword,
    /// or a choice of its driver's MediaType option), or empty for its default.
    pub media_type: String,
    /// What the printer calls that paper type, when it was chosen from the printer's own list.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub media_type_name: String,
    /// Colour changes made to every card image printed on it.
    pub color: ColorAdjust,
    /// What the last colour measurement on it found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measured: Option<PaperReading>,
    /// The colour chart last printed on it, waiting for its scan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chart: Option<ChartRecord>,
    /// The scanner's lamp, calibrated from a blank sheet of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lamp: Option<crate::lamp::LampMap>,
    /// What one sheet costs, in your own money; 0 when not known.
    #[serde(skip_serializing_if = "is_zero")]
    pub price: f64,
    /// The material it's cut as (see [`crate::materials`]), by id: choosing the paper fills in
    /// the blade settings from it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// How many sheets of it you have, when you keep count.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stock: Option<crate::stock::Stock>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// What the printer's ink costs: a set of bottles or cartridges, one of each colour, and the
/// pages a set prints by the yield on its box. 0 when not known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InkPrice {
    pub set_price: f64,
    pub set_pages: u32,
}

impl Default for Paper {
    fn default() -> Self {
        Self::new("Card stock", "stationery-heavyweight")
    }
}

impl Paper {
    pub fn new(name: &str, media_type: &str) -> Self {
        Self {
            name: name.into(),
            media_type: media_type.into(),
            media_type_name: String::new(),
            color: ColorAdjust::default(),
            measured: None,
            chart: None,
            lamp: None,
            price: 0.0,
            material: None,
            stock: None,
        }
    }

    /// The name of its paper type, as the printer settings show it.
    pub fn media_label(&self) -> String {
        if self.media_type_name.is_empty() || self.media_type.is_empty() { media_type_label(&self.media_type) } else { self.media_type_name.clone() }
    }

    /// Set its paper type, keeping what the printer calls it.
    pub fn set_media_type(&mut self, t: &PaperType) {
        self.media_type = t.key.clone();
        self.media_type_name = if t.key.is_empty() || t.label == media_type_label(&t.key) { String::new() } else { t.label.clone() };
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, from = "PrintSettingsFile")]
pub struct PrintSettings {
    /// Empty: the system default printer.
    pub printer: String,
    pub quality: Quality,
    /// The paper in the printer.
    pub paper: Paper,
    /// The other papers.
    pub papers: Vec<Paper>,
    pub backs: BackSettings,
    pub ink: InkPrice,
}

impl Default for PrintSettings {
    fn default() -> Self {
        Self {
            printer: String::new(),
            quality: Quality::High,
            paper: Paper::default(),
            papers: Vec::new(),
            backs: BackSettings::default(),
            ink: InkPrice::default(),
        }
    }
}

/// Print settings as saved, including how they were saved before papers were kept apart: one
/// paper type and one set of colour changes.
#[derive(Deserialize, Default)]
#[serde(default)]
struct PrintSettingsFile {
    printer: String,
    quality: Quality,
    paper: Option<Paper>,
    papers: Vec<Paper>,
    backs: BackSettings,
    ink: InkPrice,
    media_type: Option<String>,
    color: Option<ColorAdjust>,
}

impl From<PrintSettingsFile> for PrintSettings {
    fn from(f: PrintSettingsFile) -> Self {
        let paper = f.paper.unwrap_or_else(|| {
            let mut p = Paper::default();
            if let Some(m) = f.media_type {
                p.name = if m.is_empty() { "Paper".to_owned() } else { media_type_label(&m) };
                p.media_type = m;
            }
            p.color = f.color.unwrap_or_default();
            p
        });
        Self { printer: f.printer, quality: f.quality, paper, papers: f.papers, backs: f.backs, ink: f.ink }
    }
}

impl PrintSettings {
    /// Every paper's name, the one in the printer first, then the others A to Z.
    pub fn paper_names(&self) -> Vec<String> {
        let mut others: Vec<String> = self.papers.iter().map(|p| p.name.clone()).collect();
        others.sort_by_key(|n| n.to_lowercase());
        std::iter::once(self.paper.name.clone()).chain(others).collect()
    }

    /// Put the paper named `name` in the printer. False if there's none.
    pub fn switch_paper(&mut self, name: &str) -> bool {
        let Some(i) = self.papers.iter().position(|p| p.name == name) else { return false };
        let next = self.papers.remove(i);
        let old = std::mem::replace(&mut self.paper, next);
        self.papers.push(old);
        true
    }

    /// Add a paper, of the same type as the one in the printer but with no colour changes, and
    /// put it in the printer. Returns its name.
    pub fn add_paper(&mut self) -> String {
        let taken = self.paper_names();
        let name = (2..).map(|n| format!("Paper {n}")).find(|n| !taken.contains(n)).unwrap_or_default();
        let next = Paper::new(&name, &self.paper.media_type);
        let old = std::mem::replace(&mut self.paper, next);
        self.papers.push(old);
        name
    }

    /// Forget the paper in the printer and put the first of the others in. False if it's the
    /// only one.
    pub fn remove_paper(&mut self) -> bool {
        let mut names = self.paper_names();
        names.remove(0);
        let Some(next) = names.first().and_then(|n| self.papers.iter().position(|p| &p.name == n)) else { return false };
        self.paper = self.papers.remove(next);
        true
    }

    /// Whether another paper has this name.
    pub fn name_taken(&self, name: &str) -> bool {
        self.papers.iter().any(|p| p.name.eq_ignore_ascii_case(name.trim()))
    }
}

/// Printing a card back on the other side of every sheet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackSettings {
    pub enabled: bool,
    /// How the printed sheets are turned over before their backs are printed.
    pub flip: Flip,
    /// Moves every back (mm, right and down positive), for printers that don't line the
    /// second side up exactly with the first.
    pub nudge_x_mm: f64,
    pub nudge_y_mm: f64,
    /// A back image of your own; None for the standard card back.
    pub image: Option<PathBuf>,
}

impl BackSettings {
    /// What to print on the backs, downloading the standard card back the first time; None
    /// when nothing goes on them. `two_sided`: the project has double-faced cards whose back
    /// faces print behind them, which need the backs even with card backs turned off.
    pub fn card_back(&self, two_sided: bool) -> Result<Option<CardBack>, String> {
        let image = match (&self.image, self.enabled) {
            (_, false) => None,
            (Some(p), true) => Some(p.clone()),
            (None, true) => Some(crate::scryfall::Client::new().card_back().map_err(|e| format!("Couldn't download the card back: {e}"))?),
        };
        Ok((image.is_some() || two_sided).then_some(CardBack { image, flip: self.flip, nudge: (self.nudge_x_mm, self.nudge_y_mm) }))
    }
}

impl PrintSettings {
    /// Whether sheets get a back: a card back, or double-faced cards' back faces (`two_sided`).
    pub fn prints_backs(&self, two_sided: bool) -> bool {
        self.backs.enabled || two_sided
    }

    /// How to make the PDF of `sides` (of some sheets, or all), with these colour and back
    /// settings. `two_sided`: the project prints double-faced cards' back faces behind them.
    /// Downloads the standard card back the first time it's needed.
    pub fn sheets_options(&self, sides: Sides, sheets: Option<std::ops::Range<usize>>, two_sided: bool) -> Result<SheetsOptions, String> {
        if sides == Sides::Backs && !self.prints_backs(two_sided) {
            return Err("Card backs are turned off. Turn them on under Card backs in the Print panel.".into());
        }
        let back = if sides == Sides::Fronts { None } else { self.backs.card_back(two_sided)? };
        // A PDF of both sides with nothing on the backs is just the fronts.
        let sides = if sides == Sides::Both && back.is_none() { Sides::Fronts } else { sides };
        Ok(SheetsOptions { color: self.paper.color, back, sides, sheets })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Printers {
    pub names: Vec<String>,
    pub default: Option<String>,
}

fn run(cmd: &str, args: &[String]) -> Result<String, PrintError> {
    run_with(cmd, args, None)
}

/// Run a CUPS program with `input` on its standard input.
fn run_with(cmd: &str, args: &[String], input: Option<&[u8]>) -> Result<String, PrintError> {
    let out = crate::host::run(cmd, args, input).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            PrintError(format!("Printing needs CUPS, and {cmd} isn't installed. Install cups-client (Debian, Ubuntu, Fedora) or cups (Arch)."))
        } else {
            PrintError(format!("Couldn't run {cmd}: {e}"))
        }
    })?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(PrintError(if err.is_empty() { format!("{cmd} failed ({})", out.status) } else { err }));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn parse_default(lpstat_d: &str) -> Option<String> {
    lpstat_d.lines().find_map(|l| l.split_once("destination:").map(|(_, n)| n.trim().to_owned())).filter(|n| !n.is_empty())
}

/// The CUPS queues, and which is the default.
pub fn list_printers() -> Result<Printers, PrintError> {
    let names: Vec<String> = run("lpstat", &["-e".into()])?.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect();
    let default = run("lpstat", &["-d".into()]).ok().and_then(|s| parse_default(&s));
    Ok(Printers { names, default })
}

/// Arguments for `lp`. `paper` is the paper type option, as [`PrinterInfo::paper_option`] gives it.
pub fn lp_args(pdf: &Path, settings: &PrintSettings, paper: Option<&str>, cups_media: &str, title: &str, copies: u32) -> Vec<String> {
    let mut a: Vec<String> = Vec::new();
    if !settings.printer.is_empty() {
        a.extend(["-d".into(), settings.printer.clone()]);
    }
    a.extend(["-t".into(), title.into(), "-n".into(), copies.max(1).to_string()]);
    let mut opt = |o: String| a.extend(["-o".into(), o]);
    opt(format!("media={cups_media}"));
    opt("print-scaling=none".into());
    opt("fit-to-page=false".into());
    opt("sides=one-sided".into());
    opt(format!("print-quality={}", settings.quality.ipp()));
    // Cards are always in colour, whatever the queue's default is.
    opt("print-color-mode=color".into());
    if let Some(p) = paper {
        opt(p.to_owned());
    }
    a.push("--".into());
    a.push(pdf.display().to_string());
    a
}

/// "request id is Epson-42 (1 file(s))" → "Epson-42".
pub fn parse_job_id(lp_output: &str) -> Option<String> {
    lp_output.split("request id is ").nth(1)?.split_whitespace().next().map(str::to_owned)
}

/// Send a PDF to the printer. Returns the CUPS job id.
pub fn print_pdf(pdf: &Path, settings: &PrintSettings, cups_media: &str, title: &str, copies: u32) -> Result<String, PrintError> {
    let paper = paper_option(settings)?;
    let mut args = lp_args(pdf, settings, paper.as_deref(), cups_media, title, copies);
    let out = if crate::host::in_flatpak() {
        // lp runs outside the sandbox, where the file isn't: it reads the PDF from its input.
        args.truncate(args.len().saturating_sub(2));
        let bytes = std::fs::read(pdf).map_err(|e| PrintError(format!("Couldn't read the print file: {e}")))?;
        run_with("lp", &args, Some(&bytes))?
    } else {
        run("lp", &args)?
    };
    Ok(parse_job_id(&out).unwrap_or_else(|| out.trim().to_owned()))
}

/// How to ask for the paper's type, checked against the types the printer offers. A type it
/// doesn't offer stops the print: CUPS would quietly print on the default settings instead.
/// When CUPS can't be asked, the type goes as an IPP keyword, as it always did.
fn paper_option(settings: &PrintSettings) -> Result<Option<String>, PrintError> {
    if settings.paper.media_type.is_empty() {
        return Ok(None);
    }
    match queue_name(settings).ok().and_then(|q| printer_info(&q).ok()) {
        Some(info) => info.paper_option(&settings.paper).map_err(PrintError),
        None => Ok(Some(format!("media-type={}", settings.paper.media_type))),
    }
}

/// A paper type a printer offers: what to send, and what to call it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaperType {
    pub key: String,
    pub label: String,
}

/// Inks at or below this level (percent) count as low, even when the printer warns later:
/// a big job empties a tank fast.
pub const LOW_INK: u8 = 10;

/// One ink (or other supply) and how much of it is left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ink {
    pub name: String,
    /// Its colour, from the printer's "#RRGGBB".
    pub color: Option<[u8; 3]>,
    /// Percent left; None when the printer can't say.
    pub level: Option<u8>,
    /// The level at or below which it counts as low.
    pub low_at: u8,
}

impl Ink {
    pub fn is_low(&self) -> bool {
        self.level.is_some_and(|l| l <= self.low_at)
    }
}

/// What CUPS knows about a printer: the paper types it offers, its inks and its state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrinterInfo {
    pub queue: String,
    pub model: String,
    /// The paper types to choose from: the driver's own when it has them, else the IPP ones.
    pub paper_types: Vec<PaperType>,
    pub default_paper_type: Option<String>,
    /// The paper types are the choices of the driver's MediaType option, not IPP keywords.
    /// Epson's driver combines the paper with the quality in them ("…-High", "…-Standard").
    pub driver_paper_types: bool,
    /// The IPP media-type keywords CUPS can pass on to this printer.
    pub ipp_media_types: Vec<String>,
    /// The quality levels CUPS can set. One or none: the Quality setting changes nothing.
    pub qualities: Vec<Quality>,
    pub inks: Vec<Ink>,
    /// Problems the printer reports: no paper, a jam, the queue stopped…
    pub alerts: Vec<String>,
    /// How close to the paper's edge it prints, in hundredths of a mm, not counting
    /// borderless printing.
    pub margin: Option<i32>,
    /// The paper sizes it says are loaded (PWG names, "na_letter_8.5x11in"), when that comes
    /// from the printer itself: CUPS makes up an answer for a queue with a driver.
    pub loaded: Vec<String>,
}

/// The attributes asked of CUPS for [`PrinterInfo`].
pub const INFO_ATTRIBUTES: [&str; 18] = [
    "printer-make-and-model",
    "print-color-mode-supported",
    "printer-state",
    "printer-state-reasons",
    "printer-is-accepting-jobs",
    "media-type-supported",
    "media-type-default",
    "print-quality-supported",
    "marker-names",
    "marker-levels",
    "marker-low-levels",
    "marker-colors",
    "marker-types",
    "media-top-margin-supported",
    "media-bottom-margin-supported",
    "media-left-margin-supported",
    "media-right-margin-supported",
    "media-ready",
];

impl PrinterInfo {
    /// The option that asks for this paper's type, or why the printer can't print on it.
    pub fn paper_option(&self, paper: &Paper) -> Result<Option<String>, String> {
        let key = paper.media_type.as_str();
        if key.is_empty() {
            return Ok(None);
        }
        if self.driver_paper_types && self.paper_types.iter().any(|t| t.key == key) {
            return Ok(Some(format!("MediaType={key}")));
        }
        if self.ipp_media_types.iter().any(|k| k == key) || (self.paper_types.is_empty() && self.ipp_media_types.is_empty()) {
            return Ok(Some(format!("media-type={key}")));
        }
        Err(format!(
            "{} doesn't offer the paper type \u{201c}{}\u{201d}, and would print on its default settings instead. Choose one of its own paper types for {} under Printer in the Print panel, or with: magiccraft papers --type",
            self.queue,
            paper.media_label(),
            paper.name
        ))
    }

    /// Whether the printer offers this paper type (empty: its default, always offered).
    pub fn offers(&self, key: &str) -> bool {
        key.is_empty() || self.paper_types.iter().any(|t| t.key == key) || self.ipp_media_types.iter().any(|k| k == key)
    }

    /// Whether the Quality setting changes anything on this printer.
    pub fn quality_settable(&self) -> bool {
        self.qualities.len() > 1
    }

    pub fn low_inks(&self) -> Vec<&Ink> {
        self.inks.iter().filter(|i| i.is_low()).collect()
    }

    /// How close to the paper's edge it prints (mm).
    pub fn margin_mm(&self) -> Option<f64> {
        self.margin.map(|m| f64::from(m) / 100.0)
    }

    /// When the layout leaves less room at the paper's edge than the printer needs, so marks
    /// or cards would be cut off: what to say.
    pub fn margin_problem(&self, layout_margin_mm: f64) -> Option<String> {
        let need = self.margin_mm()?;
        (layout_margin_mm + 0.05 < need).then(|| {
            format!(
                "{} can't print within {need:.1} mm of the paper's edge, but the sheets allow {layout_margin_mm:.1} mm, so registration marks near the edge may not print.",
                self.queue
            )
        })
    }

    /// When the printer says a different paper size is loaded than the sheets are laid out
    /// for (`cups_media`, such as "Letter"): what to say.
    pub fn loaded_problem(&self, cups_media: &str) -> Option<String> {
        if self.loaded.is_empty() || self.loaded.iter().any(|k| pwg_size_label(k).eq_ignore_ascii_case(cups_media)) {
            return None;
        }
        let loaded: Vec<String> = self.loaded.iter().map(|k| pwg_size_label(k)).collect();
        Some(format!(
            "The printer says it has {} paper loaded, and the sheets are {cups_media}. Load {cups_media}, or change the paper under Sheet.",
            loaded.join(" and ")
        ))
    }
}

/// A short name for a PWG paper size: "na_letter_8.5x11in" is Letter, "iso_a4_210x297mm" A4.
pub fn pwg_size_label(keyword: &str) -> String {
    let mut parts = keyword.split('_');
    let (_, name, size) = (parts.next(), parts.next().unwrap_or(keyword), parts.next());
    match name {
        "letter" | "legal" | "executive" | "ledger" => {
            let mut c = name.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        }
        n if n.len() <= 3 && n.starts_with(['a', 'b', 'c']) && n.get(1..).is_some_and(|d| d.chars().all(|c| c.is_ascii_digit())) => n.to_uppercase(),
        _ => size.map_or_else(|| keyword.to_owned(), |s| s.replace('x', " × ").replace("in", " in").replace("mm", " mm")),
    }
}

/// How close to the edge a printer prints: of its margins (hundredths of a mm), the widest
/// side's narrowest one that isn't borderless.
fn margin(a: &crate::ipp::Attributes) -> Option<i32> {
    ["top", "bottom", "left", "right"]
        .iter()
        .filter_map(|side| a.ints(&format!("media-{side}-margin-supported")).into_iter().filter(|m| *m > 0).min())
        .max()
}

/// The text of a PPD translation string: hex in angle brackets is bytes ("<2F>" is "/").
fn ppd_text(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(open) = rest.find('<') {
        out.push_str(rest.get(..open).unwrap_or(""));
        let after = rest.get(open + 1..).unwrap_or("");
        let Some(close) = after.find('>') else {
            out.push_str(rest.get(open..).unwrap_or(""));
            return out;
        };
        let hex: String = after.get(..close).unwrap_or("").chars().filter(|c| !c.is_whitespace()).collect();
        let bytes: Option<Vec<u8>> = (0..hex.len()).step_by(2).map(|i| hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok())).collect();
        match bytes {
            // PPD text is Latin-1 unless it says otherwise; English names are ASCII anyway.
            Some(b) if hex.len().is_multiple_of(2) => out.extend(b.into_iter().map(char::from)),
            _ => out.push_str(rest.get(open..open + close + 2).unwrap_or("")),
        }
        rest = after.get(close + 1..).unwrap_or("");
    }
    out.push_str(rest);
    out
}

/// The choices of a PPD's MediaType option, and its default.
pub fn ppd_media_types(ppd: &str) -> (Vec<PaperType>, Option<String>) {
    let mut types: Vec<PaperType> = Vec::new();
    let mut default = None;
    for line in ppd.lines() {
        if let Some(rest) = line.strip_prefix("*DefaultMediaType:") {
            default = Some(rest.trim().to_owned()).filter(|d| !d.is_empty());
            continue;
        }
        let Some(rest) = line.strip_prefix("*MediaType ") else { continue };
        let Some((spec, _)) = rest.split_once(':') else { continue };
        let (key, text) = spec.split_once('/').unwrap_or((spec, spec));
        let key = key.trim();
        if key.is_empty() || types.iter().any(|t| t.key == key) {
            continue;
        }
        types.push(PaperType { key: key.to_owned(), label: ppd_text(text.trim()) });
    }
    (types, default)
}

/// "#00FFFF" → [0, 255, 255]. A supply of several colours gives its first.
fn parse_color(s: &str) -> Option<[u8; 3]> {
    let hex = s.strip_prefix('#')?.get(..6)?;
    let byte = |i: usize| hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// The inks a printer reports. Waste receptacles report how full they are, not what's left,
/// so they're left out.
fn inks(a: &crate::ipp::Attributes) -> Vec<Ink> {
    let (levels, lows, colors, types) = (a.ints("marker-levels"), a.ints("marker-low-levels"), a.texts("marker-colors"), a.texts("marker-types"));
    a.texts("marker-names")
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !types.get(*i).is_some_and(|t| t.starts_with("waste")))
        .map(|(i, name)| Ink {
            name,
            color: colors.get(i).and_then(|c| parse_color(c)),
            level: levels.get(i).and_then(|l| u8::try_from(*l).ok()).filter(|l| *l <= 100),
            low_at: lows.get(i).and_then(|l| u8::try_from(*l).ok()).filter(|l| *l <= 100).map_or(LOW_INK, |l| l.max(LOW_INK)),
        })
        .collect()
}

/// The problems a printer reports, in words.
fn alerts(a: &crate::ipp::Attributes) -> Vec<String> {
    let mut out: Vec<&str> = Vec::new();
    if a.bool("printer-is-accepting-jobs") == Some(false) {
        out.push("The printer isn't accepting jobs. Check it in the system's printer settings.");
    }
    if a.int("printer-state") == Some(5) {
        out.push("The printer is stopped. Resume it in the system's printer settings.");
    }
    let modes = a.texts("print-color-mode-supported");
    if !modes.is_empty() && !modes.iter().any(|m| m == "color" || m == "auto") {
        out.push("CUPS has this printer as black and white only, so cards would print in grey. Remove it and add it again in the system's printer settings.");
    }
    for reason in a.texts("printer-state-reasons") {
        let base = reason.trim_end_matches("-report").trim_end_matches("-warning").trim_end_matches("-error");
        let text = match base {
            "media-empty" | "media-needed" => "The printer is out of paper.",
            "media-jam" => "Paper is jammed in the printer.",
            "marker-supply-empty" => "An ink has run out.",
            "marker-supply-low" => "Ink is running low.",
            "marker-waste-almost-full" => "The printer's waste ink pad is almost full.",
            "marker-waste-full" => "The printer's waste ink pad is full.",
            "cover-open" | "door-open" | "interlock-open" => "A cover on the printer is open.",
            "offline" | "shutdown" | "timed-out" => "The printer is off or can't be reached.",
            "paused" => "The printer is stopped. Resume it in the system's printer settings.",
            _ => continue,
        };
        out.push(text);
    }
    let mut seen: Vec<String> = Vec::new();
    for t in out {
        if !seen.iter().any(|s| s == t) {
            seen.push(t.to_owned());
        }
    }
    seen
}

/// What CUPS's attributes (and the queue's PPD, if it has one) say about a printer.
pub fn printer_info_from(queue: &str, a: &crate::ipp::Attributes, ppd: Option<&str>) -> PrinterInfo {
    let ipp_media_types = a.texts("media-type-supported");
    let (driver, ppd_default) = ppd.map(ppd_media_types).unwrap_or_default();
    // A PPD that CUPS made itself from the printer's IPP keywords has bare names
    // ("StationeryHeavyweight"): the keywords are better, and CUPS maps them back.
    let named = driver.iter().any(|t| t.label != t.key);
    let driver_paper_types = !driver.is_empty() && (named || ipp_media_types.is_empty());
    let (paper_types, default_paper_type) = if driver_paper_types {
        let default = ppd_default.filter(|d| driver.iter().any(|t| &t.key == d));
        (driver, default)
    } else {
        (ipp_media_types.iter().map(|k| PaperType { key: k.clone(), label: media_type_label(k) }).collect(), a.text("media-type-default"))
    };
    let mut qualities: Vec<Quality> = a.ints("print-quality-supported").into_iter().filter_map(Quality::from_ipp).collect();
    qualities.dedup();
    PrinterInfo {
        queue: queue.to_owned(),
        model: a.text("printer-make-and-model").unwrap_or_default(),
        paper_types,
        default_paper_type,
        driver_paper_types,
        ipp_media_types,
        qualities,
        inks: inks(a),
        alerts: alerts(a),
        margin: margin(a),
        loaded: if driver_paper_types { Vec::new() } else { a.texts("media-ready") },
    }
}

/// Ask CUPS about a queue: its attributes, and its PPD for the driver's own paper types.
pub fn printer_info(queue: &str) -> Result<PrinterInfo, PrintError> {
    let attrs = crate::ipp::printer_attributes(queue, &INFO_ATTRIBUTES).map_err(|e| {
        PrintError(if e == crate::ipp::not_found() {
            // lpstat lists printers found on the network too; CUPS sets one up when it's first used.
            format!(
                "{queue} was found on the network but isn't added to CUPS. Add it in the system's printer settings to see its paper types and ink."
            )
        } else {
            e.0
        })
    })?;
    let ppd = crate::ipp::printer_ppd(queue).ok().flatten();
    Ok(printer_info_from(queue, &attrs, ppd.as_deref()))
}

/// The queue these settings print to: the one chosen, or CUPS's default.
pub fn queue_name(settings: &PrintSettings) -> Result<String, PrintError> {
    if !settings.printer.is_empty() {
        return Ok(settings.printer.clone());
    }
    if let Ok(Some(name)) = crate::ipp::default_printer() {
        return Ok(name);
    }
    run("lpstat", &["-d".into()])
        .ok()
        .and_then(|s| parse_default(&s))
        .ok_or_else(|| PrintError("No printer is chosen, and CUPS has no default printer.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jobs_ask_for_actual_size() {
        let s = PrintSettings { printer: "EPSON_ET_8550".into(), ..Default::default() };
        let a = lp_args(Path::new("/tmp/x.pdf"), &s, Some("MediaType=PMMATT_HIGH"), "Letter", "Deck", 1).join(" ");
        assert_eq!(
            a,
            "-d EPSON_ET_8550 -t Deck -n 1 -o media=Letter -o print-scaling=none -o fit-to-page=false -o sides=one-sided -o print-quality=5 -o print-color-mode=color -o MediaType=PMMATT_HIGH -- /tmp/x.pdf"
        );
        let s = PrintSettings { printer: String::new(), paper: Paper::new("Plain", ""), quality: Quality::Normal, ..Default::default() };
        let a = lp_args(Path::new("/x.pdf"), &s, None, "A4", "T", 0).join(" ");
        assert!(!a.contains("-d ") && !a.contains("media-type") && a.contains("-n 1"));
    }

    #[test]
    fn backs_are_left_out_when_turned_off() {
        let mut s = PrintSettings::default();
        let o = s.sheets_options(Sides::Both, None, false).unwrap();
        assert_eq!((o.sides, o.back.is_none()), (Sides::Fronts, true), "a PDF of both sides is just the fronts");
        assert!(s.sheets_options(Sides::Backs, Some(1..2), false).unwrap_err().contains("Print panel"));
        // Double-faced cards' back faces still need the backs, with no card back on the others.
        let o = s.sheets_options(Sides::Backs, Some(1..2), true).unwrap();
        let back = o.back.unwrap();
        assert_eq!((o.sides, back.image, back.flip), (Sides::Backs, None, Flip::SideToSide));
        assert_eq!(s.sheets_options(Sides::Both, None, true).unwrap().sides, Sides::Both);
        s.backs = BackSettings { enabled: true, flip: Flip::TopToBottom, nudge_x_mm: 0.5, nudge_y_mm: -1.0, image: Some("/my/back.png".into()) };
        s.paper.color.brightness = 20;
        let o = s.sheets_options(Sides::Both, None, false).unwrap();
        let back = o.back.unwrap();
        assert_eq!((o.sides, o.color.brightness), (Sides::Both, 20));
        assert_eq!((back.image, back.flip, back.nudge), (Some(PathBuf::from("/my/back.png")), Flip::TopToBottom, (0.5, -1.0)));
        assert!(s.sheets_options(Sides::Fronts, None, true).unwrap().back.is_none(), "fronts never fetch the back");
    }

    #[test]
    fn older_settings_read_with_backs_off() {
        let s: PrintSettings = serde_json::from_str(r#"{"printer":"","media_type":"","quality":"normal"}"#).unwrap();
        assert!(!s.backs.enabled && s.paper.color.is_identity());
        assert_eq!((s.paper.name.as_str(), s.paper.media_type.as_str(), s.quality), ("Paper", "", Quality::Normal));
    }

    #[test]
    fn settings_from_before_papers_become_one_paper() {
        let s: PrintSettings =
            serde_json::from_str(r#"{"media_type":"photographic-matte","color":{"brightness":12,"contrast":0,"saturation":-4}}"#).unwrap();
        assert_eq!((s.paper.name.as_str(), s.paper.media_type.as_str()), ("Matte photo paper", "photographic-matte"));
        assert_eq!((s.paper.color.brightness, s.paper.color.saturation), (12, -4));
        assert!(s.papers.is_empty());
        let again: PrintSettings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(again, s, "saved and read back unchanged");
        let saved: serde_json::Value = serde_json::to_value(&s).unwrap();
        assert!(saved.get("media_type").is_none() && saved.get("color").is_none(), "saved the new way, per paper");
    }

    #[test]
    fn papers_switch_add_and_remove() {
        let mut s = PrintSettings::default();
        s.paper.color.brightness = 10;
        let name = s.add_paper();
        assert_eq!(name, "Paper 2");
        assert_eq!((s.paper.media_type.as_str(), s.paper.color.is_identity()), ("stationery-heavyweight", true));
        s.paper.name = "Glossy".into();
        s.paper.media_type = "photographic-glossy".into();
        assert_eq!(s.paper_names(), ["Glossy", "Card stock"]);
        assert!(s.switch_paper("Card stock"));
        assert_eq!((s.paper.color.brightness, s.paper_names()), (10, vec!["Card stock".to_owned(), "Glossy".to_owned()]));
        assert!(!s.switch_paper("Card stock"), "the one in the printer isn't among the others");
        assert!(s.name_taken("glossy") && !s.name_taken("Card stock"));
        assert!(s.remove_paper());
        assert_eq!(s.paper_names(), ["Glossy"]);
        assert!(!s.remove_paper(), "the last paper stays");
        assert_eq!(s.paper.media_label(), "Glossy photo paper");
    }

    /// The MediaType option of Epson's ESC/P-R driver for the ET-2800 Series, as CUPS keeps it.
    const EPSON_PPD: &str = r#"*OpenUI *MediaType/Print Quality: PickOne
*OrderDependency: 20 AnySetup *MediaType
*DefaultMediaType: PLAIN_NORMAL
*MediaType PLAIN_HIGH/Plain Paper <2F> Bright White Paper-High: "<</HWResolution[360 360]>>setpagedevice"
*MediaType PLAIN_NORMAL/Plain Paper <2F> Bright White Paper-Standard: "<</HWResolution[360 360]>>setpagedevice"
*MediaType PMMATT_HIGH/Premium Presentation Paper Matte-High: "<</HWResolution[360 360]>>setpagedevice"
*MediaType PMMATT_NORMAL/Premium Presentation Paper Matte-Standard: "<</HWResolution[360 360]>>setpagedevice"
*nl.MediaType PLAIN_HIGH/Gewoon papier <2F> Helderwit papier-Hoog: ""
*CloseUI: *MediaType
"#;

    fn attrs(pairs: &[(&str, Vec<crate::ipp::Value>)]) -> crate::ipp::Attributes {
        crate::ipp::Attributes(pairs.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect())
    }

    fn texts(v: &[&str]) -> Vec<crate::ipp::Value> {
        v.iter().map(|s| crate::ipp::Value::Text((*s).to_owned())).collect()
    }

    fn ints(v: &[i32]) -> Vec<crate::ipp::Value> {
        v.iter().map(|i| crate::ipp::Value::Int(*i)).collect()
    }

    #[test]
    fn reads_the_drivers_paper_types() {
        let (types, default) = ppd_media_types(EPSON_PPD);
        assert_eq!(default.as_deref(), Some("PLAIN_NORMAL"));
        let keys: Vec<&str> = types.iter().map(|t| t.key.as_str()).collect();
        assert_eq!(keys, ["PLAIN_HIGH", "PLAIN_NORMAL", "PMMATT_HIGH", "PMMATT_NORMAL"], "translations are left out");
        assert_eq!(types[0].label, "Plain Paper / Bright White Paper-High", "hex in angle brackets is decoded");
        assert_eq!(ppd_text("A<3A>B <2f2F> <zz> <1"), "A:B // <zz> <1");
    }

    #[test]
    fn a_paper_type_the_driver_lacks_stops_the_print() {
        // Epson's driver: CUPS maps only names made from its choices, and one quality.
        let a = attrs(&[
            ("printer-make-and-model", texts(&["EPSON ET-2800 Series , Epson Inkjet Printer Driver (ESC/P-R) for Linux"])),
            ("media-type-supported", texts(&["plain-high", "plain-normal", "pmmatt-high", "pmmatt-normal"])),
            ("print-quality-supported", ints(&[4])),
        ]);
        let info = printer_info_from("ET2800", &a, Some(EPSON_PPD));
        assert!(info.driver_paper_types && !info.quality_settable());
        assert_eq!(info.default_paper_type.as_deref(), Some("PLAIN_NORMAL"));
        let card = Paper::default();
        assert_eq!(card.media_type, "stationery-heavyweight");
        let e = info.paper_option(&card).unwrap_err();
        assert!(e.starts_with("ET2800 doesn't offer the paper type \u{201c}Heavyweight paper\u{201d}"), "{e}");
        assert!(e.contains("for Card stock"), "{e}");
        let mut matte = card.clone();
        matte.set_media_type(&info.paper_types[2]);
        assert_eq!((matte.media_type.as_str(), matte.media_label()), ("PMMATT_HIGH", "Premium Presentation Paper Matte-High".to_owned()));
        assert_eq!(info.paper_option(&matte).unwrap().as_deref(), Some("MediaType=PMMATT_HIGH"), "sent as the driver's own option");
        let mut plain = card.clone();
        plain.media_type = "plain-high".into();
        assert_eq!(info.paper_option(&plain).unwrap().as_deref(), Some("media-type=plain-high"), "a name CUPS maps still works");
        assert_eq!(info.paper_option(&Paper::new("Any", "")).unwrap(), None, "the printer's default needs nothing");
        assert!(info.offers("") && info.offers("PMMATT_NORMAL") && !info.offers("stationery-heavyweight"));
    }

    #[test]
    fn margins_and_loaded_paper_come_from_the_printer() {
        let margins = |v: &[i32]| ["top", "bottom", "left", "right"].map(|s| (format!("media-{s}-margin-supported"), ints(v)));
        let mut pairs: Vec<(String, Vec<crate::ipp::Value>)> = margins(&[296, 0]).into();
        pairs.push(("media-ready".into(), texts(&["iso_a4_210x297mm", "iso_a6_105x148mm"])));
        let a = crate::ipp::Attributes(pairs.into_iter().collect());
        let driver = printer_info_from("ET2800", &a, Some(EPSON_PPD));
        assert_eq!(driver.margin_mm(), Some(2.96), "borderless (0) doesn't count");
        assert!(driver.loaded.is_empty(), "CUPS makes up what a driver queue has loaded");
        assert!(driver.margin_problem(3.0).is_none());
        assert!(driver.margin_problem(2.0).unwrap().contains("within 3.0 mm"));

        let driverless = printer_info_from("ET2980", &a, None);
        assert!(
            driverless.loaded_problem("Letter").unwrap().starts_with("The printer says it has A4 and A6 paper loaded, and the sheets are Letter.")
        );
        assert_eq!(driverless.loaded_problem("A4"), None);
        assert_eq!(printer_info_from("X", &attrs(&[]), None).loaded_problem("A4"), None, "nothing said, nothing to check");
        assert_eq!(printer_info_from("X", &attrs(&[]), None).margin_mm(), None);
        for (k, label) in
            [("na_letter_8.5x11in", "Letter"), ("na_legal_8.5x14in", "Legal"), ("iso_b5_176x250mm", "B5"), ("na_index-4x6_4x6in", "4 × 6 in")]
        {
            assert_eq!(pwg_size_label(k), label);
        }
    }

    #[test]
    fn driverless_printers_offer_ipp_keywords() {
        let a = attrs(&[
            ("media-type-supported", texts(&["stationery", "stationery-heavyweight", "photographic-matte", "com.epson-ultra-glossy"])),
            ("media-type-default", texts(&["stationery"])),
            ("print-quality-supported", ints(&[3, 4, 5])),
        ]);
        let info = printer_info_from("ET2980", &a, None);
        assert!(!info.driver_paper_types && info.quality_settable());
        assert_eq!(info.qualities, Quality::ALL);
        let labels: Vec<&str> = info.paper_types.iter().map(|t| t.label.as_str()).collect();
        assert_eq!(labels, ["Plain paper", "Heavyweight paper", "Matte photo paper", "Ultra glossy"]);
        assert_eq!(info.paper_option(&Paper::default()).unwrap().as_deref(), Some("media-type=stationery-heavyweight"));
        assert!(info.paper_option(&Paper::new("Glossy", "photographic-glossy")).is_err());
        // The PPD CUPS makes for a driverless queue names its choices after the keywords.
        let made = "*OpenUI *MediaType: PickOne\n*DefaultMediaType: Unknown\n*MediaType Stationery: \"\"\n*MediaType StationeryHeavyweight: \"\"\n";
        let with_ppd = printer_info_from("ET2980", &a, Some(made));
        assert!(!with_ppd.driver_paper_types, "the keywords win over bare PPD names");
        assert_eq!(with_ppd.paper_types, info.paper_types);
        assert_eq!(printer_info_from("Old", &attrs(&[]), Some(made)).paper_types[1].label, "StationeryHeavyweight", "unless there are none");
        assert_eq!(printer_info_from("Old", &attrs(&[]), Some(made)).default_paper_type, None, "an unknown default is dropped");
        // Nothing to check against: the type is sent and the printer decides.
        let unknown = printer_info_from("X", &attrs(&[]), None);
        assert_eq!(unknown.paper_option(&Paper::default()).unwrap().as_deref(), Some("media-type=stationery-heavyweight"));
        assert!(!unknown.quality_settable());
    }

    #[test]
    fn reads_ink_levels_and_alerts() {
        let a = attrs(&[
            ("marker-names", texts(&["Black ink", "Cyan ink", "Magenta ink", "Yellow ink", "Waste ink pad"])),
            ("marker-colors", texts(&["#000000", "#00FFFF", "#FF00FF#FFFF00", "none", "none"])),
            ("marker-levels", ints(&[80, 9, -3, 25, 70])),
            ("marker-low-levels", ints(&[1, 1, 1, 30])),
            ("marker-types", texts(&["ink", "ink", "ink", "ink", "waste-ink"])),
            ("printer-state", ints(&[5])),
            ("printer-state-reasons", texts(&["media-empty-error", "marker-supply-low-warning", "paused", "other"])),
            ("printer-is-accepting-jobs", vec![crate::ipp::Value::Bool(true)]),
            ("print-color-mode-supported", texts(&["monochrome", "color"])),
        ]);
        let info = printer_info_from("ET", &a, None);
        let ink = |name: &str, color: Option<[u8; 3]>, level: Option<u8>, low_at: u8| Ink { name: name.into(), color, level, low_at };
        assert_eq!(
            info.inks,
            [
                ink("Black ink", Some([0, 0, 0]), Some(80), LOW_INK),
                ink("Cyan ink", Some([0, 255, 255]), Some(9), LOW_INK),
                ink("Magenta ink", Some([255, 0, 255]), None, LOW_INK),
                ink("Yellow ink", None, Some(25), 30),
            ],
            "the waste pad is left out, unknown levels are None, and low is at least {LOW_INK}%"
        );
        let low: Vec<&str> = info.low_inks().iter().map(|i| i.name.as_str()).collect();
        assert_eq!(low, ["Cyan ink", "Yellow ink"]);
        assert_eq!(
            info.alerts,
            ["The printer is stopped. Resume it in the system's printer settings.", "The printer is out of paper.", "Ink is running low."],
            "said once each, unknown reasons left out"
        );
        let grey = printer_info_from("ET", &attrs(&[("print-color-mode-supported", texts(&["monochrome"]))]), None);
        assert!(grey.alerts.iter().any(|a| a.contains("black and white only")), "{:?}", grey.alerts);
    }

    #[test]
    fn names_paper_types() {
        assert_eq!(media_type_label(""), "Printer default");
        assert_eq!(media_type_label("cardstock"), "Card stock");
        assert_eq!(media_type_label("com.epson-ultra-glossy"), "Ultra glossy");
        assert_eq!(media_type_label("pmmatt-high"), "Pmmatt high");
        // A paper's own name for its type is kept only when it says more than the keyword.
        let mut p = Paper::default();
        p.set_media_type(&PaperType { key: "photographic-matte".into(), label: "Matte photo paper".into() });
        assert!(p.media_type_name.is_empty());
        p.set_media_type(&PaperType { key: "SFINE_HIGH".into(), label: "Presentation Paper Matte-High".into() });
        let saved = serde_json::to_string(&p).unwrap();
        let back: Paper = serde_json::from_str(&saved).unwrap();
        assert_eq!(back.media_label(), "Presentation Paper Matte-High");
        let old: Paper = serde_json::from_str(r#"{"name":"Card stock","media_type":"stationery-heavyweight"}"#).unwrap();
        assert_eq!(old.media_label(), "Heavyweight paper");
    }

    #[test]
    fn parses_lpstat_and_lp() {
        assert_eq!(parse_default("system default destination: EPSON_ET_8550\n"), Some("EPSON_ET_8550".into()));
        assert_eq!(parse_default("no system default destination\n"), None);
        assert_eq!(parse_job_id("request id is EPSON_ET_8550-12 (1 file(s))\n"), Some("EPSON_ET_8550-12".into()));
    }
}
