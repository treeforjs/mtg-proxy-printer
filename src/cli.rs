//! The command line: everything the app does, scriptable and testable without a window.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::cutter::{self, CutJob, DryRunTransport, Progress, UsbTransport};
use crate::export::{CardList, ListFormat};
use crate::layout::{LayoutSettings, compute_layout, paper_size};
use crate::pdf::Sides;
use crate::project::{self, Project, SheetsOptions};
use crate::settings::Settings;
use crate::{cutpaths, pdf, printing, scryfall};

pub const USAGE: &str = "\
MTG Proxy Printer: print card proxies and cut them out on a Silhouette Cameo.

Usage:
  mtg-proxy-printer [PROJECT.mtgproxy]       Open the app
  mtg-proxy-printer devices                  List cutters and printers
  mtg-proxy-printer import LIST|LINK OUT.mtgproxy [--skip-basics]
                                             Look up a deck list or CSV card list file, or a deck
                                             link (Moxfield, Archidekt, MTGGoldfish, Deckstats,
                                             TappedOut, AetherHub, Scryfall, Cube Cobra), and
                                             save a project
  mtg-proxy-printer add-tokens PROJECT       Add the tokens and emblems the cards make
  mtg-proxy-printer export-list PROJECT [OUT] [--format printings|names|cubecobra|csv]
                                             Write the cards as a list for a deck site:
                                             printings for Moxfield, Archidekt and AetherHub,
                                             names for MTGGoldfish, TappedOut and Deckstats.
                                             Without OUT the list is printed
  mtg-proxy-printer pdf PROJECT OUT.pdf [--fronts]
                                             Write the print sheets, each followed by its
                                             back when card backs are on in the app
  mtg-proxy-printer print PROJECT [--backs] [--sheet N]
                                             Print the fronts at 100%, or with --backs the
                                             backs, after turning the printed sheets over
  mtg-proxy-printer color-test PROJECT OUT.pdf [--card N]
                                             Write one sheet of a card at different
                                             brightness and saturation, to pick a colour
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
                | "add-tokens"
                | "export-list"
                | "pdf"
                | "print"
                | "color-test"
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
            a.unknown_flags(&["--skip-basics"])?;
            let opts = crate::import::GatherOptions { skip_basics: a.flag("--skip-basics") };
            import(a.arg(0, "the deck list or link")?, Path::new(a.arg(1, "the project file to write")?), opts)
        }
        "add-tokens" => {
            let a = Args::parse(&rest, &[]);
            add_tokens(Path::new(a.arg(0, "the project")?))
        }
        "export-list" => {
            let a = Args::parse(&rest, &["--format"]);
            a.unknown_flags(&[])?;
            let p = Project::load(Path::new(a.arg(0, "the project")?)).map_err(|e| e.to_string())?;
            let out = a.positional.get(1).map(PathBuf::from);
            let format = match a.value("--format") {
                Some(f) => ListFormat::from_key(f).ok_or_else(|| format!("--format takes printings, names, cubecobra or csv, not {f}."))?,
                None if out.as_ref().and_then(|o| o.extension()).is_some_and(|e| e.eq_ignore_ascii_case("csv")) => ListFormat::Csv,
                None => Settings::load().list_format,
            };
            export_list(&p, format, out.as_deref())
        }
        "pdf" => {
            let a = Args::parse(&rest, &[]);
            a.unknown_flags(&["--fronts"])?;
            let p = Project::load(Path::new(a.arg(0, "the project")?)).map_err(|e| e.to_string())?;
            let out = PathBuf::from(a.arg(1, "the PDF to write")?);
            let sides = if a.flag("--fronts") { Sides::Fronts } else { Sides::Both };
            let opts = Settings::load().print.sheets_options(sides, None)?;
            write_pdf(&p, &title_of(Path::new(a.arg(0, "")?)), &opts, &out)
        }
        "print" => {
            let a = Args::parse(&rest, &["--sheet"]);
            a.unknown_flags(&["--backs"])?;
            let path = Path::new(a.arg(0, "the project")?);
            let p = Project::load(path).map_err(|e| e.to_string())?;
            let sheet = match a.value("--sheet") {
                Some(n) => Some(sheet_number(n)?),
                None => None,
            };
            let sides = if a.flag("--backs") { Sides::Backs } else { Sides::Fronts };
            print(&p, &title_of(path), sides, sheet)
        }
        "color-test" => {
            let a = Args::parse(&rest, &["--card"]);
            let path = Path::new(a.arg(0, "the project")?);
            let p = Project::load(path).map_err(|e| e.to_string())?;
            let out = PathBuf::from(a.arg(1, "the PDF to write")?);
            let card = match a.value("--card") {
                Some(n) => n.parse::<usize>().ok().filter(|n| *n >= 1).ok_or_else(|| "--card takes a number, like --card 3".to_owned())? - 1,
                None => 0,
            };
            let color = Settings::load().print.color;
            let bytes = p.color_test_pdf(card, color, |_, _| {}).map_err(|e| e.to_string())?;
            std::fs::write(&out, bytes).map_err(|e| format!("Couldn't write {}: {e}", out.display()))?;
            println!("Wrote {}. Print it at 100%, pick the card that looks best, and set those numbers in the app's Print panel.", out.display());
            Ok(())
        }
        "cut" => {
            let a = Args::parse(&rest, &["--sheet", "--svg"]);
            a.unknown_flags(&["--dry-run"])?;
            let p = Project::load(Path::new(a.arg(0, "the project")?)).map_err(|e| e.to_string())?;
            let sheet = sheet_number(a.value("--sheet").unwrap_or("1"))?;
            let settings = Settings::load();
            let job = p.cut_job(sheet, &settings.cut).map_err(|e| e.to_string())?;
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

fn import(source: &str, out: &Path, opts: crate::import::GatherOptions) -> Result<(), String> {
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
    let got = crate::import::gather(&text, opts, &mut client, &mut progress, &|| false).map_err(|e| e.to_string())?;
    for (n, line) in &got.skipped {
        eprintln!("Skipped line {n}: {line}");
    }
    for name in &got.missing {
        eprintln!("Not found on Scryfall: {name}");
    }
    if got.basics_skipped > 0 {
        eprintln!("Left out {} basic lands.", got.basics_skipped);
    }
    let project = Project { cards: got.entries, ..Project::default() };
    project.save(out).map_err(|e| e.to_string())?;
    let from = got.title.map(|t| format!(" from {t}")).unwrap_or_default();
    println!("Saved {} cards{from} to {}", project.total_cards(), out.display());
    Ok(())
}

/// Add the tokens a project's cards make, one of each, and save it.
fn add_tokens(path: &Path) -> Result<(), String> {
    let mut p = Project::load(path).map_err(|e| e.to_string())?;
    let mut client = scryfall::Client::new();
    let mut progress = |line: String, _: Option<f32>| eprintln!("{line}");
    let tokens = crate::import::gather_tokens(&p.cards, &mut client, &mut progress, &|| false).map_err(|e| e.to_string())?;
    if tokens.is_empty() {
        println!("No tokens to add: the cards make none, or the project has them already.");
        return Ok(());
    }
    let names: Vec<String> = tokens.iter().map(|t| t.name.clone()).collect();
    p.cards.extend(tokens);
    p.save(path).map_err(|e| e.to_string())?;
    println!("Added {} to {}: {}", plural(names.len(), "token"), path.display(), names.join(", "));
    Ok(())
}

fn plural(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

fn export_list(p: &Project, format: ListFormat, out: Option<&Path>) -> Result<(), String> {
    let list = CardList::of(&p.cards);
    if list.total() == 0 {
        return Err("The project has no cards from Scryfall to list.".into());
    }
    let text = list.render(format);
    match out {
        Some(out) => {
            std::fs::write(out, text).map_err(|e| format!("Couldn't write {}: {e}", out.display()))?;
            println!("Wrote {} to {} ({}).", plural(list.total() as usize, "card"), out.display(), format.label());
        }
        None => print!("{text}"),
    }
    if let Some(l) = list.left_out() {
        eprintln!("{l}");
    }
    Ok(())
}

/// Sheet numbers count from 1 on the command line and from 0 inside.
fn sheet_number(s: &str) -> Result<usize, String> {
    s.parse::<usize>().ok().filter(|n| *n >= 1).map(|n| n - 1).ok_or_else(|| "--sheet takes a number, like --sheet 2".to_owned())
}

fn write_pdf(p: &Project, title: &str, opts: &SheetsOptions, out: &Path) -> Result<(), String> {
    let bytes = p.sheets_pdf(title, opts, |_, _| {}).map_err(|e| e.to_string())?;
    std::fs::write(out, bytes).map_err(|e| format!("Couldn't write {}: {e}", out.display()))?;
    let l = p.layout().map_err(|e| e.to_string())?;
    let sheets = match opts.sheet {
        Some(s) => format!("sheet {}", s + 1),
        None => plural(l.sheets_needed(p.total_cards()), "sheet"),
    };
    let what = match opts.sides {
        Sides::Fronts => format!("{sheets},"),
        Sides::Backs => format!("the back of {sheets},"),
        Sides::Both => format!("{sheets}, each followed by its back;"),
    };
    println!(
        "Wrote {} ({what} {} per sheet, {} {}). Print it at 100% (actual size).",
        out.display(),
        l.per_page(),
        l.paper.cups_media,
        l.orientation_label()
    );
    for w in &l.warnings {
        eprintln!("Note: {w}");
    }
    Ok(())
}

fn print(p: &Project, title: &str, sides: Sides, sheet: Option<usize>) -> Result<(), String> {
    let settings = Settings::load();
    let opts = settings.print.sheets_options(sides, sheet)?;
    let dir = std::env::temp_dir().join(format!("mtg-proxy-printer-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join("sheets.pdf");
    write_pdf(p, title, &opts, &out)?;
    let l = p.layout().map_err(|e| e.to_string())?;
    let job = printing::print_pdf(&out, &settings.print, l.paper.cups_media, title, 1).map_err(|e| e.to_string())?;
    println!("Sent to the printer as job {job}.");
    if opts.sides == Sides::Fronts && settings.print.backs.enabled {
        let turn = match settings.print.backs.flip {
            pdf::Flip::SideToSide => "side to side",
            pdf::Flip::TopToBottom => "top to bottom",
        };
        let again = match sheet {
            Some(s) => format!(" --sheet {}", s + 1),
            None => String::new(),
        };
        println!("When it's dry, turn the paper over {turn}, load it again, and run: print PROJECT --backs{again}");
    }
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
