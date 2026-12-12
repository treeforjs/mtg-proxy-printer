//! The command line: everything the app does, scriptable and testable without a window.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::cutter::{self, CutJob, DryRunTransport, Progress, UsbTransport};
use crate::layout::{LayoutSettings, compute_layout, paper_size};
use crate::project::{self, Project};
use crate::settings::Settings;
use crate::{cutpaths, pdf, printing, scryfall};

pub const USAGE: &str = "\
MTG Proxy Printer: print card proxies and cut them out on a Silhouette Cameo.

Usage:
  mtg-proxy-printer [PROJECT.mtgproxy]       Open the app
  mtg-proxy-printer devices                  List cutters and printers
  mtg-proxy-printer import LIST|LINK OUT.mtgproxy
                                             Look up a deck list or CSV card list file, or a deck
                                             link (Moxfield, Archidekt, MTGGoldfish, Deckstats,
                                             TappedOut, AetherHub, Scryfall, Cube Cobra), and
                                             save a project
  mtg-proxy-printer pdf PROJECT OUT.pdf      Write the print sheets
  mtg-proxy-printer print PROJECT            Print the sheets at 100%
  mtg-proxy-printer cut PROJECT --sheet N [--dry-run] [--svg OUT.svg]
                                             Cut one printed sheet (sheets count from 1)
  mtg-proxy-printer test-cut [--card mtg|poker|japanese] [--dry-run]
                                             Cut one card outline on blank paper, to try the
                                             cutter and blade before anything is printed
  mtg-proxy-printer calibration-pdf OUT.pdf [--paper letter|a4|legal]
  mtg-proxy-printer cut-calibration [--paper letter|a4|legal] [--dry-run]
  mtg-proxy-printer calibrate [--paper letter|a4|legal] X,Y X,Y X,Y X,Y X,Y
                                             Enter where the slits crossed the rulers at
                                             targets 1 to 5 (right and down are positive)
  mtg-proxy-printer calibrate --reset        Forget the calibration
  mtg-proxy-printer --help | --version

Blade, printer and calibration settings are shared with the app.";

/// True if the arguments ask for the command line rather than the app.
pub fn is_command(args: &[String]) -> bool {
    matches!(
        args.first().map(String::as_str),
        Some(
            "devices"
                | "import"
                | "pdf"
                | "print"
                | "cut"
                | "test-cut"
                | "calibration-pdf"
                | "cut-calibration"
                | "calibrate"
                | "--help"
                | "-h"
                | "help"
                | "--version"
                | "-V"
        )
    )
}

struct Args {
    positional: Vec<String>,
    flags: Vec<String>,
    values: Vec<(String, String)>,
}

impl Args {
    fn parse(args: &[String], with_value: &[&str]) -> Self {
        let mut a = Args { positional: Vec::new(), flags: Vec::new(), values: Vec::new() };
        let mut it = args.iter();
        while let Some(s) = it.next() {
            if with_value.contains(&s.as_str()) {
                a.values.push((s.clone(), it.next().cloned().unwrap_or_default()));
            } else if s.starts_with("--") {
                a.flags.push(s.clone());
            } else {
                a.positional.push(s.clone());
            }
        }
        a
    }

    fn flag(&self, f: &str) -> bool {
        self.flags.iter().any(|x| x == f)
    }

    fn value(&self, k: &str) -> Option<&str> {
        self.values.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

    fn arg(&self, i: usize, what: &str) -> Result<&str, String> {
        self.positional.get(i).map(String::as_str).ok_or_else(|| format!("Missing {what}.\n\n{USAGE}"))
    }

    fn unknown_flags(&self, known: &[&str]) -> Result<(), String> {
        match self.flags.iter().find(|f| !known.contains(&f.as_str())) {
            Some(f) => Err(format!("Unknown option {f}.\n\n{USAGE}")),
            None => Ok(()),
        }
    }
}

/// Run a command. Returns the process exit code.
pub fn run(args: &[String]) -> i32 {
    match dispatch(args) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

fn dispatch(args: &[String]) -> Result<(), String> {
    let (cmd, rest) = args.split_first().ok_or_else(|| USAGE.to_owned())?;
    let rest = rest.to_vec();
    match cmd.as_str() {
        "--help" | "-h" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        "--version" | "-V" => {
            println!("mtg-proxy-printer {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "devices" => devices(),
        "import" => {
            let a = Args::parse(&rest, &[]);
            import(a.arg(0, "the deck list or link")?, Path::new(a.arg(1, "the project file to write")?))
        }
        "pdf" => {
            let a = Args::parse(&rest, &[]);
            let p = Project::load(Path::new(a.arg(0, "the project")?)).map_err(|e| e.to_string())?;
            let out = PathBuf::from(a.arg(1, "the PDF to write")?);
            write_pdf(&p, &title_of(Path::new(a.arg(0, "")?)), &out)
        }
        "print" => {
            let a = Args::parse(&rest, &[]);
            let path = Path::new(a.arg(0, "the project")?);
            let p = Project::load(path).map_err(|e| e.to_string())?;
            print(&p, &title_of(path))
        }
        "cut" => {
            let a = Args::parse(&rest, &["--sheet", "--svg"]);
            a.unknown_flags(&["--dry-run"])?;
            let p = Project::load(Path::new(a.arg(0, "the project")?)).map_err(|e| e.to_string())?;
            let sheet: usize = a.value("--sheet").unwrap_or("1").parse().map_err(|_| "--sheet takes a number, like --sheet 2".to_owned())?;
            let settings = Settings::load();
            let job = p.cut_job(sheet.saturating_sub(1), &settings.cut).map_err(|e| e.to_string())?;
            if let Some(svg) = a.value("--svg") {
                let l = p.layout().map_err(|e| e.to_string())?;
                std::fs::write(svg, cutpaths::paths_to_svg(&job.paths, l.width, l.height, Some(&l.marks))).map_err(|e| e.to_string())?;
                println!("Wrote {svg}");
            }
            cut(&job, a.flag("--dry-run"))
        }
        "test-cut" => {
            let a = Args::parse(&rest, &["--card"]);
            a.unknown_flags(&["--dry-run"])?;
            let card = a.value("--card").unwrap_or("mtg");
            if crate::layout::card_size(card).is_none() {
                return Err(format!("Unknown card size {card}. Use mtg, poker or japanese."));
            }
            let layout = compute_layout(&LayoutSettings { card: card.into(), ..Default::default() }).map_err(|e| e.to_string())?;
            let job = project::test_cut_job(&layout, &Settings::load().cut);
            eprintln!(
                "Test cut: one {:.1} × {:.1} mm card, {:.0} mm in from the top-left corner of the paper.",
                layout.card.width,
                layout.card.height,
                cutpaths::TEST_CUT_INSET_MM
            );
            cut(&job, a.flag("--dry-run"))
        }
        "calibration-pdf" => {
            let a = Args::parse(&rest, &["--paper"]);
            let layout = compute_layout(&calibration_layout(a.value("--paper"))?).map_err(|e| e.to_string())?;
            let out = a.arg(0, "the PDF to write")?;
            std::fs::write(out, pdf::calibration_pdf(&layout, LayoutSettings::default().printer_margin_mm)).map_err(|e| e.to_string())?;
            println!("Wrote {out}. Print it at 100% (actual size).");
            Ok(())
        }
        "cut-calibration" => {
            let a = Args::parse(&rest, &["--paper"]);
            a.unknown_flags(&["--dry-run"])?;
            let layout = compute_layout(&calibration_layout(a.value("--paper"))?).map_err(|e| e.to_string())?;
            cut(&project::calibration_job(&layout, &Settings::load().cut), a.flag("--dry-run"))
        }
        "calibrate" => {
            let a = Args::parse(&rest, &["--paper"]);
            a.unknown_flags(&["--reset"])?;
            let layout = compute_layout(&calibration_layout(a.value("--paper"))?).map_err(|e| e.to_string())?;
            calibrate(&layout, &a.positional, a.flag("--reset"))
        }
        other => Err(format!("Unknown command {other}.\n\n{USAGE}")),
    }
}

fn calibration_layout(paper: Option<&str>) -> Result<LayoutSettings, String> {
    let paper = paper.unwrap_or("letter");
    if paper_size(paper).is_none() {
        return Err(format!("Unknown paper {paper}. Use letter, a4 or legal."));
    }
    Ok(LayoutSettings { paper: paper.into(), ..Default::default() })
}

/// Fold a calibration sheet's readings into the saved calibration.
fn calibrate(layout: &crate::layout::PageLayout, readings: &[String], reset: bool) -> Result<(), String> {
    let mut settings = Settings::load();
    let correction = if reset {
        cutpaths::Correction::default()
    } else {
        let pair = |s: &String| -> Result<(f64, f64), String> {
            let bad = || format!("Readings look like 0.5,-0.25 (X then Y). Couldn't read {s}.");
            let (x, y) = s.split_once(',').ok_or_else(bad)?;
            Ok((x.trim().parse().map_err(|_| bad())?, y.trim().parse().map_err(|_| bad())?))
        };
        if readings.len() != crate::calibration::TARGET_NAMES.len() {
            return Err(format!("Give a reading for each of the 5 targets, in the order they're numbered.\n\n{USAGE}"));
        }
        let readings = readings.iter().map(pair).collect::<Result<Vec<_>, _>>()?;
        let fit = crate::calibration::fit_readings(layout, &settings.cut.correction(), &readings)?;
        println!("The targets agree to within {:.2} mm after correcting.", fit.leftover_mm);
        fit.correction
    };
    settings.cut.set_correction(&correction);
    settings.save().map_err(|e| format!("Couldn't save settings: {e}"))?;
    println!("Calibration: {}.", crate::calibration::describe(&correction));
    Ok(())
}

fn title_of(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Card proxies".into())
}

fn devices() -> Result<(), String> {
    match cutter::find_cutters() {
        Ok(found) if found.is_empty() => println!("Cutters: none found"),
        Ok(found) => {
            println!("Cutters:");
            for c in found {
                println!("  {}", c.label());
            }
        }
        Err(e) => println!("Cutters: {e}"),
    }
    match printing::list_printers() {
        Ok(p) if p.names.is_empty() => println!("Printers: none set up in CUPS"),
        Ok(p) => {
            println!("Printers:");
            for n in &p.names {
                println!("  {n}{}", if p.default.as_ref() == Some(n) { " (default)" } else { "" });
            }
        }
        Err(e) => println!("Printers: {e}"),
    }
    Ok(())
}

fn import(source: &str, out: &Path) -> Result<(), String> {
    let text = if crate::import::detect(source).is_some() || crate::import::looks_like_link(source) {
        source.to_owned()
    } else {
        crate::import::read_list_file(Path::new(source)).map_err(|e| e.to_string())?
    };
    let mut client = scryfall::Client::new();
    let mut last = String::new();
    let mut progress = |line: String, _: Option<f32>| {
        // Downloads report one line per card; the rest only when the step changes.
        if line != last {
            eprintln!("{line}");
            last = line;
        }
    };
    let got = crate::import::gather(&text, &mut client, &mut progress, &|| false).map_err(|e| e.to_string())?;
    for (n, line) in &got.skipped {
        eprintln!("Skipped line {n}: {line}");
    }
    for name in &got.missing {
        eprintln!("Not found on Scryfall: {name}");
    }
    let project = Project { cards: got.entries, ..Project::default() };
    project.save(out).map_err(|e| e.to_string())?;
    let from = got.title.map(|t| format!(" from {t}")).unwrap_or_default();
    println!("Saved {} cards{from} to {}", project.total_cards(), out.display());
    Ok(())
}

fn write_pdf(p: &Project, title: &str, out: &Path) -> Result<(), String> {
    let bytes = p.sheets_pdf(title, |_, _| {}).map_err(|e| e.to_string())?;
    std::fs::write(out, bytes).map_err(|e| format!("Couldn't write {}: {e}", out.display()))?;
    let l = p.layout().map_err(|e| e.to_string())?;
    println!(
        "Wrote {} ({} sheets, {} per sheet, {} {}). Print it at 100% (actual size).",
        out.display(),
        l.sheets_needed(p.total_cards()),
        l.per_page(),
        l.paper.cups_media,
        l.orientation_label()
    );
    for w in &l.warnings {
        eprintln!("Note: {w}");
    }
    Ok(())
}

fn print(p: &Project, title: &str) -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("mtg-proxy-printer-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join("sheets.pdf");
    write_pdf(p, title, &out)?;
    let settings = Settings::load();
    let l = p.layout().map_err(|e| e.to_string())?;
    let job = printing::print_pdf(&out, &settings.print, l.paper.cups_media, title, 1).map_err(|e| e.to_string())?;
    println!("Sent to the printer as job {job}.");
    Ok(())
}

fn cut(job: &CutJob, dry_run: bool) -> Result<(), String> {
    let cancel = AtomicBool::new(false);
    let blank = job.marks.is_none();
    let report = |p: Progress| match p {
        Progress::Connected(i) => {
            eprintln!("Connected to {} ({}), firmware {}. {}", i.model, i.connection, i.firmware, i.tools);
        }
        Progress::LoadMedia if blank => {
            eprintln!("Load the mat with blank paper or card stock in the top-left corner (nothing needs to be printed).")
        }
        Progress::LoadMedia => eprintln!("Load the mat with the printed sheet (top-left corner first)."),
        Progress::Registering => eprintln!("Reading the registration marks..."),
        Progress::Cutting(done, total) => eprintln!("Cutting {}%", (done * 100).checked_div(total).unwrap_or(100)),
        Progress::Finished => eprintln!("Done. Unload the mat."),
    };
    let result = if dry_run {
        let mut t = DryRunTransport::new();
        // Run against a recorder so we can say how much would be sent.
        let r = cutter::run_job(&mut t, job, &cancel, report);
        eprintln!("Dry run: {} bytes of commands would be sent.", t.sent.len());
        r
    } else {
        let t = UsbTransport::open_first().map_err(|e| e.to_string())?;
        cutter::run_job(t, job, &cancel, report)
    };
    result.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    #[test]
    fn commands_are_recognised() {
        assert!(is_command(&s(&["pdf", "a", "b"])));
        assert!(!is_command(&s(&["deck.mtgproxy"])));
        assert!(!is_command(&[]));
    }

    #[test]
    fn options_are_parsed() {
        let a = Args::parse(&s(&["p.mtgproxy", "--sheet", "2", "--dry-run"]), &["--sheet"]);
        assert_eq!(a.positional, ["p.mtgproxy"]);
        assert_eq!(a.value("--sheet"), Some("2"));
        assert!(a.flag("--dry-run"));
        assert!(a.unknown_flags(&["--dry-run"]).is_ok());
        assert!(a.unknown_flags(&[]).is_err());
    }

    #[test]
    fn dry_run_calibration_cut_succeeds() {
        assert_eq!(run(&s(&["cut-calibration", "--paper", "a4", "--dry-run"])), 0);
        assert_eq!(run(&s(&["cut-calibration", "--paper", "tabloid"])), 1);
    }

    #[test]
    fn dry_run_test_cut_succeeds() {
        assert!(is_command(&s(&["test-cut"])));
        assert_eq!(run(&s(&["test-cut", "--dry-run"])), 0);
        assert_eq!(run(&s(&["test-cut", "--card", "poker", "--dry-run"])), 0);
        assert_eq!(run(&s(&["test-cut", "--card", "tarot", "--dry-run"])), 1);
        assert_eq!(run(&s(&["test-cut", "--dry-run", "--force"])), 1);
    }

    #[test]
    fn calibrate_checks_its_readings() {
        // Each of these stops before the settings are touched.
        assert_eq!(run(&s(&["calibrate", "0.5,0"])), 1);
        assert_eq!(run(&s(&["calibrate", "a,b", "0,0", "0,0", "0,0", "0,0"])), 1);
        assert_eq!(run(&s(&["calibrate", "-4,0", "4,0", "0,0", "-4,0", "4,0"])), 1, "too far apart to be printer error");
        assert_eq!(run(&s(&["calibrate", "--paper", "tabloid", "--reset"])), 1);
    }
}
