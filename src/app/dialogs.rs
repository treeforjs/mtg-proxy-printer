//! Home, and the few dialogs: Add cards, Settings, How it works, and the unsaved-changes question.

use egui::{Rect, RichText, Sense, Ui, UiBuilder, vec2};

use craft_ui::tokens::{radius, space, type_size};
use craft_ui::{Tokens, Variant};

use super::{App, IMAGE_EXTENSIONS};

const STEPS: [(&str, &str, &str); 4] = [
    ("layout-grid", "Add cards", "Paste a deck list or a deck link, open a CSV, or search Scryfall. Or add your own images."),
    ("printer", "Print", "Print the sheets at 100% on card stock. Registration marks go in the corners."),
    ("scissors", "Cut", "Stick a sheet on the mat, load it into the Cameo and cut. The cutter finds the marks by itself."),
    ("ruler", "Calibrate once", "If cuts land a little off, print and cut the calibration sheet and enter what you read."),
];

/// A supported link, or a list with at least one card.
fn ready_to_find(text: &str) -> bool {
    use crate::import::{card_list_csv, detect, looks_like_link};
    detect(text).is_some()
        || (!looks_like_link(text) && (card_list_csv(text).is_some_and(|l| !l.cards.is_empty()) || crate::deck::parse(text).total() > 0))
}

fn modal_frame(t: &Tokens) -> egui::Frame {
    egui::Frame::NONE
        .fill(t.surface_raised)
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(egui::CornerRadius::same(radius::XL))
        .inner_margin(egui::Margin::same(space::XL as i8))
        .shadow(egui::Shadow { offset: [0, 8], blur: 32, spread: 0, color: t.shadow })
}

fn title(ui: &mut Ui, text: &str, t: &Tokens) {
    ui.label(RichText::new(text).font(craft_ui::fonts::semibold(ui.ctx(), type_size::TITLE)).color(t.text));
    ui.add_space(space::SM);
}

fn steps(ui: &mut Ui, t: &Tokens) {
    for (i, (icon, head, body)) in STEPS.iter().enumerate() {
        ui.horizontal_top(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 16.0, t.accent_soft);
            craft_ui::icons::paint(ui, Rect::from_center_size(r.center(), vec2(16.0, 16.0)), icon, t.accent_text);
            ui.add_space(space::SM);
            ui.vertical(|ui| {
                ui.label(RichText::new(format!("{}. {head}", i + 1)).font(craft_ui::fonts::medium(ui.ctx(), type_size::BODY)).color(t.text));
                ui.add(egui::Label::new(RichText::new(*body).size(type_size::BODY).color(t.text_muted)).wrap());
            });
        });
        ui.add_space(space::MD);
    }
}

impl App {
    pub(super) fn home_view(&mut self, ui: &mut Ui, body: Rect, t: &Tokens) {
        ui.painter().rect_filled(body, 0.0, t.bg);
        let w = 720.0f32.min(body.width() - 2.0 * space::XXL);
        let area = Rect::from_min_size(egui::pos2(body.center().x - w / 2.0, body.top() + space::XXL), vec2(w, body.height() - 2.0 * space::XXL));
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.label(RichText::new(super::APP_NAME).font(craft_ui::fonts::semibold(ui.ctx(), type_size::HEADING)).color(t.text));
                ui.add_space(space::XS);
                ui.label(
                    RichText::new("Print card proxies on your inkjet and cut them out on a Silhouette Cameo.")
                        .size(type_size::BODY)
                        .color(t.text_muted),
                );
                ui.add_space(space::LG);
                ui.horizontal(|ui| {
                    if craft_ui::button_with_icon(ui, Some("file-plus"), "New project", Variant::Primary).clicked() {
                        self.pending.push("file.new".into());
                    }
                    if craft_ui::button_with_icon(ui, Some("folder-open"), "Open project", Variant::Secondary).clicked() {
                        self.pending.push("file.open".into());
                    }
                });
                ui.add_space(space::XL);
                ui.columns(2, |cols| {
                    if let [left, right] = cols {
                        left.label(RichText::new("Recent").font(craft_ui::fonts::semibold(left.ctx(), type_size::TITLE)).color(t.text));
                        left.add_space(space::SM);
                        if self.settings.recent.is_empty() {
                            left.label(RichText::new("Projects you save show up here.").size(type_size::BODY).color(t.text_muted));
                        }
                        let mut open = None;
                        for (i, p) in self.settings.recent.iter().enumerate() {
                            let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                            let (r, resp) = left.allocate_exact_size(vec2(left.available_width(), 40.0), Sense::click());
                            if resp.hovered() {
                                left.painter().rect_filled(r, 4.0, t.hover);
                            }
                            left.painter().text(
                                r.left_top() + vec2(space::SM, 4.0),
                                egui::Align2::LEFT_TOP,
                                name,
                                craft_ui::fonts::medium(left.ctx(), type_size::BODY),
                                t.text,
                            );
                            left.painter().text(
                                r.left_bottom() + vec2(space::SM, -4.0),
                                egui::Align2::LEFT_BOTTOM,
                                p.parent().map(|d| d.display().to_string()).unwrap_or_default(),
                                craft_ui::fonts::regular(type_size::SMALL),
                                t.text_muted,
                            );
                            if resp.clicked() {
                                open = Some(i);
                            }
                        }
                        if let Some(i) = open {
                            self.pending.push(format!("recent.{i}"));
                        }
                        right.label(RichText::new("How it works").font(craft_ui::fonts::semibold(right.ctx(), type_size::TITLE)).color(t.text));
                        right.add_space(space::SM);
                        steps(right, t);
                    }
                });
            });
        });
    }

    pub(super) fn dialogs(&mut self, ctx: &egui::Context, t: &Tokens) {
        self.add_cards_dialog(ctx, t);
        if self.settings_open {
            let r = egui::Modal::new(egui::Id::new("settings")).frame(modal_frame(t)).show(ctx, |ui| {
                ui.set_width(420.0);
                title(ui, "Settings", t);
                let mut changed = false;
                craft_ui::section(ui, "settings-appearance", "Appearance", true, |ui| {
                    changed |= craft_ui::appearance_settings(ui, &mut self.settings.theme);
                });
                craft_ui::section(ui, "settings-images", "Card images", true, |ui| {
                    let dir = crate::paths::cache_dir();
                    ui.label(
                        RichText::new(format!(
                            "Downloaded and prepared images are kept in {}. Deleting that folder is safe; images download again when needed.",
                            dir.map(|d| d.display().to_string()).unwrap_or_else(|| "your cache folder".into())
                        ))
                        .size(type_size::SMALL)
                        .color(t.text_muted),
                    );
                });
                ui.add_space(space::MD);
                let mut close = false;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = craft_ui::button(ui, "Done", Variant::Primary).clicked();
                });
                (changed, close)
            });
            let (changed, close) = r.inner;
            if changed {
                let now = ctx.input(|i| i.time);
                self.settings_touched(now);
            }
            if close || r.should_close() {
                self.settings_open = false;
            }
        }
        if self.help_open {
            let r = egui::Modal::new(egui::Id::new("help")).frame(modal_frame(t)).show(ctx, |ui| {
                ui.set_width(460.0);
                title(ui, "How print and cut works", t);
                steps(ui, t);
                ui.label(
                    RichText::new("On Linux the cutter needs the udev rule from the packaging folder so you can use it without root.")
                        .size(type_size::SMALL)
                        .color(t.text_muted),
                );
                ui.add_space(space::MD);
                let mut close = false;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = craft_ui::button(ui, "Done", Variant::Primary).clicked()
                });
                close
            });
            if r.inner || r.should_close() {
                self.help_open = false;
            }
        }
        if self.confirm_quit {
            let unsaved: Vec<String> = self.docs.iter().filter(|d| d.dirty).map(|d| d.title()).collect();
            let r = egui::Modal::new(egui::Id::new("quit")).frame(modal_frame(t)).show(ctx, |ui| {
                ui.set_width(400.0);
                title(ui, "Save changes before closing?", t);
                ui.label(
                    RichText::new(format!("Unsaved: {}. Changes you don't save are lost.", unsaved.join(", ")))
                        .size(type_size::BODY)
                        .color(t.text_muted),
                );
                ui.add_space(space::LG);
                let mut choice = None;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if craft_ui::button(ui, "Save", Variant::Primary).clicked() {
                        choice = Some(0);
                    }
                    if craft_ui::button(ui, "Close without saving", Variant::Danger).clicked() {
                        choice = Some(1);
                    }
                    if craft_ui::button(ui, "Cancel", Variant::Secondary).clicked() {
                        choice = Some(2);
                    }
                });
                choice
            });
            match r.inner {
                Some(0) => {
                    self.confirm_quit = false;
                    // Save what has a file; the rest asks where.
                    let mut asked = false;
                    for i in 0..self.docs.len() {
                        let Some(d) = self.docs.get_mut(i) else { continue };
                        if !d.dirty {
                            continue;
                        }
                        match d.path.clone() {
                            Some(p) => {
                                if let Err(e) = d.save_to(&p) {
                                    self.toasts.push(craft_ui::Toast::error(e.to_string()));
                                }
                            }
                            None if !asked => {
                                self.active = i;
                                self.home = false;
                                self.save_as(ctx, false);
                                asked = true;
                            }
                            None => {}
                        }
                    }
                    if !asked && self.docs.iter().all(|d| !d.dirty) {
                        self.allow_quit = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                Some(1) => {
                    self.allow_quit = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Some(_) => self.confirm_quit = false,
                None if r.should_close() => self.confirm_quit = false,
                None => {}
            }
        }
    }

    fn add_cards_dialog(&mut self, ctx: &egui::Context, t: &Tokens) {
        let Some(dlg) = &mut self.add_dialog else { return };
        let busy = self.jobs.is_running("Finding cards");
        let progress = self.jobs.running.iter().find(|r| r.label == "Finding cards").map(|r| (r.text.clone(), r.fraction));
        let r = egui::Modal::new(egui::Id::new("add-cards")).frame(modal_frame(t)).show(ctx, |ui| {
            ui.set_width(520.0);
            title(ui, "Add cards", t);
            ui.label(
                RichText::new(
                    "Paste a deck list, one card per line, a CSV card list, or a link to a deck on Moxfield, Archidekt, \
                     MTGGoldfish, Deckstats, TappedOut, AetherHub or Scryfall, or a Cube Cobra cube.",
                )
                .size(type_size::BODY)
                .color(t.text_muted),
            );
            ui.add_space(space::SM);
            let edit = egui::TextEdit::multiline(&mut dlg.text)
                .font(egui::TextStyle::Monospace)
                .hint_text("4 Lightning Bolt\n1 Sol Ring (C21) 263\n2 Counterspell\n\nor https://www.moxfield.com/decks/…")
                .desired_rows(12)
                .desired_width(f32::INFINITY)
                .interactive(!busy);
            let resp = egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| ui.add(edit)).inner;
            if !busy && dlg.text.is_empty() {
                resp.request_focus();
            }
            ui.add_space(space::SM);
            if let Some((text, fraction)) = &progress {
                ui.horizontal(|ui| {
                    match fraction {
                        Some(f) => ui.add(egui::ProgressBar::new(*f).desired_width(160.0).desired_height(6.0)),
                        None => ui.add(egui::Spinner::new().size(14.0)),
                    };
                    ui.label(RichText::new(text).size(type_size::SMALL).color(t.text_muted));
                });
            } else if let Some(link) = crate::import::detect(&dlg.text) {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    craft_ui::icons::paint(ui, r, "circle-check", t.success);
                    let text = format!("{} link. Find cards downloads the list.", link.describe());
                    ui.label(RichText::new(text).size(type_size::SMALL).color(t.text_muted));
                });
            } else if crate::import::looks_like_link(&dlg.text) {
                super::inspector::warning(ui, crate::import::UNSUPPORTED_LINK, t);
            } else if let Some(list) = crate::import::card_list_csv(&dlg.text) {
                let n: u32 = list.cards.iter().map(|c| c.count).sum();
                let text = if n == 0 { "That CSV list has no cards in it yet.".to_owned() } else { format!("CSV card list: {n} cards") };
                ui.label(RichText::new(text).size(type_size::SMALL).color(t.text_muted));
            } else {
                let parsed = crate::deck::parse(&dlg.text);
                let n = parsed.total();
                let summary = match (n, parsed.skipped.len()) {
                    (0, _) => "Card images are downloaded from Scryfall and kept for next time.".to_owned(),
                    (n, 0) => format!("{n} cards"),
                    (n, s) => format!("{n} cards; {s} lines aren't cards and will be skipped"),
                };
                ui.label(RichText::new(summary).size(type_size::SMALL).color(t.text_muted));
            }
            ui.add_space(space::MD);
            let mut action = None;
            ui.horizontal(|ui| {
                if craft_ui::button_with_icon(ui, Some("folder-open"), "Open a list", Variant::Ghost)
                    .on_hover_text(format!("Choose a card list file ({})", crate::import::LIST_EXTENSIONS.join(", ")))
                    .clicked()
                {
                    action = Some("file");
                }
                if craft_ui::button_with_icon(ui, Some("image-plus"), "Add images", Variant::Ghost)
                    .on_hover_text(format!("Choose image files ({})", IMAGE_EXTENSIONS.join(", ")))
                    .clicked()
                {
                    action = Some("images");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if busy {
                        if craft_ui::button(ui, "Stop", Variant::Secondary).clicked() {
                            action = Some("stop");
                        }
                    } else {
                        let ready = ready_to_find(&dlg.text);
                        ui.add_enabled_ui(ready, |ui| {
                            if craft_ui::button(ui, "Find cards", Variant::Primary).clicked() {
                                action = Some("find");
                            }
                        });
                        if craft_ui::button(ui, "Cancel", Variant::Secondary).clicked() {
                            action = Some("cancel");
                        }
                    }
                });
            });
            if !busy && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter)) {
                action = Some("find");
            }
            action
        });
        let action = r.inner.or_else(|| (r.should_close() && !busy).then_some("cancel"));
        match action {
            Some("find") => {
                let (doc, text) = (dlg.doc, dlg.text.clone());
                if ready_to_find(&text) {
                    self.find_cards(ctx, doc, text);
                }
            }
            Some("stop") => {
                if let Some(r) = self.jobs.running.iter().find(|r| r.label == "Finding cards") {
                    self.jobs.cancel(r.id);
                }
            }
            Some("images") => {
                self.add_dialog = None;
                self.pending.push("cards.add_images".into());
            }
            Some("file") => {
                self.add_dialog = None;
                self.pending.push("cards.import_file".into());
            }
            Some("cancel") => self.add_dialog = None,
            _ => {}
        }
    }
}
