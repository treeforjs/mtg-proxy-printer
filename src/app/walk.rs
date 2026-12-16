//! Set up the cutter and printer: the hardware checklist (`docs/hardware-checklist.md`) a
//! step at a time, in place of Home or the project. Each step says what to do, with figures
//! of it (`figures.rs`) and buttons that do it with the app's own commands, what the app sees
//! now (the cutter, the material, the printer), what passing looks like, and boxes for what
//! to write down. What's ticked and written is kept as you go, and goes out as the checklist
//! filled in.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use egui::text::LayoutJob;
use egui::{Align, Color32, Rect, RichText, Sense, TextFormat, Ui, UiBuilder, vec2};

use craft_ui::tokens::{radius, space, type_size};
use craft_ui::{Toast, Tokens, Variant};

use super::App;
use super::access;
use super::commands::Mode;
use super::jobs::DialogPurpose;
use crate::checklist::{self, Block, Cell, Checklist, FieldKind, Item, Marker, NOTES, Outcome, Para, ParaKind, Results, Span, Step, Table};

/// The width of the list of steps down the side.
const SIDE_W: f32 = 280.0;
/// The widest the step's words go, to keep lines short enough to read.
const TEXT_W: f32 = 760.0;

/// A section of the panel on the right that a step can open: `show NAME`.
#[derive(Debug, PartialEq, Eq)]
pub struct Place {
    pub name: &'static str,
    /// The section's own id.
    pub salt: &'static str,
    /// Where it is, as the checklist names it.
    pub label: &'static str,
    pub mode: Mode,
    pub needs: Needs,
}

/// What has to be open in front of you for a section to be there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    /// A project or a design.
    Any,
    /// A project of cards.
    Cards,
    Design,
}

pub const PLACES: &[Place] = &[
    Place { name: "material", salt: "material", label: "Cut › Material", mode: Mode::Cut, needs: Needs::Any },
    Place { name: "blade", salt: "blade", label: "Cut › Blade", mode: Mode::Cut, needs: Needs::Any },
    Place { name: "kiss", salt: "kiss", label: "Cut › Kiss cut", mode: Mode::Cut, needs: Needs::Any },
    Place { name: "holders", salt: "design_holders", label: "Cut › Tool holders", mode: Mode::Cut, needs: Needs::Design },
    Place { name: "folds", salt: "design_folds", label: "Cut › Folds", mode: Mode::Cut, needs: Needs::Design },
    Place { name: "texture", salt: "texture", label: "Cut › Textured foil", mode: Mode::Cut, needs: Needs::Cards },
    Place { name: "printer", salt: "printer", label: "Print › Printer", mode: Mode::Print, needs: Needs::Cards },
    Place { name: "sheet", salt: "sheet", label: "Print › Sheet", mode: Mode::Print, needs: Needs::Cards },
    Place { name: "marks", salt: "marks", label: "Print › Registration marks", mode: Mode::Print, needs: Needs::Cards },
    Place { name: "colour", salt: "color", label: "Print › Colour", mode: Mode::Print, needs: Needs::Cards },
    Place { name: "backs", salt: "backs", label: "Print › Card backs", mode: Mode::Print, needs: Needs::Cards },
    Place { name: "back-alignment", salt: "back_alignment", label: "Print › Back alignment", mode: Mode::Print, needs: Needs::Cards },
];

/// One of the files the checklist is run with, kept in `~/hardware-runs`: `open NAME`.
#[derive(Debug, PartialEq, Eq)]
pub struct TestFile {
    pub name: &'static str,
    pub file: &'static str,
    pub design: bool,
}

pub const TEST_FILES: &[TestFile] = &[
    TestFile { name: "hardware-test", file: "hardware-test.mtgproxy", design: false },
    TestFile { name: "foil-trial", file: "foil-trial.mtgproxy", design: false },
    TestFile { name: "blade-trials", file: "blade-trials.mcdesign", design: true },
];

/// The commands a step's buttons run that the palette doesn't list.
pub const INTERNAL: &[&str] = &["print.refresh_info"];

/// What the app can say it sees now: `live: WHAT`.
pub const LIVE: &[&str] = &["cutter", "dry-run", "material", "printer", "paper", "inks", "setup", "files"];

/// What a `do:` marker's button does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    /// One of the app's commands, by its id.
    Command(&'static str),
    /// Open one of the test files, made first if it isn't yet, at a step.
    Open(&'static TestFile, Option<Mode>),
    /// Open a section of the panel on the right, and go to it.
    Show(&'static Place),
}

/// The action a `do:` marker names.
pub fn action(text: &str) -> Result<Action, String> {
    let mut words = text.split_whitespace();
    let first = words.next().unwrap_or("");
    let second = words.next();
    let third = words.next();
    if words.next().is_some() {
        return Err(format!("too many words in \"{text}\""));
    }
    match (first, second, third) {
        ("open", Some(name), mode) => {
            let file = TEST_FILES.iter().find(|f| f.name == name).ok_or_else(|| format!("no test file called {name}"))?;
            let mode = match mode {
                None => None,
                Some("cut") => Some(Mode::Cut),
                Some("print") => Some(Mode::Print),
                Some(m) => return Err(format!("no step called {m}")),
            };
            Ok(Action::Open(file, mode))
        }
        ("show", Some(name), None) => PLACES.iter().find(|p| p.name == name).map(Action::Show).ok_or_else(|| format!("no section called {name}")),
        (id, None, None) => super::commands::find(id)
            .map(|c| c.id)
            .or_else(|| INTERNAL.iter().copied().find(|i| *i == id))
            .map(Action::Command)
            .ok_or_else(|| format!("no command {id}")),
        _ => Err(format!("can't tell what \"{text}\" does")),
    }
}

/// A command line a step runs: the program (`magiccraft` is this one) and its arguments, a
/// leading `~/` made the home folder. Only these programs, and never with sudo.
pub fn command_line(text: &str, exe: &std::path::Path, home: Option<&std::path::Path>) -> Result<(PathBuf, Vec<String>), String> {
    let mut words = text.split_whitespace();
    let program = match words.next() {
        Some("magiccraft") => exe.to_path_buf(),
        Some("scanimage") => PathBuf::from("scanimage"),
        _ => return Err(format!("the app doesn't run \"{text}\"")),
    };
    let args = words
        .map(|w| match (w.strip_prefix("~/"), home) {
            (Some(rest), Some(h)) => h.join(rest).to_string_lossy().into_owned(),
            _ => w.to_owned(),
        })
        .collect();
    Ok((program, args))
}

/// A command line run from a step: running, or what it said.
#[derive(Clone, Debug, PartialEq)]
enum Run {
    Running,
    Done { ok: bool, text: String },
}

/// The walkthrough's state.
pub struct Walk {
    /// On show, in place of Home or the project.
    pub open: bool,
    /// Opened since the app started: the top bar keeps a way back to it.
    pub visited: bool,
    pub results: Results,
    /// Where the results are saved: nowhere in tests.
    path: Option<PathBuf>,
    /// When something last changed, to save it a moment later.
    changed_at: Option<f64>,
    /// What each command line run said, by the command.
    runs: HashMap<String, Arc<Mutex<Run>>>,
    /// Where the test files are made: `~/hardware-runs` (nowhere in tests until one says).
    pub runs_dir: Option<PathBuf>,
    /// The step's top to scroll to, once it changes.
    to_top: bool,
    /// The step the printer was last asked about for, so it's asked once a visit.
    asked_printer: String,
    /// The command lines run, in tests, where nothing is run.
    #[cfg(test)]
    pub ran: Vec<String>,
}

impl Walk {
    pub fn new() -> Self {
        let path = if cfg!(test) { None } else { Results::path() };
        let results = if cfg!(test) { Results::default() } else { Results::load() };
        let runs_dir = if cfg!(test) { None } else { home().map(|h| h.join("hardware-runs")) };
        Self {
            open: false,
            visited: false,
            results,
            path,
            changed_at: None,
            runs: HashMap::new(),
            runs_dir,
            to_top: true,
            asked_printer: String::new(),
            #[cfg(test)]
            ran: Vec::new(),
        }
    }

    /// The step on show: the one last shown, or the first.
    pub fn at(&self) -> &'static Step {
        let list = Checklist::built_in();
        list.step(&self.results.at).or_else(|| list.steps().next().map(|(_, s)| s)).unwrap_or_else(|| empty_step())
    }

    pub fn go_to(&mut self, id: &str, now: f64) {
        if self.results.at != id && Checklist::built_in().step(id).is_some() {
            self.results.at = id.to_owned();
            self.to_top = true;
            self.touched(now);
        }
    }

    fn touched(&mut self, now: f64) {
        self.changed_at.get_or_insert(now);
    }

    /// Save what's changed, a moment after the last change.
    pub fn save_if_due(&mut self, now: f64) -> Result<(), String> {
        if self.changed_at.is_some_and(|t| now - t > 1.0) {
            return self.save();
        }
        Ok(())
    }

    pub fn save(&mut self) -> Result<(), String> {
        self.changed_at = None;
        match &self.path {
            Some(p) => self.results.save_to(p),
            None => Ok(()),
        }
    }

    pub fn waiting_to_save(&self) -> bool {
        self.changed_at.is_some()
    }

    /// Whether the step on show says what `what` is now (`live: cutter`).
    pub fn watches(&self, what: &str) -> bool {
        self.open && self.at().markers().iter().any(|m| matches!(m, Marker::Live(l) if l.iter().any(|w| w == what)))
    }

    fn file_path(&self, f: &TestFile) -> Option<PathBuf> {
        self.runs_dir.as_ref().map(|d| d.join(f.file))
    }
}

/// A step with nothing in it, for a checklist with no steps.
fn empty_step() -> &'static Step {
    static EMPTY: std::sync::OnceLock<Step> = std::sync::OnceLock::new();
    EMPTY.get_or_init(Step::default)
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute())
}

/// Seconds since 1970, for when a result changed.
fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// How a step stands, for the list down the side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standing {
    /// No result to give: the words before a phase's steps.
    Reading,
    NotStarted,
    Started,
    Done(Outcome),
}

fn standing(step: &Step, results: &Results) -> Standing {
    if !step.has_result() {
        return Standing::Reading;
    }
    match results.step(&step.id) {
        Some(r) => match r.outcome {
            Some(o) => Standing::Done(o),
            None if r.is_empty() => Standing::NotStarted,
            None => Standing::Started,
        },
        None => Standing::NotStarted,
    }
}

/// A step's mark: a tick for passed, a cross for failed, a dash for skipped, a dot once
/// it's started, a ring before.
fn paint_standing(ui: &Ui, r: Rect, s: Standing, t: &Tokens) {
    let p = ui.painter();
    let c = r.center();
    match s {
        Standing::Reading => {
            p.circle_filled(c, 2.5, t.text_faint);
        }
        Standing::NotStarted => {
            p.circle_stroke(c, 6.5, egui::Stroke::new(1.5, t.text_faint));
        }
        Standing::Started => {
            p.circle_stroke(c, 6.5, egui::Stroke::new(1.5, t.accent));
            p.circle_filled(c, 3.0, t.accent);
        }
        Standing::Done(Outcome::Passed) => {
            craft_ui::icons::paint(ui, r, "circle-check", t.success);
        }
        Standing::Done(Outcome::Failed) => {
            p.circle_filled(c, 7.5, t.danger);
            craft_ui::icons::paint(ui, r.shrink(3.5), "x", t.text_on_accent);
        }
        Standing::Done(Outcome::Skipped) => {
            p.circle_stroke(c, 6.5, egui::Stroke::new(1.5, t.text_muted));
            craft_ui::icons::paint(ui, r.shrink(3.5), "minus", t.text_muted);
        }
    }
}

fn standing_words(s: Standing) -> &'static str {
    match s {
        Standing::Reading => "",
        Standing::NotStarted => ", not started",
        Standing::Started => ", started",
        Standing::Done(Outcome::Passed) => ", passed",
        Standing::Done(Outcome::Failed) => ", failed",
        Standing::Done(Outcome::Skipped) => ", skipped",
    }
}

/// What the side list calls a step: a section's own words go by the section's name, or say
/// what they're about when the section's name is over them.
fn side_label(section: &checklist::Section, step: &Step) -> String {
    match (step.overview, section.title.is_empty(), section.steps.len()) {
        (true, true, _) => "About this checklist".to_owned(),
        (true, false, 1) => section.title.clone(),
        (true, false, _) if section.title.starts_with("Phase") => "About this phase".to_owned(),
        (true, false, _) => "Introduction".to_owned(),
        _ => step.heading(),
    }
}

/// Whether the side list puts a section's name over its steps: not over a section that's only
/// its own words, which goes by its name.
fn side_heading(section: &checklist::Section) -> bool {
    !section.title.is_empty() && !(section.steps.len() == 1 && section.steps.first().is_some_and(|s| s.overview))
}

// ---- Markdown in a step's words ----

/// Bold, italics and code, carried from one run of words to the next, as a blank can come in
/// the middle of them.
#[derive(Clone, Copy, Debug, Default)]
struct Marks {
    bold: bool,
    italic: bool,
    code: bool,
}

/// Lay out `text`, Markdown and all, at the end of `job`.
fn append(job: &mut LayoutJob, text: &str, marks: &mut Marks, ctx: &egui::Context, size: f32, colour: Color32, t: &Tokens) {
    let mut run = String::new();
    let flush = |job: &mut LayoutJob, run: &mut String, m: Marks, colour: Color32| {
        if run.is_empty() {
            return;
        }
        let font = if m.code {
            craft_ui::fonts::mono(size - 1.0)
        } else if m.bold {
            craft_ui::fonts::semibold(ctx, size)
        } else {
            craft_ui::fonts::regular(size)
        };
        let format = TextFormat {
            font_id: font,
            color: colour,
            italics: m.italic && !m.code,
            background: if m.code { t.hover } else { Color32::TRANSPARENT },
            ..Default::default()
        };
        job.append(&std::mem::take(run), 0.0, format);
    };
    let mut i = 0;
    while let Some(rest) = text.get(i..) {
        let Some(c) = rest.chars().next() else { break };
        if marks.code {
            if c == '`' {
                flush(job, &mut run, *marks, colour);
                marks.code = false;
            } else {
                run.push(c);
            }
            i += c.len_utf8();
            continue;
        }
        let next = rest.chars().nth(1);
        match c {
            '`' => {
                flush(job, &mut run, *marks, colour);
                marks.code = true;
            }
            '*' if next == Some('*') => {
                flush(job, &mut run, *marks, colour);
                marks.bold = !marks.bold;
                i += 1;
            }
            '*' if marks.italic || next.is_some_and(|n| !n.is_whitespace()) => {
                flush(job, &mut run, *marks, colour);
                marks.italic = !marks.italic;
            }
            '\\' if next.is_some() => {
                if let Some(n) = next {
                    run.push(n);
                    i += n.len_utf8();
                }
            }
            '[' => {
                // A link: its words, in the link colour.
                let link = rest.find("](").and_then(|close| rest.get(close..)?.find(')').map(|end| (close, close + end)));
                match link {
                    Some((close, end)) => {
                        flush(job, &mut run, *marks, colour);
                        run.push_str(&checklist::plain(rest.get(1..close).unwrap_or("")));
                        flush(job, &mut run, *marks, t.accent_text);
                        i += end + 1;
                        continue;
                    }
                    None => run.push(c),
                }
            }
            _ => run.push(c),
        }
        i += c.len_utf8();
    }
    flush(job, &mut run, *marks, colour);
}

fn rich(text: &str, ctx: &egui::Context, size: f32, colour: Color32, t: &Tokens) -> LayoutJob {
    let mut job = LayoutJob::default();
    append(&mut job, text, &mut Marks::default(), ctx, size, colour, t);
    job
}

/// The spans in runs to lay out together, each wide blank a run of its own. "Notes:" before
/// the notes box goes, as the box has a heading of its own.
fn span_groups(spans: &[Span]) -> Vec<&[Span]> {
    let mut groups = Vec::new();
    let mut start = 0;
    for (k, s) in spans.iter().enumerate() {
        if let Span::Blank(b) = s
            && wide(b)
        {
            let before = spans.get(start..k).unwrap_or(&[]);
            let heading = matches!(before, [Span::Text(x)] if b.key == NOTES && x.trim() == "Notes:");
            groups.push(if heading { &[] } else { before });
            groups.push(spans.get(k..=k).unwrap_or(&[]));
            start = k + 1;
        }
    }
    groups.push(spans.get(start..).unwrap_or(&[]));
    groups
}

/// A blank that gets a box of its own across the width: notes, and long blanks.
fn wide(b: &checklist::Blank) -> bool {
    b.key == NOTES || b.at.len() >= 30
}

/// A step's words, with numbers in a table looked at as numbers.
fn filter_number(text: &str) -> bool {
    text.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+' | ' '))
}

impl App {
    /// Open the walkthrough, at the step last shown.
    pub(super) fn open_walk(&mut self) {
        self.walk.open = true;
        self.walk.visited = true;
        self.walk.to_top = true;
    }

    /// Leave the walkthrough for Home or a project, saving what's changed.
    pub(super) fn close_walk(&mut self) {
        if !self.walk.open {
            return;
        }
        self.walk.open = false;
        if self.walk.waiting_to_save()
            && let Err(e) = self.walk.save()
        {
            self.toasts.push(Toast::error(e));
        }
    }

    pub(super) fn save_walk_if_due(&mut self, now: f64) {
        if let Err(e) = self.walk.save_if_due(now) {
            self.toasts.push(Toast::error(e));
        }
    }

    /// Whether a step's command could run now, on the project in its tab even with Home or
    /// the walkthrough in front.
    fn walk_command_enabled(&mut self, id: &str) -> bool {
        let home = self.home;
        if !self.docs.is_empty() {
            self.home = false;
        }
        let on = self.command_enabled(id);
        self.home = home;
        on
    }

    /// What's open to show a section in: a project, a design, or neither.
    fn place_ready(&self, needs: Needs) -> bool {
        let Some(d) = self.docs.get(self.active) else { return false };
        match needs {
            Needs::Any => true,
            Needs::Cards => !d.project.is_design(),
            Needs::Design => d.project.is_design(),
        }
    }

    /// Do what a step's button says.
    pub(super) fn walk_action(&mut self, ctx: &egui::Context, a: Action) {
        match a {
            Action::Command(id) => {
                if !self.docs.is_empty() {
                    self.home = false;
                }
                self.pending.push(id.to_owned());
            }
            Action::Open(file, mode) => self.open_test_file(file, mode),
            Action::Show(place) => {
                if !self.place_ready(place.needs) {
                    return;
                }
                self.home = false;
                self.mode = place.mode;
                self.close_walk();
                reveal(ctx, place.salt);
            }
        }
    }

    /// Open a test file in `~/hardware-runs`, made first if it isn't there yet, at `mode`.
    fn open_test_file(&mut self, file: &TestFile, mode: Option<Mode>) {
        let Some(path) = self.walk.file_path(file) else {
            self.toasts.push(Toast::error("HOME isn't set, so there's no ~/hardware-runs to keep the test files in."));
            return;
        };
        if !path.exists() {
            let mut project = if file.design {
                crate::project::Project::new_design()
            } else {
                let mut p = crate::project::Project::default();
                if let Some(d) = self.docs.get(self.active) {
                    p.layout = d.project.layout.clone();
                }
                p
            };
            if let Some(design) = &mut project.design {
                // A Letter sheet on the 12 × 12 in mat, as the checklist has it.
                design.mat = crate::cutter::gpgl::Mat::Mat12x12;
                design.material = crate::design::Material { w: 215.9, h: 279.4 };
            }
            let made = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .map_err(|e| e.to_string())
                .and_then(|()| project.save(&path).map_err(|e| e.to_string()));
            match made {
                Ok(_) => {
                    let then = if file.design { "Try materials from its Cut step." } else { "Add its cards." };
                    self.toasts.push(Toast::success(format!("Made {} in {}. {then}", file.file, display_dir(&path))));
                }
                Err(e) => {
                    self.toasts.push(Toast::error(format!("Couldn't make {}: {e}", path.display())));
                    return;
                }
            }
        }
        self.close_walk();
        self.open_project(&path);
        if !self.home {
            self.mode = mode.filter(|m| self.modes().contains(m)).unwrap_or(Mode::Cards);
        }
    }

    /// Run a step's command line in the background, to show what it says there in the step.
    fn walk_run(&mut self, ctx: &egui::Context, text: &str) {
        let slot = Arc::new(Mutex::new(Run::Running));
        self.walk.runs.insert(text.to_owned(), slot.clone());
        let (program, args) = match command_line(text, &self.exe, home().as_deref()) {
            Ok(c) => c,
            Err(e) => {
                if let Ok(mut s) = slot.lock() {
                    *s = Run::Done { ok: false, text: e };
                }
                return;
            }
        };
        #[cfg(test)]
        {
            let _ = (program, args, ctx);
            self.walk.ran.push(text.to_owned());
            if let Ok(mut s) = slot.lock() {
                *s = Run::Done { ok: true, text: String::new() };
            }
        }
        #[cfg(not(test))]
        {
            let ctx = ctx.clone();
            let _ = std::thread::Builder::new().name("checklist-run".into()).spawn(move || {
                let out = std::process::Command::new(&program).args(&args).stdin(std::process::Stdio::null()).output();
                let done = match out {
                    Ok(o) => {
                        let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
                        let err = String::from_utf8_lossy(&o.stderr);
                        if !err.trim().is_empty() {
                            if !text.is_empty() && !text.ends_with('\n') {
                                text.push('\n');
                            }
                            text.push_str(&err);
                        }
                        let text: String = text.chars().take(20_000).collect();
                        Run::Done { ok: o.status.success(), text: if text.trim().is_empty() { "It said nothing.".into() } else { text } }
                    }
                    Err(e) => Run::Done { ok: false, text: format!("Couldn't run it: {e}") },
                };
                if let Ok(mut s) = slot.lock() {
                    *s = done;
                }
                ctx.request_repaint();
            });
        }
    }

    /// Export the checklist filled in, as Markdown or JSON by the name chosen.
    pub(super) fn export_walk(&mut self, ctx: &egui::Context) {
        let (date, _) = crate::history::local_date_time(now_secs());
        let name = format!("hardware-checklist {date}.md");
        self.jobs.dialog(ctx, DialogPurpose::SaveChecklist, move || {
            rfd::FileDialog::new()
                .set_title("Export the hardware checklist")
                .set_file_name(name)
                .add_filter("Markdown", &["md"])
                .add_filter("JSON", &["json"])
                .save_file()
                .into_iter()
                .collect()
        });
    }

    /// The checklist filled in, at `path`: JSON if its name ends in `.json`, else Markdown.
    pub(super) fn export_walk_to(&mut self, path: PathBuf) {
        let path = if path.extension().is_some() { path } else { path.with_extension("md") };
        let list = Checklist::built_in();
        let now = now_secs();
        let (date, time) = crate::history::local_date_time(now);
        let version = env!("CARGO_PKG_VERSION");
        let text = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
            let value = checklist::json(list, &self.walk.results, version, &format!("{date} {time}"));
            serde_json::to_string_pretty(&value).map_err(|e| e.to_string())
        } else {
            let (done, of) = self.walk.results.progress(list);
            let note = format!("*Filled in with MagicCraft {version} on {date} at {time}: {done} of {of} steps done.*");
            Ok(checklist::markdown(list, &self.walk.results, checklist::TEXT, &note))
        };
        match text.and_then(|t| std::fs::write(&path, t).map_err(|e| e.to_string())) {
            Ok(()) => self.toasts.push(Toast::success(format!("Saved the checklist to {}.", super::file_name(&path)))),
            Err(e) => self.toasts.push(Toast::error(format!("Couldn't save {}: {e}", path.display()))),
        }
    }

    // ---- the view ----

    pub(super) fn walk_view(&mut self, ui: &mut Ui, body: Rect, t: &Tokens) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let list = Checklist::built_in();
        let step = self.walk.at();
        if self.walk.results.at.is_empty() {
            self.walk.results.at.clone_from(&step.id);
        }
        // Ask the printer once a visit, for a step that says what it has.
        if (self.walk.watches("inks") || self.walk.watches("paper") || self.walk.watches("printer")) && self.walk.asked_printer != step.id {
            self.walk.asked_printer.clone_from(&step.id);
            if self.printer_info.is_none() {
                self.refresh_printer_info(&ctx);
            }
        }
        ui.painter().rect_filled(body, 0.0, t.bg);
        let side_w = SIDE_W.min(body.width() * 0.4);
        let side = Rect::from_min_size(body.min, vec2(side_w, body.height()));
        let main = Rect::from_min_max(egui::pos2(side.right(), body.top()), body.max);
        ui.painter().rect_filled(side, 0.0, t.surface);
        ui.painter().vline(side.right() - 0.5, side.y_range(), egui::Stroke::new(1.0, t.divider));
        let mut go = None;
        ui.scope_builder(UiBuilder::new().max_rect(side.shrink2(vec2(space::SM, space::MD))), |ui| {
            go = self.walk_side(ui, list, step, t);
        });
        let inner = main.shrink2(vec2(space::XL, space::LG));
        ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
            let mut scroll = egui::ScrollArea::vertical().id_salt("walk-step").auto_shrink([false, false]);
            if std::mem::take(&mut self.walk.to_top) {
                scroll = scroll.vertical_scroll_offset(0.0);
            }
            scroll.show(ui, |ui| {
                ui.set_max_width(TEXT_W.min(ui.available_width()));
                if let Some(id) = self.walk_step(ui, list, step, t) {
                    go = Some(id);
                }
                super::keyboard::follow_focus(ui);
            });
        });
        if let Some(id) = go {
            self.walk.go_to(&id, now);
        }
    }

    /// The steps down the side, each with how it stands. Returns the step chosen.
    fn walk_side(&mut self, ui: &mut Ui, list: &'static Checklist, at: &Step, t: &Tokens) -> Option<String> {
        let mut go = None;
        let (done, of) = self.walk.results.progress(list);
        ui.label(RichText::new("Set up the cutter and printer").font(craft_ui::fonts::semibold(ui.ctx(), type_size::TITLE)).color(t.text));
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{done} of {of} steps done")).size(type_size::SMALL).color(t.text_muted));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let export = craft_ui::button_with_icon(ui, Some("file-down"), "Export\u{2026}", Variant::Ghost);
                let tip = craft_ui::Tip::new("Save the checklist filled in, as Markdown or JSON");
                if craft_ui::with_tip(export, &tip).clicked() {
                    self.pending.push("help.walkthrough_export".into());
                }
            });
        });
        ui.add_space(space::SM);
        egui::ScrollArea::vertical().id_salt("walk-side").auto_shrink([false, false]).show(ui, |ui| {
            for section in &list.sections {
                if side_heading(section) {
                    ui.add_space(space::SM);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&section.title).font(craft_ui::fonts::semibold(ui.ctx(), type_size::SMALL)).color(t.text_muted),
                        )
                        .wrap(),
                    );
                    ui.add_space(space::XS);
                }
                for step in &section.steps {
                    let label = side_label(section, step);
                    let s = standing(step, &self.walk.results);
                    let selected = step.id == at.id;
                    let w = ui.available_width();
                    let (r, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
                    let optional = if step.optional() { ", optional" } else { "" };
                    access::choice(&resp, selected, &format!("{label}{optional}{}", standing_words(s)));
                    if selected {
                        ui.painter().rect_filled(r, radius::SM, t.accent_soft);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, radius::SM, t.hover);
                    }
                    let mark = Rect::from_center_size(egui::pos2(r.left() + 12.0, r.center().y), vec2(16.0, 16.0));
                    paint_standing(ui, mark, s, t);
                    let colour = if selected { t.accent_text } else { t.text };
                    let font = if selected { craft_ui::fonts::medium(ui.ctx(), type_size::BODY) } else { craft_ui::fonts::regular(type_size::BODY) };
                    let text_rect = Rect::from_min_max(egui::pos2(r.left() + 26.0, r.top()), egui::pos2(r.right() - 4.0, r.bottom()));
                    let galley = ui.painter().layout(label.clone(), font, colour, f32::INFINITY);
                    let galley = if galley.size().x > text_rect.width() {
                        let mut job = LayoutJob::simple_singleline(
                            label,
                            galley.job.sections.first().map(|s| s.format.font_id.clone()).unwrap_or_default(),
                            colour,
                        );
                        job.wrap = egui::text::TextWrapping::truncate_at_width(text_rect.width());
                        ui.painter().layout_job(job)
                    } else {
                        galley
                    };
                    ui.painter().galley(egui::pos2(text_rect.left(), r.center().y - galley.size().y / 2.0), galley, colour);
                    if resp.clicked() {
                        go = Some(step.id.clone());
                    }
                    if selected && self.walk.to_top {
                        resp.scroll_to_me(Some(Align::Center));
                    }
                }
            }
            super::keyboard::follow_focus(ui);
        });
        go
    }

    /// The step on show. Returns the step to go to, from Previous or Next.
    fn walk_step(&mut self, ui: &mut Ui, list: &'static Checklist, step: &'static Step, t: &Tokens) -> Option<String> {
        let steps: Vec<(&checklist::Section, &Step)> = list.steps().collect();
        let i = steps.iter().position(|(_, s)| s.id == step.id).unwrap_or(0);
        let section = steps.get(i).map(|(s, _)| *s);
        if let Some(sec) = section.filter(|s| !s.title.is_empty() && !step.overview) {
            ui.label(RichText::new(&sec.title).size(type_size::SMALL).color(t.text_muted));
        }
        ui.horizontal_wrapped(|ui| {
            let title = if step.overview && section.is_some_and(|s| s.title.is_empty()) { step.title.clone() } else { step.heading() };
            ui.label(RichText::new(title).font(craft_ui::fonts::semibold(ui.ctx(), type_size::HEADING)).color(t.text));
            if !step.tag.is_empty() {
                ui.label(RichText::new(format!("({})", step.tag)).size(type_size::BODY).color(t.text_muted));
            }
        });
        ui.add_space(space::MD);
        let mut shown_result = false;
        self.walk_blocks(ui, step, &step.blocks, &mut shown_result, t);
        if step.has_result() && !shown_result {
            ui.add_space(space::SM);
            self.walk_result(ui, step, t);
        }
        if !step.has_notes_line() && (step.has_result() || !self.walk.results.step(&step.id).is_none_or(|r| r.value(NOTES).is_empty())) {
            ui.add_space(space::SM);
            self.walk_notes(ui, step, t);
        }
        ui.add_space(space::LG);
        ui.separator();
        ui.add_space(space::SM);
        let mut go = None;
        ui.horizontal(|ui| {
            if let Some((_, prev)) = i.checked_sub(1).and_then(|p| steps.get(p)) {
                let b = craft_ui::button_with_icon(ui, Some("chevron-left"), "Previous", Variant::Secondary);
                if craft_ui::with_tip(b, &craft_ui::Tip::new(&prev.heading())).clicked() {
                    go = Some(prev.id.clone());
                }
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if let Some((_, next)) = steps.get(i + 1) {
                    let b = craft_ui::button_with_icon(ui, Some("chevron-right"), &format!("Next: {}", short(&next.heading(), 40)), Variant::Primary);
                    if craft_ui::with_tip(b, &craft_ui::Tip::new(&next.heading())).clicked() {
                        go = Some(next.id.clone());
                    }
                }
            });
        });
        ui.add_space(space::XL);
        go
    }

    fn walk_blocks(&mut self, ui: &mut Ui, step: &'static Step, blocks: &'static [Block], shown_result: &mut bool, t: &Tokens) {
        let mut buttons: Vec<&'static Marker> = Vec::new();
        // A step can have more than one, as 1.1 has for Bluetooth and for USB.
        let mut folds = 0;
        for b in blocks {
            if let Block::Marker { marker: m @ (Marker::Do(_) | Marker::Run(_)), .. } = b {
                buttons.push(m);
                continue;
            }
            self.walk_buttons(ui, &std::mem::take(&mut buttons), t);
            match b {
                Block::Para(p) => self.walk_para(ui, step, p, shown_result, t),
                Block::List(items) => {
                    for item in items {
                        self.walk_item(ui, step, item, shown_result, t);
                    }
                    ui.add_space(space::XS);
                }
                Block::Table(table) => self.walk_table(ui, step, table, t),
                Block::Code { text, .. } => code(ui, text, t, &mut self.toasts),
                Block::Marker { marker, .. } => self.walk_marker(ui, marker, t),
                Block::IfNot(inner) => {
                    folds += 1;
                    self.walk_if_not(ui, step, inner, folds, shown_result, t);
                }
            }
        }
        self.walk_buttons(ui, &buttons, t);
    }

    fn walk_marker(&mut self, ui: &mut Ui, marker: &Marker, t: &Tokens) {
        match marker {
            Marker::Live(what) => {
                for w in what.iter().filter(|w| LIVE.contains(&w.as_str())) {
                    self.walk_live(ui, w, t);
                }
            }
            Marker::Figure { name, args } => super::figures::show(ui, name, args, t),
            Marker::Step(_) | Marker::Do(_) | Marker::Run(_) => {}
        }
    }

    /// A paragraph: its words with boxes for its blanks. Passing is shown with the result.
    fn walk_para(&mut self, ui: &mut Ui, step: &'static Step, p: &'static Para, shown_result: &mut bool, t: &Tokens) {
        match p.kind {
            ParaKind::Passes => {
                egui::Frame::new()
                    .fill(t.accent_soft)
                    .corner_radius(egui::CornerRadius::same(radius::LG))
                    .inner_margin(egui::Margin::same(space::MD as i8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        self.walk_spans(ui, step, &p.spans, t);
                        if step.has_result() && !*shown_result {
                            *shown_result = true;
                            ui.add_space(space::SM);
                            self.walk_result(ui, step, t);
                        }
                    });
                ui.add_space(space::SM);
            }
            _ => {
                self.walk_spans(ui, step, &p.spans, t);
                ui.add_space(space::SM);
            }
        }
    }

    /// Words with blanks in them: a short blank is a box in the line, a long one (and the
    /// notes) a box across the width under the words before it.
    fn walk_spans(&mut self, ui: &mut Ui, step: &'static Step, spans: &'static [Span], t: &Tokens) {
        let mut marks = Marks::default();
        for group in span_groups(spans) {
            match group {
                [] => {}
                [Span::Blank(b)] if wide(b) => self.walk_wide_blank(ui, step, b, t),
                _ if group.iter().all(|s| matches!(s, Span::Text(x) if x.trim().is_empty())) => {}
                _ if group.iter().all(|s| matches!(s, Span::Text(_))) => {
                    let mut job = LayoutJob::default();
                    for s in group {
                        if let Span::Text(x) = s {
                            append(&mut job, x, &mut marks, ui.ctx(), type_size::BODY, t.text, t);
                        }
                    }
                    job.wrap.max_width = ui.available_width();
                    ui.add(egui::Label::new(job).wrap());
                }
                _ => {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for s in group {
                            match s {
                                Span::Text(x) => {
                                    let mut job = LayoutJob::default();
                                    append(&mut job, x, &mut marks, ui.ctx(), type_size::BODY, t.text, t);
                                    ui.add(egui::Label::new(job).wrap());
                                }
                                Span::Blank(b) => self.walk_blank(ui, step, b),
                            }
                        }
                    });
                }
            }
        }
    }

    fn walk_value(&self, step: &Step, key: &str) -> String {
        self.walk.results.step(&step.id).map(|r| r.value(key).to_owned()).unwrap_or_default()
    }

    fn walk_set(&mut self, ui: &Ui, step: &Step, key: &str, value: &str) {
        let now = ui.input(|i| i.time);
        self.walk.results.set_value(&step.id, key, value, now_secs());
        self.walk.touched(now);
    }

    fn walk_blank(&mut self, ui: &mut Ui, step: &'static Step, b: &checklist::Blank) {
        let mut v = self.walk_value(step, &b.key);
        if b.choice {
            self.walk_yes_no(ui, step, &b.key, &v);
            return;
        }
        let w = (b.at.len() as f32 * 7.0).clamp(56.0, 260.0);
        let resp = ui.add(egui::TextEdit::singleline(&mut v).desired_width(w).hint_text(RichText::new("…")));
        access::name(&resp, &b.key);
        if resp.changed() {
            self.walk_set(ui, step, &b.key, &v);
        }
    }

    fn walk_wide_blank(&mut self, ui: &mut Ui, step: &'static Step, b: &checklist::Blank, t: &Tokens) {
        if b.key == NOTES {
            self.walk_notes(ui, step, t);
            return;
        }
        let mut v = self.walk_value(step, &b.key);
        let resp = ui.add(egui::TextEdit::singleline(&mut v).desired_width(ui.available_width()));
        access::name(&resp, &b.key);
        if resp.changed() {
            self.walk_set(ui, step, &b.key, &v);
        }
    }

    fn walk_notes(&mut self, ui: &mut Ui, step: &'static Step, t: &Tokens) {
        ui.label(RichText::new("Notes").font(craft_ui::fonts::medium(ui.ctx(), type_size::BODY)).color(t.text));
        let mut v = self.walk_value(step, NOTES);
        let resp = ui.add(
            egui::TextEdit::multiline(&mut v)
                .desired_rows(3)
                .desired_width(ui.available_width())
                .hint_text("What happened, what the app said, what you changed"),
        );
        access::name(&resp, &format!("Notes for {}", step.heading()));
        if resp.changed() {
            self.walk_set(ui, step, NOTES, &v);
        }
        ui.add_space(space::SM);
    }

    /// Passed, failed or skipped.
    fn walk_result(&mut self, ui: &mut Ui, step: &'static Step, t: &Tokens) {
        let current = self.walk.results.step(&step.id).and_then(|r| r.outcome);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Result").font(craft_ui::fonts::medium(ui.ctx(), type_size::BODY)).color(t.text));
            ui.add_space(space::SM);
            let mut i = current.and_then(|o| Outcome::ALL.iter().position(|x| *x == o)).map_or(0, |p| p + 1);
            let labels = ["Not yet", "Passed", "Failed", "Skipped"];
            if craft_ui::segmented(ui, &mut i, &labels).changed() {
                let now = ui.input(|i| i.time);
                let outcome = i.checked_sub(1).and_then(|p| Outcome::ALL.get(p)).copied();
                self.walk.results.step_mut(&step.id, now_secs()).outcome = outcome;
                self.walk.touched(now);
            }
        });
    }

    /// Something to do: its tick, its number and words, and what's under it.
    fn walk_item(&mut self, ui: &mut Ui, step: &'static Step, item: &'static Item, shown_result: &mut bool, t: &Tokens) {
        ui.horizontal_top(|ui| {
            match &item.todo {
                Some(todo) => {
                    let mut on = self.walk.results.step(&step.id).is_some_and(|r| r.done.contains(&todo.key));
                    let resp = ui.add(egui::Checkbox::without_text(&mut on));
                    let words = checklist::plain(&checklist::spans_text(&item.spans));
                    access::checkbox(&resp, on, &format!("{}. {}", todo.number, short(&words, 120)));
                    if resp.changed() {
                        let now = ui.input(|i| i.time);
                        let r = self.walk.results.step_mut(&step.id, now_secs());
                        if on {
                            r.done.insert(todo.key.clone());
                        } else {
                            r.done.remove(&todo.key);
                        }
                        self.walk.touched(now);
                    }
                    ui.label(RichText::new(format!("{}.", todo.number)).font(craft_ui::fonts::medium(ui.ctx(), type_size::BODY)).color(t.text_muted));
                }
                None => {
                    let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 2.5, t.text_muted);
                }
            }
            ui.vertical(|ui| {
                self.walk_spans(ui, step, &item.spans, t);
                if !item.blocks.is_empty() {
                    ui.add_space(space::XS);
                    self.walk_blocks(ui, step, &item.blocks, shown_result, t);
                }
            });
        });
        ui.add_space(space::XS);
    }

    /// A table, with boxes in its empty cells: numbers, yes or no, or words.
    fn walk_table(&mut self, ui: &mut Ui, step: &'static Step, table: &'static Table, t: &Tokens) {
        egui::ScrollArea::horizontal()
            .id_salt(("walk-table", step.id.as_str(), table.rows.first().map_or(0, |r| r.line)))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Grid::new(("walk-grid", step.id.as_str(), table.rows.first().map_or(0, |r| r.line)))
                    .striped(true)
                    .spacing(vec2(space::MD, space::XS))
                    .max_col_width(240.0)
                    .show(ui, |ui| {
                        for h in &table.header {
                            let job = rich(h, ui.ctx(), type_size::SMALL, t.text_muted, t);
                            ui.add(egui::Label::new(job).wrap());
                        }
                        ui.end_row();
                        for row in &table.rows {
                            for cell in &row.cells {
                                match cell {
                                    Cell::Text(s) => {
                                        let job = rich(s, ui.ctx(), type_size::BODY, t.text, t);
                                        ui.add(egui::Label::new(job).wrap());
                                    }
                                    Cell::Field(f) => self.walk_field(ui, step, f),
                                }
                            }
                            ui.end_row();
                        }
                    });
            });
        ui.add_space(space::SM);
    }

    fn walk_field(&mut self, ui: &mut Ui, step: &'static Step, f: &checklist::Field) {
        let mut v = self.walk_value(step, &f.key);
        match f.kind {
            FieldKind::YesNo => self.walk_yes_no(ui, step, &f.key, &v),
            FieldKind::Number => {
                let resp = ui.add(egui::TextEdit::singleline(&mut v).desired_width(72.0));
                access::name(&resp, &f.key);
                if resp.changed() && filter_number(&v) {
                    self.walk_set(ui, step, &f.key, &v);
                }
            }
            FieldKind::Text => {
                let resp = ui.add(egui::TextEdit::singleline(&mut v).desired_width(160.0));
                access::name(&resp, &f.key);
                if resp.changed() {
                    self.walk_set(ui, step, &f.key, &v);
                }
            }
        }
    }

    /// Yes or No, kept as `yes` or `no`, named by what it answers.
    fn walk_yes_no(&mut self, ui: &mut Ui, step: &'static Step, key: &str, v: &str) {
        let mut i = match v {
            "yes" => 0,
            "no" => 1,
            _ => usize::MAX,
        };
        ui.scope(|ui| {
            let resp = craft_ui::segmented(ui, &mut i, &["Yes", "No"]);
            access::name(&resp, key);
            if resp.changed() {
                self.walk_set(ui, step, key, if i == 0 { "yes" } else { "no" });
            }
        });
    }

    /// What to look at when a step doesn't pass, folded away until it fails or you open it.
    fn walk_if_not(&mut self, ui: &mut Ui, step: &'static Step, inner: &'static [Block], n: usize, shown_result: &mut bool, t: &Tokens) {
        let failed = self.walk.results.step(&step.id).and_then(|r| r.outcome) == Some(Outcome::Failed);
        let id = ui.make_persistent_id(("walk-if-not", step.id.as_str(), n));
        let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(failed);
        let title = "If it doesn't pass";
        let h = t.control_height();
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::CollapsingHeader, true, open, title));
        if resp.clicked() {
            open = !open;
            ui.data_mut(|d| d.insert_temp(id, open));
        }
        if resp.hovered() {
            ui.painter().rect_filled(rect, radius::SM, t.hover);
        }
        let chevron = Rect::from_center_size(egui::pos2(rect.left() + 10.0, rect.center().y), vec2(12.0, 12.0));
        craft_ui::icons::paint(ui, chevron, if open { "chevron-down" } else { "chevron-right" }, t.text_muted);
        ui.painter().text(
            egui::pos2(rect.left() + 22.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            title,
            craft_ui::fonts::medium(ui.ctx(), type_size::BODY),
            t.text,
        );
        if open {
            ui.indent(id.with("body"), |ui| self.walk_blocks(ui, step, inner, shown_result, t));
        }
        ui.add_space(space::SM);
    }

    /// The buttons of a run of `do:` and `run:` markers, and what each command line said.
    fn walk_buttons(&mut self, ui: &mut Ui, markers: &[&'static Marker], t: &Tokens) {
        if markers.is_empty() {
            return;
        }
        let ctx = ui.ctx().clone();
        let mut asked = None;
        let mut run = None;
        ui.horizontal_wrapped(|ui| {
            for m in markers {
                match m {
                    Marker::Do(text) => {
                        let Ok(a) = action(text) else { continue };
                        let (label, icon, enabled, why) = self.action_button(a);
                        ui.add_enabled_ui(enabled, |ui| {
                            let b = craft_ui::button_with_icon(ui, Some(icon), &label, Variant::Secondary);
                            let b = if enabled { b } else { b.on_disabled_hover_text(why) };
                            if b.clicked() {
                                asked = Some(a);
                            }
                        });
                    }
                    Marker::Run(text) => {
                        let running = self.walk.runs.get(text.as_str()).is_some_and(|s| s.lock().is_ok_and(|r| *r == Run::Running));
                        ui.add_enabled_ui(!running, |ui| {
                            let b = craft_ui::button_with_icon(ui, Some("rotate-cw"), &format!("Run {}", short(text, 48)), Variant::Ghost);
                            if craft_ui::with_tip(b, &craft_ui::Tip::new(text).detail("Shows what it says here. Nothing needs your password."))
                                .clicked()
                            {
                                run = Some(text.clone());
                            }
                        });
                    }
                    _ => {}
                }
            }
        });
        for m in markers {
            if let Marker::Run(text) = m
                && let Some(slot) = self.walk.runs.get(text.as_str())
            {
                let said = slot.lock().map(|r| r.clone()).unwrap_or(Run::Running);
                match said {
                    Run::Running => {
                        ui.label(RichText::new(format!("Running {text}\u{2026}")).size(type_size::SMALL).color(t.text_muted));
                    }
                    Run::Done { ok, text: out } => {
                        let head = if ok { format!("{text} said:") } else { format!("{text} failed:") };
                        ui.label(RichText::new(head).size(type_size::SMALL).color(if ok { t.text_muted } else { t.warning }));
                        output(ui, &out, t);
                    }
                }
            }
        }
        ui.add_space(space::XS);
        if let Some(a) = asked {
            self.walk_action(&ctx, a);
        }
        if let Some(text) = run {
            self.walk_run(&ctx, &text);
        }
    }

    /// A button's label, icon, whether it can be pressed now, and why not.
    fn action_button(&mut self, a: Action) -> (String, &'static str, bool, String) {
        match a {
            Action::Command("cut.dry_run") => {
                let label = if self.dry_run { "Turn Dry run off" } else { "Turn Dry run on" };
                (label.to_owned(), "scissors", !self.cutting(), "Not while cutting.".to_owned())
            }
            Action::Command(id) => {
                let (label, icon) = match super::commands::find(id) {
                    Some(c) => (c.label.to_owned(), c.icon.unwrap_or("check")),
                    None if id == "print.refresh_info" => ("Ask the printer again".to_owned(), "rotate-cw"),
                    None => (id.to_owned(), "check"),
                };
                let why = if self.docs.is_empty() { "Open the project this step uses first." } else { "Not with what's open now." };
                (label, icon, self.walk_command_enabled(id), why.to_owned())
            }
            Action::Open(file, mode) => {
                let exists = self.walk.file_path(file).is_some_and(|p| p.exists());
                let verb = if exists { "Open" } else { "Make" };
                let at = match mode {
                    Some(Mode::Cut) => ", Cut step",
                    Some(Mode::Print) => ", Print step",
                    _ => "",
                };
                let icon = if exists { "folder-open" } else { "file-plus" };
                (format!("{verb} {}{at}", file.file), icon, self.walk.runs_dir.is_some(), "HOME isn't set.".to_owned())
            }
            Action::Show(place) => {
                let why = match place.needs {
                    Needs::Any => "Open a project or a design first.",
                    Needs::Cards => "Open a project of cards first, such as hardware-test.mtgproxy.",
                    Needs::Design => "Open a design first, such as blade-trials.mcdesign.",
                };
                (format!("Show {}", place.label), "chevron-right", self.place_ready(place.needs), why.to_owned())
            }
        }
    }

    /// What the app sees now: `live: WHAT`.
    fn walk_live(&mut self, ui: &mut Ui, what: &str, t: &Tokens) {
        let lines = self.live_lines(what);
        egui::Frame::new()
            .fill(t.surface)
            .stroke(egui::Stroke::new(1.0, t.border))
            .corner_radius(egui::CornerRadius::same(radius::MD))
            .inner_margin(egui::Margin::symmetric(space::MD as i8, space::SM as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (tone, text) in lines {
                    ui.horizontal_top(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        let (icon, colour) = match tone {
                            Tone::Good => ("circle-check", t.success),
                            Tone::Warn => ("triangle-alert", t.warning),
                            Tone::Info => ("info", t.accent),
                        };
                        craft_ui::icons::paint(ui, r, icon, colour);
                        ui.add(egui::Label::new(RichText::new(text).size(type_size::BODY).color(t.text)).wrap());
                    });
                }
            });
        ui.add_space(space::SM);
    }

    /// What the app sees of `what`, a line each: "Found the Cameo 5 Alpha", "No printer found".
    pub(super) fn live_lines(&self, what: &str) -> Vec<(Tone, String)> {
        let mut out = Vec::new();
        match what {
            "cutter" => {
                if self.dry_run {
                    out.push((Tone::Info, "Dry run is on: nothing is sent to a cutter.".to_owned()));
                }
                match &self.cutters {
                    Some(search) => match search.pick(self.settings.cutter.as_deref()) {
                        Some(c) => {
                            match c.problem() {
                                Some(e) => out.push((Tone::Warn, e.to_string())),
                                None => out.push((Tone::Good, format!("The app sees the cutter: {}.", c.label()))),
                            }
                            if c.ready() && c.is_bluetooth() {
                                out.push((Tone::Info, "Paired. It connects when a cut starts, so switch it on first.".to_owned()));
                            }
                            if let Some(i) = &self.cutter_info {
                                out.push((Tone::Info, format!("Firmware {}. {}.", i.firmware, i.tools)));
                            }
                        }
                        None if search.bluetooth_off => out.push((Tone::Warn, search.nothing().to_string())),
                        None => {
                            for p in &search.problems {
                                out.push((Tone::Warn, p.clone()));
                            }
                            out.push((Tone::Warn, "No cutter found yet. The app keeps looking while this step is on show.".to_owned()));
                        }
                    },
                    None => out.push((Tone::Info, "Looking for the cutter\u{2026}".to_owned())),
                }
            }
            "dry-run" => {
                out.push(if self.dry_run {
                    (Tone::Info, "Dry run is on: cuts go through without a cutter.".to_owned())
                } else {
                    (Tone::Info, "Dry run is off: cuts go to the cutter.".to_owned())
                });
            }
            "material" => {
                let s = &self.settings.cut;
                let material = self.settings.cut_material.as_deref().and_then(|id| crate::materials::find(&self.settings.materials, id));
                match material {
                    Some(m) => out.push((Tone::Good, format!("Cut › Material: {}. {}.", m.name, capital(&m.summary())))),
                    None => out.push((Tone::Info, "No material chosen under Cut › Material.".to_owned())),
                }
                let passes = if s.passes == 1 { "1 pass".to_owned() } else { format!("{} passes", s.passes) };
                out.push((Tone::Info, format!("Cut › Blade now: depth {}, force {}, speed {}, {passes}.", s.depth, s.force, s.speed)));
            }
            "printer" => match &self.printers {
                None => out.push((Tone::Info, "Looking for printers\u{2026}".to_owned())),
                Some(Err(e)) => out.push((Tone::Warn, format!("Couldn't look for printers: {e}"))),
                Some(Ok(p)) => match self.printer_queue() {
                    Some(q) if p.names.contains(&q) => {
                        out.push((Tone::Good, format!("Cards print on {q}.")));
                        if let Some((_, Ok(info))) = &self.printer_info {
                            out.push((Tone::Info, format!("It says it's {}.", info.model)));
                        }
                    }
                    _ if p.names.is_empty() => {
                        out.push((Tone::Warn, "No printer found. Add it in the system's printer settings, then look again.".to_owned()))
                    }
                    _ => out.push((Tone::Warn, format!("No printer chosen. Printers found: {}.", p.names.join(", ")))),
                },
            },
            "paper" => {
                let p = &self.settings.print.paper;
                let mut line = format!("The paper in the printer, as the app has it: {}", p.name);
                if !p.media_type_name.is_empty() {
                    line.push_str(&format!(", paper type {}", p.media_type_name));
                }
                if let Some(m) = p.material.as_deref().and_then(|id| crate::materials::find(&self.settings.materials, id)) {
                    line.push_str(&format!(", cut as {}", m.name));
                }
                line.push('.');
                out.push((Tone::Info, line));
                match &self.printer_info {
                    Some((_, Ok(info))) if !info.loaded.is_empty() => {
                        let loaded: Vec<String> = info.loaded.iter().map(|k| crate::printing::pwg_size_label(k)).collect();
                        out.push((Tone::Good, format!("The printer says it has {} loaded.", loaded.join(", "))));
                    }
                    Some((_, Ok(_))) => out.push((Tone::Info, "The printer doesn't say what paper is loaded.".to_owned())),
                    _ => {}
                }
            }
            "inks" => match &self.printer_info {
                Some((_, Ok(info))) if info.inks.is_empty() => out.push((Tone::Info, "The printer doesn't report its ink.".to_owned())),
                Some((_, Ok(info))) => {
                    let inks: Vec<String> = info
                        .inks
                        .iter()
                        .map(|i| match i.level {
                            Some(l) => format!("{} {l}%", i.name),
                            None => format!("{} (not said)", i.name),
                        })
                        .collect();
                    let low = info.inks.iter().any(|i| i.level.is_some_and(|l| l <= i.low_at));
                    out.push((if low { Tone::Warn } else { Tone::Good }, format!("Ink: {}.", inks.join(", "))));
                }
                Some((_, Err(e))) => out.push((Tone::Warn, e.clone())),
                None => out.push((Tone::Info, "The printer hasn't been asked yet.".to_owned())),
            },
            "setup" => {
                let steps = self.all_setup_steps();
                let done = steps.iter().filter(|s| s.done).count();
                let ticked: Vec<&str> = steps.iter().filter(|s| s.done).map(|s| s.title).collect();
                let tone = if done == steps.len() { Tone::Good } else { Tone::Info };
                let list = if ticked.is_empty() { String::new() } else { format!(": {}", ticked.join(", ")) };
                out.push((tone, format!("Home's Getting set up: {done} of {} done{list}.", steps.len())));
            }
            "files" => match &self.walk.runs_dir {
                None => out.push((Tone::Warn, "HOME isn't set, so there's no ~/hardware-runs.".to_owned())),
                Some(dir) => {
                    for f in TEST_FILES {
                        let there = dir.join(f.file).exists();
                        out.push(if there {
                            (Tone::Good, format!("{} is made.", f.file))
                        } else {
                            (Tone::Info, format!("{} isn't made yet.", f.file))
                        });
                    }
                }
            },
            _ => {}
        }
        out
    }
}

/// How a line of what the app sees is marked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Good,
    Warn,
    Info,
}

/// "~/hardware-runs" for a file in it.
fn display_dir(path: &std::path::Path) -> String {
    let dir = path.parent().unwrap_or(path);
    match home() {
        Some(h) => match dir.strip_prefix(&h) {
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => dir.display().to_string(),
        },
        None => dir.display().to_string(),
    }
}

fn capital(text: &str) -> String {
    let mut c = text.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// `text` cut short at about `n` characters, with an ellipsis.
fn short(text: &str, n: usize) -> String {
    if text.chars().count() <= n {
        return text.to_owned();
    }
    let cut: String = text.chars().take(n.saturating_sub(1)).collect();
    format!("{}\u{2026}", cut.trim_end())
}

/// Commands to copy into a terminal, with a button that copies them.
fn code(ui: &mut Ui, text: &str, t: &Tokens, toasts: &mut craft_ui::Toasts) {
    let sudo = text.lines().any(|l| l.trim_start().starts_with("sudo "));
    egui::Frame::new()
        .fill(t.field)
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(egui::CornerRadius::same(radius::MD))
        .inner_margin(egui::Margin::same(space::SM as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let w = (ui.available_width() - 90.0).max(120.0);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.add(egui::Label::new(RichText::new(text).font(craft_ui::fonts::mono(type_size::SMALL)).color(t.text)).wrap().selectable(true));
                });
                ui.with_layout(egui::Layout::right_to_left(Align::Min), |ui| {
                    let b = craft_ui::button_with_icon(ui, Some("copy"), "Copy", Variant::Ghost);
                    let tip = if sudo { "Copy, to paste into a terminal: it needs your password" } else { "Copy, to paste into a terminal" };
                    if craft_ui::with_tip(b, &craft_ui::Tip::new(tip)).clicked() {
                        ui.ctx().copy_text(text.to_owned());
                        toasts.push(Toast::info("Copied. Paste it into a terminal."));
                    }
                });
            });
            if sudo {
                ui.label(
                    RichText::new("Needs your password, so the app doesn't run it: paste it into a terminal.")
                        .size(type_size::SMALL)
                        .color(t.text_muted),
                );
            }
        });
    ui.add_space(space::SM);
}

/// What a command line said.
fn output(ui: &mut Ui, text: &str, t: &Tokens) {
    egui::Frame::new()
        .fill(t.field)
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(egui::CornerRadius::same(radius::MD))
        .inner_margin(egui::Margin::same(space::SM as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical().id_salt(("walk-output", text.len())).max_height(220.0).show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(text.trim_end()).font(craft_ui::fonts::mono(type_size::SMALL)).color(t.text))
                        .wrap()
                        .selectable(true),
                );
            });
        });
}

// ---- opening a section of the panel on the right ----

/// A section asked to open and come into view, and when.
#[derive(Clone, Debug)]
struct Reveal {
    salt: String,
    at: f64,
    opened: bool,
}

fn reveal_id() -> egui::Id {
    egui::Id::new("walk-reveal")
}

/// Ask for the section `salt` to open and come into view the next time it's drawn.
pub fn reveal(ctx: &egui::Context, salt: &str) {
    let at = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(reveal_id(), Reveal { salt: salt.to_owned(), at, opened: false }));
}

/// A section of the panel on the right, as `craft_ui::section` draws it, that opens and
/// comes into view, outlined for a moment, when a step's Show button asks for it.
pub fn section<R>(ui: &mut Ui, salt: &'static str, title: &str, default_open: bool, body: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let asked = ui.data(|d| d.get_temp::<Reveal>(reveal_id())).filter(|r| r.salt == salt);
    if asked.as_ref().is_some_and(|r| !r.opened) {
        let id = ui.make_persistent_id(salt);
        ui.data_mut(|d| d.insert_persisted(id, true));
    }
    let top = ui.cursor().min;
    let out = craft_ui::section(ui, salt, title, default_open, body);
    if let Some(mut r) = asked {
        let rect = Rect::from_min_max(top, egui::pos2(ui.max_rect().right(), ui.cursor().top()));
        let now = ui.input(|i| i.time);
        if !r.opened {
            ui.scroll_to_rect(rect, Some(Align::TOP));
            r.opened = true;
            r.at = now;
            ui.data_mut(|d| d.insert_temp(reveal_id(), r.clone()));
        }
        let age = now - r.at;
        if age < 2.0 {
            let t = craft_ui::style::tokens(ui.ctx());
            let fade = (1.0 - age / 2.0).clamp(0.0, 1.0) as f32;
            ui.painter().rect_stroke(rect.expand(2.0), radius::MD, egui::Stroke::new(2.0, t.accent.gamma_multiply(fade)), egui::StrokeKind::Outside);
            ui.ctx().request_repaint();
        } else {
            ui.data_mut(|d| d.remove::<Reveal>(reveal_id()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use egui::accesskit::{Action as Access, ActionRequest, NodeId, TreeId, TreeUpdate};
    use egui::{Event, Pos2};

    use super::*;

    /// Every marker in the checklist, with its step's id.
    fn every_marker() -> Vec<(&'static str, &'static Marker)> {
        Checklist::built_in().steps().flat_map(|(_, s)| s.markers().into_iter().map(move |m| (s.id.as_str(), m))).collect()
    }

    #[test]
    fn every_marker_names_something_the_app_has() {
        let (exe, home) = (Path::new("/usr/bin/magiccraft"), Path::new("/home/player"));
        let mut kinds = [0; 3];
        for (id, m) in every_marker() {
            match m {
                Marker::Do(text) => {
                    kinds[0] += 1;
                    if let Err(e) = action(text) {
                        panic!("{id}: {e}");
                    }
                }
                Marker::Run(text) => {
                    kinds[1] += 1;
                    assert!(!text.contains("sudo"), "{id}: {text}");
                    if let Err(e) = command_line(text, exe, Some(home)) {
                        panic!("{id}: {e}");
                    }
                }
                Marker::Live(what) => {
                    kinds[2] += 1;
                    for w in what {
                        assert!(LIVE.contains(&w.as_str()), "{id}: the app can't say what {w} is");
                    }
                }
                Marker::Step(_) | Marker::Figure { .. } => {}
            }
        }
        assert!(kinds.iter().all(|k| *k > 0), "{kinds:?}");
    }

    #[test]
    fn actions_and_command_lines_are_read_from_their_words() {
        assert_eq!(action("cut.test"), Ok(Action::Command("cut.test")));
        assert_eq!(action("print.refresh_info"), Ok(Action::Command("print.refresh_info")));
        assert!(matches!(action("open blade-trials cut"), Ok(Action::Open(f, Some(Mode::Cut))) if f.file == "blade-trials.mcdesign"));
        assert!(matches!(action("open hardware-test"), Ok(Action::Open(f, None)) if !f.design));
        assert!(matches!(action("show back-alignment"), Ok(Action::Show(p)) if p.salt == "back_alignment"));
        for wrong in ["cut.sparkle", "open nothing", "open blade-trials sideways", "show nowhere", "cut.test now"] {
            assert!(action(wrong).is_err(), "{wrong}");
        }
        let (exe, home) = (Path::new("/opt/magiccraft/magiccraft"), Some(Path::new("/home/player")));
        let (program, args) = command_line("magiccraft cut ~/hardware-runs/x.mtgproxy --dry-run", exe, home).unwrap();
        assert_eq!(
            (program.as_path(), args.as_slice()),
            (exe, ["cut", "/home/player/hardware-runs/x.mtgproxy", "--dry-run"].map(String::from).as_slice())
        );
        assert_eq!(command_line("scanimage -L", exe, home).unwrap().0, PathBuf::from("scanimage"));
        for wrong in ["sudo pacman -S cups", "rm -rf ~", ""] {
            assert!(command_line(wrong, exe, home).is_err(), "{wrong}");
        }
    }

    /// The sections a step's Show button opens are drawn so they can be opened.
    #[test]
    fn every_section_a_step_shows_can_be_opened() {
        let sources = [include_str!("inspector.rs"), include_str!("materials.rs"), include_str!("design/ops.rs")].concat();
        for p in PLACES {
            assert!(sources.contains(&format!("walk::section(ui, \"{}\", ", p.salt)), "{} isn't drawn with walk::section", p.salt);
        }
        // And every one the checklist names is one of them.
        for (id, m) in every_marker() {
            if let Marker::Do(text) = m
                && let Some(name) = text.strip_prefix("show ")
            {
                assert!(PLACES.iter().any(|p| p.name == name), "{id}: {name}");
            }
        }
    }

    #[test]
    fn markdown_is_laid_out_with_its_marks() {
        let ctx = egui::Context::default();
        let t = craft_ui::apply(&ctx, &craft_ui::Theme::default());
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        let job = rich("Tick **Dry run** under *Cut › Cutter*, run `magiccraft devices`, see [the list](x.md).", &ctx, 13.0, t.text, &t);
        assert_eq!(job.text, "Tick Dry run under Cut › Cutter, run magiccraft devices, see the list.");
        let styled = |word: &str| {
            let at = job.text.find(word).unwrap();
            job.sections.iter().find(|s| s.byte_range.contains(&egui::text::ByteIndex(at))).map(|s| s.format.clone()).unwrap()
        };
        assert!(styled("Cut ›").italics && !styled("Tick").italics);
        assert_eq!(styled("magiccraft").font_id, craft_ui::fonts::mono(12.0));
        assert_eq!(styled("the list").color, t.accent_text);
        // A code span a blank comes in the middle of carries on after it.
        let mut marks = Marks::default();
        let mut job = LayoutJob::default();
        append(&mut job, "as `0b4d:", &mut marks, &ctx, 13.0, t.text, &t);
        assert!(marks.code);
        append(&mut job, "`. Then", &mut marks, &ctx, 13.0, t.text, &t);
        assert!(!marks.code);
        assert_eq!(job.text, "as 0b4d:. Then");
    }

    /// The app drawn with the screen reader's tree on, with no time passing, so nothing it
    /// changes in the settings is saved.
    fn frame(ctx: &egui::Context, app: &mut App, events: Vec<Event>) -> TreeUpdate {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1400.0, 1000.0));
        let input = egui::RawInput { screen_rect: Some(screen), time: Some(0.0), events, ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
        app.settings_changed_at = None;
        out.platform_output.accesskit_update.unwrap_or_else(|| TreeUpdate {
            nodes: Vec::new(),
            tree: None,
            tree_id: TreeId::ROOT,
            focus: egui::accesskit::NodeId(0),
        })
    }

    /// Press the button called `name`, as a screen reader would.
    fn press(ctx: &egui::Context, app: &mut App, name: &str) {
        frame(ctx, app, Vec::new());
        let tree = frame(ctx, app, Vec::new());
        let Some((id, _)) = tree.nodes.iter().find(|(_, n)| n.label() == Some(name) && n.supports_action(Access::Click)) else {
            let names: Vec<&str> = tree.nodes.iter().filter_map(|(_, n)| n.label()).collect();
            panic!("no button {name} in {names:?}");
        };
        let click = ActionRequest { action: Access::Click, target_tree: TreeId::ROOT, target_node: *id, data: None };
        frame(ctx, app, vec![Event::AccessKitActionRequest(click)]);
        frame(ctx, app, Vec::new());
    }

    #[test]
    fn its_buttons_do_what_the_steps_say() {
        let dir = std::env::temp_dir().join(format!("magiccraft-walk-buttons-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = App::new(&ctx, Vec::new());
        app.settings_changed_at = None;
        app.walk.runs_dir = Some(dir.join("hardware-runs"));
        app.pending.push("help.walkthrough".into());
        app.walk.go_to("dry-runs", 0.0);
        press(&ctx, &mut app, "Turn Dry run on");
        assert!(app.dry_run && app.walk.open);
        press(&ctx, &mut app, "Run magiccraft test-cut --dry-run");
        assert_eq!(app.walk.ran, ["magiccraft test-cut --dry-run"]);
        // Making the trial design: a Letter sheet on the 12 × 12 in mat, opened at its Cut
        // step, the walkthrough stepping aside.
        press(&ctx, &mut app, "Make blade-trials.mcdesign, Cut step");
        let made = dir.join("hardware-runs").join("blade-trials.mcdesign");
        assert!(made.exists());
        assert!(!app.walk.open && !app.home && app.mode == Mode::Cut);
        let design = app.doc().and_then(|d| d.project.design.clone()).unwrap();
        assert_eq!((design.material.w, design.material.h), (215.9, 279.4));
        // The top bar comes back to it, at the same step; once made, the file is opened.
        press(&ctx, &mut app, "Set up");
        assert!(app.walk.open && app.walk.at().id == "dry-runs");
        press(&ctx, &mut app, "Open blade-trials.mcdesign, Cut step");
        assert_eq!(app.docs.len(), 1);
        // A step's Show button opens its section of the panel on the right.
        app.pending.push("help.walkthrough".into());
        app.walk.go_to("test-cut", 0.0);
        press(&ctx, &mut app, "Show Cut › Material");
        assert!(!app.walk.open && app.mode == Mode::Cut);
        assert!(ctx.data(|d| d.get_temp::<Reveal>(reveal_id())).is_some_and(|r| r.salt == "material" && r.opened));
        // A command it names runs as the palette would run it.
        app.pending.push("help.walkthrough".into());
        press(&ctx, &mut app, "Test cut on blank paper");
        assert!(app.jobs.is_running("Cutting") || app.cutting(), "the test cut didn't start");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Step 1.1's two folds, for Bluetooth and for USB, open one at a time, and its Yes / No
    /// is kept as it's chosen.
    #[test]
    fn a_step_with_two_folds_and_a_choice() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = App::new(&ctx, Vec::new());
        app.settings_changed_at = None;
        app.open_walk();
        app.walk.go_to("connect", 0.0);
        let folds = |tree: &TreeUpdate| -> Vec<(NodeId, bool)> {
            let mut f: Vec<(NodeId, bool, f64)> = tree
                .nodes
                .iter()
                .filter(|(_, n)| n.label() == Some("If it doesn't pass"))
                .map(|(id, n)| (*id, n.toggled() == Some(egui::accesskit::Toggled::True), n.bounds().map_or(0.0, |b| b.y0)))
                .collect();
            f.sort_by(|a, b| a.2.total_cmp(&b.2));
            f.into_iter().map(|(id, open, _)| (id, open)).collect()
        };
        frame(&ctx, &mut app, Vec::new());
        let tree = frame(&ctx, &mut app, Vec::new());
        let before = folds(&tree);
        assert_eq!(before.iter().map(|f| f.1).collect::<Vec<_>>(), [false, false]);
        let click = ActionRequest { action: Access::Click, target_tree: TreeId::ROOT, target_node: before[0].0, data: None };
        frame(&ctx, &mut app, vec![Event::AccessKitActionRequest(click)]);
        let tree = frame(&ctx, &mut app, Vec::new());
        assert_eq!(folds(&tree).iter().map(|f| f.1).collect::<Vec<_>>(), [true, false]);
        // "Stops between pieces: Yes / No", named for what it answers.
        let tree = frame(&ctx, &mut app, Vec::new());
        assert!(tree.nodes.iter().any(|(_, n)| n.label() == Some("Stops between pieces")));
        press(&ctx, &mut app, "No");
        assert_eq!(app.walk.results.step("connect").map(|r| r.value("Stops between pieces")), Some("no"));
    }

    #[test]
    fn what_is_ticked_and_written_is_kept_and_exported() {
        let dir = std::env::temp_dir().join(format!("magiccraft-walk-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.walk.path = Some(dir.join("hardware-checklist.json"));
        app.open_walk();
        app.walk.go_to("test-cut", 0.0);
        let r = app.walk.results.step_mut("test-cut", 1);
        r.outcome = Some(Outcome::Passed);
        app.walk.results.set_value("test-cut", "Width (across the mat) / Measured", "63.1", 2);
        app.walk.touched(0.0);
        // Saved a moment after the last change.
        app.walk.save_if_due(0.5).unwrap();
        assert!(!dir.join("hardware-checklist.json").exists());
        app.walk.save_if_due(1.5).unwrap();
        let saved = Results::from_text(&std::fs::read_to_string(dir.join("hardware-checklist.json")).unwrap()).unwrap();
        assert_eq!(saved, app.walk.results);
        assert_eq!(saved.at, "test-cut");
        // Out as Markdown or JSON, by the name chosen.
        app.export_walk_to(dir.join("filled-in.md"));
        app.export_walk_to(dir.join("filled-in.json"));
        app.export_walk_to(dir.join("no-extension"));
        let md = std::fs::read_to_string(dir.join("filled-in.md")).unwrap();
        assert!(md.starts_with("# Hardware checklist") && md.contains("**Result:** Passed") && md.contains("| 63.1 |"), "{md}");
        assert!(md.contains("*Filled in with MagicCraft"), "{md}");
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("filled-in.json")).unwrap()).unwrap();
        assert!(json["steps"].as_array().is_some_and(|s| s.iter().any(|s| s["id"] == "test-cut" && s["outcome"] == "passed")));
        assert!(dir.join("no-extension.md").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Every step draws, in each appearance, in a big window and a small one.
    #[test]
    fn notes_have_one_heading() {
        let step = Checklist::built_in().step("connect").unwrap();
        let notes = step
            .blocks
            .iter()
            .find_map(|b| match b {
                Block::Para(p) if p.spans.iter().any(|s| matches!(s, Span::Blank(b) if b.key == NOTES)) => Some(&p.spans),
                _ => None,
            })
            .unwrap();
        let groups = span_groups(notes);
        assert!(groups.iter().all(|g| !g.iter().any(|s| matches!(s, Span::Text(x) if x.contains("Notes")))), "{groups:?}");
        assert!(groups.iter().any(|g| matches!(g, [Span::Blank(b)] if b.key == NOTES)));
    }

    #[test]
    fn every_step_draws() {
        for (appearance, sizes) in [
            (craft_ui::Appearance::Light, &[vec2(1400.0, 1000.0), vec2(500.0, 400.0)][..]),
            (craft_ui::Appearance::Dark, &[vec2(1400.0, 1000.0)][..]),
            (craft_ui::Appearance::HighContrast, &[vec2(1400.0, 1000.0)][..]),
        ] {
            for size in sizes {
                let ctx = egui::Context::default();
                let mut app = App::new(&ctx, Vec::new());
                app.settings.theme.appearance = appearance;
                app.settings_changed_at = None;
                app.open_walk();
                for (_, step) in Checklist::built_in().steps() {
                    app.walk.go_to(&step.id, 0.0);
                    for _ in 0..2 {
                        let input =
                            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, *size)), time: Some(0.0), ..Default::default() };
                        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
                        out.textures_delta.clear();
                        app.settings_changed_at = None;
                    }
                }
            }
        }
    }
}
