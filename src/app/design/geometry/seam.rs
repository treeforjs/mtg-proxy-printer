//! Seam allowance in the inspector: a pattern piece for fabric made of the selection, cut the
//! allowance out from its outline, with notches, a grain line and a mirrored second piece.

use egui::{Ui, vec2};

use craft_ui::{Tokens, Variant};

use super::{note, row};
use crate::design::sewing::{self, ALLOWANCE_RANGE, Grain, Notch, Seam};
use crate::design::{Design, Kind, MM_PER_INCH, Shape};

/// Where the seam settings are kept between pieces (and between runs of the app).
fn id() -> egui::Id {
    egui::Id::new("design_seam_settings")
}

pub(super) fn settings(ctx: &egui::Context) -> Seam {
    ctx.data_mut(|d| d.get_persisted(id())).unwrap_or_default()
}

/// A seam allowance, one of the usual ones or your own: a row of the usual ones, and a row
/// for its length. The new allowance in millimetres when it's changed.
pub(in crate::app::design) fn allowance_rows(ui: &mut Ui, mm: f64, inches: bool, t: &Tokens) -> Option<f64> {
    let mut out = None;
    row(ui, "Allowance", t, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (v, label) in sewing::ALLOWANCES {
                if ui.selectable_label((mm - v).abs() < 1e-6, label).clicked() {
                    out = Some(v);
                }
            }
        });
    });
    let unit = if inches { MM_PER_INCH } else { 1.0 };
    let mut v = mm / unit;
    let (lo, hi) = ALLOWANCE_RANGE;
    let drag = egui::DragValue::new(&mut v)
        .speed(if inches { 0.005 } else { 0.1 })
        .max_decimals(if inches { 4 } else { 2 })
        .range(lo / unit..=hi / unit)
        .suffix(if inches { " in" } else { " mm" });
    let changed = row(ui, "", t, |ui| {
        ui.add_sized(vec2(96.0, ui.spacing().interact_size.y), drag).on_hover_text("How far out from the sewing line the fabric is cut").changed()
    });
    if changed {
        out = Some((v * unit).clamp(lo, hi));
    }
    out
}

/// Whether a shape can be made a pattern piece: it has an inside to sew round.
fn piece(s: &Shape) -> bool {
    s.is_closed() && !matches!(s.kind, Kind::Image(_))
}

/// A pattern piece of the selection, for fabric: shown when there's a shape with an inside
/// selected.
pub(super) fn section(ui: &mut Ui, design: &Design, sel: &[u64], t: &Tokens, pending: &mut Vec<String>) {
    let all = design.with_groups(sel);
    if !design.shapes.iter().any(|s| all.contains(&s.id) && piece(s)) {
        return;
    }
    let mut how = settings(ui.ctx());
    let before = how;
    craft_ui::section(ui, "design_seam", "Seam allowance", true, |ui| {
        note(ui, "For fabric: the selection is where it's sewn, and the piece is cut this far out from it.", t);
        if let Some(mm) = allowance_rows(ui, how.allowance, design.inches, t) {
            how.allowance = mm;
        }
        row(ui, "", t, |ui| ui.checkbox(&mut how.sewing_line, "Draw the sewing line with the pen"));
        row(ui, "Notches", t, |ui| {
            for n in Notch::ALL {
                if ui.selectable_label(how.notch == n, n.label()).clicked() {
                    how.notch = n;
                }
            }
        });
        if how.notch != Notch::None {
            row(ui, "", t, |ui| ui.checkbox(&mut how.side_notches, "In the middle of each side"));
            note(ui, "Or draw a short line across the outline wherever a notch goes, and select it with the piece.", t);
        }
        row(ui, "Grain line", t, |ui| {
            for g in Grain::ALL {
                if ui.selectable_label(how.grain == g, g.label()).clicked() {
                    how.grain = g;
                }
            }
        });
        if how.grain != Grain::None {
            note(ui, "Drawn with the pen. Lengthwise runs up and down the mat: lay the fabric with its selvage that way.", t);
        }
        row(ui, "", t, |ui| ui.checkbox(&mut how.mirrored, "Cut 2, the second mirrored"));
        if craft_ui::button_with_icon(ui, Some("scissors"), "Add the seam allowance", Variant::Secondary)
            .on_hover_text("The piece to cut goes behind the selection, grouped with it")
            .clicked()
        {
            pending.push("design.seam_allowance".into());
        }
    });
    if how != before {
        ui.data_mut(|d| d.insert_persisted(id(), how));
    }
}
