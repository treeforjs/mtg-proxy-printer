//! Importing a PDF, Illustrator or EPS file: read in the background (Ghostscript can take a
//! moment), a box to choose the page when there's more than one, showing what's on each, and
//! the page's shapes brought into the design at their true size, as one step to undo.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui::{Color32, Id, Pos2, Sense, Stroke, Ui, vec2};

use craft_ui::tokens::space;
use craft_ui::{Tip, Toast, Tokens, Variant};

use super::super::App;
use super::super::dialogs::{modal_frame, title};
use super::super::inspector::warning;
use super::super::jobs::Msg;
use super::panel::{note, row};
use crate::design::geom::{self, Poly};
use crate::design::import::{self, Imported};
use crate::design::pdf_import::{Page, Pdf};
use crate::design::{Kind, Shape};

/// The box, while it's open.
#[derive(Clone)]
struct Chooser {
    /// The design the page goes in.
    doc: u64,
    path: PathBuf,
    pdf: Arc<Mutex<Pdf>>,
    pages: usize,
    /// The page chosen, from 1.
    page: usize,
    /// The page shown, once it's been read.
    shown: Option<(usize, Arc<Shown>)>,
}

/// A page as the box shows it.
struct Shown {
    /// The page's size in millimetres, or why it can't be read.
    page: Result<(f64, f64), String>,
    /// Outlines, flattened, in their colours; pictures, as their outlines filled.
    lines: Vec<(Poly, Color32)>,
    pictures: Vec<Poly>,
    shapes: usize,
    images: usize,
    text: usize,
    notes: Vec<String>,
}

fn chooser_id() -> Id {
    Id::new("design_pdf_pages")
}

fn get(ctx: &egui::Context) -> Option<Chooser> {
    ctx.data(|d| d.get_temp::<Chooser>(chooser_id()))
}

fn put(ctx: &egui::Context, c: Chooser) {
    ctx.data_mut(|d| d.insert_temp(chooser_id(), c));
}

fn close(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<Chooser>(chooser_id()));
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |f| f.to_string_lossy().into_owned())
}

/// A shape's colour as it's drawn on the white page: white is shown grey, to be seen.
fn ink(s: &Shape) -> Color32 {
    let [r, g, b] = s.colour;
    if u16::from(r) + u16::from(g) + u16::from(b) > 690 { Color32::from_gray(170) } else { Color32::from_rgb(r, g, b) }
}

fn shown(page: Result<Page, String>) -> Shown {
    match page {
        Ok(p) => {
            let (mut lines, mut pictures) = (Vec::new(), Vec::new());
            for s in &p.shapes {
                let polys = geom::flatten(&s.world(), 0.25);
                if matches!(s.kind, Kind::Image(_)) {
                    pictures.extend(polys);
                } else {
                    lines.extend(polys.into_iter().map(|poly| (poly, ink(s))));
                }
            }
            let images = p.shapes.iter().filter(|s| matches!(s.kind, Kind::Image(_))).count();
            Shown { page: Ok(p.size), lines, pictures, shapes: p.shapes.len() - images, images, text: p.text, notes: p.notes }
        }
        Err(e) => Shown { page: Err(e), lines: Vec::new(), pictures: Vec::new(), shapes: 0, images: 0, text: 0, notes: Vec::new() },
    }
}

/// "12 shapes and 2 pictures" (or "nothing to bring in").
fn contents(shapes: usize, pictures: usize) -> String {
    let count = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
    match (shapes, pictures) {
        (0, 0) => "nothing to bring in".to_owned(),
        (s, 0) => count(s, "shape", "shapes"),
        (0, p) => count(p, "picture", "pictures"),
        (s, p) => format!("{} and {}", count(s, "shape", "shapes"), count(p, "picture", "pictures")),
    }
}

/// The page, as big as fits in `max`, white with its outlines and pictures on it.
fn draw_page(ui: &mut Ui, s: &Shown, size: (f64, f64), max: egui::Vec2, t: &Tokens) {
    let f = (max.x / size.0.max(1.0) as f32).min(max.y / size.1.max(1.0) as f32);
    let px = vec2(size.0 as f32 * f, size.1 as f32 * f);
    ui.vertical_centered(|ui| {
        let (r, _) = ui.allocate_exact_size(px, Sense::hover());
        let painter = ui.painter_at(r.expand(1.0));
        painter.rect_filled(r, 0.0, Color32::WHITE);
        painter.rect_stroke(r, 0.0, Stroke::new(1.0, t.border), egui::StrokeKind::Outside);
        let at = |(x, y): geom::Point| r.min + vec2(x as f32 * f, y as f32 * f);
        let pts = |p: &Poly| -> Vec<Pos2> { p.pts.iter().map(|&q| at(q)).collect() };
        for p in &s.pictures {
            let pts = pts(p);
            painter.add(egui::Shape::convex_polygon(pts, Color32::from_gray(225), Stroke::new(1.0, Color32::from_gray(160))));
        }
        for (p, c) in &s.lines {
            let line =
                if p.closed { egui::Shape::closed_line(pts(p), Stroke::new(1.0, *c)) } else { egui::Shape::line(pts(p), Stroke::new(1.0, *c)) };
            painter.add(line);
        }
    });
}

impl App {
    /// Bring in a drawing, picture or page of a PDF: a PDF, Illustrator or EPS file is read
    /// in the background, the others straight away.
    pub(in crate::app) fn import_file(&mut self, ctx: &egui::Context, doc: u64, path: &Path, now: f64) {
        if import::is_pdf(path) {
            self.import_pdf(ctx, doc, path.to_path_buf());
        } else {
            self.import_outlines(doc, path, now);
        }
    }

    /// Read a PDF, Illustrator or EPS file: a page of one comes straight in, and the box
    /// opens to choose among more.
    fn import_pdf(&mut self, ctx: &egui::Context, doc: u64, path: PathBuf) {
        let label = format!("Reading {}", file_name(&path));
        self.jobs.spawn(ctx, &label, false, move |r| {
            let mut pdf = Pdf::open(&path)?;
            if pdf.pages() == 1 {
                let imported = import::pdf_page(&mut pdf, 1, &path)?;
                r.send(Msg::PdfPage { doc, path, number: 1, pages: 1, imported: Box::new(imported) });
            } else {
                r.send(Msg::PdfPages { doc, path, pdf: Box::new(pdf) });
            }
            Ok(())
        });
    }

    /// A file of several pages read: the box opens to choose one.
    pub(in crate::app) fn pdf_pages_read(&mut self, ctx: &egui::Context, doc: u64, path: PathBuf, pdf: Pdf) {
        let pages = pdf.pages();
        put(ctx, Chooser { doc, path, pdf: Arc::new(Mutex::new(pdf)), pages, page: 1, shown: None });
    }

    /// A page read: its shapes go into the design.
    pub(in crate::app) fn pdf_page_read(&mut self, doc: u64, path: &Path, (number, pages): (usize, usize), imported: Imported, now: f64) {
        let file = file_name(path);
        let from = if pages > 1 { format!("page {number} of {file}") } else { file };
        self.add_imported(doc, imported, &from, now);
    }

    /// Read the page chosen, its text drawn into outlines if it has any, and bring it in.
    fn import_pdf_page(&mut self, ctx: &egui::Context, c: &Chooser) {
        let (doc, path, pdf, number, pages) = (c.doc, c.path.clone(), c.pdf.clone(), c.page, c.pages);
        let label = format!("Reading page {number} of {}", file_name(&path));
        self.jobs.spawn(ctx, &label, false, move |r| {
            let mut pdf = pdf.lock().map_err(|_| "The file couldn't be read again.".to_owned())?;
            let imported = import::pdf_page(&mut pdf, number, &path)?;
            r.send(Msg::PdfPage { doc, path, number, pages, imported: Box::new(imported) });
            Ok(())
        });
    }

    /// The box to choose a page, while it's open: the page shown with what's on it.
    pub(in crate::app) fn pdf_page_dialog(&mut self, ctx: &egui::Context, t: &Tokens) {
        let Some(mut c) = get(ctx) else { return };
        let Some(inches) = self.doc_by_id(c.doc).and_then(|d| d.design().map(|d| d.inches)) else {
            close(ctx);
            return;
        };
        if c.shown.as_ref().is_none_or(|(n, _)| *n != c.page) {
            let page = c.pdf.lock().map_err(|_| "The file couldn't be read again.".to_owned()).and_then(|p| p.preview(c.page));
            c.shown = Some((c.page, Arc::new(shown(page))));
        }
        let Some((_, s)) = c.shown.clone() else { return };
        let (mut import, mut cancel) = (false, false);
        let file = file_name(&c.path);
        let r = egui::Modal::new(Id::new("design-pdf-pages")).frame(modal_frame(t)).show(ctx, |ui| {
            ui.set_width(480.0);
            title(ui, "Choose a page", t);
            note(ui, &format!("{file} has {} pages. The one you choose comes in at its true size, where the page puts it.", c.pages), t);
            ui.add_space(space::SM);
            row(ui, "Page", t, |ui| {
                ui.add_enabled_ui(c.page > 1, |ui| {
                    if craft_ui::icon_button(ui, "chevron-left", &Tip::new("The page before"), false).clicked() {
                        c.page -= 1;
                    }
                });
                ui.add(egui::DragValue::new(&mut c.page).range(1..=c.pages));
                ui.label(format!("of {}", c.pages));
                ui.add_enabled_ui(c.page < c.pages, |ui| {
                    if craft_ui::icon_button(ui, "chevron-right", &Tip::new("The page after"), false).clicked() {
                        c.page += 1;
                    }
                });
            });
            ui.add_space(space::SM);
            match &s.page {
                Ok(size) => {
                    draw_page(ui, &s, *size, vec2(448.0, 340.0), t);
                    ui.add_space(space::XS);
                    // To a tenth of a millimetre: a page in points is rarely a whole number of them.
                    let tenth = |v: f64| crate::design::length_text((v * 10.0).round() / 10.0, inches);
                    let (w, h) = (tenth(size.0), tenth(size.1));
                    let mut said = format!("{w} × {h}: {}.", contents(s.shapes, s.images));
                    if s.text > 0 {
                        said.push_str(" Its text isn't outlined: Ghostscript outlines it as it comes in, if Ghostscript is installed.");
                    }
                    for n in &s.notes {
                        said.push(' ');
                        said.push_str(n);
                    }
                    note(ui, &said, t);
                }
                Err(e) => warning(ui, e, t),
            }
            ui.add_space(space::MD);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let something = s.page.is_ok() && (s.shapes > 0 || s.images > 0 || s.text > 0);
                ui.add_enabled_ui(something, |ui| {
                    import |= craft_ui::button(ui, &format!("Import page {}", c.page), Variant::Primary).clicked();
                });
                cancel |= craft_ui::button(ui, "Cancel", Variant::Secondary).clicked();
            });
        });
        if cancel || r.should_close() {
            close(ctx);
            return;
        }
        if import {
            close(ctx);
            return self.import_pdf_page(ctx, &c);
        }
        put(ctx, c);
    }

    /// Shapes from a file into the design, selected, as one step to undo, saying what was
    /// left out on the way.
    pub(in crate::app) fn add_imported(&mut self, doc: u64, imported: Imported, from: &str, now: f64) {
        let Some(d) = self.doc_by_id(doc).filter(|d| d.project.is_design()) else { return };
        let picture = imported.shapes.iter().all(|s| matches!(s.kind, Kind::Image(_)));
        let mut ids = Vec::new();
        d.edit_design("", now, |design| ids = design.import(imported.shapes, imported.keep_place));
        let n = ids.len();
        d.view.selection = ids;
        let what = if n == 1 { "1 shape".to_owned() } else { format!("{n} shapes") };
        self.toasts.push(Toast::undo(if picture { format!("Added {from}") } else { format!("Imported {what} from {from}") }));
        if !imported.notes.is_empty() {
            // A line each: a toast doesn't wrap.
            self.toasts.push(Toast::info(imported.notes.join("\n")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::App;
    use super::*;
    use crate::design::Design;
    use crate::design::geom::El;
    use crate::design::pdf_import::tests::pdf;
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

    #[test]
    fn a_page_is_chosen_and_comes_in_where_the_page_puts_it() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        app.pending.push("file.new_design".into());
        frame(&ctx, &mut app, &mut time);
        let doc = app.doc().unwrap().id;
        let a4 = [0.0, 0.0, 595.0, 842.0];
        let data = pdf(&[(a4, 0, b"0 0 10 10 re f", ""), (a4, 0, b"1 0 0 rg 72 698 72 72 re f 0 0 1 RG 200 600 m 300 600 l S", "")], &[]);
        let path = PathBuf::from("/home/player/stickers.pdf");
        app.pdf_pages_read(&ctx, doc, path.clone(), Pdf::from_bytes(&data, "stickers.pdf").unwrap());
        frame(&ctx, &mut app, &mut time);
        let c = get(&ctx).unwrap();
        assert_eq!((c.pages, c.page), (2, 1));
        assert_eq!(c.shown.as_ref().map(|(n, s)| (*n, s.shapes)), Some((1, 1)), "page 1 is shown");
        // Page 2 chosen: shown with its two shapes, the red one in red.
        put(&ctx, Chooser { page: 2, ..c });
        frame(&ctx, &mut app, &mut time);
        let c = get(&ctx).unwrap();
        let s = c.shown.clone().unwrap().1;
        assert_eq!(s.shapes, 2);
        assert_eq!(s.lines.first().map(|l| l.1), Some(Color32::from_rgb(255, 0, 0)));
        let unnamed = crate::app::access::tests::unnamed_after(&ctx, &mut app, &[]);
        assert!(unnamed.is_empty(), "a screen reader can read the box: {unnamed:#?}");
        // Read and brought in (as the background job does): where the page puts them.
        let imported = import::pdf_page(&mut c.pdf.lock().unwrap(), 2, &path).unwrap();
        close(&ctx);
        app.pdf_page_read(doc, &path, (2, 2), imported, 1.0);
        frame(&ctx, &mut app, &mut time);
        let d = design(&app);
        assert_eq!(d.shapes.len(), 2);
        let b = d.shapes[0].bounds().unwrap();
        assert!((b.x0 - 25.4).abs() < 0.01 && (b.y0 - 25.4).abs() < 0.01, "{b:?}");
        assert_eq!(app.doc().unwrap().view.selection.len(), 2);
        assert!(app.toasts.items().iter().any(|t| t.message == "Imported 2 shapes from page 2 of stickers.pdf"));
    }

    #[test]
    fn whats_left_out_is_said() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        app.pending.push("file.new_design".into());
        frame(&ctx, &mut app, &mut time);
        let doc = app.doc().unwrap().id;
        let imported = Imported {
            shapes: vec![Shape::from_path(&[El::Move((0.0, 0.0)), El::Line((10.0, 0.0)), El::Line((10.0, 10.0)), El::Close], "Shape")],
            keep_place: true,
            notes: vec!["Its text was left out: it isn't outlined.".into(), "A picture of a kind MagicCraft can't read was left out.".into()],
        };
        app.pdf_page_read(doc, Path::new("/home/player/tag.ai"), (1, 1), imported, 0.0);
        let said: Vec<&str> = app.toasts.items().iter().map(|t| t.message.as_str()).collect();
        assert!(
            said.contains(&"Imported 1 shape from tag.ai")
                && said.contains(&"Its text was left out: it isn't outlined.\nA picture of a kind MagicCraft can't read was left out."),
            "{said:?}"
        );
    }
}
