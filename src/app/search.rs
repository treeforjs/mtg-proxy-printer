//! Scryfall search in the Cards panel: type a query, click cards in the results to add them.

use std::collections::HashMap;

use egui::{Color32, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use craft_ui::Tokens;
use craft_ui::tokens::{radius, space, type_size};

use super::App;
use super::jobs::Msg;
use super::thumbs::{Thumb, Thumbs};
use crate::import;
use crate::scryfall::{self, SearchCard, SearchPage};

const SYNTAX_URL: &str = "https://scryfall.com/docs/syntax";
const GAP: f32 = 8.0;
const CAPTION_H: f32 = 20.0;

/// The search field and its results.
#[derive(Default)]
pub(crate) struct Search {
    /// What's typed in the field.
    pub input: String,
    /// The query the results answer; empty when not searching.
    pub query: String,
    pub all_prints: bool,
    pub results: Vec<SearchCard>,
    pub total: usize,
    pub next: Option<String>,
    pub warnings: Vec<String>,
    pub error: Option<String>,
    pub loading: bool,
    /// Bumped by each new search so late answers to an old one are ignored.
    pub generation: u64,
    /// Focus the field on the next frame.
    pub focus: bool,
    /// Cards downloading to be added, by job.
    pub adding: HashMap<u64, String>,
    /// Scryfall couldn't be reached: the results are from the cards downloaded for offline use.
    pub offline: bool,
}

impl Search {
    pub fn active(&self) -> bool {
        !self.query.is_empty()
    }

    /// Back to the project's card list.
    pub fn clear(&mut self) {
        let (all_prints, adding, generation) = (self.all_prints, std::mem::take(&mut self.adding), self.generation + 1);
        *self = Search { all_prints, adding, generation, ..Search::default() };
    }

    /// Take a page that arrived from a worker.
    pub fn receive(&mut self, generation: u64, page: SearchPage, more: bool) {
        if generation != self.generation {
            return;
        }
        self.loading = false;
        if !more {
            self.total = page.total;
            self.warnings = page.warnings;
            self.offline = page.offline;
        }
        self.results.extend(page.cards);
        self.next = page.next;
    }

    pub fn fail(&mut self, generation: u64, message: String) {
        if generation == self.generation {
            self.loading = false;
            self.error = Some(message);
        }
    }
}

/// "1,234".
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

impl App {
    /// Search for what's in the field.
    pub(super) fn start_search(&mut self, ctx: &egui::Context) {
        let query = self.search.input.trim().to_owned();
        if query.is_empty() {
            self.search.clear();
            return;
        }
        let s = &mut self.search;
        s.generation += 1;
        s.query.clone_from(&query);
        s.loading = true;
        s.error = None;
        s.results.clear();
        s.total = 0;
        s.next = None;
        s.warnings.clear();
        let (generation, prints) = (s.generation, s.all_prints);
        self.jobs.spawn(ctx, "Searching Scryfall", false, move |r| {
            match scryfall::Client::new().search(&query, prints) {
                Ok(page) => r.send(Msg::SearchResults { generation, page, more: false }),
                Err(e) => r.send(Msg::SearchFailed { generation, message: e.to_string() }),
            }
            Ok(())
        });
    }

    fn search_more(&mut self, ctx: &egui::Context) {
        let Some(next) = self.search.next.take() else { return };
        self.search.loading = true;
        let generation = self.search.generation;
        self.jobs.spawn(ctx, "Searching Scryfall", false, move |r| {
            match scryfall::Client::new().search_more(&next) {
                Ok(page) => r.send(Msg::SearchResults { generation, page, more: true }),
                Err(e) => r.send(Msg::SearchFailed { generation, message: e.to_string() }),
            }
            Ok(())
        });
    }

    /// Download a result's images and add one copy to the open project.
    fn add_search_card(&mut self, ctx: &egui::Context, card: &SearchCard) {
        let Some(doc) = self.docs.get(self.active).map(|d| d.id) else { return };
        if card.faces.is_empty() {
            self.toasts.push(craft_ui::Toast::error(format!("Scryfall has no image to print for {}.", card.name)));
            return;
        }
        let faces = card.faces.clone();
        let job = self.jobs.spawn(ctx, "Adding cards", false, move |r| {
            let mut client = scryfall::Client::new();
            let mut entries = Vec::new();
            for face in &faces {
                r.progress(format!("Downloading {}", face.name), None);
                let image = client.image(face).map_err(|e| e.to_string())?;
                entries.push(crate::import::entry_for(face, image, 1, false));
            }
            r.send(Msg::SearchAdded { doc, entries });
            Ok(())
        });
        self.search.adding.insert(job, card.id.clone());
    }

    /// The search field at the top of the Cards panel.
    pub(super) fn search_field(&mut self, ui: &mut Ui, t: &Tokens) {
        let h = t.control_height();
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        let icon = Rect::from_center_size(pos2(rect.left() + space::MD + 6.0, rect.center().y), vec2(14.0, 14.0));
        let clear = Rect::from_center_size(pos2(rect.right() - space::SM - 8.0, rect.center().y), vec2(20.0, 20.0));
        let text_rect = Rect::from_min_max(pos2(icon.right() + space::SM, rect.top()), pos2(clear.left() - space::XS, rect.bottom()));
        // The frame goes under the text, but its colour depends on focus: fill it in afterwards.
        let frame = ui.painter().add(egui::Shape::Noop);
        let edit = egui::TextEdit::singleline(&mut self.search.input)
            .id_salt("scryfall-search")
            .frame(egui::Frame::NONE)
            .hint_text(RichText::new("Search Scryfall").color(t.text_faint))
            .font(craft_ui::fonts::regular(type_size::BODY))
            .vertical_align(egui::Align::Center)
            .margin(egui::Margin::ZERO);
        let resp = ui.put(text_rect, edit);
        super::access::name(&resp, "Search Scryfall");
        let border = if resp.has_focus() { t.focus } else { t.border };
        let shape = egui::epaint::RectShape::new(rect, CornerRadius::same(radius::MD), t.field, Stroke::new(1.0, border), StrokeKind::Inside);
        ui.painter().set(frame, shape);
        craft_ui::icons::paint(ui, icon, "search", t.text_muted);
        if self.search.focus {
            resp.request_focus();
            self.search.focus = false;
        }
        let ctx = ui.ctx().clone();
        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.start_search(&ctx);
        }
        if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.search.input.clear();
            self.search.clear();
        }
        if !self.search.input.is_empty() || self.search.active() {
            let c = ui.interact(clear, ui.id().with("search-clear"), Sense::click());
            super::access::button(&c, "Clear search");
            if c.hovered() {
                ui.painter().circle_filled(clear.center(), 10.0, t.hover);
            }
            craft_ui::icons::paint(ui, clear.shrink(3.0), "x", t.text_muted);
            if c.on_hover_text("Clear search").clicked() {
                self.search.input.clear();
                self.search.clear();
            }
        }
    }

    /// Results of the current search, two cards across.
    pub(super) fn search_results(&mut self, ui: &mut Ui, t: &Tokens) {
        let ctx = ui.ctx().clone();
        ui.add_space(space::XS);
        ui.horizontal(|ui| {
            if ui.checkbox(&mut self.search.all_prints, "All printings").on_hover_text("Every printing, not one per card").changed() {
                self.search.input.clone_from(&self.search.query);
                self.start_search(&ctx);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.hyperlink_to(RichText::new("Search tips").size(type_size::SMALL), SYNTAX_URL);
            });
        });
        ui.add_space(space::XS);
        let s = &self.search;
        if s.offline && !s.loading {
            super::offline::banner(ui, "No internet: searching the cards downloaded for offline use, by name, set (e:) and type (t:).", t);
            ui.add_space(space::XS);
        }
        let status = if let Some(e) = &s.error {
            super::inspector::warning(ui, e, t);
            if scryfall::is_unreachable_message(e) {
                ui.label(
                    RichText::new("Without the internet, search looks through the cards downloaded for offline use, and there are none yet.")
                        .size(type_size::SMALL)
                        .color(t.text_muted),
                );
            }
            None
        } else if s.loading && s.results.is_empty() {
            Some("Searching Scryfall".to_owned())
        } else if s.results.is_empty() {
            Some(format!("No cards match \u{201c}{}\u{201d}.", s.query))
        } else {
            let n = if s.total == 1 { "1 card".to_owned() } else { format!("{} cards", thousands(s.total)) };
            Some(format!("{n}. Click a card to add it."))
        };
        let mut add_all = false;
        if let Some(text) = status {
            ui.horizontal(|ui| {
                if s.loading && s.results.is_empty() {
                    ui.add(egui::Spinner::new().size(12.0));
                }
                ui.label(RichText::new(text).size(type_size::SMALL).color(t.text_muted));
                if s.total > 1 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let fits = s.total <= import::SEARCH_LIMIT;
                        let busy = self.jobs.is_running("Finding cards");
                        let tip = match (fits, busy) {
                            (false, _) => format!("Narrow the search to {} cards or fewer to add them all", thousands(import::SEARCH_LIMIT)),
                            (true, true) => "Wait for the cards being found to finish".to_owned(),
                            (true, false) => format!("Add one of each of the {} cards to the project", thousands(s.total)),
                        };
                        let r = ui.add_enabled_ui(fits && !busy, |ui| {
                            craft_ui::button_with_icon(ui, Some("plus"), "Add all", craft_ui::Variant::Secondary)
                        });
                        add_all = r.inner.on_hover_text(&tip).on_disabled_hover_text(&tip).clicked();
                    });
                }
            });
        }
        for w in &s.warnings {
            super::inspector::warning(ui, w, t);
        }
        ui.add_space(space::SM);

        // Copies already in the project, by printing; both faces of a card share one count.
        let mut in_project: HashMap<(String, String), u32> = HashMap::new();
        if let Some(d) = self.docs.get(self.active) {
            for c in &d.project.cards {
                if let (Some(set), Some(number)) = (&c.set, &c.number) {
                    let n = in_project.entry((set.to_ascii_lowercase(), number.clone())).or_default();
                    *n = (*n).max(c.copies);
                }
            }
        }
        let adding: Vec<String> = self.search.adding.values().cloned().collect();
        let cards: Vec<&SearchCard> = self.search.results.iter().collect();
        let store = if self.search.offline { crate::offline::Store::open() } else { None };
        let add = card_grid(ui, &cards, &mut self.thumbs, t, "plus", |card| Tile {
            local: store.as_ref().and_then(|s| s.image(card.faces.first()?)),
            badge: in_project.get(&(card.set.to_ascii_lowercase(), card.number.clone())).map(|n| format!("{n}\u{d7}")),
            busy: adding.contains(&card.id),
            current: false,
            caption: if card.set_name.is_empty() { card.printing() } else { format!("{}  \u{b7}  {}", card.printing(), card.set_name) },
            tip: format!("Add {} ({})", card.name, card.printing()),
        });
        if let Some(card) = add {
            self.add_search_card(&ctx, &card);
        }
        if add_all && let Some(doc) = self.docs.get(self.active).map(|d| d.id) {
            // With no internet, the results are every card found, each by its printing.
            let list = if self.search.offline {
                add_all_list(&self.search.results)
            } else {
                import::scryfall_search_link(&self.search.query, self.search.all_prints)
            };
            self.find_cards_in(&ctx, doc, super::Source::Text(list));
        }
        if self.search.next.is_some() || (self.search.loading && !self.search.results.is_empty()) {
            ui.add_space(space::XS);
            ui.vertical_centered(|ui| {
                if self.search.loading {
                    ui.add(egui::Spinner::new().size(16.0));
                } else {
                    let left = self.search.total.saturating_sub(self.search.results.len());
                    let label = if left > 0 { format!("Show more ({} left)", thousands(left)) } else { "Show more".to_owned() };
                    if craft_ui::button(ui, &label, craft_ui::Variant::Secondary).clicked() {
                        self.search_more(&ctx);
                    }
                }
            });
            ui.add_space(space::MD);
        }
    }
}

/// Search results as a deck list, one of each printing.
fn add_all_list(cards: &[SearchCard]) -> String {
    cards.iter().map(|c| format!("1 {} ({}) {}\n", c.name, c.set.to_ascii_uppercase(), c.number)).collect()
}

/// How one tile of a card grid looks.
pub(super) struct Tile {
    /// A pill in the top-right corner, like "2×".
    pub badge: Option<String>,
    /// Downloading: a spinner over the card, and clicks do nothing.
    pub busy: bool,
    /// The one in use: outlined, and no hover icon.
    pub current: bool,
    pub caption: String,
    pub tip: String,
    /// The image on the computer, downloaded for offline use, to show in place of the preview.
    pub local: Option<std::path::PathBuf>,
}

/// Scryfall cards in two columns with captions under them. Returns the card clicked.
pub(super) fn card_grid(
    ui: &mut Ui,
    cards: &[&SearchCard],
    thumbs: &mut Thumbs,
    t: &Tokens,
    hover_icon: &str,
    tile_of: impl Fn(&SearchCard) -> Tile,
) -> Option<SearchCard> {
    let ctx = ui.ctx().clone();
    let width = ui.available_width();
    let tile_w = ((width - GAP) / 2.0).floor().max(40.0);
    let image_h = (tile_w * 88.0 / 63.0).round();
    let preview_dir = scryfall::previews_dir();
    let mut clicked = None;
    for pair in cards.chunks(2) {
        let (row, _) = ui.allocate_exact_size(vec2(width, image_h + CAPTION_H), Sense::hover());
        for (col, card) in pair.iter().enumerate() {
            let tile = Rect::from_min_size(row.min + vec2(col as f32 * (tile_w + GAP), 0.0), vec2(tile_w, image_h + CAPTION_H));
            if !ui.is_rect_visible(tile) {
                continue;
            }
            let look = tile_of(card);
            let image = Rect::from_min_size(tile.min, vec2(tile_w, image_h));
            let resp = ui.interact(image, ui.id().with(("result", &card.id)), Sense::click());
            super::access::button(&resp, &format!("{}, {} {}", card.name, card.set_name, card.number));
            let rounding = CornerRadius::same((tile_w * 0.045).round().clamp(2.0, 255.0) as u8);
            let thumb = match (&look.local, &card.preview_url, &preview_dir) {
                (Some(path), ..) => thumbs.get(path),
                (None, Some(url), Some(dir)) => thumbs.get_remote(url, &dir.join(card.preview_name())),
                _ => &Thumb::Failed,
            };
            match thumb {
                Thumb::Ready { texture, .. } => {
                    egui::Image::from_texture(texture).corner_radius(rounding).paint_at(ui, image);
                }
                other => {
                    ui.painter().rect_filled(image, rounding, t.hover);
                    if matches!(other, Thumb::Loading) {
                        egui::Spinner::new().size(16.0).paint_at(ui, Rect::from_center_size(image.center(), vec2(16.0, 16.0)));
                    } else {
                        let galley =
                            ui.painter().layout(card.name.clone(), craft_ui::fonts::regular(type_size::SMALL), t.text_muted, image.width() - 16.0);
                        ui.painter().galley(image.center() - galley.size() / 2.0, galley, t.text_muted);
                    }
                }
            }
            if look.current {
                ui.painter().rect_stroke(image.expand(2.0), rounding, Stroke::new(3.0, t.accent), StrokeKind::Outside);
            }
            if look.busy {
                ui.painter().rect_filled(image, rounding, Color32::from_black_alpha(90));
                egui::Spinner::new().size(22.0).color(Color32::WHITE).paint_at(ui, Rect::from_center_size(image.center(), vec2(22.0, 22.0)));
            } else if resp.hovered() && !look.current {
                ui.painter().rect_filled(image, rounding, Color32::from_black_alpha(70));
                ui.painter().circle_filled(image.center(), 18.0, t.accent);
                craft_ui::icons::paint(ui, Rect::from_center_size(image.center(), vec2(18.0, 18.0)), hover_icon, t.text_on_accent);
            }
            if let Some(badge) = look.badge {
                let text = ui.painter().layout_no_wrap(badge, craft_ui::fonts::medium(&ctx, type_size::SMALL), t.text_on_accent);
                let pill = Rect::from_min_size(
                    pos2(image.right() - text.size().x - 18.0, image.top() + 6.0),
                    vec2(text.size().x + 12.0, text.size().y + 4.0),
                );
                ui.painter().rect_filled(pill, CornerRadius::same(radius::MD), t.accent);
                ui.painter().galley(pill.center() - text.size() / 2.0, text, t.text_on_accent);
            }
            let mut job = egui::text::LayoutJob::simple_singleline(look.caption, craft_ui::fonts::regular(type_size::SMALL), t.text_muted);
            job.wrap = egui::text::TextWrapping::truncate_at_width(tile_w);
            let galley = ui.painter().layout_job(job);
            ui.painter().galley(pos2(tile.left(), image.bottom() + 4.0), galley, t.text_muted);
            let cursor = if look.current { egui::CursorIcon::Default } else { egui::CursorIcon::PointingHand };
            if resp.on_hover_text(look.tip).on_hover_cursor(cursor).clicked() && !look.busy && !look.current {
                clicked = Some((*card).clone());
            }
        }
        ui.add_space(GAP);
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_read_with_separators() {
        assert_eq!(thousands(7), "7");
        assert_eq!(thousands(1234), "1,234");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }

    /// With no internet, Add all asks for the printings found, which the downloads have.
    #[test]
    fn add_all_lists_the_printings_found() {
        let card = |name: &str, set: &str, number: &str| SearchCard {
            id: String::new(),
            name: name.into(),
            set: set.into(),
            set_name: String::new(),
            number: number.into(),
            released: String::new(),
            preview_url: None,
            faces: Vec::new(),
        };
        let list = add_all_list(&[card("Fell the Mighty", "otp", "1"), card("Brazen Borrower // Petty Theft", "eld", "39")]);
        assert_eq!(list, "1 Fell the Mighty (OTP) 1\n1 Brazen Borrower // Petty Theft (ELD) 39\n");
        let parsed = crate::deck::parse(&list);
        assert_eq!(parsed.total(), 2);
        assert!(parsed.cards.iter().any(|l| l.set.as_deref().is_some_and(|s| s.eq_ignore_ascii_case("eld")) && l.number.as_deref() == Some("39")));
    }

    #[test]
    fn late_answers_to_old_searches_are_ignored() {
        let mut s = Search { generation: 2, loading: true, query: "goblin".into(), ..Search::default() };
        let page = SearchPage { total: 9, ..SearchPage::default() };
        s.receive(1, page.clone(), false);
        assert!(s.loading && s.total == 0);
        s.receive(2, page, false);
        assert!(!s.loading && s.total == 9);
        s.clear();
        assert!(!s.active());
        s.fail(2, "old".into());
        assert_eq!(s.error, None);
    }
}
