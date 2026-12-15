//! Contour in the inspector: a picture of the selected shape, piece by piece, where clicking a
//! piece leaves it out of the shape or brings it back.

use std::hash::{DefaultHasher, Hash, Hasher};

use egui::{CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, vec2};

use craft_ui::tokens::radius;
use craft_ui::{Tokens, Variant};

use super::super::super::doc::Doc;
use super::note;
use crate::design::geom::{self, Bounds, Poly, TOLERANCE_MM};
use crate::design::render::{self, Placement};
use crate::design::{Design, Shape, contour};

/// Room round the shape in the picture, in points.
const PAD: f32 = 10.0;
/// How near a line the pointer picks it, in points.
const SLOP: f32 = 5.0;

/// From millimetres on the mat to the picture: `k` points per millimetre, the middle of `b`
/// in the middle of `inner`.
#[derive(Clone, Copy)]
struct Fit {
    k: f64,
    b: Bounds,
    inner: Rect,
}

impl Fit {
    fn new(b: Bounds, inner: Rect) -> Self {
        let across = |room: f32, mm: f64| if mm > 1e-9 { f64::from(room) / mm } else { f64::INFINITY };
        let k = across(inner.width(), b.w()).min(across(inner.height(), b.h()));
        Self { k: if k.is_finite() { k } else { 1.0 }, b, inner }
    }

    fn pos(&self, (x, y): geom::Point) -> Pos2 {
        let (cx, cy) = self.b.center();
        let c = self.inner.center();
        Pos2::new(c.x + ((x - cx) * self.k) as f32, c.y + ((y - cy) * self.k) as f32)
    }

    fn mm(&self, p: Pos2) -> geom::Point {
        let (cx, cy) = self.b.center();
        let c = self.inner.center();
        (cx + f64::from(p.x - c.x) / self.k, cy + f64::from(p.y - c.y) / self.k)
    }
}

/// The shape drawn as it would be on the mat, filling `rect`, kept from frame to frame until
/// the shape or the picture's size changes.
fn picture(ui: &Ui, s: &Shape, rect: Rect, fit: &Fit) -> Option<egui::TextureHandle> {
    let ppp = ui.ctx().pixels_per_point();
    let size = [(rect.width() * ppp).round().max(1.0) as usize, (rect.height() * ppp).round().max(1.0) as usize];
    let origin = fit.pos((0.0, 0.0)) - rect.min;
    let at = Placement { scale: fit.k * f64::from(ppp), origin: (f64::from(origin.x * ppp), f64::from(origin.y * ppp)) };
    let mut h = DefaultHasher::new();
    serde_json::to_string(s).unwrap_or_default().hash(&mut h);
    size.hash(&mut h);
    [at.scale.to_bits(), at.origin.0.to_bits(), at.origin.1.to_bits()].hash(&mut h);
    let key = h.finish();
    let id = egui::Id::new("design_contour_picture");
    if let Some((k, tex)) = ui.data(|d| d.get_temp::<(u64, egui::TextureHandle)>(id))
        && k == key
    {
        return Some(tex);
    }
    let mut pixmap = tiny_skia::Pixmap::new(size[0] as u32, size[1] as u32)?;
    render::draw_shape(&mut pixmap, s, &at, 1.5 * ppp);
    let image = egui::ColorImage::from_rgba_premultiplied(size, pixmap.data());
    let tex = ui.ctx().load_texture("design-contour", image, egui::TextureOptions::LINEAR);
    ui.data_mut(|d| d.insert_temp(id, (key, tex.clone())));
    Some(tex)
}

fn points(poly: &Poly, fit: &Fit) -> Vec<Pos2> {
    let mut pts: Vec<Pos2> = poly.pts.iter().map(|&p| fit.pos(p)).collect();
    if poly.closed
        && let Some(&first) = pts.first()
    {
        pts.push(first);
    }
    pts
}

/// The pieces of the selected shape's outline, to leave out or bring back, when one shape
/// with more than one piece is selected.
pub(super) fn section(ui: &mut Ui, doc: &mut Doc, design: &Design, sel: &[u64], now: f64, t: &Tokens) {
    let [id] = sel else { return };
    let Some(s) = design.get(*id) else { return };
    let m = s.matrix();
    let pieces: Vec<Vec<Poly>> = contour::pieces(&s.full_outline()).iter().map(|p| geom::flatten(&geom::transform(p, &m), TOLERANCE_MM)).collect();
    if pieces.len() < 2 {
        return;
    }
    let Some(b) = geom::union_all(pieces.iter().filter_map(|p| Bounds::of_polys(p))) else { return };
    let left_out = s.left_out.iter().filter(|i| **i < pieces.len()).count();
    let showing = pieces.len() - left_out;
    craft_ui::section(ui, "design_contour", "Contour", true, |ui| {
        note(ui, "Click a piece of the outline to leave it out, or to bring it back.", t);
        let w = ui.available_width();
        let h = (w * (b.h() / b.w().max(1e-9)) as f32).clamp(90.0, 180.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
        crate::app::access::canvas(&resp, || {
            format!(
                "The outline, in {}, {left_out} left out. Click a piece to leave it out or bring it back.",
                crate::app::plural(pieces.len(), "piece")
            )
        });
        let fit = Fit::new(b, rect.shrink(PAD));
        let painter = ui.painter_at(rect);
        painter.rect(rect, CornerRadius::same(radius::MD), t.field, Stroke::new(1.0, t.border), StrokeKind::Inside);
        if let Some(tex) = picture(ui, s, rect, &fit) {
            painter.image(tex.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), egui::Color32::WHITE);
        }
        // What's left out is still shown, dashed, so it can be clicked to bring it back.
        for (i, polys) in pieces.iter().enumerate() {
            if s.is_left_out(i) {
                for p in polys {
                    painter.extend(egui::Shape::dashed_line(&points(p, &fit), Stroke::new(1.0, t.text_muted), 4.0, 3.0));
                }
            }
        }
        let slop = f64::from(SLOP) / fit.k;
        let hovered = resp.hover_pos().and_then(|p| contour::pick(&pieces, fit.mm(p), slop));
        if let Some(i) = hovered
            && let Some(polys) = pieces.get(i)
        {
            for p in polys {
                painter.add(egui::Shape::line(points(p, &fit), Stroke::new(2.0, t.accent)));
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let can = |i: usize| s.is_left_out(i) || showing > 1;
        if resp.clicked()
            && let Some(i) = hovered
            && can(i)
        {
            let id = s.id;
            doc.edit_design("", now, |d| {
                d.toggle_piece(id, i);
            });
        }
        let tip = match hovered {
            Some(i) if s.is_left_out(i) => "Bring this piece back",
            Some(i) if can(i) => "Leave this piece out",
            Some(_) => "One piece is always kept",
            None => "",
        };
        if !tip.is_empty() {
            resp.on_hover_text_at_pointer(tip);
        }
        ui.horizontal(|ui| {
            let text = match left_out {
                0 => format!("{} pieces, all shown", pieces.len()),
                n => format!("{n} of {} pieces left out", pieces.len()),
            };
            note(ui, &text, t);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(left_out > 0, |ui| {
                    if craft_ui::button_with_icon(ui, Some("eye"), "Show all", Variant::Secondary)
                        .on_hover_text("Bring back every piece left out")
                        .clicked()
                    {
                        let id = s.id;
                        doc.edit_design("", now, |d| d.show_every_piece(&[id]));
                    }
                });
            });
        });
    });
}
