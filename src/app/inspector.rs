//! The inspector: what the current step needs, in collapsible sections.

use egui::{Align2, Rect, RichText, Sense, Stroke, Ui, UiBuilder, pos2, vec2};

use craft_ui::tokens::{space, type_size};
use craft_ui::{EmptyState, Tip, Tokens, Variant};

use super::App;
use super::commands::Mode;
use super::thumbs::Thumb;
use crate::backalign;
use crate::calibration;
use crate::cutpaths::{self, Correction};
use crate::cutter::gpgl::Mat;
use crate::images;
use crate::layout::{CARD_SIZES, LayoutSettings, Orientation, PAPER_SIZES};
use crate::pdf::{Flip, ProxyMark};
use crate::printing::{MEDIA_TYPES, PaperType, PrinterInfo, Quality};
use crate::project::{SheetMarks, sheets_label};
use crate::texture::{self as texture, Area, Foil, Method, Pattern, Texture};

const LABEL_W: f32 = 92.0;
/// The width of each tick box's column in the sheets list.
const MARK_W: f32 = 44.0;

/// Where one thing done to a sheet lives in [`SheetMarks`].
type MarkField = fn(&mut SheetMarks) -> &mut bool;

/// One thing done to a sheet, as a column of tick boxes.
struct MarkColumn {
    name: &'static str,
    tip: &'static str,
    field: MarkField,
}

fn front(m: &mut SheetMarks) -> &mut bool {
    &mut m.front
}

fn back(m: &mut SheetMarks) -> &mut bool {
    &mut m.back
}

fn cut(m: &mut SheetMarks) -> &mut bool {
    &mut m.cut
}

/// A small tick box, filled when done.
fn tick_box(ui: &mut Ui, rect: Rect, done: bool, hovered: bool, t: &Tokens) {
    let b = Rect::from_center_size(rect.center(), vec2(16.0, 16.0));
    let p = ui.painter();
    if done {
        p.rect_filled(b, 4.0, t.success);
        craft_ui::icons::paint(ui, b.shrink(2.0), "check", t.text_on_accent);
    } else {
        p.rect_stroke(b, 4.0, Stroke::new(1.0, if hovered { t.text_muted } else { t.border }), egui::StrokeKind::Inside);
    }
}

/// A labelled row: muted label on the left, the control on the right.
pub(super) fn row<R>(ui: &mut Ui, label: &str, t: &Tokens, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        let (r, resp) = ui.allocate_exact_size(vec2(LABEL_W, t.control_height()), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, label, craft_ui::fonts::regular(type_size::BODY), t.text_muted);
        crate::app::access::labelled_row(ui, &resp, label);
        add(ui)
    })
    .inner
}

/// A drop-down at most `width` wide, its choice cut short to fit, so a long printer or paper
/// name can't make the panel wider than the window.
pub(super) fn combo<R>(ui: &mut Ui, id: &str, text: impl Into<egui::WidgetText>, width: f32, add: impl FnOnce(&mut Ui) -> R) -> egui::Response {
    ui.allocate_ui(vec2(width, ui.spacing().interact_size.y), |ui| {
        egui::ComboBox::from_id_salt(id).selected_text(text).width(width).truncate().show_ui(ui, add).response
    })
    .inner
}

fn mm(v: &mut f64, range: std::ops::RangeInclusive<f64>, speed: f64) -> egui::DragValue<'_> {
    egui::DragValue::new(v).range(range).speed(speed).max_decimals(2).suffix(" mm")
}

pub(super) fn note(ui: &mut Ui, text: &str, t: &Tokens) {
    ui.label(RichText::new(text).size(type_size::SMALL).color(t.text_muted));
}

pub(super) fn warning(ui: &mut Ui, text: &str, t: &Tokens) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
        craft_ui::icons::paint(ui, r, "triangle-alert", t.warning);
        ui.add(egui::Label::new(RichText::new(text).size(type_size::SMALL).color(t.text)).wrap());
    });
}

/// Each ink's level as a small bar in its own colour, and a warning when any is low.
fn ink_levels(ui: &mut Ui, info: &PrinterInfo, t: &Tokens) {
    if info.inks.is_empty() {
        note(ui, "Ink levels aren't reported. A driverless queue reports them once something has printed; Epson's own driver doesn't.", t);
        return;
    }
    row(ui, "Ink", t, |ui| {
        ui.vertical(|ui| {
            const LINE: f32 = 16.0;
            ui.spacing_mut().item_spacing.y = 2.0;
            // Line the first ink up with the row's label.
            ui.add_space(((t.control_height() - LINE) / 2.0).max(0.0));
            for ink in &info.inks {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), LINE), Sense::hover());
                let bar = Rect::from_min_size(pos2(r.left(), r.center().y - 4.0), vec2(84.0, 8.0));
                let colour = ink.color.map_or(t.text_muted, |[r, g, b]| egui::Color32::from_rgb(r, g, b));
                let p = ui.painter();
                p.rect_filled(bar, 4.0, t.field);
                if let Some(l) = ink.level {
                    let w = (bar.width() * f32::from(l) / 100.0).max(2.0);
                    p.rect_filled(Rect::from_min_size(bar.min, vec2(w, bar.height())), 4.0, colour);
                }
                p.rect_stroke(bar, 4.0, Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
                let level = ink.level.map_or("level unknown".to_owned(), |l| format!("{l}%"));
                let text_colour = if ink.is_low() { t.text } else { t.text_muted };
                let at = pos2(bar.right() + space::SM, r.center().y);
                p.text(at, Align2::LEFT_CENTER, format!("{} {level}", ink.name), craft_ui::fonts::regular(type_size::SMALL), text_colour);
            }
        });
    });
    let low: Vec<String> = info.low_inks().iter().map(|i| format!("{} {}%", i.name, i.level.unwrap_or(0))).collect();
    if !low.is_empty() {
        warning(ui, &format!("Low ink: {}. Refill it before a long print.", low.join(", ")), t);
    }
}

/// The paper type of the paper in the printer, from the types the printer offers when CUPS has
/// said what they are. True when it changed.
fn paper_type(ui: &mut Ui, paper: &mut crate::printing::Paper, info: Option<&Result<PrinterInfo, String>>, t: &Tokens) -> bool {
    let mut changed = false;
    match info {
        Some(Ok(info)) if !info.paper_types.is_empty() => {
            row(ui, "Paper type", t, |ui| {
                combo(ui, "media", paper.media_label(), 170.0, |ui| {
                    let default = PaperType { key: String::new(), label: "Printer default".into() };
                    for pt in std::iter::once(&default).chain(info.paper_types.iter()) {
                        if ui.selectable_label(paper.media_type == pt.key, &pt.label).clicked() && paper.media_type != pt.key {
                            paper.set_media_type(pt);
                            changed = true;
                        }
                    }
                });
            });
            if !info.offers(&paper.media_type) {
                warning(
                    ui,
                    &format!(
                        "{} doesn't offer {}. Choose one of its paper types: until then printing stops, so the sheets can't come out on the wrong settings.",
                        info.queue,
                        paper.media_label()
                    ),
                    t,
                );
            } else if info.driver_paper_types {
                note(ui, "These paper types come from the printer's driver, and each sets the print quality too.", t);
            }
        }
        _ => {
            row(ui, "Paper type", t, |ui| {
                combo(ui, "media", paper.media_label(), 170.0, |ui| {
                    for (k, label) in MEDIA_TYPES {
                        if ui.selectable_label(paper.media_type == k, label).clicked() && paper.media_type != k {
                            paper.set_media_type(&PaperType { key: k.to_owned(), label: label.to_owned() });
                            changed = true;
                        }
                    }
                });
            });
            if let Some(Err(e)) = info {
                note(ui, &format!("Couldn't read the printer's own paper types: {e}"), t);
            }
        }
    }
    changed
}

/// A price, in your own money.
fn price(v: &mut f64) -> egui::DragValue<'_> {
    egui::DragValue::new(v).range(0.0..=10_000.0).speed(0.01).min_decimals(2).max_decimals(2)
}

/// Where a slit crossed a ruler, or a cross landed on a grid.
fn reading(v: &mut f64) -> egui::DragValue<'_> {
    egui::DragValue::new(v).range(-5.0..=5.0).speed(0.05).min_decimals(2).max_decimals(2)
}

/// A column of readings: its heading, and what a positive reading means.
type ReadingColumn<'a> = (&'a str, &'a str);

fn readings_table(ui: &mut Ui, id: &str, names: &[&str], readings: &mut [(f64, f64)], columns: [ReadingColumn<'_>; 2], t: &Tokens) {
    egui::Grid::new(id).num_columns(3).spacing(vec2(space::SM, space::XS)).show(ui, |ui| {
        let head = |text: &str| RichText::new(text).size(type_size::SMALL).color(t.text_muted);
        ui.label(head("Target"));
        ui.label(head(columns[0].0));
        ui.label(head(columns[1].0));
        ui.end_row();
        for (i, (name, r)) in names.iter().zip(readings.iter_mut()).enumerate() {
            ui.label(RichText::new(format!("{} {name}", i + 1)).size(type_size::BODY).color(t.text_muted));
            let size = vec2(64.0, t.control_height());
            for (v, (heading, tip)) in [&mut r.0, &mut r.1].into_iter().zip(columns) {
                let resp = ui.add_sized(size, reading(v)).on_hover_text(tip);
                super::access::name(&resp, &format!("{} {name}, {heading}", i + 1));
            }
            ui.end_row();
        }
    });
}

/// The kiss cut's settings, through the top layer and not the backing, and its test: `kept`
/// says where they're kept. Returns whether they changed, and whether to try them.
fn kiss_section(ui: &mut Ui, s: &mut crate::cutter::gpgl::CutSettings, kept: &str, cutting: bool, t: &Tokens) -> (bool, bool) {
    let (mut changed, mut test) = (false, false);
    super::walk::section(ui, "kiss", "Kiss cut", true, |ui| {
        let autoblade = s.autoblade;
        let k = &mut s.kiss;
        if autoblade {
            changed |= row(ui, "Depth", t, |ui| ui.add(egui::DragValue::new(&mut k.depth).range(0..=10).speed(0.05))).changed();
        }
        changed |= row(ui, "Force", t, |ui| ui.add(egui::DragValue::new(&mut k.force).range(1..=33).speed(0.1))).changed();
        changed |= row(ui, "Speed", t, |ui| ui.add(egui::DragValue::new(&mut k.speed).range(1..=30).speed(0.1))).changed();
        changed |= row(ui, "Passes", t, |ui| ui.add(egui::DragValue::new(&mut k.passes).range(1..=5).speed(0.05))).changed();
        note(ui, &format!("Through the top layer, not the backing: a sticker sheet's stickers are kiss-cut with these. {kept}"), t);
        note(
            ui,
            &format!(
                "A test kiss cut cuts a {:.0} mm square {:.0} mm in from the top-left corner of a spare piece. Peel it off: the backing \
                 under it should be whole.",
                cutpaths::TEST_KISS_MM,
                cutpaths::TEST_CUT_INSET_MM
            ),
            t,
        );
        ui.add_enabled_ui(!cutting, |ui| {
            test = craft_ui::button_with_icon(ui, Some("scissors"), "Test kiss cut", Variant::Secondary)
                .on_hover_text("Test kiss cut on a spare piece")
                .clicked();
        });
    });
    (changed, test)
}

fn status_line(ui: &mut Ui, icon: &str, colour: egui::Color32, text: &str, t: &Tokens) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
        craft_ui::icons::paint(ui, r, icon, colour);
        ui.add(egui::Label::new(RichText::new(text).size(type_size::BODY).color(t.text)).wrap());
    });
}

impl App {
    pub(super) fn inspector(&mut self, ui: &mut Ui, t: &Tokens) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            match self.mode {
                Mode::Cards if self.designing() => self.design_panel(ui, t),
                Mode::Cards => self.cards_panel(ui, t),
                Mode::Print if self.designing() => self.design_print_panel(ui, t),
                Mode::Print => self.print_panel(ui, t),
                Mode::Cut => self.cut_panel(ui, t),
            }
            super::keyboard::follow_focus(ui);
        });
    }

    fn cards_panel(&mut self, ui: &mut Ui, t: &Tokens) {
        if self.picker.is_some() && self.picker_panel(ui, t) {
            return;
        }
        let now = ui.input(|i| i.time);
        let Some(doc) = self.docs.get(self.active) else { return };
        let (total, sheets) = (doc.project.total_cards(), doc.sheets());
        ui.horizontal(|ui| {
            craft_ui::panel_header(ui, "Cards");
            if total > 0 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let text = format!("{total} cards, {sheets} {}", if sheets == 1 { "sheet" } else { "sheets" });
                    ui.label(RichText::new(text).size(type_size::SMALL).color(t.text_muted));
                });
            }
        });
        self.search_field(ui, t);
        ui.add_space(space::SM);
        if self.search.active() {
            self.search_results(ui, t);
            return;
        }
        let reprints = self.reprints_waiting();
        let finding_tokens = self.jobs.is_running("Finding tokens");
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        if doc.project.cards.is_empty() {
            let e = EmptyState {
                icon: Some("clipboard-paste"),
                title: "Start with a deck list",
                body: "Paste a list, or a Moxfield, Cube Cobra or Scryfall link, and the card images come from Scryfall. \
                       You can also search above or drop image files here.",
                action: None,
            };
            craft_ui::empty_state(ui, &e);
            ui.vertical_centered(|ui| {
                if craft_ui::button_with_icon(ui, Some("download"), "Download cards for offline use", Variant::Ghost)
                    .on_hover_text("A set, a Cube Cobra cube or a project's cards, to add and print with no internet")
                    .clicked()
                {
                    self.pending.push("cards.offline".into());
                }
            });
            return;
        }
        // A project made from a deck can look at it again for what's changed.
        if let Some(source) = &doc.project.source {
            let checking = self.jobs.is_running("Looking at the deck");
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                craft_ui::icons::paint(ui, r, "rotate-cw", t.text_muted);
                ui.label(RichText::new(format!("From {}", source.describe())).size(type_size::SMALL).color(t.text_muted)).on_hover_text(&source.from);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(!checking, |ui| {
                        if craft_ui::button(ui, "Check for changes", Variant::Secondary)
                            .on_hover_text("Look at the deck again for cards added to it or cut from it, to print just the new ones")
                            .clicked()
                        {
                            self.pending.push("cards.check_deck".into());
                        }
                    });
                });
            });
            ui.add_space(space::XS);
        }
        // Lists that only name cards get Scryfall's default printings; say so, and offer to choose.
        let defaults = super::printings::step_targets(&doc.project.cards, true).len();
        let mut choose_all = false;
        if defaults > 0 {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                craft_ui::icons::paint(ui, r, "layers", t.text_muted);
                let what = if defaults == 1 { "1 card uses".to_owned() } else { format!("{defaults} cards use") };
                ui.label(RichText::new(format!("{what} Scryfall\u{2019}s default printing.")).size(type_size::SMALL).color(t.text_muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if craft_ui::button(ui, "Choose", Variant::Secondary)
                        .on_hover_text("Go through them one by one and pick the printing you want")
                        .clicked()
                    {
                        choose_all = true;
                    }
                });
            });
            ui.add_space(space::XS);
        }
        // Things to do with the whole list.
        ui.horizontal_wrapped(|ui| {
            if craft_ui::button_with_icon(ui, Some("plus"), "Add tokens", Variant::Ghost)
                .on_hover_text("Add the tokens and emblems these cards make, one of each")
                .clicked()
            {
                self.pending.push("cards.add_tokens".into());
            }
            if craft_ui::button_with_icon(ui, Some("file-plus"), "Make a card", Variant::Ghost)
                .on_hover_text("Draw a playtest card: a name, mana cost, type and rules text in a plain frame")
                .clicked()
            {
                self.pending.push("cards.make_card".into());
            }
            if craft_ui::button_with_icon(ui, Some("layers"), "Low-ink copy", Variant::Ghost)
                .on_hover_text("A copy of the project with each card as its text, black on white, to playtest for a fraction of the ink")
                .clicked()
            {
                self.pending.push("cards.low_ink_copy".into());
            }
            if craft_ui::button_with_icon(ui, Some("file-output"), "Export list", Variant::Ghost)
                .on_hover_text("The cards as a list for Moxfield, Archidekt, MTGGoldfish, Cube Cobra and other sites")
                .clicked()
            {
                self.pending.push("cards.export_list".into());
            }
            if craft_ui::button_with_icon(ui, Some("download"), "Offline", Variant::Ghost)
                .on_hover_text("Download these cards, a set or a Cube Cobra cube, to add and print them with no internet")
                .clicked()
            {
                self.pending.push("cards.offline".into());
            }
        });
        ui.add_space(space::XS);
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        // Room left on the last sheet: offer what could go there rather than waste it.
        let spots = doc.project.empty_spots();
        if spots > 0 {
            let selected = doc.selected.and_then(|e| doc.project.front_of(e).or(Some(e))).and_then(|e| doc.project.cards.get(e));
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                craft_ui::icons::paint(ui, r, "layout-grid", t.text_muted);
                let what = if spots == 1 { "1 empty spot".to_owned() } else { format!("{spots} empty spots") };
                ui.label(RichText::new(format!("Sheet {sheets} has {what}. Fill with:")).size(type_size::SMALL).color(t.text_muted));
            });
            ui.horizontal(|ui| {
                ui.add_space(16.0 + ui.spacing().item_spacing.x);
                ui.add_enabled_ui(!finding_tokens, |ui| {
                    if craft_ui::button(ui, "Tokens", Variant::Secondary)
                        .on_hover_text("The tokens and emblems these cards make, as many as fit")
                        .clicked()
                    {
                        self.pending.push("cards.fill_tokens".into());
                    }
                });
                if reprints > 0
                    && craft_ui::button(ui, &format!("Reprints ({reprints})"), Variant::Secondary)
                        .on_hover_text("Move the cards waiting in Reprints here, as many as fit, to print with this project")
                        .clicked()
                {
                    self.pending.push("cards.fill_reprints".into());
                }
                let copies = match selected {
                    Some(c) => format!("Copies of {}", c.name),
                    None => "Select a card to fill the spots with copies of it".to_owned(),
                };
                ui.add_enabled_ui(selected.is_some(), |ui| {
                    if craft_ui::button(ui, "Copies", Variant::Secondary).on_hover_text(&copies).on_disabled_hover_text(&copies).clicked() {
                        self.pending.push("cards.fill_copies".into());
                    }
                });
            });
            ui.add_space(space::XS);
        }
        // Images too small for a sharp print.
        let low = doc.project.low_resolution(|p| self.thumbs.pixel_size(p));
        if !low.is_empty() {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                craft_ui::icons::paint(ui, r, "triangle-alert", t.warning);
                let what = match low.len() {
                    1 => "1 card may print blurry: its image is".to_owned(),
                    n => format!("{n} cards may print blurry: their images are"),
                };
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{what} under {:.0} dpi at card size.", images::LOW_DPI)).size(type_size::SMALL).color(t.text_muted),
                    )
                    .wrap(),
                )
                .on_hover_text("Choose another printing, or a bigger image of your own. Scryfall's images have about 270 dpi.");
            });
            ui.add_space(space::XS);
        }
        let row_h = 48.0;
        let mut select = None;
        let mut copies: Option<(usize, u32)> = None;
        let mut remove = None;
        let mut printing = None;
        let mut edit = None;
        for (i, card) in doc.project.cards.iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
            // Rows out of view don't load their thumbnails: a big cube would queue hundreds.
            if !ui.is_rect_visible(rect) {
                continue;
            }
            let selected = doc.selected == Some(i);
            super::access::choice(&resp, selected, &card.name);
            if selected {
                ui.painter().rect_filled(rect, 4.0, t.accent_soft);
            } else if resp.hovered() {
                ui.painter().rect_filled(rect, 4.0, t.hover);
            }
            if resp.clicked() {
                select = Some(i);
            }
            let dpi = low.iter().find(|(e, _)| *e == i).map(|(_, dpi)| *dpi);
            if let Some(dpi) = dpi {
                resp.on_hover_text(format!(
                    "About {dpi:.0} dpi at card size, under the {:.0} that prints sharp. Choose another printing or a bigger image.",
                    images::LOW_DPI
                ));
            }
            let thumb_rect = Rect::from_min_size(rect.min + vec2(space::XS, 4.0), vec2(29.0, 40.0));
            match self.thumbs.get(&card.image) {
                Thumb::Ready { texture, .. } => {
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    ui.painter().image(texture.id(), thumb_rect, uv, egui::Color32::WHITE);
                }
                Thumb::Loading => {
                    ui.painter().rect_filled(thumb_rect, 2.0, t.hover);
                }
                Thumb::Failed => {
                    ui.painter().rect_stroke(thumb_rect, 2.0, Stroke::new(1.0, t.warning), egui::StrokeKind::Inside);
                }
            }
            if dpi.is_some() {
                let badge = Rect::from_center_size(thumb_rect.right_bottom() - vec2(3.0, 3.0), vec2(14.0, 14.0));
                ui.painter().circle_filled(badge.center(), 8.0, t.surface);
                craft_ui::icons::paint(ui, badge.shrink(1.0), "triangle-alert", t.warning);
            }
            let text_left = thumb_rect.right() + space::SM;
            let behind = doc.project.front_of(i).and_then(|f| doc.project.cards.get(f));
            // A back face printed behind its front has no copies of its own to set.
            let controls_w = if behind.is_some() { 84.0 } else { 136.0 };
            let text_rect = Rect::from_min_max(pos2(text_left, rect.top()), pos2(rect.right() - controls_w, rect.bottom()));
            // One line, cut short with an ellipsis, so a long name doesn't run into the line under it.
            let mut job = egui::text::LayoutJob::simple_singleline(card.name.clone(), craft_ui::fonts::medium(ui.ctx(), type_size::BODY), t.text);
            job.wrap = egui::text::TextWrapping::truncate_at_width(text_rect.width().max(10.0));
            let name = ui.painter().layout_job(job);
            let detail = match (behind, card.printing()) {
                (Some(front), _) => format!("On the back of {}", front.name),
                (None, Some(p)) if card.default_printing => format!("{p}  \u{b7}  default printing"),
                (None, Some(p)) => p,
                (None, None) if card.playtest.is_some() => "Playtest card".to_owned(),
                (None, None) => card.image.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
            };
            let detail = match dpi {
                Some(dpi) => format!("{detail}  \u{b7}  {dpi:.0} dpi"),
                None => detail,
            };
            let detail =
                if behind.is_none() && card.playtest.as_ref().is_some_and(|p| p.low_ink) { format!("Low ink  \u{b7}  {detail}") } else { detail };
            let y = rect.center().y - 9.0;
            ui.painter().with_clip_rect(text_rect).galley(pos2(text_left, y - name.size().y / 2.0 + 2.0), name, t.text);
            ui.painter().with_clip_rect(text_rect).text(
                pos2(text_left, y + 10.0),
                Align2::LEFT_TOP,
                detail,
                craft_ui::fonts::regular(type_size::SMALL),
                t.text_muted,
            );
            let controls = Rect::from_min_max(pos2(rect.right() - controls_w, rect.top()), rect.max);
            ui.scope_builder(UiBuilder::new().max_rect(controls).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                if craft_ui::icon_button(ui, "trash-2", &Tip::new("Remove").shortcut("Del"), false).clicked() {
                    remove = Some(i);
                }
                if super::printings::has_printings(card) && craft_ui::icon_button(ui, "layers", &Tip::new("Choose printing"), false).clicked() {
                    printing = Some(i);
                }
                if card.playtest.is_some() && craft_ui::icon_button(ui, "pencil", &Tip::new("Change card"), false).clicked() {
                    edit = Some(i);
                }
                // A back face printed behind its front has as many copies as the front.
                if behind.is_none() {
                    let mut n = card.copies;
                    let r = ui.add(egui::DragValue::new(&mut n).range(1..=crate::deck::MAX_COPIES).speed(0.1).suffix("×"));
                    super::access::name(&r, &format!("Copies of {}", card.name));
                    if r.changed() {
                        copies = Some((i, n));
                    }
                    r.on_hover_text("Copies");
                }
            });
        }
        if let Some(i) = select {
            doc.selected = Some(i);
            if let Some(s) = doc.sheet_of(doc.project.front_of(i).unwrap_or(i)) {
                doc.sheet = s;
            }
        }
        if let Some((i, n)) = copies {
            doc.edit_keyed("copies", now, |p| {
                let back = p.back_face_of(i);
                for e in std::iter::once(i).chain(back) {
                    if let Some(c) = p.cards.get_mut(e) {
                        c.copies = n;
                    }
                }
            });
        }
        if let Some(i) = edit {
            doc.selected = Some(i);
        }
        if let Some(i) = remove {
            self.remove_card(i);
        }
        if edit.is_some() {
            self.open_make_card(true);
        }
        let ctx = ui.ctx().clone();
        if let Some(i) = printing {
            self.open_picker(&ctx, i, false);
        } else if choose_all {
            self.choose_default_printings(&ctx);
        }
        ui.add_space(space::MD);
        ui.horizontal(|ui| {
            if craft_ui::button_with_icon(ui, Some("trash-2"), "Remove all", Variant::Ghost).clicked() {
                self.pending.push("cards.clear".into());
            }
        });
    }

    fn print_panel(&mut self, ui: &mut Ui, t: &Tokens) {
        let now = ui.input(|i| i.time);
        craft_ui::panel_header(ui, "Print");
        let queue = self.printer_queue();
        let printer_margin = self.printer_info.as_ref().filter(|(q, _)| Some(q) == queue.as_ref()).and_then(|(_, i)| i.as_ref().ok()?.margin_mm());
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        let mut l: LayoutSettings = doc.project.layout.clone();
        let mut cut_lines = doc.project.cut_lines;
        let mut two_sided = doc.project.two_sided_faces;
        let mut proxy_mark = doc.project.proxy_mark;
        let backs_print = self.settings.print.prints_backs(doc.project.has_two_sided());
        super::walk::section(ui, "sheet", "Sheet", true, |ui| {
            row(ui, "Paper", t, |ui| {
                let current = PAPER_SIZES.iter().find(|p| p.key == l.paper).map_or("Choose", |p| p.label);
                egui::ComboBox::from_id_salt("paper").selected_text(current).width(170.0).show_ui(ui, |ui| {
                    for p in PAPER_SIZES {
                        ui.selectable_value(&mut l.paper, p.key.to_owned(), p.label);
                    }
                });
            });
            row(ui, "Orientation", t, |ui| {
                let mut i = Orientation::ALL.iter().position(|o| *o == l.orientation).unwrap_or(0);
                let labels: Vec<&str> = Orientation::ALL.iter().map(|o| o.label()).collect();
                if craft_ui::segmented(ui, &mut i, &labels).changed() {
                    l.orientation = Orientation::ALL.get(i).copied().unwrap_or_default();
                }
            });
            row(ui, "Card size", t, |ui| {
                let current = CARD_SIZES.iter().find(|c| c.key == l.card).map_or("Choose", |c| c.label);
                egui::ComboBox::from_id_salt("card").selected_text(current).width(170.0).show_ui(ui, |ui| {
                    for c in CARD_SIZES {
                        ui.selectable_value(&mut l.card, c.key.to_owned(), c.label);
                    }
                });
            });
            row(ui, "Bleed", t, |ui| ui.add(mm(&mut l.bleed_mm, 0.0..=3.0, 0.05)))
                .on_hover_text("Artwork printed past the cut line, so a slightly off cut never shows white.");
            row(ui, "Gap", t, |ui| ui.add(mm(&mut l.gap_mm, 0.0..=10.0, 0.05))).on_hover_text("Space between cards.");
            ui.checkbox(&mut cut_lines, "Print cut lines").on_hover_text("Thin outlines for cutting by hand.");
            ui.checkbox(&mut two_sided, "Double-faced cards on both sides").on_hover_text(
                "Print each double-faced card's back face behind its front, on the back of the sheet, so the proxy turns over like the card. Off: each face is a card of its own.",
            );
            row(ui, "Proxy mark", t, |ui| {
                let mut i = ProxyMark::ALL.iter().position(|m| *m == proxy_mark).unwrap_or(0);
                if craft_ui::segmented(ui, &mut i, &["Off", "Front", "Back"])
                    .on_hover_text("A small PROXY label at the bottom of every card, on its front or on what prints behind it.")
                    .changed()
                {
                    proxy_mark = ProxyMark::ALL.get(i).copied().unwrap_or_default();
                }
            });
            if proxy_mark == ProxyMark::Back && !backs_print {
                note(ui, "Nothing prints on the backs, so there's no mark. Turn on card backs, or put the mark on the front.", t);
            }
        });
        super::walk::section(ui, "marks", "Registration marks", false, |ui| {
            note(ui, "The cutter's sensor finds these marks to line its cuts up with the print.", t);
            row(ui, "Inset", t, |ui| ui.add(mm(&mut l.reg_inset_mm, 0.0..=30.0, 0.1))).on_hover_text("Distance from the paper edge.");
            row(ui, "Thickness", t, |ui| ui.add(mm(&mut l.reg_thickness_mm, 0.3..=2.0, 0.01)));
            row(ui, "Arm length", t, |ui| {
                let mut auto = l.reg_length_mm <= 0.0;
                if ui.checkbox(&mut auto, "Auto").changed() {
                    l.reg_length_mm = if auto { 0.0 } else { doc.layout.as_ref().map_or(20.0, |x| x.marks.length) };
                }
                if !auto {
                    ui.add(mm(&mut l.reg_length_mm, 5.0..=20.0, 0.1));
                }
            });
            row(ui, "Clear space", t, |ui| ui.add(mm(&mut l.reg_clearance_mm, 0.0..=5.0, 0.05))).on_hover_text("White space kept around each mark.");
            row(ui, "Printer margin", t, |ui| ui.add(mm(&mut l.printer_margin_mm, 0.0..=10.0, 0.05))).on_hover_text(match printer_margin {
                Some(m) => format!("The edge your printer can't print on. The printer says {m:.1} mm."),
                None => "The edge your printer can't print on.".to_owned(),
            });
        });
        if l != doc.project.layout
            || cut_lines != doc.project.cut_lines
            || two_sided != doc.project.two_sided_faces
            || proxy_mark != doc.project.proxy_mark
        {
            doc.edit_keyed("layout", now, |p| {
                p.layout = l;
                p.cut_lines = cut_lines;
                p.two_sided_faces = two_sided;
                p.proxy_mark = proxy_mark;
            });
        }
        match &doc.layout {
            Ok(layout) => {
                ui.add_space(space::XS);
                let text = format!(
                    "{} cards per sheet in {}, registration arms {:.1} mm.",
                    layout.per_page(),
                    layout.orientation_label(),
                    layout.marks.length
                );
                note(ui, &text, t);
                for w in &layout.warnings {
                    warning(ui, w, t);
                }
            }
            Err(e) => warning(ui, &e.0, t),
        }
        ui.add_space(space::SM);

        let mut refresh = false;
        let mut changed = false;
        let (has_cards, sheet, two_sided) =
            self.docs.get(self.active).map_or((false, 0, false), |d| (!d.project.cards.is_empty(), d.sheet, d.project.has_two_sided()));
        let (layout_margin, cups_media) = self
            .docs
            .get(self.active)
            .map(|d| (d.project.layout.printer_margin_mm, d.layout.as_ref().map_or("", |l| l.paper.cups_media)))
            .unwrap_or((0.0, ""));
        let mut use_margin: Option<f64> = None;
        let ctx = ui.ctx().clone();
        self.measure_ink(&ctx);
        let measuring = self.jobs.is_running("Measuring ink");
        let ink_pages = self.ink_estimate();
        let cost = self.docs.get(self.active).and_then(|d| crate::cost::run_cost(&d.project, &self.settings.print, ink_pages));
        // The sheets printing the fronts takes, to say if there aren't that many.
        let fronts = self.docs.get(self.active).map(|d| u32::try_from(d.print_range().len()).unwrap_or(u32::MAX));
        // A project cut from a material of its own, not the paper's.
        let project_material = self
            .docs
            .get(self.active)
            .and_then(|d| d.project.cut_material.as_deref())
            .and_then(|id| crate::materials::find(&self.settings.materials, id))
            .map(|m| m.name);
        let print = &mut self.settings.print;
        let printer_before = print.printer.clone();
        let queue = if print.printer.is_empty() {
            self.printers.as_ref().and_then(|p| p.as_ref().ok()).and_then(|p| p.default.clone())
        } else {
            Some(print.printer.clone())
        };
        let info = self.printer_info.as_ref().filter(|(q, _)| Some(q) == queue.as_ref()).map(|(_, i)| i);
        let mut run: Vec<&str> = Vec::new();
        super::walk::section(ui, "printer", "Printer", true, |ui| {
            match &self.printers {
                Some(Ok(p)) => {
                    row(ui, "Printer", t, |ui| {
                        let default = p.default.as_deref().map_or("System default".to_owned(), |d| format!("System default ({d})"));
                        let current = if print.printer.is_empty() { default.clone() } else { print.printer.clone() };
                        combo(ui, "printer", current.clone(), 176.0, |ui| {
                            changed |= ui.selectable_value(&mut print.printer, String::new(), default).changed();
                            for n in &p.names {
                                changed |= ui.selectable_value(&mut print.printer, n.clone(), n).changed();
                            }
                        })
                        .on_hover_text(current);
                        refresh |= craft_ui::icon_button(ui, "rotate-cw", &Tip::new("Look for printers again"), false).clicked();
                    });
                    if p.names.is_empty() {
                        note(ui, "No printers are set up. Add your Epson in the system's printer settings, then look again.", t);
                    }
                }
                Some(Err(e)) => {
                    warning(ui, e, t);
                    refresh |= craft_ui::button_with_icon(ui, Some("rotate-cw"), "Look again", Variant::Secondary).clicked();
                }
                None => note(ui, "Looking for printers…", t),
            }
            if let Some(Ok(info)) = info {
                for a in &info.alerts {
                    warning(ui, a, t);
                }
                if let Some(problem) = info.loaded_problem(cups_media) {
                    warning(ui, &problem, t);
                }
                if let (Some(problem), Some(need)) = (info.margin_problem(layout_margin), info.margin_mm()) {
                    warning(ui, &problem, t);
                    ui.horizontal(|ui| {
                        ui.add_space(16.0 + ui.spacing().item_spacing.x);
                        if craft_ui::button(ui, &format!("Use {need:.1} mm"), Variant::Secondary)
                            .on_hover_text("Set the printer margin under Registration marks to what the printer needs")
                            .clicked()
                        {
                            use_margin = Some((need * 10.0).ceil() / 10.0);
                        }
                    });
                }
                ink_levels(ui, info, t);
            }
            match info {
                Some(Ok(i)) if !i.quality_settable() && i.driver_paper_types => {
                    row(ui, "Quality", t, |ui| note(ui, "Set by the paper type", t));
                }
                _ => {
                    row(ui, "Quality", t, |ui| {
                        let mut i = Quality::ALL.iter().position(|q| *q == print.quality).unwrap_or(0);
                        let labels: Vec<&str> = Quality::ALL.iter().map(|q| q.label()).collect();
                        if craft_ui::segmented(ui, &mut i, &labels).changed() {
                            print.quality = Quality::ALL.get(i).copied().unwrap_or_default();
                            changed = true;
                        }
                    });
                }
            }
            let names = print.paper_names();
            let mut switch_to: Option<String> = None;
            row(ui, "Paper", t, |ui| {
                combo(ui, "paper", print.paper.name.as_str(), 118.0, |ui| {
                    for n in &names {
                        if ui.selectable_label(*n == print.paper.name, n).clicked() && *n != print.paper.name {
                            switch_to = Some(n.clone());
                        }
                    }
                });
                if craft_ui::icon_button(ui, "plus", &Tip::new("Add a paper or card stock"), false).clicked() {
                    run.push("print.add_paper");
                }
                ui.add_enabled_ui(names.len() > 1, |ui| {
                    if craft_ui::icon_button(ui, "trash-2", &Tip::new("Forget this paper"), false).clicked() {
                        run.push("print.remove_paper");
                    }
                });
            });
            if let Some(n) = switch_to {
                changed |= print.switch_paper(&n);
            }
            row(ui, "Name", t, |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut print.paper.name).desired_width(170.0)).changed();
            });
            if print.name_taken(&print.paper.name) {
                warning(ui, "Another paper has this name.", t);
            }
            changed |= paper_type(ui, &mut print.paper, info, t);
            changed |= super::materials::cut_as_row(ui, &mut print.paper, &self.settings.materials, t);
            if let Some(name) = &project_material {
                note(ui, &format!("This project is cut as {name}, its own, in the Cut step."), t);
            }
            changed |= super::stock::paper_rows(ui, &mut print.paper, fronts, t);
            note(ui, "Each paper keeps its own colour settings. Sheets always print at 100%: scaling would move every cut.", t);
        });
        super::walk::section(ui, "color", "Colour", true, |ui| {
            note(ui, &super::measure::status(&print.paper), t);
            ui.horizontal(|ui| {
                if craft_ui::button_with_icon(ui, Some("scan"), "Measure\u{2026}", Variant::Secondary)
                    .on_hover_text("Print a colour chart on this paper, scan it, and set its colour from what the scan shows")
                    .clicked()
                {
                    run.push("print.measure");
                }
                if print.paper.color.measured.is_some()
                    && craft_ui::button(ui, "Forget", Variant::Ghost).on_hover_text("Stop using the measured colour on this paper").clicked()
                {
                    run.push("print.forget_measurement");
                }
            });
            ui.add_space(space::SM);
            let measured = print.paper.color.measured.is_some();
            let c = &mut print.paper.color;
            for (label, v, tip) in [
                ("Brightness", &mut c.brightness, "Inkjets usually print darker than the screen. Raise this to lighten the prints."),
                ("Contrast", &mut c.contrast, "Spreads the darks and lights apart, or brings them together."),
                ("Saturation", &mut c.saturation, "How strong the colours are."),
            ] {
                row(ui, label, t, |ui| {
                    let lim = images::ColorAdjust::LIMIT as f64;
                    let drag = egui::DragValue::new(v)
                        .range(-lim..=lim)
                        .speed(0.5)
                        .max_decimals(0)
                        .custom_formatter(|n, _| if n > 0.0 { format!("+{n:.0}") } else { format!("{n:.0}") });
                    changed |= ui.add(drag).on_hover_text(tip).changed();
                });
            }
            note(
                ui,
                if measured {
                    "Changes to taste, on top of the measurement. They change the printed sheets, not the preview."
                } else {
                    "These change the printed sheets, not the preview."
                },
                t,
            );
            ui.horizontal(|ui| {
                ui.add_enabled_ui(has_cards, |ui| {
                    if craft_ui::button_with_icon(ui, Some("printer"), "Colour test", Variant::Secondary)
                        .on_hover_text("Print the selected card nine ways around these settings, each one labelled, and pick the best")
                        .clicked()
                    {
                        run.push("print.color_test");
                    }
                });
                ui.add_enabled_ui(!print.paper.color.sliders_at_zero(), |ui| {
                    if craft_ui::button_with_icon(ui, Some("rotate-cw"), "Reset", Variant::Ghost).on_hover_text("Set the sliders back to 0").clicked()
                    {
                        run.push("print.reset_color");
                    }
                });
            });
        });
        super::walk::section(ui, "backs", "Card backs", true, |ui| {
            let b = &mut print.backs;
            changed |= ui.checkbox(&mut b.enabled, "Print card backs").changed();
            if !b.enabled && !two_sided {
                note(ui, "Print a back on every card, on the other side of the paper.", t);
                return;
            }
            if !b.enabled {
                note(ui, "The double-faced cards still print their back faces on the back of the sheet. The other cards' backs stay blank.", t);
            }
            ui.add_enabled_ui(b.enabled, |ui| {
                row(ui, "Back", t, |ui| {
                    let mut i = usize::from(b.image.is_some());
                    if craft_ui::segmented(ui, &mut i, &["Standard", "My own"]).changed() {
                        if i == 0 {
                            b.image = None;
                            changed = true;
                        } else {
                            run.push("print.back_image");
                        }
                    }
                });
                if let Some(path) = &b.image {
                    ui.horizontal(|ui| {
                        ui.add_space(LABEL_W + ui.spacing().item_spacing.x);
                        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
                        ui.add(egui::Label::new(RichText::new(name).size(type_size::SMALL).color(t.text_muted)).truncate())
                            .on_hover_text(path.display().to_string());
                        if craft_ui::icon_button(ui, "folder-open", &Tip::new("Choose another image"), false).clicked() {
                            run.push("print.back_image");
                        }
                    });
                }
            });
            if b.enabled && two_sided {
                note(ui, "Double-faced cards get their back face instead.", t);
            }
            row(ui, "Turn paper", t, |ui| {
                let mut i = usize::from(b.flip == Flip::TopToBottom);
                let r = craft_ui::segmented(ui, &mut i, &["Side to side", "Top to bottom"])
                    .on_hover_text("How you turn the printed sheets over to feed them in again: like a book's page, or like a notepad's.");
                if r.changed() {
                    b.flip = if i == 0 { Flip::SideToSide } else { Flip::TopToBottom };
                    changed = true;
                }
            });
            row(ui, "Nudge right", t, |ui| {
                changed |= ui
                    .add(mm(&mut b.nudge_x_mm, -5.0..=5.0, 0.05))
                    .on_hover_text("Moves every back. Use it if the backs come out off-centre.")
                    .changed();
            });
            row(ui, "Nudge down", t, |ui| changed |= ui.add(mm(&mut b.nudge_y_mm, -5.0..=5.0, 0.05)).changed());
            note(ui, "Print the fronts and let them dry. Turn the paper over the way chosen above, put it back in the tray, and print the backs.", t);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(has_cards, |ui| {
                    if craft_ui::button_with_icon(ui, Some("printer"), "Print backs", Variant::Secondary).clicked() {
                        run.push("print.backs");
                    }
                    if craft_ui::button(ui, "This sheet's back", Variant::Ghost)
                        .on_hover_text(format!("Only the back of sheet {}", sheet + 1))
                        .clicked()
                    {
                        run.push("print.backs_sheet");
                    }
                });
            });
        });
        if print.prints_backs(two_sided) {
            let (back_readings, back_fit) = (&mut self.back_readings, self.back_fit);
            super::walk::section(ui, "back_alignment", "Back alignment", false, |ui| {
                note(
                    ui,
                    "If the backs come out off-centre, print the test's front, then its back the way you print card backs. \
                     Read where each cross on the front lands on the grid behind it, against a light or with a pin.",
                    t,
                );
                let row_size = egui::vec2(ui.available_width(), t.density.tool_size());
                ui.allocate_ui_with_layout(row_size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if craft_ui::button_with_icon(ui, Some("printer"), "Front", Variant::Secondary)
                        .on_hover_text("Print the front of the back alignment test")
                        .clicked()
                    {
                        run.push("print.back_test_front");
                    }
                    if craft_ui::button_with_icon(ui, Some("printer"), "Back", Variant::Secondary)
                        .on_hover_text("Print the back of the back alignment test, on the other side of its front")
                        .clicked()
                    {
                        run.push("print.back_test_back");
                    }
                    if craft_ui::icon_button(ui, "file-down", &Tip::new("Save back alignment test as PDF"), false).clicked() {
                        run.push("print.back_test_pdf");
                    }
                });
                let columns = [("Right, mm", "Positive: the cross landed right of zero."), ("Down, mm", "Positive: the cross landed below zero.")];
                readings_table(ui, "back_readings", &backalign::TARGET_NAMES, back_readings, columns, t);
                ui.add_enabled_ui(back_readings.iter().any(|r| *r != (0.0, 0.0)), |ui| {
                    if craft_ui::button(ui, "Apply readings", Variant::Secondary).clicked() {
                        run.push("print.apply_back_readings");
                    }
                });
                if let Some(fit) = back_fit {
                    let spread = fit.spread_mm;
                    if spread > backalign::AGREE_MM {
                        warning(
                            ui,
                            &format!(
                                "The crosses disagree by up to {spread:.2} mm, so the nudge can't line every back up exactly. \
                                 The paper may have gone in at an angle: check the readings, and that the sheet sits straight against the tray's guide."
                            ),
                            t,
                        );
                    } else {
                        note(ui, &format!("The crosses agree to within {spread:.2} mm."), t);
                    }
                }
            });
        }
        craft_ui::section(ui, "cost", "Cost", false, |ui| {
            row(ui, "Sheet price", t, |ui| {
                changed |= ui.add(price(&mut print.paper.price)).on_hover_text(format!("What one sheet of {} costs.", print.paper.name)).changed();
            });
            row(ui, "Ink set price", t, |ui| {
                changed |=
                    ui.add(price(&mut print.ink.set_price)).on_hover_text("What a set of ink costs: a bottle or cartridge of each colour.").changed();
            });
            row(ui, "Set prints", t, |ui| {
                changed |= ui
                    .add(egui::DragValue::new(&mut print.ink.set_pages).range(0..=100_000).speed(10.0).suffix(" pages"))
                    .on_hover_text("The page yield printed on the ink's box.")
                    .changed();
            });
            match cost.and_then(|c| Some((c, c.describe()?))) {
                Some((c, text)) => {
                    let sheets = if c.sheets == 1 { "the 1 sheet".to_owned() } else { format!("all {} sheets", c.sheets) };
                    note(ui, &format!("Printing {sheets}: {text}"), t);
                    if c.ink.is_none() && print.ink.set_price > 0.0 && print.ink.set_pages > 0 {
                        note(
                            ui,
                            if measuring { "Measuring how much ink the images take." } else { "The ink is estimated once the images are measured." },
                            t,
                        );
                    }
                }
                None => note(ui, "Enter what a sheet of this paper and a set of ink cost to see what printing the project costs.", t),
            }
            note(ui, "The ink is an estimate from how much of each image is coloured in, at the yield on the box.", t);
        });
        if changed {
            self.settings_touched(now);
        }
        if let (Some(m), Some(d)) = (use_margin, self.docs.get_mut(self.active)) {
            d.edit(|p| p.layout.printer_margin_mm = m);
        }
        if refresh {
            self.pending.push("print.refresh".into());
        } else if self.settings.print.printer != printer_before {
            self.pending.push("print.refresh_info".into());
        }
        self.pending.extend(run.into_iter().map(Into::into));
        self.sheets_section(ui, t, true);
    }

    /// Every sheet with what's been done to it (printed, back printed, cut), to see where a run
    /// has got and pick it up again. Click a sheet to show it, a box to change it. With
    /// `print`, a run of sheets to print, for after a jam or a break.
    fn sheets_section(&mut self, ui: &mut Ui, t: &Tokens, print: bool) {
        let two_sided = self.doc().is_some_and(|d| d.project.has_two_sided());
        let backs_print = self.settings.print.prints_backs(two_sided);
        let busy = self.jobs.is_running("Printing");
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        let sheets = doc.sheets();
        if sheets == 0 {
            return;
        }
        let backs = backs_print || (0..sheets).any(|s| doc.project.marks(s).back);
        let columns: Vec<MarkColumn> = [
            MarkColumn { name: if backs { "Front" } else { "Printed" }, tip: "Sent to the printer", field: front },
            MarkColumn { name: "Back", tip: "Its back sent to the printer", field: back },
            MarkColumn { name: "Cut", tip: "Cut out on the cutter", field: cut },
        ]
        .into_iter()
        .filter(|c| backs || c.name != "Back")
        .collect();
        let mut run: Option<&'static str> = None;
        craft_ui::section(ui, "sheets", "Sheets", true, |ui| {
            let width = ui.available_width();
            let boxes_left = |r: Rect| r.right() - columns.len() as f32 * MARK_W;
            let (head, _) = ui.allocate_exact_size(vec2(width, 16.0), Sense::hover());
            for (i, c) in columns.iter().enumerate() {
                let x = boxes_left(head) + (i as f32 + 0.5) * MARK_W;
                ui.painter().text(
                    pos2(x, head.center().y),
                    Align2::CENTER_CENTER,
                    c.name,
                    craft_ui::fonts::regular(type_size::CAPTION),
                    t.text_muted,
                );
            }
            let mut toggled: Option<(usize, MarkField)> = None;
            for s in 0..sheets {
                let (rect, resp) = ui.allocate_exact_size(vec2(width, t.control_height()), Sense::click());
                super::access::choice(&resp, doc.sheet == s, &format!("Sheet {}", s + 1));
                if doc.sheet == s {
                    ui.painter().rect_filled(rect, 4.0, t.accent_soft);
                } else if resp.hovered() {
                    ui.painter().rect_filled(rect, 4.0, t.hover);
                }
                ui.painter().text(
                    rect.left_center() + vec2(space::SM, 0.0),
                    Align2::LEFT_CENTER,
                    format!("Sheet {}", s + 1),
                    craft_ui::fonts::regular(type_size::BODY),
                    t.text,
                );
                let mut marks = doc.project.marks(s);
                for (i, c) in columns.iter().enumerate() {
                    let r = Rect::from_min_size(pos2(boxes_left(rect) + i as f32 * MARK_W, rect.top()), vec2(MARK_W, rect.height()));
                    let b = ui.interact(r, ui.id().with(("mark", s, i)), Sense::click());
                    let ticked = *(c.field)(&mut marks);
                    super::access::checkbox(&b, ticked, &format!("Sheet {}: {}", s + 1, c.tip));
                    tick_box(ui, r, ticked, b.hovered(), t);
                    if b.on_hover_text(c.tip).clicked() {
                        toggled = Some((s, c.field));
                    }
                }
                if resp.clicked() {
                    doc.sheet = s;
                }
            }
            if let Some((s, field)) = toggled {
                doc.mark(s..s + 1, |m| {
                    let f = field(m);
                    *f = !*f;
                });
            }
            note(ui, "Ticked as sheets go to the printer and the cutter, and saved with the project. Click a box to change it.", t);
            if !print {
                return;
            }
            ui.add_space(space::SM);
            let r = doc.print_range();
            let (mut from, mut to) = (r.start + 1, r.end);
            row(ui, "Print sheets", t, |ui| {
                let a = ui.add(egui::DragValue::new(&mut from).range(1..=sheets));
                ui.label(RichText::new("to").color(t.text_muted));
                let b = ui.add(egui::DragValue::new(&mut to).range(1..=sheets));
                if a.changed() || b.changed() {
                    // Keep the run the right way round, moving the other end along.
                    if a.changed() {
                        to = to.max(from);
                    } else {
                        from = from.min(to);
                    }
                    doc.range = Some(from - 1..to);
                }
                let rest = doc.rest(backs_print).filter(|rest| *rest != doc.print_range());
                if let Some(rest) = rest
                    && craft_ui::button(ui, "The rest", Variant::Ghost)
                        .on_hover_text(format!("Pick up where you left off: {}", sheets_label(&rest)))
                        .clicked()
                {
                    doc.range = Some(rest);
                }
            });
            ui.horizontal(|ui| {
                ui.add_space(LABEL_W + ui.spacing().item_spacing.x);
                ui.add_enabled_ui(!busy, |ui| {
                    if craft_ui::button_with_icon(ui, Some("printer"), "Fronts", Variant::Secondary).clicked() {
                        run = Some("print.range");
                    }
                    if backs_print && craft_ui::button(ui, "Backs", Variant::Secondary).clicked() {
                        run = Some("print.backs_range");
                    }
                });
            });
        });
        if let Some(c) = run {
            self.pending.push(c.into());
        }
    }

    fn cut_panel(&mut self, ui: &mut Ui, t: &Tokens) {
        let now = ui.input(|i| i.time);
        craft_ui::panel_header(ui, "Cut");
        let mut changed = false;
        let mut refresh = false;
        let designing = self.designing();
        // Cuts are lined up with registration marks for card sheets and designs that print.
        let marks = !designing || self.design_prints();
        if designing {
            self.design_cut_section(ui, t);
            self.weeding_section(ui, t);
            self.layering_section(ui, t);
        }
        craft_ui::section(ui, "cutter", "Cutter", true, |ui| {
            let chosen = self.settings.cutter.clone();
            match &self.cutters {
                _ if self.dry_run => status_line(ui, "info", t.accent, "Dry run: cuts are simulated and nothing is sent to a cutter.", t),
                Some(search) => match search.pick(chosen.as_deref()) {
                    Some(c) => {
                        match c.problem() {
                            Some(e) => {
                                status_line(ui, "triangle-alert", t.warning, &c.label(), t);
                                note(ui, &e.to_string(), t);
                            }
                            None => {
                                status_line(ui, "circle-check", t.success, &c.label(), t);
                                if c.is_bluetooth() {
                                    note(ui, "Paired. It connects when a cut starts, so switch it on first.", t);
                                }
                            }
                        }
                        if let Some(why) = search.why(chosen.as_deref()) {
                            note(ui, why, t);
                        }
                        if let Some(i) = &self.cutter_info {
                            note(ui, &format!("Firmware {}. {}.", i.firmware, i.tools), t);
                        }
                        // More than one found: which to cut with, remembered.
                        if search.found.len() > 1 {
                            let mut pick = c.id();
                            row(ui, "Cut with", t, |ui| {
                                combo(ui, "cutter-choice", c.label(), 170.0, |ui| {
                                    for f in &search.found {
                                        ui.selectable_value(&mut pick, f.id(), f.label());
                                    }
                                })
                            });
                            if pick != c.id() {
                                self.settings.cutter = Some(pick);
                                changed = true;
                            }
                        }
                    }
                    None => {
                        status_line(ui, "triangle-alert", t.warning, "No cutter found.", t);
                        note(
                            ui,
                            "Switch the Cameo on, and connect it with its USB cable or pair it in your system's Bluetooth settings. \
                             It appears here by itself.",
                            t,
                        );
                        if search.bluetooth_off {
                            note(ui, "Bluetooth is off.", t);
                        }
                        for p in &search.problems {
                            note(ui, p, t);
                        }
                    }
                },
                None => note(ui, "Looking for the cutter…", t),
            }
            ui.horizontal(|ui| {
                refresh |= craft_ui::button_with_icon(ui, Some("rotate-cw"), "Look again", Variant::Ghost).clicked();
                ui.checkbox(&mut self.dry_run, "Dry run").on_hover_text("Go through a cut without a cutter, to try the app out.");
            });
            // Card sheets and designs that print are found by their marks.
            if marks {
                changed |= ui
                    .checkbox(&mut self.settings.pause_after_marks, "Wait after reading the marks")
                    .on_hover_text(
                        "To peel off a sticky note covering what's printed beside the bottom-left mark: once the marks are read, \
                         the cutter goes back to the start and waits until you choose Continue.",
                    )
                    .changed();
            }
            ui.add_space(space::XS);
            note(
                ui,
                &format!(
                    "A test cut needs nothing printed: it cuts one card outline {:.0} mm in from the top-left corner of blank paper, \
                     with the blade settings below.",
                    cutpaths::TEST_CUT_INSET_MM
                ),
                t,
            );
            let cutting = self.cutting();
            ui.add_enabled_ui(!cutting, |ui| {
                if craft_ui::button_with_icon(ui, Some("scissors"), "Test cut", Variant::Secondary).on_hover_text("Test cut on blank paper").clicked()
                {
                    self.pending.push("cut.test".into());
                }
            });
        });
        self.material_section(ui, t);
        self.stock_section(ui, t);
        let bleed = self.doc().map(|d| d.project.layout.bleed_mm).unwrap_or_else(|| LayoutSettings::default().bleed_mm);
        let design = self.doc().and_then(|d| d.project.design.clone());
        // The kiss cut, for a sticker sheet or a material that's kiss-cut.
        let material = self.settings.cut_material.as_deref().and_then(|id| crate::materials::find(&self.settings.materials, id));
        let stickers = design.as_ref().and_then(crate::design::sticker::active).is_some_and(|st| st.sheet != crate::design::sticker::Sheet::Through);
        let kiss = match &material {
            Some(m) => (stickers || crate::materials::kiss_cut(&m.id) || m.kiss.is_some()).then(|| format!("Kept with {}.", m.name)),
            None => (stickers || self.settings.cut.kiss != crate::cutter::gpgl::Kiss::default()).then(|| "Kept with the blade settings.".to_owned()),
        };
        let cutting = self.cutting();
        let mut test_kiss = false;
        let s = &mut self.settings.cut;
        super::walk::section(ui, "blade", "Blade", true, |ui| {
            row(ui, "Blade", t, |ui| {
                let mut i = usize::from(!s.autoblade);
                if craft_ui::segmented(ui, &mut i, &["AutoBlade", "Other"]).changed() {
                    s.autoblade = i == 0;
                    changed = true;
                }
            });
            if s.autoblade {
                changed |= row(ui, "Depth", t, |ui| ui.add(egui::DragValue::new(&mut s.depth).range(1..=10).speed(0.05))).changed();
            }
            changed |= row(ui, "Force", t, |ui| ui.add(egui::DragValue::new(&mut s.force).range(1..=33).speed(0.1))).changed();
            changed |= row(ui, "Speed", t, |ui| ui.add(egui::DragValue::new(&mut s.speed).range(1..=30).speed(0.1))).changed();
            changed |= row(ui, "Passes", t, |ui| ui.add(egui::DragValue::new(&mut s.passes).range(1..=5).speed(0.05)))
                .on_hover_text("Cut each outline more than once for thick card stock.")
                .changed();
            row(ui, "Tool holder", t, |ui| {
                let mut i = if s.tool_holder == 2 { 1 } else { 0 };
                if craft_ui::segmented(ui, &mut i, &["1", "2"]).changed() {
                    s.tool_holder = if i == 1 { 2 } else { 1 };
                    changed = true;
                }
            });
            if !designing {
                row(ui, "Mat", t, |ui| {
                    let mut i = Mat::ALL.iter().position(|m| *m == s.mat).unwrap_or(0);
                    if craft_ui::segmented(ui, &mut i, &["12 × 12", "12 × 24", "None"]).changed() {
                        s.mat = Mat::ALL.get(i).copied().unwrap_or_default();
                        changed = true;
                    }
                });
            }
            note(ui, "Test on a spare sheet first. Card stock usually needs more force and two passes.", t);
        });
        if let Some(kept) = kiss {
            let (edited, test) = kiss_section(ui, s, &kept, cutting, t);
            changed |= edited;
            test_kiss = test;
        }
        if let Some(design) = &design {
            changed |= super::design::tools_section(ui, design, s, material.as_ref().map(|m| m.name.as_str()), t);
        }
        // A design that doesn't print is cut from the mat's corner, with no marks to line up with.
        if marks {
            craft_ui::section(ui, "calibration", "Calibration", true, |ui| {
                note(ui, "Moves every cut to match where your printer puts the marks.", t);
                changed |=
                    row(ui, "Across", t, |ui| ui.add(mm(&mut s.offset_x_mm, -5.0..=5.0, 0.01))).on_hover_text("Positive moves cuts right.").changed();
                changed |=
                    row(ui, "Down", t, |ui| ui.add(mm(&mut s.offset_y_mm, -5.0..=5.0, 0.01))).on_hover_text("Positive moves cuts down.").changed();
                let correction = s.correction();
                if correction.has_stretch() {
                    let stretch = Correction { dx: 0.0, dy: 0.0, ..correction };
                    note(ui, &format!("Also corrects for the sheet feed: {}.", calibration::describe(&stretch)), t);
                }
                if correction != Correction::default() && craft_ui::button(ui, "Reset calibration", Variant::Ghost).clicked() {
                    self.pending.push("cut.reset_calibration".into());
                }
                ui.add_space(space::XS);
                note(ui, "To measure, print the calibration sheet and cut it. At each numbered target, read the tick each slit crosses.", t);
                // The icon button is taller than the buttons: centre them all on one line.
                let row_size = egui::vec2(ui.available_width(), t.density.tool_size());
                ui.allocate_ui_with_layout(row_size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if craft_ui::button_with_icon(ui, Some("printer"), "Print", Variant::Secondary).on_hover_text("Print calibration sheet").clicked()
                    {
                        self.pending.push("cut.calibration_print".into());
                    }
                    if craft_ui::button_with_icon(ui, Some("scissors"), "Cut", Variant::Secondary).on_hover_text("Cut calibration sheet").clicked() {
                        self.pending.push("cut.calibration_cut".into());
                    }
                    if craft_ui::icon_button(ui, "file-down", &Tip::new("Save calibration sheet as PDF"), false).clicked() {
                        self.pending.push("cut.calibration_pdf".into());
                    }
                });
                let columns = [("X, mm", "Positive: the slit crossed right of zero."), ("Y, mm", "Positive: the slit crossed below zero.")];
                readings_table(ui, "calibration_readings", &calibration::TARGET_NAMES, &mut self.readings, columns, t);
                ui.add_enabled_ui(self.readings.iter().any(|r| *r != (0.0, 0.0)), |ui| {
                    if craft_ui::button(ui, "Apply readings", Variant::Secondary).clicked() {
                        self.pending.push("cut.apply_readings".into());
                    }
                });
                if let Some(fit) = &self.last_fit {
                    let left = fit.leftover_mm;
                    if left > bleed {
                        warning(
                            ui,
                            &format!(
                                "The targets disagree by up to {left:.2} mm that no correction explains, more than the {bleed:.2} mm bleed. \
                             Cards may show thin white edges. Check the readings, and that the sheet sits flat and square on the mat."
                            ),
                            t,
                        );
                    } else {
                        note(ui, &format!("The targets agree to within {left:.2} mm after correcting, inside the {bleed:.2} mm bleed."), t);
                    }
                }
            });
        }
        craft_ui::section(ui, "advanced", "Advanced", false, |ui| {
            changed |= row(ui, "Blade offset", t, |ui| ui.add(mm(&mut s.blade_offset_mm, 0.0..=2.0, 0.01)))
                .on_hover_text("How far the blade tip trails its axis. 0.9 mm suits standard blades.")
                .changed();
            changed |= row(ui, "Overcut", t, |ui| ui.add(mm(&mut s.overcut_mm, 0.0..=3.0, 0.05)))
                .on_hover_text("Keep cutting past the start so every outline closes.")
                .changed();
            changed |= ui.checkbox(&mut s.track_enhancing, "Track enhancing").on_hover_text("Grip the mat harder for long or heavy media.").changed();
        });
        if changed {
            self.blade_changed();
            self.settings_touched(now);
        }
        if refresh {
            self.pending.push("cut.refresh".into());
        }
        if test_kiss {
            self.pending.push("cut.test_kiss".into());
        }
        if !designing {
            self.texture_section(ui, t);
            self.sheets_section(ui, t, false);
        }
        self.history_section(ui, t);
    }

    /// Textured foil: grooves pressed into foil over the print by a stylus, before the cut.
    fn texture_section(&mut self, ui: &mut Ui, t: &Tokens) {
        let now = ui.input(|i| i.time);
        let preview = self.doc().and_then(|d| self.grooves.peek(d)).map(|p| (p.length_mm, p.grooves));
        let working = self.grooves.working();
        let cutting = self.cutting();
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        let before = doc.project.texture.clone();
        let mut texture = before.clone();
        let paper = self.settings.print.paper.name.clone();
        let job_material = doc.project.cut_material.clone().or_else(|| self.settings.print.paper.material.clone());
        let own_material = doc.project.cut_material.is_some();
        let material_name = |id: &str| crate::materials::find(&self.settings.materials, id).map_or_else(String::new, |m| m.name);
        let cut_as_names: Vec<(Foil, String)> = Foil::ALL.into_iter().map(|f| (f, material_name(f.material()))).collect();
        let stylus = &mut self.settings.stylus;
        let tuned = &mut self.settings.foil_stylus;
        let mut stylus_changed = false;
        let mut press = false;
        let mut test_press = false;
        let mut cut_foil = false;
        let mut cut_as: Option<&'static str> = None;
        super::walk::section(ui, "texture", "Textured foil", before.is_some(), |ui| {
            let mut on = texture.is_some();
            if ui
                .checkbox(&mut on, "Press a texture into foil")
                .on_hover_text("Grooves pressed into foil card stock by a stylus, lined up with the print by the marks.")
                .changed()
            {
                texture = on.then(Texture::default);
            }
            let Some(tx) = &mut texture else {
                note(ui, "Print the sheet, lay foil over it, and the stylus presses grooves into the foil that follow the art.", t);
                return;
            };
            row(ui, "Foil", t, |ui| {
                combo(ui, "texture_foil", tx.foil.label(), 190.0, |ui| {
                    for m in Method::ALL {
                        ui.label(RichText::new(m.heading()).size(type_size::SMALL).color(t.text_muted));
                        for f in Foil::ALL.into_iter().filter(|f| f.method() == m) {
                            ui.selectable_value(&mut tx.foil, f, f.label()).on_hover_text(f.about());
                        }
                    }
                })
                .on_hover_text(tx.foil.about())
            });
            let mut s = texture::stylus_for(tx.foil, stylus, tuned);
            let start = tx.foil.starting_stylus(s.tool_holder);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::XS;
                let looks = [("Gleaming gold", Texture::gleaming_gold()), ("Textured foil", Texture::textured_foil())];
                for (name, look) in looks {
                    let look = tx.with_look(look);
                    let variant = if *tx == look { Variant::Secondary } else { Variant::Ghost };
                    if craft_ui::button(ui, name, variant).clicked() {
                        *tx = look;
                    }
                }
            });
            ui.checkbox(&mut tx.follow_art, "Follow the art's shapes");
            if tx.follow_art {
                row(ui, "Detail", t, |ui| ui.add(egui::DragValue::new(&mut tx.detail).range(1..=10).speed(0.05)))
                    .on_hover_text("1 presses only the strongest edges in the art, 10 nearly all of them.");
            }
            row(ui, "Pattern", t, |ui| {
                combo(ui, "texture_pattern", tx.pattern.label(), 150.0, |ui| {
                    for p in Pattern::ALL {
                        ui.selectable_value(&mut tx.pattern, p, p.label());
                    }
                })
            });
            if tx.pattern != Pattern::None {
                row(ui, "Spacing", t, |ui| ui.add(mm(&mut tx.spacing, 0.6..=6.0, 0.02))).on_hover_text("Between the pattern's lines.");
                if tx.pattern.has_angle() {
                    row(ui, "Angle", t, |ui| ui.add(egui::DragValue::new(&mut tx.angle).range(-180.0..=180.0).speed(0.5).suffix("°")));
                }
            }
            row(ui, "Area", t, |ui| {
                combo(ui, "texture_area", tx.area.label(), 150.0, |ui| {
                    for a in Area::ALL {
                        ui.selectable_value(&mut tx.area, a, a.label());
                    }
                })
            });
            row(ui, "Margin", t, |ui| ui.add(mm(&mut tx.margin, 0.0..=5.0, 0.05))).on_hover_text("Kept clear inside the cut line.");
            match preview {
                Some((length, grooves)) => {
                    let minutes = crate::texture::minutes(length, grooves, s.speed, s.passes);
                    let text = format!(
                        "This sheet: {grooves} grooves, {:.1} m in all, about {} to press.{}",
                        length / 1000.0,
                        if minutes < 1.5 { "a minute".to_owned() } else { format!("{minutes:.0} minutes") },
                        if working { " Working out the changes…" } else { "" }
                    );
                    note(ui, &text, t);
                }
                None if working => note(ui, "Working out the grooves…", t),
                None => {}
            }
            ui.add_space(space::XS);
            let mut changed = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Stylus").size(type_size::SMALL).strong().color(t.text));
                if s != start && craft_ui::icon_button(ui, "undo-2", &Tip::new("Back to this foil's starting settings"), false).clicked() {
                    s = start.clone();
                    changed = true;
                }
            });
            row(ui, "Tool holder", t, |ui| {
                let mut i = usize::from(s.tool_holder == 2);
                if craft_ui::segmented(ui, &mut i, &["1", "2"]).changed() {
                    s.tool_holder = if i == 1 { 2 } else { 1 };
                    changed = true;
                }
            });
            changed |= row(ui, "Force", t, |ui| ui.add(egui::DragValue::new(&mut s.force).range(1..=33).speed(0.1)))
                .on_hover_text(format!(
                    "Enough to dent the foil without tearing it. {} starts at {}: try it on a spare piece first. What you set is kept for this foil.",
                    tx.foil.label(),
                    start.force
                ))
                .changed();
            changed |= row(ui, "Speed", t, |ui| ui.add(egui::DragValue::new(&mut s.speed).range(1..=30).speed(0.1))).changed();
            changed |= row(ui, "Passes", t, |ui| ui.add(egui::DragValue::new(&mut s.passes).range(1..=3).speed(0.05)))
                .on_hover_text("Press each groove more than once for a deeper line.")
                .changed();
            if changed {
                stylus.tool_holder = s.tool_holder;
                texture::tune(tuned, tx.foil, &s);
                stylus_changed = true;
            }
            ui.add_space(space::XS);
            let steps: Vec<String> = tx.foil.steps().iter().enumerate().map(|(i, step)| format!("{}. {step}", i + 1)).collect();
            note(ui, &steps.join("\n"), t);
            // What the cards are cut as: the sheet's paper, or the foil cards on their own.
            let name = cut_as_names.iter().find(|(f, _)| *f == tx.foil).map_or("", |(_, n)| n.as_str());
            let id = tx.foil.material();
            if tx.foil.method() == Method::Sticker {
                note(ui, &format!("The foil cards are cut as {name}."), t);
            } else if job_material.as_deref() != Some(id) && !name.is_empty() {
                note(ui, &format!("With the {} on it, the sheet cuts best as {name}.", tx.foil.label().to_lowercase()), t);
                if craft_ui::button(ui, &format!("Cut as {name}"), Variant::Secondary)
                    .on_hover_text(format!("Cut this project's sheets as {name}. {paper} stays cut as it was for other projects."))
                    .clicked()
                {
                    cut_as = Some(id);
                }
            } else if own_material && !name.is_empty() {
                note(ui, &format!("This project's sheets are cut as {name}, for this project only: {paper} stays cut as it was for others."), t);
            }
            note(
                ui,
                &format!(
                    "A test press presses a {:.0} mm square of the first card's texture into a spare piece, {:.0} mm in from the mat's \
                     top-left corner, with this stylus: no sheet needed.",
                    texture::SWATCH_MM,
                    cutpaths::TEST_CUT_INSET_MM
                ),
                t,
            );
            ui.add_enabled_ui(!cutting, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::XS;
                    test_press = craft_ui::button_with_icon(ui, Some("stamp"), "Test press", Variant::Secondary)
                        .on_hover_text("Press a swatch of the texture into a spare piece")
                        .clicked();
                    press = craft_ui::button_with_icon(ui, Some("stamp"), "Press the texture", Variant::Secondary)
                        .on_hover_text(format!("Press the texture into sheet {}", doc.sheet + 1))
                        .clicked();
                    if tx.foil.method() == Method::Sticker {
                        cut_foil = craft_ui::button_with_icon(ui, Some("scissors"), "Cut the foil cards", Variant::Secondary)
                            .on_hover_text(format!("Cut sheet {}'s cards out of the foil card stock, from the mat's corner", doc.sheet + 1))
                            .clicked();
                    }
                });
            });
        });
        if texture != before {
            doc.edit_keyed("texture", now, |p| p.texture = texture);
        }
        if stylus_changed {
            self.settings_touched(now);
        }
        if press {
            self.pending.push("cut.texture".into());
        }
        if test_press {
            self.pending.push("cut.test_press".into());
        }
        if cut_foil {
            self.pending.push("cut.foil_cards".into());
        }
        if let Some(id) = cut_as {
            self.cut_project_as(Some(id.to_owned()), now);
        }
    }
}
