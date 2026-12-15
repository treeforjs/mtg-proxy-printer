//! The Templates section of the design inspector: a box, an envelope, a folded card, gift
//! tags, a cake topper or a deck box, made to the size typed in and added to the design.
//! A card project can make a deck box for its deck, in a new design.

use egui::{Id, Ui};

use craft_ui::{Toast, Tokens, Variant};

use super::super::App;
use super::super::commands::Mode;
use super::super::doc::Doc;
use super::panel::{font_picker, length, note, row};
use crate::design::games::{Deck, DeckStyle, Sleeves};
use crate::design::template::{self, BoxSize, CARD_SIZES, Flap, Fold, TagShape, Templates, Which};
use crate::design::{Design, Shape, length_text};
use crate::layout::LayoutSettings;

const SECTION: &str = "design_templates";

fn settings_id() -> Id {
    Id::new("design_template_settings")
}

/// What the templates were last made to, kept while the app is open.
fn kept(ctx: &egui::Context) -> Templates {
    ctx.data_mut(|d| d.get_temp(settings_id())).unwrap_or_default()
}

/// The template as the settings make it, made again only when they change: a cake topper
/// welds its letters, which takes a moment.
#[derive(Clone)]
struct Made {
    of: Templates,
    material_w: f64,
    parts: Result<Vec<Vec<Shape>>, String>,
    loose: usize,
}

fn made(ctx: &egui::Context, settings: &Templates, material_w: f64) -> Made {
    let id = Id::new("design_template_made");
    if let Some(m) = ctx.data(|d| d.get_temp::<Made>(id)).filter(|m| m.of == *settings && m.material_w == material_w) {
        return m;
    }
    let parts = settings.make(material_w);
    let loose = match (&parts, settings.which) {
        (Ok(parts), Which::Topper) => parts.iter().flatten().map(template::loose_pieces).sum(),
        _ => 0,
    };
    let m = Made { of: settings.clone(), material_w, parts, loose };
    ctx.data_mut(|d| d.insert_temp(id, m.clone()));
    m
}

/// Two lengths side by side; the new pair when either changes.
fn pair(ui: &mut Ui, (w, h): (f64, f64), inches: bool) -> Option<(f64, f64)> {
    let mut out = None;
    if let Some(v) = length(ui, w, inches, 1.0) {
        out = Some((v, h));
    }
    if let Some(v) = length(ui, h, inches, 1.0) {
        out = Some((w, v));
    }
    out
}

/// A box's width, depth and height, a row each.
fn box_rows(ui: &mut Ui, b: &mut BoxSize, inches: bool, t: &Tokens) {
    for (label, v) in [("Width", &mut b.w), ("Depth", &mut b.d), ("Height", &mut b.h)] {
        if let Some(n) = row(ui, label, t, |ui| length(ui, *v, inches, 1.0)) {
            *v = n;
        }
    }
}

/// A card size from the usual ones.
fn card_sizes(ui: &mut Ui, salt: &str, size: &mut (f64, f64)) {
    let current = CARD_SIZES.iter().find(|(_, w, h)| (w - size.0).abs() < 0.05 && (h - size.1).abs() < 0.05).map_or("Custom", |(n, _, _)| *n);
    egui::ComboBox::from_id_salt(salt).selected_text(current).width(ui.available_width()).show_ui(ui, |ui| {
        for (name, w, h) in CARD_SIZES {
            if ui.selectable_label(current == name, name).clicked() {
                *size = (w, h);
            }
        }
    });
}

/// A deck's cards: their size, how many, the sleeves they're in, and the box's style.
fn deck_rows(ui: &mut Ui, deck: &mut Deck, inches: bool, t: &Tokens) {
    row(ui, "Cards", t, |ui| {
        let near = |c: &crate::layout::CardSize| (c.width - deck.card.0).abs() < 0.05 && (c.height - deck.card.1).abs() < 0.05;
        let current = crate::layout::CARD_SIZES.iter().find(|c| near(c)).map_or("Custom", |c| c.label);
        egui::ComboBox::from_id_salt("design_template_deck_card").selected_text(current).width(ui.available_width()).show_ui(ui, |ui| {
            for c in crate::layout::CARD_SIZES {
                if ui.selectable_label(current == c.label, c.label).clicked() {
                    deck.card = (c.width, c.height);
                }
            }
        });
    });
    if let Some(v) = row(ui, "", t, |ui| pair(ui, deck.card, inches)) {
        deck.card = v;
    }
    row(ui, "How many", t, |ui| ui.add(egui::DragValue::new(&mut deck.cards).range(1..=1000).speed(0.25)));
    row(ui, "Sleeves", t, |ui| {
        egui::ComboBox::from_id_salt("design_template_sleeves").selected_text(deck.sleeves.label()).width(ui.available_width()).show_ui(ui, |ui| {
            for v in Sleeves::ALL {
                if ui.selectable_label(deck.sleeves == v, v.label()).clicked() {
                    deck.sleeves = v;
                }
            }
        });
    });
    row(ui, "Style", t, |ui| choice(ui, &mut deck.style, &DeckStyle::ALL, DeckStyle::label));
}

/// What a deck box holds, and how big it is inside.
fn deck_note(deck: &Deck, inches: bool) -> String {
    let inside = deck.inside();
    let (w, h, deep) = match deck.style {
        DeckStyle::Tuck => (inside.w, inside.h, inside.d),
        DeckStyle::Lid => (inside.w, inside.d, inside.h),
    };
    let (sw, sh) = deck.sleeves.sleeved(deck.card);
    let cards = if deck.cards == 1 { "1 card".to_owned() } else { format!("{} cards", deck.cards) };
    let what = match deck.sleeves {
        Sleeves::None => format!("{cards}, {} × {}", length_text(sw, inches), length_text(sh, inches)),
        s => format!("{cards} in {}, {} × {}", s.label().to_lowercase(), length_text(sw, inches), length_text(sh, inches)),
    };
    format!(
        "Inside it's {} × {} and {} deep: {what}, with room for {} more.",
        length_text(w, inches),
        length_text(h, inches),
        length_text(deep, inches),
        crate::design::games::SPARE_CARDS
    )
}

fn choice<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, all: &[T], label: impl Fn(T) -> &'static str) {
    let mut i = all.iter().position(|v| v == value).unwrap_or(0);
    let labels: Vec<&str> = all.iter().map(|v| label(*v)).collect();
    if craft_ui::segmented(ui, &mut i, &labels).changed()
        && let Some(v) = all.get(i)
    {
        *value = *v;
    }
}

/// The Templates section: open when the design is empty, or when asked for.
pub(super) fn section(ui: &mut Ui, doc: &mut Doc, design: &Design, now: f64, t: &Tokens) {
    let asked = std::mem::take(&mut doc.view.open_templates);
    if asked {
        let id = ui.make_persistent_id(SECTION);
        ui.data_mut(|d| d.insert_persisted(id, true));
    }
    let inches = design.inches;
    craft_ui::section(ui, SECTION, "Templates", design.shapes.is_empty(), |ui| {
        if asked {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
        }
        let mut s = kept(ui.ctx());
        row(ui, "Make", t, |ui| {
            egui::ComboBox::from_id_salt("design_template_which").selected_text(s.which.label()).width(ui.available_width()).show_ui(ui, |ui| {
                for w in Which::ALL {
                    if ui.selectable_label(s.which == w, w.label()).clicked() {
                        s.which = w;
                    }
                }
            });
        });
        match s.which {
            Which::TuckBox => box_rows(ui, &mut s.tuck, inches, t),
            Which::LidBox => {
                box_rows(ui, &mut s.lidded, inches, t);
                if let Some(v) = row(ui, "Lid", t, |ui| length(ui, s.lid, inches, 1.0)) {
                    s.lid = v;
                }
            }
            Which::Envelope => {
                row(ui, "For a card", t, |ui| card_sizes(ui, "design_template_envelope", &mut s.envelope));
                if let Some(v) = row(ui, "", t, |ui| pair(ui, s.envelope, inches)) {
                    s.envelope = v;
                }
                row(ui, "Flap", t, |ui| choice(ui, &mut s.flap, &Flap::ALL, Flap::label));
            }
            Which::Card => {
                row(ui, "Size", t, |ui| card_sizes(ui, "design_template_card", &mut s.card));
                if let Some(v) = row(ui, "", t, |ui| pair(ui, s.card, inches)) {
                    s.card = v;
                }
                row(ui, "Fold", t, |ui| choice(ui, &mut s.fold, &Fold::ALL, Fold::label));
                if let Some(v) = row(ui, "Corners", t, |ui| length(ui, s.corner, inches, 0.0)) {
                    s.corner = v;
                }
            }
            Which::Tags => {
                if let Some(v) = row(ui, "Size", t, |ui| pair(ui, s.tag, inches)) {
                    s.tag = v;
                }
                if let Some(v) = row(ui, "Hole", t, |ui| length(ui, s.hole, inches, 0.0)) {
                    s.hole = v;
                }
                row(ui, "Corners", t, |ui| choice(ui, &mut s.tag_shape, &TagShape::ALL, TagShape::label));
                row(ui, "How many", t, |ui| ui.add(egui::DragValue::new(&mut s.tags).range(1..=50).speed(0.1)));
            }
            Which::Topper => {
                row(ui, "Words", t, |ui| ui.add(egui::TextEdit::singleline(&mut s.words).desired_width(f32::INFINITY)));
                row(ui, "Font", t, |ui| font_picker(ui, "design_template_font", &mut s.font));
                if let Some(v) = row(ui, "Width", t, |ui| length(ui, s.topper_w, inches, 1.0)) {
                    s.topper_w = v;
                }
                if let Some(v) = row(ui, "Stakes", t, |ui| length(ui, s.stake, inches, 1.0)) {
                    s.stake = v;
                }
            }
            Which::DeckBox => deck_rows(ui, &mut s.deck, inches, t),
        }
        note(ui, s.which.about(), t);
        if s.which == Which::DeckBox {
            note(ui, &deck_note(&s.deck, inches), t);
        }
        let m = made(ui.ctx(), &s, design.material.w);
        let mut add = None;
        match &m.parts {
            Err(e) => super::super::inspector::warning(ui, e, t),
            Ok(parts) => {
                if let Some(b) = template::bounds(parts) {
                    let size = format!("{} × {}", crate::design::length_text(b.w(), inches), crate::design::length_text(b.h(), inches));
                    if b.w() > design.material.w + 1e-6 || b.h() > design.material.h + 1e-6 {
                        let material = format!(
                            "{} × {}",
                            crate::design::length_text(design.material.w, inches),
                            crate::design::length_text(design.material.h, inches)
                        );
                        super::super::inspector::warning(
                            ui,
                            &format!(
                                "It comes out {size}, bigger than the {material} material. Make it smaller, or choose a bigger mat or material under Mat."
                            ),
                            t,
                        );
                    } else {
                        note(ui, &format!("It comes out {size}. Folds are scored."), t);
                    }
                }
                if m.loose > 0 {
                    let pieces = if m.loose == 1 { "1 piece isn't".to_owned() } else { format!("{} pieces aren't", m.loose) };
                    super::super::inspector::warning(
                        ui,
                        &format!(
                            "{pieces} joined to the rest, like the dot of an i, and will come loose when it's cut. Weld a small shape over each to join it, or choose another font."
                        ),
                        t,
                    );
                }
                if craft_ui::button(ui, &format!("Add the {}", s.which.label().to_lowercase()), Variant::Primary).clicked() {
                    add = Some(parts.clone());
                }
            }
        }
        ui.data_mut(|d| d.insert_temp(settings_id(), s));
        if let Some(parts) = add {
            let mut ids = Vec::new();
            doc.edit_design("", now, |d| ids = d.add_template(parts));
            doc.view.selection = ids;
        }
    });
}

impl App {
    /// Whether a command for a card project's deck can run now; None for other commands.
    pub(in crate::app) fn deck_command_enabled(&self, id: &str) -> Option<bool> {
        let deck = self.doc().is_some_and(|d| !d.project.is_design() && !d.project.cards.is_empty());
        match id {
            "cards.deck_box" => Some(deck),
            _ => None,
        }
    }

    /// Run a command for a card project's deck. False for other commands.
    pub(in crate::app) fn run_deck_command(&mut self, ctx: &egui::Context, id: &str) -> bool {
        match id {
            "cards.deck_box" => self.deck_box_for_deck(ctx),
            _ => return false,
        }
        true
    }

    /// A new design with a deck box in it for the open project's cards, at their size, and
    /// the Templates section open to change it.
    fn deck_box_for_deck(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let Some(d) = self.doc().filter(|d| !d.project.is_design() && !d.project.cards.is_empty()) else { return };
        let (title, layout) = (d.title(), d.project.layout.clone());
        let mut s = kept(ctx);
        s.which = Which::DeckBox;
        s.deck.cards = u32::try_from(d.project.total_cards()).unwrap_or(u32::MAX);
        s.deck.card = crate::layout::card_size(&layout.card).map_or(Deck::default().card, |c| (c.width, c.height));
        ctx.data_mut(|d| d.insert_temp(settings_id(), s.clone()));
        let Some(doc) = self.design_for_deck(&title, layout, "deck box") else { return };
        let Some(material_w) = doc.design().map(|d| d.material.w) else { return };
        match s.make(material_w) {
            Ok(parts) => doc.edit_design("", now, |d| {
                d.add_template(parts);
            }),
            Err(e) => self.toasts.push(Toast::error(e)),
        }
    }

    /// Open a new design for a card project's deck, named after it, printing on its paper
    /// with its registration marks, with the Templates section open.
    fn design_for_deck(&mut self, title: &str, layout: LayoutSettings, what: &str) -> Option<&mut Doc> {
        self.new_design();
        self.home = false;
        self.mode = Mode::Cards;
        let doc = self.doc_mut()?;
        doc.name = Some(format!("{title} {what}"));
        doc.project.layout = layout;
        doc.relayout();
        doc.view.open_templates = true;
        Some(doc)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::App;
    use super::*;
    use egui::{Pos2, Rect, Vec2};

    fn frame(ctx: &egui::Context, app: &mut App, time: &mut f64) {
        *time += 0.05;
        let input =
            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))), time: Some(*time), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    }

    #[test]
    fn templates_open_from_the_rail_and_each_is_made_as_set() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        // Asked for from the home screen, it starts a design, with the section open.
        assert!(app.command_enabled("design.templates"));
        app.pending.push("design.templates".into());
        frame(&ctx, &mut app, &mut time);
        assert!(app.designing());
        frame(&ctx, &mut app, &mut time);
        assert!(!app.doc().unwrap().view.open_templates, "opened once");
        let made_id = Id::new("design_template_made");
        for which in Which::ALL {
            ctx.data_mut(|d| d.insert_temp(settings_id(), Templates { which, ..Templates::default() }));
            frame(&ctx, &mut app, &mut time);
            let m = ctx.data(|d| d.get_temp::<Made>(made_id)).unwrap();
            assert_eq!(m.of.which, which);
            assert!(m.parts.is_ok(), "{which:?}: {:?}", m.parts.err());
            assert_eq!(m.loose, 0, "{which:?}");
        }
        // Words that leave a piece loose say so; settings that can't be made say why.
        ctx.data_mut(|d| d.insert_temp(settings_id(), Templates { which: Which::Topper, words: "Hi".into(), ..Templates::default() }));
        frame(&ctx, &mut app, &mut time);
        assert_eq!(ctx.data(|d| d.get_temp::<Made>(made_id)).unwrap().loose, 1);
        ctx.data_mut(|d| d.insert_temp(settings_id(), Templates { which: Which::Topper, words: String::new(), ..Templates::default() }));
        frame(&ctx, &mut app, &mut time);
        assert!(ctx.data(|d| d.get_temp::<Made>(made_id)).unwrap().parts.is_err());
        assert_eq!(kept(&ctx).which, Which::Topper, "the settings are kept");
    }

    #[test]
    fn a_card_project_makes_a_deck_box_for_its_deck() {
        use crate::project::{CardEntry, Project};
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        assert!(!app.command_enabled("cards.deck_box"), "no deck");
        let card = |name: &str, copies| CardEntry { copies, ..CardEntry::from_image(std::path::Path::new(name)) };
        let mut project = Project { cards: vec![card("island.png", 40), card("brainstorm.png", 20)], ..Project::default() };
        project.layout.card = "poker".into();
        project.layout.paper = "a4".into();
        let id = app.new_doc_id();
        let mut doc = Doc::new(id, project, None);
        doc.name = Some("Mono Blue".into());
        app.add_doc(doc);
        assert!(app.command_enabled("cards.deck_box"));
        app.pending.push("cards.deck_box".into());
        frame(&ctx, &mut app, &mut time);
        // A new design, named for the deck, printing on its paper.
        assert!(app.designing());
        assert!(!app.command_enabled("cards.deck_box"), "not from a design");
        let doc = app.doc().unwrap();
        assert_eq!(doc.title(), "Mono Blue deck box");
        assert_eq!(doc.project.layout.paper, "a4");
        // The Templates section is set to the deck: 60 poker-size cards.
        let s = kept(&ctx);
        assert_eq!(s.which, Which::DeckBox);
        assert_eq!((s.deck.cards, s.deck.card), (60, (63.5, 88.9)));
        // The box is in it, folds and all, as one undo step.
        let design = doc.design().unwrap();
        let inside = s.deck.inside();
        assert_eq!(design.shapes.len(), 2);
        let folds = design.shapes.iter().find(|s| s.op == crate::design::Op::Score).unwrap();
        let tall = folds.polys().iter().filter(|p| ((p.pts[1].1 - p.pts[0].1).abs() - inside.h).abs() < 0.01).count();
        assert_eq!(tall, 4, "the walls are as tall as a sleeved poker card and a little more");
        assert!(inside.h > 88.9 + 3.0 && inside.w > 63.5 + 3.0);
        let doc = app.doc_mut().unwrap();
        assert!(doc.undo());
        assert!(doc.design().unwrap().shapes.is_empty());
        assert!(!doc.can_undo());
    }
}
