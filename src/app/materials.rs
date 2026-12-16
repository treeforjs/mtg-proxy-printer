//! Choosing the material to cut: the Material section of the Cut panel, where your own
//! materials are added, changed and forgotten, and the paper's Cut as in the Print panel.
//!
//! The blade settings are always the chosen material's: changing them by hand changes the
//! material, so going from one material to another and back loses nothing.

use egui::Ui;

use craft_ui::{Tip, Tokens, Variant};

use super::App;
use super::inspector::{combo, note, row, warning};
use crate::materials::{self, Material, Tool};
use crate::printing::Paper;

/// A choice from the materials drop-down: a material's id, or None for none.
type Choice = Option<Option<String>>;

/// The materials drop-down: None, the built-in materials, then your own, each running low
/// saying how much is left.
fn material_combo(ui: &mut Ui, id: &str, current: Option<&str>, all: &[Material], stock: &[crate::stock::Stock], width: f32) -> Choice {
    let mut chosen = None;
    let text = current.and_then(|c| all.iter().find(|m| m.id == c)).map_or("None", |m| m.name.as_str());
    combo(ui, id, text, width, |ui| {
        if ui.selectable_label(current.is_none(), "None").on_hover_text("No material: just the blade settings").clicked() {
            chosen = Some(None);
        }
        ui.separator();
        let mut own_started = false;
        for m in all {
            if !own_started && !materials::is_built_in(&m.id) {
                own_started = true;
                ui.separator();
            }
            let name = match super::stock::low_text(stock, &m.id) {
                Some(left) => format!("{} ({left})", m.name),
                None => m.name.clone(),
            };
            if ui.selectable_label(current == Some(m.id.as_str()), name).on_hover_text(m.summary()).clicked() {
                chosen = Some(Some(m.id.clone()));
            }
        }
    });
    chosen
}

/// The paper's Cut as row, in the Print panel: the material the paper is, so choosing the
/// paper fills in the blade settings to cut it. True when it changed.
pub(super) fn cut_as_row(ui: &mut Ui, paper: &mut Paper, own: &[Material], t: &Tokens) -> bool {
    let all = materials::library(own);
    let chosen = row(ui, "Cut as", t, |ui| material_combo(ui, "paper_material", paper.material.as_deref(), &all, &[], 176.0));
    match chosen {
        Some(m) if m != paper.material => {
            paper.material = m;
            true
        }
        _ => false,
    }
}

impl App {
    /// The material the job in front of you is cut from: that of the design's mat to cut, or
    /// for cards the project's own, or the paper in the printer's.
    pub(super) fn job_material(&self) -> Option<String> {
        let doc = self.doc();
        match doc.and_then(|d| Some((d, d.design()?))) {
            Some((d, design)) => crate::design::mats::mat_material(design, &d.mat_plans(), d.mat_to_cut().0),
            None => doc.and_then(|d| d.project.cut_material.clone()).or_else(|| self.settings.print.paper.material.clone()),
        }
    }

    /// Whether the card project in front of you is cut from a material of its own, not the
    /// paper's.
    fn project_material(&self) -> bool {
        self.doc().is_some_and(|d| d.design().is_none() && d.project.cut_material.is_some())
    }

    /// Cut this card project's sheets from material `id`, leaving the paper in the printer
    /// cut as it was for other projects; None to go back to the paper's.
    pub(super) fn cut_project_as(&mut self, id: Option<String>, now: f64) {
        if let Some(d) = self.doc_mut() {
            d.edit(|p| p.cut_material = id);
        }
        if self.job_material().is_none() {
            // A paper with no material: the blade settings stay as they are, from no material.
            self.settings.cut_material = None;
            self.settings_touched(now);
        }
        self.sync_cut_material(now);
    }

    /// Fill in the blade settings from the job's material, when they're another material's.
    pub(super) fn sync_cut_material(&mut self, now: f64) {
        let Some(id) = self.job_material() else { return };
        if self.settings.cut_material.as_deref() == Some(id.as_str()) {
            return;
        }
        let Some(m) = materials::find(&self.settings.materials, &id) else { return };
        m.apply_to(&mut self.settings.cut);
        self.settings.cut_material = Some(id);
        self.settings_touched(now);
    }

    /// Cut the job from material `id` (None for none): fill in the blade settings from it, and
    /// remember it with the design, or with the paper in the printer.
    pub(super) fn choose_material(&mut self, id: Option<String>, now: f64) {
        if let Some(m) = id.as_deref().and_then(|i| materials::find(&self.settings.materials, i)) {
            m.apply_to(&mut self.settings.cut);
        }
        self.settings.cut_material.clone_from(&id);
        if self.designing() {
            // A design on several mats has a material for each.
            if !self.choose_mat_material(id.clone(), now)
                && let Some(d) = self.doc_mut()
            {
                d.edit_design("", now, |design| design.cut_material = id);
            }
        } else if self.project_material() {
            // The project's own, chosen for it: it stays the project's.
            if let Some(d) = self.doc_mut() {
                d.edit(|p| p.cut_material = id);
            }
        } else {
            self.settings.print.paper.material = id;
        }
        self.settings_touched(now);
    }

    /// Keep blade settings changed by hand in the material they came from.
    pub(super) fn blade_changed(&mut self) {
        let Some(id) = self.settings.cut_material.clone() else { return };
        let Some(mut m) = materials::find(&self.settings.materials, &id) else { return };
        m.take_from(&self.settings.cut);
        materials::save(&mut self.settings.materials, m);
    }

    /// The Material section of the Cut panel: what's being cut, your own materials, and how
    /// the chosen one is cut.
    pub(super) fn material_section(&mut self, ui: &mut Ui, t: &Tokens) {
        let now = ui.input(|i| i.time);
        self.sync_cut_material(now);
        let all = materials::library(&self.settings.materials);
        let current = self.settings.cut_material.as_deref().and_then(|id| all.iter().find(|m| m.id == id)).cloned();
        let designing = self.designing();
        let (mat, mats) = self.doc().map_or((0, 0), |d| d.mat_to_cut());
        let paper = self.settings.print.paper.name.clone();
        let own = self.project_material();
        let paper_material = self.settings.print.paper.material.as_deref().and_then(|id| all.iter().find(|m| m.id == id)).map(|m| m.name.clone());
        let mut chosen: Choice = None;
        let (mut add, mut forget, mut reset, mut as_paper) = (false, false, false, false);
        let mut edited: Option<Material> = None;
        super::walk::section(ui, "material", "Material", true, |ui| {
            row(ui, "Material", t, |ui| {
                // Narrower when the buttons beside it are more than fit after it: a long name
                // is cut short to fit.
                let own = current.as_ref().is_some_and(|m| !materials::is_built_in(&m.id) || materials::changed(&self.settings.materials, &m.id));
                let buttons = if own { 2.0 } else { 1.0 };
                let width = (ui.available_width() - buttons * (t.density.tool_size() + ui.spacing().item_spacing.x)).min(176.0);
                chosen = material_combo(ui, "cut_material", current.as_ref().map(|m| m.id.as_str()), &all, &self.settings.stock, width);
                add = craft_ui::icon_button(ui, "plus", &Tip::new("New material, from the blade settings below"), false).clicked();
                match &current {
                    Some(m) if !materials::is_built_in(&m.id) => {
                        forget = craft_ui::icon_button(ui, "trash-2", &Tip::new("Forget this material"), false).clicked();
                    }
                    Some(m) if materials::changed(&self.settings.materials, &m.id) => {
                        reset = craft_ui::icon_button(ui, "undo-2", &Tip::new("Back to its starting settings"), false).clicked();
                    }
                    _ => {}
                }
            });
            let Some(m) = &current else {
                note(ui, "Choose what you're cutting, and the blade settings are filled in for it.", t);
                return;
            };
            if let Some(left) = super::stock::low_text(&self.settings.stock, &m.id) {
                warning(ui, &format!("Running low: {left}."), t);
            }
            let mut new = m.clone();
            if !materials::is_built_in(&m.id) {
                row(ui, "Name", t, |ui| ui.add(egui::TextEdit::singleline(&mut new.name).desired_width(176.0)));
            }
            row(ui, "Cut with", t, |ui| {
                combo(ui, "material_tool", new.tool.label(), 176.0, |ui| {
                    for tool in Tool::ALL {
                        if ui.selectable_label(new.tool == tool, tool.label()).clicked() && tool != new.tool {
                            new.tool = tool;
                            new.holder = tool.holder();
                        }
                    }
                });
            });
            let holder = new.holder;
            let how = match new.tool {
                Tool::AutoBlade => format!("Put the AutoBlade in holder {holder}: the cutter sets its depth."),
                Tool::Ratchet => format!("Put the ratchet blade in holder {holder}, set to depth {} by hand.", new.depth),
                Tool::Kraft => format!("Put the Kraft blade in holder {holder}, set to depth {} by hand.", new.depth),
                Tool::Rotary => format!("Put the rotary blade in holder {holder}."),
            };
            note(ui, &how, t);
            if let Some(tip) = materials::tip(&m.id) {
                note(ui, tip, t);
            }
            if materials::changed(&self.settings.materials, &m.id) {
                note(ui, "Changed from its starting settings.", t);
            } else if materials::is_built_in(&m.id) {
                note(ui, "Starting settings: try them on a spare piece first. Changes below are kept with the material.", t);
            }
            let word = self.doc().and_then(|d| d.design()).map_or("mat", crate::design::mats::word);
            let whose = match (designing, mats) {
                (true, 2..) => format!("For {word} {} of {mats}, kept with the design.", mat + 1),
                (true, _) => "Kept with the design.".to_owned(),
                (false, _) if own => match &paper_material {
                    Some(m) => format!("For this project only: {paper}, the paper in the printer, is still cut as {m} for others."),
                    None => format!("For this project only, not for {paper}, the paper in the printer."),
                },
                (false, _) => format!("Kept with {paper}, the paper in the printer."),
            };
            note(ui, &whose, t);
            if own {
                as_paper = craft_ui::button(ui, "Cut as the paper is", Variant::Ghost)
                    .on_hover_text(format!("Cut this project as {paper}'s Cut as in the Print panel says"))
                    .clicked();
            }
            if new != *m {
                edited = Some(new);
            }
        });
        if let Some(id) = chosen {
            self.choose_material(id, now);
        } else if as_paper {
            self.cut_project_as(None, now);
        } else if add {
            let m = materials::new_own(&self.settings.materials, &self.settings.cut);
            let id = m.id.clone();
            materials::save(&mut self.settings.materials, m);
            self.choose_material(Some(id), now);
        } else if forget && let Some(m) = &current {
            materials::remove(&mut self.settings.materials, &m.id);
            self.choose_material(None, now);
        } else if reset && let Some(m) = &current {
            materials::remove(&mut self.settings.materials, &m.id);
            if let Some(start) = materials::find(&self.settings.materials, &m.id) {
                start.apply_to(&mut self.settings.cut);
            }
            self.settings_touched(now);
        } else if let Some(m) = edited {
            m.apply_to(&mut self.settings.cut);
            materials::save(&mut self.settings.materials, m);
            self.settings_touched(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::App;
    use super::super::commands::Mode;
    use egui::{Pos2, Rect, vec2};

    fn frame(ctx: &egui::Context, app: &mut App, time: &mut f64) {
        *time += 0.05;
        // Never write the settings of whoever runs the tests.
        app.settings_changed_at = None;
        let input =
            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 900.0))), time: Some(*time), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
        app.settings_changed_at = None;
    }

    fn fresh(ctx: &egui::Context) -> App {
        let mut app = App::new(ctx, Vec::new());
        app.settings.materials.clear();
        app.settings.cut_material = None;
        app.settings.cut = crate::cutter::gpgl::CutSettings::default();
        app.settings.print.paper = crate::printing::Paper::default();
        app.settings.print.papers.clear();
        app
    }

    #[test]
    fn a_designs_material_fills_in_the_blade_and_is_kept_with_it() {
        let ctx = egui::Context::default();
        let mut app = fresh(&ctx);
        let mut time = 0.0;
        app.pending.push("design.add_square".into());
        frame(&ctx, &mut app, &mut time);
        app.choose_material(Some("vinyl".into()), 0.0);
        assert_eq!((app.settings.cut.depth, app.settings.cut.force), (1, 8));
        assert_eq!(app.doc().and_then(|d| d.design()).and_then(|d| d.cut_material.clone()).as_deref(), Some("vinyl"));
        // A change by hand is kept in the material.
        app.settings.cut.force = 9;
        app.blade_changed();
        assert!(crate::materials::changed(&app.settings.materials, "vinyl"));
        // Another job on other material fills in its own settings, and coming back to the
        // design brings the vinyl's back, with the change.
        app.settings.print.paper.material = Some("card-stock-heavy".into());
        app.pending.push("file.new".into());
        frame(&ctx, &mut app, &mut time);
        app.sync_cut_material(0.0);
        assert_eq!((app.settings.cut.depth, app.settings.cut.force), (9, 33));
        app.active = 0;
        app.mode = Mode::Cut;
        frame(&ctx, &mut app, &mut time);
        assert_eq!((app.settings.cut.depth, app.settings.cut.force, app.settings.cut_material.as_deref()), (1, 9, Some("vinyl")));
        // The design saves with its material.
        let json = serde_json::to_string(app.doc().unwrap().design().unwrap()).unwrap();
        assert!(json.contains(r#""cut_material":"vinyl""#), "{json}");
    }

    #[test]
    fn choosing_the_paper_chooses_how_its_cut() {
        let ctx = egui::Context::default();
        let mut app = fresh(&ctx);
        let mut time = 0.0;
        app.pending.push("file.new".into());
        frame(&ctx, &mut app, &mut time);
        app.settings.print.paper.material = Some("card-stock-textured".into());
        let mut glossy = crate::printing::Paper::new("Glossy", "");
        glossy.material = Some("photo-paper".into());
        app.settings.print.papers.push(glossy);
        app.mode = Mode::Cut;
        frame(&ctx, &mut app, &mut time);
        let s = &app.settings.cut;
        assert_eq!((s.depth, s.force, s.speed, s.passes), (8, 32, 6, 2), "textured card stock's");
        assert!(app.settings.print.switch_paper("Glossy"));
        frame(&ctx, &mut app, &mut time);
        assert_eq!((app.settings.cut.depth, app.settings.cut.force), (4, 20), "photo paper's");
        // Choosing a material for a card project links it to the paper in the printer.
        app.choose_material(Some("card-stock-glitter".into()), 0.0);
        assert_eq!(app.settings.print.paper.material.as_deref(), Some("card-stock-glitter"));
        assert_eq!(app.settings.cut.depth, 10);
        // A paper with no material leaves the blade settings as they are.
        assert!(app.settings.print.switch_paper("Card stock"));
        app.settings.print.paper.material = None;
        frame(&ctx, &mut app, &mut time);
        assert_eq!(app.settings.cut.depth, 10);
    }

    #[test]
    fn the_kiss_cut_is_kept_with_the_material_and_tried_on_a_spare_piece() {
        let ctx = egui::Context::default();
        let mut app = fresh(&ctx);
        let mut time = 0.0;
        app.pending.push("design.add_square".into());
        frame(&ctx, &mut app, &mut time);
        app.mode = Mode::Cut;
        app.choose_material(Some("sticker-paper".into()), 0.0);
        frame(&ctx, &mut app, &mut time);
        assert_eq!(app.settings.cut.kiss, crate::cutter::gpgl::Kiss::default(), "sticker paper's own to start");
        // Changed in the Kiss cut section, it's kept with the sticker paper.
        app.settings.cut.kiss.force = 12;
        app.blade_changed();
        assert_eq!(crate::materials::find(&app.settings.materials, "sticker-paper").map(|m| m.kiss().force), Some(12));
        app.choose_material(Some("vinyl".into()), 0.0);
        assert_eq!(app.settings.cut.kiss.force, 8, "vinyl's own");
        app.choose_material(Some("sticker-paper".into()), 0.0);
        assert_eq!(app.settings.cut.kiss.force, 12);
        // Tried on a spare piece: a real one ticks Try a test cut off.
        app.settings.setup = crate::settings::Setup::default();
        app.pretend_cutter = true;
        app.toasts.clear();
        app.run(&ctx, "cut.test_kiss");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while app.cutting() && std::time::Instant::now() < deadline {
            frame(&ctx, &mut app, &mut time);
        }
        frame(&ctx, &mut app, &mut time);
        let toasts: Vec<String> = app.toasts.items().iter().map(|t| t.message.clone()).collect();
        assert!(toasts.iter().any(|m| m.starts_with("Test kiss cut done.")), "{toasts:?}");
        assert!(app.settings.setup.test_cut);
    }

    #[test]
    fn folds_are_kept_with_the_material() {
        let ctx = egui::Context::default();
        let mut app = fresh(&ctx);
        let mut time = 0.0;
        app.pending.push("design.add_square".into());
        frame(&ctx, &mut app, &mut time);
        if let Some(d) = app.doc_mut() {
            d.edit_design("", 0.0, |design| design.shapes.iter_mut().for_each(|s| s.op = crate::design::Op::Score));
        }
        app.mode = Mode::Cut;
        app.choose_material(Some("card-stock-light".into()), 0.0);
        frame(&ctx, &mut app, &mut time);
        // Changed under Folds, it's kept with the light card stock, and the heavy has its own.
        app.settings.cut.tools.score_force = 7;
        app.blade_changed();
        app.choose_material(Some("card-stock-heavy".into()), 0.0);
        frame(&ctx, &mut app, &mut time);
        assert_eq!(app.settings.cut.tools.score_force, crate::cutter::tools::Folds::default().score_force);
        app.settings.cut.tools.score_force = 15;
        app.blade_changed();
        app.choose_material(Some("card-stock-light".into()), 0.0);
        assert_eq!(app.settings.cut.tools.score_force, 7);
        let stages = app.design_jobs().and_then(Result::ok).map(|(_, stages, _)| stages).unwrap_or_default();
        assert_eq!(stages.first().map(|s| s.job.settings.force), Some(7), "the fold scored with it");
    }

    #[test]
    fn cut_as_from_textured_foil_is_for_this_project_only() {
        let ctx = egui::Context::default();
        let mut app = fresh(&ctx);
        let mut time = 0.0;
        app.settings.print.paper.material = Some("card-stock".into());
        app.pending.push("file.new".into());
        frame(&ctx, &mut app, &mut time);
        app.mode = Mode::Cut;
        frame(&ctx, &mut app, &mut time);
        assert_eq!(app.settings.cut_material.as_deref(), Some("card-stock"));
        app.cut_project_as(Some("card-stock-laminated".into()), 0.0);
        assert_eq!(app.settings.print.paper.material.as_deref(), Some("card-stock"), "the paper is cut as it was");
        assert_eq!((app.settings.cut_material.as_deref(), app.settings.cut.depth), (Some("card-stock-laminated"), 8));
        frame(&ctx, &mut app, &mut time);
        // Choosing another material for it keeps it the project's.
        app.choose_material(Some("card-stock-heavy".into()), 0.0);
        let own = |app: &super::super::App| app.doc().and_then(|d| d.project.cut_material.clone());
        assert_eq!((own(&app).as_deref(), app.settings.print.paper.material.as_deref()), (Some("card-stock-heavy"), Some("card-stock")));
        let json = serde_json::to_string(&app.doc().unwrap().project).unwrap();
        assert!(json.contains(r#""cut_material":"card-stock-heavy""#), "saved with the project: {json}");
        // Another project on the same paper is cut as the paper is.
        app.pending.push("file.new".into());
        frame(&ctx, &mut app, &mut time);
        app.mode = Mode::Cut;
        frame(&ctx, &mut app, &mut time);
        assert_eq!(app.settings.cut_material.as_deref(), Some("card-stock"));
        assert!(!serde_json::to_string(&app.doc().unwrap().project).unwrap().contains("cut_material"));
        // Back to the first, its own; and then as the paper is again.
        app.active = 0;
        frame(&ctx, &mut app, &mut time);
        assert_eq!(app.settings.cut_material.as_deref(), Some("card-stock-heavy"));
        app.cut_project_as(None, 0.0);
        assert_eq!((app.settings.cut_material.as_deref(), own(&app)), (Some("card-stock"), None));
    }

    #[test]
    fn own_materials_are_made_from_the_blade_settings() {
        let ctx = egui::Context::default();
        let mut app = fresh(&ctx);
        let mut time = 0.0;
        app.pending.push("design.add_circle".into());
        frame(&ctx, &mut app, &mut time);
        app.settings.cut.force = 17;
        let m = crate::materials::new_own(&app.settings.materials, &app.settings.cut);
        let id = m.id.clone();
        crate::materials::save(&mut app.settings.materials, m);
        app.choose_material(Some(id.clone()), 0.0);
        assert_eq!(crate::materials::find(&app.settings.materials, &id).map(|m| m.force), Some(17));
        // The Cut panel with every kind of material shows.
        app.mode = Mode::Cut;
        for chosen in [Some(id.clone()), Some("felt".to_owned()), Some("chipboard".to_owned()), None] {
            app.choose_material(chosen, 0.0);
            frame(&ctx, &mut app, &mut time);
        }
        // Forgetting a material the design is cut from leaves the design with nothing to fill in.
        app.choose_material(Some(id.clone()), 0.0);
        crate::materials::remove(&mut app.settings.materials, &id);
        app.settings.cut_material = None;
        app.settings.cut.force = 5;
        frame(&ctx, &mut app, &mut time);
        assert_eq!(app.settings.cut.force, 5);
    }
}
