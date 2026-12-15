//! Print then cut, in the app: which shapes print, the Print step's page with its
//! registration marks, printing it or saving it as a PDF, and the marks and the area that
//! can't be cut shown on the canvas.

use egui::{Align2, Color32, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use craft_ui::tokens::{space, type_size};
use craft_ui::{Tip, Toast, Tokens, Variant};

use super::super::App;
use super::super::commands::Mode;
use super::super::doc::Doc;
use super::super::jobs::{DialogPurpose, Msg};
use super::{MAT, MAT_BORDER_MM, MAT_EDGE, MATERIAL, Mapping, RULER};
use crate::design::bleed;
use crate::design::flatten;
use crate::design::mirror;
use crate::design::pattern::{self, Pattern, SIZES, Style};
use crate::design::print::{self, Page};
use crate::design::render::Placement;
use crate::design::sticker::{self, Sheet, Stickers};
use crate::design::{Design, Shape};
use crate::printing::{self, Quality};
use crate::project::Project;

const LABEL_W: f32 = 72.0;
/// The part of the page that can't be cut, and the space kept clear round the marks:
/// slate grey at a fifth, premultiplied.
const SHADE: Color32 = Color32::from_rgba_premultiplied(10, 12, 13, 0x38);
const DASH: Color32 = Color32::from_rgb(0x5C, 0x6B, 0x73);

fn row<R>(ui: &mut Ui, label: &str, t: &Tokens, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        let (r, resp) = ui.allocate_exact_size(vec2(LABEL_W, t.control_height()), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, label, craft_ui::fonts::regular(type_size::BODY), t.text_muted);
        crate::app::access::labelled_row(ui, &resp, label);
        add(ui)
    })
    .inner
}

fn note(ui: &mut Ui, text: &str, t: &Tokens) {
    ui.add(egui::Label::new(RichText::new(text).size(type_size::SMALL).color(t.text_muted)).wrap());
}

fn mm(v: &mut f64, range: std::ops::RangeInclusive<f64>, speed: f64) -> egui::DragValue<'_> {
    egui::DragValue::new(v).range(range).speed(speed).max_decimals(2).suffix(" mm")
}

fn screen_rect(m: Mapping, x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
    Rect::from_min_max(m.pos((x0, y0)), m.pos((x1, y1)))
}

/// The Print checkbox for the selected shapes that have an inside to print, and flattening
/// them into one.
pub(super) fn print_row(ui: &mut Ui, doc: &mut Doc, design: &Design, sel: &[u64], now: f64, t: &Tokens, pending: &mut Vec<String>) {
    let closed: Vec<u64> = sel.iter().copied().filter(|i| design.get(*i).is_some_and(Shape::is_closed)).collect();
    if closed.is_empty() {
        return;
    }
    let mut on = closed.iter().all(|i| design.get(*i).is_some_and(|s| s.print));
    row(ui, "Print", t, |ui| {
        let r = ui
            .checkbox(&mut on, "Print, then cut out")
            .on_hover_text("Print its fill on the printer, then cut its outline where it printed. The design gets a Print step.");
        if r.changed() {
            doc.edit_design("", now, |d| {
                for s in d.shapes.iter_mut().filter(|s| closed.contains(&s.id)) {
                    s.print = on;
                }
            });
        }
    });
    if on {
        pattern_rows(ui, doc, design, &closed, now, t, pending);
    }
    let flattened: usize = sel.iter().filter_map(|i| design.get(*i)).map(|s| s.parts.len()).sum();
    if flattened > 0 {
        let shapes = if flattened == 1 { "1 shape".to_owned() } else { format!("{flattened} shapes") };
        note(ui, &format!("Flattened from {shapes}: they print, and only the outline round them cuts."), t);
    }
    ui.horizontal(|ui| {
        ui.add_space(LABEL_W + ui.spacing().item_spacing.x);
        if craft_ui::button_with_icon(ui, Some("layers"), "Flatten", Variant::Secondary)
            .on_hover_text("Make the selection one piece: it prints as it is, and only the outline round it all is cut.")
            .clicked()
        {
            pending.push("design.flatten".into());
        }
        if flattened > 0 && craft_ui::button_with_icon(ui, Some("ungroup"), "Unflatten", Variant::Secondary).clicked() {
            pending.push("design.unflatten".into());
        }
    });
}

/// The pattern over the printed shapes' colour: none, one drawn in code, or a picture;
/// with its colour, size and angle.
fn pattern_rows(ui: &mut Ui, doc: &mut Doc, design: &Design, ids: &[u64], now: f64, t: &Tokens, pending: &mut Vec<String>) {
    let Some(first) = ids.first().and_then(|i| design.get(*i)) else { return };
    let current = first.pattern.clone();
    let set = |doc: &mut Doc, key: &'static str, f: &dyn Fn(&mut Option<Pattern>, [u8; 3])| {
        doc.edit_design(key, now, |d| {
            for s in d.shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
                f(&mut s.pattern, s.colour);
            }
        });
    };
    row(ui, "Fill", t, |ui| {
        let label = current.as_ref().map_or("Its colour", |p| p.style.label());
        egui::ComboBox::from_id_salt("design_pattern").selected_text(label).width(140.0).show_ui(ui, |ui| {
            if ui.selectable_label(current.is_none(), "Its colour").clicked() {
                set(doc, "", &|p, _| *p = None);
            }
            for style in Style::ALL {
                let chosen = current.as_ref().is_some_and(|p| p.style == style);
                if ui.selectable_label(chosen, style.label()).clicked() && !chosen {
                    if style == Style::Picture {
                        pending.push("design.pattern_picture".into());
                    } else {
                        set(doc, "", &|p, under| {
                            // A new style keeps the colour, size and angle already chosen.
                            let mut new = Pattern::new(style, under);
                            if let Some(old) = p.as_ref().filter(|o| o.style != Style::Picture) {
                                (new.colour, new.size, new.angle) = (old.colour, old.size, old.angle);
                            }
                            *p = Some(new);
                        });
                    }
                }
            }
        });
    });
    let Some(p) = current else { return };
    if p.style == Style::Picture {
        let name = p.picture.as_deref().and_then(|f| f.file_name()).map_or_else(String::new, |f| f.to_string_lossy().into_owned());
        row(ui, "Picture", t, |ui| {
            ui.add(egui::Label::new(RichText::new(name).size(type_size::SMALL)).truncate());
            if craft_ui::button(ui, "Choose…", Variant::Secondary).clicked() {
                pending.push("design.pattern_picture".into());
            }
        });
        if pattern::picture_missing(&p) {
            let file = p.picture.as_deref().map_or_else(String::new, |f| f.display().to_string());
            super::super::inspector::warning(
                ui,
                &format!("The picture can't be read from {file}, so the shape prints in its colour. Choose it again."),
                t,
            );
        }
    } else {
        let mut c = p.colour;
        row(ui, "Pattern", t, |ui| {
            if egui::color_picker::color_edit_button_srgb(ui, &mut c).changed() {
                set(doc, "design.pattern_colour", &|p, _| {
                    if let Some(p) = p {
                        p.colour = c;
                    }
                });
            }
            ui.label(RichText::new("over its colour").size(type_size::SMALL).color(t.text_muted));
        });
    }
    let (mut size, mut angle) = (p.size, p.angle);
    row(ui, "Repeat", t, |ui| {
        let a = ui.add(mm(&mut size, SIZES, 0.2)).on_hover_text("How far the pattern goes before it repeats").changed();
        let b =
            ui.add(egui::DragValue::new(&mut angle).range(-360.0..=360.0).speed(0.5).max_decimals(1).suffix("°")).on_hover_text("Turned").changed();
        if a || b {
            set(doc, "design.pattern_repeat", &|p, _| {
                if let Some(p) = p {
                    (p.size, p.angle) = (size, angle.rem_euclid(360.0));
                }
            });
        }
    });
}

/// Which page of a design to print: None for every one, or with `one`, only the page to cut
/// next, to replace a spoiled one.
pub(super) fn page_to_print(d: &Doc, design: &Design, one: bool) -> Result<Option<usize>, String> {
    if !one {
        return Ok(None);
    }
    super::pages::to_cut(d, design).map(Some).ok_or_else(|| "There's no page to print again: the design prints on one page.".to_owned())
}

/// A sticker sheet's settings: the border, what's cut and how hard, and filling the page.
fn sticker_settings(ui: &mut Ui, stickers: &mut Option<Stickers>, run: &mut Vec<&str>, t: &Tokens) {
    let mut on = stickers.is_some();
    if ui
        .checkbox(&mut on, "Make it a sticker sheet")
        .on_hover_text("Each printed shape gets a border, printed with it, and is kiss-cut round it: through the sticker, not its backing.")
        .changed()
    {
        *stickers = on.then(Stickers::default);
    }
    let Some(st) = stickers else {
        note(ui, "For sticker paper: each printed shape bordered and kiss-cut, so it peels off the sheet.", t);
        return;
    };
    row(ui, "Border", t, |ui| {
        ui.add(mm(&mut st.border, 0.0..=sticker::MAX_BORDER, 0.05))
            .on_hover_text("How far the border reaches past the shape. Nothing cuts on its edge.");
        egui::color_picker::color_edit_button_srgb(ui, &mut st.border_colour)
            .on_hover_text("The border's colour. White prints nothing on white paper.");
    });
    row(ui, "Cut", t, |ui| {
        egui::ComboBox::from_id_salt("design_sticker_cut").selected_text(st.sheet.label()).width(190.0).show_ui(ui, |ui| {
            for sheet in Sheet::ALL {
                ui.selectable_value(&mut st.sheet, sheet, sheet.label());
            }
        });
    });
    if st.sheet == Sheet::Around {
        row(ui, "Margin", t, |ui| ui.add(mm(&mut st.margin, 0.0..=30.0, 0.1))).on_hover_text("Room left round the stickers.");
    }
    if st.sheet != Sheet::Through {
        note(
            ui,
            "The kiss cut goes through the sticker, not its backing, with the Kiss cut settings in the Cut step: they're kept with the \
             material, and Test kiss cut tries them on a spare piece. Cutting right through uses the blade settings.",
            t,
        );
    }
    row(ui, "Copies", t, |ui| {
        ui.add(mm(&mut st.gap, 0.0..=20.0, 0.05)).on_hover_text("Room between copies, borders and all");
        if craft_ui::button_with_icon(ui, Some("layout-grid"), "Fill the page", Variant::Secondary)
            .on_hover_text("Copies of the selection in rows, filling the page inside the marks")
            .clicked()
        {
            run.push("design.fill_sheet");
        }
    });
}

/// The marks round the page, a dashed line round the area inside them, and the rest of the
/// page shaded: what's there can't be cut where it printed. On every page, when it prints on
/// several. Only for designs that print.
pub(super) fn overlay(painter: &egui::Painter, project: &Project, design: &Design, m: Mapping) {
    if !print::prints(design) {
        return;
    }
    let Ok(page) = print::page(design, &project.layout) else { return };
    let a = page.area();
    let (w, h) = (page.width, page.height);
    for m in super::pages::mappings(design, m) {
        for (x0, y0, x1, y1) in [(0.0, 0.0, w, a.y0), (0.0, a.y1, w, h), (0.0, a.y0, a.x0, a.y1), (a.x1, a.y0, w, a.y1)] {
            painter.rect_filled(screen_rect(m, x0, y0, x1, y1), 0.0, SHADE);
        }
        for z in page.clear_zones() {
            painter.rect_filled(screen_rect(m, z.x0, z.y0, z.x1, z.y1), 0.0, SHADE);
        }
        let corners = [(a.x0, a.y0), (a.x1, a.y0), (a.x1, a.y1), (a.x0, a.y1), (a.x0, a.y0)].map(|p| m.pos(p));
        painter.extend(egui::Shape::dashed_line(&corners, Stroke::new(1.0, DASH), 6.0, 4.0));
        for r in page.marks.rects() {
            painter.rect_filled(screen_rect(m, r.x, r.y, r.x2(), r.y2()), 0.0, Color32::BLACK);
        }
    }
    // Each sticker's border: where it's kiss-cut.
    if let Some(st) = sticker::active(design) {
        for s in print::printed(design) {
            for p in sticker::border(s, st.border) {
                let pts: Vec<egui::Pos2> = p.cut_points().iter().map(|&q| m.pos(q)).collect();
                painter.add(egui::Shape::line(pts, Stroke::new(1.0, DASH)));
            }
        }
    }
}

#[derive(Clone, PartialEq)]
struct PreviewKey {
    doc: u64,
    revision: u64,
    zoom: u32,
    pan: [u32; 2],
    size: [usize; 2],
}

/// The Print step's canvas: the page as it prints, on the mat, with the registration marks,
/// the outlines that will be cut, and the area that can't be cut shaded.
pub fn show(ui: &mut Ui, doc: &mut Doc, t: &Tokens) {
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, t.bg);
    let draw = Rect::from_min_max(full.min + vec2(RULER, RULER), full.max);
    let Some(design) = doc.project.design.clone() else { return };
    let (mat_w, mat_h) = design.mat_size();
    if doc.view.zoom <= 0.0 || doc.view.fit_next {
        let (fit_w, fit_h) = super::layout::extent(&design);
        super::fit(&mut doc.view, draw, fit_w, fit_h);
        doc.view.fit_next = false;
    }
    let resp = ui.interact(draw, ui.id().with(("design_print", doc.id)), Sense::click_and_drag());
    crate::app::access::canvas(&resp, || {
        let printed = print::printed(&design).count();
        format!("The {} as it prints, with {}.", crate::design::mats::word(&design), crate::app::plural(printed, "printed shape"))
    });
    super::zoom_and_scroll(ui, &mut doc.view, draw, &resp);
    let m = Mapping { origin: draw.min + doc.view.pan, zoom: doc.view.zoom };
    doc.view.origin = m.origin;

    let painter = ui.painter().with_clip_rect(draw);
    let n = crate::design::pages::count(&design);
    for pm in super::pages::mappings(&design, m) {
        let mat = Rect::from_min_max(pm.pos((0.0, 0.0)), pm.pos((mat_w, mat_h)));
        painter.rect(mat.expand(pm.len(MAT_BORDER_MM)), CornerRadius::same(6), MAT, Stroke::new(1.0, MAT_EDGE), StrokeKind::Inside);
        super::grid(&painter, &design, pm, mat);
        painter.rect_filled(screen_rect(pm, 0.0, 0.0, design.material.w.min(mat_w), design.material.h.min(mat_h)), 0.0, MATERIAL);
    }

    let page = print::page(&design, &doc.project.layout);
    if let Ok(page) = &page
        && let Some(tex) = preview_texture(ui, doc, draw, &design, page)
    {
        painter.image(tex.id(), draw, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
    // Where the blade goes, thin, over the print: each page's as it's cut.
    for (k, pm) in super::pages::mappings(&design, m).into_iter().enumerate() {
        let Some(on) = crate::design::pages::on_page(&design, k) else { continue };
        for piece in crate::design::cut::pieces(&sticker::as_cut(&on, &doc.project.layout)) {
            let pts: Vec<egui::Pos2> = piece.poly.cut_points().iter().map(|&q| pm.pos(q)).collect();
            painter.add(egui::Shape::line(pts, Stroke::new(1.0, t.accent)));
        }
    }
    overlay(&painter, &doc.project, &design, m);
    super::pages::badges(&painter, &design, m, None, t);
    super::rulers(ui, full, draw, m, &design, t);
    let hint = match &page {
        Ok(p) if n > 1 => format!(
            "The pages as they print, {} pages of {}: the cutter finds each page's black marks, then cuts along its blue lines.",
            crate::design::pages::filled(&design).len(),
            p.label()
        ),
        Ok(p) => format!("The page as it prints, {}: the cutter finds the black marks, then cuts along the blue lines.", p.label()),
        Err(e) => e.clone(),
    };
    painter.text(
        pos2(draw.center().x, draw.bottom() - space::XL),
        Align2::CENTER_BOTTOM,
        hint,
        craft_ui::fonts::regular(type_size::BODY),
        t.text_muted,
    );
}

/// What prints, as pixels for the canvas, drawn again only when the design or the view change.
fn preview_texture(ui: &Ui, doc: &Doc, draw: Rect, design: &Design, page: &Page) -> Option<egui::TextureHandle> {
    let ppp = ui.ctx().pixels_per_point();
    let size = [(draw.width() * ppp).round().max(1.0) as usize, (draw.height() * ppp).round().max(1.0) as usize];
    let key = PreviewKey {
        doc: doc.id,
        revision: doc.revision,
        zoom: (doc.view.zoom * ppp).to_bits(),
        pan: [doc.view.pan.x.to_bits(), doc.view.pan.y.to_bits()],
        size,
    };
    let id = egui::Id::new(("design_print_preview", doc.id));
    if let Some((k, tex)) = ui.ctx().data(|d| d.get_temp::<(PreviewKey, egui::TextureHandle)>(id))
        && k == key
    {
        return Some(tex);
    }
    let at = Placement { scale: f64::from(doc.view.zoom * ppp), origin: (f64::from(doc.view.pan.x * ppp), f64::from(doc.view.pan.y * ppp)) };
    let pixmap = print::render_pages(design, page, size[0] as u32, size[1] as u32, &at)?;
    let image = egui::ColorImage::from_rgba_premultiplied(size, pixmap.data());
    let tex = ui.ctx().load_texture("design_print", image, egui::TextureOptions::LINEAR);
    ui.ctx().data_mut(|d| d.insert_temp(id, (key, tex.clone())));
    Some(tex)
}

impl App {
    /// Whether the active project is a design with something to print.
    pub(in crate::app) fn design_prints(&self) -> bool {
        self.doc().and_then(Doc::design).is_some_and(print::prints)
    }

    /// A design's steps: made, printed when something in it prints, then cut.
    pub(in crate::app) fn design_steps(&self) -> Vec<Mode> {
        if self.design_prints() { vec![Mode::Cards, Mode::Print, Mode::Cut] } else { vec![Mode::Cards, Mode::Cut] }
    }

    /// Whether a print-then-cut command can run now; None for other commands.
    pub(in crate::app) fn print_command_enabled(&self, id: &str) -> Option<bool> {
        let design = self.doc().and_then(Doc::design);
        let sel = self.doc().map_or(&[][..], |d| d.view.selection.as_slice());
        Some(match id {
            "design.print" | "design.save_pdf" => design.is_some_and(print::prints) && !self.jobs.is_running("Printing"),
            "design.print_page" => {
                design.is_some_and(|d| print::prints(d) && crate::design::pages::count(d) > 1) && !self.jobs.is_running("Printing")
            }
            "design.toggle_print" => design.is_some_and(|d| sel.iter().any(|i| d.get(*i).is_some_and(Shape::is_closed))),
            "design.flatten" => design.is_some_and(|d| flatten::can_flatten(d, sel)),
            "design.pattern_picture" => design.is_some_and(|d| sel.iter().any(|i| d.get(*i).is_some_and(Shape::is_closed))),
            "design.fill_sheet" => {
                let layout = self.doc().map(|d| &d.project.layout);
                !sel.is_empty() && design.zip(layout).is_some_and(|(d, l)| print::page(d, l).is_ok())
            }
            "design.unflatten" => design.is_some_and(|d| flatten::can_unflatten(d, sel)),
            _ => return None,
        })
    }

    /// Run a print-then-cut command. False for other commands.
    pub(in crate::app) fn run_print_command(&mut self, ctx: &egui::Context, id: &str) -> bool {
        let now = ctx.input(|i| i.time);
        match id {
            "design.print" => self.print_design(ctx, false),
            "design.print_page" => self.print_design(ctx, true),
            "design.save_pdf" => {
                let Some(d) = self.doc().filter(|d| d.project.is_design()) else { return true };
                let (doc, name) = (d.id, format!("{}.pdf", d.title()));
                self.jobs.dialog(ctx, DialogPurpose::SavePdf { doc }, move || {
                    rfd::FileDialog::new()
                        .set_title("Save the design's page as PDF")
                        .set_file_name(name)
                        .add_filter("PDF", &["pdf"])
                        .save_file()
                        .into_iter()
                        .collect()
                });
            }
            "design.toggle_print" => {
                let Some(d) = self.doc_mut() else { return true };
                let sel = d.view.selection.clone();
                d.edit_design("", now, |design| {
                    let closed: Vec<u64> = sel.iter().copied().filter(|i| design.get(*i).is_some_and(Shape::is_closed)).collect();
                    let on = !closed.iter().all(|i| design.get(*i).is_some_and(|s| s.print));
                    for s in design.shapes.iter_mut().filter(|s| closed.contains(&s.id)) {
                        s.print = on;
                    }
                });
            }
            "design.flatten" => {
                let Some(d) = self.doc_mut() else { return true };
                let sel = d.view.selection.clone();
                let mut made = Err(String::new());
                d.edit_design("", now, |design| made = flatten::flatten(design, &sel));
                match made {
                    Ok(id) => d.view.selection = vec![id],
                    Err(e) => self.toasts.push(Toast::error(e)),
                }
            }
            "design.fill_sheet" => {
                let Some(d) = self.doc_mut() else { return true };
                let (sel, layout) = (d.view.selection.clone(), d.project.layout.clone());
                let mut made = Err(String::new());
                d.edit_design("", now, |design| {
                    let gap = design.stickers.as_ref().map_or(Stickers::default().gap, |s| s.gap);
                    made = sticker::fill(design, &layout, &sel, gap);
                });
                match made {
                    Ok(ids) => {
                        let n = ids.len();
                        d.view.selection = ids;
                        self.toasts.push(Toast::undo(format!("Filled the page: {n} in all")));
                    }
                    Err(e) => self.toasts.push(Toast::error(e)),
                }
            }
            "design.pattern_picture" => {
                let Some(d) = self.doc().filter(|d| d.project.is_design()) else { return true };
                let doc = d.id;
                self.jobs.dialog(ctx, DialogPurpose::PatternPicture { doc }, move || {
                    rfd::FileDialog::new()
                        .set_title("Choose a picture to repeat")
                        .add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"])
                        .pick_file()
                        .into_iter()
                        .collect()
                });
            }
            "design.unflatten" => {
                let Some(d) = self.doc_mut() else { return true };
                let sel = d.view.selection.clone();
                let mut parts = Vec::new();
                d.edit_design("", now, |design| parts = flatten::unflatten(design, &sel));
                let kept: Vec<u64> = sel.iter().copied().filter(|i| d.design().is_some_and(|design| design.get(*i).is_some())).collect();
                d.view.selection = kept.into_iter().chain(parts).collect();
            }
            _ => return false,
        }
        true
    }

    /// Fill the selected shapes with a picture, repeated, and print them.
    pub(in crate::app) fn set_pattern_picture(&mut self, doc: u64, file: std::path::PathBuf, now: f64) {
        if pattern::picture(&file).is_none() {
            return self.toasts.push(Toast::error(format!("Couldn't read {} as a picture.", super::super::file_name(&file))));
        }
        let Some(d) = self.doc_by_id(doc).filter(|d| d.project.is_design()) else { return };
        let sel = d.view.selection.clone();
        d.edit_design("", now, |design| {
            for s in design.shapes.iter_mut().filter(|s| sel.contains(&s.id) && s.is_closed()) {
                let mut p = s.pattern.clone().filter(|p| p.style == Style::Picture).unwrap_or_else(|| Pattern::new(Style::Picture, s.colour));
                p.picture = Some(file.clone());
                s.pattern = Some(p);
                s.print = true;
            }
        });
    }

    /// Send the design's page to the printer: every page, or with `one`, only the page to
    /// cut next, to replace a spoiled one.
    fn print_design(&mut self, ctx: &egui::Context, one: bool) {
        let Some(d) = self.doc().filter(|d| d.project.is_design()) else { return };
        let (project, title, print) = (d.project.clone(), d.title(), self.settings.print.clone());
        let Some(design) = project.design.clone() else { return };
        if let Err(e) = print::check(&design, &project.layout) {
            return self.toasts.push(Toast::error(e));
        }
        let only = match page_to_print(d, &design, one) {
            Ok(only) => only,
            Err(e) => return self.toasts.push(Toast::error(e)),
        };
        let pages = if only.is_some() { 1 } else { crate::design::pages::filled(&design).len() };
        let logged = match (only, pages) {
            (Some(k), _) => format!("page {} again", k + 1),
            (None, 1) => "the page".to_owned(),
            (None, n) => format!("{n} pages"),
        };
        // A sheet of the paper in the printer for each page.
        let takes = match print::page(&design, &project.layout) {
            Ok(page) => vec![crate::stock::Take::paper(&print.paper.name, u32::try_from(pages).unwrap_or(u32::MAX), page.paper.height)],
            Err(_) => Vec::new(),
        };
        let job = self.jobs.spawn(ctx, "Printing", false, move |r| {
            r.progress("Drawing the design", None);
            let bytes = print::pdf_of(&design, &project.layout, &title, only)?;
            let page = print::page(&design, &project.layout)?;
            let path = super::super::temp_pdf(&title, &bytes)?;
            r.progress("Sending to the printer", None);
            let job = printing::print_pdf(&path, &print, page.paper.cups_media, &title, 1).map_err(|e| e.to_string())?;
            let pages = crate::design::pages::filled(&design).len();
            let message = if let Some(k) = only {
                format!(
                    "Sent page {} of the design to the printer again (job {job}), and only that page. When the ink is dry, put it on the mat in its top-left corner: it's the page to cut next.",
                    k + 1
                )
            } else if pages > 1 {
                format!(
                    "Sent the design's {pages} pages to the printer (job {job}). When the ink is dry, put page 1 on the mat in its top-left corner, and cut the pages out one at a time."
                )
            } else {
                format!("Sent the design to the printer (job {job}). When the ink is dry, put the page on the mat in its top-left corner, and cut it out.")
            };
            r.send(Msg::Sent {
                message,
                next: Some(("Cut it out", "mode.cut")),
                color_test: false,
            });
            Ok(())
        });
        self.track(job, takes.clone(), &takes);
        self.log_print(job, &logged);
    }

    /// Save the design's page as a PDF, chosen in the save dialog.
    pub(in crate::app) fn save_design_pdf(&mut self, ctx: &egui::Context, doc: u64, path: std::path::PathBuf) {
        let Some(d) = self.docs.iter().find(|d| d.id == doc) else { return };
        let (project, title) = (d.project.clone(), d.title());
        let Some(design) = project.design.clone() else { return };
        let path = if path.extension().is_some() { path } else { path.with_extension("pdf") };
        self.jobs.spawn(ctx, "Saving PDF", false, move |r| {
            r.progress("Drawing the design", None);
            let bytes = print::pdf(&design, &project.layout, &title)?;
            std::fs::write(&path, bytes).map_err(|e| format!("Couldn't save {}: {e}", path.display()))?;
            r.send(Msg::Saved { message: format!("Saved {}. Print it at 100% (actual size), then cut it out.", super::super::file_name(&path)) });
            Ok(())
        });
    }

    /// The top bar's buttons in a design's Print step.
    pub(in crate::app) fn design_print_actions(&mut self, ui: &mut Ui) {
        let ready = self.command_enabled("design.print");
        ui.add_enabled_ui(ready, |ui| {
            if craft_ui::button_with_icon(ui, Some("printer"), "Print the design", Variant::Primary).clicked() {
                self.pending.push("design.print".into());
            }
            if craft_ui::button_with_icon(ui, Some("file-down"), "Save PDF", Variant::Secondary).clicked() {
                self.pending.push("design.save_pdf".into());
            }
        });
    }

    /// The Print step's inspector for a design: the page, how to print it, the registration
    /// marks and the printer.
    pub(in crate::app) fn design_print_panel(&mut self, ui: &mut Ui, t: &Tokens) {
        let now = ui.input(|i| i.time);
        craft_ui::panel_header(ui, "Print");
        let Some(doc) = self.docs.get(self.active) else { return };
        let Some(design) = doc.project.design.clone() else { return };
        let mut layout = doc.project.layout.clone();
        let printing = self.jobs.is_running("Printing");
        let mut run: Vec<&str> = Vec::new();
        let mut material: Option<(f64, f64)> = None;
        let mut mirrored = design.mirror_print;
        let mut bleed = design.bleed;
        let mut pages = None;
        let mut reprint = None;
        let paged = crate::design::pages::count(&design) > 1;
        craft_ui::section(ui, "design_print", if paged { "The pages" } else { "The page" }, true, |ui| {
            match print::check(&design, &layout) {
                Ok(page) => {
                    let n = print::printed(&design).count();
                    let shapes = if n == 1 { "1 printed shape".to_owned() } else { format!("{n} printed shapes") };
                    let filled = crate::design::pages::filled(&design).len();
                    let on = if paged { format!("{} of {}", print::page_count(filled), page.label()) } else { page.label() };
                    note(ui, &format!("{shapes} on {on}, with the cutter's registration marks round them."), t);
                }
                Err(e) => {
                    super::super::inspector::warning(ui, &e, t);
                    if print::page(&design, &layout).is_err() {
                        ui.horizontal(|ui| {
                            for (name, w, h) in crate::design::MATERIAL_SIZES.iter().filter(|(n, ..)| ["Letter", "A4"].contains(n)) {
                                if craft_ui::button(ui, &format!("Use {name}"), Variant::Secondary).clicked() {
                                    material = Some((*w, *h));
                                }
                            }
                        });
                    }
                }
            }
            if paged {
                note(
                    ui,
                    "Print them at 100%, every page in one go, on the paper in the printer. When the ink is dry, cut them out in the Cut step \
                     a page at a time, each on the mat in its top-left corner: the cutter finds its marks, then cuts each outline where it printed.",
                    t,
                );
            } else {
                note(
                    ui,
                    "Print it at 100%, on the paper in the printer. When the ink is dry, put the page on the mat in its top-left corner, \
                     and cut it out in the Cut step: the cutter finds the marks, then cuts each outline where it printed.",
                    t,
                );
            }
            pages = super::pages::rows(ui, &design, t);
            if let Some(k) = super::pages::reprint_row(ui, doc, &design, printing, &mut run, t) {
                reprint = Some(k);
            }
            ui.checkbox(&mut mirrored, "Mirror, for sublimation or transfer paper").on_hover_text(
                "Print it the other way round, to be pressed on face down. The marks stay where they are, and the cut follows the print.",
            );
            if mirrored {
                note(ui, "Printed mirrored across the page: it reads the right way round once it's pressed on.", t);
            }
            row(ui, "Bleed", t, |ui| ui.add(mm(&mut bleed, 0.0..=bleed::MAX_MM, 0.05))).on_hover_text(
                "How far each printed shape prints past the line it's cut along, so a cut a little off leaves no white edge. The cut stays where it is.",
            );
            if sticker::active(&design).is_some_and(|st| st.border > 0.0) && bleed > 0.0 {
                note(ui, "On a sticker sheet, each sticker's border prints past its kiss cut.", t);
            }
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!printing && print::prints(&design), |ui| {
                    if craft_ui::button_with_icon(ui, Some("printer"), "Print", Variant::Primary).clicked() {
                        run.push("design.print");
                    }
                    if craft_ui::icon_button(ui, "file-down", &Tip::new("Save the page as PDF"), false).clicked() {
                        run.push("design.save_pdf");
                    }
                });
            });
        });
        let mut stickers = design.stickers.clone();
        craft_ui::section(ui, "design_stickers", "Sticker sheet", true, |ui| sticker_settings(ui, &mut stickers, &mut run, t));
        craft_ui::section(ui, "design_marks", "Registration marks", false, |ui| {
            note(ui, "The cutter's sensor finds these marks to line its cuts up with the print. Keep the design inside the dashed line.", t);
            row(ui, "Inset", t, |ui| ui.add(mm(&mut layout.reg_inset_mm, 3.0..=30.0, 0.1))).on_hover_text("Distance from the paper edge.");
            row(ui, "Thickness", t, |ui| ui.add(mm(&mut layout.reg_thickness_mm, 0.3..=2.0, 0.01)));
            row(ui, "Arm length", t, |ui| {
                let mut auto = layout.reg_length_mm <= 0.0;
                if ui.checkbox(&mut auto, "Longest").changed() {
                    layout.reg_length_mm = if auto { 0.0 } else { crate::layout::REG_LENGTH_MAX_MM };
                }
                if !auto {
                    ui.add(mm(&mut layout.reg_length_mm, 5.0..=20.0, 0.1));
                }
            });
            row(ui, "Clear space", t, |ui| ui.add(mm(&mut layout.reg_clearance_mm, 0.0..=5.0, 0.05)))
                .on_hover_text("White space kept round each mark.");
            row(ui, "Printer margin", t, |ui| ui.add(mm(&mut layout.printer_margin_mm, 0.0..=10.0, 0.05)))
                .on_hover_text("The edge your printer can't print on.");
            if layout.reg_inset_mm < layout.printer_margin_mm {
                super::super::inspector::warning(ui, "The marks sit in the printer's margin, where it can't print. Move them in.", t);
            }
        });
        let mut changed = false;
        let print = &mut self.settings.print;
        let printer_before = print.printer.clone();
        craft_ui::section(ui, "design_printer", "Printer", true, |ui| {
            if let Some(Ok(p)) = &self.printers {
                row(ui, "Printer", t, |ui| {
                    let default = p.default.as_deref().map_or("System default".to_owned(), |d| format!("System default ({d})"));
                    let current = if print.printer.is_empty() { default.clone() } else { print.printer.clone() };
                    egui::ComboBox::from_id_salt("design_printer").selected_text(current).width(170.0).show_ui(ui, |ui| {
                        changed |= ui.selectable_value(&mut print.printer, String::new(), default).changed();
                        for n in &p.names {
                            changed |= ui.selectable_value(&mut print.printer, n.clone(), n).changed();
                        }
                    });
                });
            }
            let names = print.paper_names();
            let mut switch_to = None;
            row(ui, "Paper", t, |ui| {
                egui::ComboBox::from_id_salt("design_paper").selected_text(print.paper.name.as_str()).width(170.0).show_ui(ui, |ui| {
                    for n in &names {
                        if ui.selectable_label(*n == print.paper.name, n).clicked() && *n != print.paper.name {
                            switch_to = Some(n.clone());
                        }
                    }
                });
            });
            if let Some(n) = switch_to {
                changed |= print.switch_paper(&n);
            }
            row(ui, "Quality", t, |ui| {
                let mut i = Quality::ALL.iter().position(|q| *q == print.quality).unwrap_or(0);
                let labels: Vec<&str> = Quality::ALL.iter().map(|q| q.label()).collect();
                if craft_ui::segmented(ui, &mut i, &labels).changed() {
                    print.quality = Quality::ALL.get(i).copied().unwrap_or_default();
                    changed = true;
                }
            });
            note(ui, &format!("Prints on {}, as set for it in a card project's Print step.", print.paper.media_label()), t);
        });
        if changed {
            self.settings_touched(now);
        }
        if self.settings.print.printer != printer_before {
            self.pending.push("print.refresh_info".into());
        }
        if let Some(d) = self.docs.get_mut(self.active) {
            if layout != d.project.layout {
                d.edit_keyed("layout", now, |p| p.layout = layout);
            }
            if let Some((w, h)) = material {
                d.edit_design("", now, |d| (d.material.w, d.material.h) = (w, h));
            }
            if mirrored != design.mirror_print {
                d.edit_design("", now, |d| d.mirror_print = mirrored);
            }
            if bleed != design.bleed {
                d.edit_design("design.bleed", now, |d| d.bleed = bleed);
            }
            if let Some(n) = pages {
                d.edit_design("", now, |d| d.pages = n);
                d.view.fit_next = true;
            }
            if let Some(k) = reprint {
                d.view.pages.choose(k);
            }
            if stickers != design.stickers {
                d.edit_design("design.stickers", now, |d| d.stickers = stickers);
            }
        }
        self.pending.extend(run.into_iter().map(Into::into));
    }

    /// The Cut step's own settings for a design: what a sticker sheet's cuts are, and the
    /// Mirror switch: for iron-on, cut from the back. A design that prints is cut as it
    /// printed, so it follows the print's switch instead.
    pub(in crate::app) fn design_cut_options(&mut self, ui: &mut Ui, design: &Design, t: &Tokens) {
        let now = ui.input(|i| i.time);
        if let Some(st) = sticker::active(design) {
            let n = print::printed(design).count();
            let stickers = if n == 1 { "1 sticker".to_owned() } else { format!("{n} stickers") };
            let k = self.settings.cut.kiss;
            let kiss = format!(
                "Kiss-cuts {stickers} round their borders with the kiss cut settings below (force {}, speed {}, depth {})",
                k.force, k.speed, k.depth
            );
            let text = match st.sheet {
                Sheet::Kiss => format!("{kiss}, leaving the sheet whole."),
                Sheet::Around => format!("{kiss}, then finds the marks again and cuts the sheet out round them with the blade settings below."),
                Sheet::Through => format!("Cuts {stickers} right out round their borders, with the blade settings below."),
            };
            note(ui, &text, t);
        }
        let prints = print::prints(design);
        let mut on = mirror::cut_mirrored(design);
        let r = ui
            .add_enabled(!prints, egui::Checkbox::new(&mut on, "Mirror, for iron-on"))
            .on_hover_text("Cut it the other way round: iron-on is cut from the back, with its shiny side down on the mat.");
        if prints {
            let how = if on { "mirrored, as the print is" } else { "as the print is, not mirrored" };
            note(ui, &format!("Cut {how}: the switch is in the Print step."), t);
        } else if on {
            note(ui, "Cut mirrored across the material. Put the iron-on on the mat shiny side down.", t);
        } else if self.doc().is_some_and(|d| mirror::iron_on_reminder(design, &d.title())) {
            note(ui, "Cutting iron-on? Turn on Mirror: it's cut from the back, so without it the words come out backwards.", t);
        }
        if r.changed()
            && let Some(d) = self.doc_mut()
        {
            d.edit_design("", now, |d| d.mirror_cut = on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::Material;
    use egui::{Pos2, Vec2};

    fn frame(ctx: &egui::Context, app: &mut App, size: Vec2, time: &mut f64) {
        *time += 0.05;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(*time), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    }

    fn run(ctx: &egui::Context, app: &mut App, size: Vec2, time: &mut f64, commands: &[&str]) {
        for c in commands {
            app.pending.push((*c).into());
            frame(ctx, app, size, time);
        }
    }

    /// Draw frames until no job with this label is running.
    fn wait(ctx: &egui::Context, app: &mut App, size: Vec2, time: &mut f64, label: &str) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while app.jobs.is_running(label) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
            frame(ctx, app, size, time);
        }
        frame(ctx, app, size, time);
    }

    fn toasts(app: &App) -> Vec<String> {
        app.toasts.items().iter().map(|t| t.message.clone()).collect()
    }

    #[test]
    fn printed_shapes_add_a_print_step_and_cut_where_they_printed() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.dry_run = true;
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["design.add_heart", "design.add_circle"]);
        assert_eq!(app.modes(), vec![Mode::Cards, Mode::Cut], "nothing prints yet");
        assert!(!app.command_enabled("design.print"));
        if let Some(d) = app.doc_mut() {
            d.edit_design("", 0.0, |d| d.material = Material { w: 215.9, h: 279.4 });
        }
        // The circle was added last, so it's the one selected.
        run(&ctx, &mut app, size, &mut time, &["design.toggle_print"]);
        let design = app.doc().and_then(Doc::design).unwrap().clone();
        assert!(!design.shapes[0].print && design.shapes[1].print);
        assert_eq!(app.modes(), vec![Mode::Cards, Mode::Print, Mode::Cut]);
        assert!(app.command_enabled("design.print") && app.command_enabled("design.save_pdf"));
        run(&ctx, &mut app, size, &mut time, &["mode.print", "view.zoom_in"]);
        assert_eq!(app.mode, Mode::Print);
        // Saving the page as a PDF.
        let dir = std::env::temp_dir().join(format!("design-print-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let doc = app.doc().unwrap().id;
        app.save_design_pdf(&ctx, doc, dir.join("page"));
        wait(&ctx, &mut app, size, &mut time, "Saving PDF");
        let text = String::from_utf8_lossy(&std::fs::read(dir.join("page.pdf")).unwrap()).into_owned();
        assert!(text.contains("/Subtype /Image") && text.contains("/MediaBox [0 0 612 792]"), "{:?}", toasts(&app));
        let _ = std::fs::remove_dir_all(dir);
        // Cutting it: in a dry run, by its marks.
        run(&ctx, &mut app, size, &mut time, &["mode.cut", "cut.design"]);
        wait(&ctx, &mut app, size, &mut time, "Cutting");
        assert!(toasts(&app).iter().any(|m| m.starts_with("Design cut.")), "{:?}", toasts(&app));
        // Waiting after the marks, as a sheet of cards can, for a sticky note to come off.
        app.settings.pause_after_marks = true;
        run(&ctx, &mut app, size, &mut time, &["cut.design"]);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !app.waiting_after_marks() && std::time::Instant::now() < deadline {
            frame(&ctx, &mut app, size, &mut time);
        }
        assert!(app.command_enabled("cut.go_on") && app.cutting(), "it waits");
        run(&ctx, &mut app, size, &mut time, &["cut.go_on"]);
        wait(&ctx, &mut app, size, &mut time, "Cutting");
        assert!(toasts(&app).iter().any(|m| m.starts_with("Design cut.")), "{:?}", toasts(&app));
        app.settings.pause_after_marks = false;
        // On material that isn't printer paper it can't print, and says so.
        if let Some(d) = app.doc_mut() {
            d.edit_design("", 0.0, |d| d.material = Material::default());
        }
        run(&ctx, &mut app, size, &mut time, &["mode.print", "design.print"]);
        assert!(toasts(&app).iter().any(|m| m.contains("Letter, A4 or Legal")), "{:?}", toasts(&app));
        // With nothing printed, the Print step goes again.
        run(&ctx, &mut app, size, &mut time, &["edit.select_all", "design.toggle_print", "design.toggle_print"]);
        assert!(app.doc().and_then(Doc::design).unwrap().shapes.iter().all(|s| !s.print), "all on, then all off");
        frame(&ctx, &mut app, size, &mut time);
        assert_eq!(app.mode, Mode::Cards);
    }

    #[test]
    fn flattening_makes_one_printed_piece_and_unflattening_takes_it_apart() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["design.add_line"]);
        assert!(!app.command_enabled("design.flatten"), "a line alone has nothing to print");
        run(&ctx, &mut app, size, &mut time, &["design.add_heart", "design.add_star", "edit.select_all"]);
        assert!(app.command_enabled("design.flatten") && !app.command_enabled("design.unflatten"));
        run(&ctx, &mut app, size, &mut time, &["design.flatten"]);
        let design = app.doc().and_then(Doc::design).unwrap().clone();
        assert_eq!(design.shapes.len(), 1);
        let piece = &design.shapes[0];
        assert_eq!(piece.parts.len(), 3, "the line prints too");
        assert!(piece.print && app.doc().unwrap().view.selection == vec![piece.id]);
        assert_eq!(app.modes(), vec![Mode::Cards, Mode::Print, Mode::Cut], "it prints");
        assert!(app.command_enabled("design.unflatten"));
        // Drawn in every step.
        run(&ctx, &mut app, size, &mut time, &["mode.cut", "mode.cards", "design.unflatten"]);
        let design = app.doc().and_then(Doc::design).unwrap().clone();
        assert_eq!(design.shapes.len(), 3);
        assert_eq!(app.doc().unwrap().view.selection.len(), 3, "the shapes it was made of are selected");
        assert!(design.shapes.iter().all(|s| s.parts.is_empty() && !s.print));
        run(&ctx, &mut app, size, &mut time, &["edit.undo"]);
        assert_eq!(app.doc().and_then(Doc::design).unwrap().shapes.len(), 1, "undone, it's flattened again");
    }

    #[test]
    fn a_picture_chosen_fills_the_selection_and_prints_it() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["design.add_line", "design.add_heart", "edit.select_all"]);
        assert!(app.command_enabled("design.pattern_picture"));
        let dir = std::env::temp_dir().join(format!("design-pattern-app-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tile.png");
        image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 200, 0, 255])).save(&file).unwrap();
        let doc = app.doc().unwrap().id;
        app.set_pattern_picture(doc, dir.join("nothing.png"), time);
        assert!(toasts(&app).iter().any(|m| m.contains("nothing.png")), "{:?}", toasts(&app));
        app.set_pattern_picture(doc, file.clone(), time);
        let design = app.doc().and_then(Doc::design).unwrap().clone();
        assert!(design.shapes[0].pattern.is_none(), "a line has no inside to fill");
        let heart = &design.shapes[1];
        assert!(heart.print, "a pattern is for printing");
        assert_eq!(heart.pattern.as_ref().and_then(|p| p.picture.clone()), Some(file));
        // The inspector shows its rows, in every step.
        run(&ctx, &mut app, size, &mut time, &["mode.print", "mode.cut", "mode.cards"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn mirrored_designs_cut_and_print_the_other_way_round() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.dry_run = true;
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["design.add_text", "design.add_heart", "mode.cut"]);
        let design = app.doc().and_then(Doc::design).unwrap().clone();
        assert!(mirror::iron_on_reminder(&design, &app.doc().unwrap().title()), "words in it");
        if let Some(d) = app.doc_mut() {
            d.edit_design("", time, |d| d.mirror_cut = true);
        }
        run(&ctx, &mut app, size, &mut time, &["mode.cards", "mode.cut", "cut.design"]);
        wait(&ctx, &mut app, size, &mut time, "Cutting");
        assert!(toasts(&app).iter().any(|m| m.starts_with("Design cut.")), "{:?}", toasts(&app));
        // Printed, the print's switch decides, in both steps.
        if let Some(d) = app.doc_mut() {
            d.edit_design("", time, |d| {
                d.material = Material { w: 215.9, h: 279.4 };
                d.shapes.iter_mut().for_each(|s| s.print = true);
                d.mirror_print = true;
            });
        }
        run(&ctx, &mut app, size, &mut time, &["mode.print", "mode.cut"]);
        assert_eq!(app.mode, Mode::Cut);
        assert!(mirror::cut_mirrored(app.doc().and_then(Doc::design).unwrap()));
    }

    #[test]
    fn a_sticker_sheet_fills_the_page_and_is_cut_twice() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.dry_run = true;
        let (size, mut time) = (vec2(1280.0, 800.0), 0.0);
        run(&ctx, &mut app, size, &mut time, &["design.add_star"]);
        assert!(!app.command_enabled("design.fill_sheet"), "not on printer paper");
        if let Some(d) = app.doc_mut() {
            d.edit_design("", time, |d| {
                d.material = Material { w: 215.9, h: 279.4 };
                d.shapes.iter_mut().for_each(|s| s.print = true);
                d.stickers = Some(Stickers { sheet: Sheet::Around, ..Stickers::default() });
            });
        }
        assert!(app.command_enabled("design.fill_sheet"));
        run(&ctx, &mut app, size, &mut time, &["design.fill_sheet"]);
        let n = app.doc().and_then(Doc::design).unwrap().shapes.len();
        assert!(n >= 12, "{n} stars");
        assert_eq!(app.doc().unwrap().view.selection.len(), n, "all selected");
        assert!(toasts(&app).iter().any(|m| m == &format!("Filled the page: {n} in all")), "{:?}", toasts(&app));
        run(&ctx, &mut app, size, &mut time, &["mode.print", "view.fit", "mode.cut", "cut.design"]);
        wait(&ctx, &mut app, size, &mut time, "Cutting");
        assert!(toasts(&app).iter().any(|m| m.starts_with("Design cut.")), "{:?}", toasts(&app));
        run(&ctx, &mut app, size, &mut time, &["edit.undo"]);
        assert_eq!(app.doc().and_then(Doc::design).unwrap().shapes.len(), 1, "undone in one go");
    }

    #[test]
    fn the_print_step_draws_in_every_size() {
        for size in [vec2(1280.0, 800.0), vec2(0.0, 0.0), vec2(300.0, 200.0)] {
            let ctx = egui::Context::default();
            let mut app = App::new(&ctx, Vec::new());
            let mut time = 0.0;
            run(&ctx, &mut app, size, &mut time, &["design.add_star"]);
            if let Some(d) = app.doc_mut() {
                d.edit_design("", 0.0, |d| {
                    d.material = Material { w: 297.0, h: 210.0 };
                    d.shapes.iter_mut().for_each(|s| s.print = true);
                });
            }
            run(&ctx, &mut app, size, &mut time, &["mode.print", "view.fit", "mode.cards", "mode.cut"]);
            assert_eq!(app.mode, Mode::Cut);
        }
    }
}
