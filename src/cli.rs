//! The command line: everything the app does, scriptable and testable without a window.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::collection::Collection;
use crate::cutter::{self, CutJob, DryRunTransport, Progress};
use crate::export::{CardList, ListFormat};
use crate::layout::{LayoutSettings, compute_layout, paper_size};
use crate::pdf::Sides;
use crate::project::{self, Project, SheetsOptions};
use crate::settings::Settings;
use crate::texture::{self, Foil, Method, Texture};
use crate::{cutpaths, pdf, printing, scryfall};

pub const USAGE: &str = "\
MagicCraft: print card proxies and cut them out on a Silhouette Cameo.

Usage:
  magiccraft [PROJECT.mtgproxy ...]   Open the app, with these projects
  magiccraft devices                  List cutters, on USB and Bluetooth, and printers, with
                                      each printer's paper types, ink levels and problems
  magiccraft import LIST|LINK OUT.mtgproxy [--skip-basics] [--skip-owned]
                    [--prefer oldest|newest] [--regular-frame]
                                      Look up a deck list or CSV card list file, or a deck
                                      link (Moxfield, Archidekt, MTGGoldfish, Deckstats,
                                      TappedOut, AetherHub, Scryfall, Cube Cobra), and
                                      save a project. --skip-owned leaves out the cards
                                      in your collection. --prefer and --regular-frame
                                      pick the printing of cards the list doesn't say
  magiccraft update PROJECT [--new OUT.mtgproxy] [--check]
                                      Look at the deck or list file a project was
                                      imported from again, list the cards added and cut,
                                      and bring the project up to date. --new saves the
                                      new cards as a project of their own, to print on
                                      their own; --check only lists the changes
  magiccraft make-card PROJECT --name NAME [--cost COST] [--type TYPE] [--text TEXT]
                    [--flavor TEXT] [--pt P/T] [--art IMAGE] [--copies N]
                                      Draw a playtest card (a mana cost like {2}{U}{U}
                                      or 2UU, rules text with symbols like {T}, \n
                                      between paragraphs) and add it to the project,
                                      which is made if it doesn't exist
  magiccraft low-ink PROJECT OUT.mtgproxy
                                      Save a copy of the project with each card as its
                                      text, black on white (from Scryfall), to playtest
                                      for a fraction of the ink
  magiccraft collection [FILE] [--forget]
                                      Import your collection from a collection app's CSV
                                      export or a card list, show it, or forget it
  magiccraft add-tokens PROJECT       Add the tokens and emblems the cards make
  magiccraft offline [SET|CUBE_LINK|PROJECT] [--no-tokens] [--remove NAME]
                                      Download a set (by its code, like mh3), a Cube
                                      Cobra cube or a project's cards, with their images
                                      and the tokens they make, to add and print them
                                      with no internet. Again, it brings the download up
                                      to date. Without one, list what's downloaded;
                                      --remove takes one away
  magiccraft export-list PROJECT [OUT] [--format printings|names|cubecobra|csv]
                                      Write the cards as a list for a deck site:
                                      printings for Moxfield, Archidekt and AetherHub,
                                      names for MTGGoldfish, TappedOut and Deckstats.
                                      Without OUT the list is printed
  magiccraft pdf PROJECT OUT.pdf [--fronts] [--sheets N|N-M]
                                      Write the print sheets, each followed by its
                                      back when card backs are on in the app
  magiccraft pdf DESIGN.mcdesign OUT.pdf [--page N]
                                      Write a design's printed shapes on a page the size
                                      of its material, with registration marks round them:
                                      every page of one printed on several, or page N
  magiccraft print PROJECT [--backs] [--sheets N|N-M]
                                      Print the fronts at 100%, or with --backs the
                                      backs, after turning the printed sheets over.
                                      --sheets 9-15 prints sheets 9 to 15 only
  magiccraft print DESIGN.mcdesign [--page N]
                                      Print a design's printed shapes, to cut out after:
                                      every page in one go, or page N (pages count from 1)
  magiccraft export DESIGN.mcdesign OUT.svg|.dxf|.pdf|.png [--dpi N]
                                      Export a design for other programs, as the
                                      extension says: an SVG of its shapes in their
                                      colours, a DXF of its outlines with a layer for
                                      each colour, a PDF page or a PNG picture the size
                                      of its material. --dpi sets the PNG's pixels to
                                      the inch (300 unless it says)
  magiccraft color-test PROJECT OUT.pdf [--card N]
                                      Write one sheet of a card at different
                                      brightness and saturation, to pick a colour
  magiccraft papers [NAME] [--type [TYPE]]
                                      List your papers, or put the one named in the printer.
                                      --type lists the paper types the printer offers;
                                      --type TYPE sets the type of the paper in the printer
                                      (default for the printer's own default)
  magiccraft color-chart PROJECT OUT.pdf|--print [--cards 1,3,5]
                                      Make a colour chart for the paper in the printer,
                                      with proxies of the cards you own a real copy of
                                      (numbered as in the project)
  magiccraft calibrate-lamp [BLANK_SCAN] [--device NAME] [--dry-run]
                                      Calibrate the scanner's lamp for the paper in the
                                      printer, from a scan of a blank sheet of it over the
                                      whole glass (scanned now when no scan is given)
  magiccraft scan OUT.png [--device NAME]
                                      Scan the glass at 300 dpi, the same way every time
  magiccraft measure-color CHART_SCAN [CARDS_SCAN] [--dry-run] [--even-any]
                                      Measure the paper's colour from a scan of the chart,
                                      and of real cards beside the chart's reference card
                                      (cut out), and save it for the paper. The lamp's light
                                      is evened out by its calibration, or without one when it
                                      varies up to 8% over the glass, or by any amount with
                                      --even-any
  magiccraft cut PROJECT --sheet N [--dry-run] [--pause] [--svg OUT.svg]
                    [--material NAME]
                                      Cut one printed sheet (sheets count from 1).
                                      --pause waits after the marks are read, to peel
                                      off a sticky note over the card beside a mark
  magiccraft cut DESIGN.mcdesign [--tile N] [--dry-run] [--pause] [--svg OUT.svg]
                    [--material NAME]
                                      Cut a design, from the mat's top-left corner (or
                                      the roll's), or where it printed when it has
                                      printed shapes; one cut in tiles a tile at a time
                                      (the first with something on it, unless --tile
                                      says). It says first what goes in each tool holder.
                                      --pause waits after the marks are read, as for a
                                      sheet, when the design printed
  magiccraft cut DESIGN.mcdesign --page N [--dry-run] [--pause] [--svg OUT.svg]
                    [--material NAME]
                                      Cut one printed page of a design printed over
                                      several, where it printed (pages count from 1;
                                      without --page, page 1)
  magiccraft cut DESIGN.mcdesign --mat N [--dry-run] [--svg OUT.svg] [--material NAME]
                                      Cut one mat of a design cut on a mat for each
                                      colour, laid out as the Cut step shows them (mats
                                      count from 1, and so do rolls when it's cut from
                                      the roll)
  magiccraft cut DRAWING.svg|.dxf|.pdf|.ai|.eps [--page N] [--dry-run]
                    [--svg OUT.svg] [--material NAME]
                                      Cut a drawing's outlines: an SVG, PDF, Illustrator
                                      or EPS file where its page puts them (in the middle
                                      when they're off the mat), a DXF in the middle of
                                      the mat. --page chooses a PDF's page (from 1;
                                      without it, page 1). EPS files, and text that isn't
                                      outlined, are read through Ghostscript
  magiccraft texture PROJECT --sheet N [--look gold|foil|off] [--foil FOIL]
                    [--cut-foil] [--test-press] [--dry-run] [--pause] [--svg OUT.svg]
                                      Press textured foil's grooves with the stylus,
                                      then cut without moving the mat. --look and --foil
                                      set the project's texture and save it: gleaming
                                      gold, textured foil, or none; and the foil (see
                                      foils). Foil card under a sticker is pressed from
                                      the mat's corner, and --cut-foil cuts its cards.
                                      --test-press presses a 30 mm square of the sheet's
                                      first card into a spare piece, to try the foil
  magiccraft foils                    List the foils, how each goes on, and the stylus
                                      and material each is pressed and cut with
  magiccraft test-cut [--card mtg|poker|japanese] [--dry-run] [--material NAME]
                    [--kiss]          Cut one card outline on blank paper, to try the
                                      cutter and blade before anything is printed.
                                      --kiss kiss-cuts a 25 mm square instead, with
                                      the material's kiss cut, to try it on a spare
                                      piece of sticker paper
  magiccraft materials                List the materials and how each is cut. A cut
                                      uses its design's material, or the paper's for
                                      cards, unless --material names another
  magiccraft calibration-pdf OUT.pdf [--paper letter|a4|legal] [--project PROJECT]
  magiccraft cut-calibration [--paper letter|a4|legal] [--project PROJECT]
                    [--dry-run]
  magiccraft calibrate [--paper letter|a4|legal] [--project PROJECT]
                    X,Y X,Y X,Y X,Y X,Y
                                      Enter where the slits crossed the rulers at
                                      targets 1 to 5 (right and down are positive).
                                      --project lays the sheet out on that project's
                                      page, with its paper, marks and margins, as the
                                      app does; give the same to all three
  magiccraft calibrate --reset        Forget the calibration
  magiccraft back-test-pdf OUT.pdf [--paper letter|a4|legal]
                                      The back alignment test: print page 1, turn the
                                      sheet over as for card backs, and print page 2
  magiccraft align-backs X,Y X,Y X,Y X,Y
                                      Enter where the crosses landed on grids 1 to 4
                                      (right and down are positive) to set the nudge
  magiccraft upgrade [--check] [--yes]
                                      Look for a new version, show what's new, and when
                                      you say yes (or with --yes), download and install it
                                      the way this copy was installed. --check only looks
  magiccraft --help | --version

Blade, printer and calibration settings are shared with the app.";

/// True if the arguments ask for the command line rather than the app.
pub fn is_command(args: &[String]) -> bool {
    matches!(
        args.first().map(String::as_str),
        Some(
            "devices"
                | "import"
                | "add-tokens"
                | "offline"
                | "update"
                | "make-card"
                | "low-ink"
                | "export-list"
                | "export"
                | "pdf"
                | "print"
                | "color-test"
                | "papers"
                | "calibrate-lamp"
                | "color-chart"
                | "scan"
                | "measure-color"
                | "cut"
                | "texture"
                | "test-cut"
                | "materials"
                | "foils"
                | "calibration-pdf"
                | "cut-calibration"
                | "calibrate"
                | "collection"
                | "back-test-pdf"
                | "align-backs"
                | "upgrade"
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
            println!("magiccraft {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "devices" => devices(),
        "import" => {
            let a = Args::parse(&rest, &["--prefer"]);
            a.unknown_flags(&["--skip-basics", "--skip-owned", "--regular-frame"])?;
            let owned = if a.flag("--skip-owned") {
                Some(Collection::load().ok_or("There's no collection to skip cards from. Import one with: magiccraft collection FILE")?)
            } else {
                None
            };
            let prefer = match a.value("--prefer") {
                None => scryfall::Prefer::Scryfall,
                Some("oldest") => scryfall::Prefer::Oldest,
                Some("newest") => scryfall::Prefer::Newest,
                Some(other) => return Err(format!("--prefer takes oldest or newest, not {other}.")),
            };
            let printing = scryfall::PrintingChoice { prefer, regular_frame: a.flag("--regular-frame") };
            let opts = crate::import::GatherOptions { skip_basics: a.flag("--skip-basics"), owned, printing };
            import(a.arg(0, "the deck list or link")?, Path::new(a.arg(1, "the project file to write")?), opts)
        }
        "update" => {
            let a = Args::parse(&rest, &["--new"]);
            a.unknown_flags(&["--check"])?;
            update(Path::new(a.arg(0, "the project")?), a.value("--new").map(Path::new), a.flag("--check"))
        }
        "upgrade" => {
            let a = Args::parse(&rest, &[]);
            a.unknown_flags(&["--check", "--yes", "-y"])?;
            upgrade(a.flag("--check"), a.flag("--yes") || a.flag("-y"))
        }
        "low-ink" => {
            let a = Args::parse(&rest, &[]);
            a.unknown_flags(&[])?;
            low_ink(Path::new(a.arg(0, "the project")?), Path::new(a.arg(1, "where to save the copy")?))
        }
        "make-card" => {
            let a = Args::parse(&rest, &["--name", "--cost", "--type", "--text", "--flavor", "--pt", "--art", "--copies"]);
            a.unknown_flags(&[])?;
            let text = |k: &str| a.value(k).unwrap_or_default().replace("\\n", "\n");
            let card = crate::playtest::PlaytestCard {
                name: a.value("--name").ok_or("Give the card a name with --name.")?.to_owned(),
                cost: text("--cost"),
                type_line: text("--type"),
                text: text("--text"),
                flavor: text("--flavor"),
                pt: text("--pt"),
                art: a.value("--art").map(PathBuf::from),
                low_ink: false,
            };
            let copies = match a.value("--copies") {
                Some(n) => n
                    .parse()
                    .ok()
                    .filter(|n| (1..=crate::deck::MAX_COPIES).contains(n))
                    .ok_or_else(|| format!("--copies takes 1 to {}, not {n}.", crate::deck::MAX_COPIES))?,
                None => 1,
            };
            make_card(Path::new(a.arg(0, "the project")?), &card, copies)
        }
        "add-tokens" => {
            let a = Args::parse(&rest, &[]);
            add_tokens(Path::new(a.arg(0, "the project")?))
        }
        "offline" => {
            let a = Args::parse(&rest, &["--remove"]);
            a.unknown_flags(&["--no-tokens"])?;
            offline(a.positional.first().map(String::as_str), !a.flag("--no-tokens"), a.value("--remove"))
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
        "export" => {
            let a = Args::parse(&rest, &["--dpi"]);
            a.unknown_flags(&[])?;
            export_design(Path::new(a.arg(0, "the design")?), Path::new(a.arg(1, "the file to write")?), a.value("--dpi"))
        }
        "pdf" => {
            let a = Args::parse(&rest, &["--sheet", "--sheets", "--page"]);
            a.unknown_flags(&["--fronts"])?;
            let p = Project::load(Path::new(a.arg(0, "the project")?)).map_err(|e| e.to_string())?;
            let out = PathBuf::from(a.arg(1, "the PDF to write")?);
            if p.is_design() {
                return design_pdf(&p, &title_of(Path::new(a.arg(0, "")?)), &out, a.value("--page")).map(|_| ());
            }
            if a.value("--page").is_some() {
                return Err("--page is for a design's pages. For a card project's sheets, use --sheets.".into());
            }
            let sides = if a.flag("--fronts") { Sides::Fronts } else { Sides::Both };
            let opts = Settings::load().print.sheets_options(sides, sheets_arg(&a)?, p.has_two_sided())?;
            write_pdf(&p, &title_of(Path::new(a.arg(0, "")?)), &opts, &out)
        }
        "print" => {
            let a = Args::parse(&rest, &["--sheet", "--sheets", "--page"]);
            a.unknown_flags(&["--backs"])?;
            let path = Path::new(a.arg(0, "the project")?);
            let p = Project::load(path).map_err(|e| e.to_string())?;
            if p.is_design() {
                return print_design(&p, &title_of(path), a.value("--page"));
            }
            if a.value("--page").is_some() {
                return Err("--page is for a design's pages. For a card project's sheets, use --sheets.".into());
            }
            let sides = if a.flag("--backs") { Sides::Backs } else { Sides::Fronts };
            print(&p, &title_of(path), sides, sheets_arg(&a)?)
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
            let color = Settings::load().print.paper.color;
            let bytes = p.color_test_pdf(card, color, |_, _| {}).map_err(|e| e.to_string())?;
            std::fs::write(&out, bytes).map_err(|e| format!("Couldn't write {}: {e}", out.display()))?;
            println!("Wrote {}. Print it at 100%, pick the card that looks best, and set those numbers in the app's Print panel.", out.display());
            Ok(())
        }
        "papers" => {
            let a = Args::parse(&rest, &["--type"]);
            a.unknown_flags(&[])?;
            papers(a.positional.first().map(String::as_str), a.value("--type"))
        }
        "color-chart" => {
            let a = Args::parse(&rest, &["--cards"]);
            a.unknown_flags(&["--print"])?;
            let path = Path::new(a.arg(0, "the project")?);
            let p = Project::load(path).map_err(|e| e.to_string())?;
            let entries = match a.value("--cards") {
                Some(list) => list
                    .split(',')
                    .map(|n| n.trim().parse::<usize>().ok().filter(|n| *n >= 1).map(|n| n - 1))
                    .collect::<Option<Vec<usize>>>()
                    .ok_or_else(|| "--cards takes card numbers, like --cards 1,3,5".to_owned())?,
                None => Vec::new(),
            };
            let out = a.positional.get(1).map(PathBuf::from);
            if out.is_none() && !a.flag("--print") {
                return Err(format!("Give a PDF to write, or --print.\n\n{USAGE}"));
            }
            color_chart(&p, &entries, out.as_deref())
        }
        "calibrate-lamp" => {
            let a = Args::parse(&rest, &["--device"]);
            a.unknown_flags(&["--dry-run"])?;
            calibrate_lamp(a.positional.first().map(Path::new), a.value("--device"), a.flag("--dry-run"))
        }
        "scan" => {
            let a = Args::parse(&rest, &["--device"]);
            a.unknown_flags(&[])?;
            scan(Path::new(a.arg(0, "the PNG to write")?), a.value("--device"))
        }
        "measure-color" => {
            let a = Args::parse(&rest, &[]);
            a.unknown_flags(&["--dry-run", "--even-any"])?;
            let chart = Path::new(a.arg(0, "the scan of the colour chart")?);
            measure_color(chart, a.positional.get(1).map(Path::new), a.flag("--dry-run"), a.flag("--even-any"))
        }
        "cut" => {
            let a = Args::parse(&rest, &["--sheet", "--svg", "--tile", "--material", "--mat", "--page"]);
            a.unknown_flags(&["--dry-run", "--pause"])?;
            let path = Path::new(a.arg(0, "the project")?);
            let drawing = crate::design::import::can_import(path);
            // A PDF's page is the page of the file; a design's is a page it prints on.
            let pdf = drawing && crate::design::import::is_pdf(path);
            let p = if drawing {
                let imported = if pdf {
                    let mut file = crate::design::pdf_import::Pdf::open(path)?;
                    let k = match a.value("--page") {
                        Some(n) => n.parse::<usize>().ok().filter(|k| (1..=file.pages()).contains(k)).ok_or_else(|| match file.pages() {
                            1 => format!("There's no page {n}: the file has one page."),
                            pages => format!("There's no page {n}: the file has pages 1 to {pages}."),
                        })?,
                        None => 1,
                    };
                    if file.pages() > 1 {
                        eprintln!("Page {k} of {}.", file.pages());
                    }
                    let mut imported = crate::design::import::pdf_page(&mut file, k, path)?;
                    // Pictures print, and there's no printing here: only the outlines are cut.
                    let pictures = imported.shapes.len();
                    imported.shapes.retain(|s| !matches!(s.kind, crate::design::Kind::Image(_)));
                    if imported.shapes.len() < pictures {
                        imported.notes.push("Its pictures were left out: this only cuts. Import it in the app to print them and cut.".into());
                    }
                    if imported.shapes.is_empty() {
                        return Err("There are no outlines on the page to cut.".into());
                    }
                    imported
                } else {
                    crate::design::import::file(path)?
                };
                for n in &imported.notes {
                    eprintln!("{n}");
                }
                let mut p = Project::new_design();
                if let Some(d) = &mut p.design {
                    d.import(imported.shapes, imported.keep_place);
                }
                p
            } else {
                Project::load(path).map_err(|e| e.to_string())?
            };
            let mut settings = Settings::load();
            // A design cut on a mat for each colour is cut a mat at a time; others as they are.
            let mut mat = None;
            let own = match &p.design {
                Some(d) if !drawing && crate::design::mats::split(d) => {
                    let plans = crate::design::mats::layout(d);
                    let k = mat_number(a.value("--mat").unwrap_or("1"), plans.len())?;
                    let own = crate::design::mats::mat_material(d, &plans, k);
                    mat = Some((plans, k));
                    own
                }
                Some(d) => d.cut_material.clone(),
                None => card_material(&p, &settings),
            };
            use_material(&mut settings, a.value("--material"), own.as_deref())?;
            if let Some(whole) = &p.design {
                if whole.tiling.on {
                    let tile = a.value("--tile").map(|v| v.parse().map_err(|_| format!("{v} isn't a tile number."))).transpose()?;
                    let (stages, said) = crate::design::tile::cli_job(whole, &settings.cut, tile)?;
                    if let Some(svg) = a.value("--svg") {
                        let paths: Vec<cutpaths::Path> = stages.iter().flat_map(|s| s.job.paths.iter().cloned()).collect();
                        std::fs::write(svg, cutpaths::paths_to_svg(&paths, whole.material.w, whole.material.h, None)).map_err(|e| e.to_string())?;
                        println!("Wrote {svg}");
                    }
                    eprintln!("{said}");
                    for put in cutter::tools::instructions(&stages) {
                        eprintln!("{put}");
                    }
                    return run_on_cutter(&stages, a.flag("--dry-run"), None, false);
                }
                if a.value("--tile").is_some() {
                    return Err("This design isn't cut in tiles. Turn on Cut in tiles under Mat first.".into());
                }
                if a.value("--mat").is_some() && mat.is_none() {
                    return Err("This design isn't cut on a mat for each colour. Turn that on in the Cut step first.".into());
                }
                // A design printed over several pages is cut a page at a time.
                let pages = crate::design::pages::count(whole);
                let on_page = if pages > 1 {
                    let k = page_number(a.value("--page").unwrap_or("1"), pages)?;
                    if !crate::design::pages::filled(whole).contains(&k) {
                        return Err(format!("There's nothing on page {} to cut.", k + 1));
                    }
                    crate::design::print::check_cut(whole, &p.layout)?;
                    eprintln!("Page {} of {pages}: put printed page {} on the mat.", k + 1, k + 1);
                    crate::design::pages::on_page(whole, k)
                } else {
                    if let Some(n) = a.value("--page").filter(|_| !pdf) {
                        page_number(n, pages)?;
                    }
                    None
                };
                let on_mat = match &mat {
                    Some((plans, k)) if !plans.is_empty() => {
                        let what = crate::design::mats::material_text(whole, plans, *k, &settings.materials);
                        let title = if whole.mat == cutter::gpgl::Mat::None { "Roll" } else { "Mat" };
                        eprintln!("{title} {} of {}: load the {what}.", k + 1, plans.len());
                        if crate::design::layering::on(whole) {
                            eprintln!("With marks to line up the layers: weed it leaving its marks, and match them when you stack the layers.");
                        }
                        crate::design::mats::on_mat(whole, plans, *k)
                    }
                    _ => None,
                };
                let design = on_page.as_ref().or(on_mat.as_ref()).unwrap_or(whole);
                let stages = crate::design::sticker::jobs(design, &p.layout, &settings.cut)?;
                let marks = stages.first().and_then(|s| s.job.marks);
                if let Some(svg) = a.value("--svg") {
                    // A printed design's cuts are drawn over its page, with the marks.
                    let (w, h) = if marks.is_some() { (design.material.w, design.material.h) } else { design.mat_size() };
                    let paths: Vec<cutpaths::Path> = stages.iter().flat_map(|s| s.job.paths.iter().cloned()).collect();
                    std::fs::write(svg, cutpaths::paths_to_svg(&paths, w, h, marks.as_ref())).map_err(|e| e.to_string())?;
                    println!("Wrote {svg}");
                }
                let what = crate::design::cut::describe(design);
                if let Some(st) = crate::design::sticker::active(design) {
                    let n = plural(crate::design::print::printed(design).count(), "sticker");
                    let k = settings.cut.kiss;
                    let n = match st.sheet {
                        crate::design::sticker::Sheet::Through => n,
                        _ => format!("{n} (depth {}, force {}, speed {})", k.depth, k.force, k.speed),
                    };
                    eprintln!(
                        "{}",
                        match st.sheet {
                            crate::design::sticker::Sheet::Kiss =>
                                format!("Kiss-cutting {n} round their borders, once the cutter has found the registration marks."),
                            crate::design::sticker::Sheet::Around => format!(
                                "Kiss-cutting {n} round their borders, once the cutter has found the registration marks; then finding them again and cutting the sheet out."
                            ),
                            crate::design::sticker::Sheet::Through =>
                                format!("Cutting {n} right out round their borders, once the cutter has found the registration marks."),
                        }
                    );
                } else if marks.is_some() {
                    eprintln!("{what} where they printed, once the cutter has found the registration marks.");
                } else if design.mat == cutter::gpgl::Mat::None {
                    let used = crate::design::length_text(crate::design::mats::roll_used(design), design.inches);
                    eprintln!("{what} from the roll, from its top-left corner, using {used} of it.");
                } else {
                    eprintln!("{what} on the {}, from its top-left corner.", design.mat.label());
                }
                if crate::design::mirror::cut_mirrored(design) {
                    eprintln!("Mirrored across the material, as the design is set to be.");
                }
                for put in cutter::tools::instructions(&stages) {
                    eprintln!("{put}");
                }
                return run_on_cutter(&stages, a.flag("--dry-run"), None, a.flag("--pause"));
            }
            let sheet = sheet_number(a.value("--sheet").unwrap_or("1"))?;
            let job = p.cut_job(sheet, &settings.cut).map_err(|e| e.to_string())?;
            if let Some(svg) = a.value("--svg") {
                let l = p.layout().map_err(|e| e.to_string())?;
                std::fs::write(svg, cutpaths::paths_to_svg(&job.paths, l.width, l.height, Some(&l.marks))).map_err(|e| e.to_string())?;
                println!("Wrote {svg}");
            }
            run_on_cutter(&one(&job), a.flag("--dry-run"), None, a.flag("--pause"))
        }
        "texture" => {
            let a = Args::parse(&rest, &["--sheet", "--svg", "--look", "--foil"]);
            a.unknown_flags(&["--dry-run", "--pause", "--cut-foil", "--test-press"])?;
            let path = Path::new(a.arg(0, "the project")?);
            let mut p = Project::load(path).map_err(|e| e.to_string())?;
            if p.is_design() {
                return Err("A design has no printed cards to texture.".into());
            }
            let foil = match a.value("--foil") {
                Some(name) => Some(Foil::from_name(name).ok_or_else(|| {
                    let names: Vec<&str> = Foil::ALL.iter().map(|f| f.name()).collect();
                    format!("Unknown foil {name}. Use one of {}.", names.join(", "))
                })?),
                None => None,
            };
            if let Some(look) = a.value("--look") {
                let current = p.texture.clone().unwrap_or_default();
                p.texture = match look {
                    "gold" => Some(current.with_look(Texture::gleaming_gold())),
                    "foil" => Some(current.with_look(Texture::textured_foil())),
                    "off" => None,
                    _ => return Err(format!("Unknown look {look}. Use gold, foil or off.")),
                };
            }
            if let Some(foil) = foil {
                p.texture = Some(Texture { foil, ..p.texture.clone().unwrap_or_default() });
            }
            if a.value("--look").is_some() || foil.is_some() {
                save_project(&p, path)?;
                if p.texture.is_none() {
                    println!("Textured foil is off for {}.", path.display());
                    return Ok(());
                }
            }
            let settings = Settings::load();
            let sheet = sheet_number(a.value("--sheet").unwrap_or("1"))?;
            let foil = p.texture.as_ref().map(|t| t.foil).unwrap_or_default();
            let l = p.layout().map_err(|e| e.to_string())?;
            if a.flag("--cut-foil") {
                let job = texture::foil_cards_job(&p, sheet, &settings.cut, &settings.materials)?;
                if let Some(svg) = a.value("--svg") {
                    std::fs::write(svg, cutpaths::paths_to_svg(&job.paths, l.width, l.height, None)).map_err(|e| e.to_string())?;
                    println!("Wrote {svg}");
                }
                eprintln!("Cutting sheet {}'s foil cards from the mat's top-left corner.", sheet + 1);
                return run_on_cutter(&one(&job), a.flag("--dry-run"), Some(Pressing::FoilCards), false);
            }
            let s = texture::stylus_for(foil, &settings.stylus, &settings.foil_stylus);
            if a.flag("--test-press") {
                let (job, name) = texture::test_press_job(&p, sheet, &settings.cut, &s)?;
                if let Some(svg) = a.value("--svg") {
                    std::fs::write(svg, cutpaths::paths_to_svg(&job.paths, l.width, l.height, None)).map_err(|e| e.to_string())?;
                    println!("Wrote {svg}");
                }
                eprintln!(
                    "Test press: a {:.0} mm square of {name}'s texture, {:.0} mm in from the top-left corner of a spare piece, with the stylus in \
                     tool holder {} at force {}, speed {}.",
                    texture::SWATCH_MM,
                    cutpaths::TEST_CUT_INSET_MM,
                    s.tool_holder,
                    s.force,
                    s.speed
                );
                let stylus = [cutter::Stage { job, doing: String::new(), tool: cutter::tools::ToolKind::Stylus }];
                return run_on_cutter(&stylus, a.flag("--dry-run"), Some(Pressing::Swatch(foil.method())), false);
            }
            let job = texture::sheet_job(&p, sheet, &settings.cut, &s)?;
            if let Some(svg) = a.value("--svg") {
                let marks = job.marks.as_ref();
                std::fs::write(svg, cutpaths::paths_to_svg(&job.paths, l.width, l.height, marks)).map_err(|e| e.to_string())?;
                println!("Wrote {svg}");
            }
            let (length, grooves) = texture::measure(&job.paths);
            eprintln!(
                "Pressing {grooves} grooves into {}, {:.1} m in all, with the stylus in tool holder {} at force {} (about {:.0} min).",
                foil.label().to_lowercase(),
                length / 1000.0,
                s.tool_holder,
                s.force,
                texture::minutes(length, grooves, s.speed, s.passes).ceil()
            );
            let stylus = [cutter::Stage { job, doing: String::new(), tool: cutter::tools::ToolKind::Stylus }];
            run_on_cutter(&stylus, a.flag("--dry-run"), Some(Pressing::Texture(sheet, foil.method())), a.flag("--pause"))
        }
        "foils" => {
            Args::parse(&rest, &[]).unknown_flags(&[])?;
            let settings = Settings::load();
            for m in texture::Method::ALL {
                println!("{}:", m.heading());
                for f in texture::Foil::ALL.into_iter().filter(|f| f.method() == m) {
                    let s = texture::stylus_for(f, &settings.stylus, &settings.foil_stylus);
                    let set = if settings.foil_stylus.iter().any(|t| t.foil == f) { ", as you set it" } else { "" };
                    let cut = crate::materials::find(&settings.materials, f.material()).map_or_else(String::new, |m| m.name);
                    println!(
                        "  {:<20}{}. Stylus force {}, speed {}, {} pass{}{set}; cut as {cut}.",
                        f.name(),
                        f.label(),
                        s.force,
                        s.speed,
                        s.passes,
                        if s.passes == 1 { "" } else { "es" }
                    );
                }
            }
            Ok(())
        }
        "materials" => {
            Args::parse(&rest, &[]).unknown_flags(&[])?;
            list_materials();
            Ok(())
        }
        "test-cut" => {
            let a = Args::parse(&rest, &["--card", "--material"]);
            a.unknown_flags(&["--dry-run", "--kiss"])?;
            let card = a.value("--card").unwrap_or("mtg");
            if crate::layout::card_size(card).is_none() {
                return Err(format!("Unknown card size {card}. Use mtg, poker or japanese."));
            }
            let layout = compute_layout(&LayoutSettings { card: card.into(), ..Default::default() }).map_err(|e| e.to_string())?;
            let mut settings = Settings::load();
            let own = settings.print.paper.material.clone();
            use_material(&mut settings, a.value("--material"), own.as_deref())?;
            if a.flag("--kiss") {
                let k = settings.cut.kiss;
                eprintln!(
                    "Test kiss cut: a {:.0} mm square, {:.0} mm in from the top-left corner of a spare piece, at depth {}, force {}, speed {}, {}. \
                     Peel it off: the backing under it should be whole.",
                    cutpaths::TEST_KISS_MM,
                    cutpaths::TEST_CUT_INSET_MM,
                    k.depth,
                    k.force,
                    k.speed,
                    if k.passes == 1 { "1 pass".to_owned() } else { format!("{} passes", k.passes) }
                );
                run_on_cutter(&[cutter::test_kiss_cut(&settings.cut)], a.flag("--dry-run"), None, false)?;
            } else {
                let job = project::test_cut_job(&layout, &settings.cut);
                eprintln!(
                    "Test cut: one {:.1} × {:.1} mm card, {:.0} mm in from the top-left corner of the paper.",
                    layout.card.width,
                    layout.card.height,
                    cutpaths::TEST_CUT_INSET_MM
                );
                // With the cutting tool the settings name, or whichever the cutter has in the holder.
                let stage = cutter::test_cut(job, &settings.cut);
                run_on_cutter_fitting(std::slice::from_ref(&stage), a.flag("--dry-run"), None, false, Some(&settings.cut))?;
            }
            if !a.flag("--dry-run") {
                // Ticks off the step in the app's setup checklist.
                let mut settings = Settings::load();
                settings.setup.test_cut = true;
                settings.setup.cutter_found = true;
                settings.save().map_err(|e| format!("Couldn't save settings: {e}"))?;
            }
            Ok(())
        }
        "calibration-pdf" => {
            let a = Args::parse(&rest, &["--paper", "--project"]);
            let settings = calibration_layout(a.value("--paper"), a.value("--project"))?;
            let layout = compute_layout(&settings).map_err(|e| e.to_string())?;
            let out = a.arg(0, "the PDF to write")?;
            std::fs::write(out, pdf::calibration_pdf(&layout, settings.printer_margin_mm)).map_err(|e| e.to_string())?;
            println!("Wrote {out}. Print it at 100% (actual size).");
            Ok(())
        }
        "cut-calibration" => {
            let a = Args::parse(&rest, &["--paper", "--project"]);
            a.unknown_flags(&["--dry-run"])?;
            let layout = compute_layout(&calibration_layout(a.value("--paper"), a.value("--project"))?).map_err(|e| e.to_string())?;
            cut(&project::calibration_job(&layout, &Settings::load().cut), a.flag("--dry-run"))
        }
        "calibrate" => {
            let a = Args::parse(&rest, &["--paper", "--project"]);
            a.unknown_flags(&["--reset"])?;
            let layout = compute_layout(&calibration_layout(a.value("--paper"), a.value("--project"))?).map_err(|e| e.to_string())?;
            calibrate(&layout, &a.positional, a.flag("--reset"))
        }
        "collection" => {
            let a = Args::parse(&rest, &[]);
            a.unknown_flags(&["--forget"])?;
            collection(a.positional.first().map(String::as_str), a.flag("--forget"))
        }
        "back-test-pdf" => {
            let a = Args::parse(&rest, &["--paper"]);
            let layout = compute_layout(&calibration_layout(a.value("--paper"), None)?).map_err(|e| e.to_string())?;
            let out = a.arg(0, "the PDF to write")?;
            let b = Settings::load().print.backs;
            let pdf =
                pdf::back_test_pdf(&layout, b.flip, (b.nudge_x_mm, b.nudge_y_mm), LayoutSettings::default().printer_margin_mm, pdf::Sides::Both);
            std::fs::write(out, pdf).map_err(|e| e.to_string())?;
            println!("Wrote {out}. Print page 1 at 100% (actual size), turn the sheet over as for card backs, and print page 2.");
            Ok(())
        }
        "align-backs" => {
            let a = Args::parse(&rest, &[]);
            align_backs(&a.positional)
        }
        other => Err(format!("Unknown command {other}.\n\n{USAGE}")),
    }
}

/// The page a calibration sheet is laid out on: `project`'s, with its paper, marks and
/// margins, as the app uses the open project's; or letter, with the usual marks. `paper`
/// changes the paper.
fn calibration_layout(paper: Option<&str>, project: Option<&str>) -> Result<LayoutSettings, String> {
    let mut layout = match project {
        Some(path) => Project::load(Path::new(path)).map_err(|e| e.to_string())?.layout,
        None => LayoutSettings::default(),
    };
    if let Some(paper) = paper {
        if paper_size(paper).is_none() {
            return Err(format!("Unknown paper {paper}. Use letter, a4 or legal."));
        }
        layout.paper = paper.into();
    }
    Ok(layout)
}

/// Import a collection from a file, forget it, or say what's in it.
fn collection(file: Option<&str>, forget: bool) -> Result<(), String> {
    if forget {
        Collection::remove()?;
        println!("Forgot your collection.");
        return Ok(());
    }
    let c = match file {
        Some(f) => {
            let text = crate::import::read_list_file(Path::new(f)).map_err(|e| e.to_string())?;
            let c = Collection::parse(&text)?;
            c.save()?;
            c
        }
        None => Collection::load().ok_or("There's no collection yet. Import one with: magiccraft collection FILE")?,
    };
    println!("Your collection: {}, {} different. import --skip-owned leaves them out.", plural(c.total() as usize, "card"), c.cards.len());
    Ok(())
}

/// Readings as "X,Y" pairs.
fn reading_pairs(readings: &[String]) -> Result<Vec<(f64, f64)>, String> {
    let pair = |s: &String| -> Result<(f64, f64), String> {
        let bad = || format!("Readings look like 0.5,-0.25 (X then Y). Couldn't read {s}.");
        let (x, y) = s.split_once(',').ok_or_else(bad)?;
        Ok((x.trim().parse().map_err(|_| bad())?, y.trim().parse().map_err(|_| bad())?))
    };
    readings.iter().map(pair).collect()
}

/// Fold the back alignment test's readings into the saved nudge. The test is measured from
/// the nudge it was printed with, taken to be the one saved now.
fn align_backs(readings: &[String]) -> Result<(), String> {
    if readings.len() != crate::backalign::TARGET_NAMES.len() {
        return Err(format!("Give a reading for each of the 4 grids, in the order they're numbered.\n\n{USAGE}"));
    }
    let readings = reading_pairs(readings)?;
    let mut settings = Settings::load();
    let b = &mut settings.print.backs;
    let fit = crate::backalign::fit((b.nudge_x_mm, b.nudge_y_mm), &readings)?;
    (b.nudge_x_mm, b.nudge_y_mm) = fit.nudge;
    settings.setup.backs_aligned = true;
    settings.save().map_err(|e| format!("Couldn't save settings: {e}"))?;
    println!("Backs now move {}.", crate::backalign::describe(fit.nudge));
    if fit.spread_mm > crate::backalign::AGREE_MM {
        println!(
            "The crosses disagree by up to {:.2} mm, so the nudge can't line every back up exactly. The paper may have gone in at an angle.",
            fit.spread_mm
        );
    }
    Ok(())
}

/// Fold a calibration sheet's readings into the saved calibration.
fn calibrate(layout: &crate::layout::PageLayout, readings: &[String], reset: bool) -> Result<(), String> {
    let mut settings = Settings::load();
    let correction = if reset {
        cutpaths::Correction::default()
    } else {
        if readings.len() != crate::calibration::TARGET_NAMES.len() {
            return Err(format!("Give a reading for each of the 5 targets, in the order they're numbered.\n\n{USAGE}"));
        }
        let readings = reading_pairs(readings)?;
        let fit = crate::calibration::fit_readings(layout, &settings.cut.correction(), &readings)?;
        println!("The targets agree to within {:.2} mm after correcting.", fit.leftover_mm);
        settings.setup.calibrated = true;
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
    for line in cutter_lines(&cutter::find_cutters(), Settings::load().cutter.as_deref()) {
        println!("{line}");
    }
    match printing::list_printers() {
        Ok(p) if p.names.is_empty() => println!("Printers: none set up in CUPS"),
        Ok(p) => {
            println!("Printers:");
            let paper = Settings::load().print.paper;
            for n in &p.names {
                println!("  {n}{}", if p.default.as_ref() == Some(n) { " (default)" } else { "" });
                match printing::printer_info(n) {
                    Ok(info) => {
                        for line in printer_lines(&info, &paper) {
                            println!("    {line}");
                        }
                    }
                    Err(e) => println!("    Couldn't ask CUPS about it: {e}"),
                }
            }
        }
        Err(e) => println!("Printers: {e}"),
    }
    Ok(())
}

/// The cutters found, a line each, marking the one a cut uses and saying what stops one being
/// used; or why there are none.
fn cutter_lines(search: &cutter::Search, chosen: Option<&str>) -> Vec<String> {
    if search.found.is_empty() {
        let mut out = vec![format!("Cutters: none found. {}", search.nothing())];
        out.extend(search.problems.iter().map(|p| format!("  {p}")));
        return out;
    }
    let picked = search.pick(chosen);
    let mut out = vec!["Cutters:".to_owned()];
    for c in &search.found {
        let used = if Some(c) == picked && search.found.len() > 1 { " (cuts with this one)" } else { "" };
        out.push(format!("  {}{used}", c.label()));
        if let Some(e) = c.problem() {
            out.push(format!("    {e}"));
        }
    }
    out.extend(search.why(chosen).map(|w| format!("  {w}")));
    out
}

/// What CUPS says about a printer, a line at a time: its model, problems, ink and paper types.
fn printer_lines(info: &printing::PrinterInfo, paper: &printing::Paper) -> Vec<String> {
    let mut out = Vec::new();
    if !info.model.is_empty() {
        out.push(info.model.clone());
    }
    for a in &info.alerts {
        out.push(format!("! {a}"));
    }
    let inks: Vec<String> = info
        .inks
        .iter()
        .map(|i| match i.level {
            Some(l) if i.is_low() => format!("{} {l}% (low)", i.name),
            Some(l) => format!("{} {l}%", i.name),
            None => format!("{} (level unknown)", i.name),
        })
        .collect();
    out.push(if inks.is_empty() { "Ink: not reported to CUPS".to_owned() } else { format!("Ink: {}", inks.join(", ")) });
    out.push(if info.quality_settable() {
        format!("Quality: {}", info.qualities.iter().map(|q| q.label()).collect::<Vec<_>>().join(", "))
    } else if info.driver_paper_types {
        "Quality: set by the paper type".to_owned()
    } else {
        "Quality: the printer's own".to_owned()
    });
    if let Some(m) = info.margin_mm() {
        out.push(format!("Prints to within {m:.1} mm of the paper's edge"));
    }
    if !info.loaded.is_empty() {
        out.push(format!("Paper loaded: {}", info.loaded.iter().map(|k| printing::pwg_size_label(k)).collect::<Vec<_>>().join(", ")));
    }
    out.extend(paper_type_lines(info, paper));
    out
}

/// The paper types a printer offers, one a line, marking its default and the type of `paper`.
fn paper_type_lines(info: &printing::PrinterInfo, paper: &printing::Paper) -> Vec<String> {
    if info.paper_types.is_empty() {
        return vec!["Paper types: none reported".to_owned()];
    }
    let mut out = vec![if info.driver_paper_types {
        "Paper types, from its driver (each includes the quality):".to_owned()
    } else {
        "Paper types:".to_owned()
    }];
    let width = info.paper_types.iter().map(|t| t.key.len()).max().unwrap_or(0);
    for t in &info.paper_types {
        let mut notes = Vec::new();
        if info.default_paper_type.as_deref() == Some(t.key.as_str()) {
            notes.push("the printer's default".to_owned());
        }
        if paper.media_type == t.key {
            notes.push(format!("{} uses it", paper.name));
        }
        let notes = if notes.is_empty() { String::new() } else { format!(" ({})", notes.join("; ")) };
        out.push(format!("  {:width$}  {}{notes}", t.key, t.label));
    }
    if !info.offers(&paper.media_type) {
        out.push(format!(
            "! {} is set to {}, which this printer doesn't offer. Choose one with: magiccraft papers --type TYPE",
            paper.name,
            paper.media_label()
        ));
    }
    out
}

/// Progress for a terminal: downloads report one line per card, the rest only when the step changes.
fn step_progress() -> impl FnMut(String, Option<f32>) {
    let mut last = String::new();
    move |line: String, _: Option<f32>| {
        if line != last {
            eprintln!("{line}");
            last = line;
        }
    }
}

/// Download a set, cube or project's cards for offline use, list what's downloaded, or remove
/// a download.
fn offline(what: Option<&str>, tokens: bool, remove: Option<&str>) -> Result<(), String> {
    use crate::offline::{self, Estimate, Want};
    let store = offline::Store::open().ok_or("There's no folder to keep them in: HOME isn't set.")?;
    let listed = store.list();
    if let Some(name) = remove {
        let found = listed
            .iter()
            .find(|l| {
                l.file == name || l.file.trim_end_matches(".json") == name || l.key.eq_ignore_ascii_case(name) || l.name.eq_ignore_ascii_case(name)
            })
            .ok_or_else(|| format!("Nothing called {name} is downloaded. magiccraft offline lists what is."))?;
        let freed = store.remove(&found.file)?;
        println!("Removed {}, which frees {}.", found.name, offline::size_text(freed));
        return Ok(());
    }
    let Some(what) = what else {
        if listed.is_empty() {
            println!("Nothing is downloaded for offline use. Download a set with: magiccraft offline CODE");
        }
        for l in &listed {
            let (date, _) = crate::history::local_date_time(l.at);
            let state = match (&l.problem, l.complete) {
                (Some(p), _) => format!("  {p}"),
                (None, true) => String::new(),
                (None, false) => format!("  ({} of {} images: update it to finish)", l.images, l.faces),
            };
            let tokens = if l.tokens > 0 { format!(" and {}", plural(l.tokens, "token")) } else { String::new() };
            println!(
                "{:<28} {:<7} {}{tokens}, {}, downloaded {date}{state}",
                l.file.trim_end_matches(".json"),
                l.of.label(),
                plural(l.cards, "card"),
                offline::size_text(l.bytes)
            );
        }
        if !listed.is_empty() {
            println!("In {}: {} in all.", store.dir().display(), offline::size_text(store.total_bytes()));
        }
        return Ok(());
    };
    let mut client = scryfall::Client::new();
    let want = if let Some(crate::import::Link::CubeCobra(id)) = crate::import::detect(what) {
        Want::Cube { id, name: None, lines: None }
    } else if Path::new(what).is_file() {
        let p = Project::load(Path::new(what)).map_err(|e| e.to_string())?;
        let printings: Vec<(String, String)> =
            p.cards.iter().filter(|c| c.playtest.is_none()).filter_map(|c| Some((c.set.clone()?, c.number.clone()?))).collect();
        if printings.is_empty() {
            return Err(format!("None of the cards in {what} came from Scryfall, so there's nothing to download."));
        }
        let sets = offline::set_list(&mut client).unwrap_or_default();
        let released = |code: &str| sets.iter().find(|s| s.code.eq_ignore_ascii_case(code)).map(|s| s.released.clone());
        let have = |image: &Path| image.is_file();
        let e = Estimate::project(&p.cards, &released, &have);
        eprintln!("About {} to download, for {} images.", offline::size_text(e.bytes), e.images);
        Want::Project { name: title_of(Path::new(what)), printings }
    } else if scryfall::is_set_code(what) {
        let sets = offline::set_list(&mut client)?;
        let set = sets
            .iter()
            .find(|s| s.code.eq_ignore_ascii_case(what))
            .ok_or_else(|| format!("Scryfall has no set with the code {}.", what.to_ascii_uppercase()))?;
        eprintln!("{} ({}): {} cards, about {}.", set.name, set.code_upper(), set.cards, offline::size_text(Estimate::set(set).bytes));
        Want::Set { code: set.code.clone(), name: set.name.clone() }
    } else {
        return Err(format!("{what} isn't a set's code, a Cube Cobra cube's link or a project file."));
    };
    let summary = offline::download(&want, tokens, &mut client, &store, &mut step_progress(), &|| false)?;
    println!("{}", summary.message());
    Ok(())
}

fn low_ink(project: &Path, out: &Path) -> Result<(), String> {
    let p = Project::load(project).map_err(|e| e.to_string())?;
    let dir = crate::playtest::dir().ok_or("There's no folder to keep the cards in: HOME isn't set.")?;
    let copy = crate::lowink::copy(&p, &mut scryfall::Client::new(), &dir, &mut step_progress(), &|| false)?;
    save_project(&copy.project, out)?;
    println!("Saved {} with {} cards as text.", out.display(), copy.drawn);
    if !copy.kept.is_empty() {
        println!("Not on Scryfall, so kept as they were: {}", copy.kept.join(", "));
    }
    Ok(())
}

/// Look for a new version and, when you say so, get it.
fn upgrade(check: bool, yes: bool) -> Result<(), String> {
    use crate::updates::{self, Block, Install, Outcome};
    use std::io::{BufRead, IsTerminal, Write};
    let install = updates::detect();
    eprintln!("Looking for a new version...");
    let release = updates::latest()?;
    println!("You have MagicCraft {} ({}).", updates::VERSION, install.describe());
    if !release.is_newer() {
        println!("It's up to date: the latest release is {}.", release.version);
        return Ok(());
    }
    let date = if release.date.is_empty() { String::new() } else { format!(", released {}", release.date) };
    println!("MagicCraft {} is out{date}.", release.version);
    for block in updates::note_blocks(&release.notes) {
        match block {
            Block::Heading(h) => println!("\n{h}"),
            Block::Bullet(b) => println!("  - {b}"),
            Block::Paragraph(p) => println!("{p}"),
        }
    }
    println!("\n{}", install.how_to_update());
    if check || install == Install::Source {
        return Ok(());
    }
    if !yes {
        let question = if install.updates_itself() { "Download and install it?" } else { "Download it?" };
        print!("{question} [y/N] ");
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        let _ = std::io::stdin().lock().read_line(&mut answer);
        if !matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
            println!("Left as it is.");
            return Ok(());
        }
    }
    // Download progress rewrites one line on a terminal; everything else gets its own.
    let tty = std::io::stderr().is_terminal();
    let mut last = String::new();
    let mut on_line = false;
    let outcome = updates::apply(&release, &install, &mut |line, _| {
        if line == last {
            return;
        }
        let downloading = line.starts_with("Downloading");
        if tty && downloading {
            eprint!("\r\x1b[2K{line}");
            on_line = true;
        } else if !downloading || !last.starts_with("Downloading") {
            if on_line {
                eprintln!();
                on_line = false;
            }
            eprintln!("{line}");
        }
        last = line;
    });
    if on_line {
        eprintln!();
    }
    match outcome? {
        Outcome::Installed => println!("MagicCraft {} is installed. Open it again to use it.", release.version),
        Outcome::Downloaded(path) => {
            println!("Downloaded to {}.", path.display());
            if let Some(command) = install.manual_command(&path) {
                println!("Install it with:\n  {command}");
            }
        }
    }
    Ok(())
}

fn import(source: &str, out: &Path, opts: crate::import::GatherOptions) -> Result<(), String> {
    let (text, from) = if crate::import::detect(source).is_some() {
        (source.to_owned(), Some(source.to_owned()))
    } else if crate::import::looks_like_link(source) {
        (source.to_owned(), None)
    } else {
        let text = crate::import::read_list_file(Path::new(source)).map_err(|e| e.to_string())?;
        let path = std::path::absolute(source).unwrap_or_else(|_| PathBuf::from(source));
        (text, Some(path.display().to_string()))
    };
    let mut client = scryfall::Client::new();
    let source = from.map(|f| opts.source(f));
    let got = crate::import::gather(&text, opts, &mut client, &mut step_progress(), &|| false).map_err(|e| e.to_string())?;
    for (n, line) in &got.skipped {
        eprintln!("Skipped line {n}: {line}");
    }
    if got.offline {
        eprintln!("No internet: the cards came from those downloaded for offline use.");
    }
    for name in &got.missing {
        if got.offline {
            eprintln!("Not downloaded for offline use: {name}");
        } else {
            eprintln!("Not found on Scryfall: {name}");
        }
    }
    if got.basics_skipped > 0 {
        eprintln!("Left out {} basic lands.", got.basics_skipped);
    }
    if got.owned_skipped > 0 {
        eprintln!("Left out {} you own.", plural(got.owned_skipped as usize, "card"));
    }
    let project = Project { cards: got.entries, source, ..Project::default() };
    save_project(&project, out)?;
    let from = got.title.map(|t| format!(" from {t}")).unwrap_or_default();
    println!("Saved {} cards{from} to {}", project.total_cards(), out.display());
    Ok(())
}

/// Look at a project's deck again, list what changed, and bring the project up to date (unless
/// `check`), with the new cards saved to `new` as a project of their own.
fn update(path: &Path, new: Option<&Path>, check: bool) -> Result<(), String> {
    let mut p = Project::load(path).map_err(|e| e.to_string())?;
    let source = p
        .source
        .clone()
        .ok_or_else(|| format!("{} wasn't imported from a deck link or a list file, so there's no deck to look at again.", path.display()))?;
    let owned = if source.skip_owned { Collection::load() } else { None };
    let got = crate::import::regather(&source, owned, &mut scryfall::Client::new(), &mut step_progress(), &|| false).map_err(|e| e.to_string())?;
    for name in &got.missing {
        eprintln!("Not found on Scryfall: {name}");
    }
    let changes = p.changes_to(&got.entries);
    if changes.is_empty() {
        println!("{} already has every card in its deck ({}).", path.display(), source.describe());
        return Ok(());
    }
    for (name, copies) in changes.added_lines() {
        println!("+ {copies} {name}");
    }
    for (name, copies) in &changes.cut {
        println!("- {copies} {name}");
    }
    if check {
        return Ok(());
    }
    if let Some(out) = new
        && !changes.added.is_empty()
    {
        let cards = p.with_cards(changes.added.clone());
        save_project(&cards, out)?;
        let sheets = cards.layout().map_or(0, |l| l.sheets_needed(cards.total_cards()));
        println!("Saved the new cards to {} ({}).", out.display(), plural(sheets, "sheet"));
    }
    let before = p.clone();
    p.apply_changes(&changes);
    p.edited_from(&before);
    save_project(&p, path)?;
    let (added, cut) = changes.counts();
    println!("Updated {}: {} added, {} cut.", path.display(), plural(added as usize, "card"), cut);
    Ok(())
}

/// Draw a playtest card and add it to a project, made if there's none.
fn make_card(path: &Path, card: &crate::playtest::PlaytestCard, copies: u32) -> Result<(), String> {
    let mut p = if path.exists() { Project::load(path).map_err(|e| e.to_string())? } else { Project::default() };
    let size = crate::layout::card_size(&p.layout.card).map_or((63.0, 88.0), |c| (c.width, c.height));
    let dir = crate::playtest::dir().ok_or("There's no folder to keep the card's image in: set HOME or XDG_DATA_HOME.")?;
    let image = card.save(size, &dir)?;
    p.cards.push(card.entry(image.clone(), copies));
    save_project(&p, path)?;
    println!("Added {} to {} ({}).", card.name.trim(), path.display(), image.display());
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
    save_project(&p, path)?;
    println!("Added {} to {}: {}", plural(names.len(), "token"), path.display(), names.join(", "));
    Ok(())
}

/// Save a project, saying so when the file it replaces is kept for another version of the app.
fn save_project(p: &Project, path: &Path) -> Result<(), String> {
    if let Some(kept) = p.save(path).map_err(|e| e.to_string())? {
        eprintln!("{}", project::kept_note(&kept));
    }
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

/// One sheet, "3", or a run of them, "9-15", counted from 1.
fn sheet_range(s: &str) -> Result<Range<usize>, String> {
    let n = |x: &str| x.trim().parse::<usize>().ok().filter(|n| *n >= 1);
    let r = match s.split_once('-') {
        Some((a, b)) => n(a).zip(n(b)).filter(|(a, b)| a <= b).map(|(a, b)| a - 1..b),
        None => n(s).map(|a| a - 1..a),
    };
    r.ok_or_else(|| format!("--sheets takes a sheet, or the first and last of a run, like --sheets 3 or --sheets 9-15 (not {s})."))
}

/// The sheets asked for with --sheets (or --sheet), if any.
fn sheets_arg(a: &Args) -> Result<Option<Range<usize>>, String> {
    a.value("--sheets").or_else(|| a.value("--sheet")).map(sheet_range).transpose()
}

/// A warning for cards whose images are too small to print sharp.
fn low_resolution_warning(p: &Project) -> Option<String> {
    let low = p.low_resolution(crate::images::pixel_size);
    let names: Vec<String> = low.iter().filter_map(|(i, dpi)| Some(format!("{} ({dpi:.0} dpi)", p.cards.get(*i)?.name))).collect();
    (!names.is_empty())
        .then(|| format!("These may print blurry, their images under {:.0} dpi at card size: {}.", crate::images::LOW_DPI, names.join(", ")))
}

fn write_pdf(p: &Project, title: &str, opts: &SheetsOptions, out: &Path) -> Result<(), String> {
    if let Some(w) = low_resolution_warning(p) {
        eprintln!("{w}");
    }
    let bytes = p.sheets_pdf(title, opts, |_, _| {}).map_err(|e| e.to_string())?;
    std::fs::write(out, bytes).map_err(|e| format!("Couldn't write {}: {e}", out.display()))?;
    let l = p.layout().map_err(|e| e.to_string())?;
    let sheets = match &opts.sheets {
        Some(r) => project::sheets_label(r),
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

fn print(p: &Project, title: &str, sides: Sides, sheets: Option<Range<usize>>) -> Result<(), String> {
    let settings = Settings::load();
    let opts = settings.print.sheets_options(sides, sheets.clone(), p.has_two_sided())?;
    let dir = std::env::temp_dir().join(format!("magiccraft-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join("sheets.pdf");
    write_pdf(p, title, &opts, &out)?;
    let l = p.layout().map_err(|e| e.to_string())?;
    let job = printing::print_pdf(&out, &settings.print, l.paper.cups_media, title, 1).map_err(|e| e.to_string())?;
    println!("Sent to the printer as job {job}.");
    if opts.sides == Sides::Fronts && settings.print.prints_backs(p.has_two_sided()) {
        let turn = match settings.print.backs.flip {
            pdf::Flip::SideToSide => "side to side",
            pdf::Flip::TopToBottom => "top to bottom",
        };
        let again = match sheets {
            Some(r) if r.len() == 1 => format!(" --sheets {}", r.end),
            Some(r) => format!(" --sheets {}-{}", r.start + 1, r.end),
            None => String::new(),
        };
        println!("When it's dry, turn the paper over {turn}, load it again, and run: print PROJECT --backs{again}");
    }
    Ok(())
}

/// Write a design's page: what prints, with the registration marks round it. Every page of
/// one printed on several, or only page `only` (counting from 1) when it's given. Returns
/// the paper it's for.
fn design_pdf(p: &Project, title: &str, out: &Path, only: Option<&str>) -> Result<&'static str, String> {
    let design = p.design.as_ref().ok_or("This isn't a design.")?;
    let pages = crate::design::pages::count(design);
    let only = only.map(|n| page_number(n, pages)).transpose()?;
    let bytes = crate::design::print::pdf_of(design, &p.layout, title, only)?;
    let page = crate::design::print::page(design, &p.layout)?;
    std::fs::write(out, bytes).map_err(|e| format!("Couldn't write {}: {e}", out.display()))?;
    let mirrored = if crate::design::mirror::print_mirrored(design) { ", mirrored" } else { "" };
    let filled = crate::design::pages::filled(design).len();
    match only {
        _ if pages <= 1 => println!(
            "Wrote {} ({}{mirrored}, with registration marks). Print it at 100% (actual size), put it on the mat in the top-left corner, and cut it.",
            out.display(),
            page.label()
        ),
        Some(k) => println!(
            "Wrote page {} of {pages} to {} ({}{mirrored}, with registration marks). Print it at 100% (actual size), put it on the mat in the top-left corner, and cut it with: cut DESIGN --page {}",
            k + 1,
            out.display(),
            page.label(),
            k + 1
        ),
        None => println!(
            "Wrote {} pages to {} ({}{mirrored}, each with registration marks). Print them at 100% (actual size), then cut them a page at a time with: cut DESIGN --page N",
            filled,
            out.display(),
            page.label()
        ),
    }
    Ok(page.paper.cups_media)
}

/// Export a design as an SVG, DXF, PDF or PNG, by the extension of the file written. `dpi`
/// is a PNG's resolution.
fn export_design(path: &Path, out: &Path, dpi: Option<&str>) -> Result<(), String> {
    use crate::design::export::{self, DEFAULT_DPI, DPI_RANGE, Format};
    let format = Format::of(out).ok_or_else(|| format!("Export to a file ending in .svg, .dxf, .pdf or .png, not {}.", out.display()))?;
    let dpi = match dpi {
        Some(v) => v.parse::<u32>().ok().filter(|d| DPI_RANGE.contains(d)).ok_or_else(|| {
            format!("--dpi takes a number of pixels to the inch from {} to {}, like --dpi 300.", DPI_RANGE.start(), DPI_RANGE.end())
        })?,
        None => DEFAULT_DPI,
    };
    let p = Project::load(path).map_err(|e| e.to_string())?;
    let design = p.design.as_ref().ok_or_else(|| format!("{} is a card project. Only a design can be exported.", path.display()))?;
    let out = export::write(design, None, out, format, dpi)?;
    match format {
        Format::Png => {
            let (w, h) = export::png_size(design, dpi);
            println!("Wrote {} ({w} × {h} pixels at {dpi} dpi).", out.display());
        }
        _ => println!("Wrote {}.", out.display()),
    }
    Ok(())
}

/// Print a design's page, to cut out afterwards.
fn print_design(p: &Project, title: &str, only: Option<&str>) -> Result<(), String> {
    let settings = Settings::load();
    let dir = std::env::temp_dir().join(format!("magiccraft-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join("design.pdf");
    let media = design_pdf(p, title, &out, only)?;
    let job = printing::print_pdf(&out, &settings.print, media, title, 1).map_err(|e| e.to_string())?;
    let paged = p.design.as_ref().is_some_and(|d| crate::design::pages::count(d) > 1);
    let cut = match only {
        Some(n) if paged => format!("put the page on the mat and run: cut DESIGN --page {n}"),
        _ if paged => "put page 1 on the mat and run: cut DESIGN --page 1, and so on for each page".to_owned(),
        _ => "put the page on the mat and run: cut DESIGN".to_owned(),
    };
    println!("Sent to the printer as job {job}. When the ink is dry, {cut}");
    Ok(())
}

fn cut(job: &CutJob, dry_run: bool) -> Result<(), String> {
    run_on_cutter(&one(job), dry_run, None, false)
}

/// A job of one stage.
fn one(job: &CutJob) -> [cutter::Stage; 1] {
    [cutter::Stage { job: job.clone(), doing: String::new(), tool: cutter::tools::ToolKind::Blade }]
}

/// A textured foil job, which says other things than a cut.
#[derive(Clone, Copy)]
enum Pressing {
    /// The texture of a sheet (0-based), on a foil that goes on this way.
    Texture(usize, Method),
    /// The foil cards stickers go on.
    FoilCards,
    /// A test press's swatch, on a spare piece of a foil that goes on this way.
    Swatch(Method),
}

/// Run a job's stages one after another on the cutter, telling the terminal how it goes.
/// `pressing`: the textured foil job this is, when it is one. `pause`: wait for Enter after
/// the marks are read.
fn run_on_cutter(stages: &[cutter::Stage], dry_run: bool, pressing: Option<Pressing>, pause: bool) -> Result<(), String> {
    run_on_cutter_fitting(stages, dry_run, pressing, pause, None)
}

/// [`run_on_cutter`], cutting with whichever cutting tool the cutter has in the holder, with its
/// settings from `fit`, as a test cut does (see [`cutter::run_stages_fitting`]).
fn run_on_cutter_fitting(
    stages: &[cutter::Stage],
    dry_run: bool,
    pressing: Option<Pressing>,
    pause: bool,
    fit: Option<&cutter::gpgl::CutSettings>,
) -> Result<(), String> {
    let cancel = AtomicBool::new(false);
    let go_on = AtomicBool::new(false);
    let blank = stages.iter().all(|s| s.job.marks.is_none());
    let roll = stages.last().is_some_and(|s| s.job.settings.feed_out_mm.is_some());
    let report = |p: Progress| match (p, pressing) {
        (Progress::MarksFound, _) => {
            eprintln!("Marks found. Peel off the sticky note, then press Enter to go on.");
            let mut line = String::new();
            let _ = std::io::stdin().read_line(&mut line);
            go_on.store(true, Ordering::Relaxed);
        }
        (Progress::LoadMedia, Some(Pressing::Texture(_, Method::Sticker) | Pressing::FoilCards)) => {
            eprintln!("Load the mat with the foil card in its top-left corner, against the guide.")
        }
        (Progress::LoadMedia, Some(Pressing::Texture(..))) => {
            eprintln!("Load the mat with the printed sheet, its marks uncovered (top-left corner first).")
        }
        (Progress::LoadMedia, Some(Pressing::Swatch(Method::Laminate))) => {
            eprintln!("Load the mat with a spare piece of card stock, the foil smoothed over it as on the cards, in its top-left corner.")
        }
        (Progress::LoadMedia, Some(Pressing::Swatch(_))) => eprintln!("Load the mat with a spare piece of the foil in its top-left corner."),
        (Progress::Finished, Some(Pressing::Swatch(_))) => {
            eprintln!("Done. Tilt the swatch in the light: the grooves should catch it without tearing the foil.")
        }
        (Progress::Cutting(done, total), Some(Pressing::Texture(..) | Pressing::Swatch(_))) => {
            eprintln!("Pressing {}%", (done * 100).checked_div(total).unwrap_or(100))
        }
        (Progress::Finished, Some(Pressing::Texture(sheet, Method::Sticker))) => {
            eprintln!("Done. Leave the mat where it is and cut the foil cards: magiccraft texture PROJECT --sheet {} --cut-foil.", sheet + 1)
        }
        (Progress::Finished, Some(Pressing::Texture(sheet, _))) => {
            eprintln!("Done. Leave the mat where it is and cut the sheet: magiccraft cut PROJECT --sheet {}.", sheet + 1)
        }
        (Progress::Finished, Some(Pressing::FoilCards)) => {
            eprintln!("Done. Print the sheet on clear sticker paper, cut it, and stick each card on its foil card.")
        }
        (p, _) => report_cut(p, blank, roll),
    };
    let result = if dry_run {
        let mut t = DryRunTransport::for_stages(stages);
        // Run against a recorder so we can say how much would be sent.
        let r = cutter::run_stages_fitting(&mut t, stages, &cancel, pause.then_some(&go_on), fit, report);
        eprintln!("Dry run: {} bytes of commands would be sent.", t.sent.len());
        r
    } else {
        let (search, chosen) = (cutter::find_cutters(), Settings::load().cutter);
        if let Some(why) = search.why(chosen.as_deref()) {
            eprintln!("{why}");
        }
        let t = cutter::open(&search, chosen.as_deref()).map_err(|e| e.to_string())?;
        cutter::run_stages_fitting(t, stages, &cancel, pause.then_some(&go_on), fit, report)
    };
    if let (Some(found), Some(blade), Some(stage)) = (result.map_err(|e| e.to_string())?, fit, stages.first()) {
        eprintln!("{}", cutter::tools::fitted(found, blade, stage.job.settings.tool_holder));
    }
    Ok(())
}

/// A cut's progress, on the terminal. `blank`: cut from the corner of blank material.
/// `roll`: cut from the roll, with no mat.
fn report_cut(p: Progress, blank: bool, roll: bool) {
    match p {
        Progress::Connected(i) => {
            eprintln!("Connected to {} ({}), firmware {}. {}", i.model, i.connection, i.firmware, i.tools);
        }
        Progress::LoadMedia if roll => eprintln!("Load the material from the roll, with no mat, square against the guide."),
        Progress::LoadMedia if blank => {
            eprintln!("Load the mat with the material in the top-left corner: blank paper, card stock or vinyl (nothing needs to be printed).")
        }
        Progress::LoadMedia => eprintln!("Load the mat with the printed sheet (top-left corner first)."),
        Progress::Stage { step, steps, doing } => eprintln!("{doing} ({step} of {steps})"),
        Progress::Registering => eprintln!("Reading the registration marks..."),
        Progress::MarksFound => {}
        Progress::Cutting(done, total) => eprintln!("Cutting {}%", (done * 100).checked_div(total).unwrap_or(100)),
        Progress::Finished if roll => eprintln!("Done. Cut the material off the roll below the cut."),
        Progress::Finished => eprintln!("Done. Unload the mat."),
    }
}

fn paper_line(p: &crate::printing::Paper) -> String {
    // `describe` ends with "measured" when the curves are in use; say when.
    let when = match (&p.measured, p.color.measured.is_some()) {
        (Some(m), true) => format!(" {}", crate::colorcal::date_label(m.at)),
        (Some(m), false) => format!("; last measured {}, not in use", crate::colorcal::date_label(m.at)),
        (None, _) => String::new(),
    };
    let when = match &p.lamp {
        Some(l) => format!("{when}; lamp calibrated {}", crate::colorcal::date_label(l.at)),
        None => when,
    };
    format!("{} ({}; colour: {}{when})", p.name, p.media_label(), p.color.describe())
}

/// Page `n` of `count` (counting from 1), as an index from 0.
fn page_number(n: &str, count: usize) -> Result<usize, String> {
    match n.parse::<usize>() {
        Ok(k) if (1..=count.max(1)).contains(&k) => Ok(k - 1),
        _ if count <= 1 => Err(format!("There's no page {n}: the design prints on one page.")),
        _ => Err(format!("There's no page {n}: the design prints on pages 1 to {count}.")),
    }
}

/// Mat `n` of `count` (counting from 1), as an index from 0.
fn mat_number(n: &str, count: usize) -> Result<usize, String> {
    match n.parse::<usize>() {
        Ok(k) if (1..=count.max(1)).contains(&k) => Ok(k - 1),
        _ if count == 1 => Err(format!("There's no mat {n}: the design is cut on one mat.")),
        _ => Err(format!("There's no mat {n}: the design is cut on mats 1 to {count}.")),
    }
}

/// The material a card project is cut from: its own, or the paper in the printer's.
fn card_material(p: &Project, settings: &Settings) -> Option<String> {
    p.cut_material.clone().or_else(|| settings.print.paper.material.clone())
}

/// Fill in the blade settings from the material named on the command line, or else from the
/// job's own (its design's, its project's, or the paper's), and say which it is.
fn use_material(settings: &mut Settings, named: Option<&str>, own: Option<&str>) -> Result<(), String> {
    let m = match named {
        Some(n) => Some(
            crate::materials::lookup(&settings.materials, n)
                .ok_or_else(|| format!("There's no material called {n}. See them with: magiccraft materials"))?,
        ),
        None => own.and_then(|id| crate::materials::find(&settings.materials, id)),
    };
    if let Some(m) = m {
        m.apply_to(&mut settings.cut);
        eprintln!("Cutting {}: {}.", m.name, m.summary());
    }
    Ok(())
}

/// Every material, with how it's cut, and which papers are cut as it.
fn list_materials() {
    let settings = Settings::load();
    let papers: Vec<&crate::printing::Paper> = std::iter::once(&settings.print.paper).chain(&settings.print.papers).collect();
    for m in crate::materials::library(&settings.materials) {
        let mut notes = Vec::new();
        if crate::materials::changed(&settings.materials, &m.id) {
            notes.push("changed".to_owned());
        } else if !crate::materials::is_built_in(&m.id) {
            notes.push("your own".to_owned());
        }
        let linked: Vec<&str> = papers.iter().filter(|p| p.material.as_deref() == Some(m.id.as_str())).map(|p| p.name.as_str()).collect();
        if !linked.is_empty() {
            notes.push(format!("for {}", linked.join(", ")));
        }
        let notes = if notes.is_empty() { String::new() } else { format!(" [{}]", notes.join("; ")) };
        println!("{}: {}{notes}", m.name, m.summary());
    }
    println!("\nThe built-in settings are starting points: try them on a spare piece first.");
}

fn papers(switch_to: Option<&str>, set_type: Option<&str>) -> Result<(), String> {
    let mut settings = Settings::load();
    let mut changed = false;
    if let Some(name) = switch_to {
        if name != settings.print.paper.name && !settings.print.switch_paper(name) {
            let names = settings.print.paper_names().join(", ");
            return Err(format!("There's no paper called {name}. Your papers: {names}."));
        }
        changed = true;
    }
    if let Some(key) = set_type {
        let queue = printing::queue_name(&settings.print).map_err(|e| e.to_string())?;
        let info = printing::printer_info(&queue).map_err(|e| format!("Couldn't ask CUPS about {queue}: {e}"))?;
        if key.is_empty() {
            println!("{queue}:");
            for line in paper_type_lines(&info, &settings.print.paper) {
                println!("  {line}");
            }
        } else {
            let chosen = if key == "default" {
                Some(printing::PaperType { key: String::new(), label: "Printer default".into() })
            } else {
                info.paper_types.iter().find(|t| t.key == key).cloned().or_else(|| {
                    info.ipp_media_types
                        .iter()
                        .any(|k| k == key)
                        .then(|| printing::PaperType { key: key.to_owned(), label: printing::media_type_label(key) })
                })
            };
            let Some(t) = chosen else {
                return Err(format!("{queue} doesn't offer the paper type {key}. See the ones it does with: magiccraft papers --type"));
            };
            settings.print.paper.set_media_type(&t);
            changed = true;
        }
    }
    if changed {
        settings.save().map_err(|e| format!("Couldn't save the settings: {e}"))?;
    }
    println!("In the printer: {}", paper_line(&settings.print.paper));
    let mut others: Vec<&crate::printing::Paper> = settings.print.papers.iter().collect();
    others.sort_by_key(|p| p.name.to_lowercase());
    for p in others {
        println!("  {}", paper_line(p));
    }
    Ok(())
}

fn color_chart(p: &Project, entries: &[usize], out: Option<&Path>) -> Result<(), String> {
    let mut settings = Settings::load();
    let record = crate::colorcal::chart_for(p, entries, settings.print.paper.color)?;
    let bytes = crate::colorcal::chart_pdf(&record)?;
    let paper = settings.print.paper.name.clone();
    match out {
        Some(out) => {
            std::fs::write(out, &bytes).map_err(|e| format!("Couldn't write {}: {e}", out.display()))?;
            println!("Wrote {}. Print it at 100% on {paper}, with the printer set as for cards.", out.display());
        }
        None => {
            let layout = record.page()?;
            let path = std::env::temp_dir().join(format!("magiccraft-colour-chart-{}.pdf", std::process::id()));
            std::fs::write(&path, &bytes).map_err(|e| format!("Couldn't write {}: {e}", path.display()))?;
            let job = printing::print_pdf(&path, &settings.print, layout.paper.cups_media, "Colour chart", 1).map_err(|e| e.to_string())?;
            println!("Sent the colour chart to the printer (job {job}), on {paper}.");
        }
    }
    let real = record.cards.len();
    settings.print.paper.chart = Some(record);
    settings.save().map_err(|e| format!("Couldn't save the settings: {e}"))?;
    println!(
        "Let it dry, then scan the whole sheet: magiccraft scan chart.png{}",
        if real > 0 {
            ". Then cut out the reference card (the one of coloured squares), lay it on the glass with your real cards, a little apart, and scan them too"
        } else {
            ""
        }
    );
    Ok(())
}

fn scan(out: &Path, device: Option<&str>) -> Result<(), String> {
    let device = match device {
        Some(d) => d.to_owned(),
        None => {
            let found = crate::scanner::list()?;
            let first = found.first().ok_or("No scanner found. Check it's on and connected, and that SANE sees it (scanimage -L).")?;
            println!("Scanning with {}", first.label);
            first.device.clone()
        }
    };
    let bits = crate::scanner::scan(&device, out)?;
    println!("Wrote {} ({bits} bits per colour)", out.display());
    Ok(())
}

fn calibrate_lamp(blank: Option<&Path>, device: Option<&str>, dry_run: bool) -> Result<(), String> {
    let mut settings = Settings::load();
    let name = settings.print.paper.name.clone();
    let path = match blank {
        Some(p) => p.to_path_buf(),
        None => {
            let dir = crate::paths::data_dir().map(|d| d.join("scans")).ok_or("Couldn't find a folder for scans: HOME isn't set.")?;
            std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make a folder for scans: {e}"))?;
            let safe: String = name.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
            let out = dir.join(format!("blank-{safe}-{}.png", crate::colorcal::now()));
            println!("Lay a blank sheet of {name} over the whole glass and close the lid.");
            scan(&out, device)?;
            out
        }
    };
    let (map, report) = crate::lamp::calibrate(&crate::colorcal::load_scan(&path)?, crate::colorcal::now())?;
    for line in &report {
        println!("{line}");
    }
    if dry_run {
        println!("Nothing saved (--dry-run).");
        return Ok(());
    }
    settings.print.paper.lamp = Some(map);
    settings.save().map_err(|e| format!("Couldn't save the settings: {e}"))?;
    println!("Saved the lamp calibration for {name}.");
    Ok(())
}

fn measure_color(chart: &Path, cards: Option<&Path>, dry_run: bool, even_any: bool) -> Result<(), String> {
    let mut settings = Settings::load();
    let even_any = even_any || settings.scan.even_any;
    let paper = &settings.print.paper;
    let record = paper
        .chart
        .clone()
        .ok_or_else(|| format!("No colour chart has been printed on {}. Make one first: magiccraft color-chart PROJECT --print", paper.name))?;
    let evening = crate::colorcal::Evening { calibration: paper.lamp.as_ref(), any_amount: even_any };
    let reading = crate::colorcal::read_chart(&crate::colorcal::load_scan(chart)?, &record, &evening)?;
    let cards = match cards {
        Some(path) => Some(crate::colorcal::read_cards(&crate::colorcal::load_scan(path)?, &record, &reading, &evening)?),
        None => None,
    };
    let m = crate::colorcal::fit(&record, &reading, cards.as_ref(), paper.measured.as_ref(), crate::colorcal::now())?;
    for line in &m.reading.report {
        println!("{line}");
    }
    if dry_run {
        println!("Nothing saved (--dry-run).");
        return Ok(());
    }
    let paper = &mut settings.print.paper;
    paper.color = m.color;
    paper.measured = Some(m.reading);
    let name = paper.name.clone();
    settings.save().map_err(|e| format!("Couldn't save the settings: {e}"))?;
    println!("Saved for {name}. Cards printed on it from now on use these settings.");
    Ok(())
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
    fn sheet_ranges_count_from_one() {
        assert_eq!(sheet_range("3"), Ok(2..3));
        assert_eq!(sheet_range("9-15"), Ok(8..15));
        assert_eq!(sheet_range(" 9 - 9 "), Ok(8..9));
        for bad in ["0", "15-9", "9-", "-3", "a", "1-0"] {
            assert!(sheet_range(bad).is_err(), "{bad}");
        }
        let a = Args::parse(&s(&["p", "--sheet", "2"]), &["--sheet", "--sheets"]);
        assert_eq!(sheets_arg(&a), Ok(Some(1..2)), "--sheet still works");
    }

    #[test]
    fn dry_run_calibration_cut_succeeds() {
        assert_eq!(run(&s(&["cut-calibration", "--paper", "a4", "--dry-run"])), 0);
        assert_eq!(run(&s(&["cut-calibration", "--paper", "tabloid"])), 1);
    }

    #[test]
    fn calibration_can_use_a_projects_marks() {
        let dir = std::env::temp_dir().join(format!("cli-calibration-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Project::default();
        (p.layout.paper, p.layout.reg_inset_mm, p.layout.reg_thickness_mm, p.layout.printer_margin_mm) = ("a4".into(), 11.0, 0.8, 5.0);
        let file = dir.join("thick marks.mtgproxy");
        p.save(&file).unwrap();
        let f = file.to_str().unwrap();
        let laid = calibration_layout(None, Some(f)).unwrap();
        assert_eq!((laid.paper.as_str(), laid.reg_inset_mm, laid.reg_thickness_mm, laid.printer_margin_mm), ("a4", 11.0, 0.8, 5.0));
        assert_eq!(calibration_layout(Some("legal"), Some(f)).unwrap().paper, "legal", "--paper still changes the paper");
        assert_eq!(calibration_layout(None, None).unwrap(), LayoutSettings::default(), "the usual marks, on letter");
        let marks = compute_layout(&laid).unwrap().marks;
        assert_ne!(marks, compute_layout(&LayoutSettings { paper: "a4".into(), ..Default::default() }).unwrap().marks);
        let pdf = dir.join("calibration.pdf");
        assert_eq!(run(&s(&["calibration-pdf", pdf.to_str().unwrap(), "--project", f])), 0);
        assert_eq!(run(&s(&["cut-calibration", "--project", f, "--dry-run"])), 0);
        assert_eq!(run(&s(&["cut-calibration", "--project", "/home/player/nowhere.mtgproxy", "--dry-run"])), 1);
        assert!(USAGE.contains("[--project PROJECT]"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn back_test_writes_both_pages_and_its_readings_are_checked() {
        let out = std::env::temp_dir().join(format!("back-test-{}.pdf", std::process::id()));
        assert_eq!(run(&s(&["back-test-pdf", out.to_str().unwrap(), "--paper", "a4"])), 0);
        assert!(String::from_utf8_lossy(&std::fs::read(&out).unwrap()).contains("/Count 2"));
        std::fs::remove_file(&out).unwrap();
        // Readings are checked before anything is saved.
        assert_eq!(run(&s(&["align-backs", "0.5,0"])), 1);
        assert_eq!(run(&s(&["align-backs", "0.5,0", "x", "0,0", "0,0"])), 1);
    }

    #[test]
    fn the_help_says_a_printed_design_can_wait_after_its_marks() {
        let cuts: Vec<&str> = USAGE.lines().filter(|l| l.contains("magiccraft cut DESIGN.mcdesign") && !l.contains("--mat")).collect();
        assert_eq!(cuts.len(), 2, "{cuts:?}");
        assert!(cuts.iter().all(|l| l.contains("[--pause]")), "{cuts:?}");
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
    fn a_design_cuts_from_the_command_line() {
        let dir = std::env::temp_dir().join(format!("cli-design-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Project::new_design();
        if let Some(d) = &mut p.design {
            d.add(crate::design::Shape::new(crate::design::Basic::Heart.kind(), (60.0, 60.0)));
        }
        let file = dir.join("heart.mcdesign");
        p.save(&file).unwrap();
        let svg = dir.join("heart.svg");
        assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--dry-run", "--svg", svg.to_str().unwrap()])), 0);
        let heart = std::fs::read_to_string(&svg).unwrap();
        assert!(heart.contains("<path d=\"M"));
        // A star off the mat, in a colour of its own: not cut, and no mats to pick from.
        if let Some(d) = &mut p.design {
            let id = d.add(crate::design::Shape::new(crate::design::Basic::Star.kind(), (500.0, 60.0)));
            d.get_mut(id).unwrap().colour = [0xE0, 0x5A, 0x47];
        }
        p.save(&file).unwrap();
        assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--dry-run"])), 1);
        assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--dry-run", "--mat", "2"])), 1);
        // A mat for each colour, cut one at a time.
        if let Some(d) = &mut p.design {
            d.by_colour = true;
        }
        p.save(&file).unwrap();
        assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--dry-run", "--svg", svg.to_str().unwrap()])), 0);
        // Laid out from the mat's corner, not where the heart is on the canvas.
        let mat1 = std::fs::read_to_string(&svg).unwrap();
        assert!(mat1.contains("<path d=\"M") && mat1 != heart, "mat 1 is the heart's");
        assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--dry-run", "--mat", "2", "--svg", svg.to_str().unwrap()])), 0);
        let star = std::fs::read_to_string(&svg).unwrap();
        assert!(star.contains("<path d=\"M") && star != mat1, "mat 2 is the star's");
        assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--dry-run", "--mat", "3"])), 1);
        assert_eq!(mat_number("2", 3), Ok(1));
        assert!(mat_number("0", 3).is_err() && mat_number("two", 3).is_err() && mat_number("2", 1).is_err());
        // Too big for its mat: refused.
        let heart = p.design.as_ref().unwrap().shapes[0].clone();
        if let Some(d) = &mut p.design {
            d.shapes[0].set_size(400.0, 400.0);
        }
        p.save(&file).unwrap();
        assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--dry-run"])), 1);
        // Both off the mat, and not a mat for each colour: refused.
        if let Some(d) = &mut p.design {
            d.shapes[0] = heart;
            d.shapes[0].x = 500.0;
            d.by_colour = false;
        }
        p.save(&file).unwrap();
        assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--dry-run"])), 1);
        assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--tile", "2", "--dry-run"])), 1, "not cut in tiles");
        // In tiles it cuts, a tile at a time: the first with something on it, or the one asked.
        if let Some(d) = &mut p.design {
            d.tiling.on = true;
        }
        p.save(&file).unwrap();
        assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--dry-run", "--svg", svg.to_str().unwrap()])), 0);
        assert!(std::fs::read_to_string(&svg).unwrap().contains("<path d=\"M"));
        assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--tile", "1", "--dry-run"])), 1, "nothing on tile 1");
        assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--tile", "one", "--dry-run"])), 1);
        // From the roll, a metre long is no trouble.
        if let Some(d) = &mut p.design {
            d.tiling.on = false;
            d.shapes.truncate(1);
            d.set_mat(cutter::gpgl::Mat::None);
            d.material.h = 1524.0;
            d.shapes[0].set_size(250.0, 1000.0);
            (d.shapes[0].x, d.shapes[0].y) = (150.0, 520.0);
        }
        p.save(&file).unwrap();
        assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--dry-run", "--svg", svg.to_str().unwrap()])), 0);
        assert!(std::fs::read_to_string(&svg).unwrap().contains("height=\"1524"), "the page is as long as the roll");
        // A drawing cuts as it is.
        let drawing = dir.join("box.svg");
        std::fs::write(&drawing, r#"<svg xmlns="http://www.w3.org/2000/svg" width="50mm" height="50mm" viewBox="0 0 50 50"><rect x="5" y="5" width="40" height="40"/></svg>"#).unwrap();
        assert_eq!(run(&s(&["cut", drawing.to_str().unwrap(), "--dry-run", "--svg", svg.to_str().unwrap()])), 0);
        assert!(std::fs::read_to_string(&svg).unwrap().contains("<path d=\"M"));
        std::fs::write(&drawing, "not a drawing").unwrap();
        assert_eq!(run(&s(&["cut", drawing.to_str().unwrap(), "--dry-run"])), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn each_mat_is_cut_with_the_marks_from_the_command_line() {
        let dir = std::env::temp_dir().join(format!("cli-layers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Project::new_design();
        if let Some(d) = &mut p.design {
            let a = d.add(crate::design::Shape::new(crate::design::Kind::Ellipse { w: 80.0, h: 80.0 }, (150.0, 150.0)));
            let b = d.add(crate::design::Shape::new(crate::design::Basic::Star.kind(), (150.0, 150.0)));
            d.get_mut(a).unwrap().colour = [0xE0, 0x5A, 0x47];
            d.get_mut(b).unwrap().colour = [0x4F, 0x5B, 0xD5];
            d.by_colour = true;
            d.layer_marks.on = true;
        }
        let file = dir.join("layered.mcdesign");
        p.save(&file).unwrap();
        let paths = |mat: &str| {
            let svg = dir.join(format!("mat-{mat}.svg"));
            assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--dry-run", "--mat", mat, "--svg", svg.to_str().unwrap()])), 0);
            let text = std::fs::read_to_string(&svg).unwrap();
            text.lines().filter(|l| l.starts_with("<path d=")).map(str::to_owned).collect::<std::collections::BTreeSet<String>>()
        };
        let (circle, star) = (paths("1"), paths("2"));
        assert_eq!(circle.intersection(&star).count(), 3, "the three marks, in the same places on both mats");
        assert!(circle.len() > 3 && star.len() > 3);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_sheet_s_texture_is_pressed_from_the_command_line() {
        let dir = std::env::temp_dir().join(format!("cli-texture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A gold card with a dark disc in the middle.
        let image = dir.join("gold.png");
        image::RgbaImage::from_fn(630, 880, |x, y| {
            let (dx, dy) = (f64::from(x) - 315.0, f64::from(y) - 440.0);
            if dx.hypot(dy) < 150.0 { image::Rgba([20, 20, 60, 255]) } else { image::Rgba([212, 175, 55, 255]) }
        })
        .save(&image)
        .unwrap();
        let mut p = Project::default();
        p.cards.push(project::CardEntry::from_image(&image));
        let file = dir.join("gold.mtgproxy");
        p.save(&file).unwrap();
        let f = file.to_str().unwrap();
        assert!(is_command(&s(&["texture", f])));
        assert_eq!(run(&s(&["texture", f, "--dry-run"])), 1, "not textured yet");
        assert_eq!(run(&s(&["texture", f, "--look", "shiny", "--dry-run"])), 1);
        let svg = dir.join("grooves.svg");
        assert_eq!(run(&s(&["texture", f, "--look", "gold", "--dry-run", "--svg", svg.to_str().unwrap()])), 0);
        assert!(std::fs::read_to_string(&svg).unwrap().contains("<path d=\"M"));
        assert_eq!(Project::load(&file).unwrap().texture, Some(Texture::gleaming_gold()), "the look is saved");
        assert_eq!(run(&s(&["texture", f, "--sheet", "2", "--dry-run"])), 1, "no second sheet");
        assert_eq!(run(&s(&["texture", f, "--cut-foil", "--dry-run"])), 1, "a laminate is cut with the sheet");
        let swatch = dir.join("swatch.svg");
        assert_eq!(run(&s(&["texture", f, "--test-press", "--dry-run", "--svg", swatch.to_str().unwrap()])), 0);
        assert!(std::fs::read_to_string(&swatch).unwrap().contains("<path d=\"M"));
        assert!(USAGE.contains("--test-press"));
        assert_eq!(run(&s(&["texture", f, "--foil", "glitter", "--dry-run"])), 1);
        assert_eq!(run(&s(&["texture", f, "--foil", "sparkle-laminate", "--dry-run"])), 0);
        assert_eq!(Project::load(&file).unwrap().texture.unwrap().foil, Foil::SparkleLaminate);
        assert_eq!(run(&s(&["texture", f, "--cut-foil", "--dry-run"])), 1, "a laminate is cut with the sheet");
        // How the foil went on before there was a choice still does.
        assert_eq!(run(&s(&["texture", f, "--foil", "sticker", "--dry-run"])), 0);
        assert_eq!(Project::load(&file).unwrap().texture, Some(Texture { foil: Foil::GoldMirror, ..Texture::gleaming_gold() }));
        assert_eq!(run(&s(&["texture", f, "--foil", "holo-card", "--dry-run"])), 0);
        assert_eq!(run(&s(&["texture", f, "--look", "foil", "--dry-run"])), 0);
        assert_eq!(Project::load(&file).unwrap().texture, Some(Texture { foil: Foil::HoloCard, ..Texture::textured_foil() }), "the foil stays");
        assert!(is_command(&s(&["foils"])));
        assert_eq!(run(&s(&["foils"])), 0);
        assert_eq!(run(&s(&["texture", f, "--cut-foil", "--dry-run", "--svg", svg.to_str().unwrap()])), 0);
        assert_eq!(run(&s(&["texture", f, "--look", "off"])), 0);
        assert_eq!(Project::load(&file).unwrap().texture, None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_printed_design_makes_its_page_and_is_cut_where_it_printed() {
        let dir = std::env::temp_dir().join(format!("cli-print-design-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Project::new_design();
        if let Some(d) = &mut p.design {
            d.material = crate::design::Material { w: 210.0, h: 297.0 };
            let id = d.add(crate::design::Shape::new(crate::design::Basic::Star.kind(), (100.0, 120.0)));
            d.get_mut(id).unwrap().print = true;
            d.add(crate::design::Shape::new(crate::design::Basic::Circle.kind(), (100.0, 200.0)));
        }
        let file = dir.join("stars.mcdesign");
        p.save(&file).unwrap();
        let pdf = dir.join("stars.pdf");
        assert_eq!(run(&s(&["pdf", file.to_str().unwrap(), pdf.to_str().unwrap()])), 0);
        let text = String::from_utf8_lossy(&std::fs::read(&pdf).unwrap()).into_owned();
        assert!(text.contains("/MediaBox [0 0 595.27") && text.contains("/Subtype /Image"), "A4 with the star on it");
        let svg = dir.join("stars.svg");
        assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--dry-run", "--svg", svg.to_str().unwrap()])), 0);
        let drawn = std::fs::read_to_string(&svg).unwrap();
        assert!(drawn.contains("width=\"210.000mm\"") && drawn.contains("fill=\"black\""), "the page and its marks: {drawn}");
        assert_eq!(drawn.matches("<path").count(), Settings::load().cut.passes.max(1) as usize * 2, "both shapes are cut");
        // On the 12 × 12 in material, there's no page to print on.
        if let Some(d) = &mut p.design {
            d.material = crate::design::Material::default();
        }
        p.save(&file).unwrap();
        assert_eq!(run(&s(&["pdf", file.to_str().unwrap(), pdf.to_str().unwrap()])), 1);
        assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--dry-run"])), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_design_printed_over_pages_prints_them_all_and_cuts_the_page_asked_for() {
        let dir = std::env::temp_dir().join(format!("cli-pages-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Project::new_design();
        if let Some(d) = &mut p.design {
            d.material = crate::design::Material { w: 215.9, h: 279.4 };
            d.pages = 2;
            let along = crate::design::pages::pitch(d);
            for (kind, at, print) in [
                (crate::design::Basic::Star.kind(), (100.0, 120.0), true),
                (crate::design::Basic::Heart.kind(), (along + 60.0, 200.0), true),
                (crate::design::Basic::Circle.kind(), (along + 150.0, 60.0), false),
            ] {
                let id = d.add(crate::design::Shape::new(kind, at));
                d.get_mut(id).unwrap().print = print;
            }
        }
        let file = dir.join("pages.mcdesign");
        p.save(&file).unwrap();
        let f = file.to_str().unwrap();
        // Both pages in one PDF, each with its own marks; or one of them.
        let pdf = dir.join("pages.pdf");
        assert_eq!(run(&s(&["pdf", f, pdf.to_str().unwrap()])), 0);
        let text = String::from_utf8_lossy(&std::fs::read(&pdf).unwrap()).into_owned();
        assert!(text.contains("/Count 2") && text.matches("/Subtype /Image").count() == 2, "both pages");
        assert_eq!(run(&s(&["pdf", f, pdf.to_str().unwrap(), "--page", "2"])), 0);
        let text = String::from_utf8_lossy(&std::fs::read(&pdf).unwrap()).into_owned();
        assert!(text.contains("/Count 1") && text.contains("page 2 of 2"));
        assert_eq!(run(&s(&["pdf", f, pdf.to_str().unwrap(), "--page", "3"])), 1);
        // Each page cut on its own, by its marks: the heart and circle are page 2's.
        let svg = dir.join("pages.svg");
        let passes = Settings::load().cut.passes.max(1) as usize;
        let paths = |page: &str| {
            assert_eq!(run(&s(&["cut", f, "--page", page, "--dry-run", "--svg", svg.to_str().unwrap()])), 0, "page {page}");
            let drawn = std::fs::read_to_string(&svg).unwrap();
            assert!(drawn.contains("width=\"215.900mm\"") && drawn.contains("fill=\"black\""), "the page and its marks");
            drawn.matches("<path").count()
        };
        assert_eq!((paths("1"), paths("2")), (passes, 2 * passes));
        assert_eq!(run(&s(&["cut", f, "--dry-run", "--svg", svg.to_str().unwrap()])), 0, "page 1 unless it says");
        assert_eq!(std::fs::read_to_string(&svg).unwrap().matches("<path").count(), passes);
        for wrong in ["3", "0", "two"] {
            assert_eq!(run(&s(&["cut", f, "--page", wrong, "--dry-run"])), 1, "{wrong}");
        }
        assert_eq!(page_number("2", 3), Ok(1));
        assert!(page_number("0", 3).is_err() && page_number("two", 3).is_err() && page_number("2", 1).is_err());
        // A design on one page is still cut whole; it has no page 2.
        if let Some(d) = &mut p.design {
            d.pages = 1;
            d.shapes.truncate(1);
        }
        p.save(&file).unwrap();
        assert_eq!(run(&s(&["cut", f, "--page", "1", "--dry-run"])), 0);
        assert_eq!(run(&s(&["cut", f, "--page", "2", "--dry-run"])), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_sticker_sheet_is_kiss_cut_then_cut_out() {
        let dir = std::env::temp_dir().join(format!("cli-stickers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Project::new_design();
        if let Some(d) = &mut p.design {
            d.material = crate::design::Material { w: 215.9, h: 279.4 };
            let id = d.add(crate::design::Shape::new(crate::design::Basic::Heart.kind(), (100.0, 120.0)));
            d.get_mut(id).unwrap().print = true;
            d.stickers = Some(crate::design::sticker::Stickers { sheet: crate::design::sticker::Sheet::Around, ..Default::default() });
        }
        let file = dir.join("stickers.mcdesign");
        p.save(&file).unwrap();
        let svg = dir.join("stickers.svg");
        assert_eq!(run(&s(&["cut", file.to_str().unwrap(), "--dry-run", "--svg", svg.to_str().unwrap()])), 0);
        let drawn = std::fs::read_to_string(&svg).unwrap();
        let cut = Settings::load().cut;
        let (kiss, full) = (cut.kiss.passes.max(1) as usize, cut.passes.max(1) as usize);
        assert_eq!(drawn.matches("<path").count(), kiss + full, "the heart kiss-cut, then the sheet round it");
        let pdf = dir.join("stickers.pdf");
        assert_eq!(run(&s(&["pdf", file.to_str().unwrap(), pdf.to_str().unwrap()])), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_cut_takes_its_material_or_the_one_named() {
        assert!(is_command(&s(&["materials"])));
        assert_eq!(run(&s(&["materials"])), 0);
        let mut settings = Settings::default();
        use_material(&mut settings, Some("textured CARD stock"), Some("vinyl")).unwrap();
        assert_eq!((settings.cut.depth, settings.cut.force, settings.cut.passes), (8, 32, 2), "the one named wins");
        let mut settings = Settings::default();
        use_material(&mut settings, None, Some("vinyl")).unwrap();
        assert_eq!((settings.cut.depth, settings.cut.force, settings.cut.passes), (1, 8, 1));
        let mut settings = Settings::default();
        use_material(&mut settings, None, Some("a material since forgotten")).unwrap();
        assert_eq!(settings.cut, crate::cutter::gpgl::CutSettings::default());
        assert!(use_material(&mut settings, Some("cheese"), None).is_err());
        assert_eq!(run(&s(&["test-cut", "--material", "felt", "--dry-run"])), 0);
        assert_eq!(run(&s(&["test-cut", "--material", "cheese", "--dry-run"])), 1);
        assert_eq!(run(&s(&["test-cut", "--material", "sticker-paper", "--kiss", "--dry-run"])), 0);
        assert!(USAGE.contains("[--kiss]"));
        // A card project cut as a material of its own, rather than as the paper is.
        let mut settings = Settings::default();
        settings.print.paper.material = Some("card-stock".into());
        let mut p = Project::default();
        assert_eq!(card_material(&p, &settings).as_deref(), Some("card-stock"));
        p.cut_material = Some("card-stock-laminated".into());
        assert_eq!(card_material(&p, &settings).as_deref(), Some("card-stock-laminated"));
    }

    #[test]
    fn a_pdf_cuts_from_the_command_line() {
        let dir = std::env::temp_dir().join(format!("cli-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Project::new_design();
        if let Some(d) = &mut p.design {
            d.add(crate::design::Shape::new(crate::design::Basic::Heart.kind(), (60.0, 60.0)));
        }
        let pdf = dir.join("heart.pdf");
        std::fs::write(&pdf, crate::design::export::pdf(p.design.as_ref().unwrap(), "Heart")).unwrap();
        let (file, svg) = (pdf.to_str().unwrap(), dir.join("cut.svg"));
        assert_eq!(run(&s(&["cut", file, "--dry-run", "--svg", svg.to_str().unwrap()])), 0);
        assert!(std::fs::read_to_string(&svg).unwrap().contains("<path d=\"M"));
        assert_eq!(run(&s(&["cut", file, "--dry-run", "--page", "1"])), 0);
        assert_eq!(run(&s(&["cut", file, "--dry-run", "--page", "2"])), 1, "it has one page");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_design_exports_from_the_command_line() {
        let dir = std::env::temp_dir().join(format!("cli-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Project::new_design();
        if let Some(d) = &mut p.design {
            d.material = crate::design::Material { w: 101.6, h: 152.4 };
            d.add(crate::design::Shape::new(crate::design::Basic::Heart.kind(), (50.0, 60.0)));
        }
        let file = dir.join("heart.mcdesign");
        p.save(&file).unwrap();
        let path = |name: &str| dir.join(name).to_str().unwrap().to_owned();
        let design = file.to_str().unwrap();
        for out in ["heart.svg", "heart.dxf", "heart.pdf"] {
            assert_eq!(run(&s(&["export", design, &path(out)])), 0, "{out}");
        }
        assert!(std::fs::read_to_string(dir.join("heart.svg")).unwrap().contains(r#"width="101.6mm" height="152.4mm""#));
        assert!(std::fs::read_to_string(dir.join("heart.dxf")).unwrap().contains("POLYLINE"));
        assert!(std::fs::read(dir.join("heart.pdf")).unwrap().starts_with(b"%PDF"));
        assert_eq!(run(&s(&["export", design, &path("heart.png"), "--dpi", "100"])), 0);
        let png = image::open(dir.join("heart.png")).unwrap();
        assert_eq!((png.width(), png.height()), (400, 600), "4 × 6 inches at 100 dpi");
        assert_eq!(run(&s(&["export", design, &path("heart.txt")])), 1, "not a format it knows");
        assert_eq!(run(&s(&["export", design, &path("heart.png"), "--dpi", "lots"])), 1);
        assert_eq!(run(&s(&["export", design])), 1, "nowhere to write it");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn calibrate_checks_its_readings() {
        // Each of these stops before the settings are touched.
        assert_eq!(run(&s(&["calibrate", "0.5,0"])), 1);
        assert_eq!(run(&s(&["calibrate", "a,b", "0,0", "0,0", "0,0", "0,0"])), 1);
        assert_eq!(run(&s(&["calibrate", "-4,0", "4,0", "0,0", "-4,0", "4,0"])), 1, "too far apart to be printer error");
        assert_eq!(run(&s(&["calibrate", "--paper", "tabloid", "--reset"])), 1);
    }

    #[test]
    fn a_cutter_paired_over_bluetooth_is_listed_and_cuts_from_the_command_line() {
        use crate::cutter::bluetooth::{self, fake};
        let sys = std::sync::Arc::new(fake::FakeSystem::alpha());
        let search = bluetooth::pretend(sys.clone(), cutter::find_cutters);
        assert_eq!(cutter_lines(&search, None), ["Cutters:", "  Cameo 5 Alpha (Bluetooth: CAMEO 5 ALPHA-728461C)"]);
        // Not paired: listed, with what to do about it, and nothing cuts.
        sys.survey.lock().unwrap().cutters[0].paired = false;
        let lines = cutter_lines(&bluetooth::pretend(sys.clone(), cutter::find_cutters), None);
        assert!(lines[2].contains("Pair it in your system's Bluetooth settings"), "{lines:?}");
        sys.survey.lock().unwrap().cutters[0].paired = true;
        // Bluetooth off.
        sys.survey.lock().unwrap().powered = false;
        let lines = cutter_lines(&bluetooth::pretend(sys.clone(), cutter::find_cutters), None);
        assert!(lines[0].starts_with("Cutters: none found. Bluetooth is off"), "{lines:?}");
        sys.survey.lock().unwrap().powered = true;

        let dir = std::env::temp_dir().join(format!("cli-bluetooth-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Project::new_design();
        if let Some(d) = &mut p.design {
            d.add(crate::design::Shape::new(crate::design::Basic::Heart.kind(), (60.0, 60.0)));
        }
        let file = dir.join("heart.mcdesign");
        p.save(&file).unwrap();
        assert_eq!(bluetooth::pretend(sys.clone(), || run(&s(&["cut", file.to_str().unwrap()]))), 0);
        let cutter = sys.cutter.lock().unwrap();
        let sent = String::from_utf8_lossy(&cutter.commands).into_owned();
        assert!(sent.contains("\x03D") && sent.ends_with("TB50,0\x03"), "{sent:?}");
        assert!(cutter.written_to(fake::WRITE_VALUE).iter().all(|w| w.len() <= 20));
        drop(cutter);
        // Without the cutter, the cut says why.
        sys.survey.lock().unwrap().cutters.clear();
        assert_eq!(bluetooth::pretend(sys, || run(&s(&["cut", file.to_str().unwrap()]))), 1);
        std::fs::remove_dir_all(&dir).ok();
    }
}
