//! The window: the craft shell (top bar, canvas, inspector, status bar) around the print-and-cut
//! workflow. Cards → Print → Cut are the three task tabs in the top bar.

mod access;
mod assets;
mod canvas;
mod commands;
mod design;
mod dialogs;
mod doc;
mod figures;
mod grooves;
mod history;
mod inspector;
mod jobs;
mod keyboard;
mod materials;
mod measure;
mod offline;
mod playtest;
mod printings;
mod search;
mod setup;
#[cfg(test)]
mod speed;
mod stock;
mod thumbs;
mod updates;
mod walk;

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use egui::{Rect, Ui, UiBuilder, vec2};

use craft_ui::tokens::{space, type_size};
use craft_ui::{Palette, PaletteItem, Toast, Toasts, Variant};

use crate::cutpaths::Correction;
use crate::cutter::{self, CutJob, CutterInfo, DryRunTransport, Progress};
use crate::layout::{PageLayout, compute_layout};
use crate::pdf::{Flip, Sides};
use crate::printing::{self, Printers};
use crate::project::{self, CardEntry, Project, SheetMarks};
use crate::settings::Settings;
use crate::{backalign, calibration, deck, import, pdf, scryfall};
use commands::{COMMANDS, Mode};
use doc::Doc;
use jobs::{DialogPurpose, Jobs, Msg};
use thumbs::Thumbs;

pub const APP_NAME: &str = "MagicCraft";
const APP_ID: &str = "magiccraft";
/// The job that makes a low-ink copy, as the status bar names it.
const LOW_INK_JOB: &str = "Making a low-ink copy";
/// Stands for the standard card back before it's downloaded.
const STANDARD_BACK: &str = "<standard card back>";
const TOP_BAR_H: f32 = 48.0;
const STATUS_H: f32 = 28.0;
const INSPECTOR_W: f32 = 360.0;
const IMAGE_EXTENSIONS: [&str; 8] = ["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"];

/// The "Add cards" dialog.
pub(crate) struct AddDialog {
    pub doc: u64,
    pub text: String,
    /// The cubes of the Cube Cobra profile the text was a link to, once looked up.
    pub profile: Option<(String, import::CubeProfile)>,
}

/// Headless screenshots for docs and design review: set MTGPP_SCREENSHOT to a PNG path.
struct Screenshot {
    path: PathBuf,
    frame: u32,
    requested: bool,
}

pub struct App {
    settings: Settings,
    settings_changed_at: Option<f64>,
    docs: Vec<Doc>,
    active: usize,
    closed: Option<Doc>,
    next_doc_id: u64,
    /// The project that collects cards to print again, once there is one.
    reprint_doc: Option<u64>,
    /// The export card list dialog is open.
    export_open: bool,
    /// The cards you own, to leave out when finding cards (none in tests).
    collection: Option<crate::collection::Collection>,
    /// The Combine projects dialog: each open project by id, and whether it's ticked.
    combine: Option<Vec<(u64, bool)>>,
    /// How the active project's deck has changed, while the user decides what to do about it.
    deck_changes: Option<DeckChangesDialog>,
    /// The Make a card dialog, while it's open.
    make_card: Option<playtest::MakeCard>,
    /// The colour measurement dialog, when it's open.
    measure: Option<measure::Measure>,
    /// The paper last removed, to bring back.
    removed_paper: Option<printing::Paper>,
    home: bool,
    mode: Mode,
    palette: Palette,
    toasts: Toasts,
    jobs: Jobs,
    thumbs: Thumbs,
    /// The textured foil's grooves on the sheet on show.
    grooves: grooves::Grooves,
    /// Set to let a cut waiting after the marks go on.
    go_on: Arc<AtomicBool>,
    /// The cut is waiting after the marks, for the sticky note to come off.
    marks_found: bool,
    printers: Option<Result<Printers, String>>,
    /// What CUPS says about the printer printed to (its queue name, then the answer).
    printer_info: Option<(String, Result<printing::PrinterInfo, String>)>,
    /// When to ask about the printer again: a little after printing, for its ink levels.
    printer_info_due: Option<f64>,
    cutters: Option<cutter::Search>,
    cutters_checked_at: f64,
    cutter_info: Option<CutterInfo>,
    dry_run: bool,
    /// The tests' stand-in for a cutter: cuts go to a pretend one, as in a dry run, but count as
    /// done, as a real cut's do.
    #[cfg(test)]
    pretend_cutter: bool,
    add_dialog: Option<AddDialog>,
    search: search::Search,
    /// Choosing a card's printing, in the Cards panel.
    picker: Option<printings::Picker>,
    printings_generation: u64,
    settings_open: bool,
    help_open: bool,
    /// The keyboard shortcuts dialog.
    shortcuts_open: bool,
    confirm_quit: bool,
    allow_quit: bool,
    /// The program as it was started, to start again after an update replaces it.
    exe: PathBuf,
    updates_dialog: Option<updates::UpdatesDialog>,
    /// Downloading cards for offline use, and what's downloaded.
    offline: Option<offline::OfflineDialog>,
    /// Where unsaved projects are copied in case of a crash (none in tests), and when they
    /// were last looked at.
    recovery_dir: Option<PathBuf>,
    autosave_checked_at: f64,
    /// What the calibration sheet's rulers read, (X, Y) per target.
    readings: [(f64, f64); 5],
    previous_correction: Option<Correction>,
    last_fit: Option<calibration::Fit>,
    /// Where each cross of the back alignment test landed on its grid, (right, down).
    back_readings: [(f64, f64); 4],
    /// The nudge the test's back was printed with, which its readings are measured from.
    back_test_nudge: Option<(f64, f64)>,
    previous_nudge: Option<(f64, f64)>,
    back_fit: Option<backalign::Fit>,
    /// How much ink each image takes (see [`crate::images::ink_coverage`]), for what a run
    /// costs, and the images already sent to be measured.
    ink: HashMap<PathBuf, f64>,
    ink_asked: HashSet<PathBuf>,
    pending: Vec<String>,
    /// Jobs under way that take from stock once they're done.
    tracked: Vec<stock::Tracked>,
    /// The cut history, and the jobs under way to add to it.
    log: history::Log,
    /// Set up the cutter and printer: the hardware checklist a step at a time.
    walk: walk::Walk,
    screenshot: Option<Screenshot>,
    title: String,
}

/// Where a list of cards comes from.
enum Source {
    Text(String),
    File(PathBuf),
}

/// The changes to a project's deck, and what to do about them.
struct DeckChangesDialog {
    doc: u64,
    changes: project::DeckChanges,
    /// Put the new cards in a project of their own, to print on their own.
    new_project: bool,
    /// Bring the project in line with the deck.
    update: bool,
}

/// What a cut job cuts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CutKind {
    /// The active sheet of the project, found by its registration marks.
    Sheet,
    /// The calibration sheet's targets, found by its registration marks.
    Calibration,
    /// One card outline on blank paper, with no marks: for trying the cutter and blade.
    Test,
    /// A small square kiss-cut on a spare piece, with no marks: for trying the kiss cut.
    TestKiss,
    /// The reference card of the colour chart, found by the chart's registration marks.
    Reference,
    /// The active design, measured from the mat's corner.
    Design,
    /// The textured foil's grooves on the active sheet, pressed by the stylus.
    Texture,
    /// A small swatch of the texture pressed into a spare piece, from the mat's corner.
    TestPress,
    /// The active sheet's cards cut out of foil card stock, from the mat's corner, for stickers.
    FoilCards,
}

/// Whether a cut, once it's done, ticks something off: Try a test cut on Home, or a sheet, a
/// mat, a page or a tile.
fn ticks_off(done: &Msg) -> bool {
    matches!(done, Msg::TestCut { .. } | Msg::SheetCut { sheet: Some(_), .. } | Msg::MatCut { .. } | Msg::TileCut { .. } | Msg::PageCut { .. })
}

/// What to say when a dry run of `what` is done in place of a cut that would tick it off.
fn dry_run_done(kind: CutKind, what: &str) -> String {
    match kind {
        CutKind::Test => "Dry run of the test cut done. Nothing was sent to a cutter, so Try a test cut isn't ticked off.".to_owned(),
        CutKind::TestKiss => "Dry run of the test kiss cut done. Nothing was sent to a cutter, so Try a test cut isn't ticked off.".to_owned(),
        _ => format!("Dry run of {what} done. Nothing was sent to a cutter, so it isn't ticked off."),
    }
}

/// Open the window. Returns the process exit code.
/// Open the app, with the projects `open` in tabs.
pub fn run(open: Vec<PathBuf>) -> i32 {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        // In a Flatpak the window goes by the Flatpak's id, which its desktop file is named after.
        .with_app_id(std::env::var("FLATPAK_ID").unwrap_or_else(|_| APP_ID.to_owned()))
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([900.0, 560.0]);
    if let Some(icon) = assets::app_icon() {
        viewport = viewport.with_icon(icon);
    }
    // Screenshots of what sits below the fold at the usual size.
    if let Some((w, h)) = std::env::var("MTGPP_WINDOW").ok().and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
    }) {
        viewport = viewport.with_inner_size([w, h]);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    let result = eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            crate::design::text::warm_up();
            let mut app = App::new(&cc.egui_ctx, open);
            app.look_for_release(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    );
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("Couldn't open the window: {e}");
            1
        }
    }
}

impl App {
    fn new(ctx: &egui::Context, open: Vec<PathBuf>) -> Self {
        egui_extras::install_image_loaders(ctx);
        craft_ui::fonts::install(ctx, assets::fonts());
        craft_ui::icons::set_painter(ctx, assets::paint_icon);
        let (mut settings, settings_note) = Settings::load_noting();
        if let Some(theme) = std::env::var("MTGPP_APPEARANCE").ok().and_then(|a| craft_ui::Appearance::parse(&a)) {
            settings.theme.appearance = theme;
        }
        let mut app = Self {
            settings,
            settings_changed_at: None,
            docs: Vec::new(),
            active: 0,
            closed: None,
            next_doc_id: 1,
            reprint_doc: None,
            export_open: false,
            combine: None,
            deck_changes: None,
            make_card: None,
            collection: if cfg!(test) { None } else { crate::collection::Collection::load() },
            measure: None,
            removed_paper: None,
            home: true,
            mode: Mode::Cards,
            palette: Palette::default(),
            toasts: Toasts::default(),
            jobs: Jobs::default(),
            thumbs: Thumbs::new(ctx),
            grooves: grooves::Grooves::default(),
            go_on: Arc::new(AtomicBool::new(false)),
            marks_found: false,
            printers: None,
            printer_info: None,
            printer_info_due: None,
            cutters: None,
            cutters_checked_at: f64::NEG_INFINITY,
            cutter_info: None,
            dry_run: false,
            #[cfg(test)]
            pretend_cutter: false,
            add_dialog: None,
            search: search::Search::default(),
            picker: None,
            printings_generation: 0,
            settings_open: false,
            help_open: false,
            shortcuts_open: false,
            confirm_quit: false,
            allow_quit: false,
            exe: std::env::current_exe().unwrap_or_else(|_| PathBuf::from("magiccraft")),
            updates_dialog: None,
            offline: None,
            recovery_dir: if cfg!(test) { None } else { crate::recovery::dir() },
            autosave_checked_at: 0.0,
            readings: [(0.0, 0.0); 5],
            previous_correction: None,
            last_fit: None,
            back_readings: [(0.0, 0.0); 4],
            back_test_nudge: None,
            previous_nudge: None,
            back_fit: None,
            ink: HashMap::new(),
            ink_asked: HashSet::new(),
            pending: Vec::new(),
            tracked: Vec::new(),
            log: history::Log::new(),
            walk: walk::Walk::new(),
            screenshot: std::env::var_os("MTGPP_SCREENSHOT").map(|p| Screenshot { path: p.into(), frame: 0, requested: false }),
            title: String::new(),
        };
        craft_ui::apply(ctx, &app.settings.theme);
        if let Some(note) = settings_note {
            app.toasts.push(Toast::error(note));
        }
        app.recover();
        for path in open {
            if crate::design::import::can_import(&path) || crate::design::papercraft::is_model(&path) {
                // A drawing (or a model to unfold) opens as a new design of its own.
                app.new_design();
                if let Some(doc) = app.docs.get_mut(app.active) {
                    doc.name = path.file_stem().map(|s| s.to_string_lossy().into_owned());
                }
                if let Some(doc) = app.doc().map(|d| d.id) {
                    app.import_file(ctx, doc, &path, 0.0);
                }
                app.home = false;
            } else {
                app.open_project(&path);
            }
        }
        if let Ok(m) = std::env::var("MTGPP_MODE") {
            app.mode = match m.as_str() {
                "print" => Mode::Print,
                "cut" => Mode::Cut,
                _ => Mode::Cards,
            };
        }
        if std::env::var_os("MTGPP_DRY_RUN").is_some() {
            app.dry_run = true;
        }
        app.refresh_printers(ctx);
        app.refresh_cutters(ctx, 0.0);
        app
    }

    /// Look for a newer release in the background as the app starts, unless that's turned off.
    fn look_for_release(&mut self, ctx: &egui::Context) {
        if self.screenshot.is_some() || self.settings.updates.off {
            return;
        }
        self.jobs.quietly(ctx, || Msg::LatestRelease(crate::updates::latest()));
    }

    fn doc(&self) -> Option<&Doc> {
        if self.home { None } else { self.docs.get(self.active) }
    }

    fn doc_mut(&mut self) -> Option<&mut Doc> {
        if self.home { None } else { self.docs.get_mut(self.active) }
    }

    pub(in crate::app) fn doc_by_id(&mut self, id: u64) -> Option<&mut Doc> {
        self.docs.iter_mut().find(|d| d.id == id)
    }

    fn new_doc_id(&mut self) -> u64 {
        let id = self.next_doc_id;
        self.next_doc_id += 1;
        id
    }

    fn add_doc(&mut self, doc: Doc) {
        self.close_walk();
        self.docs.push(doc);
        self.active = self.docs.len() - 1;
        self.home = false;
    }

    fn new_project(&mut self) {
        let mut project = Project::default();
        // New projects start from the last layout used.
        if let Some(d) = self.docs.get(self.active) {
            project.layout = d.project.layout.clone();
        }
        let id = self.new_doc_id();
        self.add_doc(Doc::new(id, project, None));
        self.mode = Mode::Cards;
    }

    /// A new project with the cards of the open projects `ids`, in tab order.
    fn combine_projects(&mut self, ids: &[u64]) {
        let chosen: Vec<&Doc> = self.docs.iter().filter(|d| ids.contains(&d.id)).collect();
        let projects: Vec<&Project> = chosen.iter().map(|d| &d.project).collect();
        let titles: Vec<String> = chosen.iter().map(|d| d.title()).collect();
        let card = projects.first().map(|p| p.layout.card.clone()).unwrap_or_default();
        let mixed = projects.iter().any(|p| p.layout.card != card);
        let project = Project::combine(&projects);
        let id = self.new_doc_id();
        let mut doc = Doc::new(id, project, None);
        doc.name = Some(match titles.as_slice() {
            [a, b] => format!("{a} + {b}"),
            _ => format!("{} projects combined", titles.len()),
        });
        doc.dirty = true;
        let (cards, sheets) = (doc.project.total_cards(), doc.sheets());
        self.add_doc(doc);
        self.mode = Mode::Cards;
        let mut text = format!("Combined {}: {}, {}.", and_list(&titles), plural(cards, "card"), plural(sheets, "sheet"));
        if mixed {
            let label = crate::layout::card_size(&card).map_or(card.clone(), |c| c.label.to_owned());
            text.push_str(&format!(" They don't all use the same card size, so every card prints at {label}."));
        }
        self.toasts.push(Toast::success(text));
    }

    fn open_project(&mut self, path: &Path) {
        if let Some(i) = self.docs.iter().position(|d| d.path.as_deref() == Some(path)) {
            self.active = i;
            self.home = false;
            self.close_walk();
            return;
        }
        let id = self.new_doc_id();
        match Doc::open(id, path) {
            Ok(doc) => {
                self.add_doc(doc);
                self.settings.add_recent(path.to_path_buf());
                self.settings_touched(0.0);
            }
            Err(e) => self.toasts.push(Toast::error(e.to_string())),
        }
    }

    /// Open the unsaved projects a crashed app left behind, still unsaved.
    fn recover(&mut self) {
        let Some(dir) = &self.recovery_dir else { return };
        let found = crate::recovery::take_orphans(dir);
        if found.is_empty() {
            return;
        }
        let mut titles = Vec::new();
        for r in found {
            let id = self.new_doc_id();
            let mut doc = Doc::new(id, r.project, r.path);
            doc.name = r.name;
            doc.dirty = true;
            doc.revision = 1;
            titles.push(doc.title());
            self.add_doc(doc);
        }
        let what = if titles.len() == 1 { "an unsaved project".to_owned() } else { format!("{} unsaved projects", titles.len()) };
        self.toasts.push(Toast::info(format!("The app didn't close properly last time. Opened {what} as it was: {}.", titles.join(", "))));
    }

    /// Every few seconds, copy the projects with unsaved changes where a crash can't reach
    /// them, and drop the copies of those since saved.
    fn autosave(&mut self, ctx: &egui::Context, now: f64) {
        const EVERY: f64 = 5.0;
        let Some(dir) = self.recovery_dir.clone() else { return };
        if now - self.autosave_checked_at < EVERY {
            if self.docs.iter().any(|d| d.dirty && d.autosaved != Some(d.revision)) {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(EVERY));
            }
            return;
        }
        self.autosave_checked_at = now;
        for d in &mut self.docs {
            match (d.dirty, d.autosaved) {
                (true, kept) if kept != Some(d.revision) => {
                    let r = crate::recovery::Recovered { path: d.path.clone(), name: d.name.clone(), project: d.project.clone() };
                    if crate::recovery::write(&dir, d.id, &r).is_ok() {
                        d.autosaved = Some(d.revision);
                    }
                }
                (false, Some(_)) => {
                    crate::recovery::remove(&dir, d.id);
                    d.autosaved = None;
                }
                _ => {}
            }
        }
    }

    fn settings_touched(&mut self, now: f64) {
        self.settings_changed_at.get_or_insert(now);
    }

    fn save_settings_if_due(&mut self, now: f64) {
        if self.settings_changed_at.is_some_and(|t| now - t > 1.0) {
            self.settings_changed_at = None;
            if let Err(e) = self.settings.save() {
                self.toasts.push(Toast::error(format!("Couldn't save settings: {e}")));
            }
        }
    }

    fn refresh_printers(&mut self, ctx: &egui::Context) {
        if self.jobs.is_running("Looking for printers") {
            return;
        }
        self.jobs.spawn(ctx, "Looking for printers", false, |r| {
            r.send(Msg::Printers(printing::list_printers().map_err(|e| e.to_string())));
            Ok(())
        });
    }

    /// The queue printed to: the one chosen, or CUPS's default.
    fn printer_queue(&self) -> Option<String> {
        if !self.settings.print.printer.is_empty() {
            return Some(self.settings.print.printer.clone());
        }
        self.printers.as_ref()?.as_ref().ok()?.default.clone()
    }

    /// Ask CUPS about the printer: its paper types, inks and problems.
    fn refresh_printer_info(&mut self, ctx: &egui::Context) {
        self.printer_info_due = None;
        let Some(queue) = self.printer_queue() else {
            self.printer_info = None;
            return;
        };
        if self.jobs.is_running("Reading the printer") {
            // Ask again once this answer is in.
            self.printer_info_due = Some(ctx.input(|i| i.time) + 1.0);
            return;
        }
        self.jobs.spawn(ctx, "Reading the printer", false, move |r| {
            let info = printing::printer_info(&queue).map_err(|e| e.to_string());
            r.send(Msg::PrinterInfo { queue, info });
            Ok(())
        });
    }

    fn refresh_cutters(&mut self, ctx: &egui::Context, now: f64) {
        if self.jobs.is_running("Looking for the cutter") || self.jobs.is_running("Cutting") {
            return;
        }
        self.cutters_checked_at = now;
        self.jobs.spawn(ctx, "Looking for the cutter", false, |r| {
            r.send(Msg::Cutters(cutter::find_cutters()));
            Ok(())
        });
    }

    /// The setup checklist for Home, unless it's hidden or every step is done.
    fn setup_steps(&self) -> Option<Vec<setup::Step>> {
        if self.settings.setup.hidden {
            return None;
        }
        let steps = self.all_setup_steps();
        (!steps.iter().all(|s| s.done)).then_some(steps)
    }

    /// The setup checklist's steps, hidden or not, done or not.
    fn all_setup_steps(&self) -> Vec<setup::Step> {
        use setup::Found;
        let printer = match &self.printers {
            None => Found::Looking,
            Some(Err(e)) => Found::Failed(format!("Couldn't look for printers: {e}")),
            Some(Ok(p)) => match (self.settings.print.printer.as_str(), &p.default) {
                ("", Some(d)) => Found::Yes(d.clone()),
                ("", None) if !p.names.is_empty() => {
                    Found::Failed("There's no system default printer. Choose which to use in a project's Print panel.".into())
                }
                (chosen, _) if p.names.iter().any(|n| n == chosen) => Found::Yes(chosen.to_owned()),
                _ => Found::No,
            },
        };
        let cutter = match &self.cutters {
            None => Found::Looking,
            Some(search) => match search.pick(self.settings.cutter.as_deref()) {
                Some(c) => c.problem().map_or_else(|| Found::Yes(c.name()), |e| Found::Failed(e.to_string())),
                None if search.bluetooth_off => Found::Failed(search.nothing().to_string()),
                None if !search.problems.is_empty() => Found::Failed(search.problems.join(" ")),
                None => Found::No,
            },
        };
        setup::steps(&self.settings, &printer, &cutter, self.cutting())
    }

    /// The card back's image, when card backs print: your own, or the standard one once
    /// it's downloaded. Stands for the standard back until then.
    fn back_image(&self) -> Option<PathBuf> {
        let b = &self.settings.print.backs;
        b.enabled.then(|| b.image.clone().or_else(scryfall::cached_card_back).unwrap_or_else(|| PathBuf::from(STANDARD_BACK)))
    }

    /// How many pages of solid ink the open project takes, once its images are measured.
    fn ink_estimate(&self) -> Option<f64> {
        let d = self.doc()?;
        let back = self.back_image().and_then(|b| self.ink.get(&b).copied());
        crate::cost::ink_pages(&d.project, &self.settings.print, |p| self.ink.get(p).copied(), back)
    }

    /// Measure the ink of the open project's images not measured yet, when the ink has a
    /// price to estimate with.
    fn measure_ink(&mut self, ctx: &egui::Context) {
        if self.settings.print.ink.set_price <= 0.0 || self.jobs.is_running("Measuring ink") {
            return;
        }
        let Some(d) = self.doc() else { return };
        let wanted: Vec<PathBuf> = d.project.cards.iter().map(|c| c.image.clone()).chain(self.back_image()).collect();
        let todo: Vec<PathBuf> = wanted.into_iter().filter(|p| !self.ink.contains_key(p) && !self.ink_asked.contains(p)).collect();
        if todo.is_empty() {
            return;
        }
        self.ink_asked.extend(todo.iter().cloned());
        self.jobs.spawn(ctx, "Measuring ink", false, move |r| {
            let mut found = Vec::new();
            for p in todo {
                // The standard back, downloaded now if it hasn't been.
                let file = if p == Path::new(STANDARD_BACK) { scryfall::Client::new().card_back().ok() } else { Some(p.clone()) };
                // A missing image prints as a pale placeholder.
                let ink = file.and_then(|f| crate::images::ink_coverage(&f).ok()).unwrap_or(0.1);
                found.push((p, ink));
            }
            r.send(Msg::InkMeasured(found));
            Ok(())
        });
    }

    /// Tick off a step of the setup checklist.
    fn setup_done(&mut self, now: f64, step: impl FnOnce(&mut crate::settings::Setup) -> &mut bool) {
        let done = step(&mut self.settings.setup);
        if !*done {
            *done = true;
            self.settings_touched(now);
        }
    }

    /// The layout the calibration sheet uses: the open project's, or Letter.
    fn calibration_layout(&self) -> Result<PageLayout, String> {
        let s = self.docs.get(self.active).map(|d| d.project.layout.clone()).unwrap_or_default();
        compute_layout(&s).map_err(|e| e.0)
    }

    fn cutting(&self) -> bool {
        self.jobs.is_running("Cutting")
    }

    /// A cut waits after reading the marks.
    fn waiting_after_marks(&self) -> bool {
        self.marks_found && self.cutting()
    }

    // ---- commands ----

    /// Whether a command can run now: as the palette shows it, and for its shortcut.
    fn command_enabled(&self, id: &str) -> bool {
        if let Some(enabled) = self.design_command_enabled(id) {
            return enabled;
        }
        // A design has no cards, sheets or sheet printing of the card kind.
        if self.designing()
            && (id.starts_with("cards.")
                || id.starts_with("print.")
                || id.starts_with("sheet.")
                || matches!(id, "file.export" | "cut.sheet" | "cut.texture" | "cut.test_press" | "cut.foil_cards"))
        {
            return false;
        }
        let has_doc = self.doc().is_some();
        let has_cards = self.doc().is_some_and(|d| !d.project.cards.is_empty());
        let spots = self.doc().map_or(0, |d| d.project.empty_spots());
        match id {
            "file.save" | "file.save_as" | "file.close" | "cards.add_deck" | "cards.add_images" | "cards.import_file" => has_doc,
            "file.export" | "print.print" | "cards.clear" => has_cards,
            "file.combine" => self.docs.iter().filter(|d| !d.project.is_design()).count() >= 2,
            "cards.forget_collection" => self.collection.is_some(),
            "cut.sheet" => has_cards && !self.cutting(),
            "cut.texture" | "cut.test_press" => has_cards && self.doc().is_some_and(|d| d.project.texture.is_some()) && !self.cutting(),
            "cut.foil_cards" => {
                has_cards
                    && self.doc().is_some_and(|d| d.project.texture.as_ref().is_some_and(|t| t.foil.method() == crate::texture::Method::Sticker))
                    && !self.cutting()
            }
            "cut.design" => self.designing() && !self.cutting(),
            "cut.test" | "cut.test_kiss" | "cut.calibration_cut" => !self.cutting(),
            "cut.go_on" => self.waiting_after_marks(),
            "cards.add_tokens" => has_cards && !self.jobs.is_running("Finding tokens"),
            "cards.make_card" => has_doc,
            "cards.low_ink_copy" => has_cards && !self.jobs.is_running(LOW_INK_JOB),
            "cards.edit_card" => self.doc().is_some_and(|d| d.selected.and_then(|i| d.project.cards.get(i)).is_some_and(|c| c.playtest.is_some())),
            "cards.check_deck" => self.doc().is_some_and(|d| d.project.source.is_some()) && !self.jobs.is_running("Looking at the deck"),
            "cards.fill_tokens" => spots > 0 && !self.jobs.is_running("Finding tokens"),
            "cards.fill_reprints" => spots > 0 && self.reprints_waiting() > 0,
            "cards.fill_copies" => spots > 0 && self.doc().is_some_and(|d| d.selected.is_some()),
            "cards.export_list" => has_cards,
            "print.sheet" | "print.range" | "print.color_test" => has_cards,
            "print.backs" | "print.backs_sheet" | "print.backs_range" => {
                has_cards && self.settings.print.prints_backs(self.doc().is_some_and(|d| d.project.has_two_sided()))
            }
            "print.reset_color" => !self.settings.print.paper.color.sliders_at_zero(),
            "print.forget_measurement" => self.settings.print.paper.color.measured.is_some(),
            "print.remove_paper" => !self.settings.print.papers.is_empty(),
            "print.restore_paper" => self.removed_paper.is_some(),
            "cut.stop" => self.cutting(),
            "app.show_setup" => self.settings.setup.hidden,
            "cut.dry_run" => !self.cutting(),
            "app.hide_setup" => !self.settings.setup.hidden,
            "cards.remove" | "cards.replace_image" | "cards.reprint" => self.doc().is_some_and(|d| d.selected.is_some()),
            "cards.open_reprints" => self.reprint_doc.is_some_and(|id| self.docs.iter().any(|d| d.id == id)),
            "cards.choose_printing" => {
                self.doc().is_some_and(|d| d.selected.and_then(|i| d.project.cards.get(i)).is_some_and(printings::has_printings))
            }
            "cards.choose_printings" => self.doc().is_some_and(|d| d.project.cards.iter().any(|c| c.default_printing)),
            "edit.undo" => self.doc().is_some_and(Doc::can_undo),
            "edit.delete" => self.doc().is_some_and(|d| d.selected.is_some()),
            "edit.redo" => self.doc().is_some_and(Doc::can_redo),
            "app.next_tab" | "app.prev_tab" => !self.docs.is_empty(),
            "mode.cards" | "mode.print" | "mode.cut" => {
                self.docs.is_empty() || Mode::ALL.into_iter().find(|m| m.command() == id).is_some_and(|m| self.modes().contains(&m))
            }
            "sheet.next" => self.doc().is_some_and(|d| d.sheet + 1 < d.sheets()),
            "sheet.prev" => self.doc().is_some_and(|d| d.sheet > 0),
            _ => true,
        }
    }

    fn palette_items(&self) -> Vec<PaletteItem> {
        let mut items: Vec<PaletteItem> = COMMANDS
            .iter()
            .map(|c| {
                let enabled = self.command_enabled(c.id);
                let mut item = PaletteItem::command(c.id, c.label).detail(c.detail).keywords(c.keywords).enabled(enabled);
                if let Some(i) = c.icon {
                    item = item.icon(i);
                }
                if let Some(s) = c.shortcut {
                    item = item.shortcut(format_shortcut(&s));
                }
                item
            })
            .collect();
        for (i, p) in self.settings.recent.iter().enumerate() {
            let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            items.push(
                PaletteItem::command(format!("recent.{i}"), name)
                    .detail(p.parent().map(|d| d.display().to_string()).unwrap_or_default())
                    .kind(craft_ui::PaletteItemKind::File),
            );
        }
        items.extend(self.library_items());
        items
    }

    fn run(&mut self, ctx: &egui::Context, id: &str) {
        let now = ctx.input(|i| i.time);
        if self.run_design(ctx, id) {
            return;
        }
        match id {
            "edit.delete" => self.pending.push("cards.remove".into()),
            "file.new" => self.new_project(),
            "cards.import_collection" => self.jobs.dialog(ctx, DialogPurpose::ImportCollection, || {
                rfd::FileDialog::new()
                    .set_title("Import your collection")
                    .add_filter("Card list", &import::LIST_EXTENSIONS)
                    .pick_file()
                    .into_iter()
                    .collect()
            }),
            "cards.forget_collection" => match crate::collection::Collection::remove() {
                Ok(()) => {
                    self.collection = None;
                    self.toasts.push(Toast::info("Forgot your collection."));
                }
                Err(e) => self.toasts.push(Toast::error(e)),
            },
            "file.combine" => {
                if self.docs.len() >= 2 {
                    self.combine = Some(self.docs.iter().filter(|d| !d.project.is_design()).map(|d| (d.id, !d.project.cards.is_empty())).collect());
                }
            }
            "file.open" => self.jobs.dialog(ctx, DialogPurpose::OpenProject, || {
                rfd::FileDialog::new()
                    .set_title("Open project")
                    .add_filter("Projects and designs", &[project::EXTENSION, crate::design::EXTENSION])
                    .pick_file()
                    .into_iter()
                    .collect()
            }),
            "file.save" => self.save(ctx, false),
            "file.save_as" => self.save_as(ctx, false),
            "file.export" => {
                if let Some(d) = self.doc().filter(|d| !d.project.cards.is_empty()) {
                    let (doc, name) = (d.id, format!("{}.pdf", d.title()));
                    self.jobs.dialog(ctx, DialogPurpose::SavePdf { doc }, move || {
                        rfd::FileDialog::new()
                            .set_title("Save sheets as PDF")
                            .set_file_name(name)
                            .add_filter("PDF", &["pdf"])
                            .save_file()
                            .into_iter()
                            .collect()
                    });
                }
            }
            "file.close" => self.close_active(),
            "file.reopen" => {
                if let Some(d) = self.closed.take() {
                    self.add_doc(d);
                }
            }
            "app.home" => {
                self.home = true;
                self.close_walk();
            }
            "app.next_tab" => {
                self.close_walk();
                self.next_tab(false);
            }
            "app.prev_tab" => {
                self.close_walk();
                self.next_tab(true);
            }
            "edit.undo" => {
                if let Some(d) = self.doc_mut() {
                    d.undo();
                }
            }
            "edit.redo" => {
                if let Some(d) = self.doc_mut() {
                    d.redo();
                }
            }
            "mode.cards" | "mode.print" | "mode.cut" => {
                self.close_walk();
                self.mode = Mode::ALL.into_iter().find(|m| m.command() == id).unwrap_or_default();
                if self.docs.is_empty() {
                    self.new_project();
                }
                self.home = false;
                if self.mode == Mode::Cut {
                    self.refresh_cutters(ctx, now);
                }
            }
            "cards.add_deck" | "cards.add" => {
                if self.doc().is_none() {
                    self.new_project();
                }
                if let Some(d) = self.doc() {
                    self.add_dialog = Some(AddDialog { doc: d.id, text: String::new(), profile: None });
                }
            }
            "cards.search" => {
                if self.doc().is_none() {
                    self.new_project();
                }
                self.home = false;
                self.mode = Mode::Cards;
                self.search.focus = true;
            }
            "cards.add_images" => {
                if self.doc().is_none() {
                    self.new_project();
                }
                if let Some(doc) = self.doc().map(|d| d.id) {
                    self.jobs.dialog(ctx, DialogPurpose::AddImages { doc }, || {
                        rfd::FileDialog::new().set_title("Add card images").add_filter("Images", &IMAGE_EXTENSIONS).pick_files().unwrap_or_default()
                    });
                }
            }
            "cards.import_file" => {
                if self.doc().is_none() {
                    self.new_project();
                }
                if let Some(doc) = self.doc().map(|d| d.id) {
                    self.jobs.dialog(ctx, DialogPurpose::ImportList { doc }, || {
                        rfd::FileDialog::new()
                            .set_title("Import a card list")
                            .add_filter("Card lists", &import::LIST_EXTENSIONS)
                            .pick_file()
                            .into_iter()
                            .collect()
                    });
                }
            }
            "cards.remove" => {
                if let Some(e) = self.doc().and_then(|d| d.selected) {
                    self.remove_card(e);
                }
            }
            "cards.choose_printing" => {
                if let Some(e) = self.doc().and_then(|d| d.selected) {
                    self.open_picker(ctx, e, false);
                }
            }
            "cards.choose_printings" => self.choose_default_printings(ctx),
            "cards.replace_image" => {
                if let Some((doc, entry)) = self.doc().and_then(|d| Some((d.id, d.selected?))) {
                    self.jobs.dialog(ctx, DialogPurpose::ReplaceImage { doc, entry }, || {
                        rfd::FileDialog::new()
                            .set_title("Choose the card image")
                            .add_filter("Images", &IMAGE_EXTENSIONS)
                            .pick_file()
                            .into_iter()
                            .collect()
                    });
                }
            }
            "cards.clear" => {
                if let Some(d) = self.doc_mut().filter(|d| !d.project.cards.is_empty()) {
                    d.edit(|p| p.cards.clear());
                    self.toasts.push(Toast::undo("Removed all cards"));
                }
            }
            "sheet.next" => {
                if let Some(d) = self.doc_mut() {
                    d.sheet = (d.sheet + 1).min(d.sheets().saturating_sub(1));
                }
            }
            "sheet.prev" => {
                if let Some(d) = self.doc_mut() {
                    d.sheet = d.sheet.saturating_sub(1);
                }
            }
            "print.print" => self.print(ctx, Sides::Fronts, None),
            "print.sheet" => self.print(ctx, Sides::Fronts, self.doc().map(|d| d.sheet..d.sheet + 1)),
            "print.range" => self.print(ctx, Sides::Fronts, self.doc().map(Doc::print_range)),
            "print.backs" => self.print(ctx, Sides::Backs, None),
            "print.backs_sheet" => self.print(ctx, Sides::Backs, self.doc().map(|d| d.sheet..d.sheet + 1)),
            "print.backs_range" => self.print(ctx, Sides::Backs, self.doc().map(Doc::print_range)),
            "print.color_test" => self.print_color_test(ctx),
            "print.reset_color" => {
                let c = &mut self.settings.print.paper.color;
                if !c.sliders_at_zero() {
                    (c.brightness, c.contrast, c.saturation) = (0, 0, 0);
                    let kept = if c.measured.is_some() { " The measurement is kept." } else { "" };
                    self.settings_touched(now);
                    self.toasts.push(Toast::info(format!("Brightness, contrast and saturation set back to 0.{kept}")));
                }
            }
            "print.measure" => self.open_measure(ctx),
            "print.forget_measurement" => {
                let p = &mut self.settings.print.paper;
                if p.color.measured.is_some() {
                    p.color.measured = None;
                    p.measured = None;
                    let name = p.name.clone();
                    self.settings_touched(now);
                    self.toasts.push(Toast::info(format!("Forgot the measured colour for {name}.")));
                }
            }
            "print.remove_paper" => {
                let old = self.settings.print.paper.clone();
                if self.settings.print.remove_paper() {
                    let now_in = self.settings.print.paper.name.clone();
                    self.toasts.push(
                        Toast::info(format!("Forgot {}. {now_in} is in the printer now.", old.name)).with_action("Undo", "print.restore_paper"),
                    );
                    self.removed_paper = Some(old);
                    self.settings_touched(now);
                }
            }
            "print.restore_paper" => {
                if let Some(p) = self.removed_paper.take() {
                    let print = &mut self.settings.print;
                    let current = std::mem::replace(&mut print.paper, p);
                    print.papers.push(current);
                    self.settings_touched(now);
                }
            }
            "print.add_paper" => {
                let name = self.settings.print.add_paper();
                self.settings_touched(now);
                self.toasts.push(Toast::info(format!("Added {name}. Name it and set its paper type in the Print panel.")));
            }
            "print.back_image" => self.jobs.dialog(ctx, DialogPurpose::BackImage, || {
                rfd::FileDialog::new().set_title("Choose a card back image").add_filter("Images", &IMAGE_EXTENSIONS).pick_file().into_iter().collect()
            }),
            "print.refresh" => self.refresh_printers(ctx),
            "print.refresh_info" => self.refresh_printer_info(ctx),
            "cut.sheet" => self.cut(ctx, CutKind::Sheet),
            "cut.design" => self.cut(ctx, CutKind::Design),
            "cut.texture" => self.cut(ctx, CutKind::Texture),
            "cut.test_press" => self.cut(ctx, CutKind::TestPress),
            "cut.foil_cards" => self.cut(ctx, CutKind::FoilCards),
            "cut.go_on" => {
                self.go_on.store(true, Ordering::Relaxed);
                self.marks_found = false;
            }
            "cut.calibration_cut" => self.cut(ctx, CutKind::Calibration),
            "cut.test" => self.cut(ctx, CutKind::Test),
            "cut.test_kiss" => self.cut(ctx, CutKind::TestKiss),
            "cut.history" => self.log.open = true,
            "cards.add_tokens" => self.add_tokens(ctx, false),
            "cards.check_deck" => self.check_deck(ctx),
            "app.check_updates" => self.check_for_updates(ctx),
            "cards.offline" => self.open_offline(ctx),
            "cards.make_card" => self.open_make_card(false),
            "cards.low_ink_copy" => self.low_ink_copy(ctx),
            "cards.edit_card" => self.open_make_card(true),
            "cards.fill_tokens" => self.add_tokens(ctx, true),
            "cards.fill_reprints" => self.fill_from_reprints(now),
            "cards.fill_copies" => self.fill_with_selected(now),
            "cards.export_list" => self.export_open = self.doc().is_some_and(|d| !d.project.cards.is_empty()),
            "cards.reprint" => self.reprint_selected(now),
            "cards.open_reprints" => {
                if let Some(i) = self.reprint_doc.and_then(|id| self.docs.iter().position(|d| d.id == id)) {
                    self.active = i;
                    self.home = false;
                }
            }
            "cut.stop" => {
                if let Some(r) = self.jobs.running.iter().find(|r| r.label == "Cutting") {
                    r.cancel.store(true, Ordering::Relaxed);
                }
            }
            "cut.refresh" => self.refresh_cutters(ctx, now),
            "cut.calibration_pdf" => {
                let doc = self.doc().map_or(0, |d| d.id);
                self.jobs.dialog(ctx, DialogPurpose::SaveCalibrationPdf { doc }, || {
                    rfd::FileDialog::new()
                        .set_title("Save calibration sheet")
                        .set_file_name("calibration.pdf")
                        .add_filter("PDF", &["pdf"])
                        .save_file()
                        .into_iter()
                        .collect()
                });
            }
            "cut.calibration_print" => self.print_calibration(ctx),
            "print.back_test_front" => self.print_back_test(ctx, Sides::Fronts),
            "print.back_test_back" => self.print_back_test(ctx, Sides::Backs),
            "print.back_test_pdf" => {
                self.jobs.dialog(ctx, DialogPurpose::SaveBackTestPdf, || {
                    rfd::FileDialog::new()
                        .set_title("Save back alignment test")
                        .set_file_name("back alignment test.pdf")
                        .add_filter("PDF", &["pdf"])
                        .save_file()
                        .into_iter()
                        .collect()
                });
            }
            "print.apply_back_readings" => {
                let b = &self.settings.print.backs;
                let current = (b.nudge_x_mm, b.nudge_y_mm);
                match backalign::fit(self.back_test_nudge.unwrap_or(current), &self.back_readings) {
                    Ok(fit) => {
                        self.previous_nudge = Some(current);
                        let b = &mut self.settings.print.backs;
                        (b.nudge_x_mm, b.nudge_y_mm) = fit.nudge;
                        self.back_readings = [(0.0, 0.0); 4];
                        // Another round of readings would be measured from a new test.
                        self.back_test_nudge = None;
                        self.back_fit = Some(fit);
                        self.settings.setup.backs_aligned = true;
                        self.settings_touched(now);
                        let toast = Toast::info(format!("Backs now move {}.", backalign::describe(fit.nudge)));
                        self.toasts.push(toast.with_action("Undo", "print.undo_back_readings"));
                    }
                    Err(e) => self.toasts.push(Toast::error(e)),
                }
            }
            "print.undo_back_readings" => {
                if let Some(n) = self.previous_nudge.take() {
                    let b = &mut self.settings.print.backs;
                    (b.nudge_x_mm, b.nudge_y_mm) = n;
                    self.back_fit = None;
                    self.settings_touched(now);
                }
            }
            "cut.apply_readings" => {
                let current = self.settings.cut.correction();
                let fit = self.calibration_layout().and_then(|l| calibration::fit_readings(&l, &current, &self.readings));
                match fit {
                    Ok(fit) => {
                        self.previous_correction = Some(current);
                        self.settings.cut.set_correction(&fit.correction);
                        self.settings.setup.calibrated = true;
                        self.readings = [(0.0, 0.0); 5];
                        self.last_fit = Some(fit);
                        self.settings_touched(now);
                        let what = if fit.stretched { "Calibration now corrects" } else { "Cuts now move" };
                        let toast = Toast::info(format!("{what} {}.", calibration::describe(&fit.correction)));
                        self.toasts.push(toast.with_action("Undo", "cut.undo_readings"));
                    }
                    Err(e) => self.toasts.push(Toast::error(e)),
                }
            }
            "cut.undo_readings" => {
                if let Some(c) = self.previous_correction.take() {
                    self.settings.cut.set_correction(&c);
                    self.last_fit = None;
                    self.settings_touched(now);
                }
            }
            "cut.reset_calibration" => {
                let current = self.settings.cut.correction();
                if current != Correction::default() {
                    self.previous_correction = Some(current);
                    self.settings.cut.set_correction(&Correction::default());
                    self.last_fit = None;
                    self.settings_touched(now);
                    self.toasts.push(Toast::info("Calibration reset. Cuts follow the marks exactly.").with_action("Undo", "cut.undo_readings"));
                }
            }
            "app.settings" => self.settings_open = true,
            "app.hide_setup" => {
                self.settings.setup.hidden = true;
                self.settings_touched(now);
                self.toasts.push(
                    Toast::info("Setup checklist hidden. Bring it back with Show the setup checklist in the command palette.")
                        .with_action("Undo", "app.show_setup"),
                );
            }
            "app.show_setup" => {
                self.settings.setup.hidden = false;
                self.settings_touched(now);
                self.pending.push("app.home".into());
            }
            "help.workflow" => self.help_open = true,
            "help.walkthrough" => self.open_walk(),
            "help.walkthrough_export" => self.export_walk(ctx),
            "cut.dry_run" => {
                if !self.cutting() {
                    self.dry_run = !self.dry_run;
                }
            }
            "help.shortcuts" => self.shortcuts_open = true,
            "app.text_larger" => egui::gui_zoom::zoom_in(ctx),
            "app.text_smaller" => egui::gui_zoom::zoom_out(ctx),
            "app.text_usual" => ctx.set_zoom_factor(1.0),
            other => {
                if let Some(i) = other.strip_prefix("recent.").and_then(|i| i.parse::<usize>().ok())
                    && let Some(p) = self.settings.recent.get(i).cloned()
                {
                    self.open_project(&p);
                }
            }
        }
    }

    fn save(&mut self, ctx: &egui::Context, then_close: bool) {
        let Some(d) = self.doc_mut() else { return };
        match d.path.clone() {
            Some(path) => match d.save_to(&path) {
                Ok(kept) => {
                    if let Some(kept) = kept {
                        self.toasts.push(Toast::info(crate::project::kept_note(&kept)));
                    }
                    if then_close {
                        self.close_active();
                    }
                }
                Err(e) => self.toasts.push(Toast::error(e.to_string())),
            },
            None => self.save_as(ctx, then_close),
        }
    }

    fn save_as(&mut self, ctx: &egui::Context, then_close: bool) {
        let Some(d) = self.doc() else { return };
        let ext = d.project.extension();
        let (doc, name) = (d.id, format!("{}.{ext}", d.title()));
        let (title, filter) = if d.project.is_design() { ("Save design", "Design") } else { ("Save project", "Proxy project") };
        self.jobs.dialog(ctx, DialogPurpose::SaveProject { doc, then_close }, move || {
            rfd::FileDialog::new().set_title(title).set_file_name(name).add_filter(filter, &[ext]).save_file().into_iter().collect()
        });
    }

    fn close_active(&mut self) {
        if self.home || self.active >= self.docs.len() {
            return;
        }
        let mut d = self.docs.remove(self.active);
        // Closed on purpose: no copy to bring back after a crash (Undo writes one again).
        if let (Some(dir), Some(_)) = (&self.recovery_dir, d.autosaved.take()) {
            crate::recovery::remove(dir, d.id);
        }
        let msg = if d.dirty { format!("Closed {} without saving", d.title()) } else { format!("Closed {}", d.title()) };
        self.toasts.push(Toast::info(msg).with_action("Undo", "file.reopen"));
        self.closed = Some(d);
        self.active = self.active.min(self.docs.len().saturating_sub(1));
        if self.docs.is_empty() {
            self.home = true;
        }
    }

    fn remove_card(&mut self, e: usize) {
        let Some(d) = self.doc_mut() else { return };
        let name = d.project.cards.get(e).map(|c| c.name.clone()).unwrap_or_default();
        d.edit(|p| {
            // A front takes its back face with it.
            if p.back_face_of(e).is_some() {
                p.cards.remove(e + 1);
            }
            if e < p.cards.len() {
                p.cards.remove(e);
            }
        });
        d.selected = None;
        self.toasts.push(Toast::undo(format!("Removed {name}")));
    }

    /// Put one copy of the selected card on the Reprints project, to print and cut again on a
    /// sheet of its own. The project is made, with the same layout, the first time.
    fn reprint_selected(&mut self, now: f64) {
        let Some(d) = self.doc() else { return };
        let Some(selected) = d.selected else { return };
        // A double-faced card printed two-sided is reprinted with both faces, front first.
        let front = d.project.front_of(selected).unwrap_or(selected);
        let faces: Vec<CardEntry> = std::iter::once(front)
            .chain(d.project.back_face_of(front))
            .filter_map(|i| d.project.cards.get(i).cloned())
            .map(|c| CardEntry { copies: 1, ..c })
            .collect();
        let Some(card) = faces.first().cloned() else { return };
        let (source, layout, two_sided_faces) = (d.id, d.project.layout.clone(), d.project.two_sided_faces);
        let target = match self.reprint_doc.filter(|&id| id != source && self.docs.iter().any(|d| d.id == id)) {
            Some(id) => id,
            None => {
                let id = self.new_doc_id();
                let mut doc = Doc::new(id, Project { layout, two_sided_faces, ..Project::default() }, None);
                doc.name = Some("Reprints".into());
                // Stay on the project being checked; more cards may need reprinting.
                self.docs.push(doc);
                self.reprint_doc = Some(id);
                id
            }
        };
        let name = card.name.clone();
        self.add_entries(target, faces, now);
        let total = self.docs.iter().find(|d| d.id == target).map_or(0, |d| d.project.total_cards());
        let count = if total == 1 { "1 card".to_owned() } else { format!("{total} cards") };
        self.toasts
            .push(Toast::success(format!("Added {name} to Reprints ({count} to print again)")).with_action("Open Reprints", "cards.open_reprints"));
    }

    /// How many cards wait in the Reprints project, when there's one besides the project on
    /// screen.
    fn reprints_waiting(&self) -> usize {
        let active = self.doc().map(|d| d.id);
        self.reprint_doc.filter(|&id| Some(id) != active).and_then(|id| self.docs.iter().find(|d| d.id == id)).map_or(0, |d| d.project.total_cards())
    }

    /// Fill the empty spots on project `doc`'s last sheet with what's `offered`, as one undo
    /// step. Returns how many copies of each card went in (by [`Project::groups`]), how many
    /// spots that filled, and the last sheet's number.
    fn fill_doc(&mut self, doc: u64, offered: &[CardEntry], now: f64) -> (Vec<u32>, usize, usize) {
        let Some(d) = self.doc_by_id(doc) else { return (Vec::new(), 0, 0) };
        let before = d.project.total_cards();
        let mut used = Vec::new();
        d.edit_keyed("", now, |p| used = p.fill(offered));
        (used, d.project.total_cards().saturating_sub(before), d.sheets())
    }

    /// The names of the cards in `offered` that went in, as a list to show.
    fn filled_names(offered: &[CardEntry], used: &[u32]) -> String {
        let groups = Project { cards: offered.to_vec(), ..Project::default() }.groups();
        let mut names: Vec<String> =
            groups.iter().zip(used).filter(|(_, n)| **n > 0).filter_map(|(g, _)| offered.get(g.start)).map(|c| c.name.clone()).collect();
        names.dedup();
        let more = names.len().saturating_sub(4);
        names.truncate(4);
        let list = names.join(", ");
        if more > 0 { format!("{list} and {more} more") } else { list }
    }

    /// Fill the last sheet's empty spots with the tokens found, as many as fit.
    fn fill_with_tokens(&mut self, doc: u64, tokens: &[CardEntry], now: f64) {
        if tokens.is_empty() {
            return self.toasts.push(Toast::info("No tokens to add: these cards make none, or the list has them already."));
        }
        let (used, filled, sheet) = self.fill_doc(doc, tokens, now);
        if filled == 0 {
            return self.toasts.push(Toast::info("There's no room for tokens: the last sheet is full."));
        }
        let left = used.iter().filter(|&&n| n == 0).count();
        let left = match left {
            0 => String::new(),
            1 => " One more didn't fit.".to_owned(),
            n => format!(" {n} more didn't fit."),
        };
        let names = Self::filled_names(tokens, &used);
        self.toasts.push(Toast::undo(format!("Filled {} on sheet {sheet} with tokens: {names}.{left}", spots(filled))));
    }

    /// Move the cards waiting in Reprints into the empty spots on the last sheet, as many as
    /// fit, so they print with this project instead.
    fn fill_from_reprints(&mut self, now: f64) {
        let (Some(reprints), Some(target)) = (self.reprint_doc, self.doc().map(|d| d.id)) else { return };
        if reprints == target {
            return;
        }
        let Some(waiting) = self.docs.iter().find(|d| d.id == reprints).map(|d| d.project.cards.clone()) else { return };
        let (used, filled, sheet) = self.fill_doc(target, &waiting, now);
        if filled == 0 {
            return self.toasts.push(Toast::info("Nothing waiting in Reprints fits on the last sheet."));
        }
        // Off Reprints, so they print once.
        let groups = Project { cards: waiting.clone(), ..Project::default() }.groups();
        if let Some(r) = self.doc_by_id(reprints) {
            r.edit_keyed("", now, |p| {
                for (g, &n) in groups.iter().zip(&used).rev() {
                    for c in p.cards.get_mut(g.clone()).into_iter().flatten() {
                        c.copies = c.copies.saturating_sub(n);
                    }
                    if g.end <= p.cards.len() && p.cards.get(g.start).is_some_and(|c| c.copies == 0) {
                        p.cards.drain(g.clone());
                    }
                }
            });
        }
        let names = Self::filled_names(&waiting, &used);
        let what = if filled == 1 { "1 card".to_owned() } else { format!("{filled} cards") };
        self.toasts.push(Toast::success(format!("Moved {what} from Reprints to sheet {sheet}: {names}. Undo in each project puts them back.")));
    }

    /// Fill the empty spots on the last sheet with copies of the selected card.
    fn fill_with_selected(&mut self, now: f64) {
        let Some(d) = self.doc() else { return };
        let Some(selected) = d.selected else { return };
        let Some(g) = d.project.groups().into_iter().find(|g| g.contains(&selected)) else { return };
        let copies = u32::try_from(d.project.empty_spots()).unwrap_or(u32::MAX);
        let faces: Vec<CardEntry> = d.project.cards.get(g).unwrap_or_default().iter().map(|c| CardEntry { copies, ..c.clone() }).collect();
        let doc = d.id;
        let (_, filled, sheet) = self.fill_doc(doc, &faces, now);
        let name = faces.first().map(|c| c.name.clone()).unwrap_or_default();
        self.toasts.push(if filled == 0 {
            Toast::info(format!("{name} doesn't fit on the last sheet."))
        } else {
            Toast::undo(format!("Filled {} on sheet {sheet} with {name}.", spots(filled)))
        });
    }

    fn add_entries(&mut self, doc: u64, entries: Vec<CardEntry>, now: f64) -> usize {
        self.add_entries_and(doc, entries, now, |_| {})
    }

    /// Add cards to `doc`, after `first` makes its own change to the project, in the same undo step.
    fn add_entries_and(&mut self, doc: u64, entries: Vec<CardEntry>, now: f64, first: impl FnOnce(&mut Project)) -> usize {
        let added: usize = entries.iter().map(|e| e.copies as usize).sum();
        let Some(d) = self.doc_by_id(doc) else { return 0 };
        d.edit_keyed("", now, |p| {
            first(p);
            for e in entries {
                match p.cards.iter_mut().find(|c| c.image == e.image) {
                    Some(c) => c.copies = (c.copies + e.copies).min(deck::MAX_COPIES),
                    None => p.cards.push(e),
                }
            }
        });
        added
    }

    /// The Add cards dialog's Find button: the cards of a list or link, or the cubes of a Cube Cobra profile.
    fn find_from_dialog(&mut self, ctx: &egui::Context) {
        let Some(dlg) = &self.add_dialog else { return };
        let (doc, text) = (dlg.doc, dlg.text.trim().to_owned());
        if let Some(import::Link::CubeCobraUser(user)) = import::detect(&text) {
            self.jobs.spawn(ctx, "Finding cards", true, move |r| {
                r.progress("Reading the Cube Cobra profile", None);
                let profile = import::cubecobra_profile(&mut scryfall::Client::new(), &user).map_err(|e| e.to_string())?;
                r.send(Msg::CubesFound { doc, text, profile });
                Ok(())
            });
        } else if dialogs::ready_to_find(&text) {
            self.find_cards(ctx, doc, text);
        }
    }

    fn find_cards(&mut self, ctx: &egui::Context, doc: u64, text: String) {
        self.find_cards_in(ctx, doc, Source::Text(text));
    }

    /// Find the cards a pasted list, a link or a card list file names, then add them to `doc`.
    fn find_cards_in(&mut self, ctx: &egui::Context, doc: u64, source: Source) {
        let owned = self.collection.clone().filter(|_| self.settings.skip_owned);
        let opts = import::GatherOptions { skip_basics: self.settings.skip_basics, owned, printing: self.settings.printing };
        self.jobs.spawn(ctx, "Finding cards", true, move |r| {
            let (text, file_title, from) = match source {
                Source::Text(text) => {
                    let from = import::detect(&text).is_some().then(|| text.clone());
                    (text, None, from)
                }
                Source::File(path) => {
                    r.progress(format!("Reading {}", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()), None);
                    let text = import::read_list_file(&path).map_err(|e| e.to_string())?;
                    (text, path.file_stem().map(|s| s.to_string_lossy().into_owned()), Some(path.display().to_string()))
                }
            };
            let source = from.map(|f| opts.source(f));
            let mut client = scryfall::Client::new();
            let got = import::gather(&text, opts, &mut client, &mut |line, fraction| r.progress(line, fraction), &|| r.cancelled())
                .map_err(|e| e.to_string())?;
            let skipped = got.skipped.len();
            let (basics, owned) = (got.basics_skipped, got.owned_skipped);
            let title = got.title.or(file_title);
            let offline = got.offline;
            r.send(Msg::CardsFound { doc, entries: got.entries, missing: got.missing, skipped, basics, owned, title, source, offline });
            Ok(())
        });
    }

    /// Look at the active project's deck again for the cards added to it and cut from it.
    fn check_deck(&mut self, ctx: &egui::Context) {
        if self.jobs.is_running("Looking at the deck") {
            return;
        }
        let Some(d) = self.doc() else { return };
        let Some(source) = d.project.source.clone() else { return };
        let (doc, project, owned) = (d.id, d.project.clone(), self.collection.clone());
        self.jobs.spawn(ctx, "Looking at the deck", true, move |r| {
            let mut client = scryfall::Client::new();
            let got = import::regather(&source, owned, &mut client, &mut |line, fraction| r.progress(line, fraction), &|| r.cancelled())
                .map_err(|e| e.to_string())?;
            r.send(Msg::DeckChanged { doc, changes: project.changes_to(&got.entries) });
            Ok(())
        });
    }

    /// Do what the deck changes dialog was told: open the new cards as a project of their own,
    /// bring the project in line with its deck, or both.
    fn apply_deck_changes(&mut self, dlg: DeckChangesDialog) {
        let Some(i) = self.docs.iter().position(|d| d.id == dlg.doc) else { return };
        let (added, cut) = dlg.changes.counts();
        let mut done = Vec::new();
        if dlg.update
            && let Some(d) = self.docs.get_mut(i)
        {
            d.edit(|p| p.apply_changes(&dlg.changes));
            let mut what = Vec::new();
            if added > 0 {
                what.push(format!("added {}", plural(added as usize, "card")));
            }
            if cut > 0 {
                what.push(format!("took out {}", plural(cut as usize, "card")));
            }
            let mut text = format!("Updated {}: {}.", d.title(), and_list(&what));
            if let Some(c) = text.get(..1).map(str::to_uppercase) {
                text.replace_range(..1, &c);
            }
            done.push(text);
        }
        if dlg.new_project && !dlg.changes.added.is_empty() {
            let Some(d) = self.docs.get(i) else { return };
            let project = d.project.with_cards(dlg.changes.added.clone());
            let name = format!("{} \u{b7} new cards", d.title());
            let id = self.new_doc_id();
            let mut doc = Doc::new(id, project, None);
            doc.name = Some(name.clone());
            doc.dirty = true;
            let sheets = doc.sheets();
            self.add_doc(doc);
            self.mode = Mode::Cards;
            done.push(format!("The new cards are in {name}: {}.", plural(sheets, "sheet")));
        }
        if !done.is_empty() {
            self.toasts.push(Toast::success(done.join(" ")));
        }
    }

    /// Look up the tokens, emblems and the like the active project's cards make, and add them:
    /// all of them, or with `fill` as many as fit in the last sheet's empty spots.
    fn add_tokens(&mut self, ctx: &egui::Context, fill: bool) {
        if self.jobs.is_running("Finding tokens") {
            return;
        }
        let Some(d) = self.doc().filter(|d| !d.project.cards.is_empty()) else { return };
        let (doc, cards) = (d.id, d.project.cards.clone());
        self.jobs.spawn(ctx, "Finding tokens", true, move |r| {
            let entries = import::gather_tokens(&cards, &mut scryfall::Client::new(), &mut |line, f| r.progress(line, f), &|| r.cancelled())
                .map_err(|e| e.to_string())?;
            r.send(Msg::TokensFound { doc, entries, fill });
            Ok(())
        });
    }

    /// Make a low-ink copy of the open project, as a new project.
    fn low_ink_copy(&mut self, ctx: &egui::Context) {
        if self.jobs.is_running(LOW_INK_JOB) {
            return;
        }
        let Some(d) = self.doc().filter(|d| !d.project.cards.is_empty()) else { return };
        let (title, project) = (d.title(), d.project.clone());
        self.jobs.spawn(ctx, LOW_INK_JOB, true, move |r| {
            let dir = crate::playtest::dir().ok_or("There\u{2019}s no folder to keep the cards in.")?;
            let copy = crate::lowink::copy(&project, &mut scryfall::Client::new(), &dir, &mut |line, f| r.progress(line, f), &|| r.cancelled())?;
            r.send(Msg::LowInkCopy { title, copy: Box::new(copy) });
            Ok(())
        });
    }

    /// Open a low-ink copy as a new project, not yet saved.
    fn low_ink_made(&mut self, title: String, copy: crate::lowink::LowInk) {
        let id = self.new_doc_id();
        let mut doc = Doc::new(id, copy.project, None);
        doc.name = Some(format!("{title} (low ink)"));
        doc.dirty = true;
        self.add_doc(doc);
        self.mode = Mode::Cards;
        let mut text = format!("Made a low-ink copy of {title}: {} as text.", plural(copy.drawn, "card"));
        match copy.kept.as_slice() {
            [] => {}
            [one] => text.push_str(&format!(" {one} isn\u{2019}t on Scryfall, so it keeps its picture.")),
            more => text.push_str(&format!(" {} aren\u{2019}t on Scryfall, so they keep their pictures.", plural(more.len(), "card"))),
        }
        self.toasts.push(Toast::success(text));
    }

    /// Print the fronts or the backs of `sheets` (0-based), or of every sheet.
    fn print(&mut self, ctx: &egui::Context, sides: Sides, sheets: Option<Range<usize>>) {
        let Some(d) = self.doc().filter(|d| !d.project.cards.is_empty()) else { return };
        let Ok(layout) = &d.layout else { return };
        let (doc, project, title, count) = (d.id, d.project.clone(), d.title(), d.sheets());
        let (print, media) = (self.settings.print.clone(), layout.paper.cups_media);
        // Every sheet is just every sheet.
        let sheets = sheets.filter(|r| *r != (0..count));
        let logged = {
            let which = sheets.as_ref().map_or_else(|| project::sheets_label(&(0..count)), project::sheets_label);
            match sides {
                Sides::Fronts => format!("fronts of {which}"),
                Sides::Backs => format!("backs of {which}"),
                Sides::Both => format!("{which}, both sides"),
            }
        };
        // A front takes a fresh sheet of the paper; its back goes on the same one.
        let takes = match sides {
            Sides::Backs => Vec::new(),
            _ => {
                let n = sheets.as_ref().map_or(count, |r| r.len());
                vec![crate::stock::Take::paper(&print.paper.name, u32::try_from(n).unwrap_or(u32::MAX), layout.paper.height)]
            }
        };
        let job = self.jobs.spawn(ctx, "Printing", false, move |r| {
            if sides == Sides::Backs {
                r.progress("Getting the card back", None);
            }
            let opts = print.sheets_options(sides, sheets.clone(), project.has_two_sided())?;
            let bytes = project
                .sheets_pdf(&title, &opts, |d, t| r.progress(format!("Preparing images ({d} of {t})"), Some(d as f32 / t.max(1) as f32)))
                .map_err(|e| e.to_string())?;
            let path = temp_pdf(&title, &bytes)?;
            r.progress("Sending to the printer", None);
            let job = printing::print_pdf(&path, &print, media, &title, 1).map_err(|e| e.to_string())?;
            let what = match &sheets {
                Some(r) => project::sheets_label(r),
                None if count == 1 => "1 sheet".to_owned(),
                None => format!("{count} sheets"),
            };
            let turn = match print.backs.flip {
                Flip::SideToSide => "side to side",
                Flip::TopToBottom => "top to bottom",
            };
            let (message, next) = match (sides, print.prints_backs(project.has_two_sided())) {
                (Sides::Backs, _) => (format!("Sent the back of {what} to the printer (job {job}). Let the ink dry before cutting."), None),
                (_, true) => (
                    format!(
                        "Sent {what} to the printer (job {job}). When the ink is dry, turn the paper over {turn} and load it again for the backs."
                    ),
                    Some(match &sheets {
                        None => ("Print backs", "print.backs"),
                        Some(r) if r.len() == 1 => ("Print its back", "print.backs_range"),
                        Some(_) => ("Print their backs", "print.backs_range"),
                    }),
                ),
                _ => (format!("Sent {what} to the printer (job {job}). Let the ink dry before cutting."), None),
            };
            r.send(Msg::Printed { doc, message, next, sides, sheets: sheets.unwrap_or(0..count) });
            Ok(())
        });
        self.track(job, takes.clone(), &takes);
        self.log_print(job, &logged);
    }

    /// Print one card at several colour settings around the current ones, to choose from.
    fn print_color_test(&mut self, ctx: &egui::Context) {
        let Some(d) = self.doc().filter(|d| !d.project.cards.is_empty()) else { return };
        let Ok(layout) = &d.layout else { return };
        let entry = d.selected.unwrap_or(0);
        let (project, media, print) = (d.project.clone(), layout.paper.cups_media, self.settings.print.clone());
        self.jobs.spawn(ctx, "Printing", false, move |r| {
            let bytes = project
                .color_test_pdf(entry, print.paper.color, |d, t| {
                    r.progress(format!("Preparing images ({d} of {t})"), Some(d as f32 / t.max(1) as f32))
                })
                .map_err(|e| e.to_string())?;
            let path = temp_pdf("colour-test", &bytes)?;
            r.progress("Sending to the printer", None);
            let job = printing::print_pdf(&path, &print, media, "Colour test", 1).map_err(|e| e.to_string())?;
            r.send(Msg::Sent {
                message: format!(
                    "Sent the colour test to the printer (job {job}). Card 2 is how cards print now; enter the numbers of the one you like best."
                ),
                next: None,
                color_test: true,
            });
            Ok(())
        });
    }

    fn print_calibration(&mut self, ctx: &egui::Context) {
        let layout = match self.calibration_layout() {
            Ok(l) => l,
            Err(e) => return self.toasts.push(Toast::error(e)),
        };
        let print = self.settings.print.clone();
        let margin = self.docs.get(self.active).map_or(3.0, |d| d.project.layout.printer_margin_mm);
        self.jobs.spawn(ctx, "Printing", false, move |r| {
            let path = temp_pdf("calibration", &pdf::calibration_pdf(&layout, margin))?;
            let job = printing::print_pdf(&path, &print, layout.paper.cups_media, "Calibration", 1).map_err(|e| e.to_string())?;
            r.send(Msg::Saved { message: format!("Sent the calibration sheet to the printer (job {job}).") });
            Ok(())
        });
    }

    /// The layout, turn and nudge of the back alignment test, and the printer margin.
    fn back_test(&self) -> Result<(PageLayout, Flip, (f64, f64), f64), String> {
        let b = &self.settings.print.backs;
        let margin = self.docs.get(self.active).map_or(3.0, |d| d.project.layout.printer_margin_mm);
        Ok((self.calibration_layout()?, b.flip, (b.nudge_x_mm, b.nudge_y_mm), margin))
    }

    /// One side of the back alignment test. The back remembers the nudge it was printed with,
    /// which its readings are measured from.
    fn print_back_test(&mut self, ctx: &egui::Context, sides: Sides) {
        let (layout, flip, nudge, margin) = match self.back_test() {
            Ok(t) => t,
            Err(e) => return self.toasts.push(Toast::error(e)),
        };
        if sides == Sides::Backs {
            self.back_test_nudge = Some(nudge);
        }
        let print = self.settings.print.clone();
        self.jobs.spawn(ctx, "Printing", false, move |r| {
            let path = temp_pdf("back test", &pdf::back_test_pdf(&layout, flip, nudge, margin, sides))?;
            let job = printing::print_pdf(&path, &print, layout.paper.cups_media, "Back alignment test", 1).map_err(|e| e.to_string())?;
            r.send(match sides {
                Sides::Backs => Msg::Sent {
                    message: format!(
                        "Sent the back of the alignment test to the printer (job {job}). Read where each cross lands on its grid, \
                         and enter the readings under Back alignment."
                    ),
                    next: None,
                    color_test: false,
                },
                _ => Msg::Sent {
                    message: format!(
                        "Sent the front of the alignment test to the printer (job {job}). Turn the sheet over as for card backs, \
                         put it back in the tray, and print the back."
                    ),
                    next: Some(("Print back", "print.back_test_back")),
                    color_test: false,
                },
            });
            Ok(())
        });
    }

    fn cut(&mut self, ctx: &egui::Context, kind: CutKind) {
        if self.cutting() {
            return;
        }
        self.sync_cut_material(ctx.input(|i| i.time));
        // The texture's grooves take a moment to work out from the art: on the worker.
        type Build = Box<dyn FnOnce() -> Result<Vec<cutter::Stage>, String> + Send>;
        fn one(job: CutJob) -> Vec<cutter::Stage> {
            vec![cutter::Stage { job, doing: String::new(), tool: cutter::tools::ToolKind::Blade }]
        }
        fn ready(job: CutJob) -> Build {
            Box::new(move || Ok(one(job)))
        }
        // The texture is pressed with the stylus, in the holder its settings say.
        fn pressing(job: CutJob) -> Vec<cutter::Stage> {
            vec![cutter::Stage { job, doing: String::new(), tool: cutter::tools::ToolKind::Stylus }]
        }
        // The tile being cut, and how many there are, when a design is cut in tiles.
        let mut tile = None;
        // A design that printed is cut like a sheet: found by its marks.
        let mut printed = false;
        // What to put in each tool holder, and anything to do to a tool first.
        let mut instructions = Vec::new();
        // The mat being cut, when the design is cut on a mat for each colour.
        let mut mat = None;
        // The page being cut, when the design printed on several.
        let mut page = None;
        // A design cut from the roll, with no mat: fed out at the end, to be cut off.
        let roll = kind == CutKind::Design && self.doc().and_then(|d| d.design()).is_some_and(|d| d.mat == crate::cutter::gpgl::Mat::None);
        let (doc, sheet, stages): (u64, Option<usize>, Build) = match kind {
            CutKind::Calibration | CutKind::Test => {
                let l = match self.calibration_layout() {
                    Ok(l) => l,
                    Err(e) => return self.toasts.push(Toast::error(e)),
                };
                let doc = self.doc().map_or(0, |d| d.id);
                match kind {
                    // With the cutting tool the Cut step names, or whichever the cutter has in.
                    CutKind::Test => {
                        let stage = cutter::test_cut(project::test_cut_job(&l, &self.settings.cut), &self.settings.cut);
                        (doc, None, Box::new(move || Ok(vec![stage])))
                    }
                    _ => (doc, None, ready(project::calibration_job(&l, &self.settings.cut))),
                }
            }
            // With the blade, from the kiss cut settings.
            CutKind::TestKiss => {
                let stage = cutter::test_kiss_cut(&self.settings.cut);
                (self.doc().map_or(0, |d| d.id), None, Box::new(move || Ok(vec![stage])))
            }
            CutKind::Reference => match measure::reference_cut(self) {
                Ok(j) => (self.doc().map_or(0, |d| d.id), None, ready(j)),
                Err(e) => return self.toasts.push(Toast::error(e)),
            },
            CutKind::Sheet => {
                let Some(d) = self.doc() else { return };
                match d.project.cut_job(d.sheet, &self.settings.cut) {
                    Ok(j) => (d.id, Some(d.sheet), ready(j)),
                    Err(e) => return self.toasts.push(Toast::error(e.to_string())),
                }
            }
            CutKind::Texture => {
                let Some(d) = self.doc() else { return };
                let foil = d.project.texture.as_ref().map(|t| t.foil).unwrap_or_default();
                let stylus = crate::texture::stylus_for(foil, &self.settings.stylus, &self.settings.foil_stylus);
                let (project, sheet, cut) = (d.project.clone(), d.sheet, self.settings.cut.clone());
                (d.id, Some(sheet), Box::new(move || crate::texture::sheet_job(&project, sheet, &cut, &stylus).map(pressing)))
            }
            CutKind::TestPress => {
                let Some(d) = self.doc() else { return };
                let foil = d.project.texture.as_ref().map(|t| t.foil).unwrap_or_default();
                let stylus = crate::texture::stylus_for(foil, &self.settings.stylus, &self.settings.foil_stylus);
                let (project, sheet, cut) = (d.project.clone(), d.sheet, self.settings.cut.clone());
                (d.id, None, Box::new(move || crate::texture::test_press_job(&project, sheet, &cut, &stylus).map(|(job, _)| pressing(job))))
            }
            CutKind::FoilCards => {
                let Some(d) = self.doc() else { return };
                match crate::texture::foil_cards_job(&d.project, d.sheet, &self.settings.cut, &self.settings.materials) {
                    Ok(j) => (d.id, Some(d.sheet), ready(j)),
                    Err(e) => return self.toasts.push(Toast::error(e)),
                }
            }
            CutKind::Design if self.doc().and_then(|d| d.design()).is_some_and(crate::design::mats::split) => match self.mat_job() {
                Ok((d, stages, m)) => {
                    mat = Some(m);
                    instructions = cutter::tools::instructions(&stages);
                    (d, None, Box::new(move || Ok(stages)))
                }
                Err(e) => return self.toasts.push(Toast::error(e)),
            },
            CutKind::Design if self.doc().and_then(|d| d.design()).is_some_and(|d| crate::design::pages::count(d) > 1) => match self.page_job() {
                Ok((d, stages, p)) => {
                    page = Some(p);
                    printed = true;
                    instructions = cutter::tools::instructions(&stages);
                    (d, None, Box::new(move || Ok(stages)))
                }
                Err(e) => return self.toasts.push(Toast::error(e)),
            },
            CutKind::Design => match self.design_jobs() {
                Some(Ok((d, stages, t))) => {
                    tile = t;
                    printed = stages.first().is_some_and(|s| s.job.marks.is_some());
                    instructions = cutter::tools::instructions(&stages);
                    (d, None, Box::new(move || Ok(stages)))
                }
                Some(Err(e)) => return self.toasts.push(Toast::error(e)),
                None => return,
            },
        };
        // Foil card under a sticker has no marks: pressed and cut from the mat's corner.
        let foil = self.doc().and_then(|d| d.project.texture.as_ref()).map(|t| t.foil.method());
        // Which tool goes where, and anything to do to one, before the cutter starts.
        for put in instructions {
            self.toasts.push(Toast::info(put));
        }
        // A test cut is cut with whichever cutting tool the cutter has in the holder.
        let fit = (kind == CutKind::Test).then(|| self.settings.cut.clone());
        let dry = self.dry_run;
        let chosen = self.settings.cutter.clone();
        #[cfg(test)]
        let pretend = self.pretend_cutter;
        #[cfg(not(test))]
        let pretend = false;
        let what = match (kind, sheet) {
            (CutKind::Test, _) => "the test card".to_owned(),
            (CutKind::TestKiss, _) => "the test square".to_owned(),
            (CutKind::Design, _) => match (&mat, tile, &page) {
                (Some(m), ..) if m.of > 1 => format!("mat {} of {}", m.mat + 1, m.of),
                (_, Some((n, total)), _) => format!("tile {n} of {total}"),
                (.., Some(p)) => format!("page {} of {}", p.page + 1, p.of),
                _ => "the design".to_owned(),
            },
            (CutKind::Reference, _) => "the reference card".to_owned(),
            (CutKind::Texture, Some(s)) => format!("the texture into sheet {}", s + 1),
            (CutKind::TestPress, _) => "the test swatch".to_owned(),
            (CutKind::FoilCards, Some(s)) => format!("sheet {}'s foil cards", s + 1),
            (_, Some(s)) => format!("sheet {}", s + 1),
            (_, None) => "the calibration sheet".to_owned(),
        };
        let doing = if matches!(kind, CutKind::Texture | CutKind::TestPress) { "Pressing" } else { "Cutting" };
        let logged = what.clone();
        // Which printed page to load, when the design printed on several.
        let load_page = page.as_ref().map(|p| {
            let n = p.page + 1;
            (format!("Load the mat with printed page {n}"), format!("Load the mat with printed page {n}: top-left corner against the guide."))
        });
        // A card, or what a design prints, beside a mark may be covered while the marks are read.
        self.go_on = Arc::new(AtomicBool::new(false));
        self.marks_found = false;
        let go_on = (self.settings.pause_after_marks && (matches!(kind, CutKind::Sheet | CutKind::Texture) || printed)).then(|| self.go_on.clone());
        // What it takes from stock, and all the design still needs, to say first if that's
        // more than there is.
        let (takes, needs) = match kind {
            CutKind::Design => (self.design_cut_takes(mat.as_ref().map(|m| (m.mat, &m.design)), tile.is_some()), self.design_cut_needs()),
            _ => (Vec::new(), Vec::new()),
        };
        let job = self.jobs.spawn(ctx, "Cutting", true, move |r| {
            let stages = stages()?;
            r.send(Msg::CutSteps { job: r.job, steps: crate::history::steps(&stages) });
            // What the stage under way does, when a job has more than one.
            let mut under_way = None;
            let report = |p: Progress| match p {
                Progress::Connected(info) => r.send(Msg::CutterConnected(info)),
                Progress::LoadMedia => {
                    let (status, toast) = match kind {
                        CutKind::Test => (
                            "Load the mat with a blank sheet",
                            "Load the mat with blank paper or card stock in the top-left corner, against the guide. Nothing needs to be printed on it.",
                        ),
                        CutKind::TestKiss => (
                            "Load the mat with a spare piece",
                            "Load the mat with a spare piece of what you're kiss-cutting, such as sticker paper, in the top-left corner against the guide. \
                             Nothing needs to be printed on it.",
                        ),
                        CutKind::Design if let Some((status, toast)) = &load_page => (status.as_str(), toast.as_str()),
                        CutKind::Design if !printed => match &mat {
                            Some(m) => (m.status.as_str(), m.load.as_str()),
                            None if roll => ("Load the roll", "Load the material from the roll, with no mat: square against the guide."),
                            None => ("Load the mat with the material", "Load the mat with the material in its top-left corner, against the guide."),
                        },
                        CutKind::TestPress => (
                            "Load the mat with a spare piece",
                            match foil {
                                Some(crate::texture::Method::Laminate) => {
                                    "Load the mat with a spare piece of card stock, the foil smoothed over it as on the cards, in the top-left corner \
                                     against the guide. Nothing needs to be printed on it."
                                }
                                _ => "Load the mat with a spare piece of the foil in the top-left corner, against the guide. Nothing needs to be printed on it.",
                            },
                        ),
                        CutKind::Texture | CutKind::FoilCards if foil == Some(crate::texture::Method::Sticker) => (
                            "Load the mat with the foil card stock",
                            "Load the mat with the foil card stock in its top-left corner, against the guide.",
                        ),
                        CutKind::Texture => (
                            "Load the mat with the foiled sheet",
                            "Load the mat with the printed sheet, its marks uncovered: top-left corner against the guide.",
                        ),
                        _ => ("Load the mat with the printed sheet", "Load the mat with the printed sheet: top-left corner against the guide."),
                    };
                    r.progress(status, None);
                    r.send(Msg::LoadMedia(toast.to_owned()));
                }
                Progress::Stage { step, steps, doing: d } => {
                    let text = format!("{d} ({step} of {steps})");
                    r.progress(text.clone(), None);
                    under_way = Some(text);
                }
                Progress::Registering => r.progress("Reading the registration marks", None),
                Progress::MarksFound => {
                    r.progress("Marks found. Peel off the sticky note, then continue", None);
                    r.send(Msg::MarksFound);
                }
                Progress::Cutting(done, total) => {
                    let text = under_way.clone().unwrap_or_else(|| format!("{doing} {what}"));
                    r.progress(text, Some(done as f32 / total.max(1) as f32));
                }
                Progress::Finished => {}
            };
            let cancel = r.cancel.clone();
            let go_on = go_on.as_deref();
            let result = if dry || pretend {
                cutter::run_stages_fitting(DryRunTransport::for_stages(&stages), &stages, &cancel, go_on, fit.as_ref(), report)
            } else {
                let t = cutter::open(&cutter::find_cutters(), chosen.as_deref()).map_err(|e| e.to_string())?;
                cutter::run_stages_fitting(t, &stages, &cancel, go_on, fit.as_ref(), report)
            };
            if let (Some(found), Some(blade), Some(stage)) = (result.map_err(|e| e.to_string())?, &fit, stages.first()) {
                r.send(Msg::Saved { message: cutter::tools::fitted(found, blade, stage.job.settings.tool_holder) });
            }
            let done = match kind {
                CutKind::Test => Msg::TestCut { kiss: false },
                CutKind::TestKiss => Msg::TestCut { kiss: true },
                CutKind::Texture if foil == Some(crate::texture::Method::Sticker) => {
                    Msg::Saved { message: "Texture pressed. Leave the mat where it is and cut the foil cards.".into() }
                }
                CutKind::Texture => Msg::Saved {
                    message: "Texture pressed. Leave the mat where it is and cut the sheet: the blade finds the marks again.".into(),
                },
                CutKind::TestPress => Msg::Saved {
                    message: "Test press done. Tilt the swatch in the light: the grooves should catch it without tearing the foil. \
                              Change the stylus's force or passes to suit, and press another."
                        .into(),
                },
                CutKind::FoilCards => Msg::Saved {
                    message: "Foil cards cut. Print the sheet on clear sticker paper, cut it, and stick each card on its foil card.".into(),
                },
                CutKind::Design => match (mat, tile, page) {
                    (Some(cut), ..) => Msg::MatCut { doc, cut: Box::new(cut) },
                    (None, Some((tile, _)), _) => Msg::TileCut { doc, tile },
                    (None, None, Some(cut)) => Msg::PageCut { doc, cut: Box::new(cut) },
                    (None, None, None) if roll => {
                        Msg::Saved { message: "Design cut. Cut it off the roll below the cut, and peel the pieces off.".into() }
                    }
                    (None, None, None) => Msg::Saved { message: "Design cut. Unload the mat and peel the pieces off.".into() },
                },
                CutKind::Reference => {
                    Msg::Saved { message: "Reference card cut out. Lay it on the scanner glass with your real cards, a little apart.".into() }
                }
                _ => Msg::SheetCut { doc, sheet },
            };
            // A dry run cuts nothing, so it ticks nothing off: not Try a test cut on Home, nor a
            // sheet, mat, page or tile, as the command line's --dry-run doesn't either.
            r.send(if dry && ticks_off(&done) { Msg::Saved { message: dry_run_done(kind, &what) } } else { done });
            Ok(())
        });
        // A dry run isn't real: it takes nothing, and isn't kept in the history.
        if !dry {
            self.track(job, takes, &needs);
            self.log_cut(job, &logged);
        }
    }

    fn handle_messages(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        for m in self.jobs.drain() {
            match m {
                Msg::Progress { .. } => {}
                Msg::Finished { job } => {
                    self.search.adding.remove(&job);
                    self.job_ended(job, true, now);
                    self.log_end(job, true, None);
                }
                Msg::Failed { job, message } => {
                    self.search.adding.remove(&job);
                    self.job_ended(job, false, now);
                    self.log_end(job, false, Some(&message));
                    self.toasts.push(Toast::error(message));
                }
                Msg::SearchResults { generation, page, more } => self.search.receive(generation, page, more),
                Msg::SearchFailed { generation, message } => self.search.fail(generation, message),
                Msg::PrintingsFound { generation, page, more } => {
                    if let Some(p) = &mut self.picker {
                        p.receive(generation, page, more);
                    }
                }
                Msg::PrintingsFailed { generation, message } => {
                    if let Some(p) = &mut self.picker {
                        p.fail(generation, message);
                    }
                }
                Msg::PrintingChosen { doc, entry, name, card, faces } => self.printing_chosen(ctx, doc, entry, &name, &card, faces),
                Msg::SearchAdded { doc, entries } => {
                    self.add_entries(doc, entries, now);
                }
                Msg::CubesFound { doc, text, profile } => {
                    if let Some(d) = &mut self.add_dialog
                        && d.doc == doc
                    {
                        d.profile = Some((text, profile));
                    }
                }
                Msg::CardsFound { doc, entries, missing, skipped, basics, owned, title, source, offline } => {
                    self.add_dialog = None;
                    let was_empty = self.doc_by_id(doc).is_some_and(|d| d.project.cards.is_empty());
                    let defaults = printings::step_targets(&entries, true).len();
                    // A project made from a deck notes where it came from, to look there again later.
                    let added = self.add_entries_and(doc, entries, now, |p| {
                        if p.cards.is_empty() {
                            p.source = source;
                        }
                    });
                    if let (Some(name), Some(d)) = (&title, self.doc_by_id(doc))
                        && was_empty
                        && d.path.is_none()
                    {
                        d.name = Some(name.clone());
                    }
                    if added > 0 {
                        let what = if added == 1 { "1 card".to_owned() } else { format!("{added} cards") };
                        let from = title.map(|t| format!(" from {t}")).unwrap_or_default();
                        self.toasts.push(Toast::undo(format!("Added {what}{from}")));
                    }
                    if offline {
                        self.toasts.push(Toast::info("No internet: the cards came from those downloaded for offline use."));
                    }
                    if !missing.is_empty() {
                        let list = missing.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
                        let more = if missing.len() > 5 { format!(" and {} more", missing.len() - 5) } else { String::new() };
                        self.toasts.push(Toast::error(if offline {
                            format!("Not downloaded for offline use: {list}{more}. Add them once you\u{2019}re online.")
                        } else {
                            format!("Not found on Scryfall: {list}{more}. Check the spelling.")
                        }));
                    } else if skipped > 0 {
                        self.toasts.push(Toast::info(format!("Skipped {skipped} lines that weren't cards")));
                    }
                    if basics > 0 {
                        let what = if basics == 1 { "1 basic land".to_owned() } else { format!("{basics} basic lands") };
                        self.toasts.push(Toast::info(format!("Left out {what}. Turn off Skip basic lands in Add cards to include them.")));
                    }
                    if owned > 0 {
                        let what = plural(owned as usize, "card");
                        self.toasts.push(Toast::info(format!("Left out {what} you own. Turn off Skip cards I own in Add cards to include them.")));
                    }
                    if defaults > 0 {
                        let what = if defaults == 1 { "1 card uses".to_owned() } else { format!("{defaults} cards use") };
                        let text = format!("{what} Scryfall\u{2019}s default printing; the list didn\u{2019}t say which");
                        self.toasts.push(Toast::info(text).with_action("Choose printings", "cards.choose_printings"));
                    }
                }
                Msg::LatestRelease(found) => self.latest_release(found),
                Msg::OfflineSets(sets) => self.offline_sets(sets),
                Msg::OfflineCube { text, found } => self.offline_cube(text, found),
                Msg::OfflineDone(done) => self.offline_done(done),
                Msg::UpdateDone { release, done } => self.update_done(release, done),
                Msg::LowInkCopy { title, copy } => self.low_ink_made(title, *copy),
                Msg::DeckLabels { doc, labels, error } => self.deck_labels_found(ctx, doc, labels, error),
                Msg::DeckChanged { doc, changes } => {
                    let title = self.doc_by_id(doc).map(|d| d.title()).unwrap_or_default();
                    if changes.is_empty() {
                        self.toasts.push(Toast::info(format!("{title} already has every card in its deck.")));
                    } else {
                        let (new_project, update) = (!changes.added.is_empty(), true);
                        self.deck_changes = Some(DeckChangesDialog { doc, changes, new_project, update });
                    }
                }
                Msg::TokensFound { doc, entries, fill: true } => self.fill_with_tokens(doc, &entries, now),
                Msg::TokensFound { doc, entries, fill: false } => {
                    if entries.is_empty() {
                        self.toasts.push(Toast::info("No tokens to add: these cards make none, or the list has them already."));
                    } else {
                        let mut names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
                        names.dedup();
                        let shown = names.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
                        let more = if names.len() > 4 { format!(" and {} more", names.len() - 4) } else { String::new() };
                        let added = self.add_entries(doc, entries, now);
                        let what = if added == 1 { "1 token".to_owned() } else { format!("{added} tokens") };
                        self.toasts.push(Toast::undo(format!("Added {what}: {shown}{more}")));
                    }
                }
                Msg::Saved { message } => self.toasts.push(Toast::success(message)),
                Msg::Sent { message, next, color_test } => {
                    if color_test {
                        self.setup_done(now, |s| &mut s.color_checked);
                    }
                    let toast = Toast::success(message);
                    self.toasts.push(match next {
                        Some((label, command)) => toast.with_action(label, command),
                        None => toast,
                    });
                }
                Msg::Printed { doc, message, next, sides, sheets } => {
                    if let Some(d) = self.doc_by_id(doc) {
                        d.mark(sheets.clone(), |m| match sides {
                            Sides::Backs => m.back = true,
                            // A front printed again is a fresh sheet, with nothing on its back.
                            _ => *m = SheetMarks { front: true, ..SheetMarks::default() },
                        });
                        // Its backs come next: of the same sheets.
                        if sides == Sides::Fronts && sheets != (0..d.sheets()) {
                            d.range = Some(sheets);
                        }
                    }
                    // CUPS learns the ink levels while the job runs.
                    self.printer_info_due = Some(now + 20.0);
                    let toast = Toast::success(message);
                    self.toasts.push(match next {
                        Some((label, command)) => toast.with_action(label, command),
                        None => toast,
                    });
                }
                Msg::Nested { doc, before, after, report } => self.nested(doc, *before, *after, &report),
                Msg::TileCut { doc, tile } => self.tile_cut(doc, tile),
                Msg::CutSteps { job, steps } => self.log_steps(job, steps),
                Msg::CutterConnected(info) => self.cutter_info = Some(info),
                Msg::LoadMedia(text) => self.toasts.push(Toast::info(text)),
                Msg::MarksFound => {
                    self.marks_found = true;
                    self.toasts.push(Toast::info("Marks found. Peel off the sticky note, then continue.").with_action("Continue", "cut.go_on"));
                }
                Msg::MatCut { doc, cut } => self.mat_cut(doc, *cut),
                Msg::PageCut { doc, cut } => self.page_cut(doc, *cut),
                Msg::TestCut { kiss } => {
                    self.setup_done(now, |s| &mut s.test_cut);
                    self.toasts.push(Toast::success(if kiss {
                        "Test kiss cut done. Peel the square off: it should come away cleanly, and the backing under it should be whole."
                    } else {
                        "Test cut done. Check it cut cleanly through, then lay the card on a real one to compare the size and corners."
                    }));
                }
                Msg::SheetCut { doc, sheet } => {
                    let mut next = None;
                    if let (Some(s), Some(d)) = (sheet, self.doc_by_id(doc)) {
                        d.mark(s..s + 1, |m| m.cut = true);
                        if s + 1 < d.sheets() {
                            d.sheet = s + 1;
                            next = Some(s + 2);
                        }
                    }
                    let msg = match (sheet, next) {
                        (None, _) => "Calibration sheet cut. Read the rulers and enter the readings under Calibration.".to_owned(),
                        (Some(s), Some(n)) => format!("Sheet {} cut. Unload the mat, then load sheet {n}.", s + 1),
                        (Some(s), None) => format!("Sheet {} cut. That's every sheet.", s + 1),
                    };
                    self.toasts.push(Toast::success(msg));
                }
                Msg::Cutters(search) => {
                    if search.found.iter().any(cutter::FoundCutter::ready) {
                        self.setup_done(now, |s| &mut s.cutter_found);
                    }
                    self.cutters = Some(search);
                }
                Msg::Printers(r) => {
                    self.printers = Some(r);
                    self.refresh_printer_info(ctx);
                }
                Msg::PrinterInfo { queue, info } => self.printer_info = Some((queue, info)),
                Msg::Scanners(r) => {
                    self.drawing_scanners_found(ctx, &r);
                    self.scanners_found(r);
                }
                Msg::Scanned { of, path } => self.scanned(ctx, of, path),
                Msg::DrawingScanned(scanned) => self.drawing_scanned(ctx, *scanned),
                Msg::PdfPages { doc, path, pdf } => self.pdf_pages_read(ctx, doc, path, *pdf),
                Msg::PdfPage { doc, path, number, pages, imported } => self.pdf_page_read(doc, &path, (number, pages), *imported, now),
                Msg::LampCalibrated { paper, map, report } => self.lamp_calibrated(&paper, *map, report, now),
                Msg::Measured(m) => self.measured(*m),
                Msg::InkMeasured(found) => {
                    for (path, ink) in found {
                        // The standard back is kept under its real name once it's downloaded.
                        let path = if path == Path::new(STANDARD_BACK) { scryfall::cached_card_back().unwrap_or(path) } else { path };
                        self.ink.insert(path, ink);
                    }
                }
                Msg::ChartMade { record, paper, message } => {
                    self.chart_made(record, &paper, now);
                    self.toasts.push(Toast::success(message));
                }
                Msg::Dialog { purpose, paths } => self.dialog_answer(ctx, purpose, paths),
            }
        }
    }

    fn dialog_answer(&mut self, ctx: &egui::Context, purpose: DialogPurpose, paths: Vec<PathBuf>) {
        let now = ctx.input(|i| i.time);
        let Some(first) = paths.first().cloned() else { return };
        match purpose {
            DialogPurpose::OpenProject => self.open_project(&first),
            DialogPurpose::PatternPicture { doc } => self.set_pattern_picture(doc, first, now),
            DialogPurpose::ExportDesign { doc, how } => self.export_design_to(ctx, doc, first, how),
            DialogPurpose::DesignList { doc } => self.list_file_chosen(ctx, doc, first),
            DialogPurpose::ImportOutlines { doc } => {
                for p in &paths {
                    self.import_file(ctx, doc, p, now);
                }
            }
            DialogPurpose::SaveProject { doc, then_close } => {
                let Some(d) = self.doc_by_id(doc) else { return };
                let path = if first.extension().is_some() { first } else { first.with_extension(d.project.extension()) };
                match d.save_to(&path) {
                    Ok(kept) => {
                        if let Some(kept) = kept {
                            self.toasts.push(Toast::info(crate::project::kept_note(&kept)));
                        }
                        self.settings.add_recent(path);
                        self.settings_touched(now);
                        if then_close && let Some(i) = self.docs.iter().position(|d| d.id == doc) {
                            self.active = i;
                            self.close_active();
                        }
                    }
                    Err(e) => self.toasts.push(Toast::error(e.to_string())),
                }
            }
            DialogPurpose::AddImages { doc } => {
                let entries: Vec<CardEntry> = paths.iter().map(|p| CardEntry::from_image(p)).collect();
                let n = self.add_entries(doc, entries, now);
                self.toasts.push(Toast::undo(if n == 1 { "Added 1 card".to_owned() } else { format!("Added {n} cards") }));
            }
            DialogPurpose::ImportList { doc } => self.find_cards_in(ctx, doc, Source::File(first)),
            DialogPurpose::ReplaceImage { doc, entry } => {
                self.thumbs.forget(&first);
                if let Some(d) = self.doc_by_id(doc) {
                    d.edit(|p| {
                        if let Some(c) = p.cards.get_mut(entry) {
                            c.image = first;
                        }
                    });
                    self.toasts.push(Toast::undo("Replaced the image"));
                }
            }
            DialogPurpose::SavePdf { doc } => {
                if self.docs.iter().any(|d| d.id == doc && d.project.is_design()) {
                    return self.save_design_pdf(ctx, doc, first);
                }
                let Some(d) = self.docs.iter().find(|d| d.id == doc) else { return };
                let (project, title, print) = (d.project.clone(), d.title(), self.settings.print.clone());
                let path = if first.extension().is_some() { first } else { first.with_extension("pdf") };
                self.jobs.spawn(ctx, "Saving PDF", false, move |r| {
                    let opts = print.sheets_options(Sides::Both, None, project.has_two_sided())?;
                    let bytes = project
                        .sheets_pdf(&title, &opts, |d, t| r.progress(format!("Preparing images ({d} of {t})"), Some(d as f32 / t.max(1) as f32)))
                        .map_err(|e| e.to_string())?;
                    std::fs::write(&path, bytes).map_err(|e| format!("Couldn't save {}: {e}", path.display()))?;
                    let how = if opts.back.is_some() { " Each sheet is followed by its back, for printing on both sides." } else { "" };
                    r.send(Msg::Saved { message: format!("Saved {}. Print it at 100% (actual size).{how}", file_name(&path)) });
                    Ok(())
                });
            }
            DialogPurpose::SaveList { doc, format } => {
                let Some(d) = self.docs.iter().find(|d| d.id == doc) else { return };
                let list = crate::export::CardList::of(&d.project.cards);
                let path = if first.extension().is_some() { first } else { first.with_extension(format.extension()) };
                match std::fs::write(&path, list.render(format)) {
                    Ok(()) => self.toasts.push(Toast::success(format!("Saved {} cards to {}.", list.total(), file_name(&path)))),
                    Err(e) => self.toasts.push(Toast::error(format!("Couldn't save {}: {e}", path.display()))),
                }
            }
            DialogPurpose::SaveChartPdf => self.save_chart_to(ctx, first),
            DialogPurpose::SaveHistory => self.export_history_to(first),
            DialogPurpose::SaveChecklist => self.export_walk_to(first),
            DialogPurpose::OpenScan(of) => self.scanned(ctx, of, first),
            DialogPurpose::OpenDrawingScan => self.drawing_scan_chosen(ctx, first),
            DialogPurpose::PlaytestArt => self.playtest_art_chosen(first),
            DialogPurpose::BackImage => {
                self.settings.print.backs.image = Some(first);
                self.settings.print.backs.enabled = true;
                self.settings_touched(ctx.input(|i| i.time));
            }
            DialogPurpose::ImportCollection => {
                let read = import::read_list_file(&first).map_err(|e| e.to_string());
                match read.and_then(|text| crate::collection::Collection::parse(&text)).and_then(|c| c.save().map(|()| c)) {
                    Ok(c) => {
                        let (total, different) = (c.total() as usize, c.cards.len());
                        self.collection = Some(c);
                        self.settings.skip_owned = true;
                        self.settings_touched(ctx.input(|i| i.time));
                        self.toasts.push(Toast::success(format!(
                            "Imported your collection: {}, {different} different. Adding cards now leaves out the ones you own.",
                            plural(total, "card")
                        )));
                    }
                    Err(e) => self.toasts.push(Toast::error(e)),
                }
            }
            DialogPurpose::SaveBackTestPdf => {
                let (layout, flip, nudge, margin) = match self.back_test() {
                    Ok(t) => t,
                    Err(e) => return self.toasts.push(Toast::error(e)),
                };
                let path = if first.extension().is_some() { first } else { first.with_extension("pdf") };
                match std::fs::write(&path, pdf::back_test_pdf(&layout, flip, nudge, margin, Sides::Both)) {
                    Ok(()) => {
                        self.back_test_nudge = Some(nudge);
                        self.toasts.push(Toast::success(format!(
                            "Saved {}. Print its first page at 100% (actual size), then the second on the back.",
                            file_name(&path)
                        )));
                    }
                    Err(e) => self.toasts.push(Toast::error(format!("Couldn't save {}: {e}", path.display()))),
                }
            }
            DialogPurpose::SaveCalibrationPdf { .. } => {
                let layout = match self.calibration_layout() {
                    Ok(l) => l,
                    Err(e) => return self.toasts.push(Toast::error(e)),
                };
                let margin = self.docs.get(self.active).map_or(3.0, |d| d.project.layout.printer_margin_mm);
                let path = if first.extension().is_some() { first } else { first.with_extension("pdf") };
                match std::fs::write(&path, pdf::calibration_pdf(&layout, margin)) {
                    Ok(()) => self.toasts.push(Toast::success(format!("Saved {}. Print it at 100% (actual size).", file_name(&path)))),
                    Err(e) => self.toasts.push(Toast::error(format!("Couldn't save {}: {e}", path.display()))),
                }
            }
        }
    }

    fn handle_drops(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if dropped.is_empty() {
            return;
        }
        let now = ctx.input(|i| i.time);
        let is_image =
            |p: &PathBuf| p.extension().and_then(|e| e.to_str()).is_some_and(|e| IMAGE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
        for p in dropped.iter().filter(|p| p.extension().is_some_and(|e| e == project::EXTENSION || e == crate::design::EXTENSION)) {
            self.open_project(p);
        }
        // Outlines go in a design: a new one when cards are open. Pictures go in a design
        // that's open, and are cards otherwise.
        let designing = self.designing();
        let picture = |p: &PathBuf| designing && crate::design::picture::is_picture(p);
        let outlines: Vec<&PathBuf> = dropped
            .iter()
            .filter(|p| {
                (crate::design::import::can_import(p) && (picture(p) || !crate::design::picture::is_picture(p)))
                    || crate::design::papercraft::is_model(p)
            })
            .collect();
        if !outlines.is_empty() {
            if !self.designing() {
                self.new_design();
            }
            self.home = false;
            self.mode = Mode::Cards;
            if let Some(doc) = self.doc().map(|d| d.id) {
                for p in outlines {
                    self.import_file(ctx, doc, p, now);
                }
            }
        }
        let lists: Vec<&PathBuf> = dropped.iter().filter(|p| import::is_list_file(p)).collect();
        // Cards go in a card project: a new one when a design is open.
        if !lists.is_empty() && self.doc().is_none_or(|d| d.project.is_design()) {
            self.new_project();
        }
        if let Some(doc) = self.doc().map(|d| d.id) {
            if self.jobs.is_running("Finding cards") && !lists.is_empty() {
                self.toasts.push(Toast::info("Still finding cards. Drop the list again when that's done."));
            } else if let Some(first) = lists.first() {
                // One at a time: each list is its own job, and they'd race for the same project.
                self.find_cards_in(ctx, doc, Source::File((*first).clone()));
                if lists.len() > 1 {
                    self.toasts.push(Toast::info("Importing the first list. Drop the others one at a time."));
                }
            }
        }
        let images: Vec<CardEntry> = dropped.iter().filter(|p| is_image(p) && !picture(p)).map(|p| CardEntry::from_image(p)).collect();
        if !images.is_empty() {
            if self.doc().is_none_or(|d| d.project.is_design()) {
                self.new_project();
            }
            if let Some(doc) = self.doc().map(|d| d.id) {
                let n = self.add_entries(doc, images, now);
                self.toasts.push(Toast::undo(if n == 1 { "Added 1 card".to_owned() } else { format!("Added {n} cards") }));
            }
        }
    }

    // ---- the shell ----

    fn top_bar(&mut self, ui: &mut Ui, rect: Rect, t: &craft_ui::Tokens) {
        let p = ui.painter();
        p.rect_filled(rect, 0.0, t.surface);
        p.hline(rect.x_range(), rect.bottom() - 0.5, egui::Stroke::new(1.0, t.divider));
        ui.scope_builder(UiBuilder::new().max_rect(rect.shrink2(vec2(space::MD, 10.0))), |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = space::XS;
                let walk = self.walk.open;
                let home = craft_ui::button(ui, "Home", if self.home && !walk { Variant::Secondary } else { Variant::Ghost });
                let home = craft_ui::with_tip(home, &craft_ui::Tip::new("Home").shortcut(&shortcut_text("app.home")));
                if home.clicked() {
                    self.home = true;
                    self.close_walk();
                }
                if self.walk.visited {
                    let b = craft_ui::button(ui, "Set up", if walk { Variant::Secondary } else { Variant::Ghost });
                    if craft_ui::with_tip(b, &craft_ui::Tip::new("Set up the cutter and printer")).clicked() {
                        self.open_walk();
                    }
                }
                ui.add_space(space::XS);
                let mut switch = None;
                for (i, d) in self.docs.iter().enumerate() {
                    let label = if d.dirty { format!("{} •", d.title()) } else { d.title() };
                    let active = !self.home && !walk && i == self.active;
                    if craft_ui::button(ui, &label, if active { Variant::Secondary } else { Variant::Ghost }).clicked() {
                        switch = Some(i);
                    }
                }
                if let Some(i) = switch {
                    self.active = i;
                    self.home = false;
                    self.close_walk();
                }
                if craft_ui::icon_button(ui, "plus", &craft_ui::Tip::new("New project").shortcut(&shortcut_text("file.new")), false).clicked() {
                    self.pending.push("file.new".into());
                }
                // Centre: the three steps, then the search field, which narrows, then goes (Ctrl+K
                // still opens the palette), before it would run into the step's actions on the
                // right, as with large text in a small window. Their width is last frame's.
                let actions_id = ui.id().with("top-bar-actions");
                let actions_w = ui.ctx().data(|d| d.get_temp::<f32>(actions_id)).unwrap_or(0.0);
                let right = ui.max_rect().right() - actions_w - space::MD;
                let steps = !self.home && !walk && !self.docs.is_empty();
                let steps_w = if steps { 3.0 * 72.0 + space::MD } else { 0.0 };
                let search_w = (right - ui.cursor().left() - steps_w).min(260.0);
                let search_w = if search_w >= 140.0 { search_w } else { 0.0 };
                let centre_left = (rect.center().x - (steps_w + search_w) / 2.0).min(right - steps_w - search_w);
                let gap = centre_left - ui.cursor().left();
                if gap > 0.0 {
                    ui.add_space(gap);
                }
                if steps {
                    let modes = self.modes();
                    let design = self.designing();
                    let mut i = modes.iter().position(|m| *m == self.mode).unwrap_or(0);
                    let labels: Vec<&str> = modes.iter().map(|m| m.label_for(design)).collect();
                    if craft_ui::segmented(ui, &mut i, &labels).changed() {
                        self.pending.push(modes.get(i).copied().unwrap_or_default().command().into());
                    }
                    ui.add_space(space::MD);
                }
                let search_w = search_w.min(right - ui.cursor().left());
                if search_w >= 140.0 && craft_ui::search_trigger(ui, "Search or run a command", search_w).clicked() {
                    self.palette.open();
                }
                let used = ui
                    .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.primary_actions(ui);
                        ui.min_rect().width()
                    })
                    .inner;
                if (used - actions_w).abs() > 0.5 {
                    ui.ctx().data_mut(|d| d.insert_temp(actions_id, used));
                    ui.ctx().request_repaint();
                }
            });
        });
    }

    /// The steps the active project has: a design is made, then cut.
    fn modes(&self) -> Vec<Mode> {
        if self.designing() { self.design_steps() } else { Mode::ALL.to_vec() }
    }

    /// The step's main action (right of the top bar), and one secondary beside it.
    fn primary_actions(&mut self, ui: &mut Ui) {
        if self.home || self.walk.open {
            return; // Home's and the walkthrough's own buttons carry their actions
        }
        let Some(d) = self.doc() else { return };
        if d.project.is_design() {
            // The rail and the inspector carry a design's other actions.
            if self.mode == Mode::Print {
                self.design_print_actions(ui);
            } else if self.mode == Mode::Cut {
                if self.cutting() {
                    if craft_ui::button_with_icon(ui, Some("x"), "Stop cutting", Variant::Secondary).clicked() {
                        self.pending.push("cut.stop".into());
                    }
                } else if craft_ui::button_with_icon(ui, Some("scissors"), &self.design_cut_label(ui), Variant::Primary).clicked() {
                    self.pending.push("cut.design".into());
                }
            }
            return;
        }
        let has_cards = !d.project.cards.is_empty() && d.layout.is_ok();
        let sheets = d.sheets();
        match self.mode {
            Mode::Cards => {
                if craft_ui::button_with_icon(ui, Some("plus"), "Add cards", Variant::Primary).clicked() {
                    self.pending.push("cards.add_deck".into());
                }
                if craft_ui::button_with_icon(ui, Some("image-plus"), "Add images", Variant::Secondary).clicked() {
                    self.pending.push("cards.add_images".into());
                }
            }
            Mode::Print => {
                let busy = self.jobs.is_running("Printing");
                let label = if sheets == 1 { "Print 1 sheet".to_owned() } else { format!("Print {sheets} sheets") };
                ui.add_enabled_ui(has_cards && !busy, |ui| {
                    if craft_ui::button_with_icon(ui, Some("printer"), &label, Variant::Primary).clicked() {
                        self.pending.push("print.print".into());
                    }
                    if craft_ui::button_with_icon(ui, Some("file-down"), "Save PDF", Variant::Secondary).clicked() {
                        self.pending.push("file.export".into());
                    }
                });
            }
            Mode::Cut => {
                if self.cutting() {
                    // Right to left: the main action first.
                    if self.waiting_after_marks() && craft_ui::button_with_icon(ui, Some("check"), "Continue", Variant::Primary).clicked() {
                        self.pending.push("cut.go_on".into());
                    }
                    if craft_ui::button_with_icon(ui, Some("x"), "Stop cutting", Variant::Secondary).clicked() {
                        self.pending.push("cut.stop".into());
                    }
                } else {
                    let label = format!("Cut sheet {}", d.sheet + 1);
                    ui.add_enabled_ui(has_cards, |ui| {
                        if craft_ui::button_with_icon(ui, Some("scissors"), &label, Variant::Primary).clicked() {
                            self.pending.push("cut.sheet".into());
                        }
                    });
                }
            }
        }
    }

    fn status_bar(&mut self, ui: &mut Ui, rect: Rect, t: &craft_ui::Tokens) {
        let p = ui.painter();
        p.rect_filled(rect, 0.0, t.surface);
        p.hline(rect.x_range(), rect.top() + 0.5, egui::Stroke::new(1.0, t.divider));
        let small = |s: &str, c| egui::RichText::new(s).size(type_size::SMALL).color(c);
        ui.scope_builder(UiBuilder::new().max_rect(rect.shrink2(vec2(space::MD, 0.0))), |ui| {
            ui.horizontal_centered(|ui| {
                if let Some(d) = self.doc()
                    && let Some(design) = d.design()
                {
                    let n = design.shapes.len();
                    let (w, h) = design.mat_size();
                    let parts = [
                        if n == 1 { "1 shape".to_owned() } else { format!("{n} shapes") },
                        format!(
                            "{} × {} {}",
                            crate::design::length_text(w, design.inches),
                            crate::design::length_text(h, design.inches),
                            crate::design::mats::word(design)
                        ),
                        format!("Zoom {:.0}%", d.view.zoom_percent()),
                    ];
                    ui.label(small(&parts.join("   ·   "), t.text_muted));
                } else if let Some(d) = self.doc() {
                    let cards = d.project.total_cards();
                    let mut parts = vec![if cards == 1 { "1 card".to_owned() } else { format!("{cards} cards") }];
                    if let Ok(l) = &d.layout {
                        let s = d.sheets();
                        parts.push(if s == 1 { "1 sheet".to_owned() } else { format!("{s} sheets") });
                        parts.push(format!("{} per sheet", l.per_page()));
                        parts.push(format!("{} {}", l.paper.cups_media, l.orientation_label()));
                    }
                    ui.label(small(&parts.join("   ·   "), t.text_muted));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let cutter = if self.dry_run {
                        "Dry run, no cutter".to_owned()
                    } else {
                        match self.cutters.as_ref().map(|s| s.pick(self.settings.cutter.as_deref())) {
                            Some(Some(c)) if !c.ready() => format!("{} not paired", c.name()),
                            Some(Some(c)) if c.is_bluetooth() => c.name(),
                            Some(Some(c)) => format!("{} connected", c.name()),
                            Some(None) => "No cutter".to_owned(),
                            None => String::new(),
                        }
                    };
                    ui.label(small(&cutter, t.text_muted));
                    let visible: Vec<jobs::Running> = self.jobs.running.iter().filter(|r| !r.label.starts_with("Looking for")).cloned().collect();
                    for r in visible {
                        ui.add_space(space::LG);
                        if r.cancellable && craft_ui::button(ui, "Stop", Variant::Ghost).clicked() {
                            self.jobs.cancel(r.id);
                        }
                        match r.fraction {
                            Some(f) => {
                                ui.add(egui::ProgressBar::new(f).desired_width(120.0).desired_height(6.0));
                            }
                            None => {
                                ui.add(egui::Spinner::new().size(12.0));
                            }
                        }
                        ui.label(small(&r.text, t.text));
                    }
                });
            });
        });
    }
}

fn shortcut_text(id: &str) -> String {
    commands::find(id).and_then(|c| c.shortcut).map(|s| format_shortcut(&s)).unwrap_or_default()
}

/// A key as it's written on it, or its name.
fn key_name(key: egui::Key) -> &'static str {
    use egui::Key;
    match key {
        Key::PageUp => "Page Up",
        Key::PageDown => "Page Down",
        Key::Escape => "Esc",
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        Key::Comma => ",",
        Key::Slash => "/",
        Key::Questionmark => "?",
        Key::Equals => "=",
        k => k.name(),
    }
}

/// "Ctrl+S" on Linux; the palette and tooltips use the same text.
fn format_shortcut(s: &egui::KeyboardShortcut) -> String {
    let mut parts = Vec::new();
    if s.modifiers.command || s.modifiers.ctrl {
        parts.push("Ctrl".to_owned());
    }
    if s.modifiers.alt {
        parts.push("Alt".to_owned());
    }
    if s.modifiers.shift {
        parts.push("Shift".to_owned());
    }
    parts.push(key_name(s.logical_key).to_owned());
    parts.join("+")
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// "1 empty spot", "6 empty spots".
fn spots(n: usize) -> String {
    if n == 1 { "1 empty spot".to_owned() } else { format!("{n} empty spots") }
}

/// "1 card", "3 cards".
fn plural(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

/// "A", "A and B", "A, B and C".
fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn temp_pdf(title: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("{APP_ID}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe: String = title.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let path = dir.join(format!("{safe}.pdf"));
    std::fs::write(&path, bytes).map_err(|e| format!("Couldn't write the print file: {e}"))?;
    Ok(path)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = self.settings.save();
        if self.walk.waiting_to_save() {
            let _ = self.walk.save();
        }
        // Closing normally, unsaved changes were saved or let go on purpose.
        if let Some(dir) = &self.recovery_dir {
            crate::recovery::remove_all_mine(dir);
        }
    }

    /// Screenshots ignore the pointer so wherever it rests nothing shows as hovered.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(s) = &self.screenshot {
            raw_input.events.retain(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. }));
            // Tab pressed N times, a frame apart, to see the focus ring.
            if let Some(tabs) = std::env::var("MTGPP_TABS").ok().and_then(|v| v.parse::<u32>().ok())
                && (10..10 + tabs).contains(&s.frame)
            {
                let (key, modifiers) = (egui::Key::Tab, egui::Modifiers::NONE);
                raw_input.events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
            }
        }
    }
}

impl App {
    /// One frame of the whole window.
    fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let t = craft_ui::apply(&ctx, &self.settings.theme);
        let now = ctx.input(|i| i.time);
        self.thumbs.poll(&ctx);
        self.handle_messages(&ctx);
        self.handle_drops(&ctx);
        self.palette.handle_shortcut(&ctx);
        // Escape closes the palette, before the canvas takes it to let go of the selection.
        if self.palette.open && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.palette.close();
        }
        if !self.palette.open && self.add_dialog.is_none() {
            self.handle_shortcuts(&ctx);
        }
        // Keep an eye out for the cutter being plugged in or paired while on the Cut step, or
        // while the setup checklist on Home or the walkthrough waits for it.
        let checklist_waits = self.home && !self.walk.open && !self.settings.setup.hidden && !self.settings.setup.test_cut;
        let walk_waits = self.walk.watches("cutter");
        if (checklist_waits || walk_waits || (!self.home && !self.walk.open && self.mode == Mode::Cut)) && now - self.cutters_checked_at > 4.0 {
            self.refresh_cutters(&ctx, now);
            ctx.request_repaint_after(std::time::Duration::from_secs(4));
        }

        let full = ui.max_rect();
        let top = Rect::from_min_size(full.min, vec2(full.width(), TOP_BAR_H));
        let status = Rect::from_min_max(egui::pos2(full.left(), full.bottom() - STATUS_H), full.max);
        self.top_bar(ui, top, &t);
        let body = Rect::from_min_max(egui::pos2(full.left(), top.bottom()), egui::pos2(full.right(), status.top()));
        if self.walk.open {
            self.walk_view(ui, body, &t);
        } else if self.home || self.docs.is_empty() {
            self.home_view(ui, body, &t);
        } else {
            let insp = Rect::from_min_max(egui::pos2(body.right() - INSPECTOR_W, body.top()), body.max);
            let canvas_rect = Rect::from_min_max(body.min, egui::pos2(insp.left(), body.bottom()));
            if !self.modes().contains(&self.mode) {
                self.mode = Mode::Cards;
            }
            let mode = self.mode;
            let cut = self.settings.cut.clone();
            let actions = match self.docs.get_mut(self.active) {
                Some(doc) if doc.project.is_design() && mode == Mode::Print => {
                    ui.scope_builder(UiBuilder::new().max_rect(canvas_rect), |ui| design::print::show(ui, doc, &t));
                    Vec::new()
                }
                Some(doc) if doc.project.is_design() => {
                    let cut_step = mode == Mode::Cut;
                    let commands = ui.scope_builder(UiBuilder::new().max_rect(canvas_rect), |ui| design::show(ui, doc, cut_step, &t)).inner;
                    self.pending.extend(commands);
                    Vec::new()
                }
                Some(doc) => {
                    let grooves = if mode == Mode::Cut { self.grooves.get(ui.ctx(), doc).and_then(|g| g.texture.as_ref()) } else { None };
                    ui.scope_builder(UiBuilder::new().max_rect(canvas_rect), |ui| canvas::show(ui, doc, &mut self.thumbs, mode, &cut, grooves, &t))
                        .inner
                }
                None => Vec::new(),
            };
            for a in actions {
                self.canvas_action(a);
            }
            ui.painter().rect_filled(insp, 0.0, t.surface);
            ui.painter().vline(insp.left() + 0.5, insp.y_range(), egui::Stroke::new(1.0, t.divider));
            ui.scope_builder(UiBuilder::new().max_rect(insp.shrink2(vec2(space::MD, space::SM))), |ui| self.inspector(ui, &t));
        }
        // After the body, so Tab comes to it last.
        self.status_bar(ui, status, &t);

        self.dialogs(&ctx, &t);
        if let Some(cmd) = self.toasts.show(&ctx, STATUS_H + space::SM) {
            self.pending.push(cmd);
        }
        // Every command, asked whether it can run now: only while the palette is open to show them.
        let items = if self.palette.open { self.palette_items() } else { Vec::new() };
        if let Some(cmd) = self.palette.show(&ctx, &items) {
            self.pending.push(cmd);
        }
        if self.palette.open {
            // The palette's search field has the focus while it's open: name it.
            access::focused(&ctx, "Search commands, tools and settings");
        }
        for cmd in std::mem::take(&mut self.pending) {
            self.run(&ctx, &cmd);
        }
        self.save_settings_if_due(now);
        self.save_history_if_due(now);
        self.save_walk_if_due(now);
        self.autosave(&ctx, now);
        if let Some(due) = self.printer_info_due {
            if now >= due {
                self.refresh_printer_info(&ctx);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(due - now));
            }
        }
        if self.settings_changed_at.is_some() || self.walk.waiting_to_save() {
            ctx.request_repaint_after(std::time::Duration::from_millis(1100));
        }
        let title = match self.doc() {
            Some(d) => format!("{} – {APP_NAME}", d.title()),
            None => APP_NAME.to_owned(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        keyboard::focus_ring(&ctx, &t);
        self.quit_guard(&ctx);
        self.screenshot_step(&ctx);
    }
}

impl App {
    fn canvas_action(&mut self, a: canvas::Action) {
        match a {
            canvas::Action::Select(e) => {
                if let Some(d) = self.doc_mut() {
                    d.selected = e;
                }
            }
            canvas::Action::AddCards => self.pending.push("cards.add_deck".into()),
            canvas::Action::Copies(e, n) => {
                if let Some(d) = self.doc_mut() {
                    d.edit(|p| {
                        if let Some(c) = p.cards.get_mut(e) {
                            c.copies = n;
                        }
                    });
                }
            }
            canvas::Action::Remove(e) => self.remove_card(e),
            canvas::Action::Printing(e) => {
                if let Some(d) = self.doc_mut() {
                    d.selected = Some(e);
                }
                self.pending.push("cards.choose_printing".into());
            }
            canvas::Action::Reprint(e) => {
                if let Some(d) = self.doc_mut() {
                    d.selected = Some(e);
                }
                self.pending.push("cards.reprint".into());
            }
            canvas::Action::Replace(e) => {
                if let Some(d) = self.doc_mut() {
                    d.selected = Some(e);
                }
                self.pending.push("cards.replace_image".into());
            }
            canvas::Action::Sheet(s) => {
                if let Some(d) = self.doc_mut() {
                    d.sheet = s.min(d.sheets().saturating_sub(1));
                }
            }
        }
    }

    /// Unsaved projects get one question before the window closes: it can't be undone.
    fn quit_guard(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_quit && self.docs.iter().any(|d| d.dirty) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_quit = true;
        }
    }

    fn screenshot_step(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.screenshot else { return };
        s.frame += 1;
        let frame = s.frame;
        ctx.request_repaint();
        let wait: u32 = std::env::var("MTGPP_SCREENSHOT_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(40);
        if frame == 5 {
            // The text size, in per cent.
            if let Some(size) = std::env::var("MTGPP_TEXT_SIZE").ok().and_then(|v| v.parse::<f32>().ok()) {
                ctx.set_zoom_factor(size / 100.0);
            }
            if let Ok(q) = std::env::var("MTGPP_PALETTE") {
                self.palette.open();
                self.palette.query = q;
            }
            if let Ok(cmd) = std::env::var("MTGPP_COMMAND") {
                self.pending.push(cmd);
            }
            // The walkthrough: what's been done in it (a results file), the step to show, and
            // where to export it to, as the file's name says (Markdown or JSON).
            if let Some(r) = std::env::var_os("MTGPP_WALK_RESULTS").and_then(|p| std::fs::read_to_string(p).ok()) {
                match crate::checklist::Results::from_text(&r) {
                    Ok(r) => self.walk.results = r,
                    Err(e) => eprintln!("MTGPP_WALK_RESULTS: {e:?}"),
                }
            }
            if let Ok(step) = std::env::var("MTGPP_WALK_STEP") {
                self.open_walk();
                self.walk.go_to(&step, 0.0);
            }
            if let Ok(to) = std::env::var("MTGPP_WALK_EXPORT") {
                for path in to.split(',') {
                    self.export_walk_to(PathBuf::from(path));
                }
            }
            // Scans of a colour chart (and of real cards), "CHART[,CARDS]".
            if let Ok(s) = std::env::var("MTGPP_MEASURE_SCANS") {
                let mut parts = s.split(',').map(PathBuf::from);
                if let Some(chart) = parts.next() {
                    self.measure_scans(ctx, chart, parts.next());
                }
            }
            // A scan of a drawing to trace into a design, "SCAN[,DPI]".
            if let Ok(s) = std::env::var("MTGPP_DRAWING_SCAN") {
                let mut parts = s.split(',');
                if let Some(path) = parts.next().map(PathBuf::from) {
                    let dpi = parts.next().and_then(|d| d.trim().parse().ok()).unwrap_or(300);
                    self.open_scan_drawing(ctx);
                    self.read_drawing_scan(ctx, path, dpi);
                }
            }
            // Calibration readings, "X,Y" per target separated by spaces, and the same for the
            // back alignment test.
            for (var, slots) in [("MTGPP_READINGS", &mut self.readings[..]), ("MTGPP_BACK_READINGS", &mut self.back_readings[..])] {
                let Ok(r) = std::env::var(var) else { continue };
                for (slot, pair) in slots.iter_mut().zip(r.split_whitespace()) {
                    if let Some((x, y)) = pair.split_once(',') {
                        *slot = (x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0));
                    }
                }
            }
            // A freehand stroke being drawn, "X,Y X,Y …" in millimetres on the mat.
            if let (Some(d), Ok(s)) = (self.docs.get_mut(self.active), std::env::var("MTGPP_STROKE")) {
                let at = |p: &str| p.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)));
                d.view.drawing.sketch(s.split_whitespace().filter_map(at).collect());
            }
            if let (Some(d), Ok(sel)) = (self.docs.get_mut(self.active), std::env::var("MTGPP_SELECT")) {
                if d.project.is_design() {
                    d.view.selection = sel.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                } else {
                    d.selected = sel.parse().ok();
                }
            }
            // The printings of card N, from Scryfall.
            if let Some(e) = std::env::var("MTGPP_PRINTING").ok().and_then(|v| v.parse().ok()) {
                self.open_picker(ctx, e, std::env::var_os("MTGPP_ONLY_DEFAULT").is_some());
            }
            // Saved search results (Scryfall's JSON), for screenshots without the network.
            if let Some(page) =
                std::env::var_os("MTGPP_SEARCH_FIXTURE").and_then(|p| std::fs::read(p).ok()).and_then(|b| scryfall::search_page(&b).ok())
            {
                let query = std::env::var("MTGPP_SEARCH").unwrap_or_else(|_| "lightning".into());
                self.search.input.clone_from(&query);
                self.search.query = query;
                let generation = self.search.generation;
                self.search.receive(generation, page, false);
            } else if let Ok(query) = std::env::var("MTGPP_SEARCH") {
                // A real search, or one of the cards downloaded for offline use with no network.
                self.search.input = query;
                self.start_search(ctx);
            }
        }
        // In the offline download dialog: a set's code to choose (and what to find sets by), a
        // cube's link to look up, or "project"; and the frame to start downloading on.
        if frame == 7
            && let (Some(d), Ok(what)) = (&mut self.offline, std::env::var("MTGPP_OFFLINE"))
        {
            if import::detect(&what).is_some() {
                d.kind = offline::Kind::Cube;
                d.cube_text = what;
                self.look_up_cube(ctx);
            } else if what == "project" {
                d.kind = offline::Kind::Project;
            } else {
                d.kind = offline::Kind::Set;
                d.filter = std::env::var("MTGPP_OFFLINE_FILTER").unwrap_or_else(|_| what.clone());
                d.set = Some(what);
            }
        }
        if std::env::var("MTGPP_OFFLINE_START").ok().and_then(|v| v.parse::<u32>().ok()) == Some(frame) {
            self.start_offline_download(ctx);
        }
        if frame == 7
            && let (Some(d), Ok(text)) = (&mut self.add_dialog, std::env::var("MTGPP_DECK"))
        {
            d.text = text.replace("\\n", "\n");
            // A saved Cube Cobra profile page stands in for the site, for screenshots.
            if let Some(profile) = std::env::var_os("MTGPP_PROFILE_FIXTURE")
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|html| import::cubecobra_profile_page(&html))
            {
                d.profile = Some((d.text.clone(), profile));
            } else if std::env::var_os("MTGPP_FIND").is_some() {
                self.find_from_dialog(ctx);
            }
        }
        let Some(s) = &mut self.screenshot else { return };
        if s.frame >= wait && !s.requested {
            s.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let shot = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = shot {
            let [w, h] = img.size;
            let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, rgba) {
                let _ = buf.save(&s.path);
            }
            self.allow_quit = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft_ui::Appearance;

    pub(super) fn demo_project(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let mut p = Project::default();
        for (i, copies) in [3u32, 6, 1].into_iter().enumerate() {
            let img = dir.join(format!("card{i}.png"));
            image::RgbaImage::from_pixel(63, 88, image::Rgba([40 * i as u8, 90, 160, 255])).save(&img).unwrap();
            p.cards.push(CardEntry { copies, ..CardEntry::from_image(&img) });
        }
        p.cards.push(CardEntry::from_image(&dir.join("missing.png")));
        let path = dir.join("demo.mtgproxy");
        p.save(&path).unwrap();
        path
    }

    fn frames(ctx: &egui::Context, app: &mut App, size: egui::Vec2, n: usize) {
        for _ in 0..n {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| app.draw(ui));
            out.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Every step, dialog and appearance draws without panicking, including in a tiny window,
    /// with a missing image and a selection.
    #[test]
    fn every_view_draws() {
        let dir = std::env::temp_dir().join(format!("mtgpp-ui-{}", std::process::id()));
        let project = demo_project(&dir);
        for appearance in [Appearance::Light, Appearance::Dark, Appearance::HighContrast] {
            for size in [vec2(1280.0, 800.0), vec2(0.0, 0.0), vec2(300.0, 200.0)] {
                let ctx = egui::Context::default();
                let mut app = App::new(&ctx, vec![project.clone()]);
                app.settings.theme.appearance = appearance;
                app.settings_changed_at = None;
                frames(&ctx, &mut app, size, 3);
                for mode in Mode::ALL {
                    app.mode = mode;
                    if let Some(d) = app.docs.get_mut(app.active) {
                        d.selected = Some(1);
                        d.sheet = 1;
                    }
                    frames(&ctx, &mut app, size, 2);
                }
                // Search results (no previews: tests stay off the network), then a failed search.
                app.mode = Mode::Cards;
                let card = |id: &str| scryfall::SearchCard {
                    id: id.into(),
                    name: "Lightning Bolt".into(),
                    set: "lea".into(),
                    set_name: "Limited Edition Alpha".into(),
                    number: "161".into(),
                    released: "1993-08-05".into(),
                    preview_url: None,
                    faces: Vec::new(),
                };
                app.search.query = "bolt".into();
                let page = scryfall::SearchPage {
                    cards: vec![card("a"), card("b"), card("c")],
                    total: 1234,
                    next: Some("https://api.scryfall.com/cards/search?page=2".into()),
                    warnings: vec!["Invalid expression was ignored.".into()],
                    offline: false,
                };
                let generation = app.search.generation;
                app.search.receive(generation, page, false);
                frames(&ctx, &mut app, size, 2);
                // Few enough results to add them all.
                app.search.clear();
                app.search.query = "bolt".into();
                let generation = app.search.generation;
                app.search.receive(generation, scryfall::SearchPage { cards: vec![card("a"), card("b")], total: 2, ..Default::default() }, false);
                frames(&ctx, &mut app, size, 2);
                app.search.fail(generation, "Scryfall didn't understand that search.".into());
                frames(&ctx, &mut app, size, 2);
                app.search.clear();
                app.pending.push("cards.add_deck".into());
                frames(&ctx, &mut app, size, 1);
                for text in [
                    "https://www.moxfield.com/decks/abc",
                    "https://archidekt.com/decks/1",
                    "https://example.com/deck/1",
                    "Name,Quantity,Set code\nOpt,4,XLN\n",
                ] {
                    if let Some(d) = &mut app.add_dialog {
                        d.text = text.into();
                    }
                    frames(&ctx, &mut app, size, 1);
                }
                // A Cube Cobra profile's cubes to pick from, then one with none.
                let cube = import::CubeSummary { id: "c1".into(), name: "Peasant Cube".into(), cards: 450, category: "Pauper".into(), art: None };
                for cubes in [vec![cube], Vec::new()] {
                    let link = "https://cubecobra.com/user/view/me".to_owned();
                    if let Some(d) = &mut app.add_dialog {
                        d.text.clone_from(&link);
                        d.profile = Some((link, import::CubeProfile { name: Some("me".into()), cubes, more: true }));
                    }
                    frames(&ctx, &mut app, size, 1);
                }
                app.add_dialog = None;
                // Cards with Scryfall's default printing, then the printings of one of them.
                if let Some(d) = app.docs.get_mut(app.active) {
                    for c in &mut d.project.cards {
                        (c.set, c.number, c.default_printing) = (Some("lea".into()), Some("161".into()), true);
                    }
                }
                frames(&ctx, &mut app, size, 1);
                // The card list to export, in each format.
                for format in crate::export::ListFormat::ALL {
                    app.settings.list_format = format;
                    app.pending.push("cards.export_list".into());
                    frames(&ctx, &mut app, size, 1);
                    assert!(app.export_open);
                }
                app.export_open = false;
                // Card backs of your own and a colour change, in the Print panel.
                app.settings.print.backs = printing::BackSettings { enabled: true, image: Some("/backs/mine.png".into()), ..Default::default() };
                app.settings.print.paper.color.brightness = 10;
                app.mode = Mode::Print;
                frames(&ctx, &mut app, size, 2);
                app.mode = Mode::Cards;
                let (doc, name) = app.docs.get(app.active).map(|d| (d.id, d.project.cards[0].name.clone())).unwrap();
                let results = vec![card("a"), scryfall::SearchCard { set: "m10".into(), number: "146".into(), ..card("b") }];
                app.picker = Some(printings::Picker { doc, entry: 0, name, results, total: 40, next: Some("n".into()), ..Default::default() });
                frames(&ctx, &mut app, size, 2);
                if let Some(p) = &mut app.picker {
                    p.filter = "m10 2009".into();
                    p.error = Some("Scryfall doesn\u{2019}t know a card called x.".into());
                    p.only_default = true;
                }
                frames(&ctx, &mut app, size, 1);
                app.picker = None;
                for cmd in ["cards.search", "cards.add_deck", "app.settings", "help.workflow", "app.home", "file.new", "file.close", "file.reopen"] {
                    app.pending.push(cmd.into());
                    frames(&ctx, &mut app, size, 2);
                    app.add_dialog = None;
                    app.settings_open = false;
                    app.help_open = false;
                }
                // Calibration with stretch, filled-in readings and a fit that still scatters.
                app.mode = Mode::Cut;
                app.settings.cut.stretch = [0.0, 0.0, 0.0, -0.0015];
                app.readings = [(0.25, -0.5), (0.0, 0.0), (0.5, 0.25), (-0.25, 0.0), (0.0, 1.0)];
                app.last_fit = Some(calibration::Fit { correction: app.settings.cut.correction(), stretched: true, leftover_mm: 2.0 });
                frames(&ctx, &mut app, size, 2);
                app.last_fit = app.last_fit.map(|f| calibration::Fit { leftover_mm: 0.1, ..f });
                frames(&ctx, &mut app, size, 1);
                app.palette.open();
                app.confirm_quit = true;
                frames(&ctx, &mut app, size, 2);
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn readings_apply_and_undo() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let before = app.settings.cut.correction();
        // Every cut landed 0.5 mm right and 0.25 mm high.
        app.readings = [(0.5, -0.25); 5];
        app.run(&ctx, "cut.apply_readings");
        app.settings_changed_at = None; // Keep the test from saving anyone's settings.
        let after = app.settings.cut.correction();
        assert!((after.dx - (before.dx - 0.5)).abs() < 1e-9 && (after.dy - (before.dy + 0.25)).abs() < 1e-9, "{after:?}");
        assert_eq!(app.readings, [(0.0, 0.0); 5]);
        assert!(app.last_fit.is_some_and(|f| !f.stretched));
        app.run(&ctx, "cut.undo_readings");
        app.settings_changed_at = None;
        assert_eq!(app.settings.cut.correction(), before);
        app.settings.cut.stretch = [0.001, 0.0, 0.0, 0.0];
        app.run(&ctx, "cut.reset_calibration");
        app.settings_changed_at = None;
        assert_eq!(app.settings.cut.correction(), Correction::default());
        // Readings that can't be printer error leave the calibration alone.
        app.readings = [(-4.0, 0.0), (4.0, 0.0), (0.0, 0.0), (-4.0, 0.0), (4.0, 0.0)];
        app.run(&ctx, "cut.apply_readings");
        app.settings_changed_at = None;
        assert_eq!(app.settings.cut.correction(), Correction::default());
    }

    #[test]
    fn editing_through_commands_can_be_undone() {
        let dir = std::env::temp_dir().join(format!("mtgpp-ui-undo-{}", std::process::id()));
        let project = demo_project(&dir);
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, vec![project]);
        app.settings_changed_at = None;
        let before = app.docs.first().map(|d| d.project.cards.len());
        app.canvas_action(canvas::Action::Remove(0));
        assert_eq!(app.docs.first().map(|d| d.project.cards.len()), before.map(|n| n - 1));
        app.run(&ctx, "edit.undo");
        assert_eq!(app.docs.first().map(|d| d.project.cards.len()), before);
        app.run(&ctx, "file.close");
        assert!(app.docs.is_empty() && app.home);
        app.run(&ctx, "file.reopen");
        assert_eq!(app.docs.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_textured_sheet_is_previewed_and_pressed() {
        let dir = std::env::temp_dir().join(format!("mtgpp-ui-texture-{}", std::process::id()));
        let project = demo_project(&dir);
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, vec![project]);
        app.settings_changed_at = None;
        app.pretend_cutter = true;
        app.mode = Mode::Cut;
        let size = vec2(1280.0, 800.0);
        frames(&ctx, &mut app, size, 2);
        assert!(!app.command_enabled("cut.texture"), "not textured");
        if let Some(d) = app.docs.get_mut(app.active) {
            d.edit(|p| p.texture = Some(crate::texture::Texture { pattern: crate::texture::Pattern::Lines, ..Default::default() }));
        }
        assert!(app.command_enabled("cut.texture") && app.command_enabled("cut.sheet"));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while app.docs.get(app.active).and_then(|d| app.grooves.peek(d)).is_none() && std::time::Instant::now() < deadline {
            frames(&ctx, &mut app, size, 1);
        }
        let grooves = app.docs.get(app.active).and_then(|d| app.grooves.peek(d)).map(|p| (p.grooves, p.texture.is_some()));
        assert!(grooves.is_some_and(|(n, drawn)| n > 0 && drawn), "{grooves:?}");
        app.run(&ctx, "cut.texture");
        while app.cutting() && std::time::Instant::now() < deadline {
            frames(&ctx, &mut app, size, 1);
        }
        frames(&ctx, &mut app, size, 1);
        let toasts: Vec<String> = app.toasts.items().iter().map(|t| t.message.clone()).collect();
        assert!(toasts.iter().any(|m| m.starts_with("Texture pressed.")), "{toasts:?}");
        assert!(app.docs.get(app.active).is_some_and(|d| !d.project.marks(0).cut), "pressing isn't cutting");
        // A test press: a swatch on a spare piece, with no sheet to tick off.
        assert!(app.command_enabled("cut.test_press"));
        app.toasts.clear();
        app.run(&ctx, "cut.test_press");
        while app.cutting() && std::time::Instant::now() < deadline {
            frames(&ctx, &mut app, size, 1);
        }
        frames(&ctx, &mut app, size, 1);
        let toasts: Vec<String> = app.toasts.items().iter().map(|t| t.message.clone()).collect();
        assert!(toasts.iter().any(|m| m.starts_with("Test press done.")), "{toasts:?}");
        assert!(app.docs.get(app.active).is_some_and(|d| !d.project.marks(0).cut));

        // Waiting after the marks, for the sticky note to come off.
        app.settings.pause_after_marks = true;
        assert!(!app.command_enabled("cut.go_on"));
        app.run(&ctx, "cut.sheet");
        while !app.waiting_after_marks() && std::time::Instant::now() < deadline {
            frames(&ctx, &mut app, size, 1);
        }
        assert!(app.command_enabled("cut.go_on"));
        let toasts: Vec<Toast> = app.toasts.items().to_vec();
        assert!(toasts.iter().any(|t| t.action.as_ref().is_some_and(|(_, c)| c == "cut.go_on")), "{toasts:?}");
        frames(&ctx, &mut app, size, 5);
        assert!(app.cutting() && app.docs.get(app.active).is_some_and(|d| !d.project.marks(0).cut), "it waits");
        app.run(&ctx, "cut.go_on");
        while app.cutting() && std::time::Instant::now() < deadline {
            frames(&ctx, &mut app, size, 1);
        }
        frames(&ctx, &mut app, size, 1);
        assert!(app.docs.get(app.active).is_some_and(|d| d.project.marks(0).cut), "then cuts");

        // Foil card stock under stickers: the foil cards are cut on their own.
        assert!(!app.command_enabled("cut.foil_cards"));
        if let Some(d) = app.docs.get_mut(app.active) {
            d.edit(|p| p.texture = p.texture.clone().map(|t| crate::texture::Texture { foil: crate::texture::Foil::GoldMirror, ..t }));
        }
        assert!(app.command_enabled("cut.foil_cards"));
        app.run(&ctx, "cut.foil_cards");
        while app.cutting() && std::time::Instant::now() < deadline {
            frames(&ctx, &mut app, size, 1);
        }
        frames(&ctx, &mut app, size, 1);
        let toasts: Vec<String> = app.toasts.items().iter().map(|t| t.message.clone()).collect();
        assert!(toasts.iter().any(|m| m.starts_with("Foil cards cut.")), "{toasts:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_dry_run_ticks_nothing_off() {
        let dir = std::env::temp_dir().join(format!("mtgpp-ui-dry-{}", std::process::id()));
        let project = demo_project(&dir);
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, vec![project]);
        app.settings_changed_at = None;
        app.settings.setup = crate::settings::Setup::default();
        app.dry_run = true;
        app.mode = Mode::Cut;
        let size = vec2(1280.0, 800.0);
        frames(&ctx, &mut app, size, 2);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        // Never saving the settings of whoever runs the tests.
        let cut = |app: &mut App, command: &str| {
            app.toasts.clear();
            app.run(&ctx, command);
            while app.cutting() && std::time::Instant::now() < deadline {
                frames(&ctx, app, size, 1);
                app.settings_changed_at = None;
            }
            frames(&ctx, app, size, 1);
            app.settings_changed_at = None;
            app.toasts.items().iter().map(|t| t.message.clone()).collect::<Vec<String>>()
        };
        let toasts = cut(&mut app, "cut.test");
        assert!(toasts.iter().any(|m| m.starts_with("Dry run of the test cut done.")), "{toasts:?}");
        assert!(!app.settings.setup.test_cut, "Try a test cut isn't ticked off");
        let toasts = cut(&mut app, "cut.sheet");
        assert!(toasts.iter().any(|m| m.starts_with("Dry run of sheet 1 done.")), "{toasts:?}");
        assert!(app.docs.get(app.active).is_some_and(|d| !d.project.marks(0).cut && d.sheet == 0), "nor is the sheet");
        // A real cut ticks them off, as ever.
        (app.dry_run, app.pretend_cutter) = (false, true);
        cut(&mut app, "cut.test");
        assert!(app.settings.setup.test_cut);
        cut(&mut app, "cut.sheet");
        assert!(app.docs.get(app.active).is_some_and(|d| d.project.marks(0).cut));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reprints_collect_on_a_project_of_their_own() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.settings_changed_at = None;
        app.new_project();
        let source = app.docs.first().map(|d| d.id).unwrap();
        if let Some(d) = app.docs.first_mut() {
            d.project.layout.card = "poker".into();
            d.project.cards = vec![
                CardEntry { copies: 4, ..CardEntry::from_image(Path::new("/cache/bolt.png")) },
                CardEntry { copies: 2, ..CardEntry::from_image(Path::new("/cache/opt.png")) },
            ];
        }
        let select = |app: &mut App, e: usize| app.canvas_action(canvas::Action::Select(Some(e)));
        select(&mut app, 0);
        app.reprint_selected(0.0);
        select(&mut app, 1);
        app.reprint_selected(0.0);
        select(&mut app, 0);
        app.reprint_selected(0.0);
        assert_eq!(app.docs.len(), 2);
        assert_eq!(app.docs.get(app.active).map(|d| d.id), Some(source), "stays on the project being checked");
        let r = app.docs.iter().find(|d| Some(d.id) == app.reprint_doc).unwrap();
        assert_eq!(r.title(), "Reprints");
        assert_eq!(r.project.layout.card, "poker", "same layout as the cards came from");
        let copies: Vec<(&str, u32)> = r.project.cards.iter().map(|c| (c.name.as_str(), c.copies)).collect();
        assert_eq!(copies, [("bolt", 2), ("opt", 1)]);
        assert_eq!(app.docs.first().map(|d| d.project.total_cards()), Some(6), "the original is untouched");
        // Opening it, then reprinting from it, adds to the same project rather than a new one.
        app.run(&ctx, "cards.open_reprints");
        assert_eq!(app.docs.get(app.active).map(|d| d.id), app.reprint_doc);
    }

    #[test]
    fn open_projects_combine_into_a_new_one() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.settings_changed_at = None;
        let card = |name: &str, copies| CardEntry { copies, ..CardEntry::from_image(Path::new(&format!("/cache/{name}.png"))) };
        for (cards, card_size) in [(vec![card("bolt", 3), card("opt", 2)], "mtg"), (vec![card("elf", 4), card("bolt", 1)], "japanese")] {
            app.new_project();
            if let Some(d) = app.doc_mut() {
                d.project.cards = cards;
                d.project.layout.card = card_size.into();
                d.relayout();
            }
        }
        app.run(&ctx, "file.combine");
        let ids: Vec<u64> = app.combine.take().unwrap().into_iter().filter(|(_, on)| *on).map(|(id, _)| id).collect();
        assert_eq!(ids.len(), 2, "both ticked");
        app.combine_projects(&ids);
        assert_eq!(app.docs.len(), 3);
        let d = app.doc().unwrap();
        let names: Vec<(&str, u32)> = d.project.cards.iter().map(|c| (c.name.as_str(), c.copies)).collect();
        assert_eq!(names, [("bolt", 4), ("opt", 2), ("elf", 4)]);
        assert!(d.dirty && d.path.is_none() && d.title() == "Untitled + Untitled");
        assert_eq!(d.project.layout.card, "mtg");
    }

    #[test]
    fn deck_changes_open_the_new_cards_and_update_the_project() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.settings_changed_at = None;
        let card = |name: &str, copies| CardEntry { copies, ..CardEntry::from_image(Path::new(&format!("/cache/{name}.png"))) };
        app.new_project();
        let source = project::DeckSource {
            from: "https://www.moxfield.com/decks/abc".into(),
            skip_basics: true,
            skip_owned: false,
            printing: Default::default(),
        };
        // Only a project that was empty takes the deck it came from.
        let doc = app.doc().unwrap().id;
        app.add_entries_and(doc, vec![card("bolt", 4), card("opt", 2)], 0.0, |p| {
            if p.cards.is_empty() {
                p.source = Some(source.clone());
            }
        });
        assert_eq!(app.doc().unwrap().project.source.as_ref(), Some(&source));
        let changes = app.doc().unwrap().project.changes_to(&[card("bolt", 4), card("elf", 2)]);
        app.apply_deck_changes(DeckChangesDialog { doc, changes, new_project: true, update: true });
        assert_eq!(app.docs.len(), 2);
        let names = |d: &Doc| d.project.cards.iter().map(|c| (c.name.clone(), c.copies)).collect::<Vec<_>>();
        let new = app.doc().unwrap();
        assert_eq!(names(new), [("elf".to_owned(), 2)]);
        assert!(new.project.source.is_none() && new.title() == "Untitled \u{b7} new cards");
        let updated = app.docs.iter().find(|d| d.id == doc).unwrap();
        assert_eq!(names(updated), [("bolt".to_owned(), 4), ("elf".to_owned(), 2)]);
        assert!(updated.can_undo());
    }

    #[test]
    fn the_last_sheet_fills_from_reprints_or_with_copies() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.settings_changed_at = None;
        app.new_project();
        let card = |name: &str, copies| CardEntry { copies, ..CardEntry::from_image(Path::new(&format!("/cache/{name}.png"))) };
        if let Some(d) = app.docs.first_mut() {
            d.project.cards = vec![card("bolt", 3), card("opt", 2)];
            d.relayout();
        }
        for e in [0, 0, 1] {
            app.canvas_action(canvas::Action::Select(Some(e)));
            app.reprint_selected(0.0);
        }
        // Another project, two short of a full sheet.
        app.new_project();
        let per = app.doc().and_then(|d| d.layout.as_ref().ok()).map(|l| l.per_page()).unwrap() as u32;
        if let Some(d) = app.doc_mut() {
            d.project.cards = vec![card("elf", per - 2)];
            d.relayout();
        }
        assert_eq!(app.reprints_waiting(), 3);
        app.run(&ctx, "cards.fill_reprints");
        let names = |d: &Doc| d.project.cards.iter().map(|c| (c.name.clone(), c.copies)).collect::<Vec<_>>();
        let target = app.doc().unwrap();
        assert_eq!(names(target), [("elf".to_owned(), per - 2), ("bolt".to_owned(), 2)]);
        assert_eq!(target.project.empty_spots(), 0);
        let reprints = app.docs.iter().find(|d| Some(d.id) == app.reprint_doc).unwrap();
        assert_eq!(names(reprints), [("opt".to_owned(), 1)], "what fit is off Reprints");

        // Copies of the selected card fill what's left, here by adding to the last entry.
        if let Some(d) = app.doc_mut() {
            d.edit(|p| p.cards.truncate(1));
            d.selected = Some(0);
        }
        app.run(&ctx, "cards.fill_copies");
        assert_eq!(app.doc().map(names), Some(vec![("elf".to_owned(), per)]));
        assert!(app.doc_mut().is_some_and(|d| d.undo()));
        assert_eq!(app.doc().map(|d| d.project.empty_spots()), Some(2), "one undo step");
    }

    #[test]
    fn choosing_a_printing_changes_every_face_and_undoes() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.settings_changed_at = None;
        app.new_project();
        let doc = app.docs.first().map(|d| d.id).unwrap();
        let face = |name: &str, set: &str| CardEntry {
            name: name.into(),
            image: PathBuf::from(format!("/cache/{set}-{name}.png")),
            copies: 2,
            set: Some(set.into()),
            number: Some("51".into()),
            default_printing: true,
            token: false,
            playtest: None,
        };
        app.add_entries(doc, vec![face("Delver of Secrets", "inr"), face("Insectile Aberration", "inr")], 0.0);
        let card = scryfall::SearchCard {
            id: "isd-51".into(),
            name: "Delver of Secrets // Insectile Aberration".into(),
            set: "isd".into(),
            set_name: "Innistrad".into(),
            number: "51".into(),
            released: "2011-09-30".into(),
            preview_url: None,
            faces: Vec::new(),
        };
        let faces = vec![
            ("Delver of Secrets".to_owned(), PathBuf::from("/cache/isd-front.png")),
            ("Insectile Aberration".to_owned(), PathBuf::from("/cache/isd-back.png")),
        ];
        app.picker =
            Some(printings::Picker { doc, entry: 0, name: "Delver of Secrets".into(), applying: Some("isd-51".into()), ..Default::default() });
        app.printing_chosen(&ctx, doc, 0, "Delver of Secrets", &card, Ok(faces.clone()));
        let printings = |app: &App| app.docs[0].project.cards.iter().map(|c| (c.printing(), c.default_printing)).collect::<Vec<_>>();
        assert_eq!(printings(&app), vec![(Some("ISD 51".into()), false); 2]);
        assert_eq!(app.docs[0].project.cards[1].image, Path::new("/cache/isd-back.png"));
        assert!(app.picker.as_ref().is_some_and(|p| p.applying.is_none()), "the picker stays open on the card");
        app.run(&ctx, "edit.undo");
        assert_eq!(printings(&app), vec![(Some("INR 51".into()), true); 2], "one undo puts both faces back");
        // The list changed under the picker: nothing changes.
        app.printing_chosen(&ctx, doc, 0, "Opt", &card, Ok(faces));
        assert_eq!(printings(&app), vec![(Some("INR 51".into()), true); 2]);
        app.printing_chosen(&ctx, doc, 0, "Delver of Secrets", &card, Err("offline".into()));
        assert_eq!(printings(&app), vec![(Some("INR 51".into()), true); 2]);
    }

    #[test]
    fn the_palette_runs_what_is_typed_in_it() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let size = egui::vec2(1280.0, 800.0);
        frames(&ctx, &mut app, size, 1);
        assert!(app.docs.is_empty());
        app.palette.open();
        app.palette.query = "New design".into();
        let enter = egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)), events: vec![enter], ..Default::default() };
        ctx.run_ui(input, |ui| app.draw(ui)).textures_delta.clear();
        assert!(app.designing(), "the command ran");
        assert!(!app.palette.open);
    }

    #[test]
    fn shortcuts_read_like_linux() {
        let s = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::E);
        assert_eq!(format_shortcut(&s), "Ctrl+Shift+E");
    }
}
