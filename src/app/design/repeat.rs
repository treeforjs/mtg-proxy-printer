//! The Repeat section of the design inspector: copies of the selection in a grid or round a
//! circle, shown in pink on the mat while the section is open, and made at the press of a
//! button as shapes grouped with the selection.

use egui::{Color32, Id, Pos2, Stroke, Ui};

use craft_ui::{Tokens, Variant};

use super::super::App;
use super::super::commands::Mode;
use super::super::doc::Doc;
use super::Mapping;
use super::panel::{length, note, row};
use crate::design::geom::{self, Bounds, Poly};
use crate::design::repeat::{Layout, MOST_ACROSS, MOST_ROUND, Place, Repeat, Spacing};
use crate::design::{Design, MIN_SIZE_MM, Shape};

const SECTION: &str = "design_repeat";
/// The pink the copies are previewed in: the snapping guides' and the trace's.
const PREVIEW: Color32 = Color32::from_rgb(0xE0, 0x3E, 0x8C);

/// Where the settings are kept between repeats (and between runs of the app).
fn settings_id() -> Id {
    Id::new("design_repeat_settings")
}

fn open_id() -> Id {
    Id::new("design_repeat_open")
}

pub(super) fn settings(ctx: &egui::Context) -> Repeat {
    ctx.data_mut(|d| d.get_persisted(settings_id())).unwrap_or_default()
}

impl App {
    /// "Repeat the selection…" opens the Repeat section, with the copies shown on the mat.
    /// False for any other command.
    pub(in crate::app) fn run_repeat(&mut self, ctx: &egui::Context, id: &str) -> bool {
        if id != "design.repeat" {
            return false;
        }
        self.home = false;
        self.mode = Mode::Cards;
        ctx.data_mut(|d| d.insert_temp(open_id(), true));
        true
    }
}

/// The selected shapes' outlines, flattened, where they are on the mat.
fn outlines(design: &Design, sel: &[u64]) -> Vec<Poly> {
    design.shapes.iter().filter(|s| sel.contains(&s.id) && !s.hidden).flat_map(Shape::polys).collect()
}

/// The box round the selection and all its copies.
fn extent(polys: &[Poly], b: &Bounds, places: &[Place]) -> Option<Bounds> {
    let copies = places.iter().filter_map(|p| {
        let m = p.matrix();
        Bounds::of_points(polys.iter().flat_map(|q| &q.pts).map(|&q| m.apply(q)).collect::<Vec<_>>().iter())
    });
    geom::union_all(std::iter::once(*b).chain(copies))
}

/// A whole number from `range`, on a drag.
fn count(ui: &mut Ui, v: &mut u32, range: std::ops::RangeInclusive<u32>, tip: &str) {
    ui.add(egui::DragValue::new(v).range(range).speed(0.05)).on_hover_text(tip);
}

/// Degrees, on a drag.
fn degrees(ui: &mut Ui, v: &mut f64, range: std::ops::RangeInclusive<f64>, tip: &str) {
    ui.add(egui::DragValue::new(v).range(range).speed(0.5).max_decimals(1).suffix("°")).on_hover_text(tip);
}

/// The Repeat section: how the copies go, what they come to, and the button to make them.
pub(super) fn section(ui: &mut Ui, doc: &mut Doc, design: &Design, sel: &[u64], now: f64, t: &Tokens) {
    let Some(b) = design.bounds(sel) else {
        doc.view.repeat_open = false;
        return;
    };
    let asked = ui.data_mut(|d| d.remove_temp::<bool>(open_id())).unwrap_or(false);
    if asked {
        let id = ui.make_persistent_id(SECTION);
        ui.data_mut(|d| d.insert_persisted(id, true));
    }
    let mut how = settings(ui.ctx());
    let before = how;
    let inches = design.inches;
    let mut make = false;
    let open = craft_ui::section(ui, SECTION, "Repeat", false, |ui| {
        if asked {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
        }
        row(ui, "Copies", t, |ui| {
            let mut i = usize::from(how.layout == Layout::Circle);
            if craft_ui::segmented(ui, &mut i, &["In a grid", "Round a circle"]).changed() {
                how.layout = if i == 1 { Layout::Circle } else { Layout::Grid };
            }
        });
        match how.layout {
            Layout::Grid => grid_rows(ui, &mut how, &b, inches, t),
            Layout::Circle => circle_rows(ui, &mut how, inches, t),
        }
        let places = how.places(&b);
        let n = how.total();
        if places.is_empty() {
            note(ui, "Set more than one to make copies.", t);
        } else {
            let all = extent(&outlines(design, sel), &b, &places).unwrap_or(b);
            let size = format!("{} × {}", crate::design::length_text(all.w(), inches), crate::design::length_text(all.h(), inches));
            note(ui, &format!("{n} in all, the selection among them, shown in pink on the mat. Together they come out {size}."), t);
            let material = Bounds::new(0.0, 0.0, design.material.w, design.material.h).expand(1e-6);
            if !material.contains_bounds(&all) {
                super::super::inspector::warning(ui, "Some of the copies go past the edge of the material.", t);
            }
        }
        ui.add_enabled_ui(!places.is_empty(), |ui| {
            if craft_ui::button_with_icon(ui, Some("grid-3x3"), "Make the copies", Variant::Primary)
                .on_hover_text("Copies as shapes, grouped with the selection, to move and size as one")
                .clicked()
            {
                make = true;
            }
        });
    });
    doc.view.repeat_open = open.is_some();
    if how != before {
        ui.data_mut(|d| d.insert_persisted(settings_id(), how));
    }
    if make {
        self::make(doc, sel, &how, now);
    }
}

/// Rows and columns, and how far apart they are.
fn grid_rows(ui: &mut Ui, how: &mut Repeat, b: &Bounds, inches: bool, t: &Tokens) {
    row(ui, "Columns", t, |ui| count(ui, &mut how.columns, 1..=MOST_ACROSS, "How many across, the selection among them"));
    row(ui, "Rows", t, |ui| count(ui, &mut how.rows, 1..=MOST_ACROSS, "How many down, the selection among them"));
    row(ui, "Measure", t, |ui| {
        let mut i = usize::from(how.spacing == Spacing::Distance);
        let r = craft_ui::segmented(ui, &mut i, &["Gap", "Distance"])
            .on_hover_text("The gap between one copy's edge and the next, or the distance from one copy's middle to the next");
        // The copies stay where they are: the numbers change to measure them the new way.
        if r.changed() {
            let (w, h) = if i == 1 { (b.w(), b.h()) } else { (-b.w(), -b.h()) };
            how.spacing = if i == 1 { Spacing::Distance } else { Spacing::Gap };
            how.across += w;
            how.down += h;
        }
    });
    // A gap below nothing overlaps the copies, as hexagons in a honeycomb do.
    let (min_x, min_y) = match how.spacing {
        Spacing::Gap => (MIN_SIZE_MM - b.w(), MIN_SIZE_MM - b.h()),
        Spacing::Distance => (MIN_SIZE_MM, MIN_SIZE_MM),
    };
    if let Some(v) = row(ui, "Across", t, |ui| length(ui, how.across, inches, min_x)) {
        how.across = v;
    }
    if let Some(v) = row(ui, "Down", t, |ui| length(ui, how.down, inches, min_y)) {
        how.down = v;
    }
    ui.checkbox(&mut how.stagger, "Move every other row across by half").on_hover_text("For bricks, or a honeycomb of hexagons");
}

/// How many round the circle, how big it is, where it starts, and how much of it.
fn circle_rows(ui: &mut Ui, how: &mut Repeat, inches: bool, t: &Tokens) {
    row(ui, "How many", t, |ui| count(ui, &mut how.count, 2..=MOST_ROUND, "How many round the circle, the selection among them"));
    ui.checkbox(&mut how.own_centre, "Round its own middle")
        .on_hover_text("Turn the copies about the selection's middle, with no circle between them: petals into a flower, a line into a star");
    if !how.own_centre {
        if let Some(v) = row(ui, "Radius", t, |ui| length(ui, how.radius, inches, MIN_SIZE_MM)) {
            how.radius = v;
        }
        row(ui, "Start", t, |ui| {
            degrees(ui, &mut how.start, -360.0..=360.0, "Where the selection is on the circle: 0° at the top, going clockwise");
        });
        ui.checkbox(&mut how.turn, "Turn each copy to face outward").on_hover_text("Off, every copy keeps the selection's own turn");
    }
    row(ui, "Round", t, |ui| {
        let mut i = usize::from(!how.full);
        if craft_ui::segmented(ui, &mut i, &["Full circle", "An arc"]).changed() {
            how.full = i == 0;
        }
    });
    if !how.full {
        row(ui, "Arc", t, |ui| degrees(ui, &mut how.arc, 1.0..=360.0, "How far round the copies go, from the first to the last"));
    }
}

/// Make the copies, as one undo step, and select them with the selection.
pub(super) fn make(doc: &mut Doc, sel: &[u64], how: &Repeat, now: f64) {
    if sel.is_empty() || how.total() < 2 {
        return;
    }
    let mut ids = Vec::new();
    doc.edit_design("", now, |d| ids = d.repeat(sel, how));
    if !ids.is_empty() {
        doc.view.selection = ids;
    }
}

/// The copies about to be made, in pink over the mat, while the Repeat section is open.
pub(super) fn preview(painter: &egui::Painter, doc: &Doc, design: &Design, m: Mapping) {
    let sel = &doc.view.selection;
    if !doc.view.repeat_open || sel.is_empty() {
        return;
    }
    let Some(b) = design.bounds(sel) else { return };
    let polys = outlines(design, sel);
    let (under, over) = (Stroke::new(3.0, Color32::from_white_alpha(200)), Stroke::new(1.5, PREVIEW));
    for place in settings(painter.ctx()).places(&b) {
        let at = place.matrix();
        for p in &polys {
            let pts: Vec<Pos2> = p.pts.iter().map(|&q| m.pos(at.apply(q))).collect();
            // A light line under the pink, so it shows on shapes of any colour.
            for stroke in [under, over] {
                painter.add(if p.closed { egui::Shape::closed_line(pts.clone(), stroke) } else { egui::Shape::line(pts.clone(), stroke) });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{Pos2, Rect, vec2};

    use super::*;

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
        app.doc().and_then(Doc::design).unwrap()
    }

    #[test]
    fn the_section_shows_the_copies_and_makes_them_as_one_undo_step() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["file.new_design"]);
        assert!(!app.command_enabled("design.repeat"), "nothing selected");
        run(&ctx, &mut app, &mut time, &["design.add_star"]);
        assert!(app.command_enabled("design.repeat"));
        // The command opens the section, which shows the copies on the mat.
        run(&ctx, &mut app, &mut time, &["design.repeat"]);
        frame(&ctx, &mut app, &mut time);
        assert!(app.doc().unwrap().view.repeat_open);
        assert_eq!(design(&app).shapes.len(), 1, "nothing is made until asked");
        // Each way of repeating is drawn, settings and copies, in inches too.
        for how in [
            Repeat { layout: Layout::Grid, stagger: true, spacing: Spacing::Distance, ..Repeat::default() },
            Repeat { layout: Layout::Circle, full: false, ..Repeat::default() },
            Repeat { layout: Layout::Circle, own_centre: true, ..Repeat::default() },
        ] {
            ctx.data_mut(|d| d.insert_persisted(settings_id(), how));
            run(&ctx, &mut app, &mut time, &["design.units"]);
            frame(&ctx, &mut app, &mut time);
            assert_eq!(settings(&ctx), how);
        }
        let how = Repeat { layout: Layout::Circle, count: 8, ..Repeat::default() };
        let (star, before) = (app.doc().unwrap().view.selection.clone(), design(&app).clone());
        if let Some(d) = app.doc_mut() {
            make(d, &star, &how, time);
        }
        let d = design(&app);
        assert_eq!(d.shapes.len(), 8);
        assert_eq!(d.units(&app.doc().unwrap().view.selection).len(), 1, "grouped, and selected");
        assert_eq!(app.doc().unwrap().view.selection.len(), 8);
        run(&ctx, &mut app, &mut time, &["edit.undo"]);
        assert_eq!(*design(&app), before, "one step to undo");
    }
}
