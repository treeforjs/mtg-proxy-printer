//! Choosing a card's printing: every printing Scryfall has of a card in the list, to swap its
//! image for. Lists that only name cards get Scryfall's default printing; this is how to pick
//! the one you meant.

use std::collections::HashMap;
use std::path::PathBuf;

use egui::{RichText, Ui, vec2};

use craft_ui::tokens::{space, type_size};
use craft_ui::{Tip, Toast, Tokens, Variant};

use super::App;
use super::commands::Mode;
use super::jobs::Msg;
use super::search::{Tile, card_grid};
use crate::project::CardEntry;
use crate::scryfall::{self, SearchCard, SearchPage};

/// The printings of one card in the list, shown in the Cards panel in place of the list.
#[derive(Default)]
pub(crate) struct Picker {
    pub doc: u64,
    pub entry: usize,
    /// The entry's name when the picker opened. If the list changes under the picker so the
    /// entry holds another card, the picker closes.
    pub name: String,
    pub results: Vec<SearchCard>,
    pub total: usize,
    pub next: Option<String>,
    pub error: Option<String>,
    pub loading: bool,
    /// Tells answers for this card from late answers for one shown before.
    pub generation: u64,
    /// The printing whose images are downloading, by Scryfall id.
    pub applying: Option<String>,
    pub filter: String,
    /// Step only through the cards whose printing the list left to Scryfall, and move on to
    /// the next one after choosing.
    pub only_default: bool,
    /// Scryfall couldn't be reached: these are the printings downloaded for offline use.
    pub offline: bool,
}

impl Picker {
    pub fn receive(&mut self, generation: u64, page: SearchPage, more: bool) {
        if generation != self.generation {
            return;
        }
        self.loading = false;
        if !more {
            self.total = page.total;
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

/// Whether a printing matches the filter: each word is part of the set code or name, the
/// collector number, or the year.
fn matches(card: &SearchCard, filter: &str) -> bool {
    let (set, set_name) = (card.set.to_lowercase(), card.set_name.to_lowercase());
    filter
        .to_lowercase()
        .split_whitespace()
        .all(|w| set.contains(w) || set_name.contains(w) || card.number.eq_ignore_ascii_case(w) || card.released.starts_with(w))
}

/// Whether two entries are faces of one printing of one card.
fn same_printing(a: &CardEntry, b: &CardEntry) -> bool {
    match (&a.set, &a.number, &b.set, &b.number) {
        (Some(s1), Some(n1), Some(s2), Some(n2)) => s1.eq_ignore_ascii_case(s2) && n1 == n2,
        _ => false,
    }
}

/// Whether an entry is a card from Scryfall, which has printings to choose from.
/// A card drawn as text has the same text in every printing, so none to choose.
pub(crate) fn has_printings(card: &CardEntry) -> bool {
    card.set.is_some() && card.playtest.is_none()
}

/// The entries to step through: one per card, so a double-faced card's back doesn't come up
/// again after its front, and with `only_default`, only cards whose printing Scryfall picked.
pub(crate) fn step_targets(cards: &[CardEntry], only_default: bool) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    // The names stepped to so far, by printing (see `same_printing`): looked up rather than
    // searched, as the Cards panel asks on every frame, and a cube has hundreds of cards.
    let mut names: HashMap<(String, &str), Vec<String>> = HashMap::new();
    for (i, c) in cards.iter().enumerate() {
        let printing = match (&c.set, &c.number) {
            (Some(set), Some(number)) => Some((set.to_ascii_lowercase(), number.as_str())),
            _ => None,
        };
        let name = c.name.to_ascii_lowercase();
        let repeat = printing.as_ref().and_then(|p| names.get(p)).is_some_and(|seen| seen.iter().any(|n| *n != name));
        if has_printings(c) && !repeat && (!only_default || c.default_printing) {
            out.push(i);
            if let Some(p) = printing {
                names.entry(p).or_default().push(name);
            }
        }
    }
    out
}

/// Put a new printing's faces in place of the entry's, and of the card's other faces in the
/// list. `faces` are the new printing's faces, by name, with their downloaded images.
/// Returns how many entries changed.
pub(crate) fn apply_printing(cards: &mut [CardEntry], entry: usize, faces: &[(String, PathBuf)], set: &str, number: &str) -> usize {
    let Some(target) = cards.get(entry).cloned() else { return 0 };
    let mut changed = 0;
    for (i, c) in cards.iter_mut().enumerate() {
        let sibling = i != entry && same_printing(&target, c) && !c.name.eq_ignore_ascii_case(&target.name);
        if i != entry && !sibling {
            continue;
        }
        // The face of the same name; failing that, the front, but only for the entry chosen for.
        let face = faces.iter().find(|(n, _)| n.eq_ignore_ascii_case(&c.name)).or_else(|| if i == entry { faces.first() } else { None });
        let Some((name, image)) = face else { continue };
        c.name.clone_from(name);
        c.image.clone_from(image);
        c.set = Some(set.to_owned());
        c.number = Some(number.to_owned());
        c.default_printing = false;
        changed += 1;
    }
    changed
}

impl App {
    /// Show the printings of entry `entry` of the open project.
    pub(super) fn open_picker(&mut self, ctx: &egui::Context, entry: usize, only_default: bool) {
        let Some(d) = self.docs.get_mut(self.active) else { return };
        let Some(card) = d.project.cards.get(entry).filter(|c| has_printings(c)) else { return };
        let (doc, name) = (d.id, card.name.clone());
        d.selected = Some(entry);
        if let Some(s) = d.sheet_of(entry) {
            d.sheet = s;
        }
        self.home = false;
        self.mode = Mode::Cards;
        self.printings_generation += 1;
        let generation = self.printings_generation;
        self.picker = Some(Picker { doc, entry, name: name.clone(), loading: true, generation, only_default, ..Picker::default() });
        self.jobs.spawn(ctx, "Finding printings", false, move |r| {
            match scryfall::Client::new().printings(&name) {
                Ok(page) => r.send(Msg::PrintingsFound { generation, page, more: false }),
                Err(e) => r.send(Msg::PrintingsFailed { generation, message: e.to_string() }),
            }
            Ok(())
        });
    }

    /// Walk through the cards whose printing Scryfall picked, from the first.
    pub(super) fn choose_default_printings(&mut self, ctx: &egui::Context) {
        let Some(d) = self.docs.get(self.active) else { return };
        if let Some(&first) = step_targets(&d.project.cards, true).first() {
            self.open_picker(ctx, first, true);
        } else {
            self.toasts.push(Toast::info("Every card already has the printing its list named."));
        }
    }

    fn printings_more(&mut self, ctx: &egui::Context) {
        let Some(p) = &mut self.picker else { return };
        let Some(next) = p.next.take() else { return };
        p.loading = true;
        let generation = p.generation;
        self.jobs.spawn(ctx, "Finding printings", false, move |r| {
            match scryfall::Client::new().search_more(&next) {
                Ok(page) => r.send(Msg::PrintingsFound { generation, page, more: true }),
                Err(e) => r.send(Msg::PrintingsFailed { generation, message: e.to_string() }),
            }
            Ok(())
        });
    }

    /// Download a printing's images, then put it in place of the picker's card.
    fn choose_printing(&mut self, ctx: &egui::Context, card: SearchCard) {
        let Some(p) = &mut self.picker else { return };
        if card.faces.is_empty() {
            self.toasts.push(Toast::error(format!("Scryfall has no image to print for {} ({}).", card.name, card.printing())));
            return;
        }
        p.applying = Some(card.id.clone());
        let (doc, entry, name) = (p.doc, p.entry, p.name.clone());
        self.jobs.spawn(ctx, "Changing printing", false, move |r| {
            let mut client = scryfall::Client::new();
            let mut faces = Vec::new();
            let mut failed = None;
            for face in &card.faces {
                r.progress(format!("Downloading {} ({})", face.name, card.printing()), None);
                match client.image(face) {
                    Ok(path) => faces.push((face.name.clone(), path)),
                    Err(e) => {
                        failed = Some(e.to_string());
                        break;
                    }
                }
            }
            let faces = failed.map_or(Ok(faces), Err);
            r.send(Msg::PrintingChosen { doc, entry, name, card, faces });
            Ok(())
        });
    }

    /// A printing's images arrived: swap them in, as one step to undo.
    pub(super) fn printing_chosen(
        &mut self,
        ctx: &egui::Context,
        doc: u64,
        entry: usize,
        name: &str,
        card: &SearchCard,
        faces: Result<Vec<(String, PathBuf)>, String>,
    ) {
        if let Some(p) = &mut self.picker
            && p.applying.as_deref() == Some(card.id.as_str())
        {
            p.applying = None;
        }
        let faces = match faces {
            Ok(f) => f,
            Err(e) => return self.toasts.push(Toast::error(e)),
        };
        let Some(d) = self.doc_by_id(doc) else { return };
        if d.project.cards.get(entry).is_none_or(|c| c.name != name) {
            return self.toasts.push(Toast::error(format!("The card list changed, so {name} wasn\u{2019}t changed. Choose again.")));
        }
        let (set, number) = (card.set.clone(), card.number.clone());
        let mut changed = 0;
        d.edit(|p| changed = apply_printing(&mut p.cards, entry, &faces, &set, &number));
        if changed == 0 {
            return;
        }
        let new_name = d.project.cards.get(entry).map(|c| c.name.clone()).unwrap_or_default();
        let next = step_targets(&d.project.cards, true).into_iter().find(|&i| i > entry);
        let set_name = if card.set_name.is_empty() { String::new() } else { format!(", {}", card.set_name) };
        self.toasts.push(Toast::undo(format!("{new_name} is now {}{set_name}", card.printing())));
        let Some(p) = &mut self.picker else { return };
        if p.doc != doc || p.entry != entry {
            return;
        }
        p.name = new_name;
        // Walking through Scryfall's picks: on to the next one.
        if p.only_default {
            match next {
                Some(i) => self.open_picker(ctx, i, true),
                None => {
                    self.picker = None;
                    self.toasts.push(Toast::success("That was the last card with a printing Scryfall picked."));
                }
            }
        }
    }

    /// The picker in the Cards panel. Returns false when there's nothing to show, so the
    /// panel shows the card list instead.
    pub(super) fn picker_panel(&mut self, ui: &mut Ui, t: &Tokens) -> bool {
        let ctx = ui.ctx().clone();
        let Some(p) = &self.picker else { return false };
        let Some(d) = self.docs.get(self.active).filter(|d| d.id == p.doc) else {
            self.picker = None;
            return false;
        };
        let Some(current) = d.project.cards.get(p.entry).filter(|c| c.name == p.name).cloned() else {
            self.picker = None;
            return false;
        };
        let targets = step_targets(&d.project.cards, p.only_default);
        let (entry, prev, next) = (p.entry, targets.iter().rev().find(|&&i| i < p.entry).copied(), targets.iter().find(|&&i| i > p.entry).copied());
        let place = targets.iter().position(|&i| i == entry);

        let mut go = None;
        let (mut close, mut more) = (false, false);
        ui.horizontal(|ui| {
            if craft_ui::icon_button(ui, "chevron-left", &Tip::new("Back to the card list"), false).clicked() {
                close = true;
            }
            craft_ui::panel_header(ui, "Choose a printing");
        });
        ui.add_space(space::XS);
        ui.label(RichText::new(&current.name).size(type_size::TITLE).strong().color(t.text));
        let now = match (current.printing(), current.default_printing) {
            (Some(pr), true) => format!("Now {pr}, Scryfall\u{2019}s pick: the list didn\u{2019}t say which printing."),
            (Some(pr), false) => format!("Now {pr}."),
            (None, _) => String::new(),
        };
        ui.label(RichText::new(now).size(type_size::SMALL).color(t.text_muted));
        ui.add_space(space::SM);

        // One card after another: all of them, or only Scryfall's picks.
        let mut only_default = p.only_default;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::XS;
            ui.add_enabled_ui(prev.is_some(), |ui| {
                if craft_ui::icon_button(ui, "chevron-left", &Tip::new("Previous card"), false).clicked() {
                    go = prev;
                }
            });
            let place = match place {
                Some(i) => format!("Card {} of {}", i + 1, targets.len()),
                None if targets.is_empty() => "No more cards".to_owned(),
                None => format!("{} cards", targets.len()),
            };
            let label = ui.painter().layout_no_wrap(place.clone(), craft_ui::fonts::regular(type_size::SMALL), t.text_muted);
            let (r, _) = ui.allocate_exact_size(vec2(label.size().x.max(76.0), 24.0), egui::Sense::hover());
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, place, craft_ui::fonts::regular(type_size::SMALL), t.text_muted);
            ui.add_enabled_ui(next.is_some(), |ui| {
                if craft_ui::icon_button(ui, "chevron-right", &Tip::new("Next card"), false).clicked() {
                    go = next;
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.checkbox(&mut only_default, RichText::new("Only Scryfall\u{2019}s picks").size(type_size::SMALL))
                    .on_hover_text("Step only through cards whose list didn\u{2019}t name a printing, and move on after each choice");
            });
        });
        ui.add_space(space::XS);
        let Some(p) = &mut self.picker else { return false };
        p.only_default = only_default;
        ui.add(egui::TextEdit::singleline(&mut p.filter).hint_text("Filter by set, number or year").desired_width(f32::INFINITY));
        ui.add_space(space::XS);

        let in_use = |c: &SearchCard| {
            current.set.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(&c.set)) && current.number.as_deref() == Some(c.number.as_str())
        };
        // The printing in use comes first, so it's easy to compare with.
        let mut shown: Vec<&SearchCard> = p.results.iter().filter(|c| matches(c, &p.filter)).collect();
        shown.sort_by_key(|c| !in_use(c));
        if p.offline && !p.loading {
            super::offline::banner(ui, "No internet: these are the printings downloaded for offline use.", t);
            ui.add_space(space::XS);
        }
        if let Some(e) = &p.error {
            super::inspector::warning(ui, e, t);
        } else {
            let text = if p.loading && p.results.is_empty() {
                "Asking Scryfall for every printing".to_owned()
            } else if shown.is_empty() && !p.results.is_empty() {
                "No printings match the filter.".to_owned()
            } else {
                let n = if p.total == 1 { "1 printing".to_owned() } else { format!("{} printings", p.total) };
                if shown.len() < p.results.len() {
                    format!("{n}, {} shown. Click one to use it.", shown.len())
                } else {
                    format!("{n}. Click one to use it.")
                }
            };
            ui.horizontal(|ui| {
                if p.loading && p.results.is_empty() {
                    ui.add(egui::Spinner::new().size(12.0));
                }
                ui.label(RichText::new(text).size(type_size::SMALL).color(t.text_muted));
            });
        }
        ui.add_space(space::SM);
        let applying = p.applying.clone();
        let store = if p.offline { crate::offline::Store::open() } else { None };
        let chosen = card_grid(ui, &shown, &mut self.thumbs, t, "check", |c| {
            let year = c.year().map(|y| format!("  \u{b7}  {y}")).unwrap_or_default();
            Tile {
                local: store.as_ref().and_then(|s| s.image(c.faces.first()?)),
                badge: in_use(c).then(|| "In use".to_owned()),
                busy: applying.as_deref() == Some(c.id.as_str()),
                current: in_use(c),
                caption: format!("{}{year}  \u{b7}  {}", c.printing(), c.set_name),
                tip: if in_use(c) {
                    format!("{} ({}) is in use", c.set_name, c.printing())
                } else {
                    format!("Use {} ({})", c.set_name, c.printing())
                },
            }
        });
        let (has_more, loading_more, left) = (p.next.is_some(), p.loading && !p.results.is_empty(), p.total.saturating_sub(p.results.len()));
        if has_more || loading_more {
            ui.add_space(space::XS);
            ui.vertical_centered(|ui| {
                if loading_more {
                    ui.add(egui::Spinner::new().size(16.0));
                } else {
                    let label = if left > 0 { format!("Show more ({left} left)") } else { "Show more".to_owned() };
                    if craft_ui::button(ui, &label, Variant::Secondary).clicked() {
                        more = true;
                    }
                }
            });
            ui.add_space(space::MD);
        }
        if let Some(card) = chosen {
            self.choose_printing(&ctx, card);
        }
        if more {
            self.printings_more(&ctx);
        }
        if close {
            self.picker = None;
        } else if let Some(i) = go {
            self.open_picker(&ctx, i, only_default);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn entry(name: &str, set: Option<&str>, number: &str, default_printing: bool) -> CardEntry {
        CardEntry {
            name: name.into(),
            image: PathBuf::from(format!("/cache/{name}.png")),
            copies: 2,
            set: set.map(str::to_owned),
            number: set.map(|_| number.to_owned()),
            default_printing,
            token: false,
            playtest: None,
        }
    }

    #[test]
    fn a_new_printing_replaces_every_face_of_the_card() {
        let mut cards = vec![
            entry("Delver of Secrets", Some("isd"), "51", true),
            entry("Insectile Aberration", Some("isd"), "51", true),
            entry("Opt", Some("xln"), "65", true),
        ];
        let faces = vec![
            ("Delver of Secrets".to_owned(), PathBuf::from("/new/front.png")),
            ("Insectile Aberration".to_owned(), PathBuf::from("/new/back.png")),
        ];
        // Chosen from the back face: both faces change, the other card doesn't.
        assert_eq!(apply_printing(&mut cards, 1, &faces, "mid", "308"), 2);
        assert_eq!(cards[0].image, Path::new("/new/front.png"));
        assert_eq!(cards[1].image, Path::new("/new/back.png"));
        assert!(cards[..2].iter().all(|c| c.set.as_deref() == Some("mid") && c.number.as_deref() == Some("308") && !c.default_printing));
        assert_eq!(cards[0].copies, 2, "copies stay as they were");
        assert_eq!((cards[2].set.as_deref(), cards[2].default_printing), (Some("xln"), true));
    }

    #[test]
    fn a_card_with_another_name_takes_the_front_face() {
        let mut cards = vec![entry("Bolt", Some("m10"), "146", true)];
        let faces = vec![("Lightning Bolt".to_owned(), PathBuf::from("/new/bolt.png"))];
        assert_eq!(apply_printing(&mut cards, 0, &faces, "lea", "161"), 1);
        assert_eq!((cards[0].name.as_str(), cards[0].printing().as_deref()), ("Lightning Bolt", Some("LEA 161")));
        assert_eq!(apply_printing(&mut cards, 5, &faces, "lea", "161"), 0, "an entry that isn't there changes nothing");
    }

    #[test]
    fn stepping_skips_back_faces_and_own_images() {
        let cards = vec![
            entry("Delver of Secrets", Some("isd"), "51", true),
            entry("Insectile Aberration", Some("isd"), "51", true),
            entry("My art", None, "", false),
            entry("Opt", Some("xln"), "65", false),
            entry("Sol Ring", Some("c21"), "263", true),
        ];
        assert_eq!(step_targets(&cards, false), vec![0, 3, 4]);
        assert_eq!(step_targets(&cards, true), vec![0, 4]);
    }

    #[test]
    fn stepping_through_a_big_list_finds_what_a_card_by_card_look_would() {
        // Each card against every one stepped to before it, as it was first written.
        let one_by_one = |cards: &[CardEntry], only_default: bool| {
            let mut out: Vec<usize> = Vec::new();
            for (i, c) in cards.iter().enumerate() {
                let repeat = out.iter().filter_map(|&j| cards.get(j)).any(|o| same_printing(o, c) && !o.name.eq_ignore_ascii_case(&c.name));
                if has_printings(c) && !repeat && (!only_default || c.default_printing) {
                    out.push(i);
                }
            }
            out
        };
        // Faces in twos and threes, sets in either case, the same card again, and own images.
        let cards: Vec<CardEntry> = (0..600)
            .map(|i| {
                let set = ["isd", "ISD", "mid", "neo"][i % 4];
                let name = ["Delver", "DELVER", "Aberration", "Opt", "Bolt"][i * 7 % 5];
                match i % 9 {
                    0 => entry(name, None, "", false),
                    _ => entry(name, Some(set), &(i % 37).to_string(), i % 3 != 0),
                }
            })
            .collect();
        for only_default in [false, true] {
            assert_eq!(step_targets(&cards, only_default), one_by_one(&cards, only_default));
        }
    }

    #[test]
    fn the_filter_reads_sets_numbers_and_years() {
        let card = SearchCard {
            id: "x".into(),
            name: "Lightning Bolt".into(),
            set: "m10".into(),
            set_name: "Magic 2010".into(),
            number: "146".into(),
            released: "2009-07-17".into(),
            preview_url: None,
            faces: Vec::new(),
        };
        for yes in ["", "M10", "magic 2010", "146", "2009", "magic m10"] {
            assert!(matches(&card, yes), "{yes}");
        }
        for no in ["lea", "14", "2010 alpha"] {
            assert!(!matches(&card, no), "{no}");
        }
        assert_eq!(card.year(), Some("2009"));
    }

    #[test]
    fn late_answers_for_another_card_are_ignored() {
        let mut p = Picker { generation: 2, loading: true, ..Picker::default() };
        let page = SearchPage { cards: Vec::new(), total: 7, ..SearchPage::default() };
        p.receive(1, page.clone(), false);
        assert!(p.loading && p.total == 0);
        p.receive(2, page, false);
        assert!(!p.loading && p.total == 7);
        p.fail(1, "old".into());
        assert!(p.error.is_none());
    }
}
