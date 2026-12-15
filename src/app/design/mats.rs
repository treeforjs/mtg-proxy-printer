//! The Cut step's mats: the design split across mats, a colour to each, as it will be cut.
//! Every mat is down the side; on the one shown, pieces are dragged about the mat, or onto
//! another mat down the side, and stay where they're put. The mats are cut one at a time.
//! Cut from the roll, each colour is a roll of its own, and the same goes for them. With
//! marks to line up the layers, every piece is cut where it is in the design, the marks with
//! it on every mat.

use egui::{Align2, Color32, CornerRadius, Key, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};

use craft_ui::tokens::{radius, space, type_size};
use craft_ui::{Tip, Toast, Tokens};

use super::super::App;
use super::super::doc::Doc;
use super::panel::{length, note, row};
use super::{MAT, MAT_BORDER_MM, MAT_EDGE, MATERIAL, Mapping, RULER, View, cut_order, fit, floating_frame, grid, outline, roll_used_line, rulers};
use crate::cutter::Stage;
use crate::cutter::gpgl::Mat;
use crate::design::geom::{Bounds, Point};
use crate::design::layering::{self, MarkShape};
use crate::design::mats::{self, MatPlan};
use crate::design::render::{self, Placement};
use crate::design::{Design, length_text};

/// The width of the strip of mats down the left.
const STRIP_W: f32 = 140.0;

/// "Mat" or "Roll", to start a label with.
fn title(design: &Design) -> &'static str {
    if design.mat == Mat::None { "Roll" } else { "Mat" }
}

/// How much of the material to show: all of a mat, but of the roll only as far as the
/// pieces go (and at least as much as it is wide).
fn shown_length(design: &Design, used: f64) -> f64 {
    let (w, h) = design.mat_size();
    if design.mat == Mat::None { (used + mats::GAP_MM).max(w).min(h) } else { h }
}

/// The mats as the Cut step shows them: kept with the open design, not saved (the layout
/// itself saves with the design).
#[derive(Default)]
pub struct MatsView {
    /// The mat shown, and cut next.
    current: usize,
    /// The mats cut, with their shapes as they were cut: one changed since is to cut again.
    cut: Vec<(usize, Design)>,
    /// The layout, for a revision of the design: laid out once, as the Cut panel asks for it
    /// on every frame.
    laid: std::cell::RefCell<Option<(u64, Vec<MatPlan>)>>,
    /// The piece picked out on the mat shown, by one of its shapes.
    picked: Option<u64>,
    /// Where the picked piece was picked up on the mat, and how far it's been dragged, in
    /// millimetres.
    drag: Option<(Point, Point)>,
    texture: Option<(RenderKey, egui::TextureHandle)>,
    /// Where the mat shown, and each mat down the side, were on screen last frame.
    shown: Option<Mapping>,
    targets: Vec<(usize, Rect)>,
}

#[derive(Clone, PartialEq)]
struct RenderKey {
    doc: u64,
    revision: u64,
    mat: usize,
    moved: Option<[u64; 2]>,
    zoom: u32,
    origin: [u32; 2],
    size: [usize; 2],
}

/// A mat sent to the cutter: which of how many, its shapes as they're cut, and what to say
/// about loading it.
#[derive(Debug)]
pub struct MatCut {
    pub mat: usize,
    pub of: usize,
    pub design: Design,
    pub status: String,
    pub load: String,
}

impl Doc {
    /// The mats the design is cut on, laid out again only when it changes.
    pub fn mat_plans(&self) -> Vec<MatPlan> {
        self.with_mat_plans(<[MatPlan]>::to_vec)
    }

    fn with_mat_plans<R>(&self, f: impl FnOnce(&[MatPlan]) -> R) -> R {
        let mut laid = self.view.mats.laid.borrow_mut();
        match &*laid {
            Some((revision, plans)) if *revision == self.revision => f(plans),
            _ => {
                let plans = self.design().map(mats::layout).unwrap_or_default();
                let out = f(&plans);
                *laid = Some((self.revision, plans));
                out
            }
        }
    }

    /// The mat to cut next (from 0), and how many mats there are.
    pub fn mat_to_cut(&self) -> (usize, usize) {
        let n = self.with_mat_plans(<[MatPlan]>::len);
        (self.view.mats.current.min(n.saturating_sub(1)), n)
    }

    /// What the cut button says: which mat (or roll) it cuts, when there are several.
    pub fn cut_label(&self) -> String {
        let word = self.design().map_or("mat", mats::word);
        match self.mat_to_cut() {
            (k, 2..) if self.design().is_some_and(mats::split) => format!("Cut {word} {}", k + 1),
            _ => "Cut the design".to_owned(),
        }
    }

    /// Whether mat `k` has been cut, as it is now.
    pub(in crate::app) fn mat_is_cut(&self, design: &Design, plans: &[MatPlan], k: usize) -> bool {
        let now = mats::on_mat(design, plans, k);
        self.view.mats.cut.iter().any(|(m, d)| *m == k && now.as_ref() == Some(d))
    }

    /// Show mat `k`, to cut next.
    pub fn show_mat(&mut self, k: usize) {
        let mv = &mut self.view.mats;
        (mv.current, mv.picked, mv.drag) = (k, None, None);
    }

    /// Lay the mats out again from the start: a colour to each, packed from the corner.
    pub fn mats_again(&mut self, now: f64) {
        self.edit_design("", now, |d| d.mats.clear());
        self.view.mats.picked = None;
    }
}

impl App {
    /// The cut job for the mat to cut next, and what it is.
    pub(in crate::app) fn mat_job(&self) -> Result<(u64, Vec<Stage>, MatCut), String> {
        let d = self.doc().ok_or_else(|| "There's no design open.".to_owned())?;
        let design = d.design().ok_or_else(|| "There's no design open.".to_owned())?;
        let plans = d.mat_plans();
        let (k, of) = d.mat_to_cut();
        let on = mats::on_mat(design, &plans, k).unwrap_or_else(|| Design { shapes: Vec::new(), ..design.clone() });
        // Mirrored for iron-on, as the design is set to be.
        let job = crate::design::print::job(&on, &d.project.layout, &self.settings.cut)?;
        let what = mats::material_text(design, &plans, k, &self.settings.materials);
        let n = k + 1;
        let (status, load) = match (design.mat == Mat::None, of > 1) {
            (false, true) => {
                (format!("Load mat {n} of {of}"), format!("Load mat {n} of {of} with the {what}, in its top-left corner, against the guide."))
            }
            (false, false) => ("Load the mat".to_owned(), format!("Load the mat with the {what} in its top-left corner, against the guide.")),
            (true, true) => (format!("Load roll {n} of {of}"), format!("Load roll {n} of {of}, the {what}, with no mat: square against the guide.")),
            (true, false) => ("Load the roll".to_owned(), format!("Load the {what} from the roll, with no mat: square against the guide.")),
        };
        Ok((d.id, job, MatCut { mat: k, of, design: on, status, load }))
    }

    /// A mat is cut: tick it off, and go on to the next still to cut.
    pub(in crate::app) fn mat_cut(&mut self, doc: u64, cut: MatCut) {
        let own = self.settings.materials.clone();
        let Some(d) = self.doc_by_id(doc) else { return };
        let Some(design) = d.design().cloned() else { return };
        let MatCut { mat, of, design: as_cut, .. } = cut;
        d.view.mats.cut.retain(|(m, _)| *m != mat);
        d.view.mats.cut.push((mat, as_cut));
        let plans = d.mat_plans();
        let n = plans.len();
        let next = (mat + 1..n).chain(0..mat).find(|&k| !d.mat_is_cut(&design, &plans, k));
        let lined_up = layering::on(&design);
        let (word, unload) = match (design.mat, lined_up) {
            (Mat::None, false) => ("roll", "Cut it off the roll below the cut, and peel the pieces off."),
            (Mat::None, true) => ("roll", "Cut it off the roll below the cut, and weed it, leaving the marks."),
            (_, false) => ("mat", "Unload it and peel the pieces off."),
            (_, true) => ("mat", "Unload it and weed it, leaving the marks."),
        };
        if of <= 1 {
            let unload = if word == "roll" { unload } else { "Unload the mat and peel the pieces off." };
            self.toasts.push(Toast::success(format!("Design cut. {unload}")));
            return;
        }
        let toast = match next {
            Some(k) => {
                d.view.mats.current = k;
                d.view.mats.picked = None;
                let what = mats::material_text(&design, &plans, k, &own);
                Toast::success(format!("{} {} cut. {unload} Next, {word} {}: the {what}.", title(&design), mat + 1, k + 1))
                    .with_action(format!("Cut {word} {}", k + 1), "cut.design")
            }
            None => {
                let stack = if lined_up { " Then stack the layers with their marks matched." } else { "" };
                Toast::success(format!("{} {} cut, the last of them. {unload}{stack}", title(&design), mat + 1))
            }
        };
        self.toasts.push(toast);
    }

    /// Cut the design's mat `k` from material `id`, when it has several mats; it's kept with
    /// that mat.
    pub(in crate::app) fn choose_mat_material(&mut self, id: Option<String>, now: f64) -> bool {
        let Some(d) = self.doc_mut() else { return false };
        let mut plans = d.mat_plans();
        if plans.len() < 2 {
            return false;
        }
        let (k, _) = d.mat_to_cut();
        let mut fallback = d.design().and_then(|d| d.cut_material.clone());
        // No material for this mat alone: the others keep the design's.
        if id.is_none()
            && let Some(f) = fallback.take()
        {
            for p in plans.iter_mut().filter(|p| p.material.is_none()) {
                p.material = Some(f.clone());
            }
        }
        if let Some(p) = plans.get_mut(k) {
            p.material = id;
        }
        d.edit_design("", now, |d| {
            d.mats = plans;
            d.cut_material = fallback;
        });
        true
    }

    /// Layering, in the Cut step: marks cut on every colour's mat, outside the design, to
    /// line up layered vinyl by, and how to use them.
    pub(in crate::app) fn layering_section(&mut self, ui: &mut Ui, t: &Tokens) {
        let now = ui.input(|i| i.time);
        let Some(doc) = self.doc_mut() else { return };
        // A design that prints is lined up by the printer's registration marks instead.
        let Some(design) = doc.design().cloned().filter(|d| !crate::design::print::prints(d)) else { return };
        let m = design.layer_marks;
        let split = mats::split(&design);
        let word = mats::word(&design);
        craft_ui::section(ui, "design_layering", "Layering", m.on, |ui| {
            note(ui, "For layered vinyl and the like: each colour cut on its own, then stacked.", t);
            if design.tiling.on {
                note(
                    ui,
                    "Cut in tiles, the design is cut as it's laid out rather than a colour at a time, so there are no marks for layers: the tiles have marks of their own.",
                    t,
                );
            } else if !split {
                note(ui, &format!("Turn on A {word} for each colour, above, to cut each colour on its own with marks to line the layers up by."), t);
            }
            let mut on = m.on;
            let tip = format!(
                "The same small marks are cut outside the design on every colour's {word}, and each colour where it is in the design, so the layers go one on another exactly"
            );
            if ui.add_enabled(split, egui::Checkbox::new(&mut on, "Marks to line up the layers")).on_hover_text(tip).changed() {
                doc.edit_design("", now, |d| d.layer_marks.on = on);
            }
            if !(m.on && split) {
                return;
            }
            row(ui, "Marks", t, |ui| {
                let mut i = MarkShape::ALL.iter().position(|s| *s == m.shape).unwrap_or(0);
                let labels: Vec<&str> = MarkShape::ALL.iter().map(|s| s.label()).collect();
                let tip = "Squares are the easiest to weed; with crosses, the slightest turn shows";
                if craft_ui::segmented(ui, &mut i, &labels).on_hover_text(tip).changed() {
                    let shape = MarkShape::ALL.get(i).copied().unwrap_or_default();
                    doc.edit_design("", now, |d| d.layer_marks.shape = shape);
                }
            });
            if let Some(v) = row(ui, "Size", t, |ui| length(ui, m.size, design.inches, layering::SMALLEST_MM)) {
                doc.edit_design("design.mark_size", now, |d| d.layer_marks.size = v.min(50.0));
            }
            if let Some(v) = row(ui, "Distance", t, |ui| length(ui, m.distance, design.inches, 0.0)) {
                doc.edit_design("design.mark_distance", now, |d| d.layer_marks.distance = v.min(100.0));
            }
            let (size, out) = (length_text(m.size, design.inches), length_text(m.distance, design.inches));
            let shapes = m.shape.label().to_lowercase();
            note(
                ui,
                &format!(
                    "Three {shapes} {size} across, {out} out from the design's corners, in the same places on every {word}. Each colour is cut where it is in the design: its pieces can go onto another {word}, but not move about it."
                ),
                t,
            );
            if !layering::fits(&design) {
                super::super::inspector::warning(
                    ui,
                    "The design and its marks don't fit on the material: make the marks smaller or closer, or the material bigger.",
                    t,
                );
            }
            note(
                ui,
                "Weed each layer, leaving its marks. Lift the top layer with transfer tape and lay it on the next one down, still on its backing, with the marks matched. Press it down, lift the two together onto the next, and so on. Peel the marks off once the layers are stacked.",
                t,
            );
        });
    }
}

/// The Cut step's canvas: the mats down the left, and the mat to cut, with its pieces where
/// they'll be cut and the order the blade takes.
pub(super) fn show(ui: &mut Ui, doc: &mut Doc, t: &Tokens) {
    let now = ui.input(|i| i.time);
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, t.bg);
    let Some(design) = doc.design().cloned() else { return };
    // The revision of the design as it is here: a piece put down below changes it.
    let revision = doc.revision;
    let plans = doc.mat_plans();
    doc.view.mats.current = doc.view.mats.current.min(plans.len().saturating_sub(1));
    let strip = Rect::from_min_max(full.min, pos2(full.left() + STRIP_W, full.bottom()));
    let area = Rect::from_min_max(pos2(strip.right(), full.top()), full.max);
    let draw = Rect::from_min_max(area.min + vec2(RULER, RULER), area.max);
    let targets = strip_of_mats(ui, doc, &design, &plans, strip, t);

    let k = doc.view.mats.current;
    let mv = &mut doc.view.mats;
    if mv.picked.is_some_and(|id| mats::find(&plans, id).is_none_or(|(m, _)| m != k)) {
        (mv.picked, mv.drag) = (None, None);
    }
    let on = mats::on_mat(&design, &plans, k).unwrap_or_else(|| Design { shapes: Vec::new(), ..design.clone() });
    let used = mats::roll_used(&on);
    let mut fitted = View::default();
    // The roll goes on past what's shown: keep the hint at the bottom clear of how much is used.
    let fit_to = if design.mat == Mat::None { Rect::from_min_max(draw.min, pos2(draw.right(), draw.bottom() - 56.0)) } else { draw };
    fit(&mut fitted, fit_to, design.mat_size().0, shown_length(&design, used));
    let m = Mapping { origin: draw.min + fitted.pan, zoom: fitted.zoom };
    (doc.view.mats.shown, doc.view.mats.targets) = (Some(m), targets.clone());
    let resp = ui.interact(draw, ui.id().with(("mats", doc.id)), Sense::click_and_drag());
    crate::app::access::canvas(&resp, || {
        format!("{} {} of {}, with {}", title(&design), k + 1, plans.len(), crate::app::plural(on.shapes.len(), "shape"))
    });
    pick_and_drag(ui, doc, &design, &plans, &on, &resp, m, &targets, now);

    // The mat, and its pieces as pixels, with the one picked up where it's being dragged.
    let painter = ui.painter().with_clip_rect(draw);
    mat_picture(&painter, &design, m, true);
    let mv = &doc.view.mats;
    let picked: Vec<u64> =
        mv.picked.and_then(|id| mats::find(&plans, id)).and_then(|(m, i)| plans.get(m)?.pieces.get(i)).map(|p| p.shapes.clone()).unwrap_or_default();
    let moved = mv.drag.map(|(_, d)| d).filter(|_| !picked.is_empty());
    let mut shown = on.clone();
    if let Some((dx, dy)) = moved {
        shown.move_by(&picked, dx, dy);
    }
    let moved_bits = moved.map(|(dx, dy)| [dx.to_bits(), dy.to_bits()]);
    let key = RenderKey {
        doc: doc.id,
        revision,
        mat: k,
        moved: moved_bits,
        zoom: m.zoom.to_bits(),
        origin: [m.origin.x.to_bits(), m.origin.y.to_bits()],
        size: [0, 0],
    };
    if let Some(tex) = pieces_texture(ui, &mut doc.view.mats, key, draw, m, &shown) {
        painter.image(tex, draw, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_white_alpha(110));
    }
    let plan = super::memo(ui, ("mat_cut_order", doc.id), (revision, k, moved_bits, picked.clone()), || crate::design::cut::plan(&shown));
    cut_order(&painter, &plan, (0.0, 0.0), m, t);
    roll_used_line(&painter, &design, used, m, t);
    // Attached pieces are marked: they stay where they are.
    for p in plans.get(k).map_or(&[][..], |plan| plan.pieces.as_slice()) {
        if let (Some(&id), Some(b)) = (p.shapes.first(), shown.bounds(&p.shapes))
            && mats::is_attached(&design, &plans, id)
        {
            let r = Rect::from_center_size(m.pos((b.x1, b.y0)) + vec2(2.0, -2.0), vec2(18.0, 18.0));
            painter.circle(r.center(), 9.0, t.surface_raised, Stroke::new(1.0, t.border));
            craft_ui::icons::paint(ui, r.shrink(3.0), "link", t.text_muted);
        }
    }

    // The piece under the pointer, and the one picked, outlined.
    let mv = &doc.view.mats;
    if mv.drag.is_none()
        && let Some(id) = resp.hover_pos().and_then(|p| piece_at(&on, m, p))
        && !picked.contains(&id)
    {
        let piece = mats::find(&plans, id).and_then(|(m, i)| plans.get(m)?.pieces.get(i)).map(|p| p.shapes.clone()).unwrap_or_default();
        for s in shown.shapes.iter().filter(|s| piece.contains(&s.id)) {
            outline(&painter, s, m, Stroke::new(1.0, t.accent));
        }
    }
    let clear = moved.is_none_or(|(dx, dy)| picked.first().is_some_and(|&id| mats::clear_of_others(&design, &plans, id, dx, dy)));
    if let Some(b) = shown.bounds(&picked) {
        let colour = if clear { t.accent } else { t.danger };
        for s in shown.shapes.iter().filter(|s| picked.contains(&s.id)) {
            outline(&painter, s, m, Stroke::new(1.5, colour));
        }
        let r = Rect::from_min_max(m.pos((b.x0, b.y0)), m.pos((b.x1, b.y1))).expand(3.0);
        painter.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.0, colour.gamma_multiply(0.8)), StrokeKind::Outside);
        if moved.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
    }
    rulers(ui, area, draw, m, &design, t);

    let attached = picked.first().is_some_and(|&id| mats::is_attached(&design, &plans, id));
    let word = mats::word(&design);
    let lined_up = layering::on(&design);
    let hint = if plans.is_empty() {
        "There's nothing to cut: add a shape, or show the hidden ones.".to_owned()
    } else if !clear {
        "There's another piece there: put it down clear of the others.".to_owned()
    } else if lined_up && moved.is_some() {
        format!("Put it down on another {word} on the left. It's cut where it is in the design, to line up with the marks.")
    } else if lined_up {
        format!("Each piece is cut where it is in the design, to line up with the marks. Drag one onto another {word} on the left to cut it there.")
    } else if attached {
        format!("Attached, so it's cut where it is on the canvas. Detach it to move it about the {word}.")
    } else if moved.is_some() {
        format!("Put it down on this {word}, or on another {word} on the left.")
    } else {
        format!("Drag a piece to move it on its {word}, or onto another {word} on the left.")
    };
    painter.text(
        pos2(draw.center().x, draw.bottom() - space::XL),
        Align2::CENTER_BOTTOM,
        hint,
        craft_ui::fonts::regular(type_size::BODY),
        t.text_muted,
    );
    if moved.is_none()
        && let Some(b) = shown.bounds(&picked)
        && let Some(&id) = picked.first()
    {
        let r = Rect::from_min_max(m.pos((b.x0, b.y0)), m.pos((b.x1, b.y1)));
        move_bar(ui, doc, &design, &plans, id, r, draw, now, t);
    }
}

/// The piece under `p` on the mat, by its topmost shape there.
fn piece_at(on: &Design, m: Mapping, p: Pos2) -> Option<u64> {
    let (p, slop) = (m.mm(p), f64::from(4.0 / m.zoom));
    on.shapes.iter().rev().find(|s| s.hit(p, slop)).map(|s| s.id)
}

/// Pick a piece out with a click; drag it about the mat (kept on the material and clear of
/// the others), or onto another mat down the side.
#[allow(clippy::too_many_arguments)]
fn pick_and_drag(
    ui: &Ui,
    doc: &mut Doc,
    design: &Design,
    plans: &[MatPlan],
    on: &Design,
    resp: &egui::Response,
    m: Mapping,
    targets: &[(usize, Rect)],
    now: f64,
) {
    let (origin, latest, escape) = ui.input(|i| (i.pointer.press_origin(), i.pointer.latest_pos(), i.key_pressed(Key::Escape)));
    let mv = &mut doc.view.mats;
    if resp.clicked() {
        mv.picked = resp.interact_pointer_pos().and_then(|p| piece_at(on, m, p));
    }
    if resp.drag_started_by(PointerButton::Primary)
        && let Some(start) = origin
    {
        mv.picked = piece_at(on, m, start);
        mv.drag = mv.picked.map(|_| (m.mm(start), (0.0, 0.0)));
    }
    if resp.dragged_by(PointerButton::Primary)
        && let (Some(id), Some((from, moved)), Some(p)) = (mv.picked, &mut mv.drag, resp.interact_pointer_pos())
    {
        let p = m.mm(p);
        let (dx, dy) = (p.0 - from.0, p.1 - from.1);
        let shapes = mats::find(plans, id).and_then(|(k, i)| plans.get(k)?.pieces.get(i)).map(|p| p.shapes.clone()).unwrap_or_default();
        // Kept on the material.
        let (mw, mh) = design.mat_size();
        let area = Bounds::new(0.0, 0.0, design.material.w.min(mw), design.material.h.min(mh));
        *moved = match on.bounds(&shapes) {
            // Attached, it's cut where it is on the canvas: it can only go onto another mat.
            // Lined up with the marks, it's cut where it is in the design, so the same.
            _ if mats::is_attached(design, plans, id) || layering::on(design) => (0.0, 0.0),
            Some(b) => (dx.min(area.x1 - b.x1).max(area.x0 - b.x0), dy.min(area.y1 - b.y1).max(area.y0 - b.y0)),
            None => (dx, dy),
        };
    }
    if escape {
        (mv.picked, mv.drag) = (None, None);
    }
    if !resp.drag_stopped() {
        return;
    }
    let (Some(id), Some((_, (dx, dy)))) = (mv.picked, mv.drag.take()) else { return };
    let k = mv.current;
    let over = latest.and_then(|p| targets.iter().find(|(_, r)| r.contains(p))).map(|(j, _)| *j);
    let new = match over {
        Some(j) if j != k => {
            mv.picked = None;
            Some(mats::move_piece(design, plans, id, j))
        }
        _ if dx.abs() + dy.abs() > 1e-9 && mats::clear_of_others(design, plans, id, dx, dy) => Some(mats::nudge_piece(plans, id, dx, dy)),
        _ => None,
    };
    if let Some(new) = new {
        doc.edit_design("", now, |d| d.mats = new);
    }
}

/// The mat, its border and the material on it, with the grid when there's room for it.
/// From the roll, there's no mat: just the material.
fn mat_picture(painter: &egui::Painter, design: &Design, m: Mapping, with_grid: bool) {
    let (mat_w, mat_h) = design.mat_size();
    let mat = Rect::from_min_max(m.pos((0.0, 0.0)), m.pos((mat_w, mat_h)));
    let corner = if with_grid { 6 } else { 3 };
    let border = if design.mat == Mat::None { 1.0 } else { m.len(MAT_BORDER_MM) };
    painter.rect(mat.expand(border), CornerRadius::same(corner), MAT, Stroke::new(1.0, MAT_EDGE), StrokeKind::Inside);
    let material = Rect::from_min_max(m.pos((0.0, 0.0)), m.pos((design.material.w.min(mat_w), design.material.h.min(mat_h))));
    painter.rect_filled(material, 0.0, MATERIAL);
    if with_grid {
        grid(painter, design, m, mat);
    }
}

/// The pieces on the mat as pixels, drawn again only when they or the view change.
fn pieces_texture(ui: &Ui, mv: &mut MatsView, mut key: RenderKey, draw: Rect, m: Mapping, shown: &Design) -> Option<egui::TextureId> {
    let ppp = ui.ctx().pixels_per_point();
    key.size = [(draw.width() * ppp).round().max(1.0) as usize, (draw.height() * ppp).round().max(1.0) as usize];
    if let Some((k, tex)) = &mv.texture
        && *k == key
    {
        return Some(tex.id());
    }
    let at = Placement {
        scale: f64::from(m.zoom * ppp),
        origin: (f64::from((m.origin.x - draw.min.x) * ppp), f64::from((m.origin.y - draw.min.y) * ppp)),
    };
    let pixmap = render::render(shown, key.size[0] as u32, key.size[1] as u32, &at, 2.0 * ppp)?;
    let image = egui::ColorImage::from_rgba_premultiplied(key.size, pixmap.data());
    match &mut mv.texture {
        Some((k, tex)) => {
            tex.set(image, egui::TextureOptions::LINEAR);
            *k = key;
        }
        None => mv.texture = Some((key, ui.ctx().load_texture("mat", image, egui::TextureOptions::LINEAR))),
    }
    mv.texture.as_ref().map(|(_, tex)| tex.id())
}

/// The mats down the left, each with its pieces, its colour, and a tick once it's cut; a
/// click shows one. Returns where each is on screen, to drop pieces on, with a place for a
/// mat of its own while a piece is dragged.
fn strip_of_mats(ui: &mut Ui, doc: &mut Doc, design: &Design, plans: &[MatPlan], strip: Rect, t: &Tokens) -> Vec<(usize, Rect)> {
    ui.painter().rect_filled(strip, 0.0, t.surface);
    ui.painter().vline(strip.right() - 0.5, strip.y_range(), Stroke::new(1.0, t.divider));
    let mat_w = design.mat_size().0;
    // The rolls are shown as far as the longest of them goes.
    let used = (0..plans.len()).filter_map(|k| mats::on_mat(design, plans, k)).map(|on| mats::roll_used(&on)).fold(0.0, f64::max);
    let border = if design.mat == Mat::None { 0.0 } else { MAT_BORDER_MM };
    let w = STRIP_W - 2.0 * space::SM;
    let zoom = (w - 2.0 * space::SM) / (mat_w + 2.0 * border) as f32;
    let picture_h = (shown_length(design, used).min(2.5 * mat_w) + 2.0 * border) as f32 * zoom;
    let label_h = 22.0;
    let dragging = doc.view.mats.drag.is_some();
    let pointer = ui.input(|i| i.pointer.latest_pos());
    let cut: Vec<bool> = (0..plans.len()).map(|k| doc.mat_is_cut(design, plans, k)).collect();
    let current = doc.view.mats.current;
    let mut targets = Vec::new();
    let mut chosen = None;
    let font = craft_ui::fonts::regular(type_size::SMALL);
    ui.scope_builder(UiBuilder::new().max_rect(strip.shrink(space::SM)), |ui| {
        egui::ScrollArea::vertical().id_salt(("mats_strip", doc.id)).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = space::SM;
            for (k, plan) in plans.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(vec2(w, picture_h + label_h + space::SM), Sense::click());
                let visible = rect.intersect(ui.clip_rect());
                let drop_here = dragging && k != current && pointer.is_some_and(|p| visible.contains(p));
                let (fill, edge) = match (k == current, drop_here || resp.hovered()) {
                    (true, _) => (t.accent_soft, Stroke::new(1.5, t.accent)),
                    (false, true) => (t.surface_raised, Stroke::new(1.5, t.accent)),
                    (false, false) => (t.surface_raised, Stroke::new(1.0, t.border)),
                };
                let p = ui.painter().with_clip_rect(visible);
                p.rect(rect, CornerRadius::same(radius::MD), fill, edge, StrokeKind::Inside);
                let border = border as f32 * zoom;
                let mm = Mapping { origin: rect.min + vec2(space::SM + border, space::SM + border), zoom };
                // A long roll is cut short at the bottom of its picture.
                let picture = p.with_clip_rect(
                    Rect::from_min_size(rect.min + vec2(space::SM, space::SM), vec2(w - 2.0 * space::SM, picture_h)).intersect(visible),
                );
                mat_picture(&picture, design, mm, false);
                if let Some(on) = mats::on_mat(design, plans, k) {
                    for s in &on.shapes {
                        let [r, g, b] = s.colour;
                        outline(&picture, s, mm, Stroke::new(1.0, Color32::from_rgb(r, g, b)));
                    }
                }
                // Its number and colour, and a tick once it's cut.
                let row = Rect::from_min_max(pos2(rect.left() + space::SM, rect.bottom() - label_h), pos2(rect.right() - space::SM, rect.bottom()));
                let [r, g, b] = plan.colour;
                p.circle(pos2(row.left() + 6.0, row.center().y), 5.0, Color32::from_rgb(r, g, b), Stroke::new(1.0, t.border));
                let label = format!("{} {} · {}", title(design), k + 1, mats::colour_name(plan.colour));
                let done = if cut.get(k).copied().unwrap_or(false) { ", cut" } else { "" };
                crate::app::access::choice(&resp, k == current, &format!("{label}{done}"));
                p.text(pos2(row.left() + 16.0, row.center().y), Align2::LEFT_CENTER, label, font.clone(), t.text);
                if cut.get(k).copied().unwrap_or(false) {
                    let tick = Rect::from_center_size(pos2(row.right() - 8.0, row.center().y), vec2(14.0, 14.0));
                    p.circle_filled(tick.center(), 8.0, t.success);
                    craft_ui::icons::paint(ui, tick.shrink(2.0), "check", t.text_on_accent);
                }
                let word = mats::word(design);
                let tip = if cut.get(k).copied().unwrap_or(false) { format!("Cut. Show this {word}") } else { format!("Show this {word}") };
                if resp.on_hover_text(tip).clicked() {
                    chosen = Some(k);
                }
                targets.push((k, visible));
            }
            if dragging {
                let (rect, _) = ui.allocate_exact_size(vec2(w, 56.0), Sense::hover());
                let visible = rect.intersect(ui.clip_rect());
                let over = pointer.is_some_and(|p| visible.contains(p));
                let stroke = Stroke::new(if over { 1.5 } else { 1.0 }, if over { t.accent } else { t.text_muted });
                let r = rect.shrink(1.0);
                let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                ui.painter().with_clip_rect(visible).extend(egui::Shape::dashed_line(&corners, stroke, 5.0, 4.0));
                let text = format!("A {} of its own", mats::word(design));
                ui.painter().with_clip_rect(visible).text(rect.center(), Align2::CENTER_CENTER, text, font.clone(), t.text_muted);
                targets.push((plans.len(), visible));
            }
        });
    });
    if let Some(k) = chosen {
        doc.show_mat(k);
    }
    targets
}

/// A small bar under the picked piece, to move it onto another mat.
#[allow(clippy::too_many_arguments)]
fn move_bar(ui: &mut Ui, doc: &mut Doc, design: &Design, plans: &[MatPlan], id: u64, r: Rect, bounds: Rect, now: f64, t: &Tokens) {
    let h = t.density.tool_size();
    let size = vec2(h + 12.0, h + 12.0);
    let mut y = r.bottom() + space::LG;
    if y + size.y > bounds.bottom() - space::SM {
        y = r.top() - space::LG - size.y;
    }
    let x = (r.center().x - size.x / 2.0).min(bounds.right() - space::SM - size.x).max(bounds.left() + space::SM);
    let y = y.min(bounds.bottom() - space::SM - size.y).max(bounds.top() + space::SM);
    let rect = Rect::from_min_size(pos2(x, y), size);
    floating_frame(ui, rect, t);
    let k = doc.view.mats.current;
    let mut to = None;
    ui.scope_builder(UiBuilder::new().max_rect(rect.shrink(6.0)), |ui| {
        let word = mats::word(design);
        let button = craft_ui::icon_button(ui, "layers", &Tip::new(&format!("Move to another {word}")), false);
        egui::Popup::menu(&button).show(|ui| {
            for (j, plan) in plans.iter().enumerate().filter(|(j, _)| *j != k) {
                if ui.button(format!("{} {} · {}", title(design), j + 1, mats::colour_name(plan.colour))).clicked() {
                    to = Some(j);
                }
            }
            if ui.button(format!("A {word} of its own")).clicked() {
                to = Some(plans.len());
            }
        });
    });
    if let Some(j) = to {
        let new = mats::move_piece(design, plans, id, j);
        doc.edit_design("", now, |d| d.mats = new);
        doc.view.mats.picked = None;
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::App;
    use super::super::super::commands::Mode;
    use super::*;
    use crate::design::{Kind, Shape};
    use egui::Event;

    const RED: [u8; 3] = [0xE0, 0x5A, 0x47];

    fn frame(ctx: &egui::Context, app: &mut App, time: &mut f64, events: Vec<Event>) {
        *time += 0.05;
        // Never write the settings of whoever runs the tests.
        app.settings_changed_at = None;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
            time: Some(*time),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
        app.settings_changed_at = None;
    }

    /// Two squares in the first colour and a red circle, in the Cut step.
    fn two_colours(ctx: &egui::Context, time: &mut f64) -> (App, [u64; 3]) {
        let mut app = App::new(ctx, Vec::new());
        app.pretend_cutter = true;
        app.settings.materials.clear();
        app.settings.cut_material = None;
        app.settings.cut = crate::cutter::gpgl::CutSettings::default();
        app.pending.push("file.new_design".into());
        frame(ctx, &mut app, time, Vec::new());
        let mut ids = [0; 3];
        app.doc_mut().unwrap().edit_design("", 0.0, |d| {
            ids[0] = d.add(Shape::new(Kind::Rect { w: 40.0, h: 40.0, corner: 0.0 }, (100.0, 100.0)));
            ids[1] = d.add(Shape::new(Kind::Rect { w: 40.0, h: 40.0, corner: 0.0 }, (200.0, 100.0)));
            ids[2] = d.add(Shape::new(Kind::Ellipse { w: 30.0, h: 30.0 }, (150.0, 200.0)));
            // Shapes added take the next colour in turn.
            d.get_mut(ids[1]).unwrap().colour = d.get(ids[0]).unwrap().colour;
            d.get_mut(ids[2]).unwrap().colour = RED;
            d.by_colour = true;
        });
        app.mode = Mode::Cut;
        frame(ctx, &mut app, time, Vec::new());
        (app, ids)
    }

    fn cut_and_wait(ctx: &egui::Context, app: &mut App, time: &mut f64) -> Vec<String> {
        app.toasts.clear();
        app.pending.push("cut.design".into());
        frame(ctx, app, time, Vec::new());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while app.cutting() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
            frame(ctx, app, time, Vec::new());
        }
        app.toasts.items().iter().map(|t| t.message.clone()).collect()
    }

    fn drag(ctx: &egui::Context, app: &mut App, time: &mut f64, from: Pos2, to: Pos2) {
        let press = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(ctx, app, time, vec![Event::PointerMoved(from)]);
        frame(ctx, app, time, vec![press(from, true)]);
        for i in 1..=5 {
            frame(ctx, app, time, vec![Event::PointerMoved(from + (to - from) * (i as f32 / 5.0))]);
        }
        frame(ctx, app, time, vec![press(to, false)]);
        frame(ctx, app, time, Vec::new());
    }

    /// Where a piece's middle is on screen, on the mat shown.
    fn middle(app: &App, shape: u64) -> Pos2 {
        let d = app.doc().unwrap();
        let plans = d.mat_plans();
        let (m, i) = mats::find(&plans, shape).unwrap();
        let p = &plans[m].pieces[i];
        let b = d.design().unwrap().bounds(&p.shapes).unwrap();
        d.view.mats.shown.unwrap().pos((p.x + b.w() / 2.0, p.y + b.h() / 2.0))
    }

    #[test]
    fn a_design_is_cut_a_mat_at_a_time() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let (mut app, ids) = two_colours(&ctx, &mut time);
        let plans = app.doc().unwrap().mat_plans();
        assert_eq!(plans.len(), 2, "a mat for each colour");
        assert_eq!(plans[1].colour, RED);
        assert_eq!(app.doc().unwrap().mat_to_cut(), (0, 2));
        let (_, _, first) = app.mat_job().unwrap();
        assert_eq!(first.status, "Load mat 1 of 2");
        assert_eq!(first.load, "Load mat 1 of 2 with the blue material, in its top-left corner, against the guide.");
        let toasts = cut_and_wait(&ctx, &mut app, &mut time);
        assert!(toasts.iter().any(|m| m.starts_with("Mat 1 cut.") && m.ends_with("Next, mat 2: the red material.")), "{toasts:?}");
        let d = app.doc().unwrap();
        let design = d.design().unwrap().clone();
        assert_eq!(d.mat_to_cut(), (1, 2), "on to the next mat");
        assert!(d.mat_is_cut(&design, &plans, 0) && !d.mat_is_cut(&design, &plans, 1));
        // Only the mat's own shapes were cut.
        assert_eq!(d.view.mats.cut[0].1.shapes.iter().map(|s| s.id).collect::<Vec<_>>(), [ids[0], ids[1]]);
        let toasts = cut_and_wait(&ctx, &mut app, &mut time);
        assert!(toasts.iter().any(|m| m.starts_with("Mat 2 cut, the last of them.")), "{toasts:?}");
        assert!(app.doc().unwrap().mat_is_cut(&design, &plans, 1));
        // A mat changed since it was cut is to cut again.
        app.doc_mut().unwrap().edit_design("", 0.0, |d| d.get_mut(ids[0]).unwrap().set_size(50.0, 50.0));
        let d = app.doc().unwrap();
        assert!(!d.mat_is_cut(d.design().unwrap(), &d.mat_plans(), 0));

        // Each mat has its own material; the first is the design's.
        app.choose_material(Some("vinyl".into()), 0.0);
        let d = app.doc().unwrap().design().unwrap();
        assert_eq!((d.mats[1].material.as_deref(), d.cut_material.as_deref()), (Some("vinyl"), None));
        assert_eq!(app.job_material().as_deref(), Some("vinyl"));
        assert_eq!(app.settings.cut.depth, 1, "the vinyl's blade settings");
        app.doc_mut().unwrap().show_mat(0);
        assert_eq!(app.job_material(), None);
        frame(&ctx, &mut app, &mut time, Vec::new());
        app.choose_material(Some("card-stock".into()), 0.0);
        app.doc_mut().unwrap().show_mat(1);
        assert_eq!(app.job_material().as_deref(), Some("vinyl"));
        // No material for a mat leaves the others theirs.
        app.doc_mut().unwrap().edit_design("", 0.0, |d| {
            d.cut_material = Some("card-stock".into());
            d.mats[0].material = None;
        });
        app.choose_material(None, 0.0);
        let d = app.doc().unwrap().design().unwrap();
        assert_eq!((d.mats[0].material.as_deref(), d.mats[1].material.as_deref(), d.cut_material.as_deref()), (Some("card-stock"), None, None));
    }

    #[test]
    fn the_mats_are_laid_out_again_after_each_change() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let (mut app, ids) = two_colours(&ctx, &mut time);
        let laid_out = |app: &App| mats::layout(app.doc().unwrap().design().unwrap());
        assert_eq!(app.doc().unwrap().mat_plans(), laid_out(&app));
        assert_eq!(app.doc().unwrap().mat_to_cut(), (0, 2));
        // The circle the squares' colour: one mat.
        let blue = app.doc().unwrap().design().unwrap().get(ids[0]).unwrap().colour;
        app.doc_mut().unwrap().edit_design("", 0.0, |d| d.get_mut(ids[2]).unwrap().colour = blue);
        assert_eq!(app.doc().unwrap().mat_to_cut(), (0, 1));
        assert_eq!(app.doc().unwrap().mat_plans(), laid_out(&app));
        frame(&ctx, &mut app, &mut time, Vec::new());
        app.doc_mut().unwrap().undo();
        assert_eq!(app.doc().unwrap().mat_to_cut(), (0, 2));
        assert_eq!(app.doc().unwrap().mat_plans(), laid_out(&app));
        frame(&ctx, &mut app, &mut time, Vec::new());
    }

    /// The pieces as they are drawn after one is put down and as they'd be drawn afresh.
    #[test]
    fn pieces_show_where_they_were_put_down() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let (mut app, ids) = two_colours(&ctx, &mut time);
        let size = vec2(1280.0, 800.0);
        let shown = |app: &App| app.doc().unwrap().view.mats.texture.as_ref().map(|(_, t)| t.id());
        let mut last = None;
        let mut frame = |app: &mut App, time: &mut f64, events| {
            for (id, picture) in super::super::frame_pictures(&ctx, app, size, time, events) {
                if Some(id) == shown(app) {
                    last = Some(picture);
                }
            }
            last.clone()
        };
        let x = |app: &App| {
            let plans = app.doc().unwrap().mat_plans();
            let (m, i) = mats::find(&plans, ids[0]).unwrap();
            plans[m].pieces[i].x
        };
        let was = x(&app);
        let from = middle(&app, ids[0]);
        let to = from + vec2(30.0, 100.0) * app.doc().unwrap().view.mats.shown.unwrap().zoom;
        let press = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(&mut app, &mut time, vec![Event::PointerMoved(from)]);
        frame(&mut app, &mut time, vec![press(from, true)]);
        for i in 1..=5 {
            frame(&mut app, &mut time, vec![Event::PointerMoved(from + (to - from) * (i as f32 / 5.0))]);
        }
        frame(&mut app, &mut time, vec![press(to, false)]);
        let after = frame(&mut app, &mut time, Vec::new()).unwrap();
        assert!((x(&app) - was - 30.0).abs() < 0.5, "it moved");
        // Drawn afresh.
        app.doc_mut().unwrap().view.mats.texture = None;
        let afresh =
            super::super::frame_pictures(&ctx, &mut app, size, &mut time, Vec::new()).into_iter().find(|(id, _)| Some(*id) == shown(&app)).unwrap().1;
        assert!(after == afresh, "the piece is drawn where it was put down");
    }

    #[test]
    fn pieces_are_dragged_about_their_mat_and_onto_another() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let (mut app, ids) = two_colours(&ctx, &mut time);
        let zoom = app.doc().unwrap().view.mats.shown.unwrap().zoom;
        let at = |app: &App, id: u64| {
            let plans = app.doc().unwrap().mat_plans();
            let (m, i) = mats::find(&plans, id).unwrap();
            (m, plans[m].pieces[i].x, plans[m].pieces[i].y)
        };
        // Down 100 mm and across 30 mm, onto empty material.
        let (m, x, y) = at(&app, ids[0]);
        let from = middle(&app, ids[0]);
        drag(&ctx, &mut app, &mut time, from, from + vec2(30.0, 100.0) * zoom);
        let (m2, x2, y2) = at(&app, ids[0]);
        assert_eq!(m2, m);
        assert!((x2 - x - 30.0).abs() < 0.5 && (y2 - y - 100.0).abs() < 0.5, "{x2},{y2} from {x},{y}");
        assert!(!app.doc().unwrap().design().unwrap().mats.is_empty(), "the layout is kept with the design");
        assert_eq!(app.doc().unwrap().design().unwrap().get(ids[0]).map(|s| (s.x, s.y)), Some((100.0, 100.0)), "the canvas is as it was");
        // The order of the cuts shown is the mat's as it is now, with the piece where it was put.
        let d = app.doc().unwrap();
        let on = mats::on_mat(d.design().unwrap(), &d.mat_plans(), m).unwrap();
        let shown =
            super::super::memo_kept::<(u64, usize, Option<[u64; 2]>, Vec<u64>), Vec<crate::design::cut::Piece>>(&ctx, ("mat_cut_order", d.id));
        assert_eq!(shown.map(|(_, plan)| (*plan).clone()), Some(crate::design::cut::plan(&on)));
        // Onto the other square: it goes back.
        let (onto, from) = (middle(&app, ids[1]), middle(&app, ids[0]));
        drag(&ctx, &mut app, &mut time, from, onto);
        assert_eq!(at(&app, ids[0]), (m2, x2, y2));
        // Off the edge of the material: it stops at the edge.
        let from = middle(&app, ids[0]);
        drag(&ctx, &mut app, &mut time, from, from + vec2(-2000.0, 0.0));
        assert!(at(&app, ids[0]).1.abs() < 1e-6, "{:?}", at(&app, ids[0]));
        // Onto the red mat down the side.
        let target = app.doc().unwrap().view.mats.targets.iter().find(|(k, _)| *k == 1).map(|(_, r)| r.center()).unwrap();
        let from = middle(&app, ids[0]);
        drag(&ctx, &mut app, &mut time, from, target);
        assert_eq!(at(&app, ids[0]).0, 1, "on the red mat");
        assert_eq!(app.doc().unwrap().mat_plans()[1].pieces.len(), 2);
        // And onto a mat of its own: the place for one shows while a piece is dragged.
        app.doc_mut().unwrap().show_mat(1);
        frame(&ctx, &mut app, &mut time, Vec::new());
        let from = middle(&app, ids[0]);
        let press = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(&ctx, &mut app, &mut time, vec![Event::PointerMoved(from)]);
        frame(&ctx, &mut app, &mut time, vec![press(from, true)]);
        frame(&ctx, &mut app, &mut time, vec![Event::PointerMoved(from + vec2(20.0, 20.0))]);
        frame(&ctx, &mut app, &mut time, vec![Event::PointerMoved(from + vec2(25.0, 25.0))]);
        let own = app.doc().unwrap().view.mats.targets.iter().find(|(k, _)| *k == 2).map(|(_, r)| r.center()).unwrap();
        frame(&ctx, &mut app, &mut time, vec![Event::PointerMoved(own)]);
        frame(&ctx, &mut app, &mut time, vec![press(own, false)]);
        frame(&ctx, &mut app, &mut time, Vec::new());
        assert_eq!(app.doc().unwrap().mat_plans().len(), 3);
        assert_eq!(at(&app, ids[0]).0, 2);
        // Each move is a step to undo.
        app.pending.push("edit.undo".into());
        frame(&ctx, &mut app, &mut time, Vec::new());
        assert_eq!(at(&app, ids[0]).0, 1);
        // A click picks a piece out, and Escape puts it back.
        app.doc_mut().unwrap().show_mat(0);
        frame(&ctx, &mut app, &mut time, Vec::new());
        let p = middle(&app, ids[1]);
        frame(&ctx, &mut app, &mut time, vec![Event::PointerMoved(p), press(p, true)]);
        frame(&ctx, &mut app, &mut time, vec![press(p, false)]);
        frame(&ctx, &mut app, &mut time, Vec::new());
        assert_eq!(app.doc().unwrap().view.mats.picked, Some(ids[1]));
        let escape = Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        frame(&ctx, &mut app, &mut time, vec![escape]);
        assert_eq!(app.doc().unwrap().view.mats.picked, None);
        // Laid out again, the mats are a colour each once more.
        app.doc_mut().unwrap().mats_again(0.0);
        assert!(app.doc().unwrap().design().unwrap().mats.is_empty());
        assert_eq!(app.doc().unwrap().mat_plans().len(), 2);
    }

    #[test]
    fn attached_shapes_stay_where_they_are_on_the_mat() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let (mut app, ids) = two_colours(&ctx, &mut time);
        app.mode = Mode::Cards;
        app.doc_mut().unwrap().view.selection = vec![ids[1], ids[2]];
        assert!(app.command_enabled("design.attach") && !app.command_enabled("design.detach"));
        app.pending.push("design.attach".into());
        frame(&ctx, &mut app, &mut time, Vec::new());
        assert!(!app.command_enabled("design.attach") && app.command_enabled("design.detach"));
        let design = app.doc().unwrap().design().unwrap().clone();
        assert!(design.get(ids[1]).unwrap().attach.is_some() && design.get(ids[1]).unwrap().attach == design.get(ids[2]).unwrap().attach);
        // On one mat, of the circle's colour (it's on top), as they are on the canvas.
        app.mode = Mode::Cut;
        frame(&ctx, &mut app, &mut time, Vec::new());
        let plans = app.doc().unwrap().mat_plans();
        let (m, i) = mats::find(&plans, ids[1]).unwrap();
        assert_eq!(plans[m].colour, RED);
        assert_eq!(plans[m].pieces[i].shapes, [ids[1], ids[2]]);
        let b = design.bounds(&[ids[1], ids[2]]).unwrap();
        assert_eq!((plans[m].pieces[i].x, plans[m].pieces[i].y), (b.x0, b.y0));
        // Dragged about the mat, it stays put.
        app.doc_mut().unwrap().show_mat(m);
        frame(&ctx, &mut app, &mut time, Vec::new());
        let from = middle(&app, ids[2]);
        drag(&ctx, &mut app, &mut time, from, from + vec2(40.0, 40.0));
        let after = app.doc().unwrap().mat_plans();
        assert_eq!(mats::find(&after, ids[1]).map(|(m, i)| (after[m].pieces[i].x, after[m].pieces[i].y)), Some((b.x0, b.y0)));
        // Detached, they're arranged on the mats again.
        app.mode = Mode::Cards;
        app.doc_mut().unwrap().view.selection = vec![ids[2]];
        app.pending.push("design.detach".into());
        frame(&ctx, &mut app, &mut time, Vec::new());
        assert!(app.doc().unwrap().design().unwrap().shapes.iter().all(|s| s.attach.is_none()));
        assert_eq!(app.doc().unwrap().mat_plans().len(), 2);
    }

    #[test]
    fn layers_are_cut_with_marks_to_line_them_up() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let (mut app, ids) = two_colours(&ctx, &mut time);
        app.doc_mut().unwrap().edit_design("", 0.0, |d| d.layer_marks.on = true);
        frame(&ctx, &mut app, &mut time, Vec::new());
        let design = app.doc().unwrap().design().unwrap().clone();
        let marks = |d: &Design| d.shapes.iter().filter(|s| design.get(s.id).is_none()).map(|s| s.bounds().unwrap()).collect::<Vec<_>>();
        let (_, _, first) = app.mat_job().unwrap();
        assert_eq!(marks(&first.design).len(), 3);
        // Dragged about its mat, a piece stays where it is in the design.
        let before = app.doc().unwrap().mat_plans();
        let from = middle(&app, ids[0]);
        drag(&ctx, &mut app, &mut time, from, from + vec2(40.0, 40.0));
        assert_eq!(app.doc().unwrap().mat_plans(), before);
        // Each mat cut is weeded leaving the marks; the next has the same marks.
        let toasts = cut_and_wait(&ctx, &mut app, &mut time);
        assert!(toasts.iter().any(|m| m.contains("weed it, leaving the marks")), "{toasts:?}");
        let (_, _, second) = app.mat_job().unwrap();
        assert_eq!(second.mat, 1);
        assert_eq!(marks(&second.design), marks(&first.design));
        let toasts = cut_and_wait(&ctx, &mut app, &mut time);
        assert!(toasts.iter().any(|m| m.ends_with("Then stack the layers with their marks matched.")), "{toasts:?}");
    }

    #[test]
    fn a_roll_is_cut_without_a_mat() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let (mut app, ids) = two_colours(&ctx, &mut time);
        // Chosen in the Mat section, the roll starts as a yard of material.
        app.doc_mut().unwrap().edit_design("", 0.0, |d| d.set_mat(Mat::None));
        frame(&ctx, &mut app, &mut time, Vec::new());
        let design = app.doc().unwrap().design().unwrap().clone();
        assert_eq!((design.material.w, design.material.h), (304.8, 914.4));
        assert_eq!(design.mat_size(), (304.8, 914.4), "the canvas is as long as the material");
        let mut long = design.clone();
        long.material.h = 5000.0;
        long.set_mat(Mat::None);
        assert_eq!(long.material.h, 3000.0, "as much as the cutter feeds");
        // A roll for each colour, cut one at a time.
        assert_eq!(app.doc().unwrap().cut_label(), "Cut roll 1");
        let (_, _, first) = app.mat_job().unwrap();
        assert_eq!(first.status, "Load roll 1 of 2");
        assert_eq!(first.load, "Load roll 1 of 2, the blue material, with no mat: square against the guide.");
        // Only as much of the roll is shown as the pieces use, and no more than it is wide.
        let shown = app.doc().unwrap().view.mats.shown.unwrap();
        assert!(shown.pos((0.0, 304.8)).y - shown.pos((0.0, 0.0)).y < 800.0);
        let toasts = cut_and_wait(&ctx, &mut app, &mut time);
        assert!(
            toasts.iter().any(|m| m.starts_with("Roll 1 cut. Cut it off the roll below the cut") && m.ends_with("Next, roll 2: the red material.")),
            "{toasts:?}"
        );
        // Cut with no mat, and fed out to just below the cut.
        let d = app.doc().unwrap();
        let cut = d.view.mats.cut[0].1.clone();
        assert_eq!(cut.mat, Mat::None);
        let job = crate::design::cut::job(&cut, &app.settings.cut).unwrap().pop().unwrap().job;
        assert!(job.settings.feed_out_mm.is_some_and(|f| (f - mats::roll_used(&cut)).abs() < 0.5), "{:?}", job.settings.feed_out_mm);
        assert!(mats::roll_used(&cut) < 100.0, "the squares are packed at the top of the roll");
        assert!(cut.get(ids[0]).is_some() && cut.get(ids[2]).is_none());
        // Saved and opened again, it's cut from the roll as before.
        let dir = std::env::temp_dir().join(format!("mtgpp-roll-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("roll.mcdesign");
        app.doc_mut().unwrap().save_to(&path).unwrap();
        let back = crate::project::Project::load(&path).unwrap().design.unwrap();
        let _ = std::fs::remove_dir_all(dir);
        assert_eq!((back.mat, back.material.w, back.material.h), (Mat::None, 304.8, 914.4));
        assert_eq!(mats::layout(&back), mats::layout(&design));
        // Back on a mat, the material is cut down to fit it.
        let mut on_mat = back;
        on_mat.set_mat(Mat::Mat12x24);
        assert_eq!((on_mat.material.w, on_mat.material.h), (304.8, 609.6));
        // Without a roll for each colour, the whole design is cut from one roll, as it is.
        app.doc_mut().unwrap().edit_design("", 0.0, |d| d.by_colour = false);
        frame(&ctx, &mut app, &mut time, Vec::new());
        assert_eq!(app.doc().unwrap().cut_label(), "Cut the design");
        let toasts = cut_and_wait(&ctx, &mut app, &mut time);
        assert!(toasts.iter().any(|m| m.starts_with("Design cut. Cut it off the roll below the cut")), "{toasts:?}");
    }
}
