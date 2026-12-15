//! "Make one for each line…": a box to paste or type a list into, or load one from a file,
//! that says how the lines fill in the selection's words and how the copies fit on the
//! material, and makes them, a copy for each line, as one step to undo.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;

use egui::{Id, Ui};

use craft_ui::tokens::space;
use craft_ui::{Tokens, Variant};

use super::super::App;
use super::super::dialogs::{modal_frame, title};
use super::super::jobs::DialogPurpose;
use super::panel::{length, note, row};
use crate::cutter::gpgl::Mat;
use crate::design::list::{self, MOST, Made, Settings};
use crate::design::{Design, Kind, length_text};

const COMMAND: &str = "design.from_list";

/// The box, while it's open: for which design, and the list so far.
#[derive(Clone, Default)]
struct Open {
    doc: u64,
    list: String,
    /// Why the file chosen couldn't be read.
    error: Option<String>,
}

fn open_id() -> Id {
    Id::new("design_list_open")
}

/// The last list, to start from when the box opens again.
fn last_id() -> Id {
    Id::new("design_list_last")
}

/// Where the settings are kept between lists (and between runs of the app).
fn settings_id() -> Id {
    Id::new("design_list_settings")
}

/// The copies as the box last worked them out, and what they were worked out from.
fn made_id() -> Id {
    Id::new("design_list_made")
}

fn settings(ctx: &egui::Context) -> Settings {
    ctx.data_mut(|d| d.get_persisted(settings_id())).unwrap_or_default()
}

fn close(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        if let Some(open) = d.remove_temp::<Open>(open_id()) {
            d.insert_temp(last_id(), open.list);
        }
        d.remove::<(u64, Arc<Made>)>(made_id());
    });
}

/// Whether there's text among the selection, or grouped with it.
fn has_text(design: &Design, sel: &[u64]) -> bool {
    design.with_groups(sel).iter().any(|id| design.get(*id).is_some_and(|s| matches!(s.kind, Kind::Text(_))))
}

/// The copies the list makes, worked out again only when something they come from changes.
fn made(ctx: &egui::Context, doc: u64, design: &Design, sel: &[u64], list: &str, s: &Settings) -> Option<Arc<Made>> {
    let mut h = DefaultHasher::new();
    (doc, sel, list, s.gap.to_bits(), s.shrink, s.more_room, design.next_id, design.shapes.len()).hash(&mut h);
    (design.material.w.to_bits(), design.material.h.to_bits(), design.mat == Mat::None, design.by_colour).hash(&mut h);
    let key = h.finish();
    if let Some((k, m)) = ctx.data(|d| d.get_temp::<(u64, Arc<Made>)>(made_id()))
        && k == key
    {
        return Some(m);
    }
    let m = Arc::new(list::make(design, sel, list, s)?);
    ctx.data_mut(|d| d.insert_temp(made_id(), (key, Arc::clone(&m))));
    Some(m)
}

fn copies(n: usize) -> String {
    if n == 1 { "1 copy".to_owned() } else { format!("{n} copies") }
}

/// Numbers in a sentence: "3", "3 and 7", "3, 7 and 12", and so many more past eight.
fn numbers(ns: &[usize]) -> String {
    let shown: Vec<String> = ns.iter().take(8).map(usize::to_string).collect();
    let more = ns.len().saturating_sub(shown.len());
    match (shown.split_last(), more) {
        (None, _) => String::new(),
        (Some((last, [])), 0) => last.clone(),
        (Some((last, rest)), 0) => format!("{} and {last}", rest.join(", ")),
        (Some(_), more) => format!("{} and {more} more", shown.join(", ")),
    }
}

/// What the box says the list comes to: how many copies, how they fit, and what's left out.
fn summary(m: &Made, design: &Design) -> String {
    let made = m.copies.len();
    if m.lines == 0 {
        return "Paste or type a list, with a line for each copy, or load one from a file.".to_owned();
    }
    if made == 0 {
        return if m.across == 0 {
            "A copy is wider than the material, so none fit.".to_owned()
        } else {
            "There's no room on the material for a copy, clear of the other shapes.".to_owned()
        };
    }
    let mut out = format!("{}, {} across.", copies(made), m.across);
    if let Some(len) = m.longer {
        out.push_str(&format!(" The roll is made {} long to fit them.", length_text(len, design.inches)));
    }
    if m.on_more_mats > 0 {
        out.push_str(&format!(" {} past the material go on more mats when they're cut.", copies(m.on_more_mats)));
    }
    let left = m.lines - made;
    if left > 0 {
        let word = crate::design::mats::word(design);
        if made == MOST {
            out.push_str(&format!(" {MOST} is the most made at once: the last {left} lines are left out."));
        } else if m.longer.is_some() {
            out.push_str(&format!(" That's the longest roll there is: the last {left} lines are left out."));
        } else if design.mat == Mat::None || crate::design::mats::split(design) {
            out.push_str(&format!(" Only {} fit on the {word}: the last {left} lines are left out.", m.fit));
        } else {
            out.push_str(&format!(
                " Only {} fit on the {word}: the last {left} lines are left out. To make them all, cut from the roll or on a mat for each colour (under Mat).",
                m.fit
            ));
        }
    }
    out
}

impl App {
    /// Whether "Make one for each line…" can run now; None for any other command.
    pub(in crate::app) fn list_command_enabled(&self, id: &str) -> Option<bool> {
        (id == COMMAND)
            .then(|| self.doc().filter(|d| d.project.is_design()).is_some_and(|d| d.design().is_some_and(|de| has_text(de, &d.view.selection))))
    }

    /// "Make one for each line…" opens the box, with the list it last had. False for any
    /// other command.
    pub(in crate::app) fn run_list(&mut self, ctx: &egui::Context, id: &str) -> bool {
        if id != COMMAND {
            return false;
        }
        if self.list_command_enabled(id) == Some(true)
            && let Some(doc) = self.doc().map(|d| d.id)
        {
            let list = ctx.data(|d| d.get_temp::<String>(last_id())).unwrap_or_default();
            ctx.data_mut(|d| d.insert_temp(open_id(), Open { doc, list, error: None }));
        }
        true
    }

    /// A list chosen to load into the box.
    pub(in crate::app) fn list_file_chosen(&mut self, ctx: &egui::Context, doc: u64, path: PathBuf) {
        let Some(mut open) = ctx.data(|d| d.get_temp::<Open>(open_id())).filter(|o| o.doc == doc) else { return };
        match std::fs::read(&path) {
            Ok(bytes) => {
                open.list = String::from_utf8_lossy(&bytes).into_owned();
                open.error = None;
            }
            Err(e) => open.error = Some(format!("Couldn't read {}: {e}", super::super::file_name(&path))),
        }
        ctx.data_mut(|d| d.insert_temp(open_id(), open));
    }

    /// The box, while it's open: the list, how its lines fill in the words, the gap between
    /// the copies, what they come to, and the button to make them.
    pub(in crate::app) fn list_dialog(&mut self, ctx: &egui::Context, t: &Tokens) {
        let Some(mut open) = ctx.data(|d| d.get_temp::<Open>(open_id())) else { return };
        let Some((sel, design)) = self.doc().filter(|d| d.id == open.doc).and_then(|d| Some((d.view.selection.clone(), d.design()?.clone()))) else {
            close(ctx);
            return;
        };
        let Some(rule) = list::rule(&design, &sel) else {
            close(ctx);
            return;
        };
        let mut s = settings(ctx);
        let before = s;
        let made = made(ctx, open.doc, &design, &sel, &open.list, &s);
        let (mut go, mut load, mut cancel) = (false, false, false);
        let r = egui::Modal::new(Id::new("design-list")).frame(modal_frame(t)).show(ctx, |ui| {
            ui.set_width(520.0);
            title(ui, "Make one for each line", t);
            note(ui, rule.about(), t);
            ui.add_space(space::SM);
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                let resp = ui.add(
                    egui::TextEdit::multiline(&mut open.list)
                        .hint_text("A line for each copy: Alice, Bob, Charlie…")
                        .desired_rows(8)
                        .desired_width(f32::INFINITY),
                );
                crate::app::access::name(&resp, "The list, a line for each copy");
            });
            if let Some(e) = &open.error {
                super::super::inspector::warning(ui, e, t);
            }
            let tip = "A text file with a line for each copy, or a spreadsheet saved as CSV";
            if craft_ui::button_with_icon(ui, Some("file-up"), "Load a file\u{2026}", Variant::Secondary).on_hover_text(tip).clicked() {
                load = true;
            }
            ui.add_space(space::SM);
            row(ui, "Gap", t, |ui| {
                if let Some(g) = length(ui, s.gap, design.inches, 0.0) {
                    s.gap = g;
                }
            });
            ui.checkbox(&mut s.shrink, "Make words smaller where they'd run past their shape");
            let roll = design.mat == Mat::None;
            if let Some(m) = &made
                && m.lines > m.fit
                && (roll || crate::design::mats::split(&design))
            {
                ui.checkbox(&mut s.more_room, if roll { "Make the roll longer to fit them all" } else { "Put the rest on more mats" });
            }
            ui.add_space(space::SM);
            if let Some(m) = &made {
                note(ui, &summary(m, &design), t);
                if !m.first.is_empty() {
                    note(ui, &format!("The first: {}", m.first.join(" · ")), t);
                }
                overflow(ui, m, s.shrink, t);
            }
            ui.add_space(space::MD);
            let n = made.as_ref().map_or(0, |m| m.copies.len());
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if n == 0 { "Make the copies".to_owned() } else { format!("Make {}", copies(n)) };
                    if ui.add_enabled_ui(n > 0, |ui| craft_ui::button_with_icon(ui, Some("list"), &label, Variant::Primary)).inner.clicked() {
                        go = true;
                    }
                    if craft_ui::button(ui, "Cancel", Variant::Secondary).clicked() {
                        cancel = true;
                    }
                });
            });
        });
        if s != before {
            ctx.data_mut(|d| d.insert_persisted(settings_id(), s));
        }
        let doc = open.doc;
        let list = open.list.clone();
        ctx.data_mut(|d| d.insert_temp(open_id(), open));
        if load {
            self.jobs.dialog(ctx, DialogPurpose::DesignList { doc }, || {
                rfd::FileDialog::new().set_title("Load a list").add_filter("Lists", &["txt", "csv", "tsv"]).pick_file().into_iter().collect()
            });
        }
        if go {
            self.make_from_list(ctx, &list, &s);
        }
        if go || cancel || r.should_close() {
            close(ctx);
        }
    }

    /// A copy of the selection for each line of the list, as one step to undo, the copies
    /// selected.
    fn make_from_list(&mut self, ctx: &egui::Context, list: &str, s: &Settings) {
        let now = ctx.input(|i| i.time);
        let Some(d) = self.doc_mut() else { return };
        let sel = d.view.selection.clone();
        let Some(m) = d.design().and_then(|design| list::make(design, &sel, list, s)).filter(|m| !m.copies.is_empty()) else { return };
        d.edit_design("", now, |design| *design = m.design);
        d.view.selection = m.copies.concat();
    }
}

/// Which lines' words run past their shape, or were made smaller to fit it.
fn overflow(ui: &mut Ui, m: &Made, shrink: bool, t: &Tokens) {
    if m.overflowing.is_empty() {
        return;
    }
    let lines = if m.overflowing.len() == 1 { "line" } else { "lines" };
    let text = if shrink {
        format!("On {lines} {} the words are made smaller to fit their shape.", numbers(&m.overflowing))
    } else {
        format!("On {lines} {} the words run past their shape.", numbers(&m.overflowing))
    };
    super::super::inspector::warning(ui, &text, t);
}

/// "Make one for each line…", for a selection with text in it.
pub(super) fn button(ui: &mut Ui, design: &Design, sel: &[u64], pending: &mut Vec<String>) {
    if !has_text(design, sel) {
        return;
    }
    let tip = "A copy of the selection for each name or line of a list, the words filled in from it";
    if craft_ui::button_with_icon(ui, Some("list"), "Make one for each line\u{2026}", Variant::Secondary).on_hover_text(tip).clicked() {
        pending.push(COMMAND.into());
    }
}

#[cfg(test)]
mod tests {
    use egui::{Pos2, Rect, vec2};

    use super::super::super::doc::Doc;
    use super::*;
    use crate::design::Shape;

    fn frame(ctx: &egui::Context, app: &mut App, time: &mut f64) {
        *time += 0.05;
        let input =
            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))), time: Some(*time), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    }

    fn run(ctx: &egui::Context, app: &mut App, time: &mut f64, commands: &[&str]) {
        for c in commands {
            app.pending.push((*c).into());
            frame(ctx, app, time);
        }
    }

    fn design(app: &App) -> &Design {
        app.doc().and_then(Doc::design).unwrap()
    }

    fn list_now(ctx: &egui::Context) -> Option<String> {
        ctx.data(|d| d.get_temp::<Open>(open_id())).map(|o| o.list)
    }

    #[test]
    fn a_copy_for_each_line_is_one_step_to_undo() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["file.new_design", "design.add_heart"]);
        assert!(!app.command_enabled(COMMAND), "no text");
        run(&ctx, &mut app, &mut time, &["design.add_text"]);
        let text = app.doc().unwrap().view.selection.clone();
        assert!(app.command_enabled(COMMAND));
        let before = design(&app).clone();
        run(&ctx, &mut app, &mut time, &[COMMAND]);
        assert_eq!(list_now(&ctx).as_deref(), Some(""));
        // The box draws as the list is typed, and with nothing in it.
        for list in ["", "Alice\nBob\nCharlie"] {
            ctx.data_mut(|d| d.insert_temp(open_id(), Open { doc: app.doc().unwrap().id, list: list.into(), error: None }));
            frame(&ctx, &mut app, &mut time);
            assert!(list_now(&ctx).is_some());
        }
        // A list loaded from a file takes the place of what's there.
        let dir = std::env::temp_dir().join(format!("design-list-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("names.csv");
        std::fs::write(&file, "Alice\nBob\nCharlie\n").unwrap();
        let doc = app.doc().unwrap().id;
        app.list_file_chosen(&ctx, doc, file);
        assert_eq!(list_now(&ctx).as_deref(), Some("Alice\nBob\nCharlie\n"));
        app.list_file_chosen(&ctx, doc, dir.join("not there.csv"));
        assert!(ctx.data(|d| d.get_temp::<Open>(open_id())).and_then(|o| o.error).is_some_and(|e| e.contains("not there.csv")));
        let _ = std::fs::remove_dir_all(dir);
        frame(&ctx, &mut app, &mut time);
        let list = list_now(&ctx).unwrap();
        app.make_from_list(&ctx, &list, &Settings::default());
        let d = design(&app);
        assert_eq!(d.shapes.len(), 4, "the heart and three copies");
        assert!(d.get(text[0]).is_none());
        let said: Vec<String> = d.shapes.iter().filter_map(|s| if let Kind::Text(t) = &s.kind { Some(t.text.clone()) } else { None }).collect();
        assert_eq!(said, ["Alice", "Bob", "Charlie"]);
        assert_eq!(app.doc().unwrap().view.selection.len(), 3, "the copies are selected");
        run(&ctx, &mut app, &mut time, &["edit.undo"]);
        assert_eq!(*design(&app), before);
        // Closed, it keeps the list for next time.
        close(&ctx);
        app.doc_mut().unwrap().view.selection = text;
        run(&ctx, &mut app, &mut time, &[COMMAND]);
        assert_eq!(list_now(&ctx), Some(list));
    }

    #[test]
    fn the_box_says_what_the_list_comes_to() {
        let mut d = Design::default();
        let r = d.add(Shape::new(Kind::Rect { w: 80.0, h: 30.0, corner: 0.0 }, (100.0, 100.0)));
        let t = d.add(Shape::new(Kind::Text(crate::design::text::Text { size: 8.0, ..crate::design::text::Text::new("Name") }), (100.0, 100.0)));
        let list: String = (1..=30).map(|i| format!("Name {i}\n")).collect();
        let say = |d: &Design, list: &str| summary(&list::make(d, &[r, t], list, &Settings::default()).unwrap(), d);
        assert!(say(&d, "").starts_with("Paste or type a list"));
        assert_eq!(say(&d, "Alice"), "1 copy, 3 across.");
        let s = say(&d, &list);
        assert!(s.starts_with("24 copies, 3 across. Only 24 fit on the mat: the last 6 lines are left out. To make them all"), "{s}");
        d.by_colour = true;
        assert_eq!(say(&d, &list), "30 copies, 3 across. 6 copies past the material go on more mats when they're cut.");
        d.by_colour = false;
        d.set_mat(Mat::None);
        d.material.h = 304.8;
        assert_eq!(say(&d, &list), "30 copies, 3 across. The roll is made 355 mm long to fit them.");
        d.material.w = 50.0;
        assert_eq!(say(&d, &list), "A copy is wider than the material, so none fit.");
        assert_eq!(numbers(&[3]), "3");
        assert_eq!(numbers(&[3, 7, 12]), "3, 7 and 12");
        assert_eq!(numbers(&(1..=10).collect::<Vec<_>>()), "1, 2, 3, 4, 5, 6, 7, 8 and 2 more");
    }
}
