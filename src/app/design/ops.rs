//! What the cutter does with each shape, chosen in the inspector, shown in the Cut step, and
//! the settings it's done with.

use egui::{Pos2, Stroke, Ui, vec2};

use craft_ui::Tokens;

use super::super::doc::Doc;
use super::Mapping;
use super::panel::{length, note, row};
use crate::cutter::gpgl::CutSettings;
use crate::cutter::tools::{self, ToolKind};
use crate::design::cut::Piece;
use crate::design::hatch::{MAX_SPACING_MM, MIN_SPACING_MM};
use crate::design::ops::{DASHED, MIN_DASH_MM, PERFORATED};
use crate::design::rhinestone::{self, SIZES, Stones};
use crate::design::{Design, MM_PER_INCH, Op};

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
        Op::Draw => {
            note(
                ui,
                "Drawn with a pen in the other tool holder, before anything is scored or cut. Its force and speed are under Pen in the Cut step.",
                t,
            );
            fill_rows(ui, doc, design, sel, now, t);
        }
        Op::Cut => {}
    }
}

/// Filling the selected shapes' insides with pen lines: whether they're filled, how far apart
/// the lines are and which way they run, a second set across them, and whether the outline is
/// drawn as well.
fn fill_rows(ui: &mut Ui, doc: &mut Doc, design: &Design, sel: &[u64], now: f64, t: &Tokens) {
    // A line, or single-line text, has no inside to fill.
    let ids: Vec<u64> = sel.iter().filter_map(|i| design.get(*i)).filter(|s| s.is_closed()).map(|s| s.id).collect();
    let Some(was) = ids.first().and_then(|i| design.get(*i)).map(|s| s.hatch) else { return };
    let mut on = was.is_some();
    let mut h = was.unwrap_or_default();
    row(ui, "Fill", t, |ui| ui.checkbox(&mut on, "Fill with pen lines").on_hover_text("Shade the inside with lines, as well as drawing round it"));
    if on {
        row(ui, "Spacing", t, |ui| {
            if let Some(mm) = spacing(ui, h.spacing, design.inches) {
                h.spacing = mm;
            }
        });
        row(ui, "Angle", t, |ui| {
            ui.add(egui::DragValue::new(&mut h.angle).speed(0.5).range(0.0..=180.0).max_decimals(1).suffix("°"))
                .on_hover_text("Which way the lines run, anticlockwise from straight across")
        });
        row(ui, "", t, |ui| {
            ui.checkbox(&mut h.crosshatch, "Crosshatch").on_hover_text("A second set of lines across the first");
            ui.checkbox(&mut h.outline, "Outline").on_hover_text("Draw round the shape as well");
        });
        note(
            ui,
            "The lines are drawn back and forth, then the outline. About the pen's width apart, they shade the inside evenly; further apart, they show as lines. The Heat Pen fills with foil the same way.",
            t,
        );
    }
    let new = on.then_some(h);
    if new != was {
        doc.edit_design("design.pen_fill", now, |d| {
            for s in d.shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
                s.hatch = new;
            }
        });
    }
}

/// How far apart the lines filling a shape are, in the design's units; the new spacing in
/// millimetres when it's changed.
fn spacing(ui: &mut Ui, mm: f64, inches: bool) -> Option<f64> {
    let unit = if inches { MM_PER_INCH } else { 1.0 };
    let mut v = mm / unit;
    let drag = egui::DragValue::new(&mut v)
        .speed(if inches { 0.0005 } else { 0.01 })
        .max_decimals(if inches { 3 } else { 2 })
        .range(MIN_SPACING_MM / unit..=MAX_SPACING_MM / unit)
        .suffix(if inches { " in" } else { " mm" });
    ui.add_sized(vec2(96.0, ui.spacing().interact_size.y), drag)
        .on_hover_text("From one line to the next: about the pen's width shades the inside evenly")
        .changed()
        .then_some(v * unit)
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

/// What's in each tool holder, and how each tool the design uses does its part, in a design's
/// Cut step; `material` names the material the folds are kept with. Returns whether a setting
/// changed.
pub(in crate::app) fn tools_section(ui: &mut Ui, design: &Design, s: &mut CutSettings, material: Option<&str>, t: &Tokens) -> bool {
    let shown: Vec<&crate::design::Shape> = design.shapes.iter().filter(|sh| !sh.hidden).collect();
    let uses = |f: fn(Op) -> bool| shown.iter().any(|sh| f(sh.op));
    let mut changed = holders_section(ui, design, s, t);
    let cutter = s.tools.cutter;
    if uses(Op::cuts) && cutter != ToolKind::Blade {
        craft_ui::section(ui, "design_cutter", cutter.label(), true, |ui| {
            note(ui, cutter_note(cutter), t);
            changed |= force_speed(ui, s, cutter, t);
        });
    }
    if uses(|op| op == Op::Draw) {
        changed |= pen_section(ui, &shown, s, t);
    }
    if !uses(|op| op == Op::Score) {
        return changed;
    }
    crate::app::walk::section(ui, "design_folds", "Folds", true, |ui| {
        if s.tools.other_holder == ToolKind::Stylus {
            let holder = tools::other_holder(s.tool_holder);
            note(ui, &format!("Folds are scored first, with the scoring stylus in tool holder {holder}."), t);
            changed |= force_speed(ui, s, ToolKind::Stylus, t);
        } else {
            note(ui, "Folds are scored first, with one light pass of the blade: enough to crease the material, not to cut it.", t);
            changed |= row(ui, "Force", t, |ui| ui.add(egui::DragValue::new(&mut s.tools.score_force).range(1..=33).speed(0.1))).changed();
            if s.autoblade {
                changed |= row(ui, "Depth", t, |ui| ui.add(egui::DragValue::new(&mut s.tools.score_depth).range(0..=10).speed(0.05))).changed();
            }
        }
        let kept = match material {
            Some(name) => format!(" Kept with {name}: each material has its own."),
            None => String::new(),
        };
        note(ui, &format!("Try a fold on a spare piece first: it should bend cleanly along the line without coming apart.{kept}"), t);
    });
    changed
}

/// What the cutting tool in the blade's holder is for, and how it's set up.
fn cutter_note(kind: ToolKind) -> &'static str {
    match kind {
        ToolKind::Kraft => {
            "For chipboard, balsa and other thick materials. Set its depth on the blade itself; it allows for the blade offset under Advanced, and cuts as many passes as the Blade settings say."
        }
        ToolKind::Rotary => "For fabric. The cutter turns the blade to face the way it cuts, so there's no blade offset to allow for.",
        ToolKind::Punch => {
            "For rhinestone templates: it goes round each hole as a blade would, with no blade offset. Make a template from a shape in the Design step."
        }
        _ => "",
    }
}

/// A tool's own force and speed.
fn force_speed(ui: &mut Ui, s: &mut CutSettings, kind: ToolKind, t: &Tokens) -> bool {
    let Some((force, speed)) = s.tools.force_speed_mut(kind) else { return false };
    let mut changed = row(ui, "Force", t, |ui| ui.add(egui::DragValue::new(force).range(1..=33).speed(0.1))).changed();
    changed |= row(ui, "Speed", t, |ui| ui.add(egui::DragValue::new(speed).range(1..=30).speed(0.1))).changed();
    changed
}

/// Which tool goes in which holder: a cutting tool in the holder the Blade settings name, and
/// the pen, a scoring stylus or the Heat Pen in the other.
fn holders_section(ui: &mut Ui, design: &Design, s: &mut CutSettings, t: &Tokens) -> bool {
    let mut changed = false;
    crate::app::walk::section(ui, "design_holders", "Tool holders", true, |ui| {
        let other = tools::other_holder(s.tool_holder);
        for holder in [1, 2] {
            row(ui, &format!("Holder {holder}"), t, |ui| {
                let (salt, kinds, chosen) = if holder == other {
                    ("design_other_holder", &ToolKind::OTHER[..], &mut s.tools.other_holder)
                } else {
                    ("design_cutter_holder", &ToolKind::CUTTERS[..], &mut s.tools.cutter)
                };
                egui::ComboBox::from_id_salt(salt).selected_text(chosen.label()).width(ui.available_width()).show_ui(ui, |ui| {
                    for &k in kinds {
                        if ui.selectable_label(*chosen == k, k.label()).clicked() && *chosen != k {
                            *chosen = k;
                            changed = true;
                        }
                    }
                });
            });
        }
        note(
            ui,
            &format!(
                "Tool holder {} is set under Blade. Whatever is in the other holder does its part first, then the cutting tool cuts, all in one job.",
                s.tool_holder.clamp(1, 2)
            ),
            t,
        );
        if let Err(e) = crate::design::cut::job(design, s) {
            super::super::inspector::warning(ui, &e, t);
        }
    });
    changed
}

/// The pen's settings, or the Heat Pen's.
fn pen_section(ui: &mut Ui, shown: &[&crate::design::Shape], s: &mut CutSettings, t: &Tokens) -> bool {
    let mut changed = false;
    let pen = s.tools.other_holder;
    if !pen.draws() {
        return false;
    }
    craft_ui::section(ui, "design_pen", pen.label(), true, |ui| {
        note(ui, "Shapes set to Draw are drawn first, before anything is scored or cut.", t);
        changed |= force_speed(ui, s, pen, t);
        if let Some(first) = tools::before_starting(pen) {
            note(ui, first, t);
        }
        let mut colours: Vec<[u8; 3]> = shown.iter().filter(|sh| sh.op == Op::Draw).map(|sh| sh.colour).collect();
        colours.sort_unstable();
        colours.dedup();
        if colours.len() > 1 {
            note(
                ui,
                &format!(
                    "The drawn shapes are in {} colours, but they're all drawn with the one {}. For a pen of each colour, hide the others and draw a colour at a time.",
                    colours.len(),
                    pen.name()
                ),
                t,
            );
        }
    });
    changed
}

/// The stones last chosen for a rhinestone template, for the inspector and the command alike.
pub(super) fn stones(ctx: &egui::Context) -> Stones {
    ctx.data_mut(|d| d.get_temp(egui::Id::new("design_rhinestone_stones"))).unwrap_or_default()
}

fn keep_stones(ctx: &egui::Context, stones: Stones) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("design_rhinestone_stones"), stones));
}

/// Make a rhinestone template of each selected shape, and select the templates.
pub(super) fn make_template(doc: &mut Doc, sel: &[u64], stones: &Stones, now: f64) {
    let mut made = Vec::new();
    doc.edit_design("", now, |d| made = rhinestone::template(d, sel, stones));
    if !made.is_empty() {
        doc.view.selection = made;
    }
}

/// Rhinestone holes for the selected shapes: along their outlines or across their insides,
/// sized for the stones.
pub(super) fn rhinestone_section(ui: &mut Ui, doc: &mut Doc, design: &Design, sel: &[u64], now: f64, t: &Tokens) {
    craft_ui::section(ui, "design_rhinestones", "Rhinestone template", false, |ui| {
        let mut stones = stones(ui.ctx());
        row(ui, "Stones", t, |ui| {
            let text = SIZES.iter().find(|(_, mm)| (mm - stones.size).abs() < 1e-9).map_or_else(String::new, |(ss, mm)| format!("{ss}, {mm} mm"));
            egui::ComboBox::from_id_salt("design_stone_size").selected_text(text).width(ui.available_width()).show_ui(ui, |ui| {
                for (ss, mm) in SIZES {
                    if ui.selectable_label((mm - stones.size).abs() < 1e-9, format!("{ss}, {mm} mm")).clicked() {
                        stones.size = mm;
                    }
                }
            });
        });
        row(ui, "Spacing", t, |ui| {
            if let Some(gap) = length(ui, stones.gap, design.inches, 0.0) {
                stones.gap = gap;
            }
        });
        row(ui, "", t, |ui| {
            for (name, fill) in [("Outline", false), ("Fill", true)] {
                if ui.selectable_label(stones.fill == fill, name).clicked() {
                    stones.fill = fill;
                }
            }
        });
        keep_stones(ui.ctx(), stones);
        note(
            ui,
            &format!(
                "Holes {} mm wider than the stones, evenly along the outline or in rows across the inside, to cut or punch in template material.",
                rhinestone::CLEARANCE_MM
            ),
            t,
        );
        if craft_ui::button_with_icon(ui, Some("layout-grid"), "Make a template", craft_ui::Variant::Secondary)
            .on_hover_text("A shape of holes for each selected shape, which is hidden")
            .clicked()
        {
            make_template(doc, sel, &stones, now);
        }
    });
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
    fn a_rhinestone_template_is_made_and_punched() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.dry_run = true;
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["design.add_heart", "view.fit", "design.rhinestones"]);
        let d = design(&app);
        let sel = app.doc().unwrap().view.selection.clone();
        let [template] = sel.as_slice() else { panic!("{sel:?}") };
        let t = d.get(*template).unwrap();
        assert!(t.name.ends_with(" rhinestones") && t.polys().len() > 20, "{}", t.name);
        assert_eq!(d.shapes.iter().filter(|s| s.hidden).count(), 1, "the heart");
        // Undone in one go.
        run(&ctx, &mut app, &mut time, &["edit.undo"]);
        assert_eq!(design(&app).shapes.len(), 1);
        run(&ctx, &mut app, &mut time, &["edit.redo"]);
        app.settings.cut.tools.cutter = crate::cutter::tools::ToolKind::Punch;
        run(&ctx, &mut app, &mut time, &["mode.cut", "cut.design"]);
        let toasts = finish_cutting(&ctx, &mut app, &mut time);
        assert!(toasts.iter().any(|m| m == "Put the punch tool in tool holder 1."), "{toasts:?}");
        assert!(toasts.iter().any(|m| m.starts_with("Design cut.")), "{toasts:?}");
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
    fn a_shape_filled_with_pen_lines_is_shown_and_drawn() {
        use crate::design::hatch::Hatch;
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.dry_run = true;
        app.settings.cut = crate::cutter::gpgl::CutSettings::default();
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["design.add_heart"]);
        set_op(&mut app, Op::Draw);
        if let Some(d) = app.doc_mut() {
            let id = d.view.selection[0];
            d.edit_design("", 0.0, |d| d.get_mut(id).unwrap().hatch = Some(Hatch { crosshatch: true, ..Hatch::default() }));
        }
        // The inspector shows the fill's settings, in inches too; the canvas and the Cut step,
        // the lines.
        run(&ctx, &mut app, &mut time, &["view.fit", "design.units", "design.units", "mode.cut"]);
        assert_eq!(crate::design::cut::describe(design(&app)), "Draws 1 line and fills 1 shape");
        let stages = crate::design::cut::job(design(&app), &app.settings.cut).unwrap();
        assert!(stages[0].job.paths.len() > 1, "{:?}", stages[0].job.paths.len());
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
