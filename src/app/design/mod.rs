//! The design canvas: the mat and its shapes, with a rail of shapes to add, rulers along the
//! top and left, and selecting, moving, sizing and turning shapes with the mouse.

mod draw;
mod export;
mod geometry;
mod guides;
mod layout;
mod library;
mod list;
mod mats;
mod ops;
mod pages;
mod panel;
mod pdf;
mod pen;
mod points;
pub(super) mod print;

pub(in crate::app) use ops::tools_section;
mod picture;
mod repeat;
mod scan;
mod separation;
mod symmetry;
mod templates;
mod textpath;

pub use mats::MatCut;
pub use pages::PageCut;

use egui::{Align2, Color32, CornerRadius, Key, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};

use craft_ui::tokens::{radius, space, type_size};
use craft_ui::{Tip, Tokens};

use super::doc::Doc;
use crate::design::geom::{self, Bounds, Point};
use crate::design::render::{self, Placement};
use crate::design::{Basic, Design, MM_PER_INCH, Shape};

const RAIL_W: f32 = 52.0;
const RULER: f32 = 22.0;
const HANDLE: f32 = 9.0;
/// How far above the selection the turning handle sits.
const ROTATE_GAP: f32 = 26.0;
/// How close, on screen, a shape's edge has to come to snap.
const SNAP_PX: f32 = 7.0;
/// The mat and material are content, drawn the same in every appearance.
const MAT: Color32 = Color32::from_rgb(0xDC, 0xE2, 0xE7);
const MAT_EDGE: Color32 = Color32::from_rgb(0xC3, 0xCB, 0xD2);
const GRID: Color32 = Color32::from_rgb(0xC6, 0xCE, 0xD5);
const MATERIAL: Color32 = Color32::from_rgb(0xFC, 0xFC, 0xFA);
/// The border a mat has around its cutting area.
const MAT_BORDER_MM: f64 = 12.7;

/// Where the canvas is looking and what's selected: kept with the open design, not saved.
#[derive(Default)]
pub struct View {
    /// The selected shapes' ids; a group is always selected whole.
    pub selection: Vec<u64>,
    /// Points on screen per millimetre; 0 until the mat is first fitted to the window.
    zoom: f32,
    /// Where the mat's corner is, from the drawing area's top-left.
    pan: Vec2,
    drag: Option<Drag>,
    /// The design as the drag in progress would leave it.
    preview: Option<Design>,
    preview_generation: u64,
    guides: Vec<Guide>,
    /// A guide being dragged out of a ruler, or about the mat.
    ruler_guide: Option<guides::Dragging>,
    texture: Option<(RenderKey, egui::TextureHandle)>,
    /// Fit the mat to the window on the next frame.
    pub fit_next: bool,
    /// Width and height are typed in on their own, rather than keeping their proportions.
    pub free_size: bool,
    /// Where the mat's corner was on screen last frame.
    origin: Pos2,
    /// Put the cursor in the selected text's box, with its words selected, on the next frame.
    pub edit_text: bool,
    /// The tile to cut next, by number; 0 for the first with something to cut.
    pub tile: usize,
    /// The selected picture's Trace section is open, so its trace is shown on the mat.
    trace_open: bool,
    trace: Option<picture::TracePreview>,
    /// The selected picture's Layers of vinyl section, and the layers it shows on the mat.
    layers: separation::LayersView,
    /// The Repeat section is open, so the copies it would make are shown on the mat.
    repeat_open: bool,
    /// The mats of the Cut step.
    pub mats: mats::MatsView,
    /// The pages of the Cut step, for a design printed over several.
    pages: pages::PagesView,
    /// Open the Templates section, and scroll to it, on the next frame.
    pub open_templates: bool,
    /// A model opened to unfold, for the Templates section to take on the next frame.
    pub open_model: Option<crate::design::papercraft::Model>,
    /// The shape whose points are being edited.
    pub points: Option<points::Editing>,
    /// The tool a drag on the canvas is for, and what it's drawing.
    pub drawing: draw::Drawing,
    /// The symmetry's centre while it's being dragged, where it is.
    symmetry_centre: Option<Point>,
}

impl View {
    pub fn zoom_percent(&self) -> f32 {
        // 100% is life size on a 96 dpi screen.
        self.zoom / (96.0 / 25.4) * 100.0
    }

    /// Where a point on the mat is on screen, as of the last frame.
    #[cfg(test)]
    pub(in crate::app) fn screen(&self, (x, y): Point) -> Pos2 {
        self.origin + vec2(x as f32 * self.zoom, y as f32 * self.zoom)
    }

    fn set_preview(&mut self, d: Design) {
        self.preview = Some(d);
        self.preview_generation += 1;
    }
}

#[derive(Clone, PartialEq)]
struct RenderKey {
    doc: u64,
    revision: u64,
    preview: Option<u64>,
    zoom: u32,
    pan: [u32; 2],
    size: [usize; 2],
}

/// The box drawn around the selection: turned with the shape when one shape is selected.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame {
    centre: Point,
    w: f64,
    h: f64,
    rotation: f64,
}

impl Frame {
    /// A point of the box, from (-1, -1) at its top-left to (1, 1) at its bottom-right.
    fn point(&self, hx: f64, hy: f64) -> Point {
        let m = geom::Affine::rotate(self.rotation).then(&geom::Affine::translate(self.centre.0, self.centre.1));
        m.apply((hx * self.w / 2.0, hy * self.h / 2.0))
    }

    /// A point on the mat, in the box's own unturned frame (from its centre).
    fn local(&self, p: Point) -> Point {
        let m = geom::Affine::translate(-self.centre.0, -self.centre.1).then(&geom::Affine::rotate(-self.rotation));
        m.apply(p)
    }
}

fn frame(design: &Design, ids: &[u64]) -> Option<Frame> {
    if let [id] = ids
        && let Some(s) = design.get(*id)
    {
        let (w, h) = s.size();
        return Some(Frame { centre: (s.x, s.y), w, h, rotation: s.rotation });
    }
    let b = design.bounds(ids)?;
    Some(Frame { centre: b.center(), w: b.w(), h: b.h(), rotation: 0.0 })
}

enum Drag {
    Move { from: Point, ids: Vec<u64>, base: Design },
    Resize { handle: (i8, i8), ids: Vec<u64>, base: Design, frame: Frame },
    Rotate { ids: Vec<u64>, base: Design, centre: Point, from: f64 },
    Band { from: Point, to: Point },
}

/// A line shown while something snaps to it: across (y) or down (x), on the mat.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Guide {
    X(f64),
    Y(f64),
}

/// Millimetres on the mat to points on screen.
#[derive(Clone, Copy)]
struct Mapping {
    origin: Pos2,
    zoom: f32,
}

impl Mapping {
    fn pos(&self, (x, y): Point) -> Pos2 {
        self.origin + vec2(x as f32 * self.zoom, y as f32 * self.zoom)
    }

    fn mm(&self, p: Pos2) -> Point {
        (f64::from((p.x - self.origin.x) / self.zoom), f64::from((p.y - self.origin.y) / self.zoom))
    }

    fn len(&self, mm: f64) -> f32 {
        mm as f32 * self.zoom
    }
}

/// Shapes copied, as they travel through the clipboard.
#[derive(Serialize, Deserialize)]
struct Clip {
    magiccraft_shapes: Vec<Shape>,
}

/// The selected shapes as clipboard text.
pub fn clip_text(design: &Design, ids: &[u64]) -> Option<String> {
    let shapes: Vec<Shape> = design.shapes.iter().filter(|s| ids.contains(&s.id)).cloned().collect();
    if shapes.is_empty() {
        return None;
    }
    serde_json::to_string(&Clip { magiccraft_shapes: shapes }).ok()
}

/// Shapes from clipboard text, if it holds any.
pub fn clip_shapes(text: &str) -> Option<Vec<Shape>> {
    serde_json::from_str::<Clip>(text).ok().map(|c| c.magiccraft_shapes).filter(|s| !s.is_empty())
}

/// Snap `values` (a box's left, middle and right, say) to the nearest target within `tol`,
/// or else its first value to the grid. Returns how far to move, and the target it met.
fn snap_axis(values: &[f64], targets: &[f64], grid: Option<f64>, tol: f64) -> (f64, Option<f64>) {
    let mut best: Option<(f64, f64)> = None;
    for &v in values {
        for &t in targets {
            let d = t - v;
            if d.abs() <= tol && best.is_none_or(|(b, _)| d.abs() < b.abs()) {
                best = Some((d, t));
            }
        }
    }
    if let Some((d, t)) = best {
        return (d, Some(t));
    }
    if let (Some(g), Some(&v)) = (grid, values.first()) {
        let d = (v / g).round() * g - v;
        if d.abs() <= tol {
            return (d, None);
        }
    }
    (0.0, None)
}

/// The edges and middles that moving shapes snap to: the material's and every other shape's;
/// and the guides dragged out of the rulers.
fn snap_targets(design: &Design, moving: &[u64]) -> (Vec<f64>, Vec<f64>) {
    let (w, h) = (design.material.w, design.material.h);
    let (mut xs, mut ys) = design.guides.snap_lines();
    xs.extend([0.0, w / 2.0, w]);
    ys.extend([0.0, h / 2.0, h]);
    for s in design.shapes.iter().filter(|s| !s.hidden && !moving.contains(&s.id)) {
        if let Some(b) = s.bounds() {
            xs.extend([b.x0, b.center().0, b.x1]);
            ys.extend([b.y0, b.center().1, b.y1]);
        }
    }
    (xs, ys)
}

/// The grid that sizes and moves snap to.
fn grid_step(inches: bool) -> f64 {
    if inches { MM_PER_INCH / 8.0 } else { 1.0 }
}

/// The ruler's labelled step and the number of smaller ticks between, for `zoom`.
fn ruler_step(zoom: f32, inches: bool) -> (f64, u32) {
    let steps: &[(f64, u32)] = if inches {
        &[(0.25, 2), (0.5, 2), (1.0, 4), (2.0, 4), (6.0, 6), (12.0, 4)]
    } else {
        &[(5.0, 5), (10.0, 10), (20.0, 4), (50.0, 5), (100.0, 10), (200.0, 4)]
    };
    let unit = if inches { MM_PER_INCH } else { 1.0 };
    steps.iter().copied().find(|(s, _)| (s * unit) as f32 * zoom >= 56.0).unwrap_or((if inches { 12.0 } else { 200.0 }, 4))
}

/// What the rail and the floating bar ask the app to do: command ids.
pub type Commands = Vec<String>;

/// Draw the design canvas and handle the mouse and keys on it. Returns commands to run.
/// In the Cut step it shows what will be cut, in the order it's cut, and changes nothing; or,
/// for a design cut on a mat for each colour, the mats.
pub fn show(ui: &mut Ui, doc: &mut Doc, cut_step: bool, t: &Tokens) -> Commands {
    let mut commands = Vec::new();
    if cut_step {
        doc.view.drag = None;
        doc.view.preview = None;
        doc.view.ruler_guide = None;
        doc.view.symmetry_centre = None;
        if doc.design().is_some_and(crate::design::mats::split) {
            mats::show(ui, doc, t);
            return commands;
        }
    }
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, t.bg);
    let rail_w = if cut_step { 0.0 } else { RAIL_W };
    let rail = Rect::from_min_max(full.min, pos2(full.left() + rail_w, full.bottom()));
    let area = Rect::from_min_max(pos2(rail.right(), full.top()), full.max);
    let draw = Rect::from_min_max(area.min + vec2(RULER, RULER), area.max);
    if !cut_step {
        let symmetry = doc.design().is_some_and(|d| d.symmetry.on);
        tool_rail(ui, rail, t, doc.view.drawing.tool, symmetry, &mut commands);
    }

    let Some(design) = doc.project.design.clone() else { return commands };
    // The revision of the design as it is here: an edit below (a shape let go of, or nudged)
    // moves the doc's on, and the shapes are drawn again as they are then, in the next frame.
    let revision = doc.revision;
    doc.view.selection.retain(|id| design.get(*id).is_some_and(|s| !s.hidden));
    points::check(&mut doc.view, &design, cut_step);
    draw::check(&mut doc.view, cut_step);
    let (mat_w, mat_h) = design.mat_size();
    if doc.view.zoom <= 0.0 || doc.view.fit_next {
        // A roll is fitted by its top: the rest of a long one is scrolled to.
        let (fit_w, fit_h) = layout::extent(&design);
        let fit_h = if design.mat == crate::cutter::gpgl::Mat::None { fit_h.min(2.0 * fit_w) } else { fit_h };
        fit(&mut doc.view, draw, fit_w, fit_h);
        doc.view.fit_next = false;
    }

    let id = canvas_id(ui, doc);
    let resp = ui.interact(draw, id, Sense::click_and_drag());
    crate::app::access::canvas(&resp, || describe(&design, &doc.view.selection));
    if resp.has_focus() {
        // Tabbed to: the arrows nudge and Escape lets go, rather than moving the focus on.
        let filter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, escape: true, tab: false };
        ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));
    }
    zoom_and_scroll(ui, &mut doc.view, draw, &resp);
    let m = Mapping { origin: draw.min + doc.view.pan, zoom: doc.view.zoom };
    doc.view.origin = m.origin;
    let slop = f64::from(4.0 / m.zoom);

    if !cut_step {
        guides::rulers(ui, doc, area, draw, m);
        pointer(ui, doc, &design, &resp, m, slop);
        guides::follow(ui, doc, &design, draw, m);
        symmetry::follow(ui, doc, &design, m);
        draw::keys(ui, doc);
        points::keys(ui, doc, &design);
        keys(ui, doc, &design);
    }

    // The mat, its grid and the material on it: a mat for each page, when it prints on several.
    let painter = ui.painter().with_clip_rect(draw);
    for pm in pages::mappings(&design, m) {
        let mat = Rect::from_min_max(pm.pos((0.0, 0.0)), pm.pos((mat_w, mat_h)));
        // From the roll there's no mat: the material is all there is.
        let border = if design.mat == crate::cutter::gpgl::Mat::None { 1.0 } else { pm.len(MAT_BORDER_MM) };
        painter.rect(mat.expand(border), CornerRadius::same(6), MAT, Stroke::new(1.0, MAT_EDGE), StrokeKind::Inside);
        let material = Rect::from_min_max(pm.pos((0.0, 0.0)), pm.pos((design.material.w.min(mat_w), design.material.h.min(mat_h))));
        painter.rect_filled(material, 0.0, MATERIAL);
        layout::tile_material(&painter, &design, pm);
        grid(&painter, &design, pm, mat);
    }

    // The shapes, drawn as pixels: as the drag would leave them while one is under way.
    let shown = doc.view.preview.clone().unwrap_or_else(|| design.clone());
    shapes_texture(ui, doc, draw, &shown, revision);
    if let Some((_, tex)) = &doc.view.texture {
        let tint = if cut_step { Color32::from_white_alpha(70) } else { Color32::WHITE };
        painter.image(tex.id(), draw, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
    }
    layout::tile_grid(ui, &painter, doc, &design, m, cut_step, t);
    print::overlay(&painter, &doc.project, &design, m);
    pages::badges(&painter, &design, m, if cut_step { pages::to_cut(doc, &design) } else { None }, t);
    if cut_step {
        picture::cut_step_marks(&painter, &design, m, t);
        let (pieces, start) = layout::cut_preview(ui, doc, &design);
        cut_order(&painter, &pieces, start, m, t);
        if !design.tiling.on {
            roll_used_line(&painter, &design, crate::design::mats::roll_used(&design), m, t);
        }
        rulers(ui, area, draw, m, &design, t);
        return commands;
    }
    guides::paint(ui, &painter, doc, &design, resp.hover_pos(), m, t);
    symmetry::paint(ui, &painter, doc, &design, resp.hover_pos(), m, t);
    overlay(ui, &painter, doc, &shown, &resp, m, t);
    picture::trace_preview(&painter, doc, &shown, m);
    separation::preview(&painter, doc, &shown, m);
    pen::mat_preview(&painter, doc, &shown, m);
    repeat::preview(&painter, doc, &shown, m);

    rulers(ui, area, draw, m, &design, t);
    if design.shapes.is_empty() && !doc.view.drawing.on() {
        let hint = "Add a shape from the rail on the left.";
        painter.text(
            pos2(draw.center().x, draw.bottom() - space::XL),
            Align2::CENTER_BOTTOM,
            hint,
            craft_ui::fonts::regular(type_size::BODY),
            t.text_muted,
        );
    } else if doc.view.points.is_some() {
        points::action_bar(ui, doc, &design, m, draw, t, &mut commands);
    } else if doc.view.drag.is_none()
        && !doc.view.drawing.on()
        && let Some(f) = frame(&design, &doc.view.selection)
    {
        action_bar(ui, doc, &design, &f, m, draw, t, &mut commands);
    }
    commands
}

/// The canvas's id, which takes the keyboard focus when it's tabbed to.
fn canvas_id(ui: &Ui, doc: &Doc) -> egui::Id {
    ui.id().with(("design", doc.id))
}

/// Whether the keys are the canvas's: nothing has the focus, or the canvas has.
pub(super) fn keys_here(ui: &Ui, doc: &Doc) -> bool {
    let canvas = canvas_id(ui, doc);
    ui.memory(|m| m.focused().is_none_or(|f| f == canvas))
}

/// What's on the mat and what's selected, for a screen reader.
fn describe(design: &Design, selection: &[u64]) -> String {
    let shown = design.shapes.iter().filter(|s| !s.hidden).count();
    let names: Vec<String> = selection.iter().filter_map(|id| design.get(*id)).map(|s| s.name.clone()).collect();
    let symmetry = symmetry::describe(design);
    let on = format!("The {}, with {}.{symmetry}", crate::design::mats::word(design), crate::app::plural(shown, "shape"));
    if names.is_empty() { format!("{on} Nothing is selected.") } else { format!("{on} Selected: {}.", crate::app::and_list(&names)) }
}

/// Fit the whole mat in the drawing area.
fn fit(view: &mut View, draw: Rect, mat_w: f64, mat_h: f64) {
    let margin = 2.0 * (MAT_BORDER_MM as f32) + 8.0;
    let zoom = ((draw.width() - 24.0) / (mat_w as f32 + margin)).min((draw.height() - 24.0) / (mat_h as f32 + margin)).max(0.2);
    view.zoom = zoom;
    let size = vec2(mat_w as f32, mat_h as f32) * zoom;
    view.pan = ((draw.size() - size) / 2.0).max(vec2(MAT_BORDER_MM as f32 * zoom + 4.0, MAT_BORDER_MM as f32 * zoom + 4.0));
}

/// Zoom with the pointer where it is, by `factor`.
fn zoom_at(view: &mut View, draw: Rect, at: Pos2, factor: f32) {
    let new = (view.zoom * factor).clamp(0.3, 60.0);
    let f = new / view.zoom;
    let rel = at - draw.min;
    view.pan = rel - (rel - view.pan) * f;
    view.zoom = new;
}

/// Ctrl and the wheel (or a pinch) zooms; the wheel scrolls; the middle button drags the view.
fn zoom_and_scroll(ui: &Ui, view: &mut View, draw: Rect, resp: &egui::Response) {
    if resp.dragged_by(PointerButton::Middle) {
        view.pan += resp.drag_delta();
    }
    let Some(hover) = resp.hover_pos() else { return };
    let (zoom, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
    if (zoom - 1.0).abs() > 1e-4 {
        zoom_at(view, draw, hover, zoom);
    }
    if scroll != Vec2::ZERO {
        view.pan += scroll;
    }
}

/// Zoom in or out about the middle of the view, for the zoom commands.
pub fn zoom_by(view: &mut View, factor: f32) {
    if view.zoom > 0.0 {
        let new = (view.zoom * factor).clamp(0.3, 60.0);
        view.pan *= new / view.zoom;
        view.zoom = new;
    }
}

/// The units a selection moves and sizes as: each group, each shape outside one.
fn selection_units(design: &Design, ids: &[u64]) -> Vec<Vec<u64>> {
    design.units(ids)
}

/// The handle of the selection box under `pos`, if any: (-1..1, -1..1), or (0, -2) to turn.
fn handle_at(f: &Frame, m: Mapping, pos: Pos2) -> Option<(i8, i8)> {
    for (hx, hy) in handles(f, m) {
        let p = handle_pos(f, m, hx, hy);
        if p.distance(pos) <= HANDLE {
            return Some((hx, hy));
        }
    }
    None
}

/// The handles a box has: corners always, sides when it's big enough to tell them apart,
/// and the turning handle.
fn handles(f: &Frame, m: Mapping) -> Vec<(i8, i8)> {
    let mut out = vec![(0, -2), (-1, -1), (1, -1), (1, 1), (-1, 1)];
    if m.len(f.w) > 3.0 * HANDLE && m.len(f.h) > 3.0 * HANDLE {
        out.extend([(0, -1), (1, 0), (0, 1), (-1, 0)]);
    }
    out
}

/// Where a handle is on screen. A box with no height (a line) still gets room for its handles.
fn handle_pos(f: &Frame, m: Mapping, hx: i8, hy: i8) -> Pos2 {
    if hy == -2 {
        let top = m.pos(f.point(0.0, -1.0));
        let centre = m.pos(f.centre);
        let up = if (top - centre).length() > 1e-3 { (top - centre).normalized() } else { rotate_vec(vec2(0.0, -1.0), f.rotation) };
        return top + up * ROTATE_GAP;
    }
    m.pos(f.point(f64::from(hx), f64::from(hy)))
}

fn rotate_vec(v: Vec2, degrees: f64) -> Vec2 {
    let (s, c) = (degrees.to_radians().sin() as f32, degrees.to_radians().cos() as f32);
    vec2(c * v.x - s * v.y, s * v.x + c * v.y)
}

fn angle_of(centre: Point, p: Point) -> f64 {
    (p.1 - centre.1).atan2(p.0 - centre.0).to_degrees()
}

/// Clicks select, drags move, size or turn the selection, or draw a box to select within.
fn pointer(ui: &Ui, doc: &mut Doc, design: &Design, resp: &egui::Response, m: Mapping, slop: f64) {
    if draw::pointer(ui, doc, design, resp, m) || points::pointer(ui, doc, design, resp, m, slop) {
        return;
    }
    if symmetry::pointer(ui, doc, design, resp, m) || guides::pointer(ui, doc, design, resp, m, slop) {
        return;
    }
    let (shift, alt, origin) = ui.input(|i| (i.modifiers.shift || i.modifiers.command, i.modifiers.alt, i.pointer.press_origin()));
    let selected_frame = frame(design, &doc.view.selection);

    // Clicked with the pointer: Enter on the canvas picks nothing out.
    if resp.clicked_by(PointerButton::Primary) {
        let p = resp.interact_pointer_pos().map(|p| m.mm(p));
        let hit = p.and_then(|p| design.hit(p, slop));
        match hit {
            Some(id) => {
                let unit = design.with_groups(&[id]);
                if shift {
                    if doc.view.selection.contains(&id) {
                        doc.view.selection.retain(|s| !unit.contains(s));
                    } else {
                        doc.view.selection.extend(unit);
                    }
                } else {
                    doc.view.selection = unit;
                }
            }
            None if !shift => doc.view.selection.clear(),
            None => {}
        }
    }

    // A double click on text is to type in it; on another shape, to edit its points.
    if resp.double_clicked()
        && let Some(id) = resp.interact_pointer_pos().and_then(|p| design.hit(m.mm(p), slop))
        && let Some(s) = design.get(id)
    {
        if matches!(s.kind, crate::design::Kind::Text(_)) {
            doc.view.selection = vec![id];
            doc.view.edit_text = true;
        } else if s.has_points() {
            points::start(&mut doc.view, id);
        }
    }

    if resp.drag_started_by(PointerButton::Primary)
        && let Some(start) = origin
    {
        let p = m.mm(start);
        let ids = doc.view.selection.clone();
        let handle = selected_frame.and_then(|f| handle_at(&f, m, start));
        doc.view.drag = match (handle, selected_frame) {
            (Some((0, -2)), Some(f)) => Some(Drag::Rotate { ids, base: design.clone(), centre: f.centre, from: angle_of(f.centre, p) }),
            (Some(h), Some(f)) => Some(Drag::Resize { handle: h, ids, base: design.clone(), frame: f }),
            _ => match design.hit(p, slop) {
                Some(id) => {
                    if !doc.view.selection.contains(&id) {
                        let unit = design.with_groups(&[id]);
                        if shift {
                            doc.view.selection.extend(unit);
                        } else {
                            doc.view.selection = unit;
                        }
                    }
                    Some(Drag::Move { from: p, ids: doc.view.selection.clone(), base: design.clone() })
                }
                None => Some(Drag::Band { from: p, to: p }),
            },
        };
    }

    if resp.dragged_by(PointerButton::Primary)
        && let Some(now) = resp.interact_pointer_pos()
    {
        let p = m.mm(now);
        let snap = design.snap && !alt;
        let tol = f64::from(SNAP_PX / m.zoom);
        let mut guides = Vec::new();
        let preview = match &mut doc.view.drag {
            Some(Drag::Move { from, ids, base }) => {
                let (mut dx, mut dy) = (p.0 - from.0, p.1 - from.1);
                if let Some(b) = base.bounds(ids)
                    && snap
                {
                    let (xs, ys) = snap_targets(base, ids);
                    let moved = [b.x0 + dx, b.center().0 + dx, b.x1 + dx];
                    let (ddx, gx) = snap_axis(&moved, &xs, Some(grid_step(base.inches)), tol);
                    let moved = [b.y0 + dy, b.center().1 + dy, b.y1 + dy];
                    let (ddy, gy) = snap_axis(&moved, &ys, Some(grid_step(base.inches)), tol);
                    (dx, dy) = (dx + ddx, dy + ddy);
                    guides.extend(gx.map(Guide::X));
                    guides.extend(gy.map(Guide::Y));
                }
                let mut d = base.clone();
                d.move_by(ids, dx, dy);
                Some(d)
            }
            Some(Drag::Resize { handle, ids, base, frame: f }) => {
                let mut p = p;
                if snap && f.rotation == 0.0 {
                    let (xs, ys) = snap_targets(base, ids);
                    let (ddx, gx) = if handle.0 != 0 { snap_axis(&[p.0], &xs, Some(grid_step(base.inches)), tol) } else { (0.0, None) };
                    let (ddy, gy) = if handle.1 != 0 { snap_axis(&[p.1], &ys, Some(grid_step(base.inches)), tol) } else { (0.0, None) };
                    p = (p.0 + ddx, p.1 + ddy);
                    guides.extend(gx.map(Guide::X));
                    guides.extend(gy.map(Guide::Y));
                }
                let free = shift;
                Some(resized(base, ids, f, *handle, p, free))
            }
            Some(Drag::Rotate { ids, base, centre, from }) => {
                let mut a = angle_of(*centre, p) - *from;
                let start = frame(base, ids).map_or(0.0, |f| f.rotation);
                let total = start + a;
                let snapped = if shift {
                    (total / 15.0).round() * 15.0
                } else if snap {
                    snap_angle(total)
                } else {
                    total
                };
                a += snapped - total;
                let mut d = base.clone();
                d.rotate_about(ids, *centre, a);
                Some(d)
            }
            Some(Drag::Band { to, .. }) => {
                *to = p;
                None
            }
            None => None,
        };
        doc.view.guides = guides;
        if let Some(d) = preview {
            doc.view.set_preview(d);
        }
    }

    if resp.drag_stopped() {
        doc.view.guides.clear();
        let drag = doc.view.drag.take();
        let preview = doc.view.preview.take();
        match drag {
            Some(Drag::Band { from, to }) => {
                let area = Bounds::new(from.0, from.1, to.0, to.1);
                let inside = design.with_groups(&design.in_area(&area));
                if shift {
                    for id in inside {
                        if !doc.view.selection.contains(&id) {
                            doc.view.selection.push(id);
                        }
                    }
                } else {
                    doc.view.selection = inside;
                }
            }
            Some(_) => {
                if let Some(d) = preview.filter(|d| d != design) {
                    doc.edit(|p| p.design = Some(d));
                }
            }
            None => {}
        }
    }
}

/// Turning snaps to the quarter turns and eighths when it comes within two degrees.
fn snap_angle(a: f64) -> f64 {
    let nearest = (a / 45.0).round() * 45.0;
    if (a - nearest).abs() <= 2.0 { nearest } else { a }
}

/// The design with the selection sized by dragging `handle` of its box to `p`. Corners keep
/// the proportions unless `free`; sides stretch one way.
fn resized(base: &Design, ids: &[u64], f: &Frame, handle: (i8, i8), p: Point, free: bool) -> Design {
    let (hx, hy) = (f64::from(handle.0), f64::from(handle.1));
    let local = f.local(p);
    // The opposite side or corner stays put.
    let anchor = (-hx * f.w / 2.0, -hy * f.h / 2.0);
    let mut fx = if hx != 0.0 && f.w > 1e-9 { ((local.0 - anchor.0) * hx / f.w).max(0.01) } else { 1.0 };
    let mut fy = if hy != 0.0 && f.h > 1e-9 { ((local.1 - anchor.1) * hy / f.h).max(0.01) } else { 1.0 };
    if hx != 0.0 && hy != 0.0 && !free {
        let k = fx.max(fy);
        (fx, fy) = (k, k);
    }
    if f.h <= 1e-9 {
        fy = 1.0; // a line has no height to stretch
    }
    let mut d = base.clone();
    if let [id] = ids
        && let Some(s) = d.get_mut(*id)
    {
        let (w, h) = s.size();
        s.set_size(w * fx, if h > 0.0 { h * fy } else { h });
        let (nw, nh) = s.size();
        // Keep the anchor where it was: the new centre is half the new size from it.
        let centre_local = (anchor.0 + hx * nw / 2.0, anchor.1 + hy * nh / 2.0);
        let m = geom::Affine::rotate(f.rotation).then(&geom::Affine::translate(f.centre.0, f.centre.1));
        (s.x, s.y) = m.apply(centre_local);
    } else {
        let anchor_mm = f.point(-hx, -hy);
        d.scale_about(ids, anchor_mm, fx, fy);
    }
    d
}

/// Arrows nudge the selection; Escape lets it go; copy, cut and paste go through the
/// clipboard as text, so shapes can go from one design to another.
fn keys(ui: &Ui, doc: &mut Doc, design: &Design) {
    if !keys_here(ui, doc) {
        return;
    }
    let now = ui.input(|i| i.time);
    let (step, big) = if design.inches { (MM_PER_INCH / 16.0, MM_PER_INCH / 4.0) } else { (1.0, 10.0) };
    let mut nudge = (0.0, 0.0);
    let mut escape = false;
    let mut copy = false;
    let mut cut = false;
    let mut paste = None;
    ui.input(|i| {
        let s = if i.modifiers.shift { big } else { step };
        for e in &i.events {
            match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } if !modifiers.command && !modifiers.alt => match key {
                    Key::ArrowLeft => nudge.0 -= s,
                    Key::ArrowRight => nudge.0 += s,
                    Key::ArrowUp => nudge.1 -= s,
                    Key::ArrowDown => nudge.1 += s,
                    Key::Escape => escape = true,
                    _ => {}
                },
                egui::Event::Copy => copy = true,
                egui::Event::Cut => cut = true,
                egui::Event::Paste(text) => paste = clip_shapes(text),
                _ => {}
            }
        }
    });
    let ids = doc.view.selection.clone();
    if nudge != (0.0, 0.0) && !ids.is_empty() {
        doc.edit_keyed("design.nudge", now, |p| {
            if let Some(d) = &mut p.design {
                d.move_by(&ids, nudge.0, nudge.1);
            }
        });
    }
    if escape {
        doc.view.selection.clear();
    }
    if (copy || cut)
        && let Some(text) = clip_text(design, &ids)
    {
        ui.ctx().copy_text(text);
        if cut {
            doc.edit(|p| {
                if let Some(d) = &mut p.design {
                    d.delete(&ids);
                }
            });
        }
    }
    if let Some(shapes) = paste {
        let mut pasted = Vec::new();
        doc.edit(|p| {
            if let Some(d) = &mut p.design {
                // On top of the originals when they're here, a little down and right.
                let here = shapes.iter().any(|s| d.get(s.id).is_some_and(|o| o.x == s.x && o.y == s.y));
                pasted = d.paste(shapes, if here { 5.0 } else { 0.0 });
            }
        });
        doc.view.selection = pasted;
    }
}

/// Something worked out from a design, kept for the next frames until `key` changes: what
/// takes a while for a design of many shapes, such as the order the blade cuts them in.
fn memo<K, V>(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug, key: K, make: impl FnOnce() -> V) -> std::sync::Arc<V>
where
    K: Clone + PartialEq + Send + Sync + 'static,
    V: Send + Sync + 'static,
{
    let id = egui::Id::new(("design_memo", id));
    if let Some((k, v)) = ui.data(|d| d.get_temp::<(K, std::sync::Arc<V>)>(id))
        && k == key
    {
        return v;
    }
    let v = std::sync::Arc::new(make());
    ui.data_mut(|d| d.insert_temp(id, (key, v.clone())));
    v
}

/// A frame of `app`, and the pictures put in textures in it, whole.
#[cfg(test)]
fn frame_pictures(
    ctx: &egui::Context,
    app: &mut super::App,
    size: Vec2,
    time: &mut f64,
    events: Vec<egui::Event>,
) -> Vec<(egui::TextureId, egui::ColorImage)> {
    *time += 0.05;
    // Never write the settings of whoever runs the tests.
    app.settings_changed_at = None;
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(*time), events, ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| app.draw(ui));
    app.settings_changed_at = None;
    let set = std::mem::take(&mut out.textures_delta.set);
    out.textures_delta.clear();
    let whole = |d: egui::epaint::ImageDelta| match d.image {
        egui::ImageData::Color(c) if d.pos.is_none() => Some((*c).clone()),
        _ => None,
    };
    set.into_iter().flat_map(|(id, ds)| ds.into_iter().filter_map(whole).map(move |c| (id, c))).collect()
}

/// What [`memo`] keeps under `id`, and the key it was worked out for.
#[cfg(test)]
fn memo_kept<K, V>(ctx: &egui::Context, id: impl std::hash::Hash + std::fmt::Debug) -> Option<(K, std::sync::Arc<V>)>
where
    K: Clone + Send + Sync + 'static,
    V: Send + Sync + 'static,
{
    ctx.data(|d| d.get_temp::<(K, std::sync::Arc<V>)>(egui::Id::new(("design_memo", id))))
}

/// The shapes as pixels, drawn again only when they or the view change. `revision`: the
/// design's when `shown` was taken from it.
fn shapes_texture(ui: &Ui, doc: &mut Doc, draw: Rect, shown: &Design, revision: u64) {
    let ppp = ui.ctx().pixels_per_point();
    let size = [(draw.width() * ppp).round().max(1.0) as usize, (draw.height() * ppp).round().max(1.0) as usize];
    let key = RenderKey {
        doc: doc.id,
        revision,
        preview: doc.view.preview.as_ref().map(|_| doc.view.preview_generation),
        zoom: (doc.view.zoom * ppp).to_bits(),
        pan: [doc.view.pan.x.to_bits(), doc.view.pan.y.to_bits()],
        size,
    };
    if doc.view.texture.as_ref().is_some_and(|(k, _)| *k == key) {
        return;
    }
    let at = Placement { scale: f64::from(doc.view.zoom * ppp), origin: (f64::from(doc.view.pan.x * ppp), f64::from(doc.view.pan.y * ppp)) };
    let Some(pixmap) = render::render(shown, size[0] as u32, size[1] as u32, &at, 2.0 * ppp) else { return };
    let image = egui::ColorImage::from_rgba_premultiplied(size, pixmap.data());
    match &mut doc.view.texture {
        Some((k, tex)) => {
            tex.set(image, egui::TextureOptions::LINEAR);
            *k = key;
        }
        None => {
            let tex = ui.ctx().load_texture("design", image, egui::TextureOptions::LINEAR);
            doc.view.texture = Some((key, tex));
        }
    }
}

fn outline(painter: &egui::Painter, s: &Shape, m: Mapping, stroke: Stroke) {
    for p in s.polys() {
        let pts: Vec<Pos2> = p.pts.iter().map(|&q| m.pos(q)).collect();
        if p.closed {
            painter.add(egui::Shape::closed_line(pts, stroke));
        } else {
            painter.add(egui::Shape::line(pts, stroke));
        }
    }
}

/// Outlines of the selection and of the shape under the pointer, the box with its handles,
/// the snapping guides and the selecting box.
fn overlay(ui: &Ui, painter: &egui::Painter, doc: &Doc, design: &Design, resp: &egui::Response, m: Mapping, t: &Tokens) {
    let sel = &doc.view.selection;
    if doc.view.drag.is_none()
        && !doc.view.drawing.on()
        && let Some(id) = resp.hover_pos().and_then(|p| design.hit(m.mm(p), f64::from(4.0 / m.zoom)))
        && !sel.contains(&id)
    {
        for s in design.with_groups(&[id]).iter().filter_map(|i| design.get(*i)) {
            outline(painter, s, m, Stroke::new(1.0, t.accent));
        }
    }
    for s in sel.iter().filter_map(|i| design.get(*i)) {
        outline(painter, s, m, Stroke::new(1.5, t.accent));
    }
    if let Some(f) = frame(design, sel)
        && doc.view.points.is_none()
        && !doc.view.drawing.on()
    {
        let corners: Vec<Pos2> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().map(|&(x, y)| m.pos(f.point(x, y))).collect();
        painter.add(egui::Shape::closed_line(corners, Stroke::new(1.0, t.accent.gamma_multiply(0.8))));
        if !matches!(doc.view.drag, Some(Drag::Move { .. }) | Some(Drag::Band { .. })) {
            let top = m.pos(f.point(0.0, -1.0));
            let turn = handle_pos(&f, m, 0, -2);
            painter.line_segment([top, turn], Stroke::new(1.0, t.accent));
            for (hx, hy) in handles(&f, m) {
                let p = handle_pos(&f, m, hx, hy);
                if hy == -2 {
                    painter.circle(p, HANDLE / 2.0 + 1.0, t.surface_raised, Stroke::new(1.5, t.accent));
                } else {
                    let r = Rect::from_center_size(p, vec2(HANDLE, HANDLE));
                    painter.rect(r, CornerRadius::same(2), t.surface_raised, Stroke::new(1.5, t.accent), StrokeKind::Middle);
                }
            }
            // Say which handle is under the pointer by its cursor.
            if let Some(h) = resp.hover_pos().and_then(|p| handle_at(&f, m, p)) {
                ui.ctx().set_cursor_icon(cursor_for(h, f.rotation));
            }
        }
    }
    let clip = painter.clip_rect();
    for g in &doc.view.guides {
        let stroke = Stroke::new(1.0, Color32::from_rgb(0xE0, 0x3E, 0x8C));
        match *g {
            Guide::X(x) => {
                painter.vline(m.pos((x, 0.0)).x, clip.y_range(), stroke);
            }
            Guide::Y(y) => {
                painter.hline(clip.x_range(), m.pos((0.0, y)).y, stroke);
            }
        }
    }
    if let Some(Drag::Band { from, to }) = &doc.view.drag {
        let r = Rect::from_two_pos(m.pos(*from), m.pos(*to));
        painter.rect(r, 0.0, t.accent.gamma_multiply(0.08), Stroke::new(1.0, t.accent), StrokeKind::Inside);
    }
    points::overlay(ui, painter, doc, design, resp.hover_pos(), m, t);
    draw::overlay(ui, painter, doc, design, m, t);
    if matches!(doc.view.drag, Some(Drag::Move { .. })) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
}

/// What the cutter will do: each cut in the accent colour with its number in the order, and
/// the moves between them dashed. Each step starts from `start`, where the tool goes home
/// after the step before.
/// How much of the roll a cut from it uses, as a dashed line across the material at the
/// bottom of the cut: the material is fed out to there at the end, to be cut off.
fn roll_used_line(painter: &egui::Painter, design: &Design, used: f64, m: Mapping, t: &Tokens) {
    if design.mat != crate::cutter::gpgl::Mat::None || used <= 0.0 {
        return;
    }
    let y = m.pos((0.0, used)).y;
    let (x0, x1) = (m.pos((0.0, 0.0)).x, m.pos((design.mat_size().0, 0.0)).x);
    painter.extend(egui::Shape::dashed_line(&[pos2(x0, y), pos2(x1, y)], Stroke::new(1.0, t.text_muted), 6.0, 4.0));
    let text = format!("{} of the roll", crate::design::length_text(used, design.inches));
    painter.text(pos2(x1 - space::XS, y + space::XS), Align2::RIGHT_TOP, text, craft_ui::fonts::regular(type_size::SMALL), t.text_muted);
}

fn cut_order(painter: &egui::Painter, pieces: &[crate::design::cut::Piece], start: Point, m: Mapping, t: &Tokens) {
    let travel = Stroke::new(1.0, t.text_muted.gamma_multiply(0.6));
    let numbered = pieces.len() <= 99;
    let mut at = m.pos(start);
    let mut step = None;
    for (i, piece) in pieces.iter().enumerate() {
        let this = crate::design::cut::Step::of(piece.op);
        if step != this {
            (at, step) = (m.pos(start), this);
        }
        let pts: Vec<Pos2> = piece.poly.cut_points().iter().map(|&q| m.pos(q)).collect();
        let Some(&start) = pts.first() else { continue };
        painter.extend(egui::Shape::dashed_line(&[at, start], travel, 4.0, 4.0));
        ops::draw_piece(painter, piece, pts.clone(), m, t);
        painter.circle_filled(start, 3.0, t.accent);
        if numbered {
            let label = format!("{}", i + 1);
            let font = craft_ui::fonts::regular(type_size::CAPTION);
            let galley = painter.layout_no_wrap(label, font, t.text_on_accent);
            let r = Rect::from_center_size(start + vec2(0.0, -11.0), galley.size() + vec2(8.0, 2.0));
            painter.rect_filled(r, CornerRadius::same(7), t.accent);
            painter.galley(r.center() - galley.size() / 2.0, galley, t.text_on_accent);
        }
        at = *pts.last().unwrap_or(&start);
    }
}

fn cursor_for((hx, hy): (i8, i8), rotation: f64) -> egui::CursorIcon {
    use egui::CursorIcon::*;
    if hy == -2 {
        return Alias;
    }
    // The handle's direction, turned with the box, to the nearest eighth.
    let a = (f64::from(hy).atan2(f64::from(hx)).to_degrees() + rotation).rem_euclid(180.0);
    match ((a + 22.5) / 45.0) as i32 % 4 {
        0 => ResizeHorizontal,
        1 => ResizeNwSe,
        2 => ResizeVertical,
        _ => ResizeNeSw,
    }
}

/// The mat's grid: a line every inch (or 10 mm), and fainter ones between when there's room.
fn grid(painter: &egui::Painter, design: &Design, m: Mapping, mat: Rect) {
    let (w, h) = design.mat_size();
    let major = if design.inches { MM_PER_INCH } else { 10.0 };
    let minor = major / if design.inches { 4.0 } else { 2.0 };
    let lines = |step: f64, stroke: Stroke| {
        let mut x = step;
        while x < w - 1e-6 {
            painter.vline(m.pos((x, 0.0)).x, mat.y_range(), stroke);
            x += step;
        }
        let mut y = step;
        while y < h - 1e-6 {
            painter.hline(mat.x_range(), m.pos((0.0, y)).y, stroke);
            y += step;
        }
    };
    if m.len(minor) >= 10.0 {
        lines(minor, Stroke::new(0.5, GRID.gamma_multiply(0.55)));
    }
    if m.len(major) >= 5.0 {
        lines(major, Stroke::new(1.0, GRID));
    }
}

/// Rulers along the top and the left, in the design's units, with the selection marked.
fn rulers(ui: &Ui, area: Rect, draw: Rect, m: Mapping, design: &Design, t: &Tokens) {
    let p = ui.painter();
    let top = Rect::from_min_max(pos2(draw.left(), area.top()), pos2(area.right(), draw.top()));
    let left = Rect::from_min_max(pos2(area.left(), draw.top()), pos2(draw.left(), area.bottom()));
    p.rect_filled(top, 0.0, t.surface);
    p.rect_filled(left, 0.0, t.surface);
    p.rect_filled(Rect::from_min_max(area.min, draw.min), 0.0, t.surface);
    p.hline(area.x_range(), top.bottom() - 0.5, Stroke::new(1.0, t.divider));
    p.vline(left.right() - 0.5, area.y_range(), Stroke::new(1.0, t.divider));
    let unit = if design.inches { MM_PER_INCH } else { 1.0 };
    let (step, ticks) = ruler_step(m.zoom, design.inches);
    let font = craft_ui::fonts::regular(type_size::CAPTION);
    let stroke = Stroke::new(1.0, t.text_muted.gamma_multiply(0.7));
    let minor = step * unit / f64::from(ticks);
    // Across.
    let (x0, _) = m.mm(top.left_top());
    let (x1, _) = m.mm(top.right_top());
    let mut i = (x0 / minor).floor() as i64;
    while (i as f64) * minor <= x1 {
        let x = i as f64 * minor;
        let sx = m.pos((x, 0.0)).x;
        let is_major = i.rem_euclid(i64::from(ticks)) == 0;
        let len = if is_major { RULER * 0.6 } else { RULER * 0.25 };
        p.with_clip_rect(top).vline(sx, (top.bottom() - len)..=top.bottom(), stroke);
        if is_major {
            p.with_clip_rect(top).text(pos2(sx + 3.0, top.top() + 2.0), Align2::LEFT_TOP, geom::short(x / unit), font.clone(), t.text_muted);
        }
        i += 1;
    }
    // Down.
    let (_, y0) = m.mm(left.left_top());
    let (_, y1) = m.mm(left.left_bottom());
    let mut i = (y0 / minor).floor() as i64;
    while (i as f64) * minor <= y1 {
        let y = i as f64 * minor;
        let sy = m.pos((0.0, y)).y;
        let is_major = i.rem_euclid(i64::from(ticks)) == 0;
        let len = if is_major { RULER * 0.6 } else { RULER * 0.25 };
        p.with_clip_rect(left).hline((left.right() - len)..=left.right(), sy, stroke);
        if is_major {
            p.with_clip_rect(left).text(pos2(left.left() + 2.0, sy + 2.0), Align2::LEFT_TOP, geom::short(y / unit), font.clone(), t.text_muted);
        }
        i += 1;
    }
    let units = if design.inches { "in" } else { "mm" };
    p.text(Rect::from_min_max(area.min, draw.min).center(), Align2::CENTER_CENTER, units, font, t.text_muted);
}

/// The rail of tools and things to add, down the left of the canvas.
fn tool_rail(ui: &mut Ui, rail: Rect, t: &Tokens, tool: draw::Tool, symmetry: bool, commands: &mut Commands) {
    ui.painter().rect_filled(rail, 0.0, t.surface);
    ui.painter().vline(rail.right() - 0.5, rail.y_range(), Stroke::new(1.0, t.divider));
    // Scrolled when the window is short or the text large, with room round each button for
    // the focus ring.
    ui.scope_builder(UiBuilder::new().max_rect(rail.shrink2(vec2(1.0, 1.0))), |ui| {
        let bar = egui::scroll_area::ScrollBarVisibility::AlwaysHidden;
        egui::ScrollArea::vertical().id_salt("rail").scroll_bar_visibility(bar).auto_shrink([false, false]).show(ui, |ui| {
            rail_contents(ui, t, tool, symmetry, commands);
            crate::app::keyboard::follow_focus(ui);
        });
    });
}

/// The rail's buttons, from the top.
fn rail_contents(ui: &mut Ui, t: &Tokens, tool: draw::Tool, symmetry: bool, commands: &mut Commands) {
    ui.add_space(space::SM - 1.0);
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = space::XS;
        draw::rail_buttons(ui, tool, symmetry, commands);
        ui.add_space(space::MD);
        let tools = [
            (Basic::Square, "square"),
            (Basic::Circle, "circle"),
            (Basic::Triangle, "triangle"),
            (Basic::Star, "star"),
            (Basic::Heart, "heart"),
            (Basic::Line, "minus"),
        ];
        for (b, icon) in tools {
            let tip = format!("Add a {}", b.label().to_lowercase());
            if rail_button(ui, icon, &tip, b.command(), false) {
                commands.push(b.command().into());
            }
        }
        if rail_button(ui, "type", "Add text", "design.add_text", false) {
            commands.push("design.add_text".into());
        }
        library::rail_button(ui, t, commands);
        let more = [
            ("package", "Templates: boxes, envelopes, cards, tags and cake toppers", "design.templates"),
            ("file-up", "Import an SVG, DXF, PDF, Illustrator or EPS file, or a picture", "design.import"),
            ("scan", "Scan a drawing on the printer's scanner", "design.scan_drawing"),
            ("file-output", "Export the design as SVG, DXF, PDF or PNG", "file.export_design"),
        ];
        for (icon, tip, command) in more {
            if rail_button(ui, icon, tip, command, false) {
                commands.push(command.into());
            }
        }
        ui.add_space(space::MD);
        let view = [
            ("zoom-in", "Zoom in", "view.zoom_in"),
            ("zoom-out", "Zoom out", "view.zoom_out"),
            ("maximize", "Fit the mat in the window", "view.fit"),
        ];
        for (icon, tip, command) in view {
            if rail_button(ui, icon, tip, command, false) {
                commands.push(command.into());
            }
        }
        ui.add_space(space::SM);
    });
}

/// A button on the rail, its tip giving its command's keys. True when pressed.
fn rail_button(ui: &mut Ui, icon: &str, name: &str, command: &str, lit: bool) -> bool {
    let keys = crate::app::shortcut_text(command);
    let tip = Tip { name, shortcut: (!keys.is_empty()).then_some(keys.as_str()), detail: None };
    craft_ui::icon_button(ui, icon, &tip, lit).clicked()
}

fn floating_frame(ui: &Ui, rect: Rect, t: &Tokens) {
    let p = ui.painter();
    p.rect(rect.translate(vec2(0.0, 3.0)), CornerRadius::same(radius::LG), t.shadow, Stroke::NONE, StrokeKind::Inside);
    p.rect(rect, CornerRadius::same(radius::LG), t.surface_raised, Stroke::new(1.0, t.border), StrokeKind::Inside);
}

/// A small bar of what to do with the selection, under it (or over it, near the bottom).
#[allow(clippy::too_many_arguments)]
fn action_bar(ui: &mut Ui, doc: &Doc, design: &Design, f: &Frame, m: Mapping, bounds: Rect, t: &Tokens, commands: &mut Commands) {
    let sel = &doc.view.selection;
    let units = selection_units(design, sel).len();
    let grouped = sel.iter().any(|id| design.get(*id).is_some_and(|s| s.group.is_some()));
    let corners: Vec<Pos2> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().map(|&(x, y)| m.pos(f.point(x, y))).collect();
    let Some(r) = corners.iter().fold(None::<Rect>, |acc, p| Some(acc.map_or(Rect::from_min_max(*p, *p), |a| a.union(Rect::from_min_max(*p, *p)))))
    else {
        return;
    };
    // Attaching only matters with a mat for each colour; what's attached can always be let go.
    let attached = sel.iter().any(|id| design.get(*id).is_some_and(|s| s.attach.is_some()));
    let link = if design.by_colour && design.can_attach(sel) {
        Some(("link", "Attach: cut where they are on the mat", "design.attach"))
    } else {
        attached.then_some(("unlink", "Detach", "design.detach"))
    };
    let h = t.density.tool_size();
    let buttons = if link.is_some() { 6.0 } else { 5.0 };
    let size = vec2(buttons * (h + space::XS) + 12.0, h + 12.0);
    let mut y = r.bottom() + space::LG;
    if y + size.y > bounds.bottom() - space::SM {
        y = r.top() - ROTATE_GAP - space::LG - size.y;
    }
    let x = (r.center().x - size.x / 2.0).min(bounds.right() - space::SM - size.x).max(bounds.left() + space::SM);
    let y = y.min(bounds.bottom() - space::SM - size.y).max(bounds.top() + space::SM);
    let rect = Rect::from_min_size(pos2(x, y), size);
    floating_frame(ui, rect, t);
    ui.scope_builder(UiBuilder::new().max_rect(rect.shrink(6.0)), |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = space::XS;
            if craft_ui::icon_button(ui, "copy", &Tip::new("Duplicate").shortcut("Ctrl+D"), false).clicked() {
                commands.push("design.duplicate".into());
            }
            if grouped && units == 1 {
                if craft_ui::icon_button(ui, "ungroup", &Tip::new("Ungroup").shortcut("Ctrl+Shift+G"), false).clicked() {
                    commands.push("design.ungroup".into());
                }
            } else {
                ui.add_enabled_ui(units >= 2, |ui| {
                    if craft_ui::icon_button(ui, "group", &Tip::new("Group").shortcut("Ctrl+G"), false).clicked() {
                        commands.push("design.group".into());
                    }
                });
            }
            if let Some((icon, tip, command)) = link
                && craft_ui::icon_button(ui, icon, &Tip::new(tip), false).clicked()
            {
                commands.push(command.into());
            }
            if craft_ui::icon_button(ui, "flip-horizontal-2", &Tip::new("Flip across"), false).clicked() {
                commands.push("design.flip_across".into());
            }
            if craft_ui::icon_button(ui, "flip-vertical-2", &Tip::new("Flip down"), false).clicked() {
                commands.push("design.flip_down".into());
            }
            if craft_ui::icon_button(ui, "trash-2", &Tip::new("Delete").shortcut("Delete"), false).clicked() {
                commands.push("edit.delete".into());
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::super::App;
    use super::super::commands::Mode;
    use super::*;
    use crate::design::Kind;
    use crate::design::text::Text;
    use craft_ui::Appearance;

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

    /// A design draws in every appearance and size: empty, with every shape, with a selection
    /// and its handles, grouped, in inches, zoomed and on the long mat.
    #[test]
    fn every_design_view_draws() {
        for appearance in [Appearance::Light, Appearance::Dark, Appearance::HighContrast] {
            for size in [vec2(1280.0, 800.0), vec2(0.0, 0.0), vec2(300.0, 200.0)] {
                let ctx = egui::Context::default();
                let mut app = App::new(&ctx, Vec::new());
                app.settings.theme.appearance = appearance;
                let mut time = 0.0;
                run(&ctx, &mut app, size, &mut time, &["file.new_design"]);
                let mut adds: Vec<&str> = Basic::ALL.iter().map(|b| b.command()).collect();
                adds.push("design.add_text");
                run(&ctx, &mut app, size, &mut time, &adds);
                if let Some(d) = app.doc_mut() {
                    let id = d.view.selection.first().copied().unwrap();
                    d.edit_design("", 0.0, |d| {
                        let Some(Kind::Text(t)) = d.get(id).map(|s| &s.kind) else { return };
                        let t = Text { curve: -120.0, font: "Not installed".into(), text: "Curved\ntext".into(), ..t.clone() };
                        d.set_text(id, t);
                    });
                }
                run(&ctx, &mut app, size, &mut time, &["view.fit"]);
                run(&ctx, &mut app, size, &mut time, &["edit.select_all", "design.group", "design.duplicate", "design.units", "view.zoom_in"]);
                run(&ctx, &mut app, size, &mut time, &["design.ungroup", "design.align_left", "design.distribute_across", "view.fit"]);
                if let Some(d) = app.doc_mut() {
                    d.edit_design("", 0.0, |d| d.mat = crate::cutter::gpgl::Mat::Mat12x24);
                    let first = d.design().and_then(|d| d.shapes.first()).map(|s| s.id).unwrap();
                    d.view.selection = vec![first];
                }
                run(&ctx, &mut app, size, &mut time, &["view.fit", "design.flip_across"]);
                if let Some(d) = app.doc_mut() {
                    d.view.guides = vec![Guide::X(10.0), Guide::Y(20.0)];
                    d.view.drag = Some(Drag::Band { from: (0.0, 0.0), to: (50.0, 50.0) });
                }
                run(&ctx, &mut app, size, &mut time, &["app.settings"]);
                assert!(design(&app).shapes.len() >= Basic::ALL.len());
                // The Cut step: the order shapes are cut in, and what stands in the way.
                app.settings_open = false;
                run(&ctx, &mut app, size, &mut time, &["mode.cut", "view.zoom_in"]);
                assert_eq!(app.mode, Mode::Cut);
                if let Some(d) = app.doc_mut() {
                    d.edit_design("", 0.0, |d| d.shapes.iter_mut().for_each(|s| s.hidden = true));
                }
                run(&ctx, &mut app, size, &mut time, &["mode.cards"]);
            }
        }
    }

    #[test]
    fn text_is_typed_in_and_turned_into_letters() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["design.add_text"]);
        frame_with(&ctx, &mut app, size, &mut time, Vec::new());
        assert!(app.designing());
        assert!(!app.doc().unwrap().view.edit_text, "the text box took the cursor");
        // The words were selected, so typing replaces them; Delete is for the words too.
        frame_with(&ctx, &mut app, size, &mut time, vec![egui::Event::Text("Hello".into())]);
        let delete = egui::Event::Key { key: egui::Key::Delete, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        frame_with(&ctx, &mut app, size, &mut time, vec![delete]);
        frame_with(&ctx, &mut app, size, &mut time, Vec::new());
        let s = design(&app).shapes.first().cloned().unwrap();
        assert!(matches!(&s.kind, Kind::Text(t) if t.text == "Hello"), "{:?}", s.kind);
        assert_eq!(s.name, "Hello");
        assert!(app.command_enabled("design.text_to_letters") && app.command_enabled("design.text_to_shape"));
        run(&ctx, &mut app, size, &mut time, &["design.text_to_letters"]);
        assert_eq!(design(&app).shapes.len(), 5);
        assert_eq!(app.doc().unwrap().view.selection.len(), 5, "the letters are selected");
        assert!(!app.command_enabled("design.text_to_letters"));
        run(&ctx, &mut app, size, &mut time, &["edit.undo", "edit.select_all", "design.text_to_shape"]);
        assert!(matches!(design(&app).shapes.as_slice(), [Shape { kind: Kind::Path { .. }, .. }]));
    }

    #[test]
    fn outlines_import_into_the_design_selected() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["file.new_design"]);
        let dir = std::env::temp_dir().join(format!("design-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tag.dxf");
        std::fs::write(&file, "0\nSECTION\n2\nENTITIES\n0\nCIRCLE\n10\n0\n20\n0\n40\n20\n0\nCIRCLE\n10\n0\n20\n0\n40\n3\n0\nENDSEC\n0\nEOF\n")
            .unwrap();
        let doc = app.doc().unwrap().id;
        app.import_outlines(doc, &file, 0.0);
        frame_with(&ctx, &mut app, size, &mut time, Vec::new());
        assert_eq!(design(&app).shapes.len(), 1);
        assert_eq!(design(&app).shapes[0].name, "tag");
        assert_eq!(app.doc().unwrap().view.selection.len(), 1);
        std::fs::write(&file, "nothing").unwrap();
        app.import_outlines(doc, &file, 0.0);
        assert_eq!(design(&app).shapes.len(), 1, "a file that can't be read adds nothing");
        assert!(app.command_enabled("design.import"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn design_commands_edit_and_undo() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["design.add_square"]);
        assert!(app.designing(), "adding a shape with no design open starts one");
        assert_eq!(app.doc().unwrap().view.selection.len(), 1, "the new shape is selected");
        assert!(!app.command_enabled("cards.add_deck") && !app.command_enabled("print.print"), "no cards in a design");
        run(&ctx, &mut app, size, &mut time, &["design.add_circle", "edit.select_all", "design.group"]);
        assert!(design(&app).shapes.iter().all(|s| s.group.is_some()));
        run(&ctx, &mut app, size, &mut time, &["edit.undo"]);
        assert!(design(&app).shapes.iter().all(|s| s.group.is_none()));
        run(&ctx, &mut app, size, &mut time, &["edit.select_all", "edit.delete"]);
        assert!(design(&app).shapes.is_empty());
        run(&ctx, &mut app, size, &mut time, &["edit.undo"]);
        assert_eq!(design(&app).shapes.len(), 2);
        // A design saves as a design, and opens again as one.
        let dir = std::env::temp_dir().join(format!("mtgpp-design-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shapes.mcdesign");
        app.doc_mut().unwrap().save_to(&path).unwrap();
        let back = crate::project::Project::load(&path).unwrap();
        assert_eq!(back.design.as_ref().map(|d| d.shapes.len()), Some(2));
        assert_eq!(back.extension(), crate::design::EXTENSION);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_design_cuts_in_a_dry_run() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.dry_run = true;
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["design.add_star", "design.add_circle", "mode.cut"]);
        assert!(app.command_enabled("cut.design") && !app.command_enabled("cut.sheet"));
        run(&ctx, &mut app, size, &mut time, &["cut.design"]);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while app.cutting() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
            frame_with(&ctx, &mut app, size, &mut time, Vec::new());
        }
        let toasts: Vec<String> = app.toasts.items().iter().map(|t| t.message.clone()).collect();
        assert!(toasts.iter().any(|m| m.starts_with("Design cut.")), "{toasts:?}");
        // Off the mat, it isn't cut at all.
        if let Some(d) = app.doc_mut() {
            d.edit_design("", 0.0, |d| d.shapes.iter_mut().for_each(|s| s.x = -100.0));
        }
        run(&ctx, &mut app, size, &mut time, &["cut.design"]);
        assert!(!app.cutting());
        assert!(app.toasts.items().iter().any(|t| t.message.contains("partly off the mat")));
    }

    #[test]
    fn dragging_moves_a_shape_and_its_corner_sizes_it() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["design.add_square"]);
        if let Some(d) = app.doc_mut() {
            d.edit_design("", 0.0, |d| d.snap = false);
        }
        frame_with(&ctx, &mut app, size, &mut time, Vec::new());
        let screen = |app: &App, p: Point| {
            let v = &app.doc().unwrap().view;
            v.origin + vec2(p.0 as f32 * v.zoom, p.1 as f32 * v.zoom)
        };
        let drag = |app: &mut App, time: &mut f64, from: Pos2, to: Pos2| {
            let press = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            frame_with(&ctx, app, size, time, vec![egui::Event::PointerMoved(from)]);
            frame_with(&ctx, app, size, time, vec![press(from, true)]);
            for i in 1..=5 {
                frame_with(&ctx, app, size, time, vec![egui::Event::PointerMoved(from + (to - from) * (i as f32 / 5.0))]);
            }
            frame_with(&ctx, app, size, time, vec![press(to, false)]);
            frame_with(&ctx, app, size, time, Vec::new());
        };
        let s = design(&app).shapes[0].clone();
        let zoom = app.doc().unwrap().view.zoom;
        // Move it 20 mm right and 10 mm down.
        let from = screen(&app, (s.x, s.y));
        drag(&mut app, &mut time, from, from + vec2(20.0 * zoom, 10.0 * zoom));
        let moved = design(&app).shapes[0].clone();
        assert!((moved.x - s.x - 20.0).abs() < 0.5 && (moved.y - s.y - 10.0).abs() < 0.5, "{moved:?}");
        assert!(app.doc().unwrap().can_undo());
        // Pull its bottom-right corner 25 mm further out: it grows from 50 to 75 mm square.
        let corner = screen(&app, (moved.x + 25.0, moved.y + 25.0));
        drag(&mut app, &mut time, corner, corner + vec2(25.0 * zoom, 5.0 * zoom));
        let sized = design(&app).shapes[0].clone();
        assert!((sized.size().0 - 75.0).abs() < 0.5 && (sized.size().1 - 75.0).abs() < 0.5, "{:?}", sized.size());
        assert!((sized.x - 37.5 - (moved.x - 25.0)).abs() < 0.5 && (sized.y - 37.5 - (moved.y - 25.0)).abs() < 0.5, "the top-left corner stays put");
        // A drag over nothing selects what it passes over.
        let (blank, middle) = (screen(&app, (2.0, 2.0)), screen(&app, (sized.x, sized.y)));
        drag(&mut app, &mut time, blank, middle);
        assert_eq!(app.doc().unwrap().view.selection, vec![sized.id]);
    }

    #[test]
    fn moving_snaps_to_other_shapes_and_the_grid() {
        // Within reach of 50: snaps there.
        assert_eq!(snap_axis(&[48.5, 60.0], &[50.0, 100.0], None, 2.0), (1.5, Some(50.0)));
        // Out of reach of everything but the grid.
        let (d, t) = snap_axis(&[12.3], &[50.0], Some(1.0), 0.5);
        assert!((d + 0.3).abs() < 1e-9 && t.is_none());
        assert_eq!(snap_axis(&[12.3], &[50.0], None, 0.5), (0.0, None));
    }

    #[test]
    fn corners_size_in_proportion_and_sides_one_way() {
        let mut d = Design::default();
        let id = d.add(Shape::new(Kind::Rect { w: 20.0, h: 10.0, corner: 0.0 }, (50.0, 50.0)));
        let f = frame(&d, &[id]).unwrap();
        // Drag the bottom-right corner 20 mm right: twice as wide, so twice as tall.
        let out = resized(&d, &[id], &f, (1, 1), (80.0, 55.0), false);
        let s = out.get(id).unwrap();
        assert_eq!(s.size(), (40.0, 20.0));
        assert!((s.x - 60.0).abs() < 1e-9 && (s.y - 55.0).abs() < 1e-9, "the top-left corner stays: {s:?}");
        // The right side only stretches across.
        let out = resized(&d, &[id], &f, (1, 0), (70.0, 99.0), false);
        assert_eq!(out.get(id).unwrap().size(), (30.0, 10.0));
        // A turned shape sizes along its own sides.
        let mut turned = d.clone();
        turned.get_mut(id).unwrap().rotation = 90.0;
        let f = frame(&turned, &[id]).unwrap();
        let out = resized(&turned, &[id], &f, (1, 0), (50.0, 70.0), false);
        let s = out.get(id).unwrap();
        assert!((s.size().0 - 30.0).abs() < 1e-9 && (s.y - 55.0).abs() < 1e-9, "{s:?}");
    }

    #[test]
    fn shapes_travel_through_the_clipboard() {
        let mut d = Design::default();
        let id = d.add(Shape::new(Basic::Heart.kind(), (10.0, 10.0)));
        let text = clip_text(&d, &[id]).unwrap();
        let shapes = clip_shapes(&text).unwrap();
        assert_eq!(shapes[0].kind, d.get(id).unwrap().kind);
        assert!(clip_shapes("hello").is_none() && clip_text(&d, &[]).is_none());
    }

    /// Every piece of text drawn, where it is and its colour.
    fn texts(out: &egui::FullOutput) -> Vec<(String, Pos2, Color32)> {
        fn walk(shape: &egui::Shape, found: &mut Vec<(String, Pos2, Color32)>) {
            match shape {
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, found)),
                egui::Shape::Text(t) => {
                    let colour = t.galley.job.sections.first().map_or(t.fallback_color, |s| s.format.color);
                    found.push((t.galley.job.text.clone(), t.pos, colour));
                }
                _ => {}
            }
        }
        let mut found = Vec::new();
        out.shapes.iter().for_each(|c| walk(&c.shape, &mut found));
        found
    }

    #[test]
    fn the_layers_list_shows_and_changes_the_selection() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        // Tall enough for the whole inspector.
        let (size, mut time) = (vec2(1280.0, 2000.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["file.new_design"]);
        run(&ctx, &mut app, size, &mut time, &["design.add_square"; 4]);
        let ids: Vec<u64> = design(&app).shapes.iter().map(|s| s.id).collect();
        if let Some(d) = app.doc_mut() {
            d.edit_design("", 0.0, |d| {
                d.group(&ids[2..]);
            });
            d.view.selection.clear();
        }
        let accent = craft_ui::style::tokens(&ctx).accent_text;
        let frame = |app: &mut App, time: &mut f64, events: Vec<egui::Event>| {
            *time += 0.05;
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(*time), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| app.draw(ui));
            out.textures_delta.clear();
            // The layers' names, under the section's heading, top to bottom, and whether each is
            // shown selected.
            let texts = texts(&out);
            let heading = texts.iter().find(|(text, p, _)| text == "Layers" && p.x > size.x / 2.0).map(|r| r.1.y).unwrap();
            let mut rows: Vec<(String, Pos2, Color32)> =
                texts.into_iter().filter(|(text, p, _)| p.y > heading && (text.starts_with("Square") || text == "Group")).collect();
            rows.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
            rows.into_iter().map(|(text, p, c)| (text, p, c == accent)).collect::<Vec<_>>()
        };
        let rows = frame(&mut app, &mut time, Vec::new());
        let names: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
        assert_eq!(names, ["Group", "Square 4", "Square 3", "Square 2", "Square"], "the topmost first");
        assert!(rows.iter().all(|r| !r.2), "nothing selected");
        let click = |at: Pos2| {
            let press = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            [vec![egui::Event::PointerMoved(at), press(true)], vec![press(false)]]
        };
        let at = |rows: &[(String, Pos2, bool)], name: &str| rows.iter().find(|r| r.0 == name).map(|r| r.1 + vec2(4.0, 6.0)).unwrap();
        // The group's row selects both of its shapes, shown on their rows under it at once.
        let [down, up] = click(at(&rows, "Group"));
        frame(&mut app, &mut time, down);
        let rows = frame(&mut app, &mut time, up);
        assert_eq!(rows.iter().map(|r| r.2).collect::<Vec<_>>(), [false, true, true, false, false]);
        assert_eq!(app.doc().unwrap().view.selection, [ids[3], ids[2]], "as they are listed");
        let rows = frame(&mut app, &mut time, Vec::new());
        assert_eq!(rows.iter().map(|r| r.2).collect::<Vec<_>>(), [true, true, true, false, false]);
        // A shape's row selects it alone.
        let [down, up] = click(at(&rows, "Square"));
        frame(&mut app, &mut time, down);
        frame(&mut app, &mut time, up);
        assert_eq!(app.doc().unwrap().view.selection, [ids[0]]);
        let rows = frame(&mut app, &mut time, Vec::new());
        assert_eq!(rows.iter().map(|r| r.2).collect::<Vec<_>>(), [false, false, false, false, true]);
    }

    /// The shapes as they are drawn after a drag and as they'd be drawn afresh.
    #[test]
    fn shapes_show_where_they_were_let_go() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["file.new_design", "design.add_square"]);
        let shown = |app: &App| app.doc().unwrap().view.texture.as_ref().map(|(_, t)| t.id());
        let mut last = None;
        let mut frame = |app: &mut App, time: &mut f64, events| {
            for (id, picture) in frame_pictures(&ctx, app, size, time, events) {
                if Some(id) == shown(app) {
                    last = Some(picture);
                }
            }
            last.clone()
        };
        let s = design(&app).shapes[0].clone();
        let from = app.doc().unwrap().view.screen((s.x, s.y));
        let to = from + vec2(120.0, 60.0);
        let press = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(&mut app, &mut time, vec![egui::Event::PointerMoved(from)]);
        frame(&mut app, &mut time, vec![press(from, true)]);
        for i in 1..=5 {
            frame(&mut app, &mut time, vec![egui::Event::PointerMoved(from + (to - from) * (i as f32 / 5.0))]);
        }
        let dragged = frame(&mut app, &mut time, Vec::new()).unwrap();
        frame(&mut app, &mut time, vec![press(to, false)]);
        let after = frame(&mut app, &mut time, Vec::new()).unwrap();
        assert_ne!((design(&app).shapes[0].x, design(&app).shapes[0].y), (s.x, s.y), "it moved");
        // Drawn afresh.
        app.doc_mut().unwrap().view.texture = None;
        let afresh = frame_pictures(&ctx, &mut app, size, &mut time, Vec::new()).into_iter().find(|(id, _)| Some(*id) == shown(&app)).unwrap().1;
        assert!(after == afresh, "the shape is drawn where it was let go");
        assert!(after == dragged, "as it was while dragged");
    }

    #[test]
    fn worked_out_again_only_when_its_key_changes() {
        let ctx = egui::Context::default();
        let mut made = Vec::new();
        for key in [1, 1, 2, 2, 1] {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let v = memo(ui, "test", key, || {
                    made.push(key);
                    key * 10
                });
                assert_eq!(*v, key * 10);
                // Kept apart from what's worked out under another name.
                assert_eq!(*memo(ui, "other", 0, || 5), 5);
            });
            out.textures_delta.clear();
        }
        assert_eq!(made, [1, 2, 1]);
    }

    #[test]
    fn rulers_label_steps_far_enough_apart() {
        assert_eq!(ruler_step(3.0, false), (20.0, 4));
        assert_eq!(ruler_step(3.0, true), (1.0, 4));
        assert_eq!(ruler_step(0.1, false), (200.0, 4));
        assert_eq!(snap_angle(46.5), 45.0);
        assert_eq!(snap_angle(40.0), 40.0);
    }
}
