//! "Draw it with the pen": the selected picture made into lines for the pen (hatching, dots,
//! one line or a spiral), shown on the mat as the pen would draw them while the section is
//! open, with about how long it takes, and made into a shape over the picture.

use std::sync::Arc;

use egui::{Color32, Id, Pos2, Stroke, Ui};

use craft_ui::{Toast, Tokens, Variant};

use super::super::App;
use super::super::doc::Doc;
use super::super::inspector::combo;
use super::Mapping;
use super::panel::{note, row};
use super::picture::{percent, selected_picture};
use crate::design::geom::{self, Poly};
use crate::design::pen_drawing::{self, INK, MAX_DOTS, MAX_LINE_POINTS, MAX_PEN_MM, MIN_PEN_MM, Settings, Style};
use crate::design::picture::Picture;
use crate::design::{Design, Kind};

const COMMAND: &str = "design.pen_drawing";

/// What the settings make of the selected picture, kept for the picture and settings it was
/// made with, and whether the section showing it is open.
#[derive(Clone)]
struct Preview {
    key: (u64, Picture, Settings),
    /// The lines, flattened, in millimetres from the picture's middle.
    polys: Arc<Vec<Poly>>,
    pieces: usize,
    length: f64,
    capped: bool,
    open: bool,
}

fn preview_id() -> Id {
    Id::new("design_pen_preview")
}

/// Where the settings are kept, between pictures and runs of the app.
fn settings_id() -> Id {
    Id::new("design_pen_settings")
}

fn settings(ctx: &egui::Context) -> Settings {
    ctx.data_mut(|d| d.get_persisted(settings_id())).unwrap_or_default()
}

fn get(ctx: &egui::Context) -> Option<Preview> {
    ctx.data(|d| d.get_temp::<Preview>(preview_id()))
}

fn set_open(ctx: &egui::Context, open: bool) {
    if let Some(mut p) = get(ctx).filter(|p| p.open != open) {
        p.open = open;
        ctx.data_mut(|d| d.insert_temp(preview_id(), p));
    }
}

/// "about 12 minutes".
fn duration(minutes: f64) -> String {
    if minutes < 1.5 {
        "about a minute".to_owned()
    } else if minutes < 90.0 {
        format!("about {minutes:.0} minutes")
    } else {
        format!("about {:.1} hours", minutes / 60.0)
    }
}

/// What the drawing is and how long the pen takes over it, at `speed` centimetres a second.
fn summary(p: &Preview, style: Style, speed: u32) -> String {
    let metres = p.length / 1000.0;
    let time = duration(crate::texture::minutes(p.length, p.pieces, speed, 1));
    let mut said = match (style, p.pieces) {
        (_, 0) => "Nothing dark enough to draw with these settings.".to_owned(),
        (Style::Stippling, n) => format!("{n} dots: {time} to draw, shown on the mat."),
        (Style::OneLine | Style::Spiral, _) => format!("One line {metres:.1} m long: {time} to draw, shown on the mat."),
        (Style::Hatching, n) => format!("{n} lines, {metres:.1} m in all: {time} to draw, shown on the mat."),
    };
    if p.capped {
        said.push_str(&match style {
            Style::Stippling => format!(" Fewer dots than the settings ask for, to keep to {MAX_DOTS}."),
            Style::OneLine => format!(" Fewer points than the settings ask for, to keep to {MAX_LINE_POINTS}."),
            _ => " Less detail than the settings ask for, to keep it from running away.".to_owned(),
        });
    }
    said
}

/// What the settings make of the picture, worked out again only when it or they change.
fn preview(ctx: &egui::Context, id: u64, p: &Picture, s: &Settings) -> Preview {
    if let Some(found) = get(ctx).filter(|f| f.key.0 == id && f.key.1 == *p && f.key.2 == *s) {
        return found;
    }
    let drawn = pen_drawing::draw(p, s);
    let found = Preview {
        key: (id, p.clone(), *s),
        polys: Arc::new(geom::flatten(&drawn.d, 0.05)),
        pieces: drawn.pieces,
        length: drawn.length,
        capped: drawn.capped,
        open: true,
    };
    ctx.data_mut(|d| d.insert_temp(preview_id(), found.clone()));
    found
}

/// The section, when one picture is selected: the settings, what they make, and the button
/// to make it. `speed` is the pen's, in centimetres a second.
pub(super) fn section(ui: &mut Ui, design: &Design, sel: &[u64], speed: u32, t: &Tokens, pending: &mut Vec<String>) {
    let Some(shape) = selected_picture(design, sel) else {
        set_open(ui.ctx(), false);
        return;
    };
    let Kind::Image(p) = &shape.kind else { return };
    let open = craft_ui::section(ui, "design_pen_drawing", "Draw it with the pen", false, |ui| {
        let mut s = settings(ui.ctx());
        let before = s;
        note(ui, "Lines for a pen to draw, over the picture and its size, more of them where it's darker.", t);
        row(ui, "Style", t, |ui| {
            combo(ui, "design_pen_style", s.style.label(), 150.0, |ui| {
                for style in Style::ALL {
                    ui.selectable_value(&mut s.style, style, style.label());
                }
            })
        });
        let about = match s.style {
            Style::Hatching => "Straight lines, in more directions and closer together where it's darker.",
            Style::Stippling => "Dots, closer together where it's darker. The pen goes round a small circle for each.",
            Style::OneLine => "One line through points placed like dots, closer where it's darker, drawn without lifting the pen.",
            Style::Spiral => "One line winding out from the middle, wiggling more where it's darker: a round drawing, as big as fits.",
        };
        note(ui, about, t);
        if s.style == Style::Hatching {
            row(ui, "Directions", t, |ui| {
                let mut i = usize::from(s.directions.clamp(1, 4)) - 1;
                if craft_ui::segmented(ui, &mut i, &["1", "2", "3", "4"]).on_hover_text("Lines across each other, added as it gets darker").changed()
                {
                    s.directions = u8::try_from(i + 1).unwrap_or(2);
                }
            });
        }
        row(ui, "Detail", t, |ui| {
            percent(ui, &mut s.detail, "More draws lines and dots closer together, following the picture more finely, and takes longer")
        });
        row(ui, "Pen width", t, |ui| {
            ui.add(egui::Slider::new(&mut s.pen, MIN_PEN_MM..=MAX_PEN_MM).suffix(" mm").max_decimals(2).logarithmic(true))
                .on_hover_text("The width of the line your pen draws: lines and dots are spaced to suit it")
        });
        row(ui, "How dark", t, |ui| percent(ui, &mut s.dark, "More draws the picture's middle tones darker, less lighter"));
        if s != before {
            ui.ctx().data_mut(|d| d.insert_persisted(settings_id(), s));
        }
        let found = preview(ui.ctx(), shape.id, p, &s);
        note(ui, &summary(&found, s.style, speed), t);
        ui.add_enabled_ui(found.pieces > 0, |ui| {
            if craft_ui::button_with_icon(ui, Some("signature"), "Make the pen drawing", Variant::Primary)
                .on_hover_text("A shape of pen lines over the picture, which is hidden so it isn't printed under them")
                .clicked()
            {
                pending.push(COMMAND.into());
            }
        });
    });
    set_open(ui.ctx(), open.is_some());
}

/// The drawing about to be made, over its picture on the mat, as the pen would draw it, while
/// the section is open.
pub(super) fn mat_preview(painter: &egui::Painter, doc: &Doc, design: &Design, m: Mapping) {
    let Some(found) = get(painter.ctx()).filter(|p| p.open) else { return };
    let Some(s) = selected_picture(design, &doc.view.selection).filter(|s| s.id == found.key.0) else { return };
    let at = s.matrix();
    // The picture faded, so the lines show as they'll look on white paper.
    if let Some(frame) = s.polys().into_iter().next() {
        let pts: Vec<Pos2> = frame.pts.iter().map(|&q| m.pos(q)).collect();
        painter.add(egui::Shape::convex_polygon(pts, Color32::from_white_alpha(225), Stroke::NONE));
    }
    let [r, g, b] = INK;
    let stroke = Stroke::new(m.len(found.key.2.pen).max(0.5), Color32::from_rgb(r, g, b));
    for p in found.polys.iter() {
        let pts: Vec<Pos2> = p.pts.iter().map(|&q| m.pos(at.apply(q))).collect();
        painter.add(if p.closed { egui::Shape::closed_line(pts, stroke) } else { egui::Shape::line(pts, stroke) });
    }
}

impl App {
    /// "Draw the picture with the pen" runs here. False for any other command.
    pub(in crate::app) fn run_pen_drawing(&mut self, ctx: &egui::Context, id: &str, now: f64) -> bool {
        if id != COMMAND {
            return false;
        }
        self.pen_drawing_selected(&settings(ctx), now);
        true
    }

    /// Draw the selected picture with the pen, as the settings say, and hide it.
    pub(in crate::app) fn pen_drawing_selected(&mut self, s: &Settings, now: f64) {
        let Some(d) = self.doc_mut() else { return };
        let Some(design) = d.design() else { return };
        let Some((id, name)) = selected_picture(design, &d.view.selection).map(|p| (p.id, p.name.clone())) else { return };
        let mut made = None;
        d.edit_design("", now, |design| made = design.pen_drawing(id, s));
        let Some(made) = made else {
            self.toasts.push(Toast::info("There's nothing dark enough to draw. Try more detail, or How dark higher."));
            return;
        };
        d.view.selection = vec![made];
        self.toasts.push(Toast::undo(format!("Drew {name} with the pen, and hid the picture")));
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::App;
    use super::*;
    use crate::design::picture::tests::png;
    use crate::design::{Op, Shape};
    use egui::{Rect, Vec2};

    fn frame(ctx: &egui::Context, app: &mut App, time: &mut f64) {
        *time += 0.05;
        let input =
            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 900.0))), time: Some(*time), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    }

    fn design(app: &App) -> &Design {
        app.doc().and_then(super::super::super::doc::Doc::design).unwrap()
    }

    /// A design with a picture of a dark circle 20 mm across on white, 30 mm square at
    /// (50, 50), selected.
    fn with_picture(ctx: &egui::Context, time: &mut f64) -> App {
        let mut app = App::new(ctx, Vec::new());
        app.pending.push("file.new_design".into());
        frame(ctx, &mut app, time);
        assert!(!app.command_enabled(COMMAND), "no picture selected");
        let img = image::RgbaImage::from_fn(60, 60, |x, y| {
            let d = (f64::from(x) - 29.5).hypot(f64::from(y) - 29.5);
            image::Rgba(if d < 20.0 { [20, 20, 20, 255] } else { [250, 250, 250, 255] })
        });
        let mut p = Picture::from_bytes(png(&img, None)).unwrap();
        (p.w, p.h) = (30.0, 30.0);
        let doc = app.doc_mut().unwrap();
        let mut id = 0;
        doc.edit_design("", 0.0, |d| id = d.add(Shape { x: 50.0, y: 50.0, ..crate::design::picture::shape(p, "Moon") }));
        doc.view.selection = vec![id];
        frame(ctx, &mut app, time);
        app
    }

    #[test]
    fn a_selected_picture_is_drawn_with_the_pen() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let mut app = with_picture(&ctx, &mut time);
        assert!(app.command_enabled(COMMAND));
        // Dots, as the section would set them.
        ctx.data_mut(|d| d.insert_persisted(settings_id(), Settings { style: Style::Stippling, ..Settings::default() }));
        app.pending.push(COMMAND.into());
        frame(&ctx, &mut app, &mut time);
        let d = design(&app);
        assert_eq!(d.shapes.len(), 2);
        let drawn = &d.shapes[1];
        assert!(d.shapes[0].hidden && drawn.op == Op::Draw && drawn.name == "Moon pen drawing");
        let b = drawn.bounds().unwrap();
        assert!((b.center().0 - 50.0).abs() < 1.0 && (b.w() - 20.0).abs() < 2.0, "the dark circle, 20 mm across: {b:?}");
        assert_eq!(app.doc().unwrap().view.selection, vec![drawn.id]);
        assert!(app.toasts.items().iter().any(|t| t.message == "Drew Moon with the pen, and hid the picture"));
        // Undone in one step.
        app.pending.push("edit.undo".into());
        frame(&ctx, &mut app, &mut time);
        assert!(design(&app).shapes.len() == 1 && !design(&app).shapes[0].hidden);
    }

    /// Opened as a screen reader opens it, every setting in the section says what it is.
    #[test]
    fn a_screen_reader_can_read_the_settings() {
        use egui::accesskit::{Action, ActionRequest, TreeId};
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut time = 0.0;
        let mut app = with_picture(&ctx, &mut time);
        let screen = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 900.0)));
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: screen, ..Default::default() }, |ui| app.draw(ui));
        out.textures_delta.clear();
        let tree = out.platform_output.accesskit_update.unwrap();
        let header = tree.nodes.iter().find(|(_, n)| n.label().is_some_and(|l| l == "Draw it with the pen")).map(|(id, _)| *id).unwrap();
        let click = ActionRequest { action: Action::Click, target_tree: TreeId::ROOT, target_node: header, data: None };
        let input = egui::RawInput { screen_rect: screen, events: vec![egui::Event::AccessKitActionRequest(click)], ..Default::default() };
        ctx.run_ui(input, |ui| app.draw(ui)).textures_delta.clear();
        let unnamed = crate::app::access::tests::unnamed_after(&ctx, &mut app, &[]);
        assert!(get(&ctx).is_some_and(|p| p.open), "the section opened");
        assert!(unnamed.is_empty(), "{unnamed:#?}");
    }

    #[test]
    fn the_summary_says_how_long_it_takes() {
        let p = |pieces, length, capped| Preview {
            key: (0, Picture::from_bytes(png(&image::RgbaImage::new(1, 1), None)).unwrap(), Settings::default()),
            polys: Arc::new(Vec::new()),
            pieces,
            length,
            capped,
            open: true,
        };
        // 60 m at 10 cm a second, and a moment for each of 400 lifts: 11 minutes.
        assert_eq!(summary(&p(400, 60_000.0, false), Style::Hatching, 10), "400 lines, 60.0 m in all: about 11 minutes to draw, shown on the mat.");
        assert_eq!(summary(&p(1, 300.0, false), Style::Spiral, 10), "One line 0.3 m long: about a minute to draw, shown on the mat.");
        assert!(summary(&p(20_000, 9000.0, true), Style::Stippling, 10).ends_with("to keep to 20000."));
        assert_eq!(summary(&p(0, 0.0, false), Style::OneLine, 10), "Nothing dark enough to draw with these settings.");
        assert_eq!(duration(200.0), "about 3.3 hours");
    }
}
