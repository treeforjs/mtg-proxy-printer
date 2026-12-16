//! Home, and the few dialogs: Add cards, Export card list, Settings, How it works, and the
//! unsaved-changes question.

use egui::{Rect, RichText, Sense, Ui, UiBuilder, vec2};

use craft_ui::tokens::{radius, space, type_size};
use craft_ui::{Tokens, Variant};

use super::jobs::DialogPurpose;
use super::thumbs::{Thumb, Thumbs};
use super::{App, IMAGE_EXTENSIONS};
use crate::export::{CardList, ListFormat};
use crate::import::{CubeProfile, Link};

const STEPS: [(&str, &str, &str); 4] = [
    ("layout-grid", "Add cards", "Paste a deck list or a deck link, open a CSV, or search Scryfall. Or add your own images."),
    ("printer", "Print", "Print the sheets at 100% on card stock. Registration marks go in the corners."),
    ("scissors", "Cut", "Stick a sheet on the mat, load it into the Cameo and cut. The cutter finds the marks by itself."),
    ("ruler", "Calibrate once", "If cuts land a little off, print and cut the calibration sheet and enter what you read."),
];

/// A supported link, or a list with at least one card.
pub(super) fn ready_to_find(text: &str) -> bool {
    use crate::import::{card_list_csv, detect, looks_like_link};
    detect(text).is_some()
        || (!looks_like_link(text) && (card_list_csv(text).is_some_and(|l| !l.cards.is_empty()) || crate::deck::parse(text).total() > 0))
}

const CUBE_ROW_H: f32 = 60.0;

/// A Cube Cobra profile's cubes as rows; the link of the one clicked.
fn cube_choices(ui: &mut Ui, profile: &CubeProfile, thumbs: &mut Thumbs, t: &Tokens) -> Option<String> {
    ui.label(RichText::new(profile.heading()).size(type_size::SMALL).strong().color(t.text));
    if profile.cubes.is_empty() {
        ui.label(RichText::new("This profile has no public cubes.").size(type_size::SMALL).color(t.text_muted));
        return None;
    }
    ui.add_space(space::XS);
    let dir = crate::scryfall::previews_dir();
    let mut picked = None;
    egui::ScrollArea::vertical().id_salt("cubes").max_height(CUBE_ROW_H * 4.0).show(ui, |ui| {
        for cube in &profile.cubes {
            let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), CUBE_ROW_H), Sense::click());
            super::access::button(&resp, &format!("Import {}, {}", cube.name, super::plural(cube.cards as usize, "card")));
            let painter = ui.painter().clone();
            if resp.hovered() {
                painter.rect_filled(row, egui::CornerRadius::same(radius::MD), t.hover);
            }
            let art = Rect::from_min_size(row.min + vec2(6.0, 6.0), vec2(66.0, CUBE_ROW_H - 12.0));
            let rounding = egui::CornerRadius::same(radius::SM);
            let thumb = match (cube.art_url(), &dir, &cube.art) {
                (Some(url), Some(dir), Some(id)) => thumbs.get_remote(&url, &dir.join(format!("art-{id}.jpg"))),
                _ => &Thumb::Failed,
            };
            match thumb {
                Thumb::Ready { texture, .. } => {
                    egui::Image::from_texture(texture).corner_radius(rounding).paint_at(ui, art);
                }
                Thumb::Loading => {
                    painter.rect_filled(art, rounding, t.hover);
                    egui::Spinner::new().size(14.0).paint_at(ui, Rect::from_center_size(art.center(), vec2(14.0, 14.0)));
                }
                Thumb::Failed => {
                    painter.rect_filled(art, rounding, t.hover);
                    craft_ui::icons::paint(ui, Rect::from_center_size(art.center(), vec2(18.0, 18.0)), "layers", t.text_muted);
                }
            }
            let text_left = art.right() + space::MD;
            let text_w = (row.right() - 36.0 - text_left).max(40.0);
            let name = painter.layout(cube.name.clone(), craft_ui::fonts::medium(ui.ctx(), type_size::BODY), t.text, text_w);
            let cards = if cube.cards == 1 { "1 card".to_owned() } else { format!("{} cards", cube.cards) };
            let detail = if cube.category.is_empty() { cards } else { format!("{cards}  \u{b7}  {}", cube.category) };
            let detail = painter.layout_no_wrap(detail, craft_ui::fonts::regular(type_size::SMALL), t.text_muted);
            let top = row.center().y - (name.size().y + 2.0 + detail.size().y) / 2.0;
            let detail_top = top + name.size().y + 2.0;
            painter.galley(egui::pos2(text_left, top), name, t.text);
            painter.galley(egui::pos2(text_left, detail_top), detail, t.text_muted);
            let chevron = Rect::from_center_size(egui::pos2(row.right() - 18.0, row.center().y), vec2(16.0, 16.0));
            craft_ui::icons::paint(ui, chevron, "chevron-right", if resp.hovered() { t.accent } else { t.text_muted });
            if resp.on_hover_text(format!("Import {}", cube.name)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                picked = Some(cube.link());
            }
        }
    });
    if profile.more {
        ui.label(
            RichText::new("The profile has more cubes than these. To import one of those, paste its link.")
                .size(type_size::SMALL)
                .color(t.text_muted),
        );
    }
    picked
}

pub(super) fn modal_frame(t: &Tokens) -> egui::Frame {
    egui::Frame::NONE
        .fill(t.surface_raised)
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(egui::CornerRadius::same(radius::XL))
        .inner_margin(egui::Margin::same(space::XL as i8))
        .shadow(egui::Shadow { offset: [0, 8], blur: 32, spread: 0, color: t.shadow })
}

pub(super) fn title(ui: &mut Ui, text: &str, t: &Tokens) {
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
                    if craft_ui::button_with_icon(ui, Some("shapes"), "New design", Variant::Secondary)
                        .on_hover_text("Shapes of your own to cut: paper crafts, vinyl, iron-on and stickers")
                        .clicked()
                    {
                        self.pending.push("file.new_design".into());
                    }
                    if craft_ui::button_with_icon(ui, Some("folder-open"), "Open project", Variant::Secondary).clicked() {
                        self.pending.push("file.open".into());
                    }
                });
                ui.add_space(space::XL);
                if let Some(steps) = self.setup_steps() {
                    self.checklist(ui, &steps, t);
                    ui.add_space(space::XL);
                }
                self.running_low(ui, t);
                self.recent_jobs(ui, t);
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
                            super::access::button(&resp, &format!("Open {name}"));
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
                        let keys = craft_ui::button_with_icon(right, Some("keyboard"), "Keyboard shortcuts", Variant::Ghost);
                        let shortcut = super::shortcut_text("help.shortcuts");
                        let tip = craft_ui::Tip::new("Every key, in one list").shortcut(&shortcut);
                        if craft_ui::with_tip(keys, &tip).clicked() {
                            self.pending.push("help.shortcuts".into());
                        }
                        let walk = craft_ui::button_with_icon(right, Some("list"), "Set up the cutter and printer", Variant::Ghost);
                        let tip = craft_ui::Tip::new("The hardware checklist a step at a time");
                        if craft_ui::with_tip(walk, &tip).clicked() {
                            self.pending.push("help.walkthrough".into());
                        }
                    }
                });
                super::keyboard::follow_focus(ui);
            });
        });
    }

    /// The setup checklist: each step with a tick once it's done, and a button for the next
    /// thing to do.
    fn checklist(&mut self, ui: &mut Ui, steps: &[super::setup::Step], t: &Tokens) {
        let done = steps.iter().filter(|s| s.done).count();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Getting set up").font(craft_ui::fonts::semibold(ui.ctx(), type_size::TITLE)).color(t.text));
            ui.label(RichText::new(format!("{done} of {} done", steps.len())).size(type_size::SMALL).color(t.text_muted));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if craft_ui::button(ui, "Hide", Variant::Ghost).on_hover_text("Hide the setup checklist").clicked() {
                    self.pending.push("app.hide_setup".into());
                }
                let walk = craft_ui::button_with_icon(ui, Some("list"), "Set up the cutter and printer", Variant::Secondary);
                let tip = craft_ui::Tip::new("The hardware checklist a step at a time, with what to do and what to write down");
                if craft_ui::with_tip(walk, &tip).clicked() {
                    self.pending.push("help.walkthrough".into());
                }
            });
        });
        ui.add_space(space::SM);
        egui::Frame::new()
            .fill(t.surface)
            .stroke(egui::Stroke::new(1.0, t.border))
            .corner_radius(egui::CornerRadius::same(craft_ui::tokens::radius::LG))
            .inner_margin(egui::Margin::same(space::MD as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (i, step) in steps.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(space::SM);
                    }
                    ui.horizontal_top(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                        if step.done {
                            craft_ui::icons::paint(ui, r, "circle-check", t.success);
                        } else {
                            ui.painter().circle_stroke(r.center(), 8.0, egui::Stroke::new(1.5, t.text_muted));
                        }
                        ui.add_space(space::XS);
                        let button_w = if step.done || step.action.is_none() { 0.0 } else { 120.0 };
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - button_w).max(120.0));
                            let colour = if step.done { t.text_muted } else { t.text };
                            ui.label(RichText::new(step.title).font(craft_ui::fonts::medium(ui.ctx(), type_size::BODY)).color(colour));
                            ui.add(egui::Label::new(RichText::new(&step.detail).size(type_size::SMALL).color(t.text_muted)).wrap());
                        });
                        if let (false, Some((label, command, enabled))) = (step.done, step.action) {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                                ui.add_enabled_ui(enabled, |ui| {
                                    if craft_ui::button(ui, label, Variant::Secondary).clicked() {
                                        self.pending.push(command.into());
                                    }
                                });
                            });
                        }
                    });
                }
            });
    }

    /// Settings › Appearance: the size of the text, and of everything with it.
    fn text_size(&mut self, ui: &mut Ui, t: &Tokens) {
        let zoom = ui.ctx().zoom_factor();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Text size").color(t.text_muted));
            ui.add_space(space::LG);
            let tip = |name, id| (name, super::shortcut_text(id), id);
            let (smaller, larger) = (tip("Smaller text", "app.text_smaller"), tip("Larger text", "app.text_larger"));
            if craft_ui::icon_button(ui, "minus", &craft_ui::Tip::new(smaller.0).shortcut(&smaller.1), false).clicked() {
                self.pending.push(smaller.2.into());
            }
            ui.label(RichText::new(format!("{:.0}%", zoom * 100.0)).color(t.text));
            if craft_ui::icon_button(ui, "plus", &craft_ui::Tip::new(larger.0).shortcut(&larger.1), false).clicked() {
                self.pending.push(larger.2.into());
            }
            if (zoom - 1.0).abs() > 0.01 && craft_ui::button(ui, "Usual size", Variant::Ghost).clicked() {
                self.pending.push("app.text_usual".into());
            }
        });
    }

    pub(super) fn dialogs(&mut self, ctx: &egui::Context, t: &Tokens) {
        self.history_window(ctx, t);
        self.add_cards_dialog(ctx, t);
        self.export_dialog(ctx, t);
        self.export_design_dialog(ctx, t);
        self.list_dialog(ctx, t);
        self.scan_drawing_dialog(ctx, t);
        self.pdf_page_dialog(ctx, t);
        self.combine_dialog(ctx, t);
        self.deck_changes_dialog(ctx, t);
        self.make_card_dialog(ctx, t);
        self.updates_dialog(ctx, t);
        self.offline_dialog(ctx, t);
        self.measure_dialog(ctx, t);
        self.shortcuts_dialog(ctx, t);
        if self.settings_open {
            let mut check_now = false;
            let mut offline = false;
            let r = egui::Modal::new(egui::Id::new("settings")).frame(modal_frame(t)).show(ctx, |ui| {
                ui.set_width(420.0);
                title(ui, "Settings", t);
                let mut changed = false;
                craft_ui::section(ui, "settings-appearance", "Appearance", true, |ui| {
                    changed |= craft_ui::appearance_settings(ui, &mut self.settings.theme);
                    ui.add_space(space::XS);
                    self.text_size(ui, t);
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
                    ui.add_space(space::XS);
                    ui.label(
                        RichText::new("Sets, cubes and cards you download for offline use are kept apart from it, so deleting it leaves them.")
                            .size(type_size::SMALL)
                            .color(t.text_muted),
                    );
                    ui.add_space(space::XS);
                    if craft_ui::button_with_icon(ui, Some("download"), "Cards for offline use\u{2026}", Variant::Secondary)
                        .on_hover_text("Download a set, a cube or a project's cards to add and print with no internet, and see what's downloaded")
                        .clicked()
                    {
                        offline = true;
                    }
                });
                craft_ui::section(ui, "settings-updates", "New versions", true, |ui| {
                    let mut on = !self.settings.updates.off;
                    if ui.checkbox(&mut on, "Check for updates when MagicCraft starts").changed() {
                        self.settings.updates.off = !on;
                        changed = true;
                    }
                    ui.label(
                        RichText::new(
                            "Looks at the releases on GitHub each time MagicCraft starts. Nothing about you or your \
                             cards is sent, and nothing is downloaded until you say so.",
                        )
                        .size(type_size::SMALL)
                        .color(t.text_muted),
                    );
                    ui.add_space(space::XS);
                    if craft_ui::button(ui, "Check for updates", Variant::Secondary).clicked() {
                        check_now = true;
                    }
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
            if check_now {
                self.settings_open = false;
                self.check_for_updates(ctx);
            }
            if offline {
                self.settings_open = false;
                self.open_offline(ctx);
            }
        }
        if self.help_open {
            let r = egui::Modal::new(egui::Id::new("help")).frame(modal_frame(t)).show(ctx, |ui| {
                ui.set_width(460.0);
                title(ui, "How print and cut works", t);
                steps(ui, t);
                ui.label(
                    RichText::new(
                        "The cutter connects by USB or Bluetooth. On USB it needs the udev rule from the packaging folder so you can use it \
                         without root; over Bluetooth, pair it in your system's Bluetooth settings first.",
                    )
                    .size(type_size::SMALL)
                    .color(t.text_muted),
                );
                ui.add_space(space::MD);
                let mut close = false;
                let mut walk = false;
                ui.horizontal(|ui| {
                    walk = craft_ui::button_with_icon(ui, Some("list"), "Set up the cutter and printer", Variant::Secondary).clicked();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close = craft_ui::button(ui, "Done", Variant::Primary).clicked()
                    });
                });
                if walk {
                    self.pending.push("help.walkthrough".into());
                }
                close || walk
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
                            Some(p) => match d.save_to(&p) {
                                Ok(Some(kept)) => self.toasts.push(craft_ui::Toast::info(crate::project::kept_note(&kept))),
                                Ok(None) => {}
                                Err(e) => self.toasts.push(craft_ui::Toast::error(e.to_string())),
                            },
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
        let mut basics_changed = false;
        let r = egui::Modal::new(egui::Id::new("add-cards")).frame(modal_frame(t)).show(ctx, |ui| {
            ui.set_width(520.0);
            title(ui, "Add cards", t);
            ui.label(
                RichText::new(
                    "Paste a deck list, one card per line, a CSV card list, or a link to a deck on Moxfield, Archidekt, \
                     MTGGoldfish, Deckstats, TappedOut, AetherHub or Scryfall, or a Cube Cobra cube or profile.",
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
            super::access::name(&resp, "Deck list or link");
            if !busy && dlg.text.is_empty() {
                resp.request_focus();
            }
            ui.add_space(space::SM);
            let link = crate::import::detect(&dlg.text);
            let is_profile = matches!(link, Some(Link::CubeCobraUser(_)));
            let mut cube = None;
            if let Some((text, fraction)) = &progress {
                ui.horizontal(|ui| {
                    match fraction {
                        Some(f) => ui.add(egui::ProgressBar::new(*f).desired_width(160.0).desired_height(6.0)),
                        None => ui.add(egui::Spinner::new().size(14.0)),
                    };
                    ui.label(RichText::new(text).size(type_size::SMALL).color(t.text_muted));
                });
            } else if let Some((_, profile)) = dlg.profile.as_ref().filter(|(text, _)| text.as_str() == dlg.text.trim()) {
                cube = cube_choices(ui, profile, &mut self.thumbs, t);
            } else if let Some(link) = &link {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    craft_ui::icons::paint(ui, r, "circle-check", t.success);
                    let text = if is_profile {
                        "Cube Cobra profile link. Find cubes lists its cubes to choose from.".to_owned()
                    } else {
                        format!("{} link. Find cards downloads the list.", link.describe())
                    };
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
            if !is_profile {
                ui.add_space(space::XS);
                ui.horizontal(|ui| {
                    basics_changed |= ui
                        .add_enabled(!busy, egui::Checkbox::new(&mut self.settings.skip_basics, "Skip basic lands"))
                        .on_hover_text("Leave out Plains, Islands, Swamps, Mountains, Forests and Wastes, snow-covered ones too.")
                        .changed();
                    ui.add_space(space::MD);
                    match &self.collection {
                        Some(c) => {
                            let tip = format!(
                                "Leave out the copies you own of each card: {} in your collection, {} different. Import it again to bring it up to date.",
                                c.total(),
                                c.cards.len()
                            );
                            basics_changed |=
                                ui.add_enabled(!busy, egui::Checkbox::new(&mut self.settings.skip_owned, "Skip cards I own")).on_hover_text(tip).changed();
                        }
                        None => {
                            if craft_ui::button(ui, "Import your collection\u{2026}", Variant::Ghost)
                                .on_hover_text("A CSV export from ManaBox, Moxfield, Deckbox or the like, to leave out the cards you own")
                                .clicked()
                            {
                                self.pending.push("cards.import_collection".into());
                            }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    let label = ui
                        .label(RichText::new("Printing").size(type_size::BODY).color(t.text_muted))
                        .on_hover_text("Which printing to take of a card when the list doesn't say");
                    let p = &mut self.settings.printing;
                    ui.add_enabled_ui(!busy, |ui| {
                        egui::ComboBox::from_id_salt("prefer")
                            .selected_text(p.prefer.label())
                            .width(150.0)
                            .show_ui(ui, |ui| {
                                for choice in crate::scryfall::Prefer::ALL {
                                    basics_changed |= ui.selectable_value(&mut p.prefer, choice, choice.label()).changed();
                                }
                            })
                            .response
                            .labelled_by(label.id);
                        basics_changed |= ui
                            .checkbox(&mut p.regular_frame, "Regular frames only")
                            .on_hover_text("Leave out showcase, borderless, extended-art, full-art and inverted frames")
                            .changed();
                    });
                });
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
                            let label = if is_profile { "Find cubes" } else { "Find cards" };
                            if craft_ui::button(ui, label, Variant::Primary).clicked() {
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
            // A cube picked from a profile's list imports like its own link.
            if let Some(link) = cube {
                dlg.text = link;
                action = Some("find");
            }
            action
        });
        let action = r.inner.or_else(|| (r.should_close() && !busy).then_some("cancel"));
        if basics_changed {
            self.settings_touched(ctx.input(|i| i.time));
        }
        match action {
            Some("find") => self.find_from_dialog(ctx),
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

    /// The open project's cards as a list for a deck site: copy it or save it.
    /// Choose open projects to put into one new project.
    fn combine_dialog(&mut self, ctx: &egui::Context, t: &Tokens) {
        let Some(mut chosen) = self.combine.take() else { return };
        // Projects closed while it was open drop out.
        chosen.retain(|(id, _)| self.docs.iter().any(|d| d.id == *id));
        let mut action = None;
        let r = egui::Modal::new(egui::Id::new("combine")).frame(modal_frame(t)).show(ctx, |ui| {
            ui.set_width(420.0);
            title(ui, "Combine projects", t);
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "Puts the cards of the projects ticked into a new project, to print and cut them in one run. \
                         A card in more than one is there once, with its copies added up. The new project takes the first one's layout.",
                    )
                    .size(type_size::BODY)
                    .color(t.text_muted),
                )
                .wrap(),
            );
            ui.add_space(space::SM);
            for (id, on) in &mut chosen {
                let Some(d) = self.docs.iter().find(|d| d.id == *id) else { continue };
                let cards = d.project.total_cards();
                let label = format!("{}  \u{b7}  {} {}", d.title(), cards, if cards == 1 { "card" } else { "cards" });
                ui.checkbox(on, label);
            }
            ui.add_space(space::MD);
            let ticked = chosen.iter().filter(|(_, on)| *on).count();
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(ticked >= 2, |ui| {
                        if craft_ui::button(ui, "Combine", Variant::Primary).clicked() {
                            action = Some(true);
                        }
                    });
                    if craft_ui::button(ui, "Cancel", Variant::Secondary).clicked() {
                        action = Some(false);
                    }
                });
            });
        });
        match action {
            Some(true) => {
                let ids: Vec<u64> = chosen.iter().filter(|(_, on)| *on).map(|(id, _)| *id).collect();
                self.combine_projects(&ids);
            }
            Some(false) => {}
            None if r.should_close() => {}
            None => self.combine = Some(chosen),
        }
    }

    /// What changed in a project's deck since its cards were found, and what to do about it.
    fn deck_changes_dialog(&mut self, ctx: &egui::Context, t: &Tokens) {
        let Some(mut dlg) = self.deck_changes.take() else { return };
        let Some(d) = self.docs.iter().find(|d| d.id == dlg.doc) else { return };
        let from = match &d.project.source {
            Some(s) if crate::import::detect(&s.from).is_some() => format!("the {}", s.describe()),
            Some(s) => s.describe(),
            None => "the deck".to_owned(),
        };
        let (added, cut) = dlg.changes.counts();
        let mut action = None;
        let r = egui::Modal::new(egui::Id::new("deck-changes")).frame(modal_frame(t)).show(ctx, |ui| {
            ui.set_width(460.0);
            title(ui, "Changes to the deck", t);
            let mut what = Vec::new();
            if added > 0 {
                what.push(format!("gained {}", super::plural(added as usize, "card")));
            }
            if cut > 0 {
                what.push(format!("lost {}", super::plural(cut as usize, "card")));
            }
            let text = format!("Since this project\u{2019}s cards were found, {from} has {}.", super::and_list(&what));
            ui.add(egui::Label::new(RichText::new(text).size(type_size::BODY).color(t.text_muted)).wrap());
            ui.add_space(space::SM);
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                for (heading, lines) in [("New", dlg.changes.added_lines()), ("Taken out", dlg.changes.cut.clone())] {
                    if lines.is_empty() {
                        continue;
                    }
                    ui.label(RichText::new(heading).size(type_size::SMALL).strong().color(t.text));
                    for (name, copies) in lines {
                        ui.label(RichText::new(format!("{copies}  {name}")).size(type_size::BODY).color(t.text));
                    }
                    ui.add_space(space::XS);
                }
            });
            ui.add_space(space::SM);
            if added > 0 {
                ui.checkbox(&mut dlg.new_project, "Put the new cards in a project of their own, to print them on their own");
            }
            ui.checkbox(&mut dlg.update, "Bring this project up to date");
            ui.horizontal(|ui| {
                ui.add_space(ui.spacing().icon_width + ui.spacing().icon_spacing);
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Takes out the cards cut and adds the new ones after the others. Sheets whose cards change are no longer ticked off.",
                        )
                        .size(type_size::SMALL)
                        .color(t.text_muted),
                    )
                    .wrap(),
                );
            });
            ui.add_space(space::MD);
            let ready = dlg.update || (dlg.new_project && added > 0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(ready, |ui| {
                        if craft_ui::button(ui, "Apply", Variant::Primary).clicked() {
                            action = Some(true);
                        }
                    });
                    if craft_ui::button(ui, "Cancel", Variant::Secondary).clicked() {
                        action = Some(false);
                    }
                });
            });
        });
        match action {
            Some(true) => self.apply_deck_changes(dlg),
            Some(false) => {}
            None if r.should_close() => {}
            None => self.deck_changes = Some(dlg),
        }
    }

    fn export_dialog(&mut self, ctx: &egui::Context, t: &Tokens) {
        if !self.export_open {
            return;
        }
        let Some((doc, name, list)) = self.doc().map(|d| (d.id, d.title(), CardList::of(&d.project.cards))) else {
            self.export_open = false;
            return;
        };
        let mut format = self.settings.list_format;
        let mut text = list.render(format);
        let r = egui::Modal::new(egui::Id::new("export-list")).frame(modal_frame(t)).show(ctx, |ui| {
            ui.set_width(520.0);
            title(ui, "Export card list", t);
            ui.horizontal(|ui| {
                let label = ui.label(RichText::new("For").size(type_size::BODY).color(t.text_muted));
                egui::ComboBox::from_id_salt("list-format")
                    .selected_text(format.label())
                    .width(260.0)
                    .show_ui(ui, |ui| {
                        for f in ListFormat::ALL {
                            ui.selectable_value(&mut format, f, f.label());
                        }
                    })
                    .response
                    .labelled_by(label.id);
            });
            ui.add_space(space::XS);
            ui.add(egui::Label::new(RichText::new(format.hint()).size(type_size::SMALL).color(t.text_muted)).wrap());
            ui.add_space(space::SM);
            if format != self.settings.list_format {
                text = list.render(format);
            }
            // Read-only: a &str can be selected and copied from but not changed.
            let mut shown = text.as_str();
            let edit = egui::TextEdit::multiline(&mut shown).font(egui::TextStyle::Monospace).desired_rows(12).desired_width(f32::INFINITY);
            let resp = egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| ui.add(edit)).inner;
            super::access::name(&resp, "Card list to copy");
            ui.add_space(space::SM);
            let count = match list.total() {
                0 => "No cards from Scryfall to list.".to_owned(),
                1 => "1 card.".to_owned(),
                n => format!("{n} cards."),
            };
            let summary = match list.left_out() {
                Some(l) => format!("{count} {l}"),
                None => count,
            };
            ui.label(RichText::new(summary).size(type_size::SMALL).color(t.text_muted));
            ui.add_space(space::MD);
            let mut action = None;
            ui.horizontal(|ui| {
                ui.add_enabled_ui(list.total() > 0, |ui| {
                    if craft_ui::button_with_icon(ui, Some("save"), "Save as\u{2026}", Variant::Ghost).clicked() {
                        action = Some("save");
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(list.total() > 0, |ui| {
                        if craft_ui::button(ui, "Copy", Variant::Primary).clicked() {
                            action = Some("copy");
                        }
                    });
                    if craft_ui::button(ui, "Done", Variant::Secondary).clicked() {
                        action = Some("done");
                    }
                });
            });
            action
        });
        if format != self.settings.list_format {
            self.settings.list_format = format;
            self.settings_touched(ctx.input(|i| i.time));
        }
        match r.inner.or_else(|| r.should_close().then_some("done")) {
            Some("copy") => {
                ctx.copy_text(text);
                self.export_open = false;
                self.toasts.push(craft_ui::Toast::success(format!("Copied {} cards. Paste them into the site\u{2019}s import.", list.total())));
            }
            Some("save") => {
                self.export_open = false;
                let file = format!("{name}.{}", format.extension());
                let filter = if format == ListFormat::Csv { ("CSV", "csv") } else { ("Text", "txt") };
                self.jobs.dialog(ctx, DialogPurpose::SaveList { doc, format }, move || {
                    rfd::FileDialog::new()
                        .set_title("Save card list")
                        .set_file_name(file)
                        .add_filter(filter.0, &[filter.1])
                        .save_file()
                        .into_iter()
                        .collect()
                });
            }
            Some(_) => self.export_open = false,
            None => {}
        }
    }
}
