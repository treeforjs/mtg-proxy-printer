//! Guides on the canvas: dragged out of the top ruler for a line across, or out of the left
//! ruler for a line down; dragged about the mat to move them, or back onto their ruler to
//! take them away. Shapes, points and the pen snap to them as they do to other shapes.
//! They're drawn across the whole canvas, and never cut, printed or exported.

use egui::{Color32, CornerRadius, PointerButton, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

use craft_ui::tokens::type_size;
use craft_ui::{Tokens, Variant};

use super::super::App;
use super::super::doc::Doc;
use super::panel::note;
use super::{Mapping, SNAP_PX, frame, grid_step, handle_at, snap_axis, snap_targets};
use crate::design::Design;
use crate::design::guides::RulerGuide;

/// The guides' colour: a clear blue, apart from the shapes' colours and snapping's pink.
pub(super) const COLOUR: Color32 = Color32::from_rgb(0x00, 0x96, 0xE0);
/// How near, on screen, the pointer has to be to a guide to drag it.
const GRAB_PX: f32 = 4.0;

const COMMANDS: [&str; 3] = ["design.show_guides", "design.lock_guides", "design.clear_guides"];

/// A guide being dragged: a new one out of a ruler, or one of the design's.
pub struct Dragging {
    /// Which of the design's guides, by its place among them; None for a new one.
    index: Option<usize>,
    guide: RulerGuide,
    /// The pointer's over the guide's own ruler: letting go there takes the guide away.
    on_ruler: bool,
}

/// Where the guide is on screen, across for a line down and down for a line across.
fn on_screen(g: RulerGuide, m: Mapping) -> f32 {
    match g {
        RulerGuide::X(x) => m.pos((x, 0.0)).x,
        RulerGuide::Y(y) => m.pos((0.0, y)).y,
    }
}

/// The guide at `at` on screen that can be dragged, by its place among the design's.
fn near(design: &Design, m: Mapping, at: Pos2) -> Option<usize> {
    if design.guides.hidden || design.guides.locked {
        return None;
    }
    let off = |g: RulerGuide| match g {
        RulerGuide::X(_) => (on_screen(g, m) - at.x).abs(),
        RulerGuide::Y(_) => (on_screen(g, m) - at.y).abs(),
    };
    design
        .guides
        .lines
        .iter()
        .enumerate()
        .map(|(i, g)| (i, off(*g)))
        .filter(|(_, d)| *d <= GRAB_PX)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

fn cursor(g: RulerGuide) -> egui::CursorIcon {
    match g {
        RulerGuide::X(_) => egui::CursorIcon::ResizeColumn,
        RulerGuide::Y(_) => egui::CursorIcon::ResizeRow,
    }
}

/// A drag out of the top ruler starts a guide across; out of the left ruler, one down.
pub(super) fn rulers(ui: &Ui, doc: &mut Doc, area: Rect, draw: Rect, m: Mapping) {
    let top = Rect::from_min_max(pos2(draw.left(), area.top()), pos2(area.right(), draw.top()));
    let left = Rect::from_min_max(pos2(area.left(), draw.top()), pos2(draw.left(), area.bottom()));
    // Where the rulers are, for the tests to drag out of.
    #[cfg(test)]
    ui.data_mut(|d| d.insert_temp(egui::Id::new("design_rulers"), (top, left)));
    let id = ui.id().with(("ruler_guides", doc.id));
    for (rect, across) in [(top, true), (left, false)] {
        let tip = if across { "Drag down onto the mat for a guide across it" } else { "Drag onto the mat for a guide down it" };
        // Only the pointer drags guides out, so the rulers aren't stops for Tab.
        let r = ui.interact(rect, id.with(across), Sense::DRAG).on_hover_text(tip);
        if r.drag_started_by(PointerButton::Primary)
            && doc.view.ruler_guide.is_none()
            && let Some(p) = r.interact_pointer_pos()
        {
            let (x, y) = m.mm(p);
            let guide = if across { RulerGuide::Y(y) } else { RulerGuide::X(x) };
            doc.view.ruler_guide = Some(Dragging { index: None, guide, on_ruler: true });
        }
    }
}

/// A drag on the canvas that starts on a guide moves it; shapes and the selection's handles
/// come first. True while a guide's being dragged, so nothing else takes the drag.
pub(super) fn pointer(ui: &Ui, doc: &mut Doc, design: &Design, resp: &egui::Response, m: Mapping, slop: f64) -> bool {
    if doc.view.ruler_guide.is_some() {
        return true;
    }
    let origin = ui.input(|i| i.pointer.press_origin());
    if resp.drag_started_by(PointerButton::Primary)
        && let Some(start) = origin
        && !frame(design, &doc.view.selection).is_some_and(|f| handle_at(&f, m, start).is_some())
        && design.hit(m.mm(start), slop).is_none()
        && let Some(i) = near(design, m, start)
        && let Some(&guide) = design.guides.lines.get(i)
    {
        doc.view.ruler_guide = Some(Dragging { index: Some(i), guide, on_ruler: false });
        return true;
    }
    false
}

/// `v` snapped to the edges and middles of the shapes, the material, the other guides and
/// the grid, as a guide `drag` is.
fn snapped(design: &Design, drag: &Dragging, v: f64, m: Mapping) -> f64 {
    let (mut xs, mut ys) = snap_targets(design, &[]);
    let targets = if matches!(drag.guide, RulerGuide::X(_)) { &mut xs } else { &mut ys };
    // Not to where it was.
    if let Some(own) = drag.index.and_then(|i| design.guides.lines.get(i)).map(|g| g.at())
        && let Some(k) = targets.iter().position(|t| *t == own)
    {
        targets.remove(k);
    }
    v + snap_axis(&[v], targets, Some(grid_step(design.inches)), f64::from(SNAP_PX / m.zoom)).0
}

/// Move the guide being dragged with the pointer, and let it go when the button is: onto
/// the mat, or back onto its ruler to take it away. Each is one step to undo.
pub(super) fn follow(ui: &Ui, doc: &mut Doc, design: &Design, draw: Rect, m: Mapping) {
    let (pos, down, alt, now) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down(), i.modifiers.alt, i.time));
    let Some(drag) = &mut doc.view.ruler_guide else { return };
    if let Some(p) = pos {
        let ((x, y), across) = (m.mm(p), matches!(drag.guide, RulerGuide::Y(_)));
        let v = if across { y } else { x };
        let v = if design.snap && !alt { snapped(design, drag, v, m) } else { v };
        drag.guide = drag.guide.moved(v);
        drag.on_ruler = if across { p.y < draw.top() } else { p.x < draw.left() };
    }
    if down {
        return;
    }
    let Some(Dragging { index, guide, on_ruler }) = doc.view.ruler_guide.take() else { return };
    match (index, on_ruler) {
        // Back onto the ruler before it reached the mat.
        (None, true) => {}
        (None, false) => doc.edit_design("", now, |d| {
            d.guides.lines.push(guide);
            d.guides.hidden = false;
        }),
        (Some(i), true) => doc.edit_design("", now, |d| {
            if i < d.guides.lines.len() {
                d.guides.lines.remove(i);
            }
        }),
        (Some(i), false) => {
            if design.guides.lines.get(i).is_some_and(|g| *g != guide) {
                doc.edit_design("", now, |d| {
                    if let Some(g) = d.guides.lines.get_mut(i) {
                        *g = guide;
                    }
                });
            }
        }
    }
}

/// The guides, across the whole canvas; the one being dragged where it's going, with how
/// far along it is.
pub(super) fn paint(ui: &Ui, painter: &egui::Painter, doc: &Doc, design: &Design, hover: Option<Pos2>, m: Mapping, t: &Tokens) {
    let clip = painter.clip_rect();
    let line = |g: RulerGuide, width: f32| match g {
        RulerGuide::X(_) => painter.vline(on_screen(g, m), clip.y_range(), Stroke::new(width, COLOUR)),
        RulerGuide::Y(_) => painter.hline(clip.x_range(), on_screen(g, m), Stroke::new(width, COLOUR)),
    };
    let dragged = doc.view.ruler_guide.as_ref();
    if !design.guides.hidden {
        for (i, g) in design.guides.lines.iter().enumerate() {
            if dragged.is_none_or(|d| d.index != Some(i)) {
                line(*g, 1.0);
            }
        }
    }
    let Some(d) = dragged else {
        // Say which guides can be dragged by the cursor.
        let slop = f64::from(4.0 / m.zoom);
        if doc.view.drag.is_none()
            && !doc.view.drawing.on()
            && doc.view.points.is_none()
            && let Some(at) = hover.filter(|h| design.hit(m.mm(*h), slop).is_none())
            && let Some(g) = near(design, m, at).and_then(|i| design.guides.lines.get(i))
        {
            ui.ctx().set_cursor_icon(cursor(*g));
        }
        return;
    };
    ui.ctx().set_cursor_icon(cursor(d.guide));
    // Over its ruler it's about to go: it isn't drawn.
    if d.on_ruler {
        return;
    }
    line(d.guide, 1.5);
    let text = crate::design::length_text(d.guide.at(), design.inches);
    let galley = painter.layout_no_wrap(text, craft_ui::fonts::regular(type_size::CAPTION), COLOUR);
    let at = match d.guide {
        RulerGuide::X(_) => pos2(on_screen(d.guide, m) + 6.0, clip.top() + 6.0),
        RulerGuide::Y(_) => pos2(clip.left() + 6.0, on_screen(d.guide, m) - 6.0 - galley.size().y),
    };
    let r = Rect::from_min_size(at, galley.size()).expand2(vec2(4.0, 2.0));
    painter.rect_filled(r, CornerRadius::same(4), t.surface_raised);
    painter.galley(at, galley, COLOUR);
}

impl App {
    /// Whether one of these commands can run now; None for any other command.
    pub(in crate::app) fn guides_command_enabled(&self, id: &str) -> Option<bool> {
        if !COMMANDS.contains(&id) {
            return None;
        }
        let design = self.doc().filter(|d| d.project.is_design()).and_then(Doc::design);
        Some(if id == "design.clear_guides" { design.is_some_and(|d| !d.guides.lines.is_empty()) } else { design.is_some() })
    }

    /// Show or hide the guides, lock them or let them go, or clear them away. Returns false
    /// for any other command.
    pub(in crate::app) fn run_guides(&mut self, ctx: &egui::Context, id: &str) -> bool {
        if !COMMANDS.contains(&id) {
            return false;
        }
        let now = ctx.input(|i| i.time);
        let Some(d) = self.doc_mut().filter(|d| d.project.is_design()) else { return true };
        match id {
            "design.show_guides" => d.edit_design("", now, |d| d.guides.hidden = !d.guides.hidden),
            "design.lock_guides" => d.edit_design("", now, |d| d.guides.locked = !d.guides.locked),
            _ => d.edit_design("", now, |d| d.guides.lines.clear()),
        }
        true
    }
}

/// The guides, in the Mat section: shown or not, locked or not, and clearing them away.
pub(super) fn mat_rows(ui: &mut Ui, doc: &mut Doc, design: &Design, now: f64, t: &Tokens) {
    let g = &design.guides;
    if g.lines.is_empty() {
        note(ui, "Drag from a ruler onto the mat for a guide to snap to.", t);
        return;
    }
    ui.horizontal_wrapped(|ui| {
        let mut shown = !g.hidden;
        if ui.checkbox(&mut shown, "Show the guides").on_hover_text("Hidden, nothing snaps to them").changed() {
            doc.edit_design("", now, |d| d.guides.hidden = !shown);
        }
        let mut locked = g.locked;
        if ui.checkbox(&mut locked, "Lock the guides").on_hover_text("Leave them where they are, so they can't be dragged").changed() {
            doc.edit_design("", now, |d| d.guides.locked = locked);
        }
    });
    let tip = "To take one away, drag it back onto its ruler";
    if craft_ui::button(ui, "Clear the guides", Variant::Ghost).on_hover_text(tip).clicked() {
        doc.edit_design("", now, |d| d.guides.lines.clear());
    }
}

#[cfg(test)]
mod tests {
    use egui::Vec2;

    use super::*;
    use crate::design::geom::Point;

    const SIZE: Vec2 = vec2(1280.0, 800.0);

    fn frame(ctx: &egui::Context, app: &mut App, time: &mut f64, events: Vec<egui::Event>) {
        *time += 0.05;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)), time: Some(*time), events, ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    }

    fn run(ctx: &egui::Context, app: &mut App, time: &mut f64, commands: &[&str]) {
        for c in commands {
            app.pending.push((*c).into());
            frame(ctx, app, time, Vec::new());
        }
    }

    /// Press at `from`, move to `to` a step at a time, and let go.
    fn drag(ctx: &egui::Context, app: &mut App, time: &mut f64, from: Pos2, to: Pos2) {
        let press = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(ctx, app, time, vec![egui::Event::PointerMoved(from)]);
        frame(ctx, app, time, vec![press(from, true)]);
        for i in 1..=6 {
            frame(ctx, app, time, vec![egui::Event::PointerMoved(from + (to - from) * (i as f32 / 6.0))]);
        }
        frame(ctx, app, time, vec![press(to, false)]);
        frame(ctx, app, time, Vec::new());
    }

    /// A drag from one point on the mat to another.
    fn drag_mm(ctx: &egui::Context, app: &mut App, time: &mut f64, from: Point, to: Point) {
        let (from, to) = (screen(app, from), screen(app, to));
        drag(ctx, app, time, from, to);
    }

    fn design(app: &App) -> &Design {
        app.doc().and_then(Doc::design).unwrap()
    }

    /// Where a point on the mat is on screen.
    fn screen(app: &App, (x, y): Point) -> Pos2 {
        let v = &app.doc().unwrap().view;
        v.origin + vec2(x as f32 * v.zoom, y as f32 * v.zoom)
    }

    fn rulers(ctx: &egui::Context) -> (Rect, Rect) {
        ctx.data(|d| d.get_temp(egui::Id::new("design_rulers"))).unwrap()
    }

    #[test]
    fn guides_are_dragged_out_of_the_rulers_moved_and_put_back() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["design.add_square", "edit.select_all"]);
        assert!(!app.command_enabled("design.clear_guides") && app.command_enabled("design.show_guides"));
        let (top, left) = rulers(&ctx);
        // Out of the top ruler onto the mat: a guide across, 50 mm down.
        let to = screen(&app, (20.0, 50.0));
        drag(&ctx, &mut app, &mut time, pos2(to.x, top.center().y), to);
        assert_eq!(design(&app).guides.lines, vec![RulerGuide::Y(50.0)]);
        // Out of the left ruler, and back onto it before letting go: nothing.
        let on_mat = screen(&app, (60.0, 20.0));
        drag(&ctx, &mut app, &mut time, pos2(left.center().x, on_mat.y), pos2(left.center().x, on_mat.y + 30.0));
        assert_eq!(design(&app).guides.lines.len(), 1);
        // Moved down the mat, as a step to undo.
        drag_mm(&ctx, &mut app, &mut time, (20.0, 50.0), (20.0, 80.0));
        assert_eq!(design(&app).guides.lines, vec![RulerGuide::Y(80.0)]);
        run(&ctx, &mut app, &mut time, &["edit.undo"]);
        assert_eq!(design(&app).guides.lines, vec![RulerGuide::Y(50.0)]);
        run(&ctx, &mut app, &mut time, &["edit.redo"]);
        // Locked, it stays put, and a drag along it selects instead.
        run(&ctx, &mut app, &mut time, &["design.lock_guides"]);
        drag_mm(&ctx, &mut app, &mut time, (20.0, 80.0), (30.0, 100.0));
        assert_eq!(design(&app).guides.lines, vec![RulerGuide::Y(80.0)]);
        run(&ctx, &mut app, &mut time, &["design.lock_guides"]);
        // Dragged back onto its ruler, it's gone.
        let (from, to) = (screen(&app, (20.0, 80.0)), pos2(screen(&app, (20.0, 0.0)).x, top.center().y));
        drag(&ctx, &mut app, &mut time, from, to);
        assert!(design(&app).guides.lines.is_empty());
        // Out of the left ruler, a guide down; Clear the guides takes them all.
        drag(&ctx, &mut app, &mut time, pos2(left.center().x, on_mat.y), on_mat);
        assert_eq!(design(&app).guides.lines, vec![RulerGuide::X(60.0)]);
        assert!(app.command_enabled("design.clear_guides"));
        run(&ctx, &mut app, &mut time, &["design.show_guides"]);
        assert!(design(&app).guides.hidden);
        run(&ctx, &mut app, &mut time, &["design.show_guides", "design.clear_guides"]);
        assert!(design(&app).guides.is_default());
    }

    #[test]
    fn shapes_snap_to_the_guides() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["design.add_square"]);
        app.doc_mut().unwrap().edit_design("", 0.0, |d| d.guides.lines = vec![RulerGuide::X(60.5)]);
        frame(&ctx, &mut app, &mut time, Vec::new());
        // Points and the pen snap to what shapes do.
        assert!(snap_targets(design(&app), &[]).0.contains(&60.5));
        let s = design(&app).shapes[0].clone();
        let left = s.x - 25.0;
        // Its left edge dragged to just short of the guide meets it, rather than the grid.
        let from = screen(&app, (s.x, s.y));
        let to = screen(&app, (s.x + 60.3 - left, s.y + 10.0));
        drag(&ctx, &mut app, &mut time, from, to);
        let moved = design(&app).shapes[0].clone();
        assert!((moved.x - 25.0 - 60.5).abs() < 1e-9, "{}", moved.x - 25.0);
        // Hidden, it's nothing to snap to: the same drag meets the grid.
        run(&ctx, &mut app, &mut time, &["design.show_guides"]);
        drag_mm(&ctx, &mut app, &mut time, (moved.x, moved.y), (moved.x + 30.0, moved.y));
        let away = design(&app).shapes[0].clone();
        drag_mm(&ctx, &mut app, &mut time, (away.x, away.y), (away.x + 60.3 - (away.x - 25.0), away.y));
        let moved = &design(&app).shapes[0];
        assert!((moved.x - 25.0 - 60.0).abs() < 1e-9, "on the grid: {}", moved.x - 25.0);
    }
}
