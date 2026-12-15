//! A design printed over several pages, in the app: each page's mat along the canvas with its
//! number; the pages in the inspector, to add one, take an empty one away, or move the
//! selection onto another; and the Cut step, which cuts a page at a time and ticks each off.

use std::sync::Arc;

use egui::{Align2, Color32, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use craft_ui::tokens::{space, type_size};
use craft_ui::{Tip, Toast, Tokens, Variant};

use super::super::App;
use super::super::doc::Doc;
use super::Mapping;
use super::panel::{note, row};
use crate::cutter::Stage;
use crate::design::cut::Piece;
use crate::design::geom::{Point, Poly};
use crate::design::{Design, pages, print, sticker};

/// The badge colour of a page that isn't the one to cut next: content, the same in every
/// appearance.
const BADGE: Color32 = Color32::from_rgb(0x5C, 0x6B, 0x73);

/// The pages of the Cut step: kept with the open design, not saved.
#[derive(Default)]
pub struct PagesView {
    /// The page to cut next, from 0: the first with something on it, when this has nothing.
    current: usize,
    /// The pages cut, with their shapes as they were cut: one changed since is to cut again.
    cut: Vec<(usize, Design)>,
}

impl PagesView {
    /// Make page `k` the one to cut next.
    pub(super) fn choose(&mut self, k: usize) {
        self.current = k;
    }
}

/// A page sent to the cutter: which, of how many, and its shapes as they're cut.
#[derive(Debug)]
pub struct PageCut {
    pub page: usize,
    pub of: usize,
    pub design: Design,
}

/// Millimetres on page `k` to points on screen, the first page's being `m`.
pub(super) fn mapping(design: &Design, m: Mapping, k: usize) -> Mapping {
    Mapping { origin: m.origin + vec2(m.len(pages::offset(design, k)), 0.0), zoom: m.zoom }
}

/// Every page and how to draw on it.
pub(super) fn mappings(design: &Design, m: Mapping) -> Vec<Mapping> {
    (0..pages::count(design)).map(|k| mapping(design, m, k)).collect()
}

/// Each page's number on its mat, at the top, when there are several; the one to cut next
/// stands out.
pub(super) fn badges(painter: &egui::Painter, design: &Design, m: Mapping, current: Option<usize>, t: &Tokens) {
    if pages::count(design) < 2 {
        return;
    }
    for (k, pm) in mappings(design, m).into_iter().enumerate() {
        // White on the grey, and the accent's own text colour on the accent (black in high contrast).
        let (fill, ink) = if current == Some(k) { (t.accent, t.text_on_accent) } else { (BADGE, Color32::WHITE) };
        let galley = painter.layout_no_wrap(format!("Page {}", k + 1), craft_ui::fonts::regular(type_size::CAPTION), ink);
        // In the middle of the mat's top edge, where there are no marks.
        let at = pm.pos((design.material.w / 2.0, 0.0)) - vec2(0.0, pm.len(super::MAT_BORDER_MM) / 2.0);
        let badge = Rect::from_center_size(at, galley.size() + vec2(10.0, 4.0));
        painter.rect_filled(badge, CornerRadius::same(7), fill);
        painter.galley(badge.center() - galley.size() / 2.0, galley, ink);
    }
}

/// The page to cut next: the one chosen, or else the first with something on it.
fn current(doc: &Doc, design: &Design) -> Option<usize> {
    let filled = pages::filled(design);
    if filled.contains(&doc.view.pages.current) { Some(doc.view.pages.current) } else { filled.first().copied() }
}

/// The page to cut next, when the design has several; None when it has one.
pub(super) fn to_cut(doc: &Doc, design: &Design) -> Option<usize> {
    if pages::count(design) > 1 { current(doc, design) } else { None }
}

/// What the Cut step shows being cut on the page to cut next, where it is along the canvas,
/// and where the blade starts.
pub(super) fn cut_preview(ui: &Ui, doc: &Doc, design: &Design) -> (Arc<Vec<Piece>>, Point) {
    let Some(k) = current(doc, design) else { return (Arc::default(), (0.0, 0.0)) };
    let dx = pages::offset(design, k);
    let key = (doc.revision, k, doc.project.layout.clone());
    let pieces = super::memo(ui, ("page_cut_preview", doc.id), key, || {
        let Some(on) = pages::on_page(design, k) else { return Vec::new() };
        crate::design::cut::plan(&sticker::as_cut(&on, &doc.project.layout))
            .into_iter()
            .map(|p| Piece { poly: Poly { pts: p.poly.pts.iter().map(|&(x, y)| (x + dx, y)).collect(), ..p.poly }, ..p })
            .collect()
    });
    (pieces, (dx, 0.0))
}

/// How many pages a design that prints has, and adding one or taking an empty last one
/// away. Returns the new count when it changes.
pub(super) fn rows(ui: &mut Ui, design: &Design, t: &Tokens) -> Option<usize> {
    if !print::prints(design) || design.tiling.on {
        return None;
    }
    let n = pages::count(design);
    let mut to = None;
    row(ui, "Pages", t, |ui| {
        ui.label(RichText::new(n.to_string()).size(type_size::BODY));
        // Short, to fit beside the count: what they do is on hover.
        if craft_ui::button(ui, "Add one", Variant::Secondary)
            .on_hover_text("Another page beside the last, for more than fits on one: every page prints in one go")
            .clicked()
        {
            to = Some(n + 1);
        }
        if pages::can_remove_last(design)
            && craft_ui::button(ui, "Take one away", Variant::Ghost).on_hover_text("The last page, as it has nothing on it").clicked()
        {
            to = Some(n - 1);
        }
    });
    if n > 1 {
        note(
            ui,
            "Each page is a sheet on a mat of its own, side by side. Drag a piece onto another page, or choose its page with it selected. \
             Every page prints in one go, each with its own marks, and they're cut a page at a time.",
            t,
        );
    }
    to
}

/// In the Print step, a page to print again, when one came out spoiled: the page to cut
/// next, which choosing one here changes too. Returns the page chosen, when it changes.
pub(super) fn reprint_row(ui: &mut Ui, doc: &Doc, design: &Design, printing: bool, run: &mut Vec<&str>, t: &Tokens) -> Option<usize> {
    if !print::prints(design) || pages::count(design) < 2 {
        return None;
    }
    let filled = pages::filled(design);
    let k = current(doc, design)?;
    let mut chosen = None;
    row(ui, "Print again", t, |ui| {
        egui::ComboBox::from_id_salt("design_reprint").selected_text(format!("Page {}", k + 1)).width(90.0).show_ui(ui, |ui| {
            for &p in &filled {
                if ui.selectable_label(p == k, format!("Page {}", p + 1)).clicked() && p != k {
                    chosen = Some(p);
                }
            }
        });
        ui.add_enabled_ui(!printing, |ui| {
            if craft_ui::button_with_icon(ui, Some("printer"), &format!("Print page {}", k + 1), Variant::Secondary)
                .on_hover_text("Print only this page, with its marks")
                .clicked()
            {
                run.push("design.print_page");
            }
        });
    });
    note(ui, "For a page that came out spoiled: only that page prints, and it's the page the Cut step cuts next.", t);
    chosen
}

/// Which page the selection is on, to move it onto another, when the design has several.
pub(super) fn page_row(ui: &mut Ui, doc: &mut Doc, design: &Design, sel: &[u64], now: f64, t: &Tokens) {
    let n = pages::count(design);
    if n < 2 || sel.is_empty() {
        return;
    }
    let on: Vec<usize> = sel.iter().map(|id| pages::page_of(design, *id)).collect();
    let here = on.first().copied().filter(|k| on.iter().all(|o| o == k));
    let mut to = None;
    row(ui, "Page", t, |ui| {
        let shown = here.map_or_else(|| "Several".to_owned(), |k| format!("Page {}", k + 1));
        egui::ComboBox::from_id_salt("design_page")
            .selected_text(shown)
            .width(140.0)
            .show_ui(ui, |ui| {
                for k in 0..n {
                    if ui.selectable_label(here == Some(k), format!("Page {}", k + 1)).clicked() && here != Some(k) {
                        to = Some(k);
                    }
                }
                if ui.selectable_label(false, "A new page").clicked() {
                    to = Some(n);
                }
            })
            .response
            .on_hover_text("The page it prints and is cut on: it moves there, to the same place on it");
    });
    if let Some(k) = to {
        doc.edit_design("", now, |d| pages::move_to(d, sel, k));
        if k >= n {
            doc.view.fit_next = true;
        }
    }
}

impl Doc {
    /// Whether page `k` has been cut, as it is now.
    fn page_is_cut(&self, design: &Design, k: usize) -> bool {
        let now = pages::on_page(design, k);
        self.view.pages.cut.iter().any(|(p, d)| *p == k && now.as_ref() == Some(d))
    }
}

impl App {
    /// The cut job for the page to cut next, and which it is.
    pub(in crate::app) fn page_job(&self) -> Result<(u64, Vec<Stage>, PageCut), String> {
        let d = self.doc().ok_or_else(|| "There's no design open.".to_owned())?;
        let design = d.design().ok_or_else(|| "There's no design open.".to_owned())?;
        print::check_cut(design, &d.project.layout)?;
        let k = current(d, design).ok_or_else(|| "There's nothing on any page to cut.".to_owned())?;
        let on = pages::on_page(design, k).ok_or_else(|| format!("There's no page {}.", k + 1))?;
        let stages = sticker::jobs(&on, &d.project.layout, &self.settings.cut)?;
        Ok((d.id, stages, PageCut { page: k, of: pages::count(design), design: on }))
    }

    /// A page is cut: tick it off, and go on to the next still to cut.
    pub(in crate::app) fn page_cut(&mut self, doc: u64, cut: PageCut) {
        let Some(d) = self.doc_by_id(doc) else { return };
        let Some(design) = d.design().cloned() else { return };
        let PageCut { page, of, design: as_cut } = cut;
        d.view.pages.cut.retain(|(p, _)| *p != page);
        d.view.pages.cut.push((page, as_cut));
        let filled = pages::filled(&design);
        let at = filled.iter().position(|k| *k == page).unwrap_or(0);
        let next = filled.iter().skip(at + 1).chain(filled.iter().take(at)).copied().find(|&k| !d.page_is_cut(&design, k));
        let toast = match next {
            Some(k) => {
                d.view.pages.current = k;
                Toast::success(format!(
                    "Page {} of {of} cut. Unload the mat and peel the pieces off. Next, printed page {}: put it on the mat the same way.",
                    page + 1,
                    k + 1
                ))
                .with_action(format!("Cut page {}", k + 1), "cut.design")
            }
            None => Toast::success(format!("Page {} of {of} cut, the last of them. Unload the mat and peel the pieces off.", page + 1)),
        };
        self.toasts.push(toast);
    }

    /// The Cut step's summary of a design printed over several pages: the pages, each ticked
    /// once it's cut, what the one to cut next cuts, and its button.
    pub(in crate::app) fn paged_cut_section(&mut self, ui: &mut Ui, t: &Tokens) {
        let Some(d) = self.doc() else { return };
        let Some(design) = d.design().cloned() else { return };
        let layout = d.project.layout.clone();
        let filled = pages::filled(&design);
        let n = pages::count(&design);
        let chosen = current(d, &design);
        let ticks: Vec<bool> = (0..n).map(|k| d.page_is_cut(&design, k)).collect();
        let passes = self.settings.cut.passes.max(1);
        let cutting = self.cutting();
        let (mut choose, mut cut_now) = (None, false);
        craft_ui::section(ui, "design_cut", "The design", true, |ui| {
            if let Err(e) = print::check_cut(&design, &layout) {
                super::super::inspector::warning(ui, &e, t);
            }
            let Some(k) = chosen else { return note(ui, "There's nothing on any page to cut.", t) };
            let at = filled.iter().position(|p| *p == k).unwrap_or(0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Page {} of {n}", k + 1)).size(type_size::BODY).color(t.text).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(at + 1 < filled.len(), |ui| {
                        if craft_ui::icon_button(ui, "chevron-right", &Tip::new("Next page"), false).clicked() {
                            choose = filled.get(at + 1).copied();
                        }
                    });
                    ui.add_enabled_ui(at > 0, |ui| {
                        if craft_ui::icon_button(ui, "chevron-left", &Tip::new("Previous page"), false).clicked() {
                            choose = at.checked_sub(1).and_then(|i| filled.get(i)).copied();
                        }
                    });
                });
            });
            // Every page, ticked once it's cut.
            let width = ui.available_width();
            for &p in &filled {
                let (rect, resp) = ui.allocate_exact_size(vec2(width, t.control_height()), Sense::click());
                let done = if ticks.get(p).copied().unwrap_or(false) { ", cut" } else { "" };
                crate::app::access::choice(&resp, p == k, &format!("Page {}{done}", p + 1));
                if p == k {
                    ui.painter().rect_filled(rect, 4.0, t.accent_soft);
                } else if resp.hovered() {
                    ui.painter().rect_filled(rect, 4.0, t.hover);
                }
                let shapes = pages::on_page(&design, p).map_or(0, |on| print::printed(&on).count());
                let text = format!("Page {}  ·  {}", p + 1, crate::app::plural(shapes, "printed shape"));
                ui.painter().text(
                    rect.left_center() + vec2(space::SM, 0.0),
                    Align2::LEFT_CENTER,
                    text,
                    craft_ui::fonts::regular(type_size::BODY),
                    t.text,
                );
                let done = ticks.get(p).copied().unwrap_or(false);
                if done {
                    let tick = Rect::from_center_size(pos2(rect.right() - space::SM - 8.0, rect.center().y), vec2(16.0, 16.0));
                    ui.painter().rect_filled(tick, 4.0, t.success);
                    craft_ui::icons::paint(ui, tick.shrink(2.0), "check", t.text_on_accent);
                } else {
                    let r = Rect::from_center_size(pos2(rect.right() - space::SM - 8.0, rect.center().y), vec2(16.0, 16.0));
                    ui.painter().rect_stroke(r, 4.0, Stroke::new(1.0, t.border), StrokeKind::Inside);
                }
                if resp.on_hover_text(if done { "Cut. Show this page" } else { "Show this page" }).clicked() {
                    choose = Some(p);
                }
            }
            let empty = n - filled.len();
            if empty > 0 {
                let pages = if empty == 1 {
                    "One page has nothing on it, so it isn't printed or cut.".to_owned()
                } else {
                    format!("{empty} pages have nothing on them, so they aren't printed or cut.")
                };
                note(ui, &pages, t);
            }
            let Some(on) = pages::on_page(&design, k) else { return };
            if let Ok(stages) = sticker::jobs(&on, &layout, &self.settings.cut) {
                let shown = sticker::as_cut(&on, &layout);
                let cuts = crate::design::cut::steps(&shown).iter().any(|(s, _)| *s == crate::design::cut::Step::Cut);
                let length: f64 = stages.iter().map(|s| crate::cutpaths::paths_length(&s.job.paths)).sum();
                let times = if passes == 1 || !cuts { String::new() } else { format!(", each {passes} times") };
                let what = crate::design::cut::describe(&shown);
                note(ui, &format!("{what}{times}, {} in all.", crate::design::distance_text(length, design.inches)), t);
                for put in crate::cutter::tools::instructions(&stages) {
                    note(ui, &put, t);
                }
            }
            note(
                ui,
                &format!(
                    "Print the design first: every page prints in one go. Put printed page {} on the mat in its top-left corner: the cutter finds its registration marks, then cuts each outline where it printed.",
                    k + 1
                ),
                t,
            );
            self.design_cut_options(ui, &on, t);
            ui.add_space(space::XS);
            ui.add_enabled_ui(!cutting, |ui| {
                if craft_ui::button_with_icon(ui, Some("scissors"), &format!("Cut page {}", k + 1), Variant::Primary).clicked() {
                    cut_now = true;
                }
            });
        });
        if let (Some(k), Some(d)) = (choose, self.doc_mut()) {
            d.view.pages.current = k;
        }
        if cut_now {
            self.pending.push("cut.design".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::commands::Mode;
    use super::*;
    use crate::design::{Kind, Material, Shape};
    use egui::Pos2;

    /// The page badges' white numbers read on their grey (WCAG AA, 4.5:1).
    #[test]
    fn badges_can_be_read() {
        assert!(craft_ui::contrast(Color32::WHITE, BADGE) >= 4.5);
    }

    fn frame(ctx: &egui::Context, app: &mut App, time: &mut f64) {
        *time += 0.05;
        // Never write the settings of whoever runs the tests.
        app.settings_changed_at = None;
        let input =
            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))), time: Some(*time), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
        app.settings_changed_at = None;
    }

    /// A Letter design printed over two pages, a square on the first and a circle on the
    /// second, in the Cut step.
    fn two_pages(ctx: &egui::Context, time: &mut f64) -> (App, [u64; 2]) {
        let mut app = App::new(ctx, Vec::new());
        app.pretend_cutter = true;
        app.settings.materials.clear();
        app.settings.cut_material = None;
        app.settings.cut = crate::cutter::gpgl::CutSettings::default();
        app.pending.push("file.new_design".into());
        frame(ctx, &mut app, time);
        let mut ids = [0; 2];
        app.doc_mut().unwrap().edit_design("", 0.0, |d| {
            d.material = Material { w: 215.9, h: 279.4 };
            d.pages = 2;
            let along = pages::pitch(d);
            ids[0] = d.add(Shape { print: true, ..Shape::new(Kind::Rect { w: 40.0, h: 40.0, corner: 0.0 }, (100.0, 100.0)) });
            ids[1] = d.add(Shape { print: true, ..Shape::new(Kind::Ellipse { w: 30.0, h: 30.0 }, (along + 150.0, 200.0)) });
        });
        app.mode = Mode::Cut;
        frame(ctx, &mut app, time);
        (app, ids)
    }

    fn cut_and_wait(ctx: &egui::Context, app: &mut App, time: &mut f64) -> Vec<String> {
        app.toasts.clear();
        app.pending.push("cut.design".into());
        frame(ctx, app, time);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while app.cutting() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
            frame(ctx, app, time);
        }
        app.toasts.items().iter().map(|t| t.message.clone()).collect()
    }

    #[test]
    fn a_design_over_two_pages_is_cut_a_page_at_a_time() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let (mut app, ids) = two_pages(&ctx, &mut time);
        assert_eq!(app.modes(), [Mode::Cards, Mode::Print, Mode::Cut]);
        // The first page first: only its square, found by its marks.
        let (_, stages, first) = app.page_job().unwrap();
        assert_eq!((first.page, first.of), (0, 2));
        assert_eq!(first.design.shapes.iter().map(|s| s.id).collect::<Vec<_>>(), [ids[0]]);
        assert!(stages.iter().all(|s| s.job.marks.is_some()));
        let toasts = cut_and_wait(&ctx, &mut app, &mut time);
        assert!(toasts.iter().any(|m| m.starts_with("Page 1 of 2 cut.") && m.contains("Next, printed page 2")), "{toasts:?}");
        let d = app.doc().unwrap();
        let design = d.design().unwrap().clone();
        assert!(d.page_is_cut(&design, 0) && !d.page_is_cut(&design, 1), "the first page is ticked off");
        assert_eq!(to_cut(d, &design), Some(1), "on to the next page");
        // The second page: only its circle, where it is on its own page.
        let (_, stages, second) = app.page_job().unwrap();
        assert_eq!(second.design.shapes.iter().map(|s| s.id).collect::<Vec<_>>(), [ids[1]]);
        let xs: Vec<f64> = stages.iter().flat_map(|s| s.job.paths.iter().flatten().map(|q| q.0)).collect();
        assert!(!xs.is_empty() && xs.iter().all(|x| (130.0..170.0).contains(x)), "{xs:?}");
        let toasts = cut_and_wait(&ctx, &mut app, &mut time);
        assert!(toasts.iter().any(|m| m.starts_with("Page 2 of 2 cut, the last of them.")), "{toasts:?}");
        let d = app.doc().unwrap();
        assert!(d.page_is_cut(&design, 0) && d.page_is_cut(&design, 1));
        // A page changed since it was cut is to cut again.
        app.doc_mut().unwrap().edit_design("", 0.0, |d| d.get_mut(ids[1]).unwrap().set_size(20.0, 20.0));
        let d = app.doc().unwrap();
        assert!(!d.page_is_cut(d.design().unwrap(), 1) && d.page_is_cut(d.design().unwrap(), 0));
        // Every step draws both pages.
        for mode in [Mode::Cards, Mode::Print, Mode::Cut] {
            app.mode = mode;
            frame(&ctx, &mut app, &mut time);
            frame(&ctx, &mut app, &mut time);
        }
    }

    #[test]
    fn one_page_is_printed_again_from_the_print_step() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let (mut app, _) = two_pages(&ctx, &mut time);
        assert!(app.command_enabled("design.print_page"));
        app.mode = Mode::Print;
        frame(&ctx, &mut app, &mut time);
        frame(&ctx, &mut app, &mut time);
        // Page 2 came out spoiled: chosen, it's the one printed again, and cut next.
        app.doc_mut().unwrap().view.pages.choose(1);
        let d = app.doc().unwrap();
        let design = d.design().unwrap().clone();
        let only = super::super::print::page_to_print(d, &design, true).unwrap();
        assert_eq!((only, to_cut(d, &design)), (Some(1), Some(1)));
        let text = |only| String::from_utf8_lossy(&print::pdf_of(&design, &d.project.layout, "Two", only).unwrap()).into_owned();
        let (one, all) = (text(only), text(super::super::print::page_to_print(d, &design, false).unwrap()));
        assert!(one.contains("/Count 1") && one.contains("page 2 of 2"), "only page 2");
        assert!(all.contains("/Count 2"));
        // A design on one page has no page to print again.
        app.doc_mut().unwrap().edit_design("", 0.0, |d| {
            let second: Vec<u64> = d.shapes.iter().map(|s| s.id).filter(|id| pages::page_of(d, *id) == 1).collect();
            d.shapes.retain(|s| !second.contains(&s.id));
            d.pages = 1;
        });
        assert!(!app.command_enabled("design.print_page"));
        let d = app.doc().unwrap();
        assert!(super::super::print::page_to_print(d, d.design().unwrap(), true).is_err());
    }

    #[test]
    fn a_page_is_added_and_the_selection_moved_onto_it() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let (mut app, ids) = two_pages(&ctx, &mut time);
        let d = app.doc_mut().unwrap();
        d.edit_design("", 0.0, |d| pages::move_to(d, &[ids[0]], 2));
        let design = d.design().unwrap();
        assert_eq!((design.pages, pages::page_of(design, ids[0])), (3, 2));
        assert_eq!(pages::filled(design), [1, 2], "the first page is empty now, so it isn't printed or cut");
        assert_eq!(to_cut(d, design), Some(1));
        let at = design.get(ids[0]).unwrap().x - pages::offset(design, 2);
        assert!((at - 100.0).abs() < 1e-9, "the same place on its new page");
        assert!(d.undo());
        assert_eq!(d.design().unwrap().pages, 2, "in one undo step");
    }
}
