//! The Updates dialog: what the latest release brings, and, when you say so, getting it the way
//! this copy was installed. Nothing is downloaded before you click.

use std::path::PathBuf;

use egui::RichText;

use craft_ui::tokens::{space, type_size};
use craft_ui::{Toast, Tokens, Variant};

use super::App;
use super::dialogs::{modal_frame, title};
use super::jobs::Msg;
use crate::updates::{self, Block, Install, Outcome, Release};

/// The job that downloads and installs, as the status bar names it.
const JOB: &str = "Updating MagicCraft";

pub(super) struct UpdatesDialog {
    install: Install,
    state: State,
}

enum State {
    /// Asking GitHub.
    Looking,
    /// GitHub couldn't be asked.
    NotFound(String),
    /// The latest release is this one, or older.
    UpToDate(Release),
    /// A newer release, waiting for you to say to get it.
    Found(Release),
    /// Downloading and installing it.
    Working(Release),
    Installed(Release),
    /// Downloaded for you to install.
    Downloaded(Release, PathBuf),
    Failed(Release, String),
}

impl UpdatesDialog {
    fn new(state: State) -> Self {
        UpdatesDialog { install: updates::detect(), state }
    }
}

/// What a click in the dialog asks for.
enum Action {
    Close,
    Get(Release),
    Restart,
    Copy(String),
    Page(String),
}

/// The release notes, read simply: headings, bullets and paragraphs.
fn notes(ui: &mut egui::Ui, release: &Release, t: &Tokens) {
    let blocks = updates::note_blocks(&release.notes);
    if blocks.is_empty() {
        return;
    }
    egui::Frame::new()
        .fill(t.surface)
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(egui::CornerRadius::same(craft_ui::tokens::radius::LG))
        .inner_margin(egui::Margin::same(space::MD as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical().max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                for (i, block) in blocks.iter().enumerate() {
                    match block {
                        Block::Heading(h) => {
                            if i > 0 {
                                ui.add_space(space::SM);
                            }
                            ui.label(RichText::new(h).font(craft_ui::fonts::semibold(ui.ctx(), type_size::BODY)).color(t.text));
                        }
                        Block::Bullet(b) => {
                            ui.horizontal_top(|ui| {
                                ui.label(RichText::new("\u{2022}").size(type_size::SMALL).color(t.text_muted));
                                ui.add(egui::Label::new(RichText::new(b).size(type_size::SMALL).color(t.text)).wrap());
                            });
                        }
                        Block::Paragraph(p) => {
                            ui.add(egui::Label::new(RichText::new(p).size(type_size::SMALL).color(t.text)).wrap());
                        }
                    }
                }
            });
        });
}

fn muted(ui: &mut egui::Ui, text: impl Into<String>, t: &Tokens) {
    ui.add(egui::Label::new(RichText::new(text.into()).size(type_size::SMALL).color(t.text_muted)).wrap());
}

/// A command to copy and run, in a box.
fn command_box(ui: &mut egui::Ui, command: &str, t: &Tokens) -> bool {
    let mut copy = false;
    egui::Frame::new()
        .fill(t.field)
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(egui::CornerRadius::same(craft_ui::tokens::radius::MD))
        .inner_margin(egui::Margin::same(space::SM as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(RichText::new(command).monospace().size(type_size::SMALL).color(t.text)).wrap());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    copy = craft_ui::button(ui, "Copy", Variant::Secondary).clicked();
                });
            });
        });
    copy
}

impl App {
    /// Open the Updates dialog and ask GitHub for the latest release.
    pub(super) fn check_for_updates(&mut self, ctx: &egui::Context) {
        if let Some(dlg) = &self.updates_dialog
            && matches!(dlg.state, State::Working(_))
        {
            return;
        }
        self.updates_dialog = Some(UpdatesDialog::new(State::Looking));
        self.jobs.quietly(ctx, || Msg::LatestRelease(updates::latest()));
    }

    /// What GitHub said the latest release is: for the dialog, if it's waiting, or else from
    /// the daily look, told once in a toast.
    pub(super) fn latest_release(&mut self, found: Result<Release, String>, now: f64) {
        let asked = self.updates_dialog.as_ref().is_some_and(|d| matches!(d.state, State::Looking));
        if let Ok(release) = &found {
            self.settings.updates.checked = updates::now();
            let tell = !asked && self.settings.updates.worth_telling(&release.version);
            if tell {
                let text = format!("MagicCraft {} is out. You have {}.", release.version, updates::VERSION);
                self.toasts.push(Toast::info(text).with_action("See what\u{2019}s new", "app.check_updates"));
            }
            if tell || (asked && release.is_newer()) {
                self.settings.updates.told.clone_from(&release.version);
            }
            self.settings_touched(now);
        }
        // Offline, or GitHub didn't answer: the daily look tries again next time.
        if let Some(dlg) = self.updates_dialog.as_mut().filter(|_| asked) {
            dlg.state = match found {
                Ok(release) if release.is_newer() => State::Found(release),
                Ok(release) => State::UpToDate(release),
                Err(e) => State::NotFound(e),
            };
        }
    }

    /// What downloading and installing came to. The dialog opens again if it was closed.
    pub(super) fn update_done(&mut self, release: Release, done: Result<Outcome, String>) {
        let state = match done {
            Ok(Outcome::Installed) => State::Installed(release),
            Ok(Outcome::Downloaded(path)) => State::Downloaded(release, path),
            Err(e) => State::Failed(release, e),
        };
        match &mut self.updates_dialog {
            Some(dlg) => dlg.state = state,
            None => self.updates_dialog = Some(UpdatesDialog::new(state)),
        }
    }

    fn get_update(&mut self, ctx: &egui::Context, release: Release, install: Install) {
        if self.jobs.is_running(JOB) {
            return;
        }
        if let Some(dlg) = &mut self.updates_dialog {
            dlg.state = State::Working(release.clone());
        }
        self.jobs.spawn(ctx, JOB, false, move |r| {
            let done = updates::apply(&release, &install, &mut |text, fraction| r.progress(text, fraction));
            r.send(Msg::UpdateDone { release, done });
            Ok(())
        });
    }

    /// Start the new version, with the projects that are open, and close this one.
    fn restart(&mut self, ctx: &egui::Context, install: &Install) {
        let open: Vec<PathBuf> = self.docs.iter().filter_map(|d| d.path.clone()).collect();
        let mut cmd = match install {
            Install::Flatpak { .. } => {
                let mut c = crate::host::command("flatpak");
                c.arg("run").arg(std::env::var("FLATPAK_ID").unwrap_or_else(|_| "io.github.treeforjs.MagicCraft".into()));
                c
            }
            _ => std::process::Command::new(&self.exe),
        };
        cmd.args(&open);
        match cmd.spawn() {
            Ok(_) => {
                self.allow_quit = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => self.toasts.push(Toast::error(format!("Couldn\u{2019}t start the new version: {e}. Close MagicCraft and open it again."))),
        }
    }

    pub(super) fn updates_dialog(&mut self, ctx: &egui::Context, t: &Tokens) {
        let Some(dlg) = self.updates_dialog.take() else { return };
        let progress = self.jobs.running.iter().find(|r| r.label == JOB).map(|r| (r.text.clone(), r.fraction));
        let unsaved = self.docs.iter().filter(|d| d.dirty).count();
        let mut action = None;
        let r = egui::Modal::new(egui::Id::new("updates")).frame(modal_frame(t)).show(ctx, |ui| {
            ui.set_width(520.0);
            let release = match &dlg.state {
                State::Looking | State::NotFound(_) => None,
                State::UpToDate(r) | State::Found(r) | State::Working(r) | State::Installed(r) | State::Downloaded(r, _) | State::Failed(r, _) => {
                    Some(r)
                }
            };
            let heading = match (&dlg.state, release) {
                (State::UpToDate(_), _) => "MagicCraft is up to date".to_owned(),
                (State::Installed(_), Some(r)) => format!("MagicCraft {} is installed", r.version),
                (State::Downloaded(..), Some(r)) => format!("MagicCraft {} is downloaded", r.version),
                (_, Some(r)) => format!("MagicCraft {} is out", r.version),
                _ => "Updates".to_owned(),
            };
            title(ui, &heading, t);
            let date = release.filter(|r| !r.date.is_empty()).map(|r| format!(", released {}", r.date)).unwrap_or_default();
            muted(ui, format!("You have {} ({}){date}.", updates::VERSION, dlg.install.describe()), t);
            ui.add_space(space::SM);
            match &dlg.state {
                State::Looking => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(14.0));
                        muted(ui, "Looking on GitHub\u{2026}", t);
                    });
                }
                State::NotFound(e) => {
                    ui.label(RichText::new(format!("Couldn\u{2019}t find out: {e}")).size(type_size::SMALL).color(t.danger));
                }
                State::UpToDate(r) => muted(ui, format!("The latest release is {}.", r.version), t),
                State::Found(r) => {
                    notes(ui, r, t);
                    ui.add_space(space::SM);
                    muted(ui, dlg.install.how_to_update(), t);
                }
                State::Working(_) => {
                    let (text, fraction) = progress.clone().unwrap_or_else(|| ("Starting\u{2026}".into(), None));
                    ui.horizontal(|ui| {
                        match fraction {
                            Some(f) => ui.add(egui::ProgressBar::new(f).desired_width(160.0).desired_height(6.0)),
                            None => ui.add(egui::Spinner::new().size(14.0)),
                        };
                        muted(ui, text, t);
                    });
                    if matches!(dlg.install, Install::Deb | Install::Pacman { .. }) {
                        ui.add_space(space::XS);
                        muted(ui, "Your system asks for your password to install it.", t);
                    }
                }
                State::Installed(_) => {
                    muted(ui, "It starts the next time you open MagicCraft.", t);
                    if unsaved > 0 {
                        ui.add_space(space::XS);
                        let what = if unsaved == 1 { "a project".to_owned() } else { format!("{unsaved} projects") };
                        ui.label(RichText::new(format!("Save {what} with changes first to restart now.")).size(type_size::SMALL).color(t.warning));
                    }
                }
                State::Downloaded(_, path) => {
                    muted(ui, format!("It\u{2019}s saved as {}.", path.display()), t);
                    if let Some(command) = dlg.install.manual_command(path) {
                        ui.add_space(space::SM);
                        muted(ui, "Install it with:", t);
                        ui.add_space(space::XS);
                        if command_box(ui, &command, t) {
                            action = Some(Action::Copy(command));
                        }
                    }
                }
                State::Failed(_, e) => {
                    ui.add(egui::Label::new(RichText::new(e).size(type_size::SMALL).color(t.danger)).wrap());
                }
            }
            ui.add_space(space::MD);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                match &dlg.state {
                    State::Found(r) | State::Failed(r, _) if dlg.install.updates_itself() || matches!(dlg.install, Install::Unknown) => {
                        let label = match (&dlg.state, dlg.install.updates_itself()) {
                            (State::Failed(..), _) => "Try again",
                            (_, true) => "Download and install",
                            (_, false) => "Download",
                        };
                        if craft_ui::button_with_icon(ui, Some("file-down"), label, Variant::Primary).clicked() {
                            action = Some(Action::Get(r.clone()));
                        }
                        if craft_ui::button(ui, "Not now", Variant::Secondary).clicked() {
                            action = Some(Action::Close);
                        }
                    }
                    State::Installed(_) => {
                        ui.add_enabled_ui(unsaved == 0, |ui| {
                            if craft_ui::button(ui, "Restart now", Variant::Primary).clicked() {
                                action = Some(Action::Restart);
                            }
                        });
                        if craft_ui::button(ui, "Later", Variant::Secondary).clicked() {
                            action = Some(Action::Close);
                        }
                    }
                    State::Working(_) => {
                        if craft_ui::button(ui, "Hide", Variant::Secondary).clicked() {
                            action = Some(Action::Close);
                        }
                    }
                    _ => {
                        if craft_ui::button(ui, "Done", Variant::Primary).clicked() {
                            action = Some(Action::Close);
                        }
                    }
                }
                if let Some(r) = release.filter(|r| !r.page.is_empty()) {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if ui.link(RichText::new("Release page").size(type_size::SMALL)).clicked() {
                            action = Some(Action::Page(r.page.clone()));
                        }
                    });
                }
            });
        });
        let close = r.should_close();
        match action {
            Some(Action::Close) => {}
            Some(Action::Get(release)) => {
                let install = dlg.install.clone();
                self.updates_dialog = Some(dlg);
                self.get_update(ctx, release, install);
            }
            Some(Action::Restart) => {
                let install = dlg.install.clone();
                self.restart(ctx, &install);
            }
            Some(Action::Copy(command)) => {
                ctx.copy_text(command);
                self.toasts.push(Toast::success("Copied the command. Paste it into a terminal."));
                self.updates_dialog = Some(dlg);
            }
            Some(Action::Page(page)) => {
                ctx.open_url(egui::OpenUrl::new_tab(page));
                self.updates_dialog = Some(dlg);
            }
            None if close => {}
            None => self.updates_dialog = Some(dlg),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str) -> Release {
        Release {
            version: version.into(),
            notes: "## Cards\n\n- **Low-ink** proxies of [real cards](https://example.org)\n- A second\n  line\n\nMore.".into(),
            page: "https://example.org/v99".into(),
            date: "2026-12-20".into(),
            assets: Vec::new(),
        }
    }

    fn frames(ctx: &egui::Context, app: &mut App, n: usize) {
        for _ in 0..n {
            let size = egui::vec2(1280.0, 800.0);
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| app.draw(ui));
            out.textures_delta.clear();
        }
    }

    /// The dialog draws in every state, for every way of installing, and stays open until
    /// it's closed.
    #[test]
    fn every_state_draws() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let installs = [
            Install::Script { prefix: PathBuf::from("/home/me/.local") },
            Install::Deb,
            Install::Pacman { package: "magiccraft".into() },
            Install::Flatpak { user: true },
            Install::Source,
            Install::Unknown,
        ];
        for install in installs {
            let states = [
                State::Looking,
                State::NotFound("GitHub didn't answer.".into()),
                State::UpToDate(release("0.1.0")),
                State::Found(release("99.0.0")),
                State::Working(release("99.0.0")),
                State::Installed(release("99.0.0")),
                State::Downloaded(release("99.0.0"), PathBuf::from("/home/me/Downloads/magiccraft_99.0.0_amd64.deb")),
                State::Failed(release("99.0.0"), "Couldn't install the new version: not authorized.".into()),
            ];
            for state in states {
                app.updates_dialog = Some(UpdatesDialog { install: install.clone(), state });
                frames(&ctx, &mut app, 2);
                assert!(app.updates_dialog.is_some());
            }
        }
    }

    /// The daily look tells you about a new version once, in a toast; asking shows it in the
    /// dialog instead.
    #[test]
    fn a_new_version_is_told_once() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.settings.updates = updates::Updates::default();
        app.toasts.clear();
        app.latest_release(Ok(release("99.0.0")), 0.0);
        assert_eq!(app.toasts.items().len(), 1);
        assert_eq!(app.settings.updates.told, "99.0.0");
        app.toasts.clear();
        app.latest_release(Ok(release("99.0.0")), 0.0);
        assert!(app.toasts.items().is_empty(), "told already");
        app.latest_release(Err("offline".into()), 0.0);
        assert!(app.toasts.items().is_empty());

        app.updates_dialog = Some(UpdatesDialog { install: Install::Unknown, state: State::Looking });
        app.latest_release(Ok(release("99.1.0")), 0.0);
        assert!(app.toasts.items().is_empty(), "the dialog shows it");
        assert!(matches!(app.updates_dialog.as_ref().map(|d| &d.state), Some(State::Found(r)) if r.version == "99.1.0"));
        assert_eq!(app.settings.updates.told, "99.1.0");

        // Finishing reopens the dialog with what happened.
        app.updates_dialog = None;
        app.update_done(release("99.1.0"), Ok(Outcome::Installed));
        assert!(matches!(app.updates_dialog.as_ref().map(|d| &d.state), Some(State::Installed(_))));
        app.settings_changed_at = None;
    }
}
