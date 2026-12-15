//! The Make a card dialog: a playtest card's name, mana cost, type line and text, with a
//! preview of the card as it will print.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{RichText, vec2};

use craft_ui::tokens::{radius, space, type_size};
use craft_ui::{Tip, Toast, Tokens, Variant};

use super::dialogs::{modal_frame, title};
use super::jobs::DialogPurpose;
use super::{App, IMAGE_EXTENSIONS};
use crate::playtest::{self, PlaytestCard};
use crate::project::CardEntry;

/// The preview's resolution: enough to read on screen, quick to draw as you type.
const PREVIEW_DPI: f64 = 110.0;
const PREVIEW_W: f32 = 230.0;

/// A playtest card being made or changed.
pub(super) struct MakeCard {
    pub doc: u64,
    pub card: PlaytestCard,
    pub copies: u32,
    /// The entry being changed, or None for a new card.
    pub editing: Option<usize>,
    /// The art, opened once: its path, and the picture or why it wouldn't open.
    art: Option<(PathBuf, Result<Arc<image::RgbaImage>, String>)>,
    /// The preview, and what it shows.
    preview: Option<(String, egui::TextureHandle)>,
}

impl MakeCard {
    pub fn new(doc: u64, card: PlaytestCard, copies: u32, editing: Option<usize>) -> Self {
        MakeCard { doc, card, copies, editing, art: None, preview: None }
    }

    /// The art, opened if it's changed.
    fn art(&mut self) -> Option<Result<Arc<image::RgbaImage>, String>> {
        let path = self.card.art.clone()?;
        if self.art.as_ref().is_none_or(|(p, _)| *p != path) {
            self.art = Some((path.clone(), playtest::load_art(&path).map(Arc::new)));
        }
        self.art.as_ref().map(|(_, a)| a.clone())
    }
}

/// One labelled line of the form.
fn field(ui: &mut egui::Ui, label: &str, value: &mut String, hint: &str, t: &Tokens) {
    let label = ui.label(RichText::new(label).size(type_size::SMALL).color(t.text_muted));
    ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(f32::INFINITY)).labelled_by(label.id);
    ui.add_space(space::XS);
}

fn text_field(ui: &mut egui::Ui, label: &str, value: &mut String, hint: &str, rows: usize, t: &Tokens) {
    let label = ui.label(RichText::new(label).size(type_size::SMALL).color(t.text_muted));
    ui.add(egui::TextEdit::multiline(value).hint_text(hint).desired_rows(rows).desired_width(f32::INFINITY)).labelled_by(label.id);
    ui.add_space(space::XS);
}

impl App {
    /// Open the Make a card dialog: for a new card, or with `editing` to change that entry.
    pub(super) fn open_make_card(&mut self, editing: bool) {
        let Some(d) = self.doc() else { return };
        let existing = d.selected.filter(|_| editing).and_then(|i| d.project.cards.get(i).and_then(|c| Some((i, c.playtest.clone()?, c.copies))));
        self.make_card = Some(match existing {
            Some((i, card, copies)) => MakeCard::new(d.id, card, copies, Some(i)),
            None if editing => return,
            None => MakeCard::new(d.id, PlaytestCard::default(), 1, None),
        });
    }

    /// The card size of the project a card is being made for, in mm.
    fn card_mm(&self, doc: u64) -> (f64, f64) {
        let key = self.docs.iter().find(|d| d.id == doc).map(|d| d.project.layout.card.clone()).unwrap_or_default();
        crate::layout::card_size(&key).map_or((63.0, 88.0), |c| (c.width, c.height))
    }

    pub(super) fn make_card_dialog(&mut self, ctx: &egui::Context, t: &Tokens) {
        let Some(mut dlg) = self.make_card.take() else { return };
        if !self.docs.iter().any(|d| d.id == dlg.doc) {
            return;
        }
        let size = self.card_mm(dlg.doc);
        let mut action = None;
        let mut choose_art = false;
        let r = egui::Modal::new(egui::Id::new("make-card")).frame(modal_frame(t)).show(ctx, |ui| {
            ui.set_width(640.0);
            title(ui, if dlg.editing.is_some() { "Change playtest card" } else { "Make a playtest card" }, t);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(640.0 - PREVIEW_W - space::LG);
                    field(ui, "Name", &mut dlg.card.name, "Grove Keeper", t);
                    field(ui, "Mana cost", &mut dlg.card.cost, "{1}{G}, or 1G", t);
                    field(ui, "Type", &mut dlg.card.type_line, "Creature \u{2014} Elf Druid", t);
                    text_field(ui, "Rules text", &mut dlg.card.text, "{T}: Add {G}.\nA new line starts a new paragraph.", 5, t);
                    text_field(ui, "Flavor text", &mut dlg.card.flavor, "", 2, t);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(110.0);
                            field(ui, "Power/toughness", &mut dlg.card.pt, "1/2", t);
                        });
                        ui.add_space(space::MD);
                        ui.vertical(|ui| {
                            let label = ui.label(RichText::new("Copies").size(type_size::SMALL).color(t.text_muted));
                            ui.add(egui::DragValue::new(&mut dlg.copies).range(1..=crate::deck::MAX_COPIES).speed(0.1).suffix("\u{d7}"))
                                .labelled_by(label.id);
                        });
                    });
                    ui.label(RichText::new("Art").size(type_size::SMALL).color(t.text_muted));
                    ui.horizontal(|ui| {
                        if craft_ui::button_with_icon(ui, Some("image"), "Choose art\u{2026}", Variant::Secondary).clicked() {
                            choose_art = true;
                        }
                        if let Some(path) = dlg.card.art.clone() {
                            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            ui.label(RichText::new(name).size(type_size::SMALL).color(t.text));
                            if craft_ui::icon_button(ui, "x", &Tip::new("No art"), false).clicked() {
                                dlg.card.art = None;
                            }
                        }
                    });
                    if let Some(Err(e)) = dlg.art() {
                        ui.label(RichText::new(e).size(type_size::SMALL).color(t.danger));
                    }
                });
                ui.add_space(space::LG);
                ui.vertical(|ui| {
                    ui.set_width(PREVIEW_W);
                    let shown = format!("{:?}{size:?}", dlg.card);
                    if dlg.preview.as_ref().is_none_or(|(s, _)| *s != shown) {
                        let art = dlg.art().and_then(Result::ok);
                        if let Ok(img) = dlg.card.render(size, PREVIEW_DPI, art.as_deref()) {
                            let pixels = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                            let texture = ui.ctx().load_texture("playtest-preview", pixels, egui::TextureOptions::LINEAR);
                            dlg.preview = Some((shown, texture));
                        }
                    }
                    if let Some((_, texture)) = &dlg.preview {
                        let h = PREVIEW_W * (size.1 / size.0) as f32;
                        ui.add(egui::Image::new((texture.id(), vec2(PREVIEW_W, h))).corner_radius(radius::MD));
                    }
                    ui.add_space(space::XS);
                    ui.label(RichText::new("Every playtest card says so at the bottom.").size(type_size::SMALL).color(t.text_muted));
                });
            });
            ui.add_space(space::MD);
            let ready = !dlg.card.name.trim().is_empty();
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(ready, |ui| {
                        let label = if dlg.editing.is_some() { "Save card" } else { "Add card" };
                        if craft_ui::button(ui, label, Variant::Primary).clicked() {
                            action = Some(true);
                        }
                    });
                    if craft_ui::button(ui, "Cancel", Variant::Secondary).clicked() {
                        action = Some(false);
                    }
                });
            });
        });
        if choose_art {
            self.jobs.dialog(ctx, DialogPurpose::PlaytestArt, || {
                rfd::FileDialog::new().set_title("Choose the card's art").add_filter("Images", &IMAGE_EXTENSIONS).pick_file().into_iter().collect()
            });
        }
        match action {
            Some(true) => self.finish_make_card(dlg, ctx.input(|i| i.time)),
            Some(false) => {}
            None if r.should_close() => {}
            None => self.make_card = Some(dlg),
        }
    }

    /// Draw the card at print resolution and add it to its project, or put it in place of the
    /// card it changes.
    fn finish_make_card(&mut self, dlg: MakeCard, now: f64) {
        let size = self.card_mm(dlg.doc);
        let saved =
            playtest::dir().ok_or_else(|| "There\u{2019}s no folder to keep the card in.".to_owned()).and_then(|dir| dlg.card.save(size, &dir));
        let image = match saved {
            Ok(image) => image,
            Err(e) => {
                self.toasts.push(Toast::error(e));
                self.make_card = Some(dlg);
                return;
            }
        };
        let entry = dlg.card.entry(image, dlg.copies);
        let name = entry.name.clone();
        match dlg.editing {
            Some(i) => {
                let Some(d) = self.doc_by_id(dlg.doc) else { return };
                d.edit(|p| {
                    if let Some(c) = p.cards.get_mut(i) {
                        // A low-ink copy's card keeps its printing, which pairs a card's faces.
                        *c = CardEntry { set: c.set.take(), number: c.number.take(), token: c.token, ..entry };
                    }
                });
                self.toasts.push(Toast::undo(format!("Changed {name}")));
            }
            None => {
                let copies = entry.copies as usize;
                self.add_entries(dlg.doc, vec![entry], now);
                let what = if copies == 1 { name } else { format!("{copies} {name}") };
                self.toasts.push(Toast::undo(format!("Added {what}")));
            }
        }
    }

    /// The art the Make a card dialog's Choose art button picked.
    pub(super) fn playtest_art_chosen(&mut self, path: PathBuf) {
        if let Some(dlg) = &mut self.make_card {
            dlg.card.art = Some(path);
        }
    }
}
