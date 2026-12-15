//! Editing a shape's points on the canvas: its points, and the handles of the selected ones,
//! shown on it to drag; points added where the outline is clicked and taken out with Delete;
//! and a bar of what else to do with them: corners, smooth points, straight and curved
//! stretches, and splitting and joining the outline.

use egui::{Align2, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};

use craft_ui::tokens::{space, type_size};
use craft_ui::{Tip, Toast, Tokens, Variant};

use super::super::App;
use super::super::doc::Doc;
use super::panel::note;
use super::{Guide, Mapping, SNAP_PX, View, floating_frame, grid_step, snap_axis, snap_targets};
use crate::design::geom::{self, Affine, Bounds, El, Point};
use crate::design::points::{At, Outline, Side, sub};
use crate::design::{Design, Kind, Shape};

/// How near, on screen, a point or handle has to be to be grabbed, or the outline to be
/// clicked to add a point.
const GRAB_PX: f32 = 7.0;
/// How big a point is drawn.
const POINT_PX: f32 = 7.0;

/// What there is to do with the points, for the palette, the bar and the inspector.
const COMMANDS: [&str; 8] = [
    "design.edit_points",
    "design.points_done",
    "design.points_corner",
    "design.points_smooth",
    "design.points_straight",
    "design.points_curved",
    "design.points_split",
    "design.points_join",
];

/// The bar's buttons: icon, what it does, command.
const BAR: [(&str, &str, &str); 6] = [
    ("chevron-up", "Corner: the handles move on their own", "design.points_corner"),
    ("square-round-corner", "Smooth: the handles stay in line, so the outline goes round the point", "design.points_smooth"),
    ("slash", "Straight: the lines from the points straight", "design.points_straight"),
    ("spline", "Curved: the lines from the points get handles, to bend them", "design.points_curved"),
    ("unlink-2", "Split the outline at the point", "design.points_split"),
    ("link-2", "Join the two end points", "design.points_join"),
];

/// Editing one shape's points.
pub struct Editing {
    pub id: u64,
    /// The selected points.
    pub selected: Vec<At>,
    drag: Option<PointDrag>,
    /// The outline as the drag under way leaves it, in the shape's frame when it started.
    dragged: Option<Outline>,
    /// The outline as it was last edited here, with which of its points were made corners
    /// or smooth, and the path the shape kept it as. Once the path's changed some other way
    /// (undone, say), the points are read from it again.
    kept: Option<(Vec<El>, Outline)>,
}

enum PointDrag {
    /// The selected points, from where the drag started on the mat; `grabbed` snaps.
    Points {
        from: Point,
        grabbed: At,
        base: Outline,
    },
    Handle {
        at: At,
        side: Side,
        base: Outline,
    },
    /// A stretch of the outline, bent from the point grabbed, `t` of the way along it.
    Bend {
        piece: usize,
        seg: usize,
        t: f64,
        from: Point,
        base: Outline,
    },
    /// A box to select the points inside, on the mat.
    Band {
        from: Point,
        to: Point,
    },
}

impl Editing {
    pub fn new(id: u64) -> Self {
        Self { id, selected: Vec::new(), drag: None, dragged: None, kept: None }
    }

    /// The shape's points, as they were last edited here if it hasn't changed since.
    fn outline(&self, s: &Shape) -> Option<Outline> {
        if !s.has_points() {
            return None;
        }
        let path = s.outline();
        match &self.kept {
            Some((kept, o)) if *kept == path => Some(o.clone()),
            _ => Some(Outline::from_els(&path)),
        }
    }
}

/// Start editing a shape's points.
pub(super) fn start(view: &mut View, id: u64) {
    view.points = Some(Editing::new(id));
    view.drag = None;
}

/// Stop editing once the shape is gone, can't be edited, or isn't selected any more.
pub(super) fn check(view: &mut View, design: &Design, cut_step: bool) {
    if let Some(ed) = &view.points
        && (cut_step || !view.selection.contains(&ed.id) || !design.get(ed.id).is_some_and(|s| s.has_points() && !s.locked))
    {
        view.points = None;
    }
}

/// From the shape's own frame to points on screen.
fn to_screen(s: &Shape, m: Mapping) -> Affine {
    let z = f64::from(m.zoom);
    s.matrix().then(&Affine([z, 0.0, 0.0, z, f64::from(m.origin.x), f64::from(m.origin.y)]))
}

fn pos(p: Point) -> Pos2 {
    pos2(p.0 as f32, p.1 as f32)
}

/// The handles shown: the selected points' own, and those of the points either side that
/// bend the stretches to them.
fn shown_handles(o: &Outline, selected: &[At]) -> Vec<(At, Side, Point)> {
    let mut out: Vec<(At, Side, Point)> = Vec::new();
    let mut add = |at: At, side: Side| {
        if let Some(h) = o.node(at).and_then(|n| n.handle(side))
            && !out.iter().any(|(a, s, _)| *a == at && *s == side)
        {
            out.push((at, side, h));
        }
    };
    for &(p, i) in selected {
        let Some(piece) = o.pieces.get(p) else { continue };
        add((p, i), Side::Before);
        add((p, i), Side::After);
        if let Some(j) = piece.prev(i) {
            add((p, j), Side::After);
        }
        if let Some(j) = piece.next(i) {
            add((p, j), Side::Before);
        }
    }
    out
}

enum Target {
    Handle(At, Side),
    Point(At),
    /// A stretch of the outline: (piece, stretch, how far along).
    Seg(usize, usize, f64),
}

/// What's under `p` on screen: a handle, a point, or the outline between them.
fn target(o: &Outline, selected: &[At], screen: &Affine, p: Pos2) -> Option<Target> {
    let p = (f64::from(p.x), f64::from(p.y));
    let grab = f64::from(GRAB_PX);
    let nearest = |items: Vec<(Target, Point)>| {
        items.into_iter().map(|(t, q)| (t, geom::dist(screen.apply(q), p))).filter(|(_, d)| *d <= grab).min_by(|a, b| a.1.total_cmp(&b.1))
    };
    let handles = shown_handles(o, selected).into_iter().map(|(at, side, h)| (Target::Handle(at, side), h)).collect();
    if let Some((t, _)) = nearest(handles) {
        return Some(t);
    }
    let points = o.every().into_iter().filter_map(|at| o.node(at).map(|n| (Target::Point(at), n.at))).collect();
    if let Some((t, _)) = nearest(points) {
        return Some(t);
    }
    o.nearest(screen, p).filter(|n| n.3 <= grab).map(|(piece, seg, t, _)| Target::Seg(piece, seg, t))
}

/// Keep the edited outline as the shape's, as one undo step (or, with a key, one step for
/// edits close together), and keep editing it with `selected` selected.
fn commit(doc: &mut Doc, id: u64, o: &Outline, selected: Vec<At>, key: &'static str, now: f64) {
    let Some(shape) = doc.design().and_then(|d| d.get(id)) else { return };
    let path = o.to_els();
    // Only a point made a corner or smooth: the shape's drawn the same, so nothing changes.
    if shape.outline() == path {
        if let Some(ed) = &mut doc.view.points {
            ed.kept = Some((path, o.clone()));
            ed.selected = selected;
        }
        return;
    }
    let mut kept = None;
    doc.edit_design(key, now, |d| kept = d.set_points(id, o));
    let path = doc.design().and_then(|d| d.get(id)).map(Shape::outline);
    match (kept, path) {
        (Some(kept), Some(path)) => {
            if let Some(ed) = &mut doc.view.points {
                ed.kept = Some((path, kept));
                ed.selected = selected;
            }
        }
        // Every point's gone, and the shape with them.
        _ => doc.view.points = None,
    }
}

/// Clicks select points and add them, drags move points and handles and bend the outline,
/// or draw a box to select points within. Returns false when the pointer isn't for the
/// points: a click away from the shape stops editing and selects what's there.
pub(super) fn pointer(ui: &Ui, doc: &mut Doc, design: &Design, resp: &egui::Response, m: Mapping, slop: f64) -> bool {
    let Some(ed) = &doc.view.points else { return false };
    let id = ed.id;
    let (Some(shape), Some(outline)) = (design.get(id), design.get(id).and_then(|s| ed.outline(s))) else {
        doc.view.points = None;
        return false;
    };
    let screen = to_screen(shape, m);
    let Some(inv) = shape.matrix().invert() else { return false };
    let (shift, alt, origin, now) = ui.input(|i| (i.modifiers.shift || i.modifiers.command, i.modifiers.alt, i.pointer.press_origin(), i.time));

    if resp.clicked_by(egui::PointerButton::Primary) {
        let Some(at) = resp.interact_pointer_pos() else { return true };
        let selected = ed.selected.clone();
        match target(&outline, &selected, &screen, at) {
            Some(Target::Point(p)) => {
                if let Some(ed) = &mut doc.view.points {
                    if !shift {
                        ed.selected = vec![p];
                    } else if ed.selected.contains(&p) {
                        ed.selected.retain(|q| *q != p);
                    } else {
                        ed.selected.push(p);
                    }
                }
            }
            Some(Target::Handle(..)) => {}
            Some(Target::Seg(piece, seg, t)) => {
                let mut o = outline;
                if let Some(new) = o.insert(piece, seg, t) {
                    commit(doc, id, &o, vec![new], "", now);
                }
            }
            None if shape.hit(m.mm(at), slop) => {
                if let Some(ed) = &mut doc.view.points
                    && !shift
                {
                    ed.selected.clear();
                }
            }
            None => {
                doc.view.points = None;
                return false;
            }
        }
        return true;
    }

    if resp.drag_started_by(egui::PointerButton::Primary)
        && let Some(start) = origin
    {
        let p = m.mm(start);
        let selected = ed.selected.clone();
        let found = target(&outline, &selected, &screen, start);
        let Some(ed) = &mut doc.view.points else { return true };
        ed.drag = Some(match found {
            Some(Target::Handle(at, side)) => PointDrag::Handle { at, side, base: outline.clone() },
            Some(Target::Point(at)) => {
                if !ed.selected.contains(&at) {
                    if !shift {
                        ed.selected.clear();
                    }
                    ed.selected.push(at);
                }
                PointDrag::Points { from: p, grabbed: at, base: outline.clone() }
            }
            Some(Target::Seg(piece, seg, t)) => PointDrag::Bend { piece, seg, t, from: p, base: outline.clone() },
            None => PointDrag::Band { from: p, to: p },
        });
    }

    if resp.dragged_by(egui::PointerButton::Primary)
        && let Some(now_at) = resp.interact_pointer_pos()
    {
        let p = m.mm(now_at);
        let snap = design.snap && !alt;
        let mut guides = Vec::new();
        let Some(ed) = &mut doc.view.points else { return true };
        let selected = ed.selected.clone();
        // A move on the mat, as a move in the shape's own frame.
        let local = |d: Point| sub(inv.apply(d), inv.apply((0.0, 0.0)));
        let edited = match &mut ed.drag {
            Some(PointDrag::Points { from, grabbed, base }) => {
                let (mut dx, mut dy) = (p.0 - from.0, p.1 - from.1);
                if snap && let Some(n) = base.node(*grabbed) {
                    // The point grabbed snaps to other shapes, the material, its own unselected
                    // points and the grid.
                    let m0 = shape.matrix();
                    let (wx, wy) = m0.apply(n.at);
                    let (mut xs, mut ys) = snap_targets(design, &[id]);
                    for at in base.every().into_iter().filter(|at| !selected.contains(at)) {
                        if let Some(q) = base.node(at) {
                            let (x, y) = m0.apply(q.at);
                            xs.push(x);
                            ys.push(y);
                        }
                    }
                    let tol = f64::from(SNAP_PX / m.zoom);
                    let (ddx, gx) = snap_axis(&[wx + dx], &xs, Some(grid_step(design.inches)), tol);
                    let (ddy, gy) = snap_axis(&[wy + dy], &ys, Some(grid_step(design.inches)), tol);
                    (dx, dy) = (dx + ddx, dy + ddy);
                    guides.extend(gx.map(Guide::X));
                    guides.extend(gy.map(Guide::Y));
                }
                let mut o = base.clone();
                o.move_points(&selected, local((dx, dy)));
                Some(o)
            }
            Some(PointDrag::Handle { at, side, base }) => {
                let mut o = base.clone();
                // Alt moves a smooth point's handle on its own, making it a corner.
                if alt {
                    o.set_smooth(&[*at], false);
                }
                o.move_handle(*at, *side, inv.apply(p));
                Some(o)
            }
            Some(PointDrag::Bend { piece, seg, t, from, base }) => {
                let mut o = base.clone();
                o.bend(*piece, *seg, *t, local((p.0 - from.0, p.1 - from.1)));
                Some(o)
            }
            Some(PointDrag::Band { to, .. }) => {
                *to = p;
                None
            }
            None => None,
        };
        if let Some(o) = edited {
            let mut preview = design.clone();
            preview.set_points(id, &o);
            ed.dragged = Some(o);
            doc.view.set_preview(preview);
        }
        doc.view.guides = guides;
    }

    if resp.drag_stopped() {
        doc.view.guides.clear();
        doc.view.preview = None;
        let Some(ed) = &mut doc.view.points else { return true };
        let (drag, dragged) = (ed.drag.take(), ed.dragged.take());
        let selected = ed.selected.clone();
        match drag {
            Some(PointDrag::Band { from, to }) => {
                let area = Bounds::new(from.0, from.1, to.0, to.1);
                let m0 = shape.matrix();
                let inside = outline.every().into_iter().filter(|at| outline.node(*at).is_some_and(|n| area.contains(m0.apply(n.at))));
                if shift {
                    ed.selected.extend(inside.filter(|at| !selected.contains(at)).collect::<Vec<_>>());
                } else {
                    ed.selected = inside.collect();
                }
            }
            Some(_) => {
                if let Some(o) = dragged.filter(|o| *o != outline) {
                    commit(doc, id, &o, selected, "", now);
                }
            }
            None => {}
        }
    }
    true
}

/// Escape stops editing, Backspace takes the selected points out (as Delete does), and the
/// arrows nudge them.
pub(super) fn keys(ui: &Ui, doc: &mut Doc, design: &Design) {
    let Some(ed) = &doc.view.points else { return };
    if !super::keys_here(ui, doc) {
        return;
    }
    let any = !ed.selected.is_empty();
    let (step, big) = if design.inches { (crate::design::MM_PER_INCH / 16.0, crate::design::MM_PER_INCH / 4.0) } else { (1.0, 10.0) };
    let (mut escape, mut delete, mut nudge) = (false, false, (0.0, 0.0));
    let now = ui.input_mut(|i| {
        let s = if i.modifiers.shift { big } else { step };
        i.events.retain(|e| {
            let egui::Event::Key { key, pressed: true, modifiers, .. } = e else { return true };
            if modifiers.command || modifiers.alt {
                return true;
            }
            match key {
                egui::Key::Escape => escape = true,
                egui::Key::Backspace if any => delete = true,
                egui::Key::ArrowLeft if any => nudge.0 -= s,
                egui::Key::ArrowRight if any => nudge.0 += s,
                egui::Key::ArrowUp if any => nudge.1 -= s,
                egui::Key::ArrowDown if any => nudge.1 += s,
                _ => return true,
            }
            false
        });
        i.time
    });
    if escape {
        doc.view.points = None;
        return;
    }
    if !delete && nudge == (0.0, 0.0) {
        return;
    }
    // As the pointer may have left it this frame.
    let Some(design) = doc.design() else { return };
    let Some(ed) = &doc.view.points else { return };
    let (id, selected) = (ed.id, ed.selected.clone());
    let Some(shape) = design.get(id) else { return };
    let (Some(mut o), Some(inv)) = (ed.outline(shape), shape.matrix().invert()) else { return };
    if delete {
        o.delete(&selected);
        commit(doc, id, &o, Vec::new(), "", now);
    } else {
        o.move_points(&selected, sub(inv.apply(nudge), inv.apply((0.0, 0.0))));
        commit(doc, id, &o, selected, "design.nudge_points", now);
    }
}

/// Whether a command for the points can run, editing `ed`'s shape with outline `o`.
fn can(id: &str, ed: &Editing, o: &Outline) -> bool {
    match id {
        "design.points_done" | "edit.select_all" => true,
        "design.points_join" => match ed.selected.as_slice() {
            [a, b] => o.is_end(*a) && o.is_end(*b),
            _ => false,
        },
        _ => !ed.selected.is_empty(),
    }
}

/// The single shape selected, if its points can be edited.
fn editable(doc: &Doc) -> Option<&Shape> {
    match doc.view.selection.as_slice() {
        [id] => doc.design()?.get(*id).filter(|s| s.has_points()),
        _ => None,
    }
}

impl App {
    /// Whether one of the commands for points can run now; None for any other command (and
    /// for Delete and Select all, unless points are being edited).
    pub(in crate::app) fn points_command_enabled(&self, id: &str) -> Option<bool> {
        let doc = self.doc().filter(|d| d.project.is_design());
        let ed = doc.and_then(|d| d.view.points.as_ref());
        if !COMMANDS.contains(&id) && !(ed.is_some() && matches!(id, "edit.delete" | "edit.select_all")) {
            return None;
        }
        let Some(doc) = doc else { return Some(false) };
        let Some(ed) = ed else { return Some(id == "design.edit_points" && editable(doc).is_some()) };
        let o = doc.design().and_then(|d| d.get(ed.id)).and_then(|s| ed.outline(s));
        Some(id != "design.edit_points" && o.is_some_and(|o| can(id, ed, &o)))
    }

    /// Run one of the commands for points. Returns false for any other command.
    pub(in crate::app) fn run_points(&mut self, ctx: &egui::Context, id: &str) -> bool {
        if self.points_command_enabled(id).is_none() {
            return false;
        }
        let now = ctx.input(|i| i.time);
        if id == "design.edit_points" {
            self.edit_points(now);
            return true;
        }
        let Some(d) = self.doc_mut() else { return true };
        let Some(ed) = &d.view.points else { return true };
        let (shape, selected) = (ed.id, ed.selected.clone());
        let Some(o) = d.design().and_then(|x| x.get(shape)).and_then(|s| ed.outline(s)) else { return true };
        let mut new = o.clone();
        let after = match id {
            "design.points_done" => {
                d.view.points = None;
                return true;
            }
            "edit.select_all" => {
                if let Some(ed) = &mut d.view.points {
                    ed.selected = o.every();
                }
                return true;
            }
            "edit.delete" => {
                new.delete(&selected);
                Vec::new()
            }
            "design.points_corner" | "design.points_smooth" => {
                new.set_smooth(&selected, id == "design.points_smooth");
                selected
            }
            "design.points_straight" | "design.points_curved" => {
                let segs = new.segs_of(&selected);
                new.set_straight(&segs, id == "design.points_straight");
                selected
            }
            "design.points_split" => {
                new.split(&selected);
                Vec::new()
            }
            "design.points_join" => {
                let [a, b] = selected.as_slice() else { return true };
                match new.join(*a, *b) {
                    Some(at) => vec![at],
                    None => return true,
                }
            }
            _ => return true,
        };
        commit(d, shape, &new, after, "", now);
        true
    }

    /// Start editing the selected shape's points. Text is turned into a shape first, as it
    /// says.
    fn edit_points(&mut self, now: f64) {
        let Some(d) = self.doc_mut() else { return };
        let Some((id, text)) = editable(d).map(|s| (s.id, matches!(s.kind, Kind::Text(_)))) else { return };
        if text {
            d.edit_design("", now, |design| design.text_to_shapes(&[id]));
        }
        start(&mut d.view, id);
        if text {
            self.toasts.push(Toast::undo("Turned the text into a shape, to edit its points"));
        }
    }
}

/// The outline being edited, its points, and the handles of those selected; the box being
/// drawn to select points; and how to go on, along the bottom.
pub(super) fn overlay(ui: &Ui, painter: &egui::Painter, doc: &Doc, shown: &Design, hover: Option<Pos2>, m: Mapping, t: &Tokens) {
    let Some(ed) = &doc.view.points else { return };
    // While a drag is under way, its outline is in the frame the shape had when it started.
    let (shape, o) = match (&ed.dragged, doc.design().and_then(|d| d.get(ed.id))) {
        (Some(o), Some(s)) => (s, o.clone()),
        _ => {
            let Some(s) = shown.get(ed.id) else { return };
            let Some(o) = ed.outline(s) else { return };
            (s, o)
        }
    };
    let screen = to_screen(shape, m);
    let line = Stroke::new(1.5, t.accent);
    for poly in geom::flatten(&geom::transform(&o.to_els(), &screen), 0.25) {
        let pts: Vec<Pos2> = poly.pts.iter().map(|&p| pos(p)).collect();
        if poly.closed {
            painter.add(egui::Shape::closed_line(pts, line));
        } else {
            painter.add(egui::Shape::line(pts, line));
        }
    }
    let thin = Stroke::new(1.0, t.accent);
    for (at, _, h) in shown_handles(&o, &ed.selected) {
        let Some(n) = o.node(at) else { continue };
        let (a, b) = (pos(screen.apply(n.at)), pos(screen.apply(h)));
        painter.line_segment([a, b], thin);
        painter.circle(b, 3.5, t.surface_raised, thin);
    }
    for at in o.every() {
        let Some(n) = o.node(at) else { continue };
        let c = pos(screen.apply(n.at));
        let selected = ed.selected.contains(&at);
        let fill = if selected { t.accent } else { t.surface_raised };
        let stroke = Stroke::new(1.5, t.accent);
        if n.smooth {
            painter.circle(c, POINT_PX / 2.0 + 0.5, fill, stroke);
        } else {
            let r = Rect::from_center_size(c, vec2(POINT_PX, POINT_PX));
            painter.rect(r, CornerRadius::same(1), fill, stroke, StrokeKind::Middle);
        }
    }
    if let Some(PointDrag::Band { from, to }) = &ed.drag {
        let r = Rect::from_two_pos(m.pos(*from), m.pos(*to));
        painter.rect(r, 0.0, t.accent.gamma_multiply(0.08), Stroke::new(1.0, t.accent), StrokeKind::Inside);
    }
    // Say what's under the pointer by its cursor.
    if ed.drag.is_none()
        && let Some(h) = hover
    {
        match target(&o, &ed.selected, &screen, h) {
            Some(Target::Point(_) | Target::Handle(..)) => ui.ctx().set_cursor_icon(egui::CursorIcon::Grab),
            Some(Target::Seg(..)) => ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair),
            None => {}
        }
    }
    let hint = "Drag a point, or a handle to bend the outline. Click the outline to add a point. Delete takes the selected points out; Escape when you're done.";
    let clip = painter.clip_rect();
    painter.text(
        pos2(clip.center().x, clip.bottom() - space::XL),
        Align2::CENTER_BOTTOM,
        hint,
        craft_ui::fonts::regular(type_size::BODY),
        t.text_muted,
    );
}

/// The buttons for the points: in a bar on the canvas, or a row in the inspector.
fn buttons(ui: &mut Ui, ed: &Editing, o: &Outline, commands: &mut Vec<String>) {
    for (icon, tip, command) in BAR {
        ui.add_enabled_ui(can(command, ed, o), |ui| {
            if craft_ui::icon_button(ui, icon, &Tip::new(tip), false).clicked() {
                commands.push(command.into());
            }
        });
    }
    ui.add_enabled_ui(!ed.selected.is_empty(), |ui| {
        if craft_ui::icon_button(ui, "trash-2", &Tip::new("Delete the points").shortcut("Delete"), false).clicked() {
            commands.push("edit.delete".into());
        }
    });
}

/// A bar of what to do with the points, under the shape (or over it, near the bottom).
pub(super) fn action_bar(ui: &mut Ui, doc: &Doc, design: &Design, m: Mapping, bounds: Rect, t: &Tokens, commands: &mut Vec<String>) {
    let Some(ed) = &doc.view.points else { return };
    if ed.drag.is_some() {
        return;
    }
    let (Some(s), Some(o)) = (design.get(ed.id), design.get(ed.id).and_then(|s| ed.outline(s))) else { return };
    let Some(b) = s.bounds() else { return };
    let r = Rect::from_two_pos(m.pos((b.x0, b.y0)), m.pos((b.x1, b.y1)));
    let h = t.density.tool_size();
    let size = vec2((BAR.len() + 2) as f32 * (h + space::XS) + 12.0, h + 12.0);
    let mut y = r.bottom() + space::LG;
    if y + size.y > bounds.bottom() - space::XL * 2.5 {
        y = r.top() - space::LG - size.y;
    }
    let x = (r.center().x - size.x / 2.0).min(bounds.right() - space::SM - size.x).max(bounds.left() + space::SM);
    let y = y.min(bounds.bottom() - space::SM - size.y).max(bounds.top() + space::SM);
    let rect = Rect::from_min_size(pos2(x, y), size);
    floating_frame(ui, rect, t);
    ui.scope_builder(UiBuilder::new().max_rect(rect.shrink(6.0)), |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = space::XS;
            buttons(ui, ed, &o, commands);
            if craft_ui::icon_button(ui, "check", &Tip::new("Done").shortcut("Esc"), false).clicked() {
                commands.push("design.points_done".into());
            }
        });
    });
}

/// The selected shape's points, in the inspector: a button to edit them, or, while they're
/// edited, what to do with them.
pub(super) fn section(ui: &mut Ui, doc: &Doc, design: &Design, t: &Tokens, pending: &mut Vec<String>) {
    let editing = doc.view.points.as_ref().and_then(|ed| design.get(ed.id).and_then(|s| ed.outline(s)).map(|o| (ed, o)));
    let shape = editable(doc);
    if editing.is_none() && shape.is_none() {
        return;
    }
    craft_ui::section(ui, "design_points", "Points", true, |ui| match &editing {
        Some((ed, o)) => {
            let n = o.every().len();
            let what = match ed.selected.len() {
                0 => format!("{n} points. Click one to select it, or drag a box round several; Shift adds to them."),
                1 => format!("1 of {n} points selected."),
                k => format!("{k} of {n} points selected."),
            };
            note(ui, &what, t);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = space::XS;
                buttons(ui, ed, o, pending);
            });
            note(
                ui,
                "Corners and smooth points are for the selected points; straight and curved, for the lines between them. Hold Alt to move one handle on its own.",
                t,
            );
            if craft_ui::button_with_icon(ui, Some("check"), "Done", Variant::Secondary).clicked() {
                pending.push("design.points_done".into());
            }
        }
        None => {
            if craft_ui::button_with_icon(ui, Some("spline-pointer"), "Edit points", Variant::Secondary)
                .on_hover_text("Move, add and take out the points the outline goes through, and bend the curves between them")
                .clicked()
            {
                pending.push("design.edit_points".into());
            }
            let text = shape.is_some_and(|s| matches!(s.kind, Kind::Text(_)));
            note(
                ui,
                if text { "Text is turned into a shape first, so it no longer changes with the font." } else { "Or double-click the shape." },
                t,
            );
        }
    });
}

#[cfg(test)]
pub(super) mod tests {
    use egui::{Event, PointerButton, Vec2};

    use super::super::super::App;
    use super::*;

    /// The app, drawn a frame at a time with the events given.
    pub(in crate::app::design) struct Window {
        ctx: egui::Context,
        pub app: App,
        time: f64,
    }

    impl Window {
        pub fn new() -> Self {
            let ctx = egui::Context::default();
            let app = App::new(&ctx, Vec::new());
            Self { ctx, app, time: 0.0 }
        }

        pub fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.05;
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0));
            let input = egui::RawInput { screen_rect: Some(screen), time: Some(self.time), events, ..Default::default() };
            let app = &mut self.app;
            let mut out = self.ctx.run_ui(input, |ui| app.draw(ui));
            out.textures_delta.clear();
        }

        /// Run the commands, then draw what they did.
        pub fn run(&mut self, commands: &[&str]) {
            for c in commands {
                self.app.pending.push((*c).into());
                self.frame(Vec::new());
            }
            self.frame(Vec::new());
        }

        pub fn doc(&self) -> &Doc {
            self.app.doc().unwrap()
        }

        fn editing(&mut self) -> &mut Editing {
            self.app.doc_mut().and_then(|d| d.view.points.as_mut()).unwrap()
        }

        fn shape(&self) -> Shape {
            self.doc().design().unwrap().shapes[0].clone()
        }

        /// Where a point on the mat is on screen.
        pub fn screen(&self, p: Point) -> Pos2 {
            let v = &self.doc().view;
            v.origin + vec2(p.0 as f32 * v.zoom, p.1 as f32 * v.zoom)
        }

        pub fn mm(&self) -> f32 {
            self.doc().view.zoom
        }

        /// The shape's points on the mat.
        fn points(&self) -> Vec<Point> {
            let s = self.shape();
            let o = s.points().unwrap().mapped(&s.matrix());
            o.every().into_iter().map(|at| o.node(at).unwrap().at).collect()
        }

        pub fn press(&mut self, at: Pos2, pressed: bool) {
            self.frame(vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() }]);
        }

        pub fn click(&mut self, at: Pos2) {
            self.frame(vec![Event::PointerMoved(at)]);
            self.press(at, true);
            self.press(at, false);
            self.frame(Vec::new());
        }

        pub fn drag(&mut self, from: Pos2, by: Vec2) {
            self.frame(vec![Event::PointerMoved(from)]);
            self.press(from, true);
            for i in 1..=5 {
                self.frame(vec![Event::PointerMoved(from + by * (i as f32 / 5.0))]);
            }
            self.press(from + by, false);
            self.frame(Vec::new());
        }

        pub fn key(&mut self, key: egui::Key) {
            let e = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
            self.frame(vec![e(true), e(false)]);
        }
    }

    fn near(a: Point, b: Point) -> bool {
        geom::dist(a, b) < 1e-6
    }

    #[test]
    fn dragging_a_point_moves_only_it_as_one_undo_step() {
        let mut w = Window::new();
        w.run(&["design.add_square"]);
        if let Some(d) = w.app.doc_mut() {
            d.edit_design("", 0.0, |d| d.snap = false);
        }
        assert!(w.app.command_enabled("design.edit_points") && !w.app.command_enabled("design.points_done"));
        w.run(&["design.edit_points"]);
        assert!(w.doc().view.points.is_some());
        assert!(w.app.command_enabled("design.points_done") && !w.app.command_enabled("design.points_corner"));
        let before = w.points();
        // The square's top-right corner, 10 mm right and 5 mm down.
        let corner = before[1];
        let mm = w.mm();
        w.drag(w.screen(corner), vec2(10.0 * mm, 5.0 * mm));
        let after = w.points();
        assert!(matches!(w.shape().kind, Kind::Path { .. }), "it's a path now");
        for (i, (a, b)) in before.iter().zip(&after).enumerate() {
            if i == 1 {
                assert!(geom::dist(*b, (a.0 + 10.0, a.1 + 5.0)) < 0.1, "{a:?} {b:?}");
            } else {
                assert!(near(*a, *b), "point {i} moved: {a:?} {b:?}");
            }
        }
        assert_eq!(w.editing().selected, vec![(0, 1)]);
        // Made a path and moved, in one step.
        w.run(&["edit.undo"]);
        assert!(matches!(w.shape().kind, Kind::Rect { .. }));
        assert!(w.doc().view.points.is_some(), "still editing");
        w.run(&["edit.redo"]);
        assert_eq!(w.points().len(), 5);
    }

    #[test]
    fn points_are_added_deleted_split_joined_and_editing_ends() {
        let mut w = Window::new();
        w.run(&["design.add_square"]);
        let s = w.shape();
        // A double click on the shape edits its points.
        let middle = w.screen((s.x, s.y));
        w.click(middle);
        w.frame(vec![Event::PointerMoved(middle)]);
        for pressed in [true, false, true, false] {
            w.press(middle, pressed);
        }
        w.frame(Vec::new());
        assert!(w.doc().view.points.is_some(), "double-clicked");
        // A click on the bottom edge adds a point there, selected.
        w.click(w.screen((s.x + 10.0, s.y + 25.0)));
        assert_eq!(w.points().len(), 6);
        assert_eq!(w.editing().selected.len(), 1);
        assert!(w.app.command_enabled("edit.delete") && w.app.command_enabled("design.points_smooth"));
        // Delete takes it out, not the shape.
        w.run(&["edit.delete"]);
        assert_eq!(w.points().len(), 5);
        assert!(!w.app.command_enabled("edit.delete"), "no points selected");
        // Select them all and make them smooth: the square's corners round.
        w.run(&["edit.select_all", "design.points_smooth"]);
        assert!(w.shape().points().unwrap().pieces[0].nodes.iter().all(|n| n.smooth));
        // Split open at a point, then joined up again.
        w.editing().selected = vec![(0, 0)];
        w.run(&["design.points_split"]);
        assert!(!w.shape().is_closed());
        w.editing().selected = vec![(0, 0), (0, 5)];
        assert!(w.app.command_enabled("design.points_join"));
        w.run(&["design.points_join"]);
        assert!(w.shape().is_closed());
        // Escape stops editing; the shape stays selected.
        w.key(egui::Key::Escape);
        assert!(w.doc().view.points.is_none());
        assert_eq!(w.doc().view.selection, vec![s.id]);
        // A click off the shape stops editing too.
        w.run(&["design.edit_points"]);
        w.click(w.screen((5.0, 5.0)));
        assert!(w.doc().view.points.is_none() && w.doc().view.selection.is_empty());
    }

    #[test]
    fn text_becomes_a_shape_to_edit_its_points() {
        let mut w = Window::new();
        w.run(&["design.add_text"]);
        w.frame(Vec::new());
        assert!(w.app.command_enabled("design.edit_points"));
        w.run(&["design.edit_points"]);
        assert!(matches!(w.shape().kind, Kind::Path { .. }));
        assert!(w.doc().view.points.is_some());
        assert!(w.app.toasts.items().iter().any(|t| t.message.contains("Turned the text into a shape")));
    }
}
