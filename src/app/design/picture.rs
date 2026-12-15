//! Pictures on the canvas: their settings in the inspector (the background taken out, and
//! tracing them into outlines or layers of vinyl, shown on the mat before they're made), and
//! how they look on the Cut step, where they're printed rather than cut.

use egui::{Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Ui, vec2};

use craft_ui::tokens::type_size;
use craft_ui::{Toast, Tokens, Variant};

use super::super::App;
use super::super::doc::Doc;
use super::Mapping;
use super::panel::{note, row};
use crate::design::geom::{self, Poly};
use crate::design::picture::{BLURRY_PPI, Background, Picture, Removal, Trace, TraceBy};
use crate::design::{Design, Kind, Shape};

/// The colour traced outlines are previewed in: the snapping guides' pink, which stands out
/// on most pictures.
const PREVIEW: Color32 = Color32::from_rgb(0xE0, 0x3E, 0x8C);

/// What tracing the selected picture would make, shown on the mat while the Trace section is
/// open. Kept for the picture and settings it was made with.
pub struct TracePreview {
    key: (u64, Picture),
    /// The outlines, flattened, in millimetres from the picture's middle.
    polys: Vec<Poly>,
    outlines: usize,
    holes: usize,
}

/// The one picture among the selected shapes, if there's exactly one.
pub fn selected_picture<'a>(design: &'a Design, sel: &[u64]) -> Option<&'a Shape> {
    let mut pictures = design.shapes.iter().filter(|s| sel.contains(&s.id) && matches!(s.kind, Kind::Image(_)));
    let first = pictures.next()?;
    pictures.next().is_none().then_some(first)
}

/// Change a picture, as an undo step (or one step for changes close together with `key`).
pub(super) fn edit_picture(doc: &mut Doc, id: u64, key: &'static str, now: f64, f: impl FnOnce(&mut Picture)) {
    doc.edit_design(key, now, |d| {
        if let Some(Shape { kind: Kind::Image(p), .. }) = d.get_mut(id) {
            f(p);
        }
    });
}

/// A percentage, 0–100, on a slider.
pub(super) fn percent(ui: &mut Ui, v: &mut f64, tip: &str) -> bool {
    ui.add(egui::Slider::new(v, 0.0..=100.0).suffix("%").max_decimals(0)).on_hover_text(tip).changed()
}

/// The picture's main colours to choose from, and the colour itself to fine-tune.
fn colour_choice(ui: &mut Ui, p: &Picture, colour: &mut [u8; 3], t: &Tokens) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for c in p.colours() {
            let (r, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::click());
            crate::app::access::choice(&resp, c == *colour, &format!("{} from the picture", crate::design::mats::colour_name(c)));
            let stroke = if c == *colour { Stroke::new(2.0, t.accent) } else { Stroke::new(1.0, t.border) };
            let [red, green, blue] = c;
            ui.painter().rect(r, 3.0, Color32::from_rgb(red, green, blue), stroke, StrokeKind::Inside);
            if resp.on_hover_text("Use this colour from the picture").clicked() {
                *colour = c;
                changed = true;
            }
        }
        changed |= egui::color_picker::color_edit_button_srgb(ui, colour).changed();
    });
    changed
}

/// The Picture, Trace and Layers of vinyl sections, when the selection has a picture in it.
pub(super) fn sections(ui: &mut Ui, doc: &mut Doc, design: &Design, sel: &[u64], now: f64, t: &Tokens, pending: &mut Vec<String>) {
    let Some(s) = selected_picture(design, sel) else {
        doc.view.trace_open = false;
        doc.view.layers.open = false;
        super::separation::made_section(ui, doc, design, sel, now, t);
        return;
    };
    let Kind::Image(p) = &s.kind else { return };
    picture_section(ui, doc, s.id, p, now, t, pending);
    let open = craft_ui::section(ui, "design_trace", "Trace a cut outline", false, |ui| trace_section(ui, doc, s.id, p, now, t, pending));
    doc.view.trace_open = open.is_some();
    let open = craft_ui::section(ui, "design_picture_layers", "Layers of vinyl, a colour each", false, |ui| {
        super::separation::section(ui, doc, design, s, p, now, t, pending)
    });
    doc.view.layers.open = open.is_some();
}

/// How sharp the picture is at its size, its background, and making a jigsaw of it.
fn picture_section(ui: &mut Ui, doc: &mut Doc, id: u64, p: &Picture, now: f64, t: &Tokens, pending: &mut Vec<String>) {
    craft_ui::section(ui, "design_picture", "Picture", true, |ui| {
        let ppi = p.ppi();
        note(ui, &format!("{} × {} pixels, {:.0} to the inch at this size. It prints rather than cuts.", p.px[0], p.px[1], ppi), t);
        if ppi < BLURRY_PPI {
            super::super::inspector::warning(
                ui,
                &format!("Under {BLURRY_PPI:.0} pixels to the inch, it may print blurry. Make it smaller to sharpen it."),
                t,
            );
        }
        let mut bg = p.background;
        row(ui, "Background", t, |ui| {
            let modes = [Removal::Keep, Removal::Edges, Removal::Colour];
            let mut i = modes.iter().position(|m| *m == bg.remove).unwrap_or(0);
            if craft_ui::segmented(ui, &mut i, &["Keep", "Edges", "Colour"]).changed() {
                bg.remove = modes.get(i).copied().unwrap_or_default();
                // Taking out a colour starts from the one round the edges.
                if bg.remove == Removal::Colour
                    && let Some(c) = p.edge_colour()
                {
                    bg.colour = c;
                }
            }
        });
        match bg.remove {
            Removal::Keep => {}
            Removal::Edges => note(ui, "Takes out the colour round the picture's edges, as far in as it reaches.", t),
            Removal::Colour => {
                note(ui, "Takes out one colour, wherever it is.", t);
                row(ui, "Colour", t, |ui| colour_choice(ui, p, &mut bg.colour, t));
            }
        }
        if bg.remove != Removal::Keep {
            row(ui, "Tolerance", t, |ui| percent(ui, &mut bg.tolerance, "How far a colour can be from the background's and still go"));
        }
        if bg != p.background {
            edit_picture(doc, id, "design.background", now, |p| p.background = bg);
        }
        if bg != Background::default()
            && craft_ui::button(ui, "Bring the background back", Variant::Ghost).on_hover_text("The picture itself is kept as it was").clicked()
        {
            edit_picture(doc, id, "", now, |p| p.background = Background::default());
        }
        if craft_ui::button_with_icon(ui, Some("puzzle"), "Make a jigsaw…", Variant::Secondary)
            .on_hover_text("Pieces to cut over the picture, under Templates: it prints, then they're cut where it printed")
            .clicked()
        {
            pending.push("design.jigsaw".into());
        }
    });
}

/// How the picture is traced, what that makes, and the button to make it.
fn trace_section(ui: &mut Ui, doc: &mut Doc, id: u64, p: &Picture, now: f64, t: &Tokens, pending: &mut Vec<String>) {
    let mut tr = p.trace;
    row(ui, "Round", t, |ui| {
        let ways = [TraceBy::Lightness, TraceBy::Colour, TraceBy::Shape];
        let mut i = ways.iter().position(|w| *w == tr.by).unwrap_or(0);
        // Short, to fit beside the row's name: what each does is on hover.
        let tip = "Dark: round the parts darker than a lightness. A colour: round the parts of one colour. Its shape: round all of it once the background is out";
        if craft_ui::segmented(ui, &mut i, &["Dark", "A colour", "Its shape"]).on_hover_text(tip).changed() {
            tr.by = ways.get(i).copied().unwrap_or_default();
            if tr.by == TraceBy::Colour
                && let Some(c) = p.colours().into_iter().find(|c| Some(*c) != p.edge_colour())
            {
                tr.colour = c;
            }
        }
    });
    match tr.by {
        TraceBy::Lightness => {
            row(ui, "Darker than", t, |ui| percent(ui, &mut tr.threshold, "Parts darker than this are traced round"));
        }
        TraceBy::Colour => {
            row(ui, "Colour", t, |ui| colour_choice(ui, p, &mut tr.colour, t));
            row(ui, "Tolerance", t, |ui| percent(ui, &mut tr.tolerance, "How far a colour can be from this one and still be traced"));
        }
        TraceBy::Shape => note(ui, "Traces round everything left once the background is taken out.", t),
    }
    row(ui, "Detail", t, |ui| percent(ui, &mut tr.detail, "More follows the picture more closely and keeps smaller specks"));
    row(ui, "Smoothing", t, |ui| percent(ui, &mut tr.smoothing, "More rounds the outline into smooth curves, keeping only its sharpest corners"));
    ui.checkbox(&mut tr.outer, "Outer edge only").on_hover_text("No holes, and nothing inside them");
    if tr != p.trace {
        edit_picture(doc, id, "design.trace_settings", now, |p| p.trace = tr);
    }
    if tr != Trace::default() && craft_ui::button(ui, "Back to the usual settings", Variant::Ghost).clicked() {
        edit_picture(doc, id, "", now, |p| p.trace = Trace::default());
    }
    let mut pic = p.clone();
    pic.trace = tr;
    if preview(doc, id, &pic) {
        ui.ctx().request_repaint();
    }
    let Some(preview) = &doc.view.trace else { return };
    let found = match (preview.outlines, preview.holes) {
        (0, _) => "Nothing to trace with these settings.".to_owned(),
        (1, _) => "1 outline, shown in pink on the mat.".to_owned(),
        (n, 0) => format!("{n} outlines, shown in pink on the mat."),
        (n, 1) => format!("{n} outlines, 1 of them a hole, shown in pink on the mat."),
        (n, h) => format!("{n} outlines, {h} of them holes, shown in pink on the mat."),
    };
    note(ui, &found, t);
    ui.add_enabled_ui(preview.outlines > 0, |ui| {
        if craft_ui::button_with_icon(ui, Some("spline"), "Make the cut outline", Variant::Primary)
            .on_hover_text("A shape of the outline, behind the picture and grouped with it, to print the picture and cut round it")
            .clicked()
        {
            pending.push("design.trace".into());
        }
    });
}

/// Trace the picture for the preview, when it or its settings have changed since it was last
/// traced. Returns whether it was.
fn preview(doc: &mut Doc, id: u64, p: &Picture) -> bool {
    if doc.view.trace.as_ref().is_some_and(|tp| tp.key.0 == id && tp.key.1 == *p) {
        return false;
    }
    let traced = p.traced();
    doc.view.trace =
        Some(TracePreview { key: (id, p.clone()), polys: geom::flatten(&traced.d, 0.05), outlines: traced.outlines, holes: traced.holes });
    true
}

/// The trace about to be made, over the picture on the mat, while the Trace section is open.
pub(super) fn trace_preview(painter: &egui::Painter, doc: &Doc, design: &Design, m: Mapping) {
    let Some(preview) = doc.view.trace.as_ref().filter(|_| doc.view.trace_open) else { return };
    let Some(s) = selected_picture(design, &doc.view.selection).filter(|s| s.id == preview.key.0) else { return };
    let at = s.matrix();
    for p in &preview.polys {
        let pts: Vec<Pos2> = p.pts.iter().map(|&q| m.pos(at.apply(q))).collect();
        // A light line under the pink, so it shows on dark pictures too.
        painter.add(egui::Shape::closed_line(pts.clone(), Stroke::new(3.0, Color32::from_white_alpha(200))));
        painter.add(egui::Shape::closed_line(pts, Stroke::new(1.5, PREVIEW)));
    }
}

/// On the Cut step, each picture is marked as printed, not cut: a dashed box round it, and a
/// label when there's room.
pub(super) fn cut_step_marks(painter: &egui::Painter, design: &Design, m: Mapping, t: &Tokens) {
    for s in design.shapes.iter().filter(|s| !s.hidden && matches!(s.kind, Kind::Image(_))) {
        let Some(poly) = s.polys().into_iter().next() else { continue };
        let mut pts: Vec<Pos2> = poly.pts.iter().map(|&q| m.pos(q)).collect();
        if let Some(&first) = pts.first() {
            pts.push(first);
        }
        painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.0, t.text_muted), 5.0, 4.0));
        let Some(b) = s.bounds() else { continue };
        let r = Rect::from_min_max(m.pos((b.x0, b.y0)), m.pos((b.x1, b.y1)));
        let font = craft_ui::fonts::regular(type_size::CAPTION);
        let galley = painter.layout_no_wrap("Printed, not cut".into(), font, t.text_muted);
        if r.width() < galley.size().x + 16.0 || r.height() < galley.size().y + 12.0 {
            continue;
        }
        let chip = Rect::from_min_size(r.left_top() + vec2(4.0, 4.0), galley.size() + vec2(10.0, 4.0));
        painter.rect(chip, CornerRadius::same(6), t.surface_raised, Stroke::new(1.0, t.border), StrokeKind::Inside);
        painter.galley(chip.center() - galley.size() / 2.0, galley, t.text_muted);
    }
}

impl App {
    /// Trace the selected picture into a cut outline, as the Trace section has it set.
    pub(in crate::app) fn trace_selected(&mut self, now: f64) {
        let Some(d) = self.doc_mut() else { return };
        let Some(design) = d.design() else { return };
        let Some(pic) = selected_picture(design, &d.view.selection).map(|s| (s.id, s.name.clone())) else { return };
        let mut made = None;
        d.edit_design("", now, |design| made = design.trace_picture(pic.0));
        let Some(outline) = made else {
            self.toasts.push(Toast::info("There's nothing to trace with these settings. Try another lightness, colour or detail."));
            return;
        };
        if let Some(design) = d.design() {
            d.view.selection = design.with_groups(&[outline]);
        }
        self.toasts.push(Toast::undo(format!("Traced a cut outline round {}", pic.1)));
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::App;
    use super::*;
    use crate::design::picture::tests::png;
    use egui::{Pos2, Vec2};

    fn frame(ctx: &egui::Context, app: &mut App, time: &mut f64) {
        *time += 0.05;
        let input =
            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))), time: Some(*time), ..Default::default() };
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
    fn a_picture_comes_in_has_its_background_taken_out_and_is_traced() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["file.new_design"]);
        let dir = std::env::temp_dir().join(format!("design-picture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("badge.png");
        let img = image::RgbaImage::from_fn(200, 200, |x, y| {
            let d = (f64::from(x) - 99.5).hypot(f64::from(y) - 99.5);
            image::Rgba(if d < 60.0 { [30, 60, 160, 255] } else { [255, 255, 255, 255] })
        });
        std::fs::write(&file, png(&img, Some(254.0))).unwrap();
        let doc = app.doc().unwrap().id;
        app.import_outlines(doc, &file, 0.0);
        frame(&ctx, &mut app, &mut time);
        let s = design(&app).shapes[0].clone();
        assert!(matches!(s.kind, Kind::Image(_)) && s.name == "badge", "{s:?}");
        assert_eq!(app.doc().unwrap().view.selection, vec![s.id]);
        assert!(app.toasts.items().iter().any(|t| t.message == "Added badge.png"));
        // 200 pixels at 254 to the inch: 20 mm, in the middle of the material.
        assert!((s.size().0 - 20.0).abs() < 1e-6 && (s.x - design(&app).material.w / 2.0).abs() < 1e-6);
        assert!(app.command_enabled("design.trace"));
        // Take the background out from the edges, then put it back with undo.
        if let Some(d) = app.doc_mut() {
            edit_picture(d, s.id, "", 0.0, |p| p.background.remove = Removal::Edges);
        }
        frame(&ctx, &mut app, &mut time);
        let Kind::Image(p) = &design(&app).shapes[0].kind else { panic!("not a picture") };
        assert_eq!(p.background.remove, Removal::Edges);
        run(&ctx, &mut app, &mut time, &["edit.undo"]);
        let Kind::Image(p) = &design(&app).shapes[0].kind else { panic!("not a picture") };
        assert_eq!(p.background.remove, Removal::Keep);
        // With the Trace section open, the trace is previewed on the mat.
        let Kind::Image(p) = design(&app).shapes[0].kind.clone() else { panic!("not a picture") };
        let d = app.doc_mut().unwrap();
        assert!(preview(d, s.id, &p) && !preview(d, s.id, &p), "traced once for the same settings");
        assert_eq!(d.view.trace.as_ref().map(|p| (p.outlines, p.holes)), Some((1, 0)));
        d.view.trace_open = true;
        frame(&ctx, &mut app, &mut time);
        run(&ctx, &mut app, &mut time, &["design.trace"]);
        let d = design(&app);
        assert_eq!(d.shapes.len(), 2);
        assert!(matches!(d.shapes[0].kind, Kind::Path { .. }) && d.shapes[0].name == "badge outline");
        let b = d.shapes[0].bounds().unwrap();
        assert!((b.w() - 12.0).abs() < 0.1, "a 120-pixel circle is 12 mm across: {b:?}");
        assert_eq!(app.doc().unwrap().view.selection.len(), 2, "the picture and its outline, grouped");
        // Both still show the picture's sections; the Cut step marks the picture as printed.
        run(&ctx, &mut app, &mut time, &["mode.cut", "mode.cards", "edit.undo"]);
        assert_eq!(design(&app).shapes.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_one_picture_at_a_time_is_traced() {
        let mut d = Design::default();
        let img = image::RgbaImage::from_pixel(10, 10, image::Rgba([0, 0, 0, 255]));
        let p = Picture::from_bytes(png(&img, None)).unwrap();
        let a = d.add(crate::design::picture::shape(p.clone(), "A"));
        let b = d.add(crate::design::picture::shape(p, "B"));
        let c = d.add(Shape::new(crate::design::Basic::Star.kind(), (0.0, 0.0)));
        assert_eq!(selected_picture(&d, &[a, c]).map(|s| s.id), Some(a));
        assert!(selected_picture(&d, &[a, b]).is_none() && selected_picture(&d, &[c]).is_none());
    }
}
