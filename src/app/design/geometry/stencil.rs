//! Stencil in the inspector: how wide the bridges are, how many go to each middle and which
//! way they run, with a picture of the selection as it would be with them.

use std::hash::{DefaultHasher, Hash, Hasher};

use egui::{CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, vec2};

use craft_ui::tokens::radius;
use craft_ui::{Tokens, Variant};

use super::{note, row};
use crate::design::render::{self, Placement};
use crate::design::stencil::{self, MAX_WIDTH_MM, MIN_WIDTH_MM, Stencil};
use crate::design::{Design, MM_PER_INCH, Op, Shape, geom};

/// Room round the shapes in the picture, in points.
const PAD: f32 = 10.0;

/// Where the stencil settings are kept between stencils (and between runs of the app).
fn id() -> egui::Id {
    egui::Id::new("design_stencil_settings")
}

pub(super) fn settings(ctx: &egui::Context) -> Stencil {
    ctx.data_mut(|d| d.get_persisted(id())).unwrap_or_default()
}

/// A bridge's width in the design's units; the new width in millimetres when it's changed.
fn width(ui: &mut Ui, mm: f64, inches: bool) -> Option<f64> {
    let unit = if inches { MM_PER_INCH } else { 1.0 };
    let mut v = mm / unit;
    let drag = egui::DragValue::new(&mut v)
        .speed(if inches { 0.002 } else { 0.05 })
        .max_decimals(if inches { 3 } else { 2 })
        .range(MIN_WIDTH_MM / unit..=MAX_WIDTH_MM / unit)
        .suffix(if inches { " in" } else { " mm" });
    ui.add_sized(vec2(96.0, ui.spacing().interact_size.y), drag)
        .on_hover_text("How wide each bridge is: wide enough to hold, narrow enough not to spoil the letter")
        .changed()
        .then_some(v * unit)
}

/// A key for the shapes as they are now.
fn key(shapes: &[&Shape], h: &mut DefaultHasher) {
    for s in shapes {
        serde_json::to_string(s).unwrap_or_default().hash(h);
    }
}

/// How many middles the shapes have to hold on, worked out again only when they change.
fn middles(ui: &Ui, shapes: &[&Shape]) -> usize {
    let mut h = DefaultHasher::new();
    key(shapes, &mut h);
    let key = h.finish();
    let cache = egui::Id::new("design_stencil_middles");
    if let Some((k, n)) = ui.data(|d| d.get_temp::<(u64, usize)>(cache))
        && k == key
    {
        return n;
    }
    let n = stencil::middles(shapes);
    ui.data_mut(|d| d.insert_temp(cache, (key, n)));
    n
}

/// The selected shapes as they'd be with bridges, drawn filled as they're cut; kept from frame
/// to frame until the shapes, the settings or the picture's size change.
fn picture(ui: &Ui, shapes: &[&Shape], how: &Stencil, rect: Rect) -> Option<egui::TextureHandle> {
    let ppp = ui.ctx().pixels_per_point();
    let size = [(rect.width() * ppp).round().max(1.0) as usize, (rect.height() * ppp).round().max(1.0) as usize];
    let mut h = DefaultHasher::new();
    key(shapes, &mut h);
    serde_json::to_string(how).unwrap_or_default().hash(&mut h);
    size.hash(&mut h);
    let key = h.finish();
    let cache = egui::Id::new("design_stencil_picture");
    if let Some((k, tex)) = ui.data(|d| d.get_temp::<(u64, egui::TextureHandle)>(cache))
        && k == key
    {
        return Some(tex);
    }
    // Each as it would be cut: filled, whatever it's set to do.
    let shown: Vec<Shape> = shapes
        .iter()
        .map(|s| stencil::bridged(s, how).unwrap_or_else(|| (*s).clone()))
        .map(|s| Shape { op: Op::Cut, hatch: None, pattern: None, ..s })
        .collect();
    let b = geom::union_all(shown.iter().filter_map(Shape::bounds))?;
    let inner = rect.shrink(PAD);
    let k = (f64::from(inner.width()) / b.w().max(1e-9)).min(f64::from(inner.height()) / b.h().max(1e-9));
    let (cx, cy) = b.center();
    let origin = (f64::from(rect.width() / 2.0) - cx * k, f64::from(rect.height() / 2.0) - cy * k);
    let at = Placement { scale: k * f64::from(ppp), origin: (origin.0 * f64::from(ppp), origin.1 * f64::from(ppp)) };
    let mut pixmap = tiny_skia::Pixmap::new(size[0] as u32, size[1] as u32)?;
    for s in &shown {
        render::draw_shape(&mut pixmap, s, &at, 1.5 * ppp);
    }
    let image = egui::ColorImage::from_rgba_premultiplied(size, pixmap.data());
    let tex = ui.ctx().load_texture("design-stencil", image, egui::TextureOptions::LINEAR);
    ui.data_mut(|d| d.insert_temp(cache, (key, tex.clone())));
    Some(tex)
}

/// Bridges for the selection's middles, so they stay joined to the sheet when the shapes are
/// cut out of it: shown when there are middles that would fall out.
pub(super) fn section(ui: &mut Ui, design: &Design, sel: &[u64], t: &Tokens, pending: &mut Vec<String>) {
    let all = design.with_groups(sel);
    let shapes: Vec<&Shape> = design.shapes.iter().filter(|s| all.contains(&s.id) && s.is_closed()).collect();
    let middles = if shapes.is_empty() { 0 } else { middles(ui, &shapes) };
    if middles == 0 {
        return;
    }
    let mut how = settings(ui.ctx());
    let before = how;
    craft_ui::section(ui, "design_stencil", "Stencil", true, |ui| {
        note(ui, "Bridges across the shapes, so the middles of letters like O, A and B stay joined to the sheet when they're cut out of it.", t);
        if let Some(mm) = row(ui, "Bridges", t, |ui| width(ui, how.width, design.inches)) {
            how.width = mm;
        }
        row(ui, "Each middle", t, |ui| {
            let mut i = usize::from(how.two);
            if craft_ui::segmented(ui, &mut i, &["One", "Two"]).changed() {
                how.two = i == 1;
            }
        });
        row(ui, "Angle", t, |ui| {
            ui.add(egui::DragValue::new(&mut how.angle).speed(0.5).range(0.0..=360.0).max_decimals(1).suffix("°"))
                .on_hover_text("Which way the bridges run from each middle, anticlockwise from straight across: 90° is straight up")
        });
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(w, 110.0), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect(rect, CornerRadius::same(radius::MD), t.field, Stroke::new(1.0, t.border), StrokeKind::Inside);
        if let Some(tex) = picture(ui, &shapes, &how, rect) {
            painter.image(tex.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), egui::Color32::WHITE);
        }
        let said = if middles == 1 { "1 middle to hold on.".to_owned() } else { format!("{middles} middles to hold on.") };
        note(ui, &said, t);
        if craft_ui::button_with_icon(ui, Some("spray-can"), "Add the bridges", Variant::Secondary)
            .on_hover_text("Take the bridges out of the shapes, which become outlines of their own")
            .clicked()
        {
            pending.push("design.stencil".into());
        }
    });
    if how != before {
        ui.data_mut(|d| d.insert_persisted(id(), how));
    }
}
