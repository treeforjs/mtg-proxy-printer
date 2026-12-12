//! Printing through CUPS with the `lp` and `lpstat` commands.
//!
//! The sheet must come out at exactly 100%: scaling moves the registration marks relative to the
//! cards, and every cut would land off the card. So every job asks for no scaling.

use std::path::{Path, PathBuf};
use std::process::Command;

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
}

/// Paper types as IPP media-type keywords. Driverless Epson printers understand these.
pub const MEDIA_TYPES: [(&str, &str); 6] = [
    ("", "Printer default"),
    ("stationery", "Plain paper"),
    ("stationery-heavyweight", "Card stock"),
    ("photographic-matte", "Matte photo paper"),
    ("photographic-semi-gloss", "Semi-gloss photo paper"),
    ("photographic-glossy", "Glossy photo paper"),
];

/// A paper or card stock you print on, and what suits it. Each takes ink, and reflects the
/// scanner's lamp, in its own way, so each has its own colour settings and is measured on its
/// own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Paper {
    pub name: String,
    /// The paper type the printer is told: one of [`MEDIA_TYPES`] (empty for its default).
    pub media_type: String,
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
}

impl Default for Paper {
    fn default() -> Self {
        Self::new("Card stock", "stationery-heavyweight")
    }
}

impl Paper {
    pub fn new(name: &str, media_type: &str) -> Self {
        Self { name: name.into(), media_type: media_type.into(), color: ColorAdjust::default(), measured: None, chart: None, lamp: None }
    }

    /// The name of a paper type, as the printer settings show it.
    pub fn media_label(&self) -> &'static str {
        MEDIA_TYPES.iter().find(|m| m.0 == self.media_type).map_or("Printer default", |m| m.1)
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
}

impl Default for PrintSettings {
    fn default() -> Self {
        Self { printer: String::new(), quality: Quality::High, paper: Paper::default(), papers: Vec::new(), backs: BackSettings::default() }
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
    media_type: Option<String>,
    color: Option<ColorAdjust>,
}

impl From<PrintSettingsFile> for PrintSettings {
    fn from(f: PrintSettingsFile) -> Self {
        let paper = f.paper.unwrap_or_else(|| {
            let mut p = Paper::default();
            if let Some(m) = f.media_type {
                p.name = MEDIA_TYPES.iter().find(|t| t.0 == m && !m.is_empty()).map_or("Paper", |t| t.1).to_owned();
                p.media_type = m;
            }
            p.color = f.color.unwrap_or_default();
            p
        });
        Self { printer: f.printer, quality: f.quality, paper, papers: f.papers, backs: f.backs }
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
    /// The card back to print, downloading the standard one the first time; None when backs
    /// are turned off.
    pub fn card_back(&self) -> Result<Option<CardBack>, String> {
        if !self.enabled {
            return Ok(None);
        }
        let image = match &self.image {
            Some(p) => p.clone(),
            None => crate::scryfall::Client::new().card_back().map_err(|e| format!("Couldn't download the card back: {e}"))?,
        };
        Ok(Some(CardBack { image, flip: self.flip, nudge: (self.nudge_x_mm, self.nudge_y_mm) }))
    }
}

impl PrintSettings {
    /// How to make the PDF of `sides` (of one sheet, or all), with these colour and back
    /// settings. Downloads the standard card back the first time it's needed.
    pub fn sheets_options(&self, sides: Sides, sheet: Option<usize>) -> Result<SheetsOptions, String> {
        if sides == Sides::Backs && !self.backs.enabled {
            return Err("Card backs are turned off. Turn them on under Card backs in the Print panel.".into());
        }
        let back = if sides == Sides::Fronts { None } else { self.backs.card_back()? };
        // A PDF of both sides with backs turned off is just the fronts.
        let sides = if sides == Sides::Both && back.is_none() { Sides::Fronts } else { sides };
        Ok(SheetsOptions { color: self.paper.color, back, sides, sheet })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Printers {
    pub names: Vec<String>,
    pub default: Option<String>,
}

fn run(cmd: &str, args: &[String]) -> Result<String, PrintError> {
    let out = Command::new(cmd).args(args).output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            PrintError(format!("Printing needs CUPS, and {cmd} isn't installed. Install the cups-client package."))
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

/// Arguments for `lp`.
pub fn lp_args(pdf: &Path, settings: &PrintSettings, cups_media: &str, title: &str, copies: u32) -> Vec<String> {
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
    if !settings.paper.media_type.is_empty() {
        opt(format!("media-type={}", settings.paper.media_type));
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
    let out = run("lp", &lp_args(pdf, settings, cups_media, title, copies))?;
    Ok(parse_job_id(&out).unwrap_or_else(|| out.trim().to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jobs_ask_for_actual_size() {
        let s = PrintSettings { printer: "EPSON_ET_8550".into(), ..Default::default() };
        let a = lp_args(Path::new("/tmp/x.pdf"), &s, "Letter", "Deck", 1).join(" ");
        assert_eq!(
            a,
            "-d EPSON_ET_8550 -t Deck -n 1 -o media=Letter -o print-scaling=none -o fit-to-page=false -o sides=one-sided -o print-quality=5 -o media-type=stationery-heavyweight -- /tmp/x.pdf"
        );
        let s = PrintSettings { printer: String::new(), paper: Paper::new("Plain", ""), quality: Quality::Normal, ..Default::default() };
        let a = lp_args(Path::new("/x.pdf"), &s, "A4", "T", 0).join(" ");
        assert!(!a.contains("-d ") && !a.contains("media-type") && a.contains("-n 1"));
    }

    #[test]
    fn backs_are_left_out_when_turned_off() {
        let mut s = PrintSettings::default();
        let o = s.sheets_options(Sides::Both, None).unwrap();
        assert_eq!((o.sides, o.back.is_none()), (Sides::Fronts, true), "a PDF of both sides is just the fronts");
        assert!(s.sheets_options(Sides::Backs, Some(1)).unwrap_err().contains("Print panel"));
        s.backs = BackSettings { enabled: true, flip: Flip::TopToBottom, nudge_x_mm: 0.5, nudge_y_mm: -1.0, image: Some("/my/back.png".into()) };
        s.paper.color.brightness = 20;
        let o = s.sheets_options(Sides::Both, None).unwrap();
        let back = o.back.unwrap();
        assert_eq!((o.sides, o.color.brightness), (Sides::Both, 20));
        assert_eq!((back.image, back.flip, back.nudge), (PathBuf::from("/my/back.png"), Flip::TopToBottom, (0.5, -1.0)));
        assert!(s.sheets_options(Sides::Fronts, None).unwrap().back.is_none(), "fronts never fetch the back");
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
        assert!(lp_args(Path::new("/x.pdf"), &s, "A4", "T", 1).contains(&"media-type=photographic-glossy".to_owned()));
    }

    #[test]
    fn parses_lpstat_and_lp() {
        assert_eq!(parse_default("system default destination: EPSON_ET_8550\n"), Some("EPSON_ET_8550".into()));
        assert_eq!(parse_default("no system default destination\n"), None);
        assert_eq!(parse_job_id("request id is EPSON_ET_8550-12 (1 file(s))\n"), Some("EPSON_ET_8550-12".into()));
    }
}
