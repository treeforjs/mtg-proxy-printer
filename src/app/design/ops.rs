//! What the cutter does with each shape, chosen in the inspector, shown in the Cut step, and
//! the settings it's done with.

use egui::{Pos2, Stroke, Ui};

use craft_ui::Tokens;

use super::super::doc::Doc;
use super::panel::{note, row};
use crate::cutter::gpgl::CutSettings;
use crate::design::cut::Piece;
use crate::design::{Design, Op};

/// What the selected shapes have done with them: cut, scored and so on, for all of them at once.
pub(super) fn op_row(ui: &mut Ui, doc: &mut Doc, design: &Design, sel: &[u64], now: f64, t: &Tokens) {
    let ops: Vec<Op> = sel.iter().filter_map(|i| design.get(*i)).map(|s| s.op).collect();
    let Some(&first) = ops.first() else { return };
    let mixed = ops.iter().any(|o| !o.same_as(first));
    let mut chosen = None;
    row(ui, "Action", t, |ui| {
        let text = if mixed { "Mixed" } else { first.label() };
        egui::ComboBox::from_id_salt("design_op").selected_text(text).width(ui.available_width()).show_ui(ui, |ui| {
            for op in Op::CHOICES {
                if ui.selectable_label(!mixed && op.same_as(first), op.label()).on_hover_text(op.tip()).clicked() {
                    chosen = Some(op);
                }
            }
        });
    });
    if let Some(op) = chosen.filter(|op| mixed || !op.same_as(first)) {
        doc.edit_design("", now, |d| {
            for s in d.shapes.iter_mut().filter(|s| sel.contains(&s.id)) {
                s.op = op;
            }
        });
    }
    if !mixed && first == Op::Score {
        note(ui, "Scored with a light pass of the blade before anything is cut. Its force is under Folds in the Cut step.", t);
    }
}

/// One piece of the Cut step's preview, as its operation shows: a cut solid, a fold dashed.
pub(super) fn draw_piece(painter: &egui::Painter, piece: &Piece, pts: Vec<Pos2>, t: &Tokens) {
    let stroke = Stroke::new(1.5, t.accent);
    match piece.op {
        Op::Score => {
            painter.extend(egui::Shape::dashed_line(&pts, stroke, 6.0, 4.0));
        }
        Op::Perforate { .. } => {
            painter.extend(egui::Shape::dotted_line(&pts, t.accent, 4.0, 1.0));
        }
        Op::Cut | Op::Draw => {
            painter.add(egui::Shape::line(pts, stroke));
        }
    }
}

/// How folds are scored, in the Cut step of a design that has any. Returns whether a setting
/// changed.
pub(in crate::app) fn tools_section(ui: &mut Ui, design: &Design, s: &mut CutSettings, t: &Tokens) -> bool {
    if !design.shapes.iter().any(|sh| !sh.hidden && sh.op == Op::Score) {
        return false;
    }
    let mut changed = false;
    craft_ui::section(ui, "design_folds", "Folds", true, |ui| {
        note(ui, "Folds are scored first, with one light pass of the blade: enough to crease the material, not to cut it.", t);
        changed |= row(ui, "Force", t, |ui| ui.add(egui::DragValue::new(&mut s.tools.score_force).range(1..=33).speed(0.1))).changed();
        if s.autoblade {
            changed |= row(ui, "Depth", t, |ui| ui.add(egui::DragValue::new(&mut s.tools.score_depth).range(0..=10).speed(0.05))).changed();
        }
        note(ui, "Try a fold on a spare piece first: it should bend cleanly along the line without coming apart.", t);
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::super::super::App;
    use crate::design::{Design, Op};
    use egui::{Pos2, Rect, vec2};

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
        app.doc().and_then(|d| d.project.design.as_ref()).unwrap()
    }

    /// Set the selected shapes' operation, as the inspector does.
    fn set_op(app: &mut App, op: Op) {
        let Some(d) = app.doc_mut() else { return };
        let sel = d.view.selection.clone();
        d.edit_design("", 0.0, |d| {
            for s in d.shapes.iter_mut().filter(|s| sel.contains(&s.id)) {
                s.op = op;
            }
        });
    }

    /// Wait for the cutting job to finish, and give what the toasts said.
    fn finish_cutting(ctx: &egui::Context, app: &mut App, time: &mut f64) -> Vec<String> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while app.cutting() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
            frame(ctx, app, time);
        }
        app.toasts.items().iter().map(|t| t.message.clone()).collect()
    }

    #[test]
    fn a_fold_is_shown_and_scored_before_the_cut() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.dry_run = true;
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["design.add_square", "design.add_line"]);
        set_op(&mut app, Op::Score);
        // The inspector, the canvas and the Cut step all draw it.
        run(&ctx, &mut app, &mut time, &["view.fit", "mode.cut"]);
        assert_eq!(crate::design::cut::describe(design(&app)), "Scores 1 fold, then cuts 1 outline");
        run(&ctx, &mut app, &mut time, &["cut.design"]);
        let toasts = finish_cutting(&ctx, &mut app, &mut time);
        assert!(toasts.iter().any(|m| m.starts_with("Design cut.")), "{toasts:?}");
    }
}
