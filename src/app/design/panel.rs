//! The design's inspector (where the selection is, its size, turn and colour, lining shapes
//! up, the layers and the mat) and the commands that change a design.

use std::collections::{HashMap, HashSet};

use egui::{Align2, Color32, Rect, RichText, Sense, Stroke, Ui, vec2};

use craft_ui::tokens::{space, type_size};
use craft_ui::{Tip, Toast, Tokens, Variant};

use super::super::App;
use super::super::commands::Mode;
use super::super::doc::Doc;
use super::super::jobs::DialogPurpose;
use crate::cutter::gpgl::Mat;
use crate::design::text::{self, Text, TextAlign};
use crate::design::{Align, Arrange, Basic, Design, Kind, MATERIAL_SIZES, MM_PER_INCH, Shape};
use crate::project::Project;

const LABEL_W: f32 = 72.0;

pub(super) fn row<R>(ui: &mut Ui, label: &str, t: &Tokens, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        let (r, resp) = ui.allocate_exact_size(vec2(LABEL_W, t.control_height()), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, label, craft_ui::fonts::regular(type_size::BODY), t.text_muted);
        crate::app::access::labelled_row(ui, &resp, label);
        add(ui)
    })
    .inner
}

/// A length in the design's units; the new length in millimetres when it's changed.
pub(super) fn length(ui: &mut Ui, mm: f64, inches: bool, min: f64) -> Option<f64> {
    let unit = if inches { MM_PER_INCH } else { 1.0 };
    let mut v = mm / unit;
    let drag = egui::DragValue::new(&mut v)
        .speed(if inches { 0.01 } else { 0.25 })
        .max_decimals(if inches { 3 } else { 2 })
        .range(min / unit..=5000.0 / unit)
        .suffix(if inches { " in" } else { " mm" });
    ui.add_sized(vec2(96.0, ui.spacing().interact_size.y), drag).changed().then_some(v * unit)
}

pub(super) fn note(ui: &mut Ui, text: &str, t: &Tokens) {
    ui.add(egui::Label::new(RichText::new(text).size(type_size::SMALL).color(t.text_muted)).wrap());
}

impl Doc {
    pub fn design(&self) -> Option<&Design> {
        self.project.design.as_ref()
    }

    /// Change the design as one undo step (or, with a key, one step for edits close together).
    pub fn edit_design(&mut self, key: &'static str, now: f64, f: impl FnOnce(&mut Design)) {
        self.edit_keyed(key, now, |p| {
            if let Some(d) = &mut p.design {
                f(d);
            }
        });
    }
}

impl App {
    /// Whether the active project is a design.
    pub(in crate::app) fn designing(&self) -> bool {
        self.doc().is_some_and(|d| d.project.is_design())
    }

    pub(in crate::app) fn new_design(&mut self) {
        let id = self.new_doc_id();
        let mut doc = Doc::new(id, Project::new_design(), None);
        doc.name = Some("Untitled design".into());
        self.add_doc(doc);
        self.mode = Mode::Cards;
    }

    /// Whether a design command can run now; None for commands that aren't about designs.
    pub(in crate::app) fn design_command_enabled(&self, id: &str) -> Option<bool> {
        if let Some(enabled) = self.points_command_enabled(id) {
            return Some(enabled);
        }
        if let Some(enabled) = self.draw_command_enabled(id) {
            return Some(enabled);
        }
        if let Some(enabled) = self.geometry_command_enabled(id) {
            return Some(enabled);
        }
        if let Some(on) = self.print_command_enabled(id) {
            return Some(on);
        }
        if let Some(on) = self.deck_command_enabled(id) {
            return Some(on);
        }
        if let Some(on) = self.text_path_command_enabled(id) {
            return Some(on);
        }
        if let Some(on) = self.guides_command_enabled(id) {
            return Some(on);
        }
        if let Some(on) = self.list_command_enabled(id) {
            return Some(on);
        }
        if let Some(on) = self.symmetry_command_enabled(id) {
            return Some(on);
        }
        let doc = self.doc().filter(|d| d.project.is_design());
        let design = doc.and_then(Doc::design);
        let sel = doc.map_or(&[][..], |d| d.view.selection.as_slice());
        Some(match id {
            "file.new_design" | "design.import" | "design.open_model" | "design.scan_drawing" | "design.shapes" | "design.templates" => true,
            "file.export_design" => super::export::can_export(doc),
            "edit.delete" if doc.is_none() => return None,
            "edit.delete" => !sel.is_empty(),
            "edit.select_all" => design.is_some_and(|d| d.shapes.iter().any(|s| !s.hidden && !s.locked)),
            "design.group" => design.is_some_and(|d| d.units(sel).len() >= 2),
            "design.ungroup" => design.is_some_and(|d| sel.iter().any(|i| d.get(*i).is_some_and(|s| s.group.is_some()))),
            "design.attach" => design.is_some_and(|d| d.by_colour && d.can_attach(sel)),
            "design.detach" => design.is_some_and(|d| sel.iter().any(|i| d.get(*i).is_some_and(|s| s.attach.is_some()))),
            "design.text_to_letters" | "design.text_to_shape" => {
                design.is_some_and(|d| sel.iter().any(|i| d.get(*i).is_some_and(|s| matches!(s.kind, Kind::Text(_)))))
            }
            "design.distribute_across" | "design.distribute_down" => design.is_some_and(|d| d.units(sel).len() >= 3),
            "design.nest" => {
                !self.jobs.is_running(super::layout::NEST_JOB) && design.is_some_and(|d| d.shapes.iter().any(|s| !s.hidden && !s.locked))
            }
            "design.trace" | "design.picture_layers" | "design.pen_drawing" | "design.jigsaw" => {
                design.is_some_and(|d| super::picture::selected_picture(d, sel).is_some())
            }
            // Not on Home: there Ctrl+Plus and Ctrl+Minus change the text size instead.
            "view.fit" | "view.zoom_in" | "view.zoom_out" => design.is_some() && !self.home,
            "design.snap" | "design.units" => design.is_some(),
            _ if id.starts_with("design.add_") => true,
            _ if id.starts_with("design.") => !sel.is_empty(),
            _ => return None,
        })
    }

    /// Run a design command. Returns false for commands that aren't about designs (or, like
    /// Delete, mean something else when a card project is open).
    pub(in crate::app) fn run_design(&mut self, ctx: &egui::Context, id: &str) -> bool {
        let now = ctx.input(|i| i.time);
        if self.run_points(ctx, id) || self.run_drawing(id) || self.run_print_command(ctx, id) || self.run_deck_command(ctx, id) {
            return true;
        }
        if id == "file.new_design" {
            self.new_design();
            return true;
        }
        if id == "design.templates" {
            if !self.designing() {
                self.new_design();
            }
            self.home = false;
            self.mode = Mode::Cards;
            // Nothing selected, so the Templates section is near the top of the inspector.
            if let Some(d) = self.doc_mut() {
                d.view.selection.clear();
                d.view.open_templates = true;
            }
            return true;
        }
        if id == "design.import" || id == "design.open_model" {
            if !self.designing() {
                self.new_design();
            }
            self.home = false;
            self.mode = Mode::Cards;
            let Some(doc) = self.doc().map(|d| d.id) else { return true };
            let models = crate::design::papercraft::EXTENSIONS;
            if id == "design.open_model" {
                self.jobs.dialog(ctx, DialogPurpose::ImportOutlines { doc }, move || {
                    rfd::FileDialog::new().set_title("Unfold a 3D model").add_filter("OBJ and STL models", &models).pick_file().into_iter().collect()
                });
                return true;
            }
            self.jobs.dialog(ctx, DialogPurpose::ImportOutlines { doc }, move || {
                let all: Vec<&str> =
                    crate::design::import::EXTENSIONS.iter().chain(&crate::design::picture::EXTENSIONS).chain(&models).copied().collect();
                rfd::FileDialog::new()
                    .set_title("Import a drawing or picture")
                    .add_filter("Drawings and pictures", &all)
                    .add_filter("SVG and DXF", &["svg", "dxf"])
                    .add_filter("PDF, Illustrator and EPS", &crate::design::import::PDF_EXTENSIONS)
                    .add_filter("PNG and JPG pictures", &crate::design::picture::EXTENSIONS)
                    .add_filter("3D models to unfold (OBJ and STL)", &models)
                    .pick_files()
                    .unwrap_or_default()
            });
            return true;
        }
        if self.run_scan(ctx, id) {
            return true;
        }
        if id == "design.trace" {
            self.trace_selected(now);
            return true;
        }
        if self.run_pen_drawing(ctx, id, now) {
            return true;
        }
        if id == "design.picture_layers" {
            self.picture_layers_selected(now);
            return true;
        }
        if id == "design.jigsaw" {
            if let Some(d) = self.doc_mut() {
                super::templates::open_on(ctx, d, crate::design::template::Which::Jigsaw);
            }
            return true;
        }
        if self.run_library(ctx, id) {
            return true;
        }
        let new_kind = match id {
            "design.add_text" => Some(Kind::Text(Text::new("Text"))),
            _ => Basic::from_command(id).map(Basic::kind),
        };
        if let Some(kind) = new_kind {
            if !self.designing() {
                self.new_design();
            }
            self.home = false;
            self.mode = Mode::Cards;
            if let Some(d) = self.doc_mut() {
                let mut added = Vec::new();
                let text = matches!(kind, Kind::Text(_));
                d.edit_design("", now, |design| {
                    let (shape, how) = (Shape::new(kind, design.middle()), design.symmetry);
                    // With symmetry on, a shape goes round the centre too; text is to type in.
                    added = if how.draws() && !text { design.add_round(shape, &how) } else { vec![design.add(shape)] };
                });
                d.view.selection = added;
                d.view.edit_text = text;
                super::draw::leave(&mut d.view);
            }
            return true;
        }
        if !self.designing() {
            return false;
        }
        if id == "design.nest" {
            self.start_nesting(ctx);
            return true;
        }
        if self.run_geometry(ctx, id) {
            return true;
        }
        if self.run_repeat(ctx, id) || self.run_export(ctx, id) {
            return true;
        }
        if self.run_text_path(ctx, id) || self.run_guides(ctx, id) || self.run_list(ctx, id) || self.run_symmetry(ctx, id) {
            return true;
        }
        let Some(d) = self.doc_mut() else { return false };
        let sel = d.view.selection.clone();
        match id {
            "edit.delete" => d.edit_design("", now, |design| design.delete(&sel)),
            "edit.select_all" => {
                if let Some(design) = d.design() {
                    d.view.selection = design.shapes.iter().filter(|s| !s.hidden && !s.locked).map(|s| s.id).collect();
                }
            }
            "design.duplicate" => {
                let mut copies = Vec::new();
                d.edit_design("", now, |design| copies = design.duplicate(&sel, 5.0));
                if !copies.is_empty() {
                    d.view.selection = copies;
                }
            }
            "design.group" => d.edit_design("", now, |design| {
                design.group(&sel);
            }),
            "design.ungroup" => d.edit_design("", now, |design| design.ungroup(&sel)),
            "design.attach" => d.edit_design("", now, |design| {
                design.attach(&sel);
            }),
            "design.detach" => d.edit_design("", now, |design| design.detach(&sel)),
            "design.text_to_shape" => d.edit_design("", now, |design| design.text_to_shapes(&sel)),
            "design.rhinestones" => super::ops::make_template(d, &sel, &super::ops::stones(ctx), now),
            "design.text_to_letters" => {
                let mut letters = Vec::new();
                d.edit_design("", now, |design| letters = design.text_to_letters(&sel));
                let kept: Vec<u64> = sel.iter().copied().filter(|i| d.design().is_some_and(|design| design.get(*i).is_some())).collect();
                d.view.selection = kept.into_iter().chain(letters).collect();
            }
            "design.flip_across" => d.edit_design("", now, |design| design.flip(&sel, true)),
            "design.flip_down" => d.edit_design("", now, |design| design.flip(&sel, false)),
            "design.distribute_across" => d.edit_design("", now, |design| design.distribute(&sel, true)),
            "design.distribute_down" => d.edit_design("", now, |design| design.distribute(&sel, false)),
            "design.front" => d.edit_design("", now, |design| design.arrange(&sel, Arrange::Front)),
            "design.forward" => d.edit_design("", now, |design| design.arrange(&sel, Arrange::Forward)),
            "design.backward" => d.edit_design("", now, |design| design.arrange(&sel, Arrange::Backward)),
            "design.back" => d.edit_design("", now, |design| design.arrange(&sel, Arrange::Back)),
            "design.snap" => d.edit_design("", now, |design| design.snap = !design.snap),
            "design.units" => d.edit_design("", now, |design| design.inches = !design.inches),
            "view.fit" => d.view.fit_next = true,
            "view.zoom_in" => super::zoom_by(&mut d.view, 1.25),
            "view.zoom_out" => super::zoom_by(&mut d.view, 0.8),
            other => match Align::from_command(other) {
                Some(a) => d.edit_design("", now, |design| design.align(&sel, a)),
                None => return false,
            },
        }
        true
    }

    /// Bring an SVG or DXF file's outlines (or a picture, or a PDF's first page) into a
    /// design, and select them. A 3D model goes to the Templates section instead, to
    /// unfold.
    pub(in crate::app) fn import_outlines(&mut self, doc: u64, path: &std::path::Path, now: f64) {
        if crate::design::papercraft::is_model(path) {
            match crate::design::papercraft::read(path) {
                Ok(model) => {
                    if let Some(d) = self.doc_by_id(doc).filter(|d| d.project.is_design()) {
                        d.view.open_model = Some(model);
                        d.view.open_templates = true;
                        d.view.selection.clear();
                    }
                }
                Err(e) => self.toasts.push(Toast::error(e)),
            }
            return;
        }
        let imported = match crate::design::import::file(path) {
            Ok(i) => i,
            Err(e) => {
                self.toasts.push(Toast::error(e));
                return;
            }
        };
        let file = path.file_name().map_or_else(String::new, |f| f.to_string_lossy().into_owned());
        self.add_imported(doc, imported, &file, now);
    }

    /// What cutting the design will do, at the top of the Cut panel.
    pub(in crate::app) fn design_cut_section(&mut self, ui: &mut Ui, t: &Tokens) {
        if self.doc().and_then(Doc::design).is_some_and(|d| d.tiling.on) {
            return self.tiled_cut_section(ui, t);
        }
        if self.doc().and_then(Doc::design).is_some_and(|d| crate::design::pages::count(d) > 1) {
            return self.paged_cut_section(ui, t);
        }
        let now = ui.input(|i| i.time);
        let Some(doc) = self.doc() else { return };
        let Some(whole) = doc.design().cloned() else { return };
        let (doc_id, revision) = (doc.id, doc.revision);
        let layout = doc.project.layout.clone();
        let printed = crate::design::print::prints(&whole);
        let split = crate::design::mats::split(&whole);
        let plans = if split { doc.mat_plans() } else { Vec::new() };
        let (k, n) = if split { doc.mat_to_cut() } else { (0, 1) };
        let label = if split { doc.cut_label() } else { "Cut the design".to_owned() };
        // What's cut on a mat for each colour is the mat's: its shapes, where they are on it.
        let design = if split {
            crate::design::mats::on_mat(&whole, &plans, k).unwrap_or_else(|| Design { shapes: Vec::new(), ..whole.clone() })
        } else {
            whole.clone()
        };
        let what = crate::design::mats::material_text(&whole, &plans, k, &self.settings.materials);
        let (word, roll) = (crate::design::mats::word(&whole), whole.mat == Mat::None);
        let title = if roll { "Roll" } else { "Mat" };
        let passes = self.settings.cut.passes.max(1);
        let cutting = self.cutting();
        let (mut show, mut again, mut by_colour) = (None, false, None);
        craft_ui::section(ui, "design_cut", "The design", true, |ui| {
            if let Some(plan) = plans.get(k).filter(|_| n > 1) {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    let [red, green, blue] = plan.colour;
                    ui.painter().circle(r.center(), 6.0, Color32::from_rgb(red, green, blue), Stroke::new(1.0, t.border));
                    ui.label(RichText::new(format!("{title} {} of {n}", k + 1)).size(type_size::BODY).color(t.text).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(k + 1 < n, |ui| {
                            if craft_ui::icon_button(ui, "chevron-right", &Tip::new(&format!("Next {word}")), false).clicked() {
                                show = Some(k + 1);
                            }
                        });
                        ui.add_enabled_ui(k > 0, |ui| {
                            if craft_ui::icon_button(ui, "chevron-left", &Tip::new(&format!("Previous {word}")), false).clicked() {
                                show = k.checked_sub(1);
                            }
                        });
                    });
                });
            }
            if (split && n > 0) || (roll && !printed) {
                let load = if roll { format!("Load the {what} from the roll, with no mat.") } else { format!("Load the {what}.") };
                note(ui, &load, t);
            }
            // Worked out again only when the design, its layout or the blade settings change:
            // putting many shapes in order to cut takes a while.
            let key = (revision, k, layout.clone(), self.settings.cut.clone());
            let summary = super::memo(ui, ("cut_summary", doc_id), key, || CutSummary::of(&design, &layout, &self.settings.cut));
            match &summary.job {
                Err(e) => super::super::inspector::warning(ui, e, t),
                Ok(stages) => {
                    let cuts = summary.cuts;
                    // As far as the tools go along the material: perforations only their dashes.
                    let length: f64 = stages.iter().map(|s| crate::cutpaths::paths_length(&s.job.paths)).sum();
                    let times = if passes == 1 || !cuts { String::new() } else { format!(", each {passes} times") };
                    let what = &summary.what;
                    note(ui, &format!("{what}{times}, {} in all.", crate::design::distance_text(length, design.inches)), t);
                    // What goes in which holder, and anything else to set up before starting.
                    for put in crate::cutter::tools::instructions(stages) {
                        note(ui, &put, t);
                    }
                    let (w, h) = design.mat_size();
                    let mat = format!("{} × {}", crate::design::length_text(w, design.inches), crate::design::length_text(h, design.inches));
                    let used = crate::design::length_text(crate::design::mats::roll_used(&design), design.inches);
                    let place = if printed {
                        "Print the design first. Put the printed page on the mat in its top-left corner: the cutter finds the registration marks, then cuts each outline where it printed."
                            .to_owned()
                    } else if roll {
                        format!(
                            "From the roll, measured from the material's top-left corner. It uses {used} of the roll, and feeds out to there at the end, to be cut off."
                        )
                    } else {
                        format!("On the {mat} mat, measured from its top-left corner.")
                    };
                    note(ui, &format!("{place} Cuts inside a shape go before the shape itself, so nothing comes loose early."), t);
                    let off = &summary.off;
                    if !off.is_empty() {
                        let names: Vec<String> = off.iter().filter_map(|id| design.get(*id).map(|s| s.name.clone())).collect();
                        super::super::inspector::warning(
                            ui,
                            &format!("Past the edge of the material: {}. It's on the mat, so the blade will cut there.", names.join(", ")),
                            t,
                        );
                    }
                }
            }
            self.design_cut_options(ui, &design, t);
            // Colours as materials, for a design cut from several: not for one that prints.
            if !printed {
                let mut on = whole.by_colour;
                let tip = if roll {
                    "For a design cut from several materials: each colour is cut from a roll of its own, packed from the top, and the rolls are cut one after another"
                } else {
                    "For a design cut from several materials: each colour goes on a mat of its own, packed into its corner, and the mats are cut one after another"
                };
                if ui.checkbox(&mut on, format!("A {word} for each colour")).on_hover_text(tip).changed() {
                    by_colour = Some(on);
                }
            }
            ui.add_enabled_ui(!cutting, |ui| {
                if craft_ui::button_with_icon(ui, Some("scissors"), &label, Variant::Primary).clicked() {
                    self.pending.push("cut.design".into());
                }
            });
            if n > 1 && crate::design::layering::on(&whole) {
                note(ui, &format!("Each colour has a {word} of its own, cut where it is in the design, with marks to line up the layers by."), t);
            } else if n > 1 {
                note(ui, &format!("Each colour has a {word} of its own. Drag a piece about its {word}, or onto another {word} on the left."), t);
            }
            let (again_label, again_tip) = if roll {
                ("Lay the pieces out again", "A roll for each colour, with its pieces packed from the top to use as little of it as can be")
            } else {
                ("Lay the mats out again", "A mat for each colour, with its pieces packed from the corner")
            };
            if split && !whole.mats.is_empty() && craft_ui::button(ui, again_label, Variant::Ghost).on_hover_text(again_tip).clicked() {
                again = true;
            }
        });
        if let Some(d) = self.doc_mut() {
            if let Some(k) = show {
                d.show_mat(k);
            }
            if again {
                d.mats_again(now);
            }
            if let Some(on) = by_colour {
                d.edit_design("design.by_colour", now, |d| d.by_colour = on);
            }
        }
    }

    /// The inspector for a design: the selection's properties, then the layers, then the mat.
    pub(in crate::app) fn design_panel(&mut self, ui: &mut Ui, t: &Tokens) {
        let now = ui.input(|i| i.time);
        let nesting = self.jobs.is_running(super::layout::NEST_JOB);
        let pen_speed = self.settings.cut.tools.pen_speed;
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        let Some(design) = doc.project.design.clone() else { return };
        let revision = doc.revision;
        let sel = doc.view.selection.clone();
        ui.horizontal(|ui| {
            craft_ui::panel_header(ui, "Design");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let n = design.shapes.len();
                let text = if n == 1 { "1 shape".to_owned() } else { format!("{n} shapes") };
                ui.label(RichText::new(text).size(type_size::SMALL).color(t.text_muted));
            });
        });
        ui.add_space(space::XS);
        if !sel.is_empty() {
            selection_section(ui, doc, &design, &sel, now, t, &mut self.pending);
            super::points::section(ui, doc, &design, t, &mut self.pending);
            super::geometry::sections(ui, doc, &design, &sel, now, t, &mut self.pending);
            super::repeat::section(ui, doc, &design, &sel, now, t);
            super::picture::sections(ui, doc, &design, &sel, now, t, &mut self.pending);
            super::pen::section(ui, &design, &sel, pen_speed, t, &mut self.pending);
            arrange_section(ui, &design, &sel, t, &mut self.pending);
            super::ops::rhinestone_section(ui, doc, &design, &sel, now, t);
        }
        super::symmetry::section(ui, doc, &design, now, t, &mut self.pending);
        super::templates::section(ui, doc, &design, now, t, &mut self.pending);
        if !design.shapes.is_empty() {
            super::layout::nest_section(ui, doc, &design, revision, nesting, now, t, &mut self.pending);
        }
        layers_section(ui, doc, &design, now, t);
        mat_section(ui, doc, &design, now, t);
    }
}

/// What the Cut panel says about cutting a design: its job, or what stands in the way of it,
/// whether it cuts anything, what it does, and the shapes past the edge of the material.
struct CutSummary {
    job: Result<Vec<crate::cutter::Stage>, String>,
    cuts: bool,
    what: String,
    off: Vec<u64>,
}

impl CutSummary {
    fn of(design: &Design, layout: &crate::layout::LayoutSettings, blade: &crate::cutter::gpgl::CutSettings) -> Self {
        let job = crate::design::print::check_cut(design, layout).and_then(|()| crate::design::sticker::jobs(design, layout, blade));
        if job.is_err() {
            return Self { job, cuts: false, what: String::new(), off: Vec::new() };
        }
        let shown = crate::design::sticker::as_cut(design, layout);
        let cuts = crate::design::cut::steps(&shown).iter().any(|(s, _)| *s == crate::design::cut::Step::Cut);
        Self { job, cuts, what: crate::design::cut::describe(&shown), off: crate::design::cut::off_material(design) }
    }
}

/// Where the selection is, its size, turn and colour, and the settings of its kind of shape.
fn selection_section(ui: &mut Ui, doc: &mut Doc, design: &Design, sel: &[u64], now: f64, t: &Tokens, pending: &mut Vec<String>) {
    let Some(b) = design.bounds(sel) else { return };
    let single = match sel {
        [id] => design.get(*id).cloned(),
        _ => None,
    };
    let title = match &single {
        Some(s) => s.name.clone(),
        None if design.units(sel).len() == 1 => format!("Group of {}", sel.len()),
        None => format!("{} shapes", sel.len()),
    };
    let inches = design.inches;
    craft_ui::section(ui, "design_selection", &title, true, |ui| {
        if let Some(s) = &single {
            let mut name = s.name.clone();
            row(ui, "Name", t, |ui| {
                if ui.add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY)).changed() {
                    let id = s.id;
                    doc.edit_design("design.name", now, |d| {
                        if let Some(s) = d.get_mut(id) {
                            s.name = name.clone();
                        }
                    });
                }
            });
        }
        // Position: the top-left of the box around the selection.
        row(ui, "Position", t, |ui| {
            if let Some(x) = length(ui, b.x0, inches, -5000.0) {
                doc.edit_design("design.x", now, |d| d.move_by(sel, x - b.x0, 0.0));
            }
            if let Some(y) = length(ui, b.y0, inches, -5000.0) {
                doc.edit_design("design.y", now, |d| d.move_by(sel, 0.0, y - b.y0));
            }
        });
        // Size: a single shape's own width and height (before it's turned); the whole box
        // for several.
        let (w, h) = single.as_ref().map_or((b.w(), b.h()), Shape::size);
        let keep = !doc.view.free_size;
        let is_line = single.as_ref().is_some_and(|s| matches!(s.kind, Kind::Line { .. }));
        row(ui, "Size", t, |ui| {
            let mut changed = None;
            if let Some(nw) = length(ui, w, inches, crate::design::MIN_SIZE_MM) {
                let f = if w > 1e-9 { nw / w } else { 1.0 };
                changed = Some((f, if keep { f } else { 1.0 }));
            }
            // Only a little gap between the height and the lock, so the lock's right-hand edge
            // lines up with the rows' (its button has room round its icon): with the usual
            // gap the row is wider than the inspector.
            ui.spacing_mut().item_spacing.x = 2.0;
            if !is_line && let Some(nh) = length(ui, h, inches, crate::design::MIN_SIZE_MM) {
                let f = if h > 1e-9 { nh / h } else { 1.0 };
                changed = Some((if keep { f } else { 1.0 }, f));
            }
            let icon = if keep { "lock" } else { "lock-open" };
            let tip = if keep { "Width and height change together" } else { "Width and height change on their own" };
            if craft_ui::icon_button(ui, icon, &Tip::new(tip), keep).clicked() {
                doc.view.free_size = keep;
            }
            if let Some((fx, fy)) = changed {
                match &single {
                    Some(s) => {
                        let id = s.id;
                        doc.edit_design("design.size", now, |d| {
                            if let Some(s) = d.get_mut(id) {
                                s.set_size(w * fx, h * fy);
                            }
                        });
                    }
                    None => doc.edit_design("design.size", now, |d| d.scale_about(sel, (b.x0, b.y0), fx, fy)),
                }
            }
        });
        if let Some(s) = &single {
            let mut turn = s.rotation;
            let r = row(ui, "Turn", t, |ui| ui.add(egui::DragValue::new(&mut turn).speed(0.5).range(-360.0..=360.0).max_decimals(1).suffix("°")));
            if r.changed() {
                let id = s.id;
                doc.edit_design("design.turn", now, |d| {
                    if let Some(s) = d.get_mut(id) {
                        s.rotation = turn.rem_euclid(360.0);
                    }
                });
            }
            match &s.kind {
                Kind::Text(text) => text_settings(ui, doc, s.id, text, inches, now, t, pending),
                _ => kind_settings(ui, doc, s, inches, now, t),
            }
        } else {
            super::textpath::put_button(ui, design, sel, pending);
        }
        super::list::button(ui, design, sel, pending);
        // A picture prints as it is: no action, and colours of its own.
        if single.as_ref().is_some_and(|s| matches!(s.kind, Kind::Image(_))) {
            return;
        }
        super::ops::op_row(ui, doc, design, sel, now, t);
        // Colour: of every selected shape at once.
        let colour = single.as_ref().or_else(|| sel.first().and_then(|i| design.get(*i))).map_or([0; 3], |s| s.colour);
        let mut c = colour;
        row(ui, "Colour", t, |ui| {
            if egui::color_picker::color_edit_button_srgb(ui, &mut c).changed() {
                doc.edit_design("design.colour", now, |d| {
                    for s in d.shapes.iter_mut().filter(|s| sel.contains(&s.id)) {
                        s.colour = c;
                    }
                });
            }
        });
        super::print::print_row(ui, doc, design, sel, now, t, pending);
        super::pages::page_row(ui, doc, design, sel, now, t);
    });
}

/// Settings only some shapes have: a rectangle's corners, a polygon's sides, a star's points.
fn kind_settings(ui: &mut Ui, doc: &mut Doc, s: &Shape, inches: bool, now: f64, t: &Tokens) {
    let id = s.id;
    let mut kind = s.kind.clone();
    let changed = match &mut kind {
        Kind::Rect { w, h, corner } => {
            let max = w.min(*h) / 2.0;
            row(ui, "Corners", t, |ui| length(ui, *corner, inches, 0.0)).map(|c| *corner = c.min(max)).is_some()
        }
        Kind::Polygon { sides, .. } => row(ui, "Sides", t, |ui| ui.add(egui::DragValue::new(sides).range(3..=24).speed(0.05))).changed(),
        Kind::Star { points, inner, .. } => {
            let a = row(ui, "Points", t, |ui| ui.add(egui::DragValue::new(points).range(3..=24).speed(0.05))).changed();
            let mut depth = *inner * 100.0;
            let b = row(ui, "Inner", t, |ui| ui.add(egui::DragValue::new(&mut depth).range(5.0..=95.0).speed(0.5).suffix("%")))
                .on_hover_text("How far out the inner corners are")
                .changed();
            *inner = depth / 100.0;
            a || b
        }
        Kind::Figure(f) => super::library::figure_settings(ui, f, t),
        _ => false,
    };
    if changed {
        doc.edit_design("design.kind", now, |d| {
            if let Some(s) = d.get_mut(id) {
                s.kind = kind;
            }
        });
    }
}

/// A piece of text's words, font and spacing.
#[allow(clippy::too_many_arguments)]
fn text_settings(ui: &mut Ui, doc: &mut Doc, id: u64, text: &Text, inches: bool, now: f64, t: &Tokens, pending: &mut Vec<String>) {
    let mut new = text.clone();
    let mut key = "design.text";
    let edit_id = ui.make_persistent_id(("design_text", id));
    let out = egui::TextEdit::multiline(&mut new.text).id(edit_id).desired_rows(2).desired_width(f32::INFINITY).hint_text("Type here").show(ui);
    crate::app::access::name(&out.response, "Words");
    if doc.view.edit_text {
        // Just added, or double-clicked: ready to type over.
        doc.view.edit_text = false;
        let mut state = out.state.clone();
        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(new.text.chars().count()));
        state.cursor.set_char_range(Some(all));
        state.store(ui.ctx(), edit_id);
        out.response.request_focus();
    }
    ui.add_space(space::XS);
    let laid = text.laid();
    if row(ui, "Font", t, |ui| font_picker(ui, "design_font", &mut new.font)) {
        key = "design.font";
    }
    if laid.missing {
        super::super::inspector::warning(ui, &format!("{} isn't installed here, so {} stands in for it.", text.font, text::FALLBACK), t);
    }
    if laid.single_line {
        note(ui, "A single-line font: each letter is a few strokes for a pen to draw (Action: Draw with a pen), not an outline to cut out.", t);
    }
    let family = if laid.missing { text::FALLBACK } else { text.font.as_str() };
    let (has_bold, has_italic) = text::styles(family);
    row(ui, "Style", t, |ui| {
        ui.add_enabled_ui(has_bold || new.bold, |ui| {
            let tip = if has_bold { "Bold" } else { "Bold (this font has none)" };
            if craft_ui::icon_button(ui, "bold", &Tip::new(tip), new.bold).clicked() {
                new.bold = !new.bold;
                key = "design.font";
            }
        });
        ui.add_enabled_ui(has_italic || new.italic, |ui| {
            let tip = if has_italic { "Italic" } else { "Italic (this font has none)" };
            if craft_ui::icon_button(ui, "italic", &Tip::new(tip), new.italic).clicked() {
                new.italic = !new.italic;
                key = "design.font";
            }
        });
        ui.separator();
        for a in TextAlign::ALL {
            if craft_ui::icon_button(ui, a.icon(), &Tip::new(a.label()), new.align == a).clicked() {
                new.align = a;
                key = "design.align";
            }
        }
    });
    if let Some(size) = row(ui, "Font size", t, |ui| length(ui, new.size, inches, 1.0)) {
        new.size = size;
        key = "design.font_size";
    }
    row(ui, "Spacing", t, |ui| {
        let unit = if inches { MM_PER_INCH } else { 1.0 };
        let mut letter = new.letter / unit;
        let r = ui
            .add_sized(
                vec2(96.0, ui.spacing().interact_size.y),
                egui::DragValue::new(&mut letter)
                    .speed(if inches { 0.005 } else { 0.1 })
                    .max_decimals(if inches { 3 } else { 2 })
                    .range(-20.0 / unit..=100.0 / unit)
                    .suffix(if inches { " in" } else { " mm" }),
            )
            .on_hover_text("Space added between letters");
        if r.changed() {
            new.letter = letter * unit;
            key = "design.letter";
        }
        let r = ui
            .add(egui::DragValue::new(&mut new.line).speed(0.01).range(0.5..=4.0).max_decimals(2).suffix("×"))
            .on_hover_text("Space between lines, as a multiple of the font's own");
        if r.changed() {
            key = "design.line";
        }
    });
    if new.path.is_some() {
        if let Some(k) = super::textpath::rows(ui, &laid, &mut new, t, pending) {
            key = k;
        }
    } else {
        let r = row(ui, "Curve", t, |ui| {
            ui.add(egui::DragValue::new(&mut new.curve).speed(1.0).range(-text::MAX_CURVE..=text::MAX_CURVE).max_decimals(0).suffix("°"))
                .on_hover_text(
                    "Bends the text round a circle: more than 0 arches it up, less than 0 sags it down. 360° goes all the way round. \
                     To set it along another shape's outline, select the two and choose Put the text on the path.",
                )
        });
        if r.changed() {
            key = "design.curve";
        }
    }
    if new != *text {
        doc.edit_design(key, now, |d| d.set_text(id, new));
    }
    ui.horizontal_wrapped(|ui| {
        if craft_ui::button_with_icon(ui, Some("ungroup"), "Into letters", Variant::Secondary)
            .on_hover_text("A shape for each letter, grouped, to move about on their own")
            .clicked()
        {
            pending.push("design.text_to_letters".into());
        }
        if craft_ui::button_with_icon(ui, Some("spline"), "Into a shape", Variant::Secondary)
            .on_hover_text("An outline that no longer changes with the font")
            .clicked()
        {
            pending.push("design.text_to_shape".into());
        }
    });
}

/// Every installed font family, to search through. `salt` tells pickers apart.
pub(super) fn font_picker(ui: &mut Ui, salt: &str, font: &mut String) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(salt).selected_text(font.as_str()).width(ui.available_width()).height(360.0).show_ui(ui, |ui| {
        let filter_id = ui.make_persistent_id("design_font_filter");
        let mut filter: String = ui.data_mut(|d| d.get_temp(filter_id)).unwrap_or_default();
        let r = ui.add(egui::TextEdit::singleline(&mut filter).hint_text("Search fonts").desired_width(f32::INFINITY));
        if ui.memory(|m| m.focused().is_none()) {
            r.request_focus();
        }
        ui.data_mut(|d| d.insert_temp(filter_id, filter.clone()));
        let needle = filter.to_lowercase();
        let matches: Vec<&String> = text::families().iter().filter(|f| needle.is_empty() || f.to_lowercase().contains(&needle)).collect();
        if matches.is_empty() {
            ui.label("No fonts match.");
        }
        let row_h = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical().max_height(300.0).show_rows(ui, row_h, matches.len(), |ui, range| {
            for f in matches.get(range).unwrap_or_default() {
                if ui.selectable_label(*f == font, f.as_str()).clicked() {
                    font.clone_from(f);
                    changed = true;
                }
            }
        });
    });
    changed
}

/// Lining up, spacing out, and putting in front or behind.
fn arrange_section(ui: &mut Ui, design: &Design, sel: &[u64], t: &Tokens, pending: &mut Vec<String>) {
    let units = design.units(sel).len();
    craft_ui::section(ui, "design_arrange", "Arrange", true, |ui| {
        if units < 2 {
            note(ui, "A single shape or group lines up with the material.", t);
        }
        ui.horizontal_wrapped(|ui| {
            let icons = [
                (Align::Left, "align-start-vertical"),
                (Align::Centre, "align-center-vertical"),
                (Align::Right, "align-end-vertical"),
                (Align::Top, "align-start-horizontal"),
                (Align::Middle, "align-center-horizontal"),
                (Align::Bottom, "align-end-horizontal"),
            ];
            for (a, icon) in icons {
                if craft_ui::icon_button(ui, icon, &Tip::new(a.label()), false).clicked() {
                    pending.push(a.command().into());
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(units >= 3, |ui| {
                if craft_ui::icon_button(ui, "align-horizontal-distribute-center", &Tip::new("Space evenly across"), false).clicked() {
                    pending.push("design.distribute_across".into());
                }
                if craft_ui::icon_button(ui, "align-vertical-distribute-center", &Tip::new("Space evenly down"), false).clicked() {
                    pending.push("design.distribute_down".into());
                }
            });
            ui.separator();
            if craft_ui::icon_button(ui, "bring-to-front", &Tip::new("Bring to front"), false).clicked() {
                pending.push("design.front".into());
            }
            if craft_ui::icon_button(ui, "arrow-up", &Tip::new("Bring forward").shortcut("Ctrl+]"), false).clicked() {
                pending.push("design.forward".into());
            }
            if craft_ui::icon_button(ui, "arrow-down", &Tip::new("Send backward").shortcut("Ctrl+["), false).clicked() {
                pending.push("design.backward".into());
            }
            if craft_ui::icon_button(ui, "send-to-back", &Tip::new("Send to back"), false).clicked() {
                pending.push("design.back".into());
            }
        });
    });
}

/// Every shape, the topmost first, with groups together: to select, hide and lock.
fn layers_section(ui: &mut Ui, doc: &mut Doc, design: &Design, now: f64, t: &Tokens) {
    craft_ui::section(ui, "design_layers", "Layers", true, |ui| {
        if design.shapes.is_empty() {
            note(ui, "Shapes you add are listed here, the topmost first.", t);
            return;
        }
        let shift = ui.input(|i| i.modifiers.shift || i.modifiers.command);
        // Looked up rather than searched for on each row: a design can have thousands of
        // shapes, all of them selected.
        let mut chosen: HashSet<u64> = doc.view.selection.iter().copied().collect();
        let mut groups: HashMap<u64, Vec<&Shape>> = HashMap::new();
        for s in design.shapes.iter().rev() {
            if let Some(g) = s.group {
                groups.entry(g).or_default().push(s);
            }
        }
        let mut seen_groups = HashSet::new();
        for s in design.shapes.iter().rev() {
            match s.group {
                Some(g) if !seen_groups.insert(g) => {}
                Some(g) => {
                    let members = groups.remove(&g).unwrap_or_default();
                    let ids: Vec<u64> = members.iter().map(|m| m.id).collect();
                    let selected = ids.iter().all(|i| chosen.contains(i));
                    if layer_row(ui, None, "Group", 0.0, selected, t).clicked() {
                        select(doc, &ids, shift);
                        chosen = doc.view.selection.iter().copied().collect();
                    }
                    for m in members {
                        layer_shape(ui, doc, m, design, &mut chosen, 16.0, shift, now, t);
                    }
                }
                None => layer_shape(ui, doc, s, design, &mut chosen, 0.0, shift, now, t),
            }
        }
    });
}

fn select(doc: &mut Doc, ids: &[u64], add: bool) {
    if add {
        if ids.iter().all(|i| doc.view.selection.contains(i)) {
            doc.view.selection.retain(|i| !ids.contains(i));
        } else {
            doc.view.selection.extend(ids.iter().filter(|i| !doc.view.selection.contains(i)).copied().collect::<Vec<_>>());
        }
    } else {
        doc.view.selection = ids.to_vec();
    }
}

/// `chosen`: the selection, as a set, kept up to date with it.
#[allow(clippy::too_many_arguments)]
fn layer_shape(ui: &mut Ui, doc: &mut Doc, s: &Shape, design: &Design, chosen: &mut HashSet<u64>, indent: f32, shift: bool, now: f64, t: &Tokens) {
    let selected = chosen.contains(&s.id);
    let id = s.id;
    ui.horizontal(|ui| {
        let resp = layer_row(ui, Some(s.colour), &s.name, indent, selected, t);
        if s.attach.is_some() {
            let r = Rect::from_min_size(egui::pos2(resp.rect.right() - 20.0, resp.rect.center().y - 7.0), vec2(14.0, 14.0));
            craft_ui::icons::paint(ui, r, "link", t.text_muted);
        }
        let resp = if s.attach.is_some() { resp.on_hover_text("Attached: cut where it is on the mat") } else { resp };
        if resp.clicked() && !s.hidden && !s.locked {
            select(doc, &design.with_groups(&[id]), shift);
            *chosen = doc.view.selection.iter().copied().collect();
        }
        let mut toggles = |ui: &mut Ui, icon: &str, tip: &str, on: bool, f: fn(&mut Shape)| {
            if craft_ui::icon_button(ui, icon, &Tip::new(tip), on).clicked() {
                doc.edit_design("", now, |d| {
                    if let Some(s) = d.get_mut(id) {
                        f(s);
                    }
                });
            }
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (lock, lock_tip) =
                if s.locked { ("lock", "Unlock: let it be selected and moved") } else { ("lock-open", "Lock: leave it where it is") };
            toggles(ui, lock, lock_tip, s.locked, |s| s.locked = !s.locked);
            let (eye, eye_tip) = if s.hidden { ("eye-off", "Show") } else { ("eye", "Hide: leave it out of the cut") };
            toggles(ui, eye, eye_tip, s.hidden, |s| s.hidden = !s.hidden);
        });
    });
}

/// One row of the layers list: a colour swatch (none for a group) and a name.
fn layer_row(ui: &mut Ui, colour: Option<[u8; 3]>, name: &str, indent: f32, selected: bool, t: &Tokens) -> egui::Response {
    let w = (ui.available_width() - 2.0 * (t.density.tool_size() + space::XS)).max(80.0);
    let (r, resp) = ui.allocate_exact_size(vec2(w, t.control_height()), Sense::click());
    crate::app::access::choice(&resp, selected, name);
    let p = ui.painter();
    if selected {
        p.rect_filled(r, 4.0, t.accent_soft);
    } else if resp.hovered() {
        p.rect_filled(r, 4.0, t.hover);
    }
    let mut x = r.left() + space::XS + indent;
    match colour {
        Some([red, g, b]) => {
            let sw = Rect::from_min_size(egui::pos2(x, r.center().y - 7.0), vec2(14.0, 14.0));
            p.rect(sw, 3.0, Color32::from_rgb(red, g, b), Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
        }
        None => {
            craft_ui::icons::paint(ui, Rect::from_min_size(egui::pos2(x, r.center().y - 7.0), vec2(14.0, 14.0)), "group", t.text_muted);
        }
    }
    x += 14.0 + space::SM;
    let colour = if selected { t.accent_text } else { t.text };
    ui.painter().with_clip_rect(r).text(egui::pos2(x, r.center().y), Align2::LEFT_CENTER, name, craft_ui::fonts::regular(type_size::BODY), colour);
    resp
}

/// The mat, or the roll, the material on it, the units and snapping.
fn mat_section(ui: &mut Ui, doc: &mut Doc, design: &Design, now: f64, t: &Tokens) {
    let roll = design.mat == Mat::None;
    // How big the material can be: the mat, or as much as the cutter feeds from the roll.
    let (mw, mh) = if roll { crate::design::mats::roll_limits() } else { design.mat_size() };
    craft_ui::section(ui, "design_mat", "Mat", design.shapes.is_empty(), |ui| {
        row(ui, "Mat", t, |ui| {
            let mats = [Mat::Mat12x12, Mat::Mat12x24, Mat::None];
            let mut i = mats.iter().position(|m| *m == design.mat).unwrap_or(0);
            if craft_ui::segmented(ui, &mut i, &["12 × 12 in", "12 × 24 in", "Roll"]).changed() {
                let mat = mats.get(i).copied().unwrap_or_default();
                doc.edit_design("", now, |d| d.set_mat(mat));
                doc.view.fit_next = true;
            }
        });
        row(ui, "Material", t, |ui| {
            let sizes: Vec<(&str, f64, f64)> = if roll {
                crate::design::mats::ROLL_SIZES.to_vec()
            } else {
                MATERIAL_SIZES.iter().copied().filter(|(_, w, h)| *w <= mw + 0.01 && *h <= mh + 0.01).collect()
            };
            let current = sizes
                .iter()
                .find(|(_, w, h)| (w - design.material.w).abs() < 0.05 && (h - design.material.h).abs() < 0.05)
                .map_or("Custom", |(n, _, _)| *n);
            egui::ComboBox::from_id_salt("design_material").selected_text(current).show_ui(ui, |ui| {
                for (name, w, h) in &sizes {
                    if ui.selectable_label(current == *name, *name).clicked() {
                        let (w, h) = (*w, *h);
                        doc.edit_design("", now, |d| (d.material.w, d.material.h) = (w, h));
                    }
                }
            });
        });
        row(ui, "", t, |ui| {
            if let Some(w) = length(ui, design.material.w, design.inches, 10.0) {
                doc.edit_design("design.material", now, |d| d.material.w = w.min(mw));
            }
            if let Some(h) = length(ui, design.material.h, design.inches, 10.0) {
                doc.edit_design("design.material", now, |d| d.material.h = h.min(mh));
            }
        });
        if roll {
            let most = format!("{} × {}", crate::design::length_text(mw, design.inches), crate::design::length_text(mh, design.inches));
            note(ui, &format!("Fed in from the roll with no mat, square against the guide, up to {most}. The canvas is as long as the material."), t);
        } else {
            note(ui, "Put the material in the mat's top-left corner, where the cutter starts.", t);
        }
        super::layout::tiling_rows(ui, doc, design, now, t);
        if let Some(n) = super::pages::rows(ui, design, t) {
            doc.edit_design("", now, |d| d.pages = n);
            doc.view.fit_next = true;
        }
        row(ui, "Units", t, |ui| {
            let mut i = usize::from(design.inches);
            if craft_ui::segmented(ui, &mut i, &["mm", "in"]).changed() {
                doc.edit_design("", now, |d| d.inches = i == 1);
            }
        });
        let mut snap = design.snap;
        if ui.checkbox(&mut snap, "Snap to the grid, guides and other shapes").on_hover_text("Hold Alt while dragging to place freely.").changed() {
            doc.edit_design("", now, |d| d.snap = snap);
        }
        super::guides::mat_rows(ui, doc, design, now, t);
        let fit = if roll { "Fit the roll in the window" } else { "Fit the mat in the window" };
        if craft_ui::button(ui, fit, Variant::Ghost).clicked() {
            doc.view.fit_next = true;
        }
    });
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use egui::accesskit::{Action, ActionRequest, Node, NodeId, Role, Toggled, TreeId, TreeUpdate};
    use egui::{Event, Pos2};

    use super::super::super::{INSPECTOR_W, TOP_BAR_H};
    use super::*;
    use crate::design::geom::El;
    use crate::design::picture::{self, Picture};
    use crate::design::template::{Templates, Which};
    use crate::design::{Op, Shape};

    /// A laptop's window, the inspector down its right-hand side.
    const SCREEN: (f32, f32) = (1400.0, 1000.0);

    /// The inspector's inside, left to right: where every section's controls have to fit.
    fn inside() -> (f64, f64) {
        (f64::from(SCREEN.0 - INSPECTOR_W + space::MD), f64::from(SCREEN.0 - space::MD))
    }

    /// The app drawn a frame at a time with the screen reader's tree on, to read back where
    /// every control is.
    struct Window {
        ctx: egui::Context,
        app: App,
        time: f64,
        /// Every section looked in.
        sections: std::collections::BTreeSet<String>,
    }

    impl Window {
        fn new() -> Self {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let app = App::new(&ctx, Vec::new());
            Self { ctx, app, time: 0.0, sections: Default::default() }
        }

        fn frame(&mut self, events: Vec<Event>) -> TreeUpdate {
            self.time += 0.05;
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(SCREEN.0, SCREEN.1));
            let input = egui::RawInput { screen_rect: Some(screen), time: Some(self.time), events, ..Default::default() };
            let app = &mut self.app;
            let mut out = self.ctx.run_ui(input, |ui| app.draw(ui));
            out.textures_delta.clear();
            // Keep the test from saving anyone's settings.
            self.app.settings_changed_at = None;
            out.platform_output.accesskit_update.expect("the screen reader's tree")
        }

        fn run(&mut self, commands: &[&str]) {
            for c in commands {
                self.app.pending.push((*c).into());
                self.frame(Vec::new());
            }
            self.frame(Vec::new());
        }

        /// The design, made again by `f` from a new one, in inches or millimetres, with what
        /// `f` returns selected, in the Design step.
        fn design(&mut self, inches: bool, f: impl FnOnce(&mut Design) -> Vec<u64>) {
            if self.app.doc().and_then(Doc::design).is_none() {
                self.run(&["file.new_design"]);
            }
            self.run(&["mode.cards"]);
            let mut sel = Vec::new();
            if let Some(d) = self.app.doc_mut() {
                d.edit_design("", 0.0, |d| {
                    *d = Design { inches, ..Design::default() };
                    sel = f(d);
                });
                d.view.selection = sel;
                d.view.points = None;
                d.view.edit_text = false;
            }
            self.template(Which::default());
        }

        /// The Templates section making `which`.
        fn template(&mut self, which: Which) {
            self.ctx.data_mut(|d| d.insert_temp(super::super::templates::settings_id(), Templates { which, ..Templates::default() }));
            self.frame(Vec::new());
        }

        /// Click every closed section's heading, as a screen reader would, until they're all
        /// open. A heading says whether it's open as it was before the frame's click, and one
        /// opened moves those below it, so each click is looked at a frame later.
        fn open_every_section(&mut self) {
            let mut clicks = Vec::new();
            for _ in 0..40 {
                self.frame(clicks);
                let tree = self.frame(Vec::new());
                clicks = tree
                    .nodes
                    .iter()
                    .filter(|(_, n)| heading(n) && n.toggled() == Some(Toggled::False))
                    .map(|(id, _)| {
                        Event::AccessKitActionRequest(ActionRequest {
                            action: Action::Click,
                            target_tree: TreeId::ROOT,
                            target_node: *id,
                            data: None,
                        })
                    })
                    .collect();
                if clicks.is_empty() {
                    return;
                }
            }
            panic!("sections close again as soon as they're opened");
        }

        /// With every section open, each thing in the inspector that's wider than its inside,
        /// `what` being shown: the first, and each after it that's wider still (what comes
        /// after something too wide is pushed out with it). Each is said with the section
        /// it's in.
        fn too_wide(&mut self, what: &str) -> Vec<(String, String)> {
            self.open_every_section();
            let tree = self.frame(Vec::new());
            let nodes: HashMap<NodeId, &Node> = tree.nodes.iter().map(|(id, n)| (*id, n)).collect();
            let (left, right) = inside();
            // Controls and text, top to bottom: not what holds them, as wide as the widest
            // thing in it.
            let mut shown: Vec<(&Node, egui::accesskit::Rect)> = tree
                .nodes
                .iter()
                .filter(|(_, n)| !matches!(n.role(), Role::GenericContainer | Role::Group | Role::ScrollBar | Role::Window | Role::Pane))
                .filter_map(|(_, n)| Some((n, n.bounds()?)))
                .filter(|(_, b)| b.x0 >= left - 1.0 && b.y0 >= f64::from(TOP_BAR_H))
                .collect();
            shown.sort_by(|(_, a), (_, b)| (a.y0, a.x0).partial_cmp(&(b.y0, b.x0)).unwrap_or(std::cmp::Ordering::Equal));
            let (mut edge, mut section) = (right + 0.5, "Above the sections".to_owned());
            let mut found = Vec::new();
            for (n, b) in shown {
                if heading(n) {
                    self.sections.insert(name(n, &nodes));
                    section = format!("In the \"{}\" section", name(n, &nodes));
                    continue;
                }
                // A heading is as wide as it's given, and so is text wrapped onto more lines
                // than one: they only show what something else pushed out.
                let wrapped = matches!(n.role(), Role::Label | Role::TextRun) && (n.role() == Role::TextRun || b.height() > 24.0);
                if b.x1 > edge && !wrapped {
                    let thing = format!("{section}, {:?} {:?} reaches {:.1} px past the edge", n.role(), name(n, &nodes), b.x1 - right);
                    found.push((thing, what.to_owned()));
                    edge = b.x1;
                }
            }
            found
        }
    }

    /// A section's heading: a toggle as wide as the inspector, at its left.
    fn heading(n: &Node) -> bool {
        n.role() == Role::Button && n.toggled().is_some() && n.bounds().is_some_and(|b| (b.x0 - inside().0).abs() < 1.0 && b.width() > 200.0)
    }

    fn name(n: &Node, nodes: &HashMap<NodeId, &Node>) -> String {
        let own = |n: &Node| n.label().or(n.value()).map(str::to_owned);
        own(n).or_else(|| n.labelled_by().iter().find_map(|l| nodes.get(l).and_then(|l| own(l)))).unwrap_or_default()
    }

    fn photo() -> Shape {
        let img = image::RgbaImage::from_fn(120, 80, |x, y| {
            image::Rgba(if (x / 20 + y / 20) % 2 == 0 { [200, 40, 40, 255] } else { [250, 250, 250, 255] })
        });
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        picture::shape(Picture::from_bytes(png).unwrap(), "Photo")
    }

    fn basic(b: Basic) -> Shape {
        Shape::new(b.kind(), (100.0, 100.0))
    }

    /// A design made for a test, returning what's selected.
    type Make = fn(&mut Design) -> Vec<u64>;
    /// A design made to cut.
    type MakeToCut = fn(&mut Design);

    fn pen_line() -> Shape {
        let mut s = Shape::from_path(&[El::Move((20.0, 20.0)), El::Line((60.0, 40.0)), El::Cubic((80.0, 50.0), (90.0, 70.0), (70.0, 90.0))], "Line");
        s.op = Op::Draw;
        s
    }

    /// Nothing in the inspector is wider than its inside, whatever's selected and whichever
    /// sections are open, with every template, in every step, in millimetres and inches:
    /// something wider pushes the whole inspector out past the window's edge.
    #[test]
    fn nothing_in_the_inspector_is_wider_than_it() {
        let mut w = Window::new();
        let mut found = Vec::new();
        let selections: [(&str, Make); 11] = [
            ("an empty design", |_| Vec::new()),
            ("nothing selected", |d| {
                d.add(basic(Basic::Heart));
                Vec::new()
            }),
            ("a shape", |d| vec![d.add(basic(Basic::Star))]),
            ("a square", |d| vec![d.add(basic(Basic::Square))]),
            ("text", |d| vec![d.add(Shape::new(Kind::Text(Text::new("Text")), (100.0, 100.0)))]),
            ("a picture", |d| vec![d.add(photo())]),
            ("a group", |d| {
                let all = vec![d.add(basic(Basic::Heart)), d.add(basic(Basic::Square))];
                d.group(&all);
                all
            }),
            ("a pen line", |d| vec![d.add(pen_line())]),
            ("several shapes", |d| vec![d.add(basic(Basic::Heart)), d.add(basic(Basic::Circle)), d.add(pen_line())]),
            ("a shape that prints", |d| {
                let id = d.add(basic(Basic::Heart));
                if let Some(s) = d.get_mut(id) {
                    s.print = true;
                }
                vec![id]
            }),
            ("a shape that prints, on two pages", |d| {
                d.pages = 2;
                let id = d.add(basic(Basic::Hexagon));
                if let Some(s) = d.get_mut(id) {
                    s.print = true;
                }
                vec![id]
            }),
        ];
        // To cut: each way of cutting a shape, by colour, from a roll, printed first, in tiles
        // and on pages.
        let cuts: [(&str, MakeToCut); 6] = [
            ("shapes cut, scored, drawn and perforated", |d| {
                let mut ops = [Op::Cut, Op::Score, Op::Draw, Op::Perforate { cut: 5.0, gap: 1.0 }].into_iter();
                for b in [Basic::Star, Basic::Line, Basic::Heart, Basic::Circle] {
                    let id = d.add(basic(b));
                    if let (Some(s), Some(op)) = (d.get_mut(id), ops.next()) {
                        s.op = op;
                    }
                }
            }),
            ("a mat for each colour", |d| {
                let a = d.add(basic(Basic::Star));
                let b = d.add(basic(Basic::Heart));
                if let Some(s) = d.get_mut(b) {
                    s.colour = [200, 30, 30];
                }
                d.by_colour = true;
                d.move_by(&[a], -60.0, 0.0);
            }),
            ("a roll", |d| {
                d.add(basic(Basic::Star));
                d.mat = Mat::None;
            }),
            ("printed, then cut out", |d| {
                let id = d.add(photo());
                d.add(basic(Basic::Heart));
                if let Some(s) = d.get_mut(id) {
                    s.print = true;
                }
            }),
            ("in tiles", |d| {
                let id = d.add(basic(Basic::Square));
                if let Some(s) = d.get_mut(id) {
                    s.set_size(500.0, 500.0);
                }
                d.tiling.on = true;
            }),
            ("on two pages", |d| {
                d.add(basic(Basic::Star));
                d.pages = 2;
            }),
        ];
        for inches in [false, true] {
            let units = if inches { "in inches" } else { "in mm" };
            for (what, make) in selections {
                w.design(inches, make);
                found.extend(w.too_wide(&format!("Design step, {what}, {units}")));
            }
            // Each template, and those that use a picture with one selected.
            w.design(inches, |_| Vec::new());
            for which in Which::ALL {
                w.template(which);
                found.extend(w.too_wide(&format!("Design step, the {} template, {units}", which.label())));
            }
            w.design(inches, |d| vec![d.add(photo())]);
            for which in [Which::Jigsaw, Which::PopUp, Which::ShadowBox, Which::LifeCounter] {
                w.template(which);
                found.extend(w.too_wide(&format!("Design step, the {} template over a picture, {units}", which.label())));
            }
            // Moving a shape's points.
            w.design(inches, |d| vec![d.add(basic(Basic::Heart))]);
            w.run(&["design.edit_points"]);
            found.extend(w.too_wide(&format!("Design step, moving a heart's points, {units}")));
            for (what, make) in cuts {
                w.design(inches, |d| {
                    make(d);
                    Vec::new()
                });
                w.run(&["mode.cut"]);
                found.extend(w.too_wide(&format!("Cut step, {what}, {units}")));
            }
            // The material it's cut from: none, one that comes with the app, one of those
            // changed, and one of your own with a long name.
            let built_in = crate::materials::library(&[]).remove(0);
            let own = crate::materials::Material { id: "own-1".into(), name: "Glitter card from the craft shop in town".into(), ..built_in.clone() };
            for (what, id, mine) in [
                ("no material", None, Vec::new()),
                ("a material", Some(built_in.id.clone()), Vec::new()),
                ("a material changed", Some(built_in.id.clone()), vec![built_in.clone()]),
                ("a material of your own", Some(own.id.clone()), vec![own.clone()]),
            ] {
                w.app.settings.materials = mine;
                w.app.settings.cut_material = None;
                w.design(inches, |d| {
                    d.add(basic(Basic::Star));
                    d.cut_material = id;
                    Vec::new()
                });
                w.run(&["mode.cut"]);
                found.extend(w.too_wide(&format!("Cut step, {what}, {units}")));
            }
            w.app.settings.materials = Vec::new();
            w.app.settings.cut_material = None;
            // To print: a page, pages, and a sticker sheet.
            for (what, pages, stickers) in [("a picture", 1, false), ("two pages", 2, false), ("a sticker sheet", 1, true)] {
                w.design(inches, |d| {
                    let id = d.add(photo());
                    if let Some(s) = d.get_mut(id) {
                        s.print = true;
                    }
                    d.pages = pages;
                    d.stickers = stickers.then(Default::default);
                    Vec::new()
                });
                w.run(&["mode.print"]);
                found.extend(w.too_wide(&format!("Print step, {what}, {units}")));
            }
        }
        // Every section was looked in, open.
        let every = [
            "Arrange",
            "Combine",
            "Contour",
            "Draw it with the pen",
            "Layers",
            "Layers of vinyl, a colour each",
            "Mat",
            "Nesting",
            "Offset",
            "Picture",
            "Points",
            "Repeat",
            "Rhinestone template",
            "Seam allowance",
            "Stencil",
            "Symmetry",
            "Templates",
            "Trace a cut outline",
            "Warp",
            // The Cut step.
            "Advanced",
            "Blade",
            "Calibration",
            "Cut history",
            "Cutter",
            "Folds",
            "Layering",
            "Material",
            "Pen",
            "Stock",
            "The design",
            "Tool holders",
            "Weeding",
            // The Print step.
            "Printer",
            "Registration marks",
            "Sticker sheet",
            "The page",
            "The pages",
        ];
        let missed: Vec<&str> = every.into_iter().filter(|s| !w.sections.contains(*s)).collect();
        assert!(missed.is_empty(), "Never looked in: {missed:?}");
        // Each thing too wide, and where it's too wide.
        let mut by_thing: Vec<(String, Vec<String>)> = Vec::new();
        for (thing, what) in found {
            match by_thing.iter_mut().find(|(t, _)| *t == thing) {
                Some((_, whats)) => whats.push(what),
                None => by_thing.push((thing, vec![what])),
            }
        }
        let said: Vec<String> = by_thing.iter().map(|(thing, whats)| format!("{thing}\n    with {}", whats.join("; "))).collect();
        assert!(said.is_empty(), "Too wide for the inspector:\n{}", said.join("\n"));
    }
}
