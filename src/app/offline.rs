//! Cards for offline use: choose a set, a Cube Cobra cube or the open project's cards, see about
//! how much room they take, and download them, with a Stop button; and the downloads there are,
//! to bring up to date or remove.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use egui::{RichText, Sense, Ui, pos2, vec2};

use craft_ui::tokens::{radius, space, type_size};
use craft_ui::{Toast, Tokens, Variant};

use super::App;
use super::dialogs::{modal_frame, title};
use super::jobs::Msg;
use crate::deck::DeckLine;
use crate::import::{self, Link};
use crate::offline::{self, Estimate, Listed, Of, SetInfo, Store, Summary, Want};
use crate::scryfall;

/// The job that downloads, as the status bar names it.
pub(super) const JOB: &str = "Downloading for offline use";

const SET_ROW_H: f32 = 28.0;

/// What to download.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Kind {
    #[default]
    Set,
    Cube,
    Project,
}

/// Scryfall's sets, to choose one.
pub(super) enum Sets {
    Loading,
    Ready(Vec<SetInfo>),
    Failed(String),
}

/// A Cube Cobra cube looked up, to say how big it is before it's downloaded.
#[derive(Clone, Debug)]
pub struct Cube {
    pub id: String,
    pub name: String,
    pub lines: Vec<DeckLine>,
    pub estimate: Estimate,
}

/// The open project's cards from Scryfall.
pub(super) struct ProjectCards {
    name: String,
    printings: Vec<(String, String)>,
    estimate: Estimate,
}

pub(super) struct OfflineDialog {
    pub kind: Kind,
    /// Typed to find a set by its name or code.
    pub filter: String,
    /// The set chosen, by its code.
    pub set: Option<String>,
    pub sets: Sets,
    /// A Cube Cobra cube's link, as typed.
    pub cube_text: String,
    /// The link being looked up.
    pub looking: Option<String>,
    /// The link looked up, and what it came to.
    pub cube: Option<(String, Result<Cube, String>)>,
    pub project: Option<ProjectCards>,
    pub tokens: bool,
    /// What's downloaded already, and everything it takes.
    pub list: Vec<Listed>,
    pub total: u64,
    pub dir: Option<PathBuf>,
    /// What's downloading, by name.
    pub working: Option<String>,
    /// What the last download came to.
    pub done: Option<Result<Summary, String>>,
    /// A download asked to be removed, waiting for you to say so again.
    pub removing: Option<String>,
}

impl OfflineDialog {
    fn new(project: Option<ProjectCards>) -> Self {
        let mut d = OfflineDialog {
            kind: if project.is_some() { Kind::Project } else { Kind::Set },
            filter: String::new(),
            set: None,
            sets: Sets::Loading,
            cube_text: String::new(),
            looking: None,
            cube: None,
            project,
            tokens: true,
            list: Vec::new(),
            total: 0,
            dir: None,
            working: None,
            done: None,
            removing: None,
        };
        d.refresh();
        d
    }

    /// Read what's downloaded again.
    fn refresh(&mut self) {
        let store = Store::open();
        self.list = store.as_ref().map(Store::list).unwrap_or_default();
        self.total = store.as_ref().map_or(0, Store::total_bytes);
        self.dir = store.map(|s| s.dir().to_path_buf());
    }

    fn sets(&self) -> &[SetInfo] {
        match &self.sets {
            Sets::Ready(s) => s,
            _ => &[],
        }
    }

    fn chosen_set(&self) -> Option<&SetInfo> {
        let code = self.set.as_deref()?;
        self.sets().iter().find(|s| s.code.eq_ignore_ascii_case(code))
    }

    /// The download of `of` with `key`, if there is one.
    fn downloaded(&self, of: Of, key: &str) -> Option<&Listed> {
        self.list.iter().find(|l| l.of == of && l.problem.is_none() && l.key.eq_ignore_ascii_case(key))
    }

    /// What the Download button would download now, its name, and whether it's there already.
    fn want(&self) -> Option<(Want, String, bool)> {
        match self.kind {
            Kind::Set => {
                let s = self.chosen_set()?;
                Some((Want::Set { code: s.code.clone(), name: s.name.clone() }, s.name.clone(), self.downloaded(Of::Set, &s.code).is_some()))
            }
            Kind::Cube => {
                let (text, Ok(c)) = self.cube.as_ref()? else { return None };
                if text.trim() != self.cube_text.trim() {
                    return None;
                }
                let want = Want::Cube { id: c.id.clone(), name: Some(c.name.clone()), lines: Some(c.lines.clone()) };
                Some((want, c.name.clone(), self.downloaded(Of::Cube, &c.id).is_some()))
            }
            Kind::Project => {
                let p = self.project.as_ref()?;
                let want = Want::Project { name: p.name.clone(), printings: p.printings.clone() };
                Some((want, p.name.clone(), self.downloaded(Of::Project, &p.name).is_some()))
            }
        }
    }
}

/// The open project's cards that came from Scryfall, and about how much downloading them takes.
fn project_cards(app: &App, sets: &[SetInfo]) -> Option<ProjectCards> {
    let d = app.doc().filter(|d| !d.project.is_design())?;
    let cards = &d.project.cards;
    let mut printings: Vec<(String, String)> =
        cards.iter().filter(|c| c.playtest.is_none()).filter_map(|c| Some((c.set.clone()?.to_ascii_lowercase(), c.number.clone()?))).collect();
    printings.sort();
    printings.dedup();
    if printings.is_empty() {
        return None;
    }
    let released = |code: &str| sets.iter().find(|s| s.code.eq_ignore_ascii_case(code)).map(|s| s.released.clone());
    let estimate = Estimate::project(cards, &released, &|p: &Path| p.is_file());
    Some(ProjectCards { name: d.title(), printings, estimate })
}

fn muted(ui: &mut Ui, text: impl Into<String>, t: &Tokens) {
    ui.add(egui::Label::new(RichText::new(text.into()).size(type_size::SMALL).color(t.text_muted)).wrap());
}

/// A note that what's shown came from the cards downloaded for offline use.
pub(super) fn banner(ui: &mut Ui, text: &str, t: &Tokens) {
    egui::Frame::new()
        .fill(t.accent_soft)
        .corner_radius(egui::CornerRadius::same(radius::MD))
        .inner_margin(egui::Margin::symmetric(space::SM as i8, space::XS as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                craft_ui::icons::paint(ui, r, "wifi-off", t.accent_text);
                ui.add(egui::Label::new(RichText::new(text).size(type_size::SMALL).color(t.text)).wrap());
            });
        });
}

/// "303 cards, about 130 MB", and what's on the computer already.
fn estimate_text(e: &Estimate, tokens: bool) -> String {
    let cards = super::plural(e.cards, "card");
    let mut out = format!("{cards}: about {} to download", offline::size_text(e.bytes));
    if e.images < e.cards {
        let had = e.cards - e.images;
        let what = if had == e.cards { "all their images are".to_owned() } else { format!("{had} of their images are") };
        out.push_str(&format!(", as {what} on this computer already"));
    }
    if tokens {
        out.push_str(", and a little more for the tokens they make");
    }
    out.push('.');
    out
}

/// What a download in the list is, in a line.
fn listed_detail(l: &Listed) -> String {
    if let Some(p) = &l.problem {
        return p.clone();
    }
    let (date, _) = crate::history::local_date_time(l.at);
    let tokens = if l.tokens > 0 { format!(" and {}", super::plural(l.tokens, "token")) } else { String::new() };
    format!("{}  \u{b7}  {}{tokens}  \u{b7}  {}  \u{b7}  {date}", l.of.label(), super::plural(l.cards, "card"), offline::size_text(l.bytes))
}

/// What a click in the dialog asks for.
enum Action {
    Close,
    Download,
    Stop,
    LookUp,
    Update(String),
    /// Ask before removing it.
    Remove(String),
    Keep,
    Removed(String),
}

impl App {
    /// Open the dialog, and ask Scryfall for its sets.
    pub(super) fn open_offline(&mut self, ctx: &egui::Context) {
        if self.offline.is_some() {
            return;
        }
        self.offline = Some(OfflineDialog::new(project_cards(self, &[])));
        // The tests have no network.
        if !cfg!(test) {
            self.jobs.quietly(ctx, || Msg::OfflineSets(offline::set_list(&mut scryfall::Client::new())));
        }
    }

    /// Scryfall's sets arrived: choose from them, and know when the project's sets came out.
    pub(super) fn offline_sets(&mut self, sets: Result<Vec<SetInfo>, String>) {
        let project = match &sets {
            Ok(s) => project_cards(self, s),
            Err(_) => None,
        };
        let Some(dlg) = &mut self.offline else { return };
        if project.is_some() {
            dlg.project = project;
        }
        dlg.sets = match sets {
            Ok(s) => Sets::Ready(s),
            Err(e) => Sets::Failed(e),
        };
    }

    pub(super) fn offline_cube(&mut self, text: String, found: Result<Cube, String>) {
        if let Some(dlg) = &mut self.offline
            && dlg.looking.as_deref() == Some(text.as_str())
        {
            dlg.looking = None;
            dlg.cube = Some((text, found));
        }
    }

    /// A download is done: in the dialog if it's open, or else in a message.
    pub(super) fn offline_done(&mut self, done: Result<Summary, String>) {
        match &mut self.offline {
            Some(dlg) => {
                dlg.working = None;
                dlg.done = Some(done);
                dlg.refresh();
            }
            None => self.toasts.push(match &done {
                Ok(s) if s.stopped || s.failed > 0 || !s.missing.is_empty() => Toast::info(s.message()),
                Ok(s) => Toast::success(s.message()),
                Err(e) => Toast::error(e.clone()),
            }),
        }
    }

    /// Look up the cube whose link is typed, for its name and size.
    pub(super) fn look_up_cube(&mut self, ctx: &egui::Context) {
        let Some(dlg) = &mut self.offline else { return };
        let text = dlg.cube_text.trim().to_owned();
        let Some(Link::CubeCobra(id)) = import::detect(&text) else {
            let e = "That isn\u{2019}t a link to a Cube Cobra cube, like https://cubecobra.com/cube/overview/\u{2026}".to_owned();
            dlg.cube = Some((text, Err(e)));
            return;
        };
        dlg.looking = Some(text.clone());
        let sets = dlg.sets().to_vec();
        if cfg!(test) {
            return;
        }
        self.jobs.quietly(ctx, move || {
            let mut client = scryfall::Client::new();
            let found = import::fetch(&Link::CubeCobra(id.clone()), &mut client, &mut |_| {}).map_err(|e| e.0).map(|got| {
                let sets = if sets.is_empty() { offline::set_list(&mut client).unwrap_or_default() } else { sets };
                let released = |code: &str| sets.iter().find(|s| s.code.eq_ignore_ascii_case(code)).map(|s| s.released.clone());
                let estimate = Estimate::lines(&got.cards, &released);
                let name = got.title.unwrap_or_else(|| format!("Cube {id}"));
                Cube { id, name, lines: got.cards, estimate }
            });
            Msg::OfflineCube { text, found }
        });
    }

    /// Download `want`, on a worker.
    fn download_offline(&mut self, ctx: &egui::Context, want: Want, name: String, tokens: bool) {
        if self.jobs.is_running(JOB) {
            return;
        }
        if let Some(dlg) = &mut self.offline {
            dlg.working = Some(name);
            dlg.done = None;
            dlg.removing = None;
        }
        self.jobs.spawn(ctx, JOB, true, move |r| {
            let store = Store::open().ok_or("There\u{2019}s no folder to keep them in: HOME isn\u{2019}t set.")?;
            let cancel = r.cancel.clone();
            let done = offline::download(&want, tokens, &mut scryfall::Client::new(), &store, &mut |text, f| r.progress(text, f), &move || {
                cancel.load(Ordering::Relaxed)
            });
            r.send(Msg::OfflineDone(done));
            Ok(())
        });
    }

    /// Download what's chosen in the dialog.
    pub(super) fn start_offline_download(&mut self, ctx: &egui::Context) {
        let Some((want, name, _)) = self.offline.as_ref().and_then(OfflineDialog::want) else { return };
        let tokens = self.offline.as_ref().is_some_and(|d| d.tokens);
        self.download_offline(ctx, want, name, tokens);
    }

    pub(super) fn offline_dialog(&mut self, ctx: &egui::Context, t: &Tokens) {
        let Some(mut dlg) = self.offline.take() else { return };
        let busy = self.jobs.is_running(JOB);
        let progress = self.jobs.running.iter().find(|r| r.label == JOB).map(|r| (r.text.clone(), r.fraction));
        let mut action = None;
        let r = egui::Modal::new(egui::Id::new("offline")).frame(modal_frame(t)).show(ctx, |ui| {
            ui.set_width(560.0);
            title(ui, "Cards for offline use", t);
            muted(
                ui,
                "Download a set, a Cube Cobra cube or this project\u{2019}s cards while you\u{2019}re online, to add and print them \
                 with no internet: each card\u{2019}s Scryfall data, and the images of both its faces.",
                t,
            );
            ui.add_space(space::SM);
            ui.add_enabled_ui(!busy, |ui| {
                let mut kinds = vec![(Kind::Set, "A set"), (Kind::Cube, "A Cube Cobra cube")];
                if dlg.project.is_some() {
                    kinds.push((Kind::Project, "This project\u{2019}s cards"));
                }
                let labels: Vec<&str> = kinds.iter().map(|(_, l)| *l).collect();
                let mut i = kinds.iter().position(|(k, _)| *k == dlg.kind).unwrap_or(0);
                if craft_ui::segmented(ui, &mut i, &labels).changed() {
                    dlg.kind = kinds.get(i).map_or(Kind::Set, |k| k.0);
                }
                ui.add_space(space::SM);
                match dlg.kind {
                    Kind::Set => set_choice(ui, &mut dlg, t),
                    Kind::Cube => {
                        if cube_choice(ui, &mut dlg, t) {
                            action = Some(Action::LookUp);
                        }
                    }
                    Kind::Project => {
                        if let Some(p) = &dlg.project {
                            ui.label(RichText::new(&p.name).font(craft_ui::fonts::medium(ui.ctx(), type_size::BODY)).color(t.text));
                            muted(ui, estimate_text(&p.estimate, dlg.tokens), t);
                        }
                    }
                }
                ui.add_space(space::XS);
                let tick = ui
                    .checkbox(&mut dlg.tokens, "The tokens they make too")
                    .on_hover_text("Tokens, emblems, dungeons and the like the cards make, for Add tokens with no internet");
                super::access::checkbox(&tick, dlg.tokens, "The tokens they make too");
            });
            ui.add_space(space::SM);
            if busy {
                let (text, fraction) = progress.clone().unwrap_or_else(|| ("Starting\u{2026}".into(), None));
                if let Some(name) = &dlg.working {
                    ui.label(RichText::new(format!("Downloading {name}")).font(craft_ui::fonts::medium(ui.ctx(), type_size::BODY)).color(t.text));
                }
                ui.horizontal(|ui| {
                    match fraction {
                        Some(f) => ui.add(egui::ProgressBar::new(f).desired_width(200.0).desired_height(6.0)),
                        None => ui.add(egui::Spinner::new().size(14.0)),
                    };
                    muted(ui, text, t);
                });
                muted(ui, "You can close this: it goes on downloading, and Stop is in the bar at the bottom too.", t);
            } else if let Some(done) = &dlg.done {
                match done {
                    Ok(s) => {
                        let clean = !s.stopped && s.failed == 0 && s.missing.is_empty();
                        ui.horizontal_top(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            let (icon, colour) = if clean { ("circle-check", t.success) } else { ("triangle-alert", t.warning) };
                            craft_ui::icons::paint(ui, r, icon, colour);
                            ui.add(egui::Label::new(RichText::new(s.message()).size(type_size::SMALL).color(t.text)).wrap());
                        });
                    }
                    Err(e) => {
                        ui.add(egui::Label::new(RichText::new(e).size(type_size::SMALL).color(t.danger)).wrap());
                    }
                }
            }
            ui.add_space(space::SM);
            ui.separator();
            if let Some(a) = downloads(ui, &mut dlg, busy, t) {
                action = Some(a);
            }
            ui.add_space(space::MD);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if busy {
                    if craft_ui::button(ui, "Stop", Variant::Secondary).clicked() {
                        action = Some(Action::Stop);
                    }
                } else {
                    let want = dlg.want();
                    let label = if want.as_ref().is_some_and(|w| w.2) { "Update" } else { "Download" };
                    ui.add_enabled_ui(want.is_some(), |ui| {
                        if craft_ui::button_with_icon(ui, Some("download"), label, Variant::Primary).clicked() {
                            action = Some(Action::Download);
                        }
                    });
                }
                if craft_ui::button(ui, "Close", Variant::Secondary).clicked() {
                    action = Some(Action::Close);
                }
            });
        });
        let close = r.should_close();
        self.offline = Some(dlg);
        match action {
            Some(Action::Close) => self.offline = None,
            Some(Action::Download) => self.start_offline_download(ctx),
            Some(Action::Stop) => {
                if let Some(r) = self.jobs.running.iter().find(|r| r.label == JOB) {
                    self.jobs.cancel(r.id);
                }
            }
            Some(Action::LookUp) => self.look_up_cube(ctx),
            Some(Action::Update(file)) => match Store::open().ok_or_else(|| "HOME isn\u{2019}t set.".to_owned()).and_then(|s| s.load(&file)) {
                Ok(d) => self.download_offline(ctx, Want::again(&d), d.name.clone(), d.tokens),
                Err(e) => self.toasts.push(Toast::error(format!("Couldn\u{2019}t read {file}: {e}"))),
            },
            Some(Action::Remove(file)) => {
                if let Some(d) = &mut self.offline {
                    d.removing = Some(file);
                }
            }
            Some(Action::Keep) => {
                if let Some(d) = &mut self.offline {
                    d.removing = None;
                }
            }
            Some(Action::Removed(file)) => {
                let name = self.offline.as_ref().and_then(|d| d.list.iter().find(|l| l.file == file)).map(|l| l.name.clone()).unwrap_or_default();
                match Store::open().ok_or_else(|| "HOME isn\u{2019}t set.".to_owned()).and_then(|s| s.remove(&file)) {
                    Ok(freed) => self.toasts.push(Toast::info(format!("Removed {name}, which frees {}.", offline::size_text(freed)))),
                    Err(e) => self.toasts.push(Toast::error(e)),
                }
                if let Some(d) = &mut self.offline {
                    d.removing = None;
                    d.refresh();
                }
            }
            None if close => self.offline = None,
            None => {}
        }
    }
}

/// Choose a set: find it by name or code, and see how big it is.
fn set_choice(ui: &mut Ui, dlg: &mut OfflineDialog, t: &Tokens) {
    let field =
        ui.add(egui::TextEdit::singleline(&mut dlg.filter).hint_text("Find a set by its name or code, like mh3").desired_width(f32::INFINITY));
    super::access::name(&field, "Find a set");
    ui.add_space(space::XS);
    match &dlg.sets {
        Sets::Loading => {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(14.0));
                muted(ui, "Asking Scryfall for its sets\u{2026}", t);
            });
            return;
        }
        Sets::Failed(e) => {
            super::inspector::warning(ui, &format!("Couldn\u{2019}t get the list of sets: {e}"), t);
            return;
        }
        Sets::Ready(_) => {}
    }
    let shown: Vec<&SetInfo> = dlg.sets().iter().filter(|s| s.matches(&dlg.filter)).collect();
    if shown.is_empty() {
        muted(ui, format!("No set\u{2019}s name or code has \u{201c}{}\u{201d} in it.", dlg.filter.trim()), t);
        return;
    }
    let mut picked = None;
    let rows = shown.len();
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(egui::CornerRadius::same(radius::MD))
        .inner_margin(egui::Margin::same(2))
        .show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("offline-sets").max_height(SET_ROW_H * 6.0).auto_shrink([false, true]).show_rows(
                ui,
                SET_ROW_H,
                rows,
                |ui, range| {
                    for s in shown.get(range).unwrap_or_default() {
                        let on = dlg.set.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(&s.code));
                        let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), SET_ROW_H), Sense::click());
                        super::access::choice(&resp, on, &format!("{} ({}), {}", s.name, s.code_upper(), super::plural(s.cards, "card")));
                        if on {
                            ui.painter().rect_filled(row, egui::CornerRadius::same(radius::SM), t.accent_soft);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(row, egui::CornerRadius::same(radius::SM), t.hover);
                        }
                        let year = s.released.get(..4).unwrap_or_default();
                        let detail = format!("{}  \u{b7}  {year}  \u{b7}  {}", s.code_upper(), super::plural(s.cards, "card"));
                        let detail = ui.painter().layout_no_wrap(detail, craft_ui::fonts::regular(type_size::SMALL), t.text_muted);
                        let right = row.right() - space::SM;
                        let name_w = (right - detail.size().x - space::MD - row.left() - space::SM).max(40.0);
                        let mut job = egui::text::LayoutJob::simple_singleline(s.name.clone(), craft_ui::fonts::regular(type_size::BODY), t.text);
                        job.wrap = egui::text::TextWrapping::truncate_at_width(name_w);
                        let name = ui.painter().layout_job(job);
                        ui.painter().galley(pos2(row.left() + space::SM, row.center().y - name.size().y / 2.0), name, t.text);
                        ui.painter().galley(pos2(right - detail.size().x, row.center().y - detail.size().y / 2.0), detail, t.text_muted);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            picked = Some(s.code.clone());
                        }
                    }
                },
            );
        });
    if picked.is_some() {
        dlg.set = picked;
    }
    ui.add_space(space::XS);
    match dlg.chosen_set() {
        Some(s) => {
            ui.label(
                RichText::new(format!("{} ({})", s.name, s.code_upper())).font(craft_ui::fonts::medium(ui.ctx(), type_size::BODY)).color(t.text),
            );
            muted(ui, estimate_text(&Estimate::set(s), dlg.tokens), t);
            if let Some(l) = dlg.downloaded(Of::Set, &s.code) {
                let (date, _) = crate::history::local_date_time(l.at);
                muted(ui, format!("Downloaded on {date}. Update brings it up to date."), t);
            }
        }
        None => muted(ui, "Click a set to choose it.", t),
    }
}

/// Paste a cube's link and look it up. Returns whether to look it up.
fn cube_choice(ui: &mut Ui, dlg: &mut OfflineDialog, t: &Tokens) -> bool {
    let mut look = false;
    ui.horizontal(|ui| {
        let w = ui.available_width() - 110.0;
        let field = ui.add(egui::TextEdit::singleline(&mut dlg.cube_text).hint_text("https://cubecobra.com/cube/overview/\u{2026}").desired_width(w));
        super::access::name(&field, "Cube Cobra cube link");
        if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            look = true;
        }
        ui.add_enabled_ui(!dlg.cube_text.trim().is_empty() && dlg.looking.is_none(), |ui| {
            if craft_ui::button(ui, "Look it up", Variant::Secondary).clicked() {
                look = true;
            }
        });
    });
    ui.add_space(space::XS);
    if dlg.looking.is_some() {
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(14.0));
            muted(ui, "Reading the cube from Cube Cobra\u{2026}", t);
        });
    } else {
        match &dlg.cube {
            Some((text, Ok(c))) if text.trim() == dlg.cube_text.trim() => {
                ui.label(RichText::new(&c.name).font(craft_ui::fonts::medium(ui.ctx(), type_size::BODY)).color(t.text));
                muted(ui, estimate_text(&c.estimate, dlg.tokens), t);
                if let Some(l) = dlg.downloaded(Of::Cube, &c.id) {
                    let (date, _) = crate::history::local_date_time(l.at);
                    muted(ui, format!("Downloaded on {date}. Update brings it up to date."), t);
                }
            }
            Some((text, Err(e))) if text.trim() == dlg.cube_text.trim() => super::inspector::warning(ui, e, t),
            _ => {
                muted(ui, "Paste a cube\u{2019}s link and look it up, to see how much it takes. Its list is kept, to import it with no internet.", t)
            }
        }
    }
    look
}

/// What's downloaded, each with Update and Remove.
fn downloads(ui: &mut Ui, dlg: &mut OfflineDialog, busy: bool, t: &Tokens) -> Option<Action> {
    let mut action = None;
    ui.label(RichText::new("Downloaded").font(craft_ui::fonts::semibold(ui.ctx(), type_size::BODY)).color(t.text));
    ui.add_space(space::XS);
    if dlg.list.is_empty() {
        muted(ui, "Nothing yet.", t);
        return None;
    }
    egui::ScrollArea::vertical().id_salt("offline-downloads").max_height(180.0).auto_shrink([false, true]).show(ui, |ui| {
        for l in &dlg.list {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - 170.0);
                    ui.label(RichText::new(&l.name).size(type_size::BODY).color(t.text));
                    let detail = listed_detail(l);
                    if l.problem.is_some() {
                        ui.add(egui::Label::new(RichText::new(detail).size(type_size::SMALL).color(t.warning)).wrap());
                    } else {
                        muted(ui, detail, t);
                        if !l.complete {
                            ui.label(
                                RichText::new(format!("{} of {} images. Update it to finish.", l.images, l.faces))
                                    .size(type_size::SMALL)
                                    .color(t.warning),
                            );
                        }
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(!busy, |ui| {
                        if dlg.removing.as_deref() == Some(l.file.as_str()) {
                            if craft_ui::button(ui, "Keep", Variant::Secondary).clicked() {
                                action = Some(Action::Keep);
                            }
                            if craft_ui::button(ui, "Remove", Variant::Danger)
                                .on_hover_text("Its images go too, unless another download has them")
                                .clicked()
                            {
                                action = Some(Action::Removed(l.file.clone()));
                            }
                        } else {
                            if craft_ui::button(ui, "Remove", Variant::Ghost).clicked() {
                                action = Some(Action::Remove(l.file.clone()));
                            }
                            if l.problem.is_none()
                                && craft_ui::button(ui, "Update", Variant::Secondary)
                                    .on_hover_text("Download it again, for cards added since and images missing")
                                    .clicked()
                            {
                                action = Some(Action::Update(l.file.clone()));
                            }
                        }
                    });
                });
            });
            ui.add_space(space::XS);
        }
    });
    let place = dlg.dir.as_ref().map(|d| format!(" in {}", d.display())).unwrap_or_default();
    muted(ui, format!("{} in all{place}, apart from the image cache: deleting the cache leaves them.", offline::size_text(dlg.total)), t);
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(ctx: &egui::Context, app: &mut App, n: usize) {
        for _ in 0..n {
            let size = egui::vec2(1280.0, 800.0);
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| app.draw(ui));
            out.textures_delta.clear();
        }
    }

    fn set(code: &str, name: &str, released: &str, cards: usize) -> SetInfo {
        SetInfo { code: code.into(), name: name.into(), released: released.into(), cards }
    }

    /// The dialog opens from the palette, chooses a set from the list once it comes, and draws
    /// as it waits, when the list couldn't be had, and with what a download came to.
    #[test]
    fn the_dialog_chooses_a_set_and_draws_each_state() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.settings_changed_at = None;
        app.pending.push("cards.offline".into());
        frames(&ctx, &mut app, 2);
        let dlg = app.offline.as_ref().expect("open");
        assert!(matches!(dlg.sets, Sets::Loading));
        assert_eq!(dlg.kind, Kind::Set, "no project open, so a set");
        assert!(dlg.want().is_none());

        app.offline_sets(Ok(vec![set("mh3", "Modern Horizons 3", "2024-06-14", 303), set("lea", "Limited Edition Alpha", "1993-08-05", 295)]));
        let dlg = app.offline.as_mut().expect("open");
        dlg.filter = "alpha".into();
        dlg.set = Some("LEA".into());
        let (want, name, again) = dlg.want().expect("a set");
        assert_eq!(want, Want::Set { code: "lea".into(), name: "Limited Edition Alpha".into() });
        assert_eq!((name.as_str(), again), ("Limited Edition Alpha", false));
        frames(&ctx, &mut app, 2);

        for done in [
            Ok(Summary { name: "Limited Edition Alpha".into(), cards: 295, total_bytes: 400_000_000, ..Summary::default() }),
            Ok(Summary { name: "Limited Edition Alpha".into(), stopped: true, had: 20, ..Summary::default() }),
            Err("Couldn't reach Scryfall.".into()),
        ] {
            app.offline_done(done);
            frames(&ctx, &mut app, 2);
            assert!(app.offline.as_ref().is_some_and(|d| d.done.is_some()));
        }
        app.offline_sets(Err("Couldn't reach Scryfall.".into()));
        frames(&ctx, &mut app, 2);
        assert!(app.offline.is_some());

        // A cube: only a Cube Cobra cube's link is looked up.
        let dlg = app.offline.as_mut().expect("open");
        dlg.kind = Kind::Cube;
        dlg.cube_text = "https://example.org/cube".into();
        app.look_up_cube(&ctx);
        let dlg = app.offline.as_mut().expect("open");
        assert!(matches!(&dlg.cube, Some((_, Err(e))) if e.contains("Cube Cobra")));
        dlg.cube_text = "https://cubecobra.com/cube/overview/pauper".into();
        app.look_up_cube(&ctx);
        assert_eq!(app.offline.as_ref().and_then(|d| d.looking.clone()).as_deref(), Some("https://cubecobra.com/cube/overview/pauper"));
        let cube =
            Cube { id: "pauper".into(), name: "Pauper Cube".into(), lines: Vec::new(), estimate: Estimate { cards: 450, images: 450, bytes: 9 } };
        app.offline_cube("https://cubecobra.com/cube/overview/pauper".into(), Ok(cube));
        let dlg = app.offline.as_ref().expect("open");
        assert!(matches!(dlg.want(), Some((Want::Cube { id, .. }, name, false)) if id == "pauper" && name == "Pauper Cube"));
        frames(&ctx, &mut app, 2);

        // Closed, a download that ends says so in a message.
        app.offline = None;
        app.toasts.clear();
        app.offline_done(Ok(Summary { name: "Pauper Cube".into(), cards: 450, ..Summary::default() }));
        assert_eq!(app.toasts.items().len(), 1);
        app.settings_changed_at = None;
    }

    /// A project's cards from Scryfall are offered, counted once each, with those on the
    /// computer already left out of the size.
    #[test]
    fn a_project_offers_its_cards() {
        let dir = std::env::temp_dir().join(format!("mtgpp-offline-dialog-{}", std::process::id()));
        let project = super::super::tests::demo_project(&dir);
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, vec![project]);
        app.settings_changed_at = None;
        if let Some(d) = app.docs.get_mut(app.active) {
            for (i, c) in d.project.cards.iter_mut().enumerate() {
                c.set = Some(if i % 2 == 0 { "MH3".into() } else { "mh3".into() });
                c.number = Some("1".into());
            }
        }
        app.pending.push("cards.offline".into());
        frames(&ctx, &mut app, 2);
        let dlg = app.offline.as_ref().expect("open");
        assert_eq!(dlg.kind, Kind::Project);
        let p = dlg.project.as_ref().expect("cards from Scryfall");
        assert_eq!(p.printings, vec![("mh3".to_owned(), "1".to_owned())]);
        assert!(matches!(dlg.want(), Some((Want::Project { printings, .. }, _, _)) if printings.len() == 1));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The set list's rows and each download's buttons say what they are to a screen reader.
    #[test]
    fn every_row_has_a_name() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = App::new(&ctx, Vec::new());
        app.settings_changed_at = None;
        app.pending.push("cards.offline".into());
        frames(&ctx, &mut app, 1);
        app.offline_sets(Ok(vec![set("mh3", "Modern Horizons 3", "2024-06-14", 303), set("lea", "Limited Edition Alpha", "1993-08-05", 295)]));
        let listed = |file: &str, complete: bool, problem: Option<&str>| Listed {
            file: file.into(),
            of: Of::Set,
            key: file.into(),
            name: file.to_uppercase(),
            at: 1_796_000_000,
            cards: 10,
            images: if complete { 10 } else { 4 },
            faces: 10,
            bytes: 4_000_000,
            complete,
            problem: problem.map(str::to_owned),
            ..Listed::default()
        };
        let dlg = app.offline.as_mut().expect("open");
        dlg.set = Some("mh3".into());
        dlg.list = vec![listed("mh3", true, None), listed("lea", false, None), listed("new", false, Some("It was saved by a newer version."))];
        dlg.removing = Some("lea".into());
        let unnamed = super::super::access::tests::unnamed_after(&ctx, &mut app, &[]);
        assert!(unnamed.is_empty(), "{unnamed:#?}");
        let dlg = app.offline.as_ref().expect("open");
        assert!(matches!(dlg.want(), Some((Want::Set { .. }, _, true))), "listed, so it's brought up to date");
        app.settings_changed_at = None;
    }

    #[test]
    fn estimates_read_plainly() {
        let e = Estimate { cards: 303, images: 303, bytes: 130_000_000 };
        assert_eq!(estimate_text(&e, false), "303 cards: about 130 MB to download.");
        let e = Estimate { cards: 60, images: 0, bytes: 27_000 };
        assert_eq!(
            estimate_text(&e, true),
            "60 cards: about 27 KB to download, as all their images are on this computer already, and a little more for the tokens they make."
        );
        let e = Estimate { cards: 60, images: 50, bytes: 60_000_000 };
        assert!(estimate_text(&e, false).contains("10 of their images are on this computer already"));
    }
}
