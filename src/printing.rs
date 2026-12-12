//! Printing through CUPS with the `lp` and `lpstat` commands.
//!
//! The sheet must come out at exactly 100%: scaling moves the registration marks relative to the
//! cards, and every cut would land off the card. So every job asks for no scaling.

use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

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
    ("stationery-heavyweight", "Heavy plain paper / card stock"),
    ("photographic-matte", "Matte photo paper"),
    ("photographic-semi-gloss", "Semi-gloss photo paper"),
    ("photographic-glossy", "Glossy photo paper"),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrintSettings {
    /// Empty: the system default printer.
    pub printer: String,
    pub quality: Quality,
    pub media_type: String,
}

impl Default for PrintSettings {
    fn default() -> Self {
        Self { printer: String::new(), quality: Quality::High, media_type: "stationery-heavyweight".into() }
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
            PrintError(format!("`{cmd}` isn't installed. Install CUPS (the cups-client package) to print."))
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
    if !settings.media_type.is_empty() {
        opt(format!("media-type={}", settings.media_type));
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
        let s = PrintSettings { printer: String::new(), media_type: String::new(), quality: Quality::Normal };
        let a = lp_args(Path::new("/x.pdf"), &s, "A4", "T", 0).join(" ");
        assert!(!a.contains("-d ") && !a.contains("media-type") && a.contains("-n 1"));
    }

    #[test]
    fn parses_lpstat_and_lp() {
        assert_eq!(parse_default("system default destination: EPSON_ET_8550\n"), Some("EPSON_ET_8550".into()));
        assert_eq!(parse_default("no system default destination\n"), None);
        assert_eq!(parse_job_id("request id is EPSON_ET_8550-12 (1 file(s))\n"), Some("EPSON_ET_8550-12".into()));
    }
}
