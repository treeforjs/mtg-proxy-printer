//! The selection's outline, in the inspector: warps, the pieces of an outline left out, weld,
//! slice and the other ways of combining shapes, offsets, stencil bridges and seam allowances;
//! and the commands behind them.

mod contour;
pub(super) mod seam;
mod stencil;
mod warp;

use egui::{RichText, Ui, vec2};

use craft_ui::tokens::type_size;
use craft_ui::{Tip, Toast, Tokens, Variant};

use super::super::App;
use super::super::doc::Doc;
use super::panel::row;
use crate::design::boolean::Combine;
use crate::design::offset::{Corners, MAX_OFFSET_MM, Offset};
use crate::design::{Design, MM_PER_INCH};

const SLICE_TIP: &str = "Slice: cut two overlapping shapes into their separate pieces, or a shape in two along a line across it";

/// The commands here, besides Combine's.
const COMMANDS: [&str; 6] =
    ["design.slice", "design.uncombine", "design.offset", "design.show_every_piece", "design.stencil", "design.seam_allowance"];

/// Where the offset settings are kept between offsets (and between runs of the app).
fn offset_id() -> egui::Id {
    egui::Id::new("design_offset_settings")
}

fn offset_settings(ctx: &egui::Context) -> Offset {
    ctx.data_mut(|d| d.get_persisted(offset_id())).unwrap_or_default()
}

fn note(ui: &mut Ui, text: &str, t: &Tokens) {
    ui.add(egui::Label::new(RichText::new(text).size(type_size::SMALL).color(t.text_muted)).wrap());
}

/// Whether the selection is two things to slice: two shapes, or two groups.
fn two(design: &Design, sel: &[u64]) -> bool {
    sel.len() == 2 || design.units(sel).len() == 2
}

fn combined(design: &Design, sel: &[u64]) -> bool {
    sel.iter().any(|i| design.get(*i).is_some_and(|s| !s.made_from.is_empty()))
}

impl App {
    /// Whether one of these commands can run now; None for any other command.
    pub(in crate::app) fn geometry_command_enabled(&self, id: &str) -> Option<bool> {
        if Combine::from_command(id).is_none() && !COMMANDS.contains(&id) {
            return None;
        }
        let doc = self.doc().filter(|d| d.project.is_design());
        let (Some(doc), Some(design)) = (doc, doc.and_then(Doc::design)) else { return Some(false) };
        let sel = doc.view.selection.as_slice();
        Some(match id {
            "design.slice" => two(design, sel),
            "design.uncombine" => combined(design, sel),
            "design.offset" | "design.stencil" | "design.seam_allowance" => !sel.is_empty(),
            "design.show_every_piece" => sel.iter().any(|i| design.get(*i).is_some_and(|s| !s.left_out.is_empty())),
            _ => sel.len() >= 2,
        })
    }

    /// Run one of these commands. Returns false for any other command.
    pub(in crate::app) fn run_geometry(&mut self, ctx: &egui::Context, id: &str) -> bool {
        let how = Combine::from_command(id);
        if how.is_none() && !COMMANDS.contains(&id) {
            return false;
        }
        let now = ctx.input(|i| i.time);
        let offset = offset_settings(ctx);
        let bridges = stencil::settings(ctx);
        let seam = seam::settings(ctx);
        let mut left_alone = 0;
        let outcome = {
            let Some(d) = self.doc_mut() else { return true };
            let sel = d.view.selection.clone();
            let mut outcome = Ok(Vec::new());
            d.edit_design("", now, |design| {
                outcome = match (how, id) {
                    (Some(how), _) => design.combine(&sel, how).map(|id| vec![id]),
                    (None, "design.slice") => design.slice(&sel),
                    (None, "design.offset") => design.offset(&sel, &offset),
                    (None, "design.seam_allowance") => design.seam_allowance(&sel, &seam),
                    (None, "design.stencil") => design.stencil(&sel, &bridges).map(|(ids, left)| {
                        left_alone = left;
                        ids
                    }),
                    (None, "design.show_every_piece") => {
                        design.show_every_piece(&sel);
                        Ok(Vec::new())
                    }
                    (None, _) => Ok(design.uncombine(&sel)),
                };
            });
            if let Ok(ids) = &outcome
                && !ids.is_empty()
            {
                d.view.selection = ids.clone();
            }
            outcome
        };
        if let Err(e) = outcome {
            self.toasts.push(Toast::error(e));
        }
        if left_alone > 0 {
            let said = if left_alone == 1 {
                "One of the shapes has no middles to hold on, so it's left as it was.".to_owned()
            } else {
                format!("{left_alone} of the shapes have no middles to hold on, so they're left as they were.")
            };
            self.toasts.push(Toast::info(said));
        }
        true
    }
}

/// The inspector's sections for changing the selection's outline and making new outlines
/// from it.
pub(super) fn sections(ui: &mut Ui, doc: &mut Doc, design: &Design, sel: &[u64], now: f64, t: &Tokens, pending: &mut Vec<String>) {
    // A picture can't be bent, have parts left out or be combined: only outlined.
    if !sel.iter().all(|i| design.get(*i).is_some_and(|s| matches!(s.kind, crate::design::Kind::Image(_)))) {
        warp::section(ui, doc, design, sel, now, t);
        contour::section(ui, doc, design, sel, now, t);
        combine_section(ui, design, sel, t, pending);
    }
    offset_section(ui, design, sel, t, pending);
    stencil::section(ui, design, sel, t, pending);
    seam::section(ui, design, sel, t, pending);
}

/// A distance in or out, in the design's units; the new distance in millimetres when it's
/// changed.
fn distance(ui: &mut Ui, mm: f64, inches: bool) -> Option<f64> {
    let unit = if inches { MM_PER_INCH } else { 1.0 };
    let mut v = mm / unit;
    let drag = egui::DragValue::new(&mut v)
        .speed(if inches { 0.005 } else { 0.1 })
        .max_decimals(if inches { 3 } else { 2 })
        .range(-MAX_OFFSET_MM / unit..=MAX_OFFSET_MM / unit)
        .suffix(if inches { " in" } else { " mm" });
    ui.add_sized(vec2(96.0, ui.spacing().interact_size.y), drag)
        .on_hover_text("How far out the new outline is; less than nothing is inside the shapes")
        .changed()
        .then_some(v * unit)
}

/// A new outline round the selection, or inside it: how far, with what corners, and whether
/// several shapes get one outline between them.
fn offset_section(ui: &mut Ui, design: &Design, sel: &[u64], t: &Tokens, pending: &mut Vec<String>) {
    let mut how = offset_settings(ui.ctx());
    let before = how;
    craft_ui::section(ui, "design_offset", "Offset", true, |ui| {
        if let Some(mm) = row(ui, "Distance", t, |ui| distance(ui, how.distance, design.inches)) {
            how.distance = mm;
        }
        row(ui, "Corners", t, |ui| {
            let mut i = usize::from(how.corners == Corners::Sharp);
            if craft_ui::segmented(ui, &mut i, &["Round", "Sharp"]).changed() {
                how.corners = if i == 1 { Corners::Sharp } else { Corners::Round };
            }
        });
        if sel.len() > 1 {
            ui.checkbox(&mut how.together, "One outline round them all")
                .on_hover_text("Where the shapes' outlines meet, join them, rather than giving each shape its own");
        }
        if craft_ui::button_with_icon(ui, Some("square-square"), "Add the offset", Variant::Secondary)
            .on_hover_text("A new shape behind the selection, for a sticker's border or a shadow")
            .clicked()
        {
            pending.push("design.offset".into());
        }
    });
    if how != before {
        ui.data_mut(|d| d.insert_persisted(offset_id(), how));
    }
}

/// Weld, unite, subtract, intersect, exclude and slice the selection, and take apart what
/// was combined.
fn combine_section(ui: &mut Ui, design: &Design, sel: &[u64], t: &Tokens, pending: &mut Vec<String>) {
    let combined = combined(design, sel);
    if sel.len() < 2 && !combined {
        return;
    }
    craft_ui::section(ui, "design_combine", "Combine", true, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(sel.len() >= 2, |ui| {
                for how in Combine::ALL {
                    if craft_ui::icon_button(ui, how.icon(), &Tip::new(how.tip()), false).clicked() {
                        pending.push(how.command().into());
                    }
                }
            });
            ui.separator();
            ui.add_enabled_ui(two(design, sel), |ui| {
                if craft_ui::icon_button(ui, "slice", &Tip::new(SLICE_TIP), false).clicked() {
                    pending.push("design.slice".into());
                }
            });
        });
        if combined {
            if craft_ui::button_with_icon(ui, Some("split"), "Uncombine", Variant::Secondary)
                .on_hover_text("Bring back the shapes it was made from")
                .clicked()
            {
                pending.push("design.uncombine".into());
            }
        } else {
            note(ui, "Weld joins shapes for good. What Unite, Subtract, Intersect and Exclude make can be taken apart again.", t);
        }
    });
}

#[cfg(test)]
mod tests {
    use egui::{Pos2, Rect, Vec2, vec2};

    use super::super::super::App;
    use super::*;
    use crate::design::offset::{Corners, Offset};
    use crate::design::{Kind, Shape, geom};

    fn frame_with(ctx: &egui::Context, app: &mut App, size: Vec2, time: &mut f64, events: Vec<egui::Event>) {
        *time += 0.05;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(*time), events, ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    }

    fn run(ctx: &egui::Context, app: &mut App, size: Vec2, time: &mut f64, commands: &[&str]) {
        for c in commands {
            app.pending.push((*c).into());
            frame_with(ctx, app, size, time, Vec::new());
        }
    }

    fn design(app: &App) -> &Design {
        app.doc().and_then(Doc::design).unwrap()
    }

    fn toasts(app: &App) -> Vec<String> {
        app.toasts.items().iter().map(|t| t.message.clone()).collect()
    }

    #[test]
    fn shapes_weld_unite_and_come_apart_from_the_inspector() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["design.add_square"]);
        assert!(!app.command_enabled("design.weld") && !app.command_enabled("design.slice"), "one shape");
        run(&ctx, &mut app, size, &mut time, &["design.add_heart", "edit.select_all"]);
        assert!(app.command_enabled("design.weld") && app.command_enabled("design.slice") && !app.command_enabled("design.uncombine"));
        run(&ctx, &mut app, size, &mut time, &["design.weld"]);
        assert_eq!(design(&app).shapes.len(), 1);
        assert!(matches!(design(&app).shapes[0].kind, Kind::Path { .. }));
        assert_eq!(app.doc().unwrap().view.selection, vec![design(&app).shapes[0].id], "the new shape is selected");
        assert!(!app.command_enabled("design.uncombine"), "welding is for good");
        run(&ctx, &mut app, size, &mut time, &["edit.undo", "edit.select_all", "design.subtract"]);
        assert!(app.command_enabled("design.uncombine"));
        run(&ctx, &mut app, size, &mut time, &["design.uncombine"]);
        assert_eq!(design(&app).shapes.len(), 2);
        assert_eq!(app.doc().unwrap().view.selection.len(), 2, "the shapes it was made from are selected");
        // Slice needs exactly two.
        run(&ctx, &mut app, size, &mut time, &["design.add_circle", "edit.select_all"]);
        assert!(!app.command_enabled("design.slice") && app.command_enabled("design.exclude"));
        run(&ctx, &mut app, size, &mut time, &["design.intersect"]);
        assert_eq!(design(&app).shapes.len(), 1);
    }

    #[test]
    fn an_offset_goes_behind_the_selection_with_the_settings_chosen() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["file.new_design"]);
        assert!(!app.command_enabled("design.offset"), "nothing selected");
        run(&ctx, &mut app, size, &mut time, &["design.add_square"]);
        assert!(app.command_enabled("design.offset"));
        let square = design(&app).shapes[0].clone();
        ctx.data_mut(|d| d.insert_persisted(offset_id(), Offset { distance: 5.0, corners: Corners::Sharp, together: true }));
        run(&ctx, &mut app, size, &mut time, &["design.offset"]);
        let d = design(&app);
        assert_eq!(d.shapes.len(), 2);
        assert_eq!(d.shapes[1].id, square.id, "behind the square");
        let offset = d.shapes[0].clone();
        assert_eq!(app.doc().unwrap().view.selection, vec![offset.id], "the new outline is selected");
        let (w, h) = offset.size();
        assert!((w - 60.0).abs() < 1e-6 && (h - 60.0).abs() < 1e-6, "{w} × {h}");
        // Shrunk to nothing, it says so.
        ctx.data_mut(|d| d.insert_persisted(offset_id(), Offset { distance: -40.0, ..Offset::default() }));
        run(&ctx, &mut app, size, &mut time, &["design.offset"]);
        assert_eq!(design(&app).shapes.len(), 2);
        assert!(toasts(&app).iter().any(|m| m.contains("nothing is left")));
        // The settings are drawn in the inspector, in inches too.
        run(&ctx, &mut app, size, &mut time, &["edit.select_all", "design.units"]);
        frame_with(&ctx, &mut app, size, &mut time, Vec::new());
    }

    #[test]
    fn a_seam_allowance_makes_a_pattern_piece_in_one_step() {
        use crate::design::Op;
        use crate::design::sewing::{Grain, Seam};
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["file.new_design"]);
        assert!(!app.command_enabled("design.seam_allowance"), "nothing selected");
        run(&ctx, &mut app, size, &mut time, &["design.add_square"]);
        let square = design(&app).shapes[0].clone();
        let (w, _) = square.size();
        let how = Seam { allowance: 15.0, grain: Grain::Lengthwise, mirrored: true, ..Seam::default() };
        ctx.data_mut(|d| d.insert_persisted(egui::Id::new("design_seam_settings"), how));
        // The section is there for a shape with an inside.
        frame_with(&ctx, &mut app, size, &mut time, Vec::new());
        run(&ctx, &mut app, size, &mut time, &["design.seam_allowance"]);
        let d = design(&app);
        assert_eq!(d.shapes.len(), 6, "the piece to cut, its sewing line and grain line, and all three mirrored");
        let cut = d.shapes.iter().find(|s| s.op == Op::Cut).unwrap();
        let (cw, ch) = cut.size();
        assert!((cw - (w + 30.0)).abs() < 1e-3 && (ch - (w + 30.0)).abs() < 1e-3, "{cw} × {ch}");
        assert_eq!(d.get(square.id).unwrap().op, Op::Draw, "the square is the sewing line");
        assert_eq!(app.doc().unwrap().view.selection.len(), 6);
        run(&ctx, &mut app, size, &mut time, &["edit.undo"]);
        assert_eq!(design(&app).shapes.len(), 1, "one undo step");
        // A line alone has nothing to sew round.
        run(&ctx, &mut app, size, &mut time, &["edit.select_all", "edit.delete", "design.add_line", "design.seam_allowance"]);
        assert!(toasts(&app).iter().any(|m| m.contains("pattern piece")));
    }

    #[test]
    fn a_stencil_holds_the_middles_on_in_one_step() {
        use crate::design::stencil::Stencil;
        use crate::design::text::Text;
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let (size, mut time) = (vec2(1280.0, 900.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["file.new_design", "design.add_square"]);
        let square = app.doc().unwrap().view.selection.clone();
        assert!(app.command_enabled("design.stencil"));
        // A square has no middle: it's said, and nothing changes.
        run(&ctx, &mut app, size, &mut time, &["design.stencil"]);
        assert!(toasts(&app).iter().any(|m| m.starts_with("This shape has no middles")), "{:?}", toasts(&app));
        assert!(matches!(design(&app).shapes[0].kind, Kind::Rect { .. }));
        let mut id = 0;
        if let Some(d) = app.doc_mut() {
            d.edit_design("", 0.0, |d| id = d.add(Shape::new(Kind::Text(Text { size: 30.0, ..Text::new("BOB") }), (150.0, 150.0))));
            d.view.selection = vec![id, square[0]];
        }
        ctx.data_mut(|d| d.insert_persisted(egui::Id::new("design_stencil_settings"), Stencil { two: false, ..Stencil::default() }));
        // The inspector shows the bridges, in inches too.
        run(&ctx, &mut app, size, &mut time, &["design.units", "design.units"]);
        let before = design(&app).clone();
        run(&ctx, &mut app, size, &mut time, &["design.stencil"]);
        let d = design(&app);
        assert!(matches!(d.get(id).unwrap().kind, Kind::Path { .. }), "the text is an outline now");
        assert_eq!(app.doc().unwrap().view.selection, vec![id], "what was bridged is selected");
        assert!(toasts(&app).iter().any(|m| m == "One of the shapes has no middles to hold on, so it's left as it was."), "{:?}", toasts(&app));
        let area = crate::design::boolean::area(d.get(id).unwrap());
        assert!(crate::design::stencil::islands(&area).is_empty(), "no middle left loose");
        assert_eq!(area.len(), 3, "a B, an O and a B, each held by one bridge");
        // One step to undo.
        run(&ctx, &mut app, size, &mut time, &["edit.undo"]);
        assert_eq!(design(&app), &before);
        run(&ctx, &mut app, size, &mut time, &["edit.redo"]);
        assert!(matches!(design(&app).get(id).unwrap().kind, Kind::Path { .. }));
    }

    #[test]
    fn what_cannot_be_done_is_said_and_changes_nothing() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["design.add_square", "design.add_line"]);
        if let Some(d) = app.doc_mut() {
            d.edit_design("", 0.0, |d| {
                if let Some(s) = d.shapes.last_mut() {
                    s.y += 100.0; // well clear of the square
                }
            });
        }
        run(&ctx, &mut app, size, &mut time, &["edit.select_all", "design.slice", "design.weld"]);
        assert_eq!(design(&app).shapes.len(), 2);
        let said = toasts(&app);
        assert!(said.iter().any(|m| m.contains("doesn't cross")), "{said:?}");
        assert!(said.iter().any(|m| m.contains("two or more shapes with an inside")), "{said:?}");
    }

    #[test]
    fn pieces_left_out_are_drawn_in_the_inspector_and_brought_back() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["file.new_design"]);
        let mut id = 0;
        if let Some(d) = app.doc_mut() {
            d.edit_design("", 0.0, |d| {
                let mut ring = geom::ellipse(40.0, 40.0);
                ring.extend(geom::ellipse(20.0, 20.0));
                id = d.add(Shape::new(Kind::Path { d: ring }, (100.0, 100.0)));
            });
            d.view.selection = vec![id];
        }
        // The Contour section draws the ring, with nothing left out yet.
        frame_with(&ctx, &mut app, size, &mut time, Vec::new());
        assert!(!app.command_enabled("design.show_every_piece"));
        if let Some(d) = app.doc_mut() {
            d.edit_design("", 1.0, |d| {
                d.toggle_piece(id, 1);
            });
        }
        frame_with(&ctx, &mut app, size, &mut time, Vec::new());
        assert!(app.command_enabled("design.show_every_piece"));
        run(&ctx, &mut app, size, &mut time, &["design.show_every_piece"]);
        assert!(design(&app).get(id).unwrap().left_out.is_empty());
        assert_eq!(app.doc().unwrap().view.selection, vec![id], "the selection stays");
        run(&ctx, &mut app, size, &mut time, &["edit.undo"]);
        assert_eq!(design(&app).get(id).unwrap().left_out, vec![1], "one step to undo");
    }

    #[test]
    fn a_warped_shape_is_drawn_and_shown_in_the_inspector_as_it_is() {
        use crate::design::text::Text;
        use crate::design::warp::{Style, Warp};
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["file.new_design"]);
        let bent = Some(Warp { style: Style::Wave, amount: 33.5 });
        let mut id = 0;
        if let Some(d) = app.doc_mut() {
            d.edit_design("", 0.0, |d| {
                let mut s = Shape::new(Kind::Text(Text::new("Wave")), (100.0, 100.0));
                s.warp = bent;
                id = d.add(s);
            });
            d.view.selection = vec![id];
        }
        for _ in 0..3 {
            frame_with(&ctx, &mut app, size, &mut time, Vec::new());
        }
        assert_eq!(design(&app).get(id).unwrap().warp, bent, "drawing it changes nothing");
        // Each style, and none, is drawn without a hitch.
        for style in Style::ALL {
            if let Some(d) = app.doc_mut() {
                d.edit_design("", time, |d| d.get_mut(id).unwrap().warp = Some(Warp { style, amount: -60.0 }));
            }
            frame_with(&ctx, &mut app, size, &mut time, Vec::new());
            assert_eq!(design(&app).get(id).unwrap().warp.unwrap().style, style);
        }
        run(&ctx, &mut app, size, &mut time, &["edit.undo"]);
        assert_eq!(design(&app).get(id).unwrap().warp.unwrap().style, Style::Flag, "one step to undo");
    }
}
