//! The design's inspector (where the selection is, its size, turn and colour, lining shapes
//! up, the layers and the mat) and the commands that change a design.

use egui::{Align2, Color32, Rect, RichText, Sense, Stroke, Ui, vec2};

use craft_ui::tokens::{space, type_size};
use craft_ui::{Tip, Tokens, Variant};

use super::super::App;
use super::super::commands::Mode;
use super::super::doc::Doc;
use crate::cutter::gpgl::Mat;
use crate::design::{Align, Arrange, Basic, Design, Kind, MATERIAL_SIZES, MM_PER_INCH, Shape};
use crate::project::Project;

const LABEL_W: f32 = 72.0;

fn row<R>(ui: &mut Ui, label: &str, t: &Tokens, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(LABEL_W, t.control_height()), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, label, craft_ui::fonts::regular(type_size::BODY), t.text_muted);
        add(ui)
    })
    .inner
}

/// A length in the design's units; the new length in millimetres when it's changed.
fn length(ui: &mut Ui, mm: f64, inches: bool, min: f64) -> Option<f64> {
    let unit = if inches { MM_PER_INCH } else { 1.0 };
    let mut v = mm / unit;
    let drag = egui::DragValue::new(&mut v)
        .speed(if inches { 0.01 } else { 0.25 })
        .max_decimals(if inches { 3 } else { 2 })
        .range(min / unit..=5000.0 / unit)
        .suffix(if inches { " in" } else { " mm" });
    ui.add_sized(vec2(96.0, ui.spacing().interact_size.y), drag).changed().then_some(v * unit)
}

fn note(ui: &mut Ui, text: &str, t: &Tokens) {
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
        let doc = self.doc().filter(|d| d.project.is_design());
        let design = doc.and_then(Doc::design);
        let sel = doc.map_or(&[][..], |d| d.view.selection.as_slice());
        let units = design.map_or(0, |d| d.units(sel).len());
        Some(match id {
            "file.new_design" => true,
            "edit.delete" if doc.is_none() => return None,
            "edit.delete" => !sel.is_empty(),
            "edit.select_all" => design.is_some_and(|d| d.shapes.iter().any(|s| !s.hidden && !s.locked)),
            "design.group" => units >= 2,
            "design.ungroup" => design.is_some_and(|d| sel.iter().any(|i| d.get(*i).is_some_and(|s| s.group.is_some()))),
            "design.distribute_across" | "design.distribute_down" => units >= 3,
            "view.fit" | "view.zoom_in" | "view.zoom_out" | "design.snap" | "design.units" => design.is_some(),
            _ if id.starts_with("design.add_") => true,
            _ if id.starts_with("design.") => !sel.is_empty(),
            _ => return None,
        })
    }

    /// Run a design command. Returns false for commands that aren't about designs (or, like
    /// Delete, mean something else when a card project is open).
    pub(in crate::app) fn run_design(&mut self, ctx: &egui::Context, id: &str) -> bool {
        let now = ctx.input(|i| i.time);
        if id == "file.new_design" {
            self.new_design();
            return true;
        }
        if let Some(b) = Basic::from_command(id) {
            if !self.designing() {
                self.new_design();
            }
            self.home = false;
            self.mode = Mode::Cards;
            if let Some(d) = self.doc_mut() {
                let mut added = 0;
                d.edit_design("", now, |design| {
                    let at = design.middle();
                    added = design.add(Shape::new(b.kind(), at));
                });
                d.view.selection = vec![added];
            }
            return true;
        }
        if !self.designing() {
            return false;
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

    /// What cutting the design will do, at the top of the Cut panel.
    pub(in crate::app) fn design_cut_section(&mut self, ui: &mut Ui, t: &Tokens) {
        let Some(design) = self.doc().and_then(Doc::design).cloned() else { return };
        let passes = self.settings.cut.passes.max(1);
        let cutting = self.cutting();
        craft_ui::section(ui, "design_cut", "The design", true, |ui| {
            match crate::design::cut::check(&design) {
                Err(e) => super::super::inspector::warning(ui, &e, t),
                Ok(()) => {
                    let pieces = crate::design::cut::pieces(&design);
                    let polys: Vec<_> = pieces.iter().map(|p| p.poly.clone()).collect();
                    let length: f64 = polys.iter().map(crate::design::geom::Poly::length).sum();
                    let cuts = if pieces.len() == 1 { "1 cut".to_owned() } else { format!("{} cuts", pieces.len()) };
                    let times = if passes == 1 { String::new() } else { format!(", each {passes} times") };
                    note(ui, &format!("{cuts}{times}, {} in all.", crate::design::distance_text(length * f64::from(passes), design.inches)), t);
                    let (w, h) = design.mat_size();
                    let mat = format!("{} × {}", crate::design::length_text(w, design.inches), crate::design::length_text(h, design.inches));
                    note(
                        ui,
                        &format!(
                            "On the {mat} mat, measured from its top-left corner. Cuts inside a shape go before the shape itself, so nothing comes loose early."
                        ),
                        t,
                    );
                    let off = crate::design::cut::off_material(&design);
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
            ui.add_enabled_ui(!cutting, |ui| {
                if craft_ui::button_with_icon(ui, Some("scissors"), "Cut the design", Variant::Primary).clicked() {
                    self.pending.push("cut.design".into());
                }
            });
        });
    }

    /// The inspector for a design: the selection's properties, then the layers, then the mat.
    pub(in crate::app) fn design_panel(&mut self, ui: &mut Ui, t: &Tokens) {
        let now = ui.input(|i| i.time);
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        let Some(design) = doc.project.design.clone() else { return };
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
            selection_section(ui, doc, &design, &sel, now, t);
            arrange_section(ui, &design, &sel, t, &mut self.pending);
        }
        layers_section(ui, doc, &design, now, t);
        mat_section(ui, doc, &design, now, t);
    }
}

/// Where the selection is, its size, turn and colour, and the settings of its kind of shape.
fn selection_section(ui: &mut Ui, doc: &mut Doc, design: &Design, sel: &[u64], now: f64, t: &Tokens) {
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
        let is_line = single.as_ref().is_some_and(|s| !s.is_closed());
        row(ui, "Size", t, |ui| {
            let mut changed = None;
            if let Some(nw) = length(ui, w, inches, crate::design::MIN_SIZE_MM) {
                let f = if w > 1e-9 { nw / w } else { 1.0 };
                changed = Some((f, if keep { f } else { 1.0 }));
            }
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
            kind_settings(ui, doc, s, inches, now, t);
        }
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
        let mut seen_groups = Vec::new();
        for s in design.shapes.iter().rev() {
            match s.group {
                Some(g) if seen_groups.contains(&g) => {}
                Some(g) => {
                    seen_groups.push(g);
                    let members: Vec<&Shape> = design.shapes.iter().rev().filter(|o| o.group == Some(g)).collect();
                    let ids: Vec<u64> = members.iter().map(|m| m.id).collect();
                    let selected = ids.iter().all(|i| doc.view.selection.contains(i));
                    if layer_row(ui, None, "Group", 0.0, selected, t).clicked() {
                        select(doc, &ids, shift);
                    }
                    for m in members {
                        layer_shape(ui, doc, m, design, 16.0, shift, now, t);
                    }
                }
                None => layer_shape(ui, doc, s, design, 0.0, shift, now, t),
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

#[allow(clippy::too_many_arguments)]
fn layer_shape(ui: &mut Ui, doc: &mut Doc, s: &Shape, design: &Design, indent: f32, shift: bool, now: f64, t: &Tokens) {
    let selected = doc.view.selection.contains(&s.id);
    let id = s.id;
    ui.horizontal(|ui| {
        let resp = layer_row(ui, Some(s.colour), &s.name, indent, selected, t);
        if resp.clicked() && !s.hidden && !s.locked {
            select(doc, &design.with_groups(&[id]), shift);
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

/// The mat, the material on it, the units and snapping.
fn mat_section(ui: &mut Ui, doc: &mut Doc, design: &Design, now: f64, t: &Tokens) {
    craft_ui::section(ui, "design_mat", "Mat", design.shapes.is_empty(), |ui| {
        row(ui, "Mat", t, |ui| {
            let mats = [Mat::Mat12x12, Mat::Mat12x24];
            let mut i = mats.iter().position(|m| *m == design.mat).unwrap_or(0);
            if craft_ui::segmented(ui, &mut i, &["12 × 12 in", "12 × 24 in"]).changed() {
                let mat = mats.get(i).copied().unwrap_or_default();
                doc.edit_design("", now, |d| {
                    d.mat = mat;
                    let (mw, mh) = d.mat_size();
                    d.material.w = d.material.w.min(mw);
                    d.material.h = d.material.h.min(mh);
                });
                doc.view.fit_next = true;
            }
        });
        row(ui, "Material", t, |ui| {
            let (mw, mh) = design.mat_size();
            let current = MATERIAL_SIZES
                .iter()
                .find(|(_, w, h)| (w - design.material.w).abs() < 0.05 && (h - design.material.h).abs() < 0.05)
                .map_or("Custom", |(n, _, _)| *n);
            egui::ComboBox::from_id_salt("design_material").selected_text(current).show_ui(ui, |ui| {
                for (name, w, h) in MATERIAL_SIZES.iter().filter(|(_, w, h)| *w <= mw + 0.01 && *h <= mh + 0.01) {
                    if ui.selectable_label(current == *name, *name).clicked() {
                        let (w, h) = (*w, *h);
                        doc.edit_design("", now, |d| (d.material.w, d.material.h) = (w, h));
                    }
                }
            });
        });
        row(ui, "", t, |ui| {
            let (mw, mh) = design.mat_size();
            if let Some(w) = length(ui, design.material.w, design.inches, 10.0) {
                doc.edit_design("design.material", now, |d| d.material.w = w.min(mw));
            }
            if let Some(h) = length(ui, design.material.h, design.inches, 10.0) {
                doc.edit_design("design.material", now, |d| d.material.h = h.min(mh));
            }
        });
        note(ui, "Put the material in the mat's top-left corner, where the cutter starts.", t);
        row(ui, "Units", t, |ui| {
            let mut i = usize::from(design.inches);
            if craft_ui::segmented(ui, &mut i, &["mm", "in"]).changed() {
                doc.edit_design("", now, |d| d.inches = i == 1);
            }
        });
        let mut snap = design.snap;
        if ui.checkbox(&mut snap, "Snap to the grid and other shapes").on_hover_text("Hold Alt while dragging to place freely.").changed() {
            doc.edit_design("", now, |d| d.snap = snap);
        }
        if craft_ui::button(ui, "Fit the mat in the window", Variant::Ghost).clicked() {
            doc.view.fit_next = true;
        }
    });
}
