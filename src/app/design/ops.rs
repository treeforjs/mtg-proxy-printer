//! What the cutter does with each shape, chosen in the inspector, shown in the Cut step, and
//! the settings it's done with.

use egui::{Pos2, Stroke, Ui};

use craft_ui::Tokens;

use super::super::doc::Doc;
use super::Mapping;
use super::panel::{length, note, row};
use crate::cutter::gpgl::CutSettings;
use crate::cutter::tools::{self, ToolKind};
use crate::design::cut::Piece;
use crate::design::ops::{DASHED, MIN_DASH_MM, PERFORATED};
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
        set_op(doc, sel, op, now);
    }
    if mixed {
        return;
    }
    match first {
        Op::Score => note(
            ui,
            "Scored before anything is cut, with a light pass of the blade or a scoring stylus in the other tool holder. Its settings are under Folds in the Cut step.",
            t,
        ),
        Op::Perforate { cut, gap } => {
            let mut new = (cut, gap);
            row(ui, "Dashes", t, |ui| {
                if let Some(c) = length(ui, cut, design.inches, MIN_DASH_MM) {
                    new.0 = c;
                }
                if let Some(g) = length(ui, gap, design.inches, MIN_DASH_MM) {
                    new.1 = g;
                }
            });
            row(ui, "", t, |ui| {
                for (name, preset) in [("Perforated", PERFORATED), ("Dashed", DASHED)] {
                    if ui.selectable_label(first == preset, name).clicked() {
                        set_op(doc, sel, preset, now);
                    }
                }
            });
            if new != (cut, gap) {
                doc.edit_design("design.dashes", now, |d| {
                    for s in d.shapes.iter_mut().filter(|s| sel.contains(&s.id)) {
                        s.op = Op::Perforate { cut: new.0, gap: new.1 };
                    }
                });
            }
            note(
                ui,
                "How long each cut is, and the bridge left uncut between them: perforated to tear along, dashed for a stitched look or a fold in thick card.",
                t,
            );
        }
        Op::Draw => note(
            ui,
            "Drawn with a pen in the other tool holder, before anything is scored or cut. Its force and speed are under Pen in the Cut step.",
            t,
        ),
        Op::Cut => {}
    }
}

fn set_op(doc: &mut Doc, sel: &[u64], op: Op, now: f64) {
    doc.edit_design("", now, |d| {
        for s in d.shapes.iter_mut().filter(|s| sel.contains(&s.id)) {
            s.op = op;
        }
    });
}

/// One piece of the Cut step's preview, as its operation shows: a cut solid, a fold dashed,
/// a perforation in the dashes it's cut in, a pen line thin.
pub(super) fn draw_piece(painter: &egui::Painter, piece: &Piece, pts: Vec<Pos2>, m: Mapping, t: &Tokens) {
    let stroke = Stroke::new(1.5, t.accent);
    match piece.op {
        Op::Draw => {
            painter.add(egui::Shape::line(pts, Stroke::new(1.0, t.accent)));
        }
        Op::Score => {
            painter.extend(egui::Shape::dashed_line(&pts, stroke, 6.0, 4.0));
        }
        Op::Perforate { cut, gap } => {
            for dash in crate::design::ops::dashes(&piece.poly.cut_points(), piece.poly.closed, cut, gap) {
                painter.add(egui::Shape::line(dash.iter().map(|&p| m.pos(p)).collect(), stroke));
            }
        }
        Op::Cut => {
            painter.add(egui::Shape::line(pts, stroke));
        }
    }
}

/// What's in each tool holder, and how pen lines are drawn and folds scored, in the Cut step
/// of a design that has any. Returns whether a setting changed.
pub(in crate::app) fn tools_section(ui: &mut Ui, design: &Design, s: &mut CutSettings, t: &Tokens) -> bool {
    let shown: Vec<&crate::design::Shape> = design.shapes.iter().filter(|sh| !sh.hidden).collect();
    let draws = shown.iter().any(|sh| sh.op == Op::Draw);
    let scores = shown.iter().any(|sh| sh.op == Op::Score);
    if !draws && !scores {
        return false;
    }
    let mut changed = holders_section(ui, design, s, t);
    if draws {
        changed |= pen_section(ui, &shown, s, t);
    }
    if !scores {
        return changed;
    }
    craft_ui::section(ui, "design_folds", "Folds", true, |ui| {
        if s.tools.other_holder == ToolKind::Stylus {
            let holder = tools::other_holder(s.tool_holder);
            note(ui, &format!("Folds are scored first, with the scoring stylus in tool holder {holder}."), t);
            changed |= row(ui, "Force", t, |ui| ui.add(egui::DragValue::new(&mut s.tools.stylus_force).range(1..=33).speed(0.1))).changed();
            changed |= row(ui, "Speed", t, |ui| ui.add(egui::DragValue::new(&mut s.tools.stylus_speed).range(1..=30).speed(0.1))).changed();
        } else {
            note(ui, "Folds are scored first, with one light pass of the blade: enough to crease the material, not to cut it.", t);
            changed |= row(ui, "Force", t, |ui| ui.add(egui::DragValue::new(&mut s.tools.score_force).range(1..=33).speed(0.1))).changed();
            if s.autoblade {
                changed |= row(ui, "Depth", t, |ui| ui.add(egui::DragValue::new(&mut s.tools.score_depth).range(0..=10).speed(0.05))).changed();
            }
        }
        note(ui, "Try a fold on a spare piece first: it should bend cleanly along the line without coming apart.", t);
    });
    changed
}

/// Which tool goes in which holder: the blade where the Blade settings say, and the pen or the
/// scoring stylus in the other.
fn holders_section(ui: &mut Ui, design: &Design, s: &mut CutSettings, t: &Tokens) -> bool {
    let mut changed = false;
    craft_ui::section(ui, "design_holders", "Tool holders", true, |ui| {
        let other = tools::other_holder(s.tool_holder);
        for holder in [1, 2] {
            row(ui, &format!("Holder {holder}"), t, |ui| {
                if holder != other {
                    ui.label(ToolKind::Blade.label()).on_hover_text("Under Blade above");
                    return;
                }
                egui::ComboBox::from_id_salt("design_other_holder").selected_text(s.tools.other_holder.label()).width(ui.available_width()).show_ui(
                    ui,
                    |ui| {
                        for k in ToolKind::OTHER {
                            if ui.selectable_label(s.tools.other_holder == k, k.label()).clicked() && s.tools.other_holder != k {
                                s.tools.other_holder = k;
                                changed = true;
                            }
                        }
                    },
                );
            });
        }
        note(ui, "Whatever is in the other holder does its part first, then the blade cuts, all in one job.", t);
        if let Err(e) = crate::design::cut::job(design, s) {
            super::super::inspector::warning(ui, &e, t);
        }
    });
    changed
}

/// The pen's settings.
fn pen_section(ui: &mut Ui, shown: &[&crate::design::Shape], s: &mut CutSettings, t: &Tokens) -> bool {
    let mut changed = false;
    if s.tools.other_holder != ToolKind::Pen {
        return false;
    }
    craft_ui::section(ui, "design_pen", "Pen", true, |ui| {
        note(ui, "Shapes set to Draw are drawn first, before anything is scored or cut.", t);
        changed |= row(ui, "Force", t, |ui| ui.add(egui::DragValue::new(&mut s.tools.pen_force).range(1..=33).speed(0.1))).changed();
        changed |= row(ui, "Speed", t, |ui| ui.add(egui::DragValue::new(&mut s.tools.pen_speed).range(1..=30).speed(0.1))).changed();
        let mut colours: Vec<[u8; 3]> = shown.iter().filter(|sh| sh.op == Op::Draw).map(|sh| sh.colour).collect();
        colours.sort_unstable();
        colours.dedup();
        if colours.len() > 1 {
            note(
                ui,
                &format!(
                    "The drawn shapes are in {} colours, but they're all drawn with the one pen. For a pen of each colour, hide the others and draw a colour at a time.",
                    colours.len()
                ),
                t,
            );
        }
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

    #[test]
    fn starting_says_what_goes_in_each_holder() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.dry_run = true;
        app.settings.cut.tools.other_holder = crate::cutter::tools::ToolKind::Stylus;
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["design.add_square", "design.add_line"]);
        set_op(&mut app, Op::Score);
        run(&ctx, &mut app, &mut time, &["view.fit", "mode.cut", "cut.design"]);
        let toasts = finish_cutting(&ctx, &mut app, &mut time);
        assert!(toasts.iter().any(|m| m == "Put the scoring stylus in tool holder 2 and the blade in tool holder 1."), "{toasts:?}");
        assert!(toasts.iter().any(|m| m.starts_with("Design cut.")), "{toasts:?}");
        // With a line to draw too, the stylus is in the way: nothing starts.
        set_op(&mut app, Op::Draw);
        app.toasts = Default::default();
        run(&ctx, &mut app, &mut time, &["cut.design"]);
        let toasts = finish_cutting(&ctx, &mut app, &mut time);
        assert!(toasts.iter().any(|m| m.starts_with("Shapes are set to Draw with a pen")), "{toasts:?}");
    }

    #[test]
    fn single_line_text_is_drawn_with_the_pen_before_the_cut() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.dry_run = true;
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["design.add_square", "design.add_text"]);
        set_op(&mut app, Op::Draw);
        if let Some(d) = app.doc_mut() {
            let id = d.view.selection[0];
            let text = crate::design::text::Text { font: "Hershey Script".into(), ..crate::design::text::Text::new("Hello") };
            d.edit_design("", 0.0, |d| d.set_text(id, text));
        }
        // The inspector shows the font and the Draw note; the Cut step, the pen's settings.
        run(&ctx, &mut app, &mut time, &["view.fit", "mode.cut"]);
        let describe = crate::design::cut::describe(design(&app));
        assert!(describe.starts_with("Draws ") && describe.ends_with(" lines, then cuts 1 outline"), "{describe}");
        run(&ctx, &mut app, &mut time, &["cut.design"]);
        let toasts = finish_cutting(&ctx, &mut app, &mut time);
        assert!(toasts.iter().any(|m| m.starts_with("Design cut.")), "{toasts:?}");
    }

    #[test]
    fn a_perforated_shape_shows_its_dashes_and_cuts() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.dry_run = true;
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["design.add_heart"]);
        set_op(&mut app, crate::design::ops::DASHED);
        run(&ctx, &mut app, &mut time, &["view.fit", "design.units", "mode.cut"]);
        let stages = crate::design::cut::job(design(&app), &app.settings.cut).unwrap();
        assert!(stages[0].job.paths.len() > 20, "in dashes");
        run(&ctx, &mut app, &mut time, &["cut.design"]);
        let toasts = finish_cutting(&ctx, &mut app, &mut time);
        assert!(toasts.iter().any(|m| m.starts_with("Design cut.")), "{toasts:?}");
    }
}
