//! Symmetry on the canvas: while it's on, what's drawn repeats round a centre, shown by faint
//! lines out from the centre between the sectors, and the centre's handle, dragged with the
//! select tool. The Symmetry section of the inspector turns it on and off and sets it, and
//! makes symmetric copies of shapes already drawn.

use egui::{Color32, Id, PointerButton, Pos2, Stroke, Ui};

use craft_ui::{Toast, Tokens, Variant};

use super::super::App;
use super::super::commands::Mode;
use super::super::doc::Doc;
use super::panel::{length, note, row};
use super::{Mapping, SNAP_PX, grid_step, snap_axis, snap_targets};
use crate::design::Design;
use crate::design::geom::Point;
use crate::design::symmetry::{FEWEST, Join, MOST};

const TOGGLE: &str = "design.symmetry";
const COPIES: &str = "design.symmetric_copies";
const SECTION: &str = "design_symmetry";
/// How near, on screen, the pointer has to be to the centre to drag it.
const GRAB_PX: f32 = 8.0;

fn open_id() -> Id {
    Id::new("design_symmetry_open")
}

/// The lines' and the centre's colour: the guides' blue, so they read as guides.
fn colour() -> Color32 {
    super::guides::COLOUR
}

/// Where the centre is: where it's being dragged, or where the design has it.
pub(super) fn centre(doc: &Doc, design: &Design) -> Point {
    doc.view.symmetry_centre.unwrap_or_else(|| design.symmetry.centre_of(design))
}

/// Turn symmetry on or off. Turned on with something selected, the centre starts in the
/// middle of the selection; the section that sets it opens.
fn toggle(ctx: &egui::Context, doc: &mut Doc, now: f64) {
    let Some(design) = doc.design() else { return };
    let on = !design.symmetry.on;
    let middle = if on { design.bounds(&doc.view.selection).map(|b| b.center()) } else { None };
    doc.edit_design("", now, |d| {
        d.symmetry.on = on;
        if middle.is_some() {
            d.symmetry.centre = middle;
        }
    });
    if on {
        ctx.data_mut(|d| d.insert_temp(open_id(), true));
    }
}

/// Copies of the selection round the centre, as the design's symmetry says, selected with
/// it, as one step to undo. False when there was nothing to copy.
pub(super) fn make(doc: &mut Doc, now: f64) -> bool {
    let sel = doc.view.selection.clone();
    let Some(how) = doc.design().map(|d| d.symmetry) else { return false };
    let mut made = Vec::new();
    doc.edit_design("", now, |d| made = d.symmetric(&sel, &how));
    if made.is_empty() {
        return false;
    }
    doc.view.selection = made;
    true
}

impl App {
    /// Whether one of the symmetry's commands can run now; None for any other command.
    pub(in crate::app) fn symmetry_command_enabled(&self, id: &str) -> Option<bool> {
        let design = || self.doc().filter(|d| d.project.is_design()).and_then(|d| d.design().map(|g| (d, g)));
        match id {
            TOGGLE => Some(design().is_some()),
            COPIES => Some(design().is_some_and(|(d, g)| !d.view.selection.is_empty() && g.symmetry.round() >= FEWEST)),
            _ => None,
        }
    }

    /// Turn symmetry on or off, or make symmetric copies of the selection. False for any
    /// other command.
    pub(in crate::app) fn run_symmetry(&mut self, ctx: &egui::Context, id: &str) -> bool {
        if id != TOGGLE && id != COPIES {
            return false;
        }
        let now = ctx.input(|i| i.time);
        self.home = false;
        self.mode = Mode::Cards;
        let Some(d) = self.doc_mut().filter(|d| d.project.is_design()) else { return true };
        if id == TOGGLE {
            toggle(ctx, d, now);
        } else if !make(d, now) {
            self.toasts.push(Toast::info("Nothing to copy: every copy would lie on the selection, as it's the same all round the centre."));
        }
        true
    }
}

/// The Symmetry section: on or off, how many round, mirrored or not, where the centre is,
/// how the copies are made, and the button to make copies of the selection.
pub(super) fn section(ui: &mut Ui, doc: &mut Doc, design: &Design, now: f64, t: &Tokens, pending: &mut Vec<String>) {
    let asked = ui.data_mut(|d| d.remove_temp::<bool>(open_id())).unwrap_or(false);
    if asked {
        let id = ui.make_persistent_id(SECTION);
        ui.data_mut(|d| d.insert_persisted(id, true));
    }
    let s = design.symmetry;
    let mut new = s;
    let (inches, sel) = (design.inches, doc.view.selection.clone());
    let at = centre(doc, design);
    let mut toggled = false;
    // Open to start with while it's on, so a design drawn with symmetry shows how.
    craft_ui::section(ui, SECTION, "Symmetry", s.on, |ui| {
        if asked {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
        }
        let mut on = s.on;
        let tip = "What you draw with the pen, freehand or the shapes on the rail repeats round the centre";
        toggled = ui.checkbox(&mut on, "Draw with symmetry").on_hover_text(tip).changed();
        row(ui, "How many", t, |ui| {
            let mut n = s.round().max(FEWEST);
            let r = ui.add(egui::DragValue::new(&mut n).range(FEWEST..=MOST).speed(0.05));
            if r.on_hover_text("How many round the centre, what you draw among them").changed() {
                new.count = n;
            }
        });
        ui.checkbox(&mut new.mirror, "Mirror each copy too, as in a kaleidoscope")
            .on_hover_text("Each copy has a twin mirrored across its sector's line: 6 mirrored makes a snowflake");
        row(ui, "Centre", t, |ui| {
            if let Some(x) = length(ui, at.0, inches, -5000.0) {
                new.centre = Some((x, at.1));
            }
            if let Some(y) = length(ui, at.1, inches, -5000.0) {
                new.centre = Some((at.0, y));
            }
        });
        // Short names in a row of their own, as both in full are wider than the inspector.
        row(ui, "Middle of", t, |ui| {
            if craft_ui::button(ui, "Material", Variant::Ghost).on_hover_text("Put the centre in the middle of the material").clicked() {
                new.centre = None;
            }
            ui.add_enabled_ui(!sel.is_empty(), |ui| {
                if craft_ui::button(ui, "Selection", Variant::Ghost).on_hover_text("Put the centre in the middle of the selection").clicked() {
                    new.centre = design.bounds(&sel).map(|b| b.center());
                }
            });
        });
        row(ui, "Copies", t, |ui| {
            let mut i = usize::from(s.join == Join::Weld);
            let r = craft_ui::segmented(ui, &mut i, &["Grouped", "Welded"]).on_hover_text(
                "Grouped: each copy a shape of its own, grouped to move and size as one. Welded: one outline with no cuts where they overlap, as a snowflake is cut; lines have no inside, so they're grouped",
            );
            if r.changed() {
                new.join = if i == 1 { Join::Weld } else { Join::Group };
            }
        });
        let (total, round) = (new.total(), new.round());
        let how_many = if new.mirror { format!("{total} in all: {round} round, each with its twin.") } else { format!("{total} in all.") };
        note(ui, &format!("{how_many} While it's on, lines out from the centre show the sectors; drag the centre with the select tool."), t);
        ui.add_enabled_ui(!sel.is_empty(), |ui| {
            if craft_ui::button_with_icon(ui, Some("snowflake"), "Make symmetric copies of the selection", Variant::Secondary)
                .on_hover_text("Copies of the selection round the centre, as above, in one step to undo")
                .clicked()
            {
                pending.push(COPIES.into());
            }
        });
    });
    if toggled {
        toggle(ui.ctx(), doc, now);
    } else if new != s {
        // Changes close together, such as dragging the number, are one step to undo.
        doc.edit_design("design.symmetry", now, |d| d.symmetry = new);
    }
}

/// The lines out from the centre between the sectors, faint, across the whole canvas, and
/// the centre's handle, while symmetry is on.
pub(super) fn paint(ui: &Ui, painter: &egui::Painter, doc: &Doc, design: &Design, hover: Option<Pos2>, m: Mapping, t: &Tokens) {
    if !design.symmetry.on {
        return;
    }
    let c = m.pos(centre(doc, design));
    let clip = painter.clip_rect();
    // Far enough to reach every corner of the canvas from anywhere on it.
    let reach = clip.size().length() + c.distance(clip.center());
    let faint = Stroke::new(1.0, colour().gamma_multiply(0.45));
    for degrees in design.symmetry.lines() {
        let (s, co) = (degrees as f32).to_radians().sin_cos();
        painter.line_segment([c, c + egui::vec2(s, -co) * reach], faint);
    }
    let dragging = doc.view.symmetry_centre.is_some();
    let over = hover.is_some_and(|h| h.distance(c) <= GRAB_PX) && !doc.view.drawing.on() && doc.view.points.is_none();
    let r = if dragging || over { 6.5 } else { 5.0 };
    painter.circle(c, r, t.surface_raised, Stroke::new(1.5, colour()));
    painter.line_segment([c - egui::vec2(r + 3.0, 0.0), c + egui::vec2(r + 3.0, 0.0)], Stroke::new(1.0, colour()));
    painter.line_segment([c - egui::vec2(0.0, r + 3.0), c + egui::vec2(0.0, r + 3.0)], Stroke::new(1.0, colour()));
    if dragging {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if over && doc.view.drag.is_none() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
}

/// A drag with the select tool that starts on the centre moves it. True while it's being
/// dragged, so nothing else takes the drag.
pub(super) fn pointer(ui: &Ui, doc: &mut Doc, design: &Design, resp: &egui::Response, m: Mapping) -> bool {
    if doc.view.symmetry_centre.is_some() {
        return true;
    }
    if !design.symmetry.on {
        return false;
    }
    let c = centre(doc, design);
    let origin = ui.input(|i| i.pointer.press_origin());
    if resp.drag_started_by(PointerButton::Primary) && origin.is_some_and(|o| o.distance(m.pos(c)) <= GRAB_PX) {
        doc.view.symmetry_centre = Some(c);
        return true;
    }
    false
}

/// Move the centre with the pointer, snapped as shapes are, and put it there when the button
/// is let go, as one step to undo.
pub(super) fn follow(ui: &Ui, doc: &mut Doc, design: &Design, m: Mapping) {
    if doc.view.symmetry_centre.is_none() {
        return;
    }
    let (pos, down, alt, now) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down(), i.modifiers.alt, i.time));
    if let Some(p) = pos {
        let (x, y) = m.mm(p);
        let to = if design.snap && !alt {
            let (xs, ys) = snap_targets(design, &[]);
            let (grid, tol) = (Some(grid_step(design.inches)), f64::from(SNAP_PX / m.zoom));
            (x + snap_axis(&[x], &xs, grid, tol).0, y + snap_axis(&[y], &ys, grid, tol).0)
        } else {
            (x, y)
        };
        doc.view.symmetry_centre = Some(to);
    }
    if down {
        return;
    }
    if let Some(to) = doc.view.symmetry_centre.take()
        && to != design.symmetry.centre_of(design)
    {
        doc.edit_design("", now, |d| d.symmetry.centre = Some(to));
    }
}

/// What the symmetry is, for a screen reader: nothing while it's off.
pub(super) fn describe(design: &Design) -> String {
    let s = &design.symmetry;
    if !s.draws() {
        return String::new();
    }
    let (x, y) = s.centre_of(design);
    let mirrored = if s.mirror { ", mirrored" } else { "" };
    let at = |v: f64| crate::design::length_text(v, design.inches);
    format!(" Symmetry is on: {} round{mirrored}, about {} across and {} down.", s.round(), at(x), at(y))
}

#[cfg(test)]
mod tests {
    use super::super::points::tests::Window;
    use super::*;
    use crate::design::symmetry::Symmetry;

    fn design(w: &Window) -> &Design {
        w.doc().design().unwrap()
    }

    #[test]
    fn the_centre_starts_in_the_middle_and_is_dragged_about() {
        let mut w = Window::new();
        w.run(&["file.new_design"]);
        assert!(w.app.command_enabled(TOGGLE) && !w.app.command_enabled(COPIES));
        w.run(&[TOGGLE]);
        let d = design(&w);
        assert!(d.symmetry.on && d.symmetry.centre.is_none(), "{:?}", d.symmetry);
        assert_eq!(centre(w.doc(), d), d.middle());
        // Dragged with the select tool, as one step to undo, snapping to the grid.
        if let Some(d) = w.app.doc_mut() {
            d.edit_design("", 0.0, |d| d.snap = false);
        }
        let mm = w.mm();
        let from = w.screen(design(&w).middle());
        w.drag(from, egui::vec2(-40.0 * mm, 25.0 * mm));
        let (x, y) = design(&w).symmetry.centre.unwrap();
        let (mx, my) = design(&w).middle();
        assert!((x - mx + 40.0).abs() < 0.1 && (y - my - 25.0).abs() < 0.1, "{x}, {y}");
        assert!(design(&w).shapes.is_empty(), "the drag only moved the centre");
        w.run(&["edit.undo"]);
        assert!(design(&w).symmetry.centre.is_none());
        // Off, and on again with a shape selected: the centre starts in its middle.
        w.run(&[TOGGLE]);
        assert!(!design(&w).symmetry.on);
        w.run(&["design.add_star"]);
        let star = design(&w).shapes[0].clone();
        if let Some(d) = w.app.doc_mut() {
            d.edit_design("", 0.0, |d| d.move_by(&[star.id], 30.0, -20.0));
        }
        w.run(&[TOGGLE]);
        let c = design(&w).symmetry.centre.unwrap();
        assert!((c.0 - star.x - 30.0).abs() < 1e-6, "{c:?}");
    }

    #[test]
    fn the_section_sets_it_and_makes_copies_of_the_selection_as_one_undo_step() {
        let mut w = Window::new();
        w.run(&["design.add_heart"]);
        let heart = design(&w).shapes[0].clone();
        // Moved up and to the right of the middle, off the line straight up.
        if let Some(d) = w.app.doc_mut() {
            d.edit_design("", 0.0, |d| d.move_by(&[heart.id], 40.0, -60.0));
        }
        let before = design(&w).clone();
        // Every setting is drawn: on and off, mirrored or not, grouped or welded, in inches.
        for s in [Symmetry::default(), Symmetry { on: true, mirror: false, join: Join::Weld, centre: Some((10.0, 10.0)), count: 24 }] {
            if let Some(d) = w.app.doc_mut() {
                d.edit_design("", 0.0, |d| d.symmetry = s);
            }
            w.run(&["design.units", "design.units"]);
        }
        if let Some(d) = w.app.doc_mut() {
            d.edit_design("", 0.0, |d| d.symmetry = Symmetry { count: 8, ..Symmetry::default() });
        }
        assert!(w.app.command_enabled(COPIES), "symmetry needn't be on to make copies");
        let base = design(&w).clone();
        w.run(&[COPIES]);
        let d = design(&w);
        assert_eq!(d.shapes.len(), 16, "eight round, each with its twin");
        assert_eq!(w.doc().view.selection.len(), 16, "all selected");
        assert_eq!(d.units(&w.doc().view.selection).len(), 1, "as a group");
        w.run(&["edit.undo"]);
        assert_eq!(*design(&w), base, "one step to undo");
        assert_ne!(base, before);
        // A circle on the centre is the same all round: nothing to copy, said so.
        w.run(&["edit.select_all", "edit.delete", "design.add_circle"]);
        w.run(&[COPIES]);
        assert_eq!(design(&w).shapes.len(), 1);
        assert!(w.app.toasts.items().iter().any(|t| t.message.starts_with("Nothing to copy")));
    }

    /// The section fits inside the inspector, as the others do: nothing in it is wider, so
    /// nothing pushes the inspector out past the window's edge.
    #[test]
    fn the_section_is_no_wider_than_the_inspector() {
        let inside = super::super::super::INSPECTOR_W - 2.0 * craft_ui::tokens::space::MD;
        let screen = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1400.0, 1000.0));
        // The app's own fonts and spacing, a heart selected.
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.pending.push("design.add_heart".into());
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        ctx.run_ui(input, |ui| app.draw(ui)).textures_delta.clear();
        let t = craft_ui::style::tokens(&ctx);
        // Open, with the heart selected, each way it can be set, in millimetres and inches.
        let ways =
            [Symmetry { on: true, ..Symmetry::default() }, Symmetry { on: true, mirror: false, join: Join::Weld, count: 24, ..Symmetry::default() }];
        for (how, inches) in ways.into_iter().flat_map(|how| [(how, false), (how, true)]) {
            let doc = app.doc_mut().unwrap();
            doc.edit_design("", 0.0, |d| (d.symmetry, d.inches) = (how, inches));
            let design = doc.design().unwrap().clone();
            let mut wide = 0.0;
            for _ in 0..2 {
                let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| {
                    let room = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(inside, screen.height()));
                    wide = ui
                        .scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
                            section(ui, doc, &design, 0.0, &t, &mut Vec::new());
                            ui.min_rect().width()
                        })
                        .inner;
                });
                out.textures_delta.clear();
            }
            assert!(wide <= inside + 0.5, "{wide} wide in {inside}: {how:?}, inches {inches}");
        }
    }
}
