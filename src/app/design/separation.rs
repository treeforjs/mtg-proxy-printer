//! A picture's Layers of vinyl section: its colours flattened to a few, each traced into a
//! layer of its own, listed with how much of the picture each covers to leave out, merge or
//! put in another order, and shown on the mat in their colours before they're made. Once
//! they're made, selecting them offers to cut a colour to a mat with marks to line them up.

use egui::{Color32, Pos2, RichText, Sense, Stroke, StrokeKind, Ui, vec2};

use craft_ui::tokens::type_size;
use craft_ui::{Tip, Toast, Tokens, Variant};

use super::super::App;
use super::super::doc::Doc;
use super::Mapping;
use super::panel::{length, note, row};
use super::picture::{edit_picture, percent, selected_picture};
use crate::design::geom::{self, Poly};
use crate::design::picture::{Picture, Removal};
use crate::design::separation::{self, FEWEST, Layers, MOST, MOST_OVERLAP_MM, Separated, colour_name};
use crate::design::{Design, Kind, Shape, length_text};

/// The section and what it shows on the mat, kept with the open design.
#[derive(Default)]
pub struct LayersView {
    /// The section is open, so the layers are shown on the mat.
    pub(super) open: bool,
    preview: Option<Preview>,
    /// The layer the pointer is over in the list, picked out on the mat.
    hover: Option<usize>,
}

/// What making the selected picture into layers would make.
struct Preview {
    /// The picture, with its settings, and how much it's stretched, as they were made with.
    key: (u64, Picture, [u64; 2]),
    made: Separated,
    /// Each layer's outlines, flattened, in millimetres from the picture's middle.
    polys: Vec<Vec<Poly>>,
}

/// Make the layers for the preview, when the picture or its settings have changed since they
/// were last made. Returns whether they were.
fn refresh(doc: &mut Doc, id: u64, p: &Picture, (sx, sy): (f64, f64)) -> bool {
    let key = (id, p.clone(), [sx.to_bits(), sy.to_bits()]);
    if doc.view.layers.preview.as_ref().is_some_and(|pv| pv.key == key) {
        return false;
    }
    let made = separation::separate(p, (sx, sy));
    let polys = made.layers.iter().map(|l| geom::flatten(&l.d, 0.05)).collect();
    doc.view.layers.preview = Some(Preview { key, made, polys });
    true
}

/// How much of the picture `pixels` of `total` is.
fn share(pixels: usize, total: usize) -> String {
    let pct = 100.0 * pixels as f64 / total.max(1) as f64;
    if pct > 0.0 && pct < 1.0 { "under 1%".to_owned() } else { format!("{pct:.0}%") }
}

/// A square of colour, `size` across.
fn swatch(ui: &mut Ui, [r, g, b]: [u8; 3], size: f32, sense: Sense, t: &Tokens) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), sense);
    ui.painter().rect(rect, 3.0, Color32::from_rgb(r, g, b), Stroke::new(1.0, t.border), StrokeKind::Inside);
    resp
}

/// The layers as they stack, the top one first: each with its colour (and any merged into
/// it), how much of the picture it covers, and buttons to move it up or down, merge it into
/// another or leave it out. Returns the layer the pointer is over.
fn list(ui: &mut Ui, made: &Separated, ly: &mut Layers, t: &Tokens) -> Option<usize> {
    let n = made.layers.len();
    let colours: Vec<[u8; 3]> = made.layers.iter().map(|l| l.colour).collect();
    let swap = |ly: &mut Layers, a: usize, b: usize| {
        let mut order = colours.clone();
        order.swap(a, b);
        ly.order = order;
    };
    let mut hover = None;
    for (k, layer) in made.layers.iter().enumerate().rev() {
        let r = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            swatch(ui, layer.colour, 18.0, Sense::hover(), t);
            for &c in layer.found.iter().skip(1) {
                let tip = format!("{} is merged into this layer: click to give it a layer of its own", colour_name(c));
                let resp = swatch(ui, c, 12.0, Sense::click(), t);
                crate::app::access::button(&resp, &format!("Give {} a layer of its own", colour_name(c)));
                if resp.on_hover_text(tip).clicked() {
                    ly.merged.retain(|(from, _)| *from != c);
                }
            }
            ui.label(RichText::new(format!("{} {}", k + 1, colour_name(layer.colour))).size(type_size::BODY).color(t.text));
            ui.label(RichText::new(share(layer.pixels, made.total)).size(type_size::SMALL).color(t.text_muted))
                .on_hover_text("How much of the picture it covers");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(n > 1, |ui| {
                    let tip = Tip::new("Leave this colour out").detail("Its pixels go to the nearest colour kept");
                    if craft_ui::icon_button(ui, "x", &tip, false).clicked() {
                        ly.dropped.extend(layer.found.iter().copied());
                    }
                    let merge = craft_ui::icon_button(ui, "merge", &Tip::new("Merge into another layer"), false);
                    egui::Popup::menu(&merge).show(|ui| {
                        for (j, other) in made.layers.iter().enumerate().rev().filter(|(j, _)| *j != k) {
                            if ui.button(format!("Into layer {}, {}", j + 1, colour_name(other.colour))).clicked() {
                                ly.merged.push((layer.colour, other.colour));
                            }
                        }
                    });
                });
                ui.add_enabled_ui(k > 0, |ui| {
                    if craft_ui::icon_button(ui, "arrow-down", &Tip::new("Down a layer"), false).clicked() {
                        swap(ly, k, k - 1);
                    }
                });
                ui.add_enabled_ui(k + 1 < n, |ui| {
                    if craft_ui::icon_button(ui, "arrow-up", &Tip::new("Up a layer"), false).clicked() {
                        swap(ly, k, k + 1);
                    }
                });
            });
        });
        if ui.rect_contains_pointer(r.response.rect) {
            hover = Some(k);
        }
    }
    if !made.dropped.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new("Left out:").size(type_size::SMALL).color(t.text_muted));
            for f in &made.dropped {
                let tip = format!("{}, {} of the picture: click to bring it back", colour_name(f.colour), share(f.pixels, made.total));
                let resp = swatch(ui, f.colour, 14.0, Sense::click(), t);
                crate::app::access::button(&resp, &format!("Bring back {}", colour_name(f.colour)));
                if resp.on_hover_text(tip).clicked() {
                    ly.dropped.retain(|c| *c != f.colour);
                }
            }
        });
    }
    hover
}

/// The section's settings, the layers they make, and the button to make them.
#[allow(clippy::too_many_arguments)]
pub(super) fn section(ui: &mut Ui, doc: &mut Doc, design: &Design, s: &Shape, p: &Picture, now: f64, t: &Tokens, pending: &mut Vec<String>) {
    let (id, scale) = (s.id, (s.sx, s.sy));
    if refresh(doc, id, p, scale) {
        ui.ctx().request_repaint();
    }
    note(ui, "Flattens the picture to a few colours and traces each into a layer of its own, to cut from vinyl of that colour and stack.", t);
    if p.background.remove == Removal::Keep {
        note(ui, "Its background is kept, so it's a layer too. Take it out under Picture to leave it out.", t);
    }
    let mut ly = p.layers.clone();
    let mut tr = p.trace;
    row(ui, "Colours", t, |ui| {
        let mut n = ly.count();
        if ui.add(egui::Slider::new(&mut n, FEWEST..=MOST)).on_hover_text("How many colours the picture is flattened to: a layer each").changed() {
            ly = Layers { colours: n, dropped: Vec::new(), merged: Vec::new(), order: Vec::new(), ..ly.clone() };
        }
    });
    let hover = doc.view.layers.preview.as_ref().and_then(|pv| list(ui, &pv.made, &mut ly, t));
    doc.view.layers.hover = hover;
    if let Some(pv) = &doc.view.layers.preview {
        let order = if pv.made.ordered {
            "In the order you chose, layer 1 at the bottom."
        } else {
            "Layer 1, at the bottom, is the colour covering the most, and each layer up covers less."
        };
        note(ui, order, t);
        if !pv.made.dropped.is_empty() {
            note(ui, "The pixels of colours left out go to the nearest colour kept.", t);
        }
    }
    row(ui, "Layers", t, |ui| {
        let mut i = usize::from(!ly.stacked);
        if craft_ui::segmented(ui, &mut i, &["Stacked", "Side by side"]).changed() {
            ly.stacked = i == 0;
        }
    });
    if ly.stacked {
        if let Some(v) = row(ui, "Overlap", t, |ui| length(ui, ly.overlap, design.inches, 0.0)) {
            ly.overlap = v.min(MOST_OVERLAP_MM);
        }
        let reach = length_text(ly.overlap, design.inches);
        note(
            ui,
            &format!(
                "Each layer also goes under the pieces of the layers above that sit on it, {reach} past their edges, so no gaps show if a layer goes down a little off."
            ),
            t,
        );
    } else {
        note(ui, "Each colour only where it is, edge to edge, so nothing is under anything else and the layers have to go down exactly.", t);
    }
    row(ui, "Smallest", t, |ui| {
        let drag = egui::DragValue::new(&mut ly.smallest).range(0.0..=100.0).speed(0.1).max_decimals(1).suffix(" mm²");
        ui.add(drag).on_hover_text("Pieces smaller than this go to the colour round them: they're too small to weed");
    });
    row(ui, "Detail", t, |ui| percent(ui, &mut tr.detail, "More follows the picture more closely; the same as for tracing"));
    row(ui, "Smoothing", t, |ui| percent(ui, &mut tr.smoothing, "More rounds the outlines into smooth curves; the same as for tracing"));
    if ly != p.layers || tr != p.trace {
        let (layers, trace) = (ly.clone(), tr);
        edit_picture(doc, id, "design.layer_settings", now, |p| {
            p.layers = layers;
            p.trace = trace;
        });
    }
    if ly != Layers::default() && craft_ui::button(ui, "Back to the usual settings", Variant::Ghost).clicked() {
        edit_picture(doc, id, "", now, |p| p.layers = Layers::default());
    }
    let mut pic = p.clone();
    (pic.layers, pic.trace) = (ly, tr);
    if refresh(doc, id, &pic, scale) {
        ui.ctx().request_repaint();
    }
    let Some(pv) = &doc.view.layers.preview else { return };
    let made: Vec<_> = pv.made.layers.iter().filter(|l| !l.d.is_empty()).collect();
    let outlines: usize = made.iter().map(|l| l.outlines).sum();
    let pieces = if outlines == 1 { "1 outline".to_owned() } else { format!("{outlines} outlines") };
    let found = match made.len() {
        0 => "No layers with these settings.".to_owned(),
        1 => format!("1 layer of {pieces}, shown in its colour on the mat."),
        n => format!("{n} layers, {pieces} in all, shown in their colours on the mat."),
    };
    note(ui, &found, t);
    ui.add_enabled_ui(!made.is_empty(), |ui| {
        if craft_ui::button_with_icon(ui, Some("layers"), "Make the layers", Variant::Primary)
            .on_hover_text("A shape for each layer, in its colour, over the picture and grouped with it. The picture is hidden, so it doesn't print.")
            .clicked()
        {
            pending.push("design.picture_layers".into());
        }
    });
}

/// The hidden picture that the selected layers were made from: one grouped with them, with
/// shapes of two colours or more shown beside it.
fn made_from<'a>(design: &'a Design, sel: &[u64]) -> Option<&'a Shape> {
    let all = design.with_groups(sel);
    let pic = design.shapes.iter().find(|s| all.contains(&s.id) && s.hidden && matches!(s.kind, Kind::Image(_)))?;
    let mut colours: Vec<[u8; 3]> =
        design.shapes.iter().filter(|s| all.contains(&s.id) && !s.hidden && s.group == pic.group && s.op.cuts()).map(|s| s.colour).collect();
    colours.sort_unstable();
    colours.dedup();
    (colours.len() > 1).then_some(pic)
}

/// With layers made from a picture selected: an offer to cut each colour on a mat of its own,
/// with marks to line the layers up by, in one go.
pub(super) fn made_section(ui: &mut Ui, doc: &mut Doc, design: &Design, sel: &[u64], now: f64, t: &Tokens) {
    let Some(pic) = made_from(design, sel) else { return };
    craft_ui::section(ui, "design_picture_layers_made", "Layers of vinyl", true, |ui| {
        let word = crate::design::mats::word(design);
        if design.by_colour && design.layer_marks.on {
            note(ui, &format!("Each colour is cut on a {word} of its own, with marks to line up the layers: see the Cut step."), t);
        } else {
            note(ui, &format!("To cut each layer from vinyl of its colour, turn on A {word} for each colour and Marks to line up the layers."), t);
            if craft_ui::button_with_icon(ui, Some("scissors"), &format!("A {word} for each colour, with marks"), Variant::Secondary)
                .on_hover_text("Turns both on, for the Cut step")
                .clicked()
            {
                cut_by_colour(doc, now);
            }
        }
        if crate::design::print::prints(design) {
            super::super::inspector::warning(
                ui,
                &format!("Something shown in the design prints, so it's cut as it's laid out, not a colour to a {word}. Hide it to cut the layers."),
                t,
            );
        }
        note(ui, &format!("Made from {}, hidden in the group. Show it in the Layers list to make them again another way.", pic.name), t);
    });
}

/// Cut each colour on a mat of its own, with marks to line up the layers, as one step.
fn cut_by_colour(doc: &mut Doc, now: f64) {
    doc.edit_design("", now, |d| {
        d.by_colour = true;
        d.layer_marks.on = true;
    });
}

/// The layers about to be made, each in its colour, over the picture on the mat while the
/// section is open, with the picture faded so they stand out. The one the pointer is over in
/// the list stands out more.
pub(super) fn preview(painter: &egui::Painter, doc: &Doc, design: &Design, m: Mapping) {
    let lv = &doc.view.layers;
    let Some(pv) = lv.preview.as_ref().filter(|_| lv.open) else { return };
    let Some(s) = selected_picture(design, &doc.view.selection).filter(|s| s.id == pv.key.0 && !s.hidden) else { return };
    if let Some(frame) = s.polys().into_iter().next() {
        let pts: Vec<Pos2> = frame.pts.iter().map(|&q| m.pos(q)).collect();
        painter.add(egui::Shape::convex_polygon(pts, Color32::from_white_alpha(190), Stroke::NONE));
    }
    let at = s.matrix();
    for (k, (layer, polys)) in pv.made.layers.iter().zip(&pv.polys).enumerate() {
        let [r, g, b] = layer.colour;
        let picked = lv.hover.is_none_or(|h| h == k);
        let alpha = if picked { 255 } else { 60 };
        let width = if lv.hover == Some(k) { 3.5 } else { 2.0 };
        // A dark line under light colours and a light one under dark, so each shows on the
        // picture and the material.
        let light = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b) > 160.0;
        let under = if light { Color32::from_black_alpha(alpha / 2 + 30) } else { Color32::from_white_alpha(alpha / 4 * 3) };
        for p in polys {
            let pts: Vec<Pos2> = p.pts.iter().map(|&q| m.pos(at.apply(q))).collect();
            painter.add(egui::Shape::closed_line(pts.clone(), Stroke::new(width + 1.5, under)));
            painter.add(egui::Shape::closed_line(pts, Stroke::new(width, Color32::from_rgba_unmultiplied(r, g, b, alpha))));
        }
    }
}

impl App {
    /// Make the selected picture into layers of vinyl, as its section has them set.
    pub(in crate::app) fn picture_layers_selected(&mut self, now: f64) {
        let Some(d) = self.doc_mut() else { return };
        let Some(design) = d.design() else { return };
        let Some((id, name)) = selected_picture(design, &d.view.selection).map(|s| (s.id, s.name.clone())) else { return };
        let mut made = None;
        d.edit_design("", now, |design| made = design.picture_layers(id));
        let Some(layers) = made else {
            self.toasts.push(Toast::info("There's nothing to make into layers. Bring the picture's background back, or try more colours."));
            return;
        };
        if let Some(design) = d.design() {
            d.view.selection = design.with_groups(&layers);
        }
        let n = layers.len();
        self.toasts.push(Toast::undo(format!("Made {name} into {n} layers")));
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::App;
    use super::*;
    use crate::design::Kind;
    use crate::design::picture::tests::png;
    use egui::{Pos2, Rect, Vec2};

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
    fn a_picture_is_made_into_layers_in_one_step_to_undo() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["file.new_design"]);
        // A blue circle with a red dot in it, on white.
        let img = image::RgbaImage::from_fn(200, 200, |x, y| {
            let d = (f64::from(x) - 99.5).hypot(f64::from(y) - 99.5);
            image::Rgba(if d < 25.0 {
                [210, 40, 40, 255]
            } else if d < 80.0 {
                [30, 60, 160, 255]
            } else {
                [255, 255, 255, 255]
            })
        });
        let mut p = Picture::from_bytes(png(&img, Some(254.0))).unwrap();
        p.background.remove = Removal::Edges;
        let d = app.doc_mut().unwrap();
        let mut pic = 0;
        d.edit_design("", 0.0, |design| pic = design.add(crate::design::picture::shape(p, "Logo")));
        d.view.selection = vec![pic];
        assert!(app.command_enabled("design.picture_layers"));
        // The section shows the layers on the mat, and each is made only once for the same
        // settings.
        let Kind::Image(p) = design(&app).shapes[0].kind.clone() else { panic!("not a picture") };
        let d = app.doc_mut().unwrap();
        assert!(refresh(d, pic, &p, (1.0, 1.0)) && !refresh(d, pic, &p, (1.0, 1.0)));
        let colours: Vec<[u8; 3]> = d.view.layers.preview.as_ref().unwrap().made.layers.iter().map(|l| l.colour).collect();
        assert_eq!(colours, [[30, 60, 160], [210, 40, 40]], "two colours, the one covering most at the bottom");
        d.view.layers.open = true;
        frame(&ctx, &mut app, &mut time);
        let before = design(&app).clone();
        run(&ctx, &mut app, &mut time, &["design.picture_layers"]);
        let d = design(&app);
        assert_eq!(d.shapes.len(), 3);
        assert!(d.shapes[0].hidden && matches!(d.shapes[0].kind, Kind::Image(_)), "the picture is kept, hidden");
        assert_eq!(d.shapes[1].name, "Layer 1, blue");
        assert_eq!(d.shapes[2].name, "Layer 2, red");
        assert_eq!((d.shapes[1].colour, d.shapes[2].colour), ([30, 60, 160], [210, 40, 40]));
        assert!(app.toasts.items().iter().any(|t| t.message == "Made Logo into 2 layers"));
        // The layers are selected (the picture, hidden, can't be), and they offer to be cut a
        // colour to a mat.
        frame(&ctx, &mut app, &mut time);
        let sel = app.doc().unwrap().view.selection.clone();
        let d = design(&app);
        assert_eq!(sel, [d.shapes[1].id, d.shapes[2].id]);
        assert_eq!(made_from(d, &sel).map(|s| s.id), Some(pic));
        assert!(made_from(&before, &[pic]).is_none());
        // One undo step takes them all away and shows the picture again.
        run(&ctx, &mut app, &mut time, &["edit.undo"]);
        assert_eq!(*design(&app), before);
        run(&ctx, &mut app, &mut time, &["edit.redo"]);
        let made = design(&app).clone();
        assert_eq!(made.shapes.len(), 3);
        // Then, in one step, a mat for each colour with the marks to line up the layers.
        assert!(!crate::design::layering::on(&made));
        let d = app.doc_mut().unwrap();
        cut_by_colour(d, 1.0);
        assert!(crate::design::layering::on(d.design().unwrap()));
        assert_eq!(crate::design::mats::layout(d.design().unwrap()).len(), 2, "a mat for each layer");
        run(&ctx, &mut app, &mut time, &["edit.undo"]);
        assert_eq!(*design(&app), made);
    }
}
