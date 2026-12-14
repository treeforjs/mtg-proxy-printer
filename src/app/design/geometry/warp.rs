//! Warp in the inspector: the way the selected shape is bent, and how far.

use egui::Ui;

use craft_ui::Tokens;

use super::super::super::doc::Doc;
use super::note;
use super::row;
use crate::design::Design;
use crate::design::warp::{MAX_AMOUNT, Style, Warp};

/// How the selected shape is bent, when one shape is selected.
pub(super) fn section(ui: &mut Ui, doc: &mut Doc, design: &Design, sel: &[u64], now: f64, t: &Tokens) {
    let [id] = sel else { return };
    let Some(s) = design.get(*id) else { return };
    let id = s.id;
    let before = s.warp;
    let mut warp = before;
    craft_ui::section(ui, "design_warp", "Warp", true, |ui| {
        row(ui, "Style", t, |ui| {
            let current = warp.map_or("None", |w| w.style.label());
            egui::ComboBox::from_id_salt("design_warp_style").selected_text(current).width(ui.available_width()).show_ui(ui, |ui| {
                if ui.selectable_label(warp.is_none(), "None").clicked() {
                    warp = None;
                }
                for style in Style::ALL {
                    let on = warp.is_some_and(|w| w.style == style);
                    if ui.selectable_label(on, style.label()).on_hover_text(style.tip()).clicked() {
                        let amount = warp.map_or(Warp::default().amount, |w| w.amount);
                        warp = Some(Warp { style, amount });
                    }
                }
            });
        });
        if let Some(w) = &mut warp {
            // Only what's moved is rounded to the slider's steps, not what's shown.
            let mut amount = w.amount;
            let moved = row(ui, "Bend", t, |ui| {
                let slider = egui::Slider::new(&mut amount, -MAX_AMOUNT..=MAX_AMOUNT).clamping(egui::SliderClamping::Edits);
                ui.add(slider.step_by(1.0).suffix("%")).on_hover_text("How far it bends; less than nothing bends it the other way").changed()
            });
            if moved {
                w.amount = amount;
            }
            note(ui, w.style.tip(), t);
        }
    });
    if warp != before {
        doc.edit_design("design.warp", now, |d| {
            if let Some(s) = d.get_mut(id) {
                s.warp = warp;
            }
        });
    }
}
