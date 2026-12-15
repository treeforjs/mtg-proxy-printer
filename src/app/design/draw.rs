//! Drawing new shapes straight on the canvas. The pen puts down a point at each click, a
//! corner, or a smooth point with the curve's handles pulled out when the click's dragged;
//! clicking the first point again closes the shape. Freehand follows a drag, and makes the
//! stroke into a few smooth curves.

use egui::{Align2, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};

use craft_ui::Tokens;
use craft_ui::tokens::{space, type_size};

use super::super::App;
use super::super::commands::Mode;
use super::super::doc::Doc;
use super::{Commands, Guide, Mapping, SNAP_PX, View, grid_step, snap_axis, snap_targets};
use crate::design::freehand;
use crate::design::geom::{self, Affine, El, Point};
use crate::design::points::Piece;
use crate::design::{Design, Shape};

/// How near, on screen, the pointer has to be to a point to close the shape on it.
const GRAB_PX: f32 = 7.0;
/// A drag shorter than this, on screen, leaves a corner rather than pulling out handles.
const PULL_PX: f32 = 3.0;
/// How far, on screen, the curves made of a freehand stroke may stray from it.
const FIT_PX: f64 = 1.5;
/// A freehand stroke that ends this near where it started, on screen, is closed.
const CLOSE_PX: f64 = 12.0;
/// A freehand stroke shorter than this, on screen, is let go.
const SHORTEST_PX: f64 = 4.0;

/// What a drag on the canvas does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    /// Select and move shapes.
    #[default]
    Select,
    Pen,
    Freehand,
}

/// The tool in use and what it has drawn so far, on the mat.
#[derive(Default)]
pub struct Drawing {
    pub tool: Tool,
    /// The pen's line, until it's finished.
    line: Option<Piece>,
    /// The point of the line whose handles the drag is pulling out.
    pulling: Option<usize>,
    /// The drag started on the line's first point, to close it.
    closing: bool,
    /// Where the next point would go, snapped.
    hover: Option<Point>,
    /// The freehand stroke under way.
    stroke: Vec<Point>,
}

impl Drawing {
    /// Whether a tool for drawing is in use.
    pub fn on(&self) -> bool {
        self.tool != Tool::Select
    }

    /// The freehand tool, `stroke` drawn with it so far: for screenshots of drawing.
    pub fn sketch(&mut self, stroke: Vec<Point>) {
        *self = Self { tool: Tool::Freehand, stroke, ..Self::default() };
    }

    /// Let go of what's being drawn.
    fn cancel(&mut self) {
        let tool = self.tool;
        *self = Self { tool, ..Self::default() };
    }
}

/// Go back to selecting, letting go of anything half drawn.
pub(super) fn leave(view: &mut View) {
    if view.drawing.on() {
        view.drawing = Drawing::default();
        view.guides.clear();
    }
}

/// Go back to selecting in the Cut step, or once the points of a shape are being edited.
pub(super) fn check(view: &mut View, cut_step: bool) {
    if cut_step || view.points.is_some() {
        leave(view);
    }
}

/// `p` snapped to the edges and middles of the shapes and the material, the line's own
/// points and the grid, as shapes snap when they're moved; and the lines it snapped to.
fn snapped(design: &Design, line: Option<&Piece>, p: Point, m: Mapping, alt: bool) -> (Point, Vec<Guide>) {
    if !design.snap || alt {
        return (p, Vec::new());
    }
    let (mut xs, mut ys) = snap_targets(design, &[]);
    // The symmetry's centre, for lines out from it.
    if design.symmetry.on {
        let (x, y) = design.symmetry.centre_of(design);
        xs.push(x);
        ys.push(y);
    }
    for n in line.iter().flat_map(|l| &l.nodes) {
        xs.push(n.at.0);
        ys.push(n.at.1);
    }
    let tol = f64::from(SNAP_PX / m.zoom);
    let grid = Some(grid_step(design.inches));
    let (dx, gx) = snap_axis(&[p.0], &xs, grid, tol);
    let (dy, gy) = snap_axis(&[p.1], &ys, grid, tol);
    let guides = gx.map(Guide::X).into_iter().chain(gy.map(Guide::Y)).collect();
    ((p.0 + dx, p.1 + dy), guides)
}

/// Whether `at`, on screen, is on the line's first point.
fn on_first(line: Option<&Piece>, at: Pos2, m: Mapping) -> bool {
    line.and_then(|l| l.nodes.first()).is_some_and(|n| m.pos(n.at).distance(at) <= GRAB_PX)
}

/// The drawing tools' clicks and drags. Returns false when no drawing tool is in use.
pub(super) fn pointer(ui: &Ui, doc: &mut Doc, design: &Design, resp: &egui::Response, m: Mapping) -> bool {
    let (alt, origin, now) = ui.input(|i| (i.modifiers.alt, i.pointer.press_origin(), i.time));
    match doc.view.drawing.tool {
        Tool::Select => return false,
        Tool::Pen => pen(doc, design, resp, m, alt, origin, now),
        Tool::Freehand => draw_freehand(doc, resp, m, origin, now),
    }
    true
}

fn pen(doc: &mut Doc, design: &Design, resp: &egui::Response, m: Mapping, alt: bool, origin: Option<Pos2>, now: f64) {
    let dr = &mut doc.view.drawing;
    let hover = resp.hover_pos().map(|h| snapped(design, dr.line.as_ref(), m.mm(h), m, alt));
    dr.hover = hover.as_ref().map(|h| h.0);
    doc.view.guides = if dr.pulling.is_none() { hover.map(|h| h.1).unwrap_or_default() } else { Vec::new() };

    // A double click finishes the line; its first click put down the last point.
    if resp.double_clicked() {
        if dr.line.is_some() {
            finish(doc, false, now);
        }
        return;
    }
    if resp.clicked_by(egui::PointerButton::Primary)
        && let Some(at) = resp.interact_pointer_pos()
    {
        let (p, _) = snapped(design, dr.line.as_ref(), m.mm(at), m, alt);
        let line = dr.line.get_or_insert_with(Piece::default);
        if line.nodes.len() > 1 && on_first(Some(&*line), at, m) {
            if line.can_close() {
                finish(doc, true, now);
            }
        } else if !line.nodes.last().is_some_and(|n| m.pos(n.at).distance(at) <= GRAB_PX) {
            line.place(p);
        }
        return;
    }

    if resp.drag_started_by(egui::PointerButton::Primary)
        && let Some(start) = origin
    {
        let (p, _) = snapped(design, dr.line.as_ref(), m.mm(start), m, alt);
        let line = dr.line.get_or_insert_with(Piece::default);
        if line.nodes.len() > 1 && on_first(Some(&*line), start, m) {
            dr.closing = true;
            dr.pulling = Some(0);
        } else {
            line.place(p);
            dr.pulling = Some(line.nodes.len() - 1);
        }
    }
    if resp.dragged_by(egui::PointerButton::Primary)
        && let (Some(i), Some(at), Some(line)) = (dr.pulling, resp.interact_pointer_pos(), dr.line.as_mut())
        && let Some(n) = line.nodes.get(i).copied()
    {
        if m.pos(n.at).distance(at) >= PULL_PX {
            line.pull(i, m.mm(at));
        } else if !dr.closing {
            line.pull(i, n.at);
        }
    }
    if resp.drag_stopped() {
        let closing = std::mem::take(&mut dr.closing);
        dr.pulling = None;
        if closing && dr.line.as_ref().is_some_and(Piece::can_close) {
            finish(doc, true, now);
        }
    }
}

fn draw_freehand(doc: &mut Doc, resp: &egui::Response, m: Mapping, origin: Option<Pos2>, now: f64) {
    let dr = &mut doc.view.drawing;
    dr.hover = None;
    if resp.drag_started_by(egui::PointerButton::Primary)
        && let Some(start) = origin
    {
        dr.stroke = vec![m.mm(start)];
    }
    if resp.dragged_by(egui::PointerButton::Primary)
        && let Some(at) = resp.interact_pointer_pos()
        && let Some(&last) = dr.stroke.last()
        && m.pos(last).distance(at) >= 1.0
    {
        dr.stroke.push(m.mm(at));
    }
    if resp.drag_stopped() && !dr.stroke.is_empty() {
        let stroke = std::mem::take(&mut dr.stroke);
        let z = f64::from(m.zoom);
        let long: f64 = stroke.windows(2).map(|w| if let [a, b] = w { geom::dist(*a, *b) } else { 0.0 }).sum();
        if long * z >= SHORTEST_PX
            && let Some(piece) = freehand::fit(&stroke, FIT_PX / z, CLOSE_PX / z)
        {
            add(doc, &piece.to_els(), piece.closed, now);
        }
    }
}

/// Make the pen's line a shape: closed, or left open as a line.
fn finish(doc: &mut Doc, close: bool, now: f64) {
    let dr = &mut doc.view.drawing;
    let Some(mut line) = dr.line.take() else { return };
    (dr.pulling, dr.closing) = (None, false);
    line.closed = close;
    if close || line.nodes.len() > 1 {
        add(doc, &line.to_els(), close, now);
    }
}

/// A new shape of the outline, selected, as one step to undo: with symmetry on, with its
/// copies round the centre, grouped with it or welded with it as the symmetry says.
fn add(doc: &mut Doc, path: &[El], closed: bool, now: f64) {
    if path.is_empty() {
        return;
    }
    let shape = Shape::from_path(path, if closed { "Shape" } else { "Line" });
    let mut made = Vec::new();
    doc.edit_design("", now, |d| {
        let id = d.add(shape);
        let how = d.symmetry;
        made = if how.draws() { d.symmetric(&[id], &how) } else { Vec::new() };
        if made.is_empty() {
            made = vec![id];
        }
    });
    if !made.is_empty() {
        doc.view.selection = made;
    }
}

/// Enter finishes the pen's line, Backspace takes its last point back, and Escape lets go
/// of what's being drawn, or, with nothing drawn, goes back to selecting.
pub(super) fn keys(ui: &Ui, doc: &mut Doc) {
    if !doc.view.drawing.on() || !super::keys_here(ui, doc) {
        return;
    }
    let drawing = doc.view.drawing.line.is_some();
    let (mut escape, mut enter, mut back) = (false, false, false);
    let now = ui.input_mut(|i| {
        i.events.retain(|e| {
            let egui::Event::Key { key, pressed: true, modifiers, .. } = e else { return true };
            if modifiers.command || modifiers.alt {
                return true;
            }
            match key {
                egui::Key::Escape => escape = true,
                egui::Key::Enter if drawing => enter = true,
                egui::Key::Backspace if drawing => back = true,
                _ => return true,
            }
            false
        });
        i.time
    });
    let dr = &mut doc.view.drawing;
    if escape {
        if dr.line.is_some() || !dr.stroke.is_empty() {
            dr.cancel();
        } else {
            leave(&mut doc.view);
        }
    } else if enter {
        finish(doc, false, now);
    } else if back && let Some(line) = &mut dr.line {
        line.nodes.pop();
        if line.nodes.is_empty() {
            dr.cancel();
        }
    }
}

fn pos(p: Point) -> Pos2 {
    pos2(p.0 as f32, p.1 as f32)
}

/// Draw an outline on screen, in mat millimetres.
fn outline(painter: &egui::Painter, path: &[El], m: Mapping, stroke: Stroke) {
    let z = f64::from(m.zoom);
    let screen = Affine([z, 0.0, 0.0, z, f64::from(m.origin.x), f64::from(m.origin.y)]);
    for poly in geom::flatten(&geom::transform(path, &screen), 0.25) {
        let pts: Vec<Pos2> = poly.pts.iter().map(|&p| pos(p)).collect();
        painter.add(if poly.closed { egui::Shape::closed_line(pts, stroke) } else { egui::Shape::line(pts, stroke) });
    }
}

/// What's drawn so far, as outlines on the mat: the pen's line, or the freehand stroke.
fn drawn(dr: &Drawing) -> Vec<El> {
    match &dr.line {
        Some(l) => Piece { closed: false, ..l.clone() }.to_els(),
        None => {
            let mut pts = dr.stroke.iter().copied();
            let first = pts.next().map(El::Move);
            first.into_iter().chain(pts.map(El::Line)).collect()
        }
    }
}

/// The copies of what's drawn so far round the symmetry's centre, as they'll be made: none
/// while symmetry is off, or nothing's drawn.
pub(super) fn copies(doc: &Doc, design: &Design) -> Vec<Vec<El>> {
    let path = drawn(&doc.view.drawing);
    if !design.symmetry.draws() || path.len() < 2 {
        return Vec::new();
    }
    let centre = super::symmetry::centre(doc, design);
    design.symmetry.copies(centre).iter().map(|m| geom::transform(&path, m)).collect()
}

/// What's been drawn so far: the pen's line, its points and the handles being pulled, and
/// the stretch to where the next point would go; or the freehand stroke. With symmetry on,
/// its copies round the centre, fainter. And how to go on, along the bottom.
pub(super) fn overlay(ui: &Ui, painter: &egui::Painter, doc: &Doc, design: &Design, m: Mapping, t: &Tokens) {
    let dr = &doc.view.drawing;
    if !dr.on() {
        return;
    }
    let line = Stroke::new(1.5, t.accent);
    let thin = Stroke::new(1.0, t.accent);
    for copy in copies(doc, design) {
        outline(painter, &copy, m, Stroke::new(1.5, t.accent.gamma_multiply(0.55)));
    }
    if dr.stroke.len() > 1 {
        painter.add(egui::Shape::line(dr.stroke.iter().map(|&p| m.pos(p)).collect(), line));
    }
    let closable = |at: Point| dr.line.as_ref().is_some_and(|l| l.nodes.len() > 1 && l.can_close() && on_first(Some(l), m.pos(at), m));
    if let Some(l) = &dr.line {
        outline(painter, &Piece { closed: false, ..l.clone() }.to_els(), m, line);
        // The stretch the next click would draw: to the first point, when it closes.
        if dr.pulling.is_none()
            && let (Some(h), Some(last), Some(first)) = (dr.hover, l.nodes.last(), l.nodes.first())
        {
            let c1 = last.after.unwrap_or(last.at);
            let next = if closable(h) { El::Cubic(c1, first.before.unwrap_or(first.at), first.at) } else { El::Cubic(c1, h, h) };
            outline(painter, &[El::Move(last.at), next], m, thin);
        }
        // The handles of the point being pulled, or else the last one put down.
        let shown = dr.pulling.or(l.nodes.len().checked_sub(1));
        if let Some(n) = shown.and_then(|i| l.nodes.get(i)) {
            for h in [n.before, n.after].into_iter().flatten() {
                painter.line_segment([m.pos(n.at), m.pos(h)], thin);
                painter.circle(m.pos(h), 3.5, t.surface_raised, thin);
            }
        }
        for (i, n) in l.nodes.iter().enumerate() {
            let c = m.pos(n.at);
            let first = i == 0 && dr.hover.is_some_and(closable);
            let fill = if first { t.accent } else { t.surface_raised };
            if n.smooth {
                painter.circle(c, 4.0, fill, line);
            } else {
                let size = if first { 9.0 } else { 7.0 };
                painter.rect(Rect::from_center_size(c, vec2(size, size)), CornerRadius::same(1), fill, line, StrokeKind::Middle);
            }
        }
    }
    if dr.hover.is_some() || !dr.stroke.is_empty() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    let hint = match (dr.tool, &dr.line) {
        (Tool::Pen, None) => "Click to put down a point, or drag to pull out a curve. Escape when you're done.",
        (Tool::Pen, Some(_)) => {
            "Click the first point to close the shape; Enter or a double-click finishes the line. Backspace takes back the last point; Escape lets go of it all."
        }
        _ => "Drag to draw. End where you started to close the shape. Escape when you're done.",
    };
    let clip = painter.clip_rect();
    painter.text(
        pos2(clip.center().x, clip.bottom() - space::XL),
        Align2::CENTER_BOTTOM,
        hint,
        craft_ui::fonts::regular(type_size::BODY),
        t.text_muted,
    );
}

/// The tools at the top of the rail, the one in use lit, and symmetry, lit while it's on.
pub(super) fn rail_buttons(ui: &mut Ui, tool: Tool, symmetry: bool, commands: &mut Commands) {
    let tools = [
        (Tool::Select, "mouse-pointer-2", "Select: click a shape to select it, drag to move it", "design.select_tool"),
        (Tool::Pen, "pen-tool", "Pen: click for corners, drag for curves", "design.pen"),
        (Tool::Freehand, "signature", "Freehand: drag to draw", "design.freehand"),
    ];
    for (t, icon, tip, command) in tools {
        if super::rail_button(ui, icon, tip, command, t == tool) {
            commands.push(command.into());
        }
    }
    if super::rail_button(ui, "snowflake", "Symmetry: what you draw repeats round a centre", "design.symmetry", symmetry) {
        commands.push("design.symmetry".into());
    }
}

impl App {
    /// Whether a drawing tool's command can run now; None for any other command.
    pub(in crate::app) fn draw_command_enabled(&self, id: &str) -> Option<bool> {
        match id {
            "design.pen" | "design.freehand" => Some(true),
            "design.select_tool" => Some(self.designing()),
            _ => None,
        }
    }

    /// Pick a tool, starting a design if there isn't one open. Returns false for any other
    /// command.
    pub(in crate::app) fn run_drawing(&mut self, id: &str) -> bool {
        let tool = match id {
            "design.select_tool" => Tool::Select,
            "design.pen" => Tool::Pen,
            "design.freehand" => Tool::Freehand,
            _ => return false,
        };
        if tool != Tool::Select && !self.designing() {
            self.new_design();
        }
        let Some(d) = self.doc_mut().filter(|d| d.project.is_design()) else { return true };
        leave(&mut d.view);
        if tool != Tool::Select {
            d.view.drawing.tool = tool;
            d.view.points = None;
            d.view.drag = None;
        }
        self.home = false;
        self.mode = Mode::Cards;
        true
    }
}

#[cfg(test)]
mod tests {
    use egui::{Event, Vec2};

    use super::super::points::tests::Window;
    use super::*;
    use crate::design::symmetry::{Join, Symmetry};
    use crate::design::{COLOURS, Kind};

    fn shapes(w: &Window) -> Vec<Shape> {
        w.doc().design().unwrap().shapes.clone()
    }

    /// The new shape's points and handles on the mat.
    fn points(s: &Shape) -> Piece {
        let o = s.points().unwrap().mapped(&s.matrix());
        assert_eq!(o.pieces.len(), 1);
        o.pieces[0].clone()
    }

    /// The same, but for rounding on the way to the screen and back.
    fn near(a: Point, b: Point) -> bool {
        geom::dist(a, b) < 1e-3
    }

    /// A click at a point on the mat, long enough after the last not to make a double click.
    fn click(w: &mut Window, p: Point) {
        let at = w.screen(p);
        w.click(at);
        for _ in 0..8 {
            w.frame(Vec::new());
        }
    }

    #[test]
    fn the_pen_draws_corners_and_curves_and_closes_on_the_first_point() {
        let mut w = Window::new();
        w.run(&["design.add_square"]);
        if let Some(d) = w.app.doc_mut() {
            d.edit_design("", 0.0, |d| d.snap = false);
        }
        w.run(&["design.pen"]);
        assert_eq!(w.doc().view.drawing.tool, Tool::Pen);
        let mm = w.mm();
        let (a, b, c) = ((20.0, 20.0), (60.0, 20.0), (60.0, 60.0));
        click(&mut w, a);
        click(&mut w, b);
        // A drag pulls the handles out of the point it puts down.
        w.drag(w.screen(c), Vec2::new(10.0 * mm, 0.0));
        assert_eq!(shapes(&w).len(), 1, "not finished yet");
        click(&mut w, a);
        let all = shapes(&w);
        assert_eq!(all.len(), 2);
        let s = &all[1];
        assert!(matches!(s.kind, Kind::Path { .. }) && s.is_closed());
        assert_eq!(s.colour, COLOURS[1], "the design's next colour");
        assert_eq!(w.doc().view.selection, vec![s.id]);
        let p = points(s);
        assert!(p.closed);
        let ats: Vec<Point> = p.nodes.iter().map(|n| n.at).collect();
        assert!(ats.len() == 3 && near(ats[0], a) && near(ats[1], b) && near(ats[2], c), "{ats:?}");
        let n = p.nodes[2];
        assert!(n.smooth, "{n:?}");
        assert!(near(n.after.unwrap(), (70.0, 60.0)) && near(n.before.unwrap(), (50.0, 60.0)), "{n:?}");
        assert!(p.nodes[0].before.is_none() && p.nodes[1].after.is_none(), "corners: {p:?}");
        // Still the pen, to draw another; one undo takes the shape away.
        assert_eq!(w.doc().view.drawing.tool, Tool::Pen);
        w.run(&["edit.undo"]);
        assert_eq!(shapes(&w).len(), 1);
        w.run(&["edit.redo"]);
        assert_eq!(shapes(&w).len(), 2);
    }

    #[test]
    fn enter_or_a_double_click_finishes_a_line_and_escape_lets_go() {
        let mut w = Window::new();
        w.run(&["design.pen"]);
        assert!(w.app.designing(), "a design was started");
        if let Some(d) = w.app.doc_mut() {
            d.edit_design("", 0.0, |d| d.snap = false);
        }
        click(&mut w, (20.0, 20.0));
        click(&mut w, (40.0, 30.0));
        w.key(egui::Key::Enter);
        let all = shapes(&w);
        assert_eq!(all.len(), 1);
        assert!(!all[0].is_closed());
        assert_eq!(points(&all[0]).nodes.len(), 2);

        // A double click puts down the last point and finishes.
        click(&mut w, (20.0, 50.0));
        click(&mut w, (40.0, 50.0));
        let end = w.screen((60.0, 70.0));
        w.frame(vec![Event::PointerMoved(end)]);
        for pressed in [true, false, true, false] {
            w.press(end, pressed);
        }
        w.frame(Vec::new());
        let all = shapes(&w);
        assert_eq!(all.len(), 2);
        assert_eq!(points(&all[1]).nodes.len(), 3);

        // Escape lets go of the line being drawn, then of the pen.
        click(&mut w, (20.0, 80.0));
        click(&mut w, (40.0, 80.0));
        w.key(egui::Key::Escape);
        assert_eq!(shapes(&w).len(), 2);
        assert_eq!(w.doc().view.drawing.tool, Tool::Pen);
        assert!(w.doc().view.drawing.line.is_none());
        w.key(egui::Key::Escape);
        assert_eq!(w.doc().view.drawing.tool, Tool::Select);
        assert_eq!(w.doc().view.selection, vec![all[1].id], "the last shape drawn stays selected");
    }

    /// Symmetry set as `how`, about (100, 100).
    fn symmetry(w: &mut Window, how: Symmetry) {
        if let Some(d) = w.app.doc_mut() {
            d.edit_design("", 0.0, |d| d.symmetry = Symmetry { centre: Some((100.0, 100.0)), ..how });
        }
    }

    /// Press, drag through the points on the mat, and let go. `during` is called before
    /// letting go.
    fn stroke(w: &mut Window, pts: &[Point], during: impl FnOnce(&Window)) {
        let at: Vec<Pos2> = pts.iter().map(|&p| w.screen(p)).collect();
        w.frame(vec![Event::PointerMoved(at[0])]);
        w.press(at[0], true);
        for &p in &at[1..] {
            w.frame(vec![Event::PointerMoved(p)]);
        }
        during(w);
        w.press(at[at.len() - 1], false);
        w.frame(Vec::new());
    }

    #[test]
    fn with_symmetry_every_copy_shows_as_it_is_drawn_and_comes_in_one_undo_step() {
        let mut w = Window::new();
        w.run(&["design.freehand"]);
        let on = Symmetry { on: true, count: 6, mirror: true, ..Symmetry::default() };
        symmetry(&mut w, on);
        // A line out from near the centre, off the line straight up from it.
        let line: Vec<Point> = (0..=20).map(|i| (105.0 + f64::from(i), 90.0 - 2.0 * f64::from(i))).collect();
        stroke(&mut w, &line, |w| {
            let shown = copies(w.doc(), w.doc().design().unwrap());
            assert_eq!(shown.len(), 11, "every copy shows while it's drawn");
            assert!(shapes(w).is_empty(), "nothing is made until it's let go");
        });
        let all = shapes(&w);
        assert_eq!(all.len(), 12);
        assert_eq!(w.doc().view.selection.len(), 12, "all of them selected");
        assert_eq!(w.doc().design().unwrap().units(&w.doc().view.selection).len(), 1, "as a group");
        assert!(copies(w.doc(), w.doc().design().unwrap()).is_empty(), "nothing being drawn");
        w.run(&["edit.undo"]);
        assert!(shapes(&w).is_empty(), "one step to undo");
        w.run(&["edit.redo"]);
        assert_eq!(shapes(&w).len(), 12);
        // Off, or one round, it's drawn once.
        for how in [Symmetry { on: false, ..on }, Symmetry { count: 1, ..on }] {
            symmetry(&mut w, how);
            let before = shapes(&w).len();
            stroke(&mut w, &line, |w| assert!(copies(w.doc(), w.doc().design().unwrap()).is_empty()));
            assert_eq!(shapes(&w).len(), before + 1);
        }
        // Welded, a loop drawn across the line straight up and the one halfway along the sector
        // is one outline with its eleven copies.
        symmetry(&mut w, Symmetry { join: Join::Weld, ..on });
        let before = shapes(&w).len();
        let petal: Vec<Point> =
            (0..=72).map(|i| f64::from(i) * 5.0_f64.to_radians()).map(|t| (100.0 + 9.0 * t.cos() + 4.0, 100.0 - 14.0 - 18.0 * t.sin())).collect();
        stroke(&mut w, &petal, |_| {});
        let all = shapes(&w);
        assert_eq!(all.len(), before + 1, "welded into one");
        let welded = all.last().unwrap();
        assert!(welded.is_closed() && crate::design::boolean::area(welded).len() == 1);
    }

    #[test]
    fn with_symmetry_the_pen_and_the_shapes_on_the_rail_go_round_the_centre() {
        let mut w = Window::new();
        w.run(&["design.pen"]);
        symmetry(&mut w, Symmetry { on: true, count: 4, mirror: false, ..Symmetry::default() });
        if let Some(d) = w.app.doc_mut() {
            d.edit_design("", 0.0, |d| d.snap = false);
        }
        for p in [(110.0, 80.0), (130.0, 70.0), (120.0, 60.0), (110.0, 80.0)] {
            click(&mut w, p);
        }
        let all = shapes(&w);
        assert_eq!(all.len(), 4, "four round");
        assert!(all.iter().all(Shape::is_closed));
        // The copy turned a quarter: its first point is (100 + 20, 100 + 10).
        assert!(all.iter().any(|s| points(s).nodes.iter().any(|n| near(n.at, (120.0, 110.0)))));
        w.run(&["edit.undo"]);
        assert!(shapes(&w).is_empty());
        // A heart from the rail goes round too, as one step; text doesn't.
        symmetry(&mut w, Symmetry { on: true, count: 6, mirror: true, ..Symmetry::default() });
        w.run(&["design.add_heart"]);
        assert_eq!(shapes(&w).len(), 12);
        assert_eq!(w.doc().view.selection.len(), 12);
        w.run(&["edit.undo"]);
        assert!(shapes(&w).is_empty());
        w.run(&["design.add_text"]);
        assert_eq!(shapes(&w).len(), 1);
    }

    #[test]
    fn a_freehand_loop_becomes_a_closed_shape_of_a_few_points() {
        let mut w = Window::new();
        w.run(&["design.freehand"]);
        let centre = (80.0, 80.0);
        let stroke: Vec<Pos2> =
            (0..=70).map(|i| f64::from(i) * 5.0_f64.to_radians()).map(|a| w.screen((centre.0 + 30.0 * a.cos(), centre.1 + 30.0 * a.sin()))).collect();
        w.frame(vec![Event::PointerMoved(stroke[0])]);
        w.press(stroke[0], true);
        for &p in &stroke[1..] {
            w.frame(vec![Event::PointerMoved(p)]);
        }
        w.press(stroke[stroke.len() - 1], false);
        w.frame(Vec::new());
        let all = shapes(&w);
        assert_eq!(all.len(), 1);
        let p = points(&all[0]);
        assert!(p.closed && p.nodes.len() <= 8, "{p:?}");
        for n in &p.nodes {
            let r = geom::dist(n.at, centre);
            assert!((r - 30.0).abs() < 1.0, "{r}");
        }
        assert_eq!(w.doc().view.selection, vec![all[0].id]);
        // Picking the select tool goes back to selecting.
        w.run(&["design.select_tool"]);
        assert!(!w.doc().view.drawing.on());
    }
}
