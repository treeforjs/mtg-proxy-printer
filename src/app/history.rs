//! The cut history in the app: each real cut and print noted as it starts and kept once it
//! ends, and where to look back at them: the Cut history window (from Home, the Cut panel or
//! the command palette), to note how a job went, use its settings again, open its file, or
//! export the lot as CSV.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use egui::{RichText, Ui};

use craft_ui::tokens::{space, type_size};
use craft_ui::{Toast, Tokens, Variant};

use super::App;
use super::commands::Mode;
use super::dialogs::{modal_frame, title};
use super::inspector::{note, warning};
use super::jobs::DialogPurpose;
use crate::history::{self, Ended, History, Job, JobKind, Named, Step};

/// How many jobs the window shows at first, and how many more each time.
const PAGE: usize = 50;

/// The history, and the jobs under way to add to it.
pub struct Log {
    pub history: History,
    /// Where it's saved: nowhere in tests.
    path: Option<PathBuf>,
    under_way: Vec<UnderWay>,
    /// The Cut history window is open.
    pub open: bool,
    /// The window shows only the jobs of the project in front of you.
    only_this: bool,
    /// How many jobs the window shows.
    shown: usize,
    /// When a note last changed, to save it a moment later.
    changed_at: Option<f64>,
}

/// A job under way: what it is so far, when it started, and its stop button.
struct UnderWay {
    job: u64,
    entry: Job,
    started: std::time::Instant,
    cancel: Option<Arc<AtomicBool>>,
}

impl Log {
    pub fn new() -> Self {
        let path = if cfg!(test) { None } else { History::path() };
        let history = if cfg!(test) { History::default() } else { History::load() };
        Self { history, path, under_way: Vec::new(), open: false, only_this: false, shown: PAGE, changed_at: None }
    }

    fn save(&mut self) -> Result<(), String> {
        self.changed_at = None;
        match &self.path {
            Some(p) => self.history.save_to(p),
            None => Ok(()),
        }
    }
}

/// "The test card" from "the test card".
fn capitalised(text: &str) -> String {
    let mut c = text.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// Whether `job` is of the project at `file`, or of one never saved called `name`.
fn of_project(job: &Job, file: Option<&Path>, name: &str) -> bool {
    match file {
        Some(f) => job.file.as_deref() == Some(f),
        None => job.file.is_none() && job.name == name,
    }
}

/// "Mat 2 of 3 · Finished · 4 min 12 s".
fn summary(j: &Job) -> String {
    let mut parts = vec![j.what.clone()];
    parts.push(match j.ended {
        Ended::Finished if j.kind == JobKind::Print => "Sent".to_owned(),
        e => e.label().to_owned(),
    });
    if j.kind == JobKind::Cut {
        parts.push(history::took_text(j.took));
    }
    parts.join(" · ")
}

impl App {
    /// A cut of `what` ("mat 2 of 3") is starting, as job `job`: note what it is.
    pub(super) fn log_cut(&mut self, job: u64, what: &str) {
        let material = self.settings.cut_material.as_deref().and_then(|id| crate::materials::find(&self.settings.materials, id));
        let entry = Job {
            kind: JobKind::Cut,
            what: capitalised(what),
            material: material.map(|m| Named { id: m.id, name: m.name }),
            blade: Some(self.settings.cut.clone()),
            ..self.job_of_doc()
        };
        self.log_start(job, entry);
    }

    /// A print of `what` ("fronts of sheets 1 to 3") on the paper in the printer is starting.
    pub(super) fn log_print(&mut self, job: u64, what: &str) {
        let entry = Job { kind: JobKind::Print, what: capitalised(what), paper: Some(self.settings.print.paper.name.clone()), ..self.job_of_doc() };
        self.log_start(job, entry);
    }

    /// A job of the project in front of you, starting now.
    fn job_of_doc(&self) -> Job {
        let at = crate::colorcal::now();
        match self.doc() {
            Some(d) => Job { at, name: d.title(), file: d.path.clone(), ..Job::default() },
            None => Job { at, ..Job::default() },
        }
    }

    fn log_start(&mut self, job: u64, entry: Job) {
        let cancel = self.jobs.running.iter().find(|r| r.id == job).map(|r| r.cancel.clone());
        self.log.under_way.push(UnderWay { job, entry, started: std::time::Instant::now(), cancel });
    }

    /// What each tool of cut `job` does, once its stages are made.
    pub(super) fn log_steps(&mut self, job: u64, steps: Vec<Step>) {
        if let Some(u) = self.log.under_way.iter_mut().find(|u| u.job == job) {
            u.entry.steps = steps;
        }
    }

    /// Job `job` has ended: keep it in the history, as finished, stopped or failed with
    /// `problem`.
    pub(super) fn log_end(&mut self, job: u64, finished: bool, problem: Option<&str>) {
        let Some(i) = self.log.under_way.iter().position(|u| u.job == job) else { return };
        let u = self.log.under_way.remove(i);
        let mut entry = u.entry;
        entry.took = u.started.elapsed().as_secs();
        entry.ended = match (finished, u.cancel.is_some_and(|c| c.load(Ordering::Relaxed))) {
            (true, _) => Ended::Finished,
            (false, true) => Ended::Stopped,
            (false, false) => Ended::Failed,
        };
        if entry.ended == Ended::Failed {
            entry.problem = problem.unwrap_or_default().to_owned();
        }
        self.log.history.add(entry);
        if let Err(e) = self.log.save() {
            self.toasts.push(Toast::error(e));
        }
    }

    /// Save the notes a moment after they last changed.
    pub(super) fn save_history_if_due(&mut self, now: f64) {
        if self.log.changed_at.is_some_and(|t| now - t > 1.0)
            && let Err(e) = self.log.save()
        {
            self.toasts.push(Toast::error(e));
        }
    }

    /// Put the blade settings job `id` was cut with back: into the material it was cut from,
    /// and into the blade when that's the material chosen now; with no material, straight
    /// into the blade.
    pub(super) fn use_settings_again(&mut self, id: u64, now: f64) {
        let Some(job) = self.log.history.jobs.iter().find(|j| j.id == id).cloned() else { return };
        let Some(blade) = job.blade else { return };
        let when = history::when_text(job.at);
        let before = self.settings.cut.clone();
        let s = &mut self.settings.cut;
        // The tools as they were; the calibration and the mat stay as they are now.
        (s.force, s.speed, s.depth, s.autoblade, s.passes, s.tool_holder) =
            (blade.force, blade.speed, blade.depth, blade.autoblade, blade.passes, blade.tool_holder);
        (s.blade_offset_mm, s.overcut_mm, s.track_enhancing) = (blade.blade_offset_mm, blade.overcut_mm, blade.track_enhancing);
        s.tools = blade.tools.clone();
        let material = job.material.as_ref().and_then(|m| crate::materials::find(&self.settings.materials, &m.id));
        let said = match material {
            Some(mut m) => {
                // What the blade was set to then goes back into the material it was cut from.
                m.take_from(&blade);
                crate::materials::save(&mut self.settings.materials, m.clone());
                if self.settings.cut_material.as_deref() == Some(m.id.as_str()) {
                    m.apply_to(&mut self.settings.cut);
                    format!("The blade is set as it was for the cut on {when}, and {} keeps it.", m.name)
                } else {
                    // Another material is chosen: the blade stays as it is, with its settings.
                    self.settings.cut = before;
                    format!("{} is set as it was for the cut on {when}: choose it under Material to cut with it.", m.name)
                }
            }
            None => {
                self.blade_changed();
                format!("The blade is set as it was for the cut on {when}.")
            }
        };
        self.settings_touched(now);
        self.toasts.push(Toast::success(said));
    }

    /// Open the file of a job in the history, at its Cut step.
    fn open_job_file(&mut self, path: &Path) {
        self.open_project(path);
        if self.docs.iter().any(|d| d.path.as_deref() == Some(path)) {
            self.home = false;
            self.mode = Mode::Cut;
            self.log.open = false;
        }
    }

    /// Ask where to save the history as CSV.
    pub(super) fn export_history(&mut self, ctx: &egui::Context) {
        self.jobs.dialog(ctx, DialogPurpose::SaveHistory, || {
            rfd::FileDialog::new()
                .set_title("Export the cut history")
                .set_file_name("cut history.csv")
                .add_filter("CSV", &["csv"])
                .save_file()
                .into_iter()
                .collect()
        });
    }

    pub(super) fn export_history_to(&mut self, path: PathBuf) {
        let path = if path.extension().is_some() { path } else { path.with_extension("csv") };
        let n = self.log.history.jobs.len();
        match std::fs::write(&path, self.log.history.csv()) {
            Ok(()) => self.toasts.push(Toast::success(format!("Saved {} to {}.", super::plural(n, "job"), super::file_name(&path)))),
            Err(e) => self.toasts.push(Toast::error(format!("Couldn't save {}: {e}", path.display()))),
        }
    }

    /// One job, as the window and the Cut panel show it: when, what and how it ended, its
    /// material and tools, its note to change, and its buttons. Returns what was asked for.
    fn job_card(ui: &mut Ui, j: &mut Job, project: bool, t: &Tokens) -> JobAsk {
        let mut ask = JobAsk::Nothing;
        egui::Frame::new()
            .fill(t.surface)
            .stroke(egui::Stroke::new(1.0, t.border))
            .corner_radius(egui::CornerRadius::same(craft_ui::tokens::radius::MD))
            .inner_margin(egui::Margin::same(space::SM as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(history::when_text(j.at)).size(type_size::BODY).color(t.text).strong());
                    let colour = match j.ended {
                        Ended::Finished => t.success,
                        Ended::Stopped | Ended::Failed => t.warning,
                    };
                    ui.label(RichText::new(summary(j)).size(type_size::BODY).color(colour));
                });
                if project {
                    let file = j.file.as_ref().map(|f| f.display().to_string()).unwrap_or_else(|| "Not saved".to_owned());
                    let name = if j.name.is_empty() { "No project".to_owned() } else { j.name.clone() };
                    ui.label(RichText::new(format!("{name} · {file}")).size(type_size::SMALL).color(t.text_muted));
                }
                let mut what = Vec::new();
                if let Some(m) = &j.material {
                    what.push(m.name.clone());
                }
                if let Some(p) = &j.paper {
                    what.push(format!("on {p}"));
                }
                if !what.is_empty() {
                    ui.label(RichText::new(what.join(", ")).size(type_size::SMALL).color(t.text));
                }
                for s in &j.steps {
                    ui.label(RichText::new(format!("{}: {}", s.doing, s.text())).size(type_size::SMALL).color(t.text_muted));
                }
                if !j.problem.is_empty() {
                    warning(ui, &j.problem, t);
                }
                let r = ui.add(
                    egui::TextEdit::singleline(&mut j.note)
                        .hint_text("How it went: too shallow, try depth 8")
                        .char_limit(history::MAX_NOTE)
                        .desired_width(f32::INFINITY),
                );
                super::access::name(&r, "Note on how it went");
                if r.changed() {
                    ask = JobAsk::Noted;
                }
                let file = j.file.clone().filter(|f| project && f.exists());
                if j.blade.is_none() && file.is_none() {
                    return;
                }
                ui.horizontal(|ui| {
                    if j.blade.is_some()
                        && craft_ui::button(ui, "Use these settings again", Variant::Secondary)
                            .on_hover_text("Set the blade, and the material it was cut from, as they were for this cut")
                            .clicked()
                    {
                        ask = JobAsk::UseAgain;
                    }
                    if let Some(f) = file
                        && craft_ui::button_with_icon(ui, Some("folder-open"), "Open", Variant::Ghost)
                            .on_hover_text(f.display().to_string())
                            .clicked()
                    {
                        ask = JobAsk::Open(f);
                    }
                });
            });
        ask
    }

    fn act_on(&mut self, id: u64, ask: JobAsk, now: f64) {
        match ask {
            JobAsk::Nothing => {}
            JobAsk::Noted => {
                self.log.changed_at.get_or_insert(now);
            }
            JobAsk::UseAgain => self.use_settings_again(id, now),
            JobAsk::Open(path) => self.open_job_file(&path),
        }
    }

    /// The Cut history window.
    pub(super) fn history_window(&mut self, ctx: &egui::Context, t: &Tokens) {
        if !self.log.open {
            return;
        }
        let now = ctx.input(|i| i.time);
        let this = self.doc().map(|d| (d.path.clone(), d.title()));
        let mut asked: Option<(u64, JobAsk)> = None;
        let (mut export, mut close) = (false, false);
        let r = egui::Modal::new(egui::Id::new("cut-history")).frame(modal_frame(t)).show(ctx, |ui| {
            ui.set_width(600.0);
            title(ui, "Cut history", t);
            ui.horizontal(|ui| {
                if let Some((_, name)) = &this {
                    ui.checkbox(&mut self.log.only_this, format!("Only {name}"));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(!self.log.history.jobs.is_empty(), |ui| {
                        export = craft_ui::button_with_icon(ui, Some("file-down"), "Export CSV\u{2026}", Variant::Ghost)
                            .on_hover_text("Save every job as a spreadsheet")
                            .clicked();
                    });
                });
            });
            ui.add_space(space::SM);
            let only = this.as_ref().filter(|_| self.log.only_this);
            let shown = self.log.shown;
            let mut listed = 0;
            egui::ScrollArea::vertical().max_height(560.0).auto_shrink([false, true]).show(ui, |ui| {
                for j in self.log.history.jobs.iter_mut().rev().filter(|j| only.is_none_or(|(f, n)| of_project(j, f.as_deref(), n))).take(shown) {
                    listed += 1;
                    let ask = Self::job_card(ui, j, only.is_none(), t);
                    if !matches!(ask, JobAsk::Nothing) {
                        asked = Some((j.id, ask));
                    }
                    ui.add_space(space::XS);
                }
                if listed == 0 {
                    note(ui, "Each real cut and print is kept here once it's done, with its settings, to cut one again or note how it went. Dry runs aren't kept.", t);
                }
                if listed == shown && craft_ui::button(ui, "Show more", Variant::Ghost).clicked() {
                    self.log.shown += PAGE;
                }
                super::keyboard::follow_focus(ui);
            });
            ui.add_space(space::MD);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = craft_ui::button(ui, "Done", Variant::Primary).clicked();
            });
        });
        if close || r.should_close() {
            self.log.open = false;
            self.log.shown = PAGE;
            if let Err(e) = self.log.save() {
                self.toasts.push(Toast::error(e));
            }
        }
        if let Some((id, ask)) = asked {
            self.act_on(id, ask, now);
        }
        if export {
            self.export_history(ctx);
        }
    }

    /// The Cut history section of the Cut panel: the project's last few cuts, and the
    /// window with all of them.
    pub(super) fn history_section(&mut self, ui: &mut Ui, t: &Tokens) {
        let now = ui.input(|i| i.time);
        let Some((file, name)) = self.doc().map(|d| (d.path.clone(), d.title())) else { return };
        let mut asked: Option<(u64, JobAsk)> = None;
        let mut all = false;
        let any = self.log.history.jobs.iter().any(|j| of_project(j, file.as_deref(), &name));
        craft_ui::section(ui, "cut_history", "Cut history", any, |ui| {
            let mine = self.log.history.jobs.iter_mut().rev().filter(|j| j.kind == JobKind::Cut && of_project(j, file.as_deref(), &name)).take(3);
            let mut listed = 0;
            for j in mine {
                listed += 1;
                let ask = Self::job_card(ui, j, false, t);
                if !matches!(ask, JobAsk::Nothing) {
                    asked = Some((j.id, ask));
                }
                ui.add_space(space::XS);
            }
            if listed == 0 {
                note(ui, "Each real cut is kept, with its settings and a note of how it went. Dry runs aren't.", t);
            }
            all = craft_ui::button_with_icon(ui, Some("list"), "All cuts\u{2026}", Variant::Ghost).clicked();
        });
        if let Some((id, ask)) = asked {
            self.act_on(id, ask, now);
        }
        if all {
            self.log.open = true;
        }
    }

    /// The last few jobs, on Home, when there are any.
    pub(super) fn recent_jobs(&mut self, ui: &mut Ui, t: &Tokens) {
        if self.log.history.jobs.is_empty() {
            return;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Recent cuts and prints").font(craft_ui::fonts::semibold(ui.ctx(), type_size::TITLE)).color(t.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if craft_ui::button_with_icon(ui, Some("list"), "Cut history", Variant::Ghost).clicked() {
                    self.log.open = true;
                }
            });
        });
        ui.add_space(space::SM);
        for j in self.log.history.jobs.iter().rev().take(3) {
            let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::click());
            let name = if j.name.is_empty() { "No project" } else { j.name.as_str() };
            super::access::button(&resp, &format!("Cut history: {name}, {}", summary(j)));
            if resp.hovered() {
                ui.painter().rect_filled(r, 4.0, t.hover);
            }
            ui.painter().text(
                r.left_top() + egui::vec2(space::SM, 4.0),
                egui::Align2::LEFT_TOP,
                format!("{name} · {}", summary(j)),
                craft_ui::fonts::medium(ui.ctx(), type_size::BODY),
                t.text,
            );
            let mut under = history::when_text(j.at);
            if let Some(m) = &j.material {
                under.push_str(&format!(" · {}", m.name));
            }
            if !j.note.is_empty() {
                under.push_str(&format!(" · {}", j.note));
            }
            ui.painter().text(
                r.left_bottom() + egui::vec2(space::SM, -4.0),
                egui::Align2::LEFT_BOTTOM,
                under,
                craft_ui::fonts::regular(type_size::SMALL),
                t.text_muted,
            );
            if resp.clicked() {
                self.log.open = true;
            }
        }
        ui.add_space(space::XL);
    }
}

/// What was asked of a job in the history.
enum JobAsk {
    Nothing,
    Noted,
    UseAgain,
    Open(PathBuf),
}

#[cfg(test)]
mod tests {
    use super::super::App;
    use super::super::commands::Mode;
    use crate::history::{Ended, JobKind};
    use egui::{Pos2, Rect, vec2};

    fn frame(ctx: &egui::Context, app: &mut App, time: &mut f64) {
        *time += 0.05;
        app.settings_changed_at = None;
        let input =
            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 900.0))), time: Some(*time), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
        app.settings_changed_at = None;
    }

    fn fresh(ctx: &egui::Context) -> App {
        let mut app = App::new(ctx, Vec::new());
        app.settings = crate::settings::Settings::default();
        app
    }

    #[test]
    fn a_cut_is_kept_with_its_settings_and_how_it_ended() {
        let ctx = egui::Context::default();
        let mut app = fresh(&ctx);
        let mut time = 0.0;
        app.pending.push("design.add_square".into());
        frame(&ctx, &mut app, &mut time);
        app.choose_material(Some("vinyl".into()), 0.0);
        app.log_cut(4, "mat 1 of 2");
        let steps = vec![crate::history::Step { doing: "Cutting".into(), force: 8, speed: 8, depth: Some(1), ..Default::default() }];
        app.log_steps(4, steps.clone());
        app.log_end(4, true, None);
        // Something else's end is nothing to the history.
        app.log_end(5, true, None);
        let jobs = &app.log.history.jobs;
        assert_eq!(jobs.len(), 1);
        let j = &jobs[0];
        assert_eq!((j.kind, j.what.as_str(), j.ended, j.name.as_str()), (JobKind::Cut, "Mat 1 of 2", Ended::Finished, "Untitled design"));
        assert_eq!(j.material.as_ref().map(|m| m.name.as_str()), Some("Adhesive vinyl"));
        assert_eq!((j.steps.clone(), j.blade.as_ref().map(|b| b.force)), (steps, Some(8)));
        // One that fails says why; a print says on what.
        app.log_cut(6, "the design");
        app.log_end(6, false, Some("No cutter found."));
        app.log_print(7, "fronts of sheet 1");
        app.log_end(7, true, None);
        let jobs = &app.log.history.jobs;
        assert_eq!((jobs[1].ended, jobs[1].problem.as_str()), (Ended::Failed, "No cutter found."));
        assert_eq!((jobs[2].kind, jobs[2].paper.as_deref(), jobs[2].what.as_str()), (JobKind::Print, Some("Card stock"), "Fronts of sheet 1"));
        // The window, the Cut panel's section and Home all show them.
        app.log.open = true;
        app.mode = Mode::Cut;
        frame(&ctx, &mut app, &mut time);
        app.log.only_this = true;
        frame(&ctx, &mut app, &mut time);
        app.home = true;
        frame(&ctx, &mut app, &mut time);
        let csv = app.log.history.csv();
        assert_eq!(csv.lines().count(), 4, "{csv}");
    }

    #[test]
    fn the_settings_of_a_cut_can_be_used_again() {
        let ctx = egui::Context::default();
        let mut app = fresh(&ctx);
        let mut time = 0.0;
        app.pending.push("design.add_square".into());
        frame(&ctx, &mut app, &mut time);
        app.choose_material(Some("vinyl".into()), 0.0);
        app.settings.cut.force = 11;
        app.blade_changed();
        app.log_cut(1, "the design");
        app.log_end(1, true, None);
        let id = app.log.history.jobs[0].id;
        // Changed since, then put back as it was for that cut: in the blade and the vinyl.
        app.settings.cut.force = 14;
        app.blade_changed();
        app.use_settings_again(id, 0.0);
        assert_eq!(app.settings.cut.force, 11);
        assert_eq!(crate::materials::find(&app.settings.materials, "vinyl").map(|m| m.force), Some(11));
        // With another material chosen, the vinyl gets them back, and the blade stays as the
        // other material's.
        app.settings.cut.force = 14;
        app.blade_changed();
        app.choose_material(Some("card-stock".into()), 0.0);
        app.use_settings_again(id, 0.0);
        assert_eq!(crate::materials::find(&app.settings.materials, "vinyl").map(|m| m.force), Some(11));
        assert_eq!((app.settings.cut.force, app.settings.cut.depth), (30, 7), "card stock's");
        // A note is kept.
        app.log.history.jobs[0].note = "Clean cut".into();
        app.export_history_to(std::env::temp_dir().join(format!("magiccraft-history-{}.csv", std::process::id())));
        let path = std::env::temp_dir().join(format!("magiccraft-history-{}.csv", std::process::id()));
        assert!(std::fs::read_to_string(&path).unwrap().contains("Clean cut"));
        let _ = std::fs::remove_file(path);
    }
}
