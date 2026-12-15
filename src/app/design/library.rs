//! The shape library, opened from the rail: a search, the categories, and a picture of every
//! shape to click and add. Also the settings a library figure keeps in the inspector.

use egui::{Id, Rect, Sense, TextureHandle, Ui, pos2, vec2};

use craft_ui::tokens::{radius, space, type_size};
use craft_ui::{PaletteItem, Tip, Tokens};

use super::super::App;
use super::super::commands::Mode;
use super::Commands;
use super::panel::row;
use crate::design::figure::Figure;
use crate::design::library::{self, Category, Entry, LIBRARY};
use crate::design::render::{self, Placement};

/// How wide the library is, and how big each shape's picture in it.
const WIDTH: f32 = 372.0;
const CELL: f32 = 52.0;
const THUMB: f32 = 38.0;

fn popup_id() -> Id {
    Id::new("design_library")
}

/// What's being looked for, kept while the library is shut.
#[derive(Clone, Default)]
struct Looking {
    search: String,
    category: Option<Category>,
}

/// The rail's shapes button, and the library it opens beside it.
pub(super) fn rail_button(ui: &mut Ui, t: &Tokens, commands: &mut Commands) {
    let button = craft_ui::icon_button(ui, "shapes", &Tip::new("Shapes"), false);
    let id = popup_id();
    let was_open = egui::Popup::is_id_open(ui.ctx(), id);
    let shown = egui::Popup::from_response(&button)
        .id(id)
        .open_memory(button.clicked().then_some(egui::SetOpenCommand::Toggle))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .align(egui::RectAlign::RIGHT_START)
        .gap(space::SM)
        .width(WIDTH)
        .show(|ui| shelves(ui, t, commands, !was_open));
    if let Some(r) = shown {
        crate::app::access::name(&r.response, "Shapes");
    }
}

fn shelves(ui: &mut Ui, t: &Tokens, commands: &mut Commands, opened: bool) {
    let state_id = Id::new("design_library_looking");
    let mut looking: Looking = ui.data_mut(|d| d.get_temp(state_id)).unwrap_or_default();
    ui.set_width(WIDTH);
    let search = ui.add(egui::TextEdit::singleline(&mut looking.search).hint_text("Search shapes").desired_width(f32::INFINITY));
    crate::app::access::name(&search, "Search shapes");
    if opened {
        search.request_focus();
    }
    ui.add_space(space::XS);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(space::XS, space::XS);
        if ui.selectable_label(looking.category.is_none(), "All").clicked() {
            looking.category = None;
        }
        for c in Category::ALL {
            if ui.selectable_label(looking.category == Some(c), c.label()).clicked() {
                looking.category = if looking.category == Some(c) { None } else { Some(c) };
            }
        }
    });
    ui.add_space(space::XS);
    let shown: Vec<(usize, &Entry)> =
        LIBRARY.iter().enumerate().filter(|(_, e)| looking.category.is_none_or(|c| e.category == c) && e.matches(&looking.search)).collect();
    let mut chosen = None;
    if shown.is_empty() {
        ui.label(egui::RichText::new("No shapes match.").color(t.text_muted));
    } else if search.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        // Enter adds the first that matches.
        chosen = shown.first().map(|(_, e)| *e);
    }
    let thumbs = thumbnails(ui.ctx());
    egui::ScrollArea::vertical().max_height(380.0).auto_shrink([false, true]).show(ui, |ui| {
        for c in Category::ALL {
            let here: Vec<&(usize, &Entry)> = shown.iter().filter(|(_, e)| e.category == c).collect();
            if here.is_empty() {
                continue;
            }
            if looking.category.is_none() {
                ui.label(egui::RichText::new(c.label()).size(type_size::SMALL).color(t.text_muted));
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                for &&(i, e) in &here {
                    if cell(ui, t, &thumbs, i, e).clicked() {
                        chosen = Some(e);
                    }
                }
            });
            ui.add_space(space::XS);
        }
    });
    ui.data_mut(|d| d.insert_temp(state_id, looking));
    if let Some(e) = chosen {
        commands.push(e.command());
        egui::Popup::close_id(ui.ctx(), popup_id());
    }
}

/// One shape to click: its picture, lit up under the pointer, its name in a tooltip.
fn cell(ui: &mut Ui, t: &Tokens, thumbs: &Thumbs, i: usize, e: &Entry) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(CELL, CELL), Sense::click());
    crate::app::access::button(&resp, &format!("Add {}", e.name));
    let hovered = resp.hovered() || resp.has_focus();
    if hovered {
        ui.painter().rect_filled(rect, radius::MD, t.hover);
    }
    let tint = if hovered { t.accent } else { t.text };
    let r = Rect::from_center_size(rect.center(), vec2(THUMB, THUMB));
    ui.painter().image(thumbs.tex.id(), r, thumbs.uv(i), tint);
    resp.on_hover_text(e.name)
}

/// Every library shape drawn once, white on clear, side by side in one texture, so a tint
/// colours them for the appearance in use.
#[derive(Clone)]
struct Thumbs {
    tex: TextureHandle,
    ppp: f32,
    cols: usize,
    rows: usize,
}

const THUMB_COLS: usize = 16;

impl Thumbs {
    fn uv(&self, i: usize) -> Rect {
        let (c, r) = ((i % self.cols) as f32, (i / self.cols) as f32);
        let (w, h) = (1.0 / self.cols as f32, 1.0 / self.rows.max(1) as f32);
        Rect::from_min_max(pos2(c * w, r * h), pos2((c + 1.0) * w, (r + 1.0) * h))
    }
}

fn thumbnails(ctx: &egui::Context) -> Thumbs {
    let id = Id::new("design_library_thumbs");
    let ppp = ctx.pixels_per_point();
    if let Some(t) = ctx.data(|d| d.get_temp::<Thumbs>(id)).filter(|t| t.ppp == ppp) {
        return t;
    }
    let px = (THUMB * ppp).round().max(8.0) as usize;
    let (cols, rows) = (THUMB_COLS, LIBRARY.len().div_ceil(THUMB_COLS));
    let mut image = egui::ColorImage::filled([cols * px, rows * px], egui::Color32::TRANSPARENT);
    if let Some(mut pixmap) = tiny_skia::Pixmap::new((cols * px) as u32, (rows * px) as u32) {
        for (i, e) in LIBRARY.iter().enumerate() {
            let mut s = e.shape((0.0, 0.0));
            s.colour = [255, 255, 255];
            let Some(b) = s.bounds() else { continue };
            let scale = (px as f64 - 2.0) / b.w().max(b.h()).max(1e-6);
            let (cx, cy) = (((i % cols) * px) as f64 + px as f64 / 2.0, ((i / cols) * px) as f64 + px as f64 / 2.0);
            let (mx, my) = b.center();
            render::draw_shape(&mut pixmap, &s, &Placement { scale, origin: (cx - mx * scale, cy - my * scale) }, 1.0);
        }
        image = egui::ColorImage::from_rgba_premultiplied([cols * px, rows * px], pixmap.data());
    }
    let tex = ctx.load_texture("design_library", image, egui::TextureOptions::LINEAR);
    let thumbs = Thumbs { tex, ppp, cols, rows };
    ctx.data_mut(|d| d.insert_temp(id, thumbs.clone()));
    thumbs
}

/// The settings a library figure keeps: its one measure, and how many, if it has a count.
/// Whether either changed.
pub(super) fn figure_settings(ui: &mut Ui, f: &mut Figure, t: &Tokens) -> bool {
    let m = f.form.measure();
    let mut pct = (f.amount * 100.0).clamp(m.min, m.max);
    let a = row(ui, m.label, t, |ui| ui.add(egui::DragValue::new(&mut pct).range(m.min..=m.max).speed(0.5).max_decimals(0).suffix("%")))
        .on_hover_text(m.tip)
        .changed();
    if a {
        f.amount = pct / 100.0;
    }
    let b = match f.form.count() {
        Some(c) => {
            f.number = f.number.clamp(c.min, c.max);
            row(ui, c.label, t, |ui| ui.add(egui::DragValue::new(&mut f.number).range(c.min..=c.max).speed(0.05))).changed()
        }
        None => false,
    };
    a || b
}

impl App {
    /// Open the library, or add a shape from it. Whether `id` was one of these.
    pub(in crate::app) fn run_library(&mut self, ctx: &egui::Context, id: &str) -> bool {
        let entry = library::find(id);
        if entry.is_none() && id != "design.shapes" {
            return false;
        }
        if !self.designing() {
            self.new_design();
        }
        self.home = false;
        self.mode = Mode::Cards;
        match entry {
            None => egui::Popup::open_id(ctx, popup_id()),
            Some(e) => {
                let now = ctx.input(|i| i.time);
                if let Some(d) = self.doc_mut() {
                    let mut added = 0;
                    d.edit_design("", now, |design| added = design.add(e.shape(design.middle())));
                    d.view.selection = vec![added];
                }
            }
        }
        true
    }

    /// Every library shape for the command palette, while a design is open.
    pub(in crate::app) fn library_items(&self) -> Vec<PaletteItem> {
        if !self.designing() {
            return Vec::new();
        }
        LIBRARY
            .iter()
            .map(|e| {
                PaletteItem::command(e.command(), e.name)
                    .detail(format!("Design › Shapes › {}", e.category.label()))
                    .keywords(format!("add shape {}", e.words))
                    .icon("shapes")
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::App;
    use super::*;
    use crate::design::{Design, Kind};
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
        app.doc().and_then(|d| d.design()).unwrap()
    }

    #[test]
    fn library_shapes_are_added_to_the_middle_and_stay_editable() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        // The library opens from the palette, starting a design if there isn't one.
        run(&ctx, &mut app, &mut time, &["design.shapes"]);
        assert!(app.designing());
        frame(&ctx, &mut app, &mut time);
        assert!(egui::Popup::is_id_open(&ctx, popup_id()), "the library is open");
        let bubble = LIBRARY.iter().find(|e| e.name == "Speech bubble").unwrap();
        assert!(app.command_enabled(&bubble.command()));
        assert!(app.library_items().iter().any(|i| i.label == "Speech bubble"));
        run(&ctx, &mut app, &mut time, &[&bubble.command()]);
        let s = design(&app).shapes.first().cloned().unwrap();
        assert_eq!(s.name, "Speech bubble");
        assert_eq!((s.x, s.y), design(&app).middle());
        assert_eq!(app.doc().unwrap().view.selection, vec![s.id]);
        // Its tail can still be made longer, and that undoes like anything else.
        let Kind::Figure(mut f) = s.kind.clone() else { panic!("not a figure: {:?}", s.kind) };
        f.amount = 0.5;
        app.doc_mut().unwrap().edit_design("design.kind", 1.0, |d| d.get_mut(s.id).unwrap().kind = Kind::Figure(f));
        frame(&ctx, &mut app, &mut time);
        assert!(matches!(&design(&app).shapes[0].kind, Kind::Figure(f) if f.amount == 0.5));
        run(&ctx, &mut app, &mut time, &["edit.undo", "edit.undo"]);
        assert!(design(&app).shapes.is_empty());
        // Every one draws, on the mat and in the library.
        let all: Vec<String> = LIBRARY.iter().map(Entry::command).collect();
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        run(&ctx, &mut app, &mut time, &all);
        assert_eq!(design(&app).shapes.len(), LIBRARY.len());
        run(&ctx, &mut app, &mut time, &["design.shapes", "edit.select_all", "mode.cut", "mode.cards"]);
        assert!(!app.run_library(&ctx, "design.add_shape.no_such_shape"));
    }
}
