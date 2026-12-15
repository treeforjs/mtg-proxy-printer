//! The Templates section of the design inspector: a box, an envelope, a folded card, gift
//! tags, a cake topper, a deck box, card dividers or counters, made to the size typed in and
//! added to the design. A card project can make a deck box or dividers for its deck, in a
//! new design. Dividers and counters print: they're laid out on the page the design prints,
//! page after page, and added all at once. A jigsaw puzzle goes over the selected picture,
//! when there's one. A QR code or barcode prints like them, or is cut from vinyl. A monogram
//! is welded into one piece, or kept as letters. Paper dice print their numbers like
//! counters, or have them drawn with the pen. A cone or cylinder is split to fit the
//! design's material. A pop-up card stands up the selected picture or shape, and a shadow
//! box is made from the selected picture, in layers. Papercraft unfolds a model opened from
//! a file (or the little house), printed like dividers or cut with its numbers drawn.
//! A quilt block's pieces keep the colours of their fabrics. A life counter prints like
//! dividers, with the selected picture, if there's one, on its front. A pillow box says how
//! its arcs come out, a gable box how its roof and handle do, and a box with a hinged lid how
//! much deeper its lid is.

use egui::{Id, Ui};

use craft_ui::{Toast, Tokens, Variant};

use super::super::commands::Mode;
use super::super::doc::Doc;
use super::super::jobs::Msg;
use super::super::{App, plural};
use super::panel::{font_picker, length, note, row};
use crate::design::codes::{self, Code, Codes, Correction, Finish, Symbology};
use crate::design::deck_box::{self, CardArt, Crop, DeckFace, NameAlso};
use crate::design::dial::{self, Dial, Range};
use crate::design::dice::{self, Dice, Die, Numbers, SizeBy};
use crate::design::games::{self, COUNTERS, CounterShape, Counters, Deck, DeckLabels, DeckStyle, MOST_OF_EACH, Pages, Sheet, Sleeves};
use crate::design::gift_box::{self, Gable, Pillow};
use crate::design::jigsaw::{self, Jigsaw};
use crate::design::monogram::{self, Frame as MonogramFrame, Monogram, Style};
use crate::design::papercraft::{self, Papercraft};
use crate::design::popup::{self, Pop, PopUp, PopUpCard};
use crate::design::rolled::{self, Form, Join, Rolled};
use crate::design::sewing::{self, Block, Quilt};
use crate::design::shadow::{self, Nearest, ShadowBox};
use crate::design::template::{self, BoxSize, CARD_SIZES, Flap, Fold, TagShape, Templates, Which};
use crate::design::{Design, Op, Shape, length_text};
use crate::layout::LayoutSettings;

const SECTION: &str = "design_templates";
/// The job that looks up a deck's sets and colours for its dividers.
const LOOKUP_JOB: &str = "Looking up the deck";

pub(super) fn settings_id() -> Id {
    Id::new("design_template_settings")
}

/// What the templates were last made to, kept while the app is open.
fn kept(ctx: &egui::Context) -> Templates {
    ctx.data_mut(|d| d.get_temp(settings_id())).unwrap_or_default()
}

/// The template as the settings make it, made again only when they change: a cake topper
/// welds its letters, which takes a moment. One that prints is made on the page the design
/// prints (`sheet`), page after page, in `pages` (and all its pieces are in `parts` too).
#[derive(Clone)]
struct Made {
    of: Templates,
    material_w: f64,
    sheet: Option<Result<Sheet, String>>,
    parts: Result<Vec<Vec<Shape>>, String>,
    pages: Option<Pages>,
    loose: usize,
}

fn made(ctx: &egui::Context, settings: &Templates, material_w: f64, sheet: Option<Result<Sheet, String>>) -> Made {
    let id = Id::new("design_template_made");
    if let Some(m) = ctx.data(|d| d.get_temp::<Made>(id)).filter(|m| m.of == *settings && m.material_w == material_w && m.sheet == sheet) {
        return m;
    }
    let (parts, pages) = match &sheet {
        // Papercraft keeps its pages, to say what it came to.
        None if settings.which == Which::Papercraft => match settings.make_on(&Sheet::across(material_w)) {
            Ok(p) => (Ok(p.clone().parts()), Some(p)),
            Err(e) => (Err(e), None),
        },
        None => (settings.make(material_w), None),
        Some(Err(e)) => (Err(e.clone()), None),
        Some(Ok(sheet)) => match settings.make_on(sheet) {
            Ok(p) => (Ok(p.clone().parts()), Some(p)),
            Err(e) => (Err(e), None),
        },
    };
    let loose = match (&parts, settings.which) {
        (Ok(parts), Which::Topper) => parts.iter().flatten().map(template::loose_pieces).sum(),
        (Ok(parts), Which::Monogram) if settings.monogram.welded => parts.iter().flatten().map(template::loose_pieces).sum(),
        _ => 0,
    };
    let m = Made { of: settings.clone(), material_w, sheet, parts, pages, loose };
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

/// A pillow box's width, length and depth, closed, a row each.
fn pillow_rows(ui: &mut Ui, p: &mut Pillow, inches: bool, t: &Tokens) {
    for (label, v) in [("Width", &mut p.w), ("Length", &mut p.l), ("Depth", &mut p.d)] {
        if let Some(n) = row(ui, label, t, |ui| length(ui, *v, inches, 1.0)) {
            *v = n;
        }
    }
}

/// How a pillow box's faces and arcs come out, and how long it is down the middle.
fn pillow_note(ui: &mut Ui, p: &Pillow, inches: bool, t: &Tokens) {
    let Ok(f) = gift_box::pillow_face(p) else { return };
    note(
        ui,
        &format!(
            "Each face is {} across laid flat, and the arcs at its ends dip {} into it, half the depth, so the two flaps at each end meet in the middle of it. Down the middle it's {} long between its ends.",
            length_text(f.a, inches),
            length_text(f.h, inches),
            length_text(p.l - p.d, inches)
        ),
        t,
    );
}

/// A gable box's width, depth and height inside, and its handle's height, a row each.
fn gable_rows(ui: &mut Ui, g: &mut Gable, inches: bool, t: &Tokens) {
    for (label, v) in [("Width", &mut g.w), ("Depth", &mut g.d), ("Height", &mut g.h), ("Handle", &mut g.handle)] {
        if let Some(n) = row(ui, label, t, |ui| length(ui, *v, inches, 1.0)) {
            *v = n;
        }
    }
}

/// How high a gable box's roof rises, the hole in its handle, and which way its folds go.
fn gable_note(ui: &mut Ui, g: &Gable, inches: bool, t: &Tokens) {
    let (w, h) = gift_box::handle_hole(g);
    note(
        ui,
        &format!(
            "The roof rises {} at 60° to the handle, its ends triangles with equal sides, and the hole through the handle is {} × {}. The handle stands {} above the roof.",
            length_text(gift_box::rise(g.d), inches),
            length_text(w, inches),
            length_text(h, inches),
            length_text(g.handle, inches)
        ),
        t,
    );
    note(
        ui,
        "Looking at the outside, every fold folds away from you but the two where the roof meets the handle, which fold towards you: they're a shape of their own, Gable box valley folds.",
        t,
    );
}

/// How deep a hinged lid is, and why, and how long its tuck flap.
fn hinged_note(ui: &mut Ui, b: &BoxSize, inches: bool, t: &Tokens) {
    note(
        ui,
        &format!(
            "The lid is {} deep, {} deeper than the box, so it closes over the tops of the back and the front: card is taken to be {} thick. Its flap tucks {} in behind the front.",
            length_text(b.d + gift_box::LID_OVER_MM, inches),
            length_text(gift_box::LID_OVER_MM, inches),
            length_text(gift_box::CARD_MM, inches),
            length_text(gift_box::tuck_flap(b), inches)
        ),
        t,
    );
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

/// The size of a deck's cards, from the usual ones or typed in.
fn card_rows(ui: &mut Ui, deck: &mut Deck, inches: bool, t: &Tokens) {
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
}

/// What a deck's cards are in.
fn sleeve_row(ui: &mut Ui, deck: &mut Deck, t: &Tokens) {
    row(ui, "Sleeves", t, |ui| {
        egui::ComboBox::from_id_salt("design_template_sleeves").selected_text(deck.sleeves.label()).width(ui.available_width()).show_ui(ui, |ui| {
            for v in Sleeves::ALL {
                if ui.selectable_label(deck.sleeves == v, v.label()).clicked() {
                    deck.sleeves = v;
                }
            }
        });
    });
}

/// A deck box: the deck's cards, how many, the sleeves they're in, and the box's style.
fn deck_rows(ui: &mut Ui, deck: &mut Deck, inches: bool, t: &Tokens) {
    card_rows(ui, deck, inches, t);
    row(ui, "How many", t, |ui| ui.add(egui::DragValue::new(&mut deck.cards).range(1..=1000).speed(0.25)));
    sleeve_row(ui, deck, t);
    row(ui, "Style", t, |ui| choice(ui, &mut deck.style, &DeckStyle::ALL, DeckStyle::label));
}

/// Why the art chosen for a deck box couldn't be read, while it can't.
fn art_error_id() -> Id {
    Id::new("design_template_art_error")
}

/// What a deck box prints on its outside: the deck's name and a card's art on the front,
/// the name on the spine or the top too, and the colour of the whole box.
fn face_rows(ui: &mut Ui, deck: &Deck, face: &mut DeckFace, t: &Tokens) {
    row(ui, "", t, |ui| {
        ui.checkbox(&mut face.print, "Print the front")
            .on_hover_text("Print the deck's name and a card's art on the box, then cut it out where it printed")
    });
    if !face.print {
        return;
    }
    row(ui, "Name", t, |ui| ui.add(egui::TextEdit::singleline(&mut face.name).hint_text("The deck's name").desired_width(f32::INFINITY)));
    // A card chosen, or none; or the same card cropped another way.
    let mut pick: Option<Option<(String, std::path::PathBuf)>> = None;
    let current = face.art.as_ref().map_or_else(|| "None".to_owned(), |a| a.name.clone());
    row(ui, "Art", t, |ui| {
        ui.add_enabled_ui(!face.cards.is_empty(), |ui| {
            egui::ComboBox::from_id_salt("design_template_art").selected_text(current).width(ui.available_width()).show_ui(ui, |ui| {
                if ui.selectable_label(face.art.is_none(), "None").clicked() {
                    pick = Some(None);
                }
                for (name, path) in &face.cards {
                    if ui.selectable_label(face.art.as_ref().is_some_and(|a| a.path == *path), name).clicked() {
                        pick = Some(Some((name.clone(), path.clone())));
                    }
                }
            });
        });
    });
    let mut crop = face.art.as_ref().map_or_else(Crop::default, |a| a.crop);
    if face.art.is_some() {
        row(ui, "", t, |ui| choice(ui, &mut crop, &Crop::ALL, Crop::label));
    }
    let wanted = match pick {
        Some(p) => Some(p),
        None => face.art.as_ref().filter(|a| a.crop != crop).map(|a| Some((a.name.clone(), a.path.clone()))),
    };
    match wanted {
        Some(None) => {
            face.art = None;
            ui.data_mut(|d| d.remove_temp::<String>(art_error_id()));
        }
        Some(Some((name, path))) => match CardArt::read(&name, &path, crop, deck.card) {
            Ok(art) => {
                face.art = Some(art);
                ui.data_mut(|d| d.remove_temp::<String>(art_error_id()));
            }
            Err(e) => {
                ui.data_mut(|d| d.insert_temp(art_error_id(), format!("Couldn't take the art from {name}: {e}")));
            }
        },
        None => {}
    }
    if let Some(e) = ui.data(|d| d.get_temp::<String>(art_error_id())) {
        super::super::inspector::warning(ui, &e, t);
    }
    if face.cards.is_empty() {
        note(ui, "The art comes from a deck's cards: choose Make a deck box for this deck in its project.", t);
    }
    if !NameAlso::of(deck.style).contains(&face.also) {
        face.also = NameAlso::Spine;
    }
    row(ui, "Name too", t, |ui| choice(ui, &mut face.also, NameAlso::of(deck.style), NameAlso::label));
    row(ui, "Colour", t, |ui| egui::color_picker::color_edit_button_srgb(ui, &mut face.colour));
    note(
        ui,
        "It prints, then cuts: the colour over the whole box and a little past its outline, the name and the art on the front. The folds are still scored: fold it with the print outwards.",
        t,
    );
}

/// Card dividers: the cards they're for, how their tabs step across, and their labels,
/// typed in or filled in by set or colour.
fn divider_rows(ui: &mut Ui, s: &mut Templates, inches: bool, t: &Tokens) {
    card_rows(ui, &mut s.deck, inches, t);
    sleeve_row(ui, &mut s.deck, t);
    let d = &mut s.dividers;
    row(ui, "Tabs", t, |ui| ui.add(egui::DragValue::new(&mut d.tabs).range(3..=5).speed(0.05).suffix(" across")));
    row(ui, "Labels", t, |ui| ui.add(egui::TextEdit::multiline(&mut d.labels).desired_rows(4).desired_width(f32::INFINITY)));
    let sets = d.deck.as_ref().map(|k| k.sets.join("\n")).filter(|s| !s.is_empty());
    let colours = d.deck.as_ref().map(|k| k.colours.join("\n")).filter(|c| !c.is_empty()).unwrap_or_else(games::all_colours);
    let mut fill = None;
    row(ui, "", t, |ui| {
        ui.add_enabled_ui(sets.is_some(), |ui| {
            if craft_ui::button(ui, "By set", Variant::Secondary).clicked() {
                fill.clone_from(&sets);
            }
        });
        if craft_ui::button(ui, "By colour", Variant::Secondary).clicked() {
            fill = Some(colours);
        }
    });
    if let Some(labels) = fill {
        d.labels = labels;
    }
    match &d.deck {
        Some(k) => {
            let mut text = format!("From {}: {} and {}.", k.name, plural(k.sets.len(), "set"), plural(k.colours.len(), "colour"));
            if k.unknown > 0 {
                let cards = if k.unknown == 1 { "1 card's colour isn't".to_owned() } else { format!("{} cards' colours aren't", k.unknown) };
                text.push_str(&format!(" {cards} known: pictures of your own, or cards Scryfall couldn't find."));
            }
            note(ui, &text, t);
        }
        None => note(ui, "By set takes a deck: choose Make card dividers for this deck in its project. By colour gives all seven colours.", t),
    }
}

/// Counters: their size and shape, and how many of each.
fn counter_rows(ui: &mut Ui, c: &mut Counters, inches: bool, t: &Tokens) {
    if let Some(v) = row(ui, "Size", t, |ui| length(ui, c.size, inches, 8.0)) {
        c.size = v;
    }
    row(ui, "Shape", t, |ui| choice(ui, &mut c.shape, &CounterShape::ALL, CounterShape::label));
    egui::Grid::new("design_template_counters").num_columns(4).spacing([8.0, 4.0]).show(ui, |ui| {
        for (k, ((name, _), n)) in COUNTERS.iter().zip(c.counts.iter_mut()).enumerate() {
            ui.label(*name);
            ui.add(egui::DragValue::new(n).range(0..=MOST_OF_EACH).speed(0.1));
            if k % 2 == 1 {
                ui.end_row();
            }
        }
    });
    row(ui, "Your own", t, |ui| {
        ui.add(egui::TextEdit::singleline(&mut c.own).hint_text("Words").desired_width(120.0));
        ui.add(egui::DragValue::new(&mut c.own_count).range(0..=MOST_OF_EACH).speed(0.1));
    });
}

/// A jigsaw: its size (the picture's, when it's over one), its pieces and their tabs.
fn jigsaw_rows(ui: &mut Ui, j: &mut Jigsaw, picture: Option<(f64, f64)>, inches: bool, t: &Tokens) {
    match picture {
        Some((w, h)) => note(ui, &format!("Over the selected picture, {} × {}.", length_text(w, inches), length_text(h, inches)), t),
        None => {
            if let Some(v) = row(ui, "Size", t, |ui| pair(ui, j.size, inches)) {
                j.size = v;
            }
        }
    }
    row(ui, "Pieces", t, |ui| {
        ui.add(egui::DragValue::new(&mut j.across).range(1..=jigsaw::MOST_PIECES).speed(0.05).suffix(" across"));
        ui.add(egui::DragValue::new(&mut j.down).range(1..=jigsaw::MOST_PIECES).speed(0.05).suffix(" down"));
    });
    let (lo, hi) = jigsaw::TAB_RANGE;
    row(ui, "Tabs", t, |ui| {
        ui.add(egui::Slider::new(&mut j.tab, lo..=hi).suffix("%").max_decimals(0)).on_hover_text("How far each tab reaches into the piece next to it")
    });
    row(ui, "Varied", t, |ui| {
        ui.add(egui::Slider::new(&mut j.vary, 0.0..=100.0).suffix("%").max_decimals(0))
            .on_hover_text("How much each tab's size, place and neck differ from the next")
    });
    if let Some(v) = row(ui, "Corners", t, |ui| length(ui, j.corner, inches, 0.0)) {
        j.corner = v;
    }
    row(ui, "", t, |ui| {
        if craft_ui::button(ui, "Shuffle", Variant::Secondary).on_hover_text("Other tabs, going other ways").clicked() {
            j.shuffle();
        }
    });
}

/// How many pieces a jigsaw has and how big they are, and over a picture, whether the design
/// can print it to cut the pieces where it printed.
fn jigsaw_note(ui: &mut Ui, j: &Jigsaw, over: bool, design: &Design, doc: &Doc, t: &Tokens) {
    let (w, h) = j.piece();
    let inches = design.inches;
    note(ui, &format!("{} pieces, each about {} × {}.", j.pieces(), length_text(w, inches), length_text(h, inches)), t);
    if over && let Err(e) = crate::design::print::page(design, &doc.project.layout) {
        super::super::inspector::warning(ui, &format!("The picture prints, then the pieces are cut where it printed. {e}"), t);
    }
}

/// A QR code or barcode: what it says, how big it is, and whether it prints or is cut.
fn code_rows(ui: &mut Ui, c: &mut Codes, code: Code, inches: bool, t: &Tokens) {
    match code {
        Code::Qr => {
            row(ui, "Says", t, |ui| ui.add(egui::TextEdit::singleline(&mut c.qr).hint_text("Text or a link").desired_width(f32::INFINITY)));
            row(ui, "Correction", t, |ui| choice(ui, &mut c.correction, &Correction::ALL, Correction::label));
            note(ui, "How much of it can be scuffed or covered and still read. More makes more squares, and smaller ones.", t);
            if let Some(v) = row(ui, "Size", t, |ui| length(ui, c.qr_size, inches, 5.0)) {
                c.qr_size = v;
            }
        }
        Code::Bar => {
            row(ui, "Kind", t, |ui| choice(ui, &mut c.symbology, &Symbology::ALL, Symbology::label));
            let (says, hint) = match c.symbology {
                Symbology::Code128 => (&mut c.barcode, "Letters and digits"),
                Symbology::Ean13 => (&mut c.ean, "12 digits, or 13 with the check digit"),
            };
            row(ui, "Says", t, |ui| ui.add(egui::TextEdit::singleline(says).hint_text(hint).desired_width(f32::INFINITY)));
            if let Some(v) = row(ui, "Size", t, |ui| pair(ui, c.bars, inches)) {
                c.bars = v;
            }
            row(ui, "", t, |ui| ui.checkbox(&mut c.words, "Words under the bars"));
        }
    }
    row(ui, "Finish", t, |ui| choice(ui, &mut c.finish, &Finish::ALL, Finish::label));
    if c.finish == Finish::Print {
        row(ui, "How many", t, |ui| ui.add(egui::DragValue::new(&mut c.copies).range(1..=codes::MOST_COPIES).speed(0.1)));
    }
}

/// How big a code's squares or bars come out, and cut from vinyl, the weeding it takes and
/// the room to leave round it.
fn code_note(ui: &mut Ui, c: &Codes, code: Code, inches: bool, t: &Tokens) {
    let Some((m, quiet, small)) = codes::advice(c, code) else { return };
    let each = match code {
        Code::Qr => format!("Each square is {}.", length_text(m, inches)),
        Code::Bar => format!("The narrowest bars are {} wide.", length_text(m, inches)),
    };
    match c.finish {
        Finish::Print => note(ui, &each, t),
        Finish::Cut => {
            let room = length_text(quiet, inches);
            note(ui, &format!("{each} Weed out the vinyl between them, and stick it down with {room} clear all round, so it can be read."), t);
            if let Some(w) = small {
                super::super::inspector::warning(ui, &w, t);
            }
        }
    }
}

/// A monogram: its initials, style and font, and how big and how close its parts are.
fn monogram_rows(ui: &mut Ui, m: &mut Monogram, inches: bool, t: &Tokens) {
    row(ui, "Style", t, |ui| choice(ui, &mut m.style, &Style::ALL, Style::label));
    let (label, hint) = match m.style {
        Style::Split => ("Letter", "A letter"),
        _ => ("Initials", "Up to three"),
    };
    let most = if m.style == Style::Split { 1 } else { monogram::MOST_INITIALS };
    row(ui, label, t, |ui| ui.add(egui::TextEdit::singleline(&mut m.initials).char_limit(most).hint_text(hint).desired_width(120.0)));
    if m.style == Style::Split {
        row(ui, "Word", t, |ui| ui.add(egui::TextEdit::singleline(&mut m.word).desired_width(f32::INFINITY)));
    }
    row(ui, "Font", t, |ui| font_picker(ui, "design_template_monogram_font", &mut m.font));
    if m.style == Style::Framed {
        row(ui, "Frame", t, |ui| choice(ui, &mut m.frame, &MonogramFrame::ALL, MonogramFrame::label));
    }
    if let Some(v) = row(ui, "Size", t, |ui| length(ui, m.size, inches, 15.0)) {
        m.size = v;
    }
    if m.style != Style::Split
        && let Some(v) = row(ui, "Spacing", t, |ui| length(ui, m.spacing, inches, -20.0))
    {
        m.spacing = v;
    }
    if m.style != Style::Classic {
        let what = if m.style == Style::Framed { "Frame" } else { "Bars" };
        if let Some(v) = row(ui, what, t, |ui| length(ui, m.thickness, inches, 0.5)) {
            m.thickness = v;
        }
        if let Some(v) = row(ui, "Gap", t, |ui| length(ui, m.gap, inches, -10.0)) {
            m.gap = v;
        }
    }
    note(
        ui,
        match m.style {
            Style::Split => "Less than 0, the gap runs the word into the bars, so it's joined to them.",
            Style::Framed => "Spacing less than 0 overlaps the letters; a gap less than 0 runs them into the frame.",
            Style::Classic => "Spacing less than 0 overlaps the letters, so they're joined.",
        },
        t,
    );
    row(ui, "", t, |ui| ui.checkbox(&mut m.welded, "Weld into one piece"));
}

/// Paper dice: which, how big, how they're numbered and how many.
fn dice_rows(ui: &mut Ui, d: &mut Dice, inches: bool, t: &Tokens) {
    row(ui, "Die", t, |ui| {
        egui::ComboBox::from_id_salt("design_template_die").selected_text(d.die.label()).width(ui.available_width()).show_ui(ui, |ui| {
            for v in Die::ALL {
                if ui.selectable_label(d.die == v, v.label()).clicked() {
                    d.die = v;
                }
            }
        });
    });
    row(ui, "Size by", t, |ui| choice(ui, &mut d.by, &SizeBy::ALL, SizeBy::label));
    if let Some(v) = row(ui, "Size", t, |ui| length(ui, d.size, inches, 5.0)) {
        d.size = v;
    }
    row(ui, "Numbers", t, |ui| choice(ui, &mut d.numbers, &Numbers::ALL, Numbers::label));
    if d.numbers == Numbers::Printed {
        row(ui, "Colour", t, |ui| egui::color_picker::color_edit_button_srgb(ui, &mut d.colour));
    }
    row(ui, "How many", t, |ui| ui.add(egui::DragValue::new(&mut d.count).range(1..=dice::MOST_DICE).speed(0.1)));
}

/// How big a die comes out, and what its numbers take.
fn dice_note(ui: &mut Ui, d: &Dice, inches: bool, t: &Tokens) {
    let (edge, height) = d.measures();
    let edges = if d.die == Die::D10 { "Its long edges are" } else { "Its edges are" };
    note(ui, &format!("{edges} {}, and it stands {} tall.", length_text(edge, inches), length_text(height, inches)), t);
    match d.numbers {
        Numbers::Printed => note(ui, "The numbers print, then each die is cut out where it printed and its folds are scored.", t),
        Numbers::Pen => {
            note(ui, &format!("The pen draws the numbers in {} before the folds are scored: put a fine pen in the other holder.", dice::PEN_FONT), t)
        }
        Numbers::None => {}
    }
}

/// A cone or cylinder: what it is, its measurements, and how its ends join.
fn rolled_rows(ui: &mut Ui, r: &mut Rolled, inches: bool, t: &Tokens) {
    row(ui, "Shape", t, |ui| {
        egui::ComboBox::from_id_salt("design_template_rolled").selected_text(r.form.label()).width(ui.available_width()).show_ui(ui, |ui| {
            for v in Form::ALL {
                if ui.selectable_label(r.form == v, v.label()).clicked() {
                    r.form = v;
                }
            }
        });
    });
    let min = rolled::MIN_MM;
    let mut lengths: Vec<(&str, &mut f64, f64)> = match r.form {
        Form::Lampshade => vec![("Top", &mut r.shade.0, 0.0), ("Bottom", &mut r.shade.1, min), ("Height", &mut r.shade.2, min)],
        Form::Hat => vec![("Bottom", &mut r.hat.0, min), ("Height", &mut r.hat.1, min)],
        Form::Sleeve => vec![
            ("Cup rim", &mut r.cup.0, min),
            ("Cup base", &mut r.cup.1, min),
            ("Cup height", &mut r.cup.2, min),
            ("Sleeve", &mut r.sleeve.0, min),
            ("Below rim", &mut r.sleeve.1, 0.0),
        ],
        Form::Cylinder => vec![("Diameter", &mut r.tube.0, min), ("Height", &mut r.tube.1, min)],
    };
    for (label, v, least) in &mut lengths {
        if let Some(n) = row(ui, label, t, |ui| length(ui, **v, inches, *least)) {
            **v = n;
        }
    }
    if r.form == Form::Sleeve {
        note(ui, "Measure across the cup's rim and its base, and how tall it is. The sleeve is as tall as you say, from as far below the rim.", t);
    }
    row(ui, "Join", t, |ui| choice(ui, &mut r.join, &Join::ALL, Join::label));
    if let Some(v) = row(ui, "Width", t, |ui| length(ui, r.join_w, inches, 2.0)) {
        r.join_w = v;
    }
}

/// What a cone or cylinder unrolls to, how many pieces it takes, and how they join.
fn rolled_note(ui: &mut Ui, r: &Rolled, inches: bool, t: &Tokens) {
    let Ok(made) = rolled::make(r) else { return };
    let flat = match made.flat {
        rolled::Flat::Ring { inner, outer, sweep } if inner > 1e-9 => format!(
            "It unrolls to {:.0}° of a ring, {} and {} from its middle.",
            sweep.to_degrees(),
            length_text(inner, inches),
            length_text(outer, inches)
        ),
        rolled::Flat::Ring { outer, sweep, .. } => {
            format!("It unrolls to {:.0}° of a circle {} across.", sweep.to_degrees(), length_text(2.0 * outer, inches))
        }
        rolled::Flat::Band { length, height } => {
            format!("It unrolls to a strip {} long and {} tall.", length_text(length, inches), length_text(height, inches))
        }
    };
    note(ui, &flat, t);
    if made.pieces > 1 {
        note(ui, &format!("It's too big for the material in one piece, so it's in {}.", made.pieces), t);
    }
    note(ui, &rolled::joining(r, made.pieces), t);
    if !made.together {
        note(
            ui,
            "The pieces don't all fit on the material together. Turn on A mat for each colour in the Cut step and they go on as many mats as they need.",
            t,
        );
    }
}

/// A pop-up card: its size folded, its pop-ups each with their sizes, and its cover.
fn popup_rows(ui: &mut Ui, c: &mut PopUpCard, inches: bool, t: &Tokens) {
    if let Some(v) = row(ui, "Size", t, |ui| pair(ui, c.size, inches)) {
        c.size = v;
    }
    let mut remove = None;
    for i in 0..c.pops.len() {
        let picture_taken = c.pops.iter().enumerate().any(|(j, p)| j != i && p.kind == Pop::Picture);
        let Some(p) = c.pops.get_mut(i) else { continue };
        row(ui, &format!("Pop-up {}", i + 1), t, |ui| {
            let mut kind = p.kind;
            let width = (ui.available_width() - 90.0).max(60.0);
            egui::ComboBox::from_id_salt(("design_template_pop", i)).selected_text(kind.label()).width(width).show_ui(ui, |ui| {
                for k in Pop::ALL {
                    ui.add_enabled_ui(k != Pop::Picture || !picture_taken, |ui| {
                        if ui.selectable_label(kind == k, k.label()).clicked() {
                            kind = k;
                        }
                    });
                }
            });
            if kind != p.kind {
                *p = PopUp::new(kind);
            }
            if craft_ui::button(ui, "Remove", Variant::Ghost).clicked() {
                remove = Some(i);
            }
        });
        let min = popup::MIN_MM;
        let lengths: Vec<(&str, &mut f64)> = match p.kind {
            Pop::Box => vec![("Width", &mut p.width), ("Height", &mut p.height), ("Depth", &mut p.depth)],
            Pop::V => vec![("Width", &mut p.width), ("Reach", &mut p.height)],
            Pop::Picture => vec![("Height", &mut p.height), ("Depth", &mut p.depth)],
        };
        for (label, v) in lengths {
            if let Some(n) = row(ui, label, t, |ui| length(ui, *v, inches, min)) {
                *v = n;
            }
        }
    }
    if let Some(i) = remove {
        c.pops.remove(i);
    }
    if c.pops.len() < popup::MOST_POPS {
        row(ui, "", t, |ui| {
            if craft_ui::button(ui, "Add a pop-up", Variant::Secondary).clicked() {
                c.pops.push(PopUp::new(Pop::Box));
            }
        });
    }
    row(ui, "Cover", t, |ui| ui.checkbox(&mut c.cover, "A card to glue it into"));
}

/// How a pop-up card's folds fold, what happens to the picture it stands up, and the cover.
fn popup_note(ui: &mut Ui, c: &PopUpCard, t: &Tokens) {
    note(
        ui,
        "Valley folds are scored: with the side that faced up as it was cut towards you, fold them towards you. Mountain folds are cut in dashes: fold them away from you. Then shut the card with the pop-ups inside and press it flat.",
        t,
    );
    if c.pops.iter().any(|p| p.kind == Pop::Picture)
        && let Some(f) = &c.figure
    {
        let what = if matches!(f.kind, crate::design::Kind::Image(_)) {
            "The picture is moved onto the card and stands on a box half as tall as it; above the box, the card is cut round it, round what's left with its background taken out. It prints, then the card is cut."
        } else {
            "The shape is moved onto the card and stands on a box half as tall as it; above the box, the card is cut round it. The shape itself is hidden, so it isn't cut out too."
        };
        note(ui, what, t);
    }
    if c.cover {
        note(ui, "Glue the card into the cover round its edges, clear of the pop-ups, to hide the holes they leave.", t);
    }
}

/// The one shape selected, when it's a picture or a shape with an inside, to stand up on a
/// pop-up card.
fn selected_figure<'a>(design: &'a Design, sel: &[u64]) -> Option<&'a Shape> {
    let mut chosen = design.shapes.iter().filter(|s| sel.contains(&s.id) && !s.hidden);
    let first = chosen.next()?;
    (chosen.next().is_none() && (matches!(first.kind, crate::design::Kind::Image(_)) || first.is_closed())).then_some(first)
}

/// A shadow box: the box's size inside, its layers, and their frames, spacers and bridges.
fn shadow_rows(ui: &mut Ui, b: &mut ShadowBox, inches: bool, t: &Tokens) {
    if let Some(v) = row(ui, "Box", t, |ui| pair(ui, b.size, inches)) {
        b.size = v;
    }
    row(ui, "Layers", t, |ui| ui.add(egui::DragValue::new(&mut b.layers).range(shadow::FEWEST..=shadow::MOST).speed(0.05)));
    row(ui, "Nearest", t, |ui| choice(ui, &mut b.nearest, &Nearest::ALL, Nearest::label));
    if let Some(v) = row(ui, "Frame", t, |ui| length(ui, b.frame, inches, shadow::MIN_FRAME_MM)) {
        b.frame = v;
    }
    row(ui, "Spacers", t, |ui| ui.add(egui::DragValue::new(&mut b.spacers).range(0..=shadow::MOST_SPACERS).speed(0.05).suffix(" between each two")));
    if let Some(v) = row(ui, "Bridges", t, |ui| length(ui, b.bridge, inches, shadow::MIN_BRIDGE_MM)) {
        b.bridge = v;
    }
    row(ui, "Numbers", t, |ui| ui.checkbox(&mut b.numbers, "Written with the pen"));
}

/// What a shadow box comes to, how it stacks, and the mats its layers go on.
fn shadow_note(ui: &mut Ui, b: &ShadowBox, t: &Tokens) {
    if b.picture.is_none() {
        return;
    }
    let pieces = b.pieces();
    let spacers = pieces.iter().filter(|p| **p == shadow::Piece::Spacer).count();
    let spacers = match spacers {
        0 => String::new(),
        1 => " and a spacer".to_owned(),
        n => format!(" and {n} spacers"),
    };
    let numbers = if b.numbers { ", and the pen writes each one's number in its frame" } else { "" };
    note(
        ui,
        &format!(
            "{} layers{spacers}, numbered from the back{numbers}: stack them in that order, the back layer first and the picture side towards you.",
            b.layers
        ),
        t,
    );
    note(
        ui,
        "Each layer is the colour the picture shows where it's the layer in front, so turn on A mat for each colour in the Cut step to cut each from a card of its own. The picture is hidden once they're added, so it doesn't print; show it again to make them again.",
        t,
    );
}

/// Papercraft: the model, how big it's made, how deep its tabs are, and how its numbers go
/// on.
fn papercraft_rows(ui: &mut Ui, p: &mut Papercraft, inches: bool, t: &Tokens, pending: &mut Vec<String>) {
    row(ui, "Model", t, |ui| {
        ui.label(p.name());
        if craft_ui::button(ui, "Open a model…", Variant::Secondary).on_hover_text("An OBJ or STL file to unfold").clicked() {
            pending.push("design.open_model".into());
        }
    });
    let (lo, hi) = papercraft::SIZE_RANGE;
    if let Some(v) = row(ui, "Size", t, |ui| length(ui, p.size, inches, lo)) {
        p.size = v.clamp(lo, hi);
    }
    note(ui, "How long the model's longest side comes out.", t);
    let (lo, hi) = papercraft::TAB_RANGE;
    if let Some(v) = row(ui, "Tabs", t, |ui| length(ui, p.tab, inches, lo)) {
        p.tab = v.clamp(lo, hi);
    }
    row(ui, "Numbers", t, |ui| choice(ui, &mut p.numbers, &papercraft::Numbers::ALL, papercraft::Numbers::label));
    match p.numbers {
        papercraft::Numbers::Printed => {
            row(ui, "Colour", t, |ui| egui::color_picker::color_edit_button_srgb(ui, &mut p.colour));
            note(ui, "Each piece prints in the colour, with its folds and numbers on it, then it's cut out and its folds are scored.", t);
        }
        papercraft::Numbers::Pen => {
            note(ui, "Cut from plain card: the numbers, and the valley folds, are drawn with a pen in the other holder, and the folds are scored.", t)
        }
    }
}

/// Whether the pieces of each fabric (each colour) fit in `room` together: each fabric is cut
/// on a mat of its own.
fn each_fabric_fits(parts: &[Vec<Shape>], room: (f64, f64)) -> bool {
    let colour = |p: &Vec<Shape>| p.first().map(|s| s.colour);
    parts.iter().all(|p| {
        let same: Vec<Vec<Shape>> = parts.iter().filter(|q| colour(q) == colour(p)).cloned().collect();
        template::bounds(&same).is_some_and(|b| b.w() <= room.0 && b.h() <= room.1)
    })
}

/// A quilt block: which, how big it comes out sewn, its seam allowance, how many blocks, and
/// its fabrics' colours.
fn quilt_rows(ui: &mut Ui, q: &mut Quilt, inches: bool, t: &Tokens) {
    row(ui, "Block", t, |ui| {
        egui::ComboBox::from_id_salt("design_template_quilt_block").selected_text(q.block.label()).width(ui.available_width()).show_ui(ui, |ui| {
            for b in Block::ALL {
                if ui.selectable_label(q.block == b, b.label()).clicked() {
                    q.block = b;
                }
            }
        });
    });
    note(ui, q.block.about(), t);
    let (lo, hi) = sewing::BLOCK_RANGE;
    if let Some(v) = row(ui, "Size", t, |ui| length(ui, q.size, inches, lo)) {
        q.size = v.clamp(lo, hi);
    }
    if let Some(v) = super::geometry::seam::allowance_rows(ui, q.allowance, inches, t) {
        q.allowance = v;
    }
    row(ui, "How many", t, |ui| ui.add(egui::DragValue::new(&mut q.blocks).range(1..=sewing::MOST_BLOCKS).speed(0.1)));
    for f in q.fabrics() {
        let mut c = q.colour(f);
        if row(ui, f.label(), t, |ui| egui::color_picker::color_edit_button_srgb(ui, &mut c)).changed() {
            q.set_colour(f, c);
        }
    }
    row(ui, "", t, |ui| ui.checkbox(&mut q.sewing_lines, "Draw the sewing lines with the pen"));
    note(ui, &q.note(inches), t);
}

/// A life counter: its numbers, how big, its colours, and whether the selected picture goes
/// on its front.
fn dial_rows(ui: &mut Ui, d: &mut Dial, picture: bool, inches: bool, t: &Tokens) {
    row(ui, "Numbers", t, |ui| choice(ui, &mut d.range, &Range::ALL, Range::label));
    if d.range == Range::Own {
        row(ui, "From", t, |ui| {
            ui.add(egui::DragValue::new(&mut d.from).range(0..=999).speed(0.1));
            ui.label("to");
            ui.add(egui::DragValue::new(&mut d.to).range(0..=999).speed(0.1));
        });
    }
    if d.range == Range::To99 {
        note(ui, "Two wheels side by side, the tens and the units, each 0 to 9.", t);
    }
    let (lo, hi) = dial::SIZE_RANGE;
    if let Some(v) = row(ui, "Size", t, |ui| length(ui, d.size, inches, lo)) {
        d.size = v.clamp(lo, hi);
    }
    note(ui, "How big the back disc is across; the front is a little smaller, so the back one's edge shows to turn it by.", t);
    row(ui, "Back", t, |ui| egui::color_picker::color_edit_button_srgb(ui, &mut d.back));
    row(ui, "Front", t, |ui| egui::color_picker::color_edit_button_srgb(ui, &mut d.front));
    note(
        ui,
        if picture {
            "The selected picture goes on the front, as big as fits."
        } else {
            "Select a picture of your own first to put it on the front."
        },
        t,
    );
}

/// Which code a template is, if it's one.
fn code_of(which: Which) -> Option<Code> {
    match which {
        Which::QrCode => Some(Code::Qr),
        Which::Barcode => Some(Code::Bar),
        _ => None,
    }
}

/// What a template's called in a sentence.
fn named(which: Which) -> String {
    match which {
        Which::QrCode => "QR code".into(),
        Which::Papercraft => "papercraft".into(),
        w => w.label().to_lowercase(),
    }
}

/// Open the Templates section, scrolled to, on the template `which`.
pub(super) fn open_on(ctx: &egui::Context, doc: &mut Doc, which: Which) {
    let mut s = kept(ctx);
    s.which = which;
    ctx.data_mut(|d| d.insert_temp(settings_id(), s));
    doc.view.open_templates = true;
}

/// What one of a printed template is called, and more than one.
fn printed_noun(which: Which) -> (&'static str, &'static str) {
    match which {
        Which::Counters => ("counter", "counters"),
        Which::QrCode => ("QR code", "QR codes"),
        Which::Barcode => ("barcode", "barcodes"),
        Which::Dice => ("die", "dice"),
        Which::Papercraft | Which::LifeCounter => ("piece", "pieces"),
        _ => ("divider", "dividers"),
    }
}

/// Add what the template made to the design, as one undo step: a printed one where it is on
/// its pages, the design taking the page to print them, a jigsaw over the picture `over`
/// when there's one, and the others in the middle of the material. Returns the ids of what
/// was added, and of the picture under a jigsaw.
fn add_made(doc: &mut Doc, m: &Made, over: Option<u64>, now: f64) -> Vec<u64> {
    let Ok(parts) = m.parts.clone() else { return Vec::new() };
    let mut ids = Vec::new();
    let pages = doc.design().map_or(1, crate::design::pages::count);
    match (&m.sheet, &m.pages) {
        (Some(Ok(sheet)), Some(p)) => doc.edit_design("", now, |d| ids = d.add_printed(p.pages.clone(), sheet)),
        _ if m.of.which == Which::QuiltBlock => doc.edit_design("", now, |d| ids = d.add_pieces(parts)),
        _ if m.of.which == Which::Jigsaw => doc.edit_design("", now, |d| {
            let added = d.add_jigsaw(parts.into_iter().flatten().collect(), over);
            ids = d.with_groups(&added);
        }),
        _ if m.of.which == Which::PopUp => doc.edit_design("", now, |d| ids = d.add_pop_up(parts, m.of.popup.figure.as_ref().map(|f| f.id))),
        _ if m.of.which == Which::ShadowBox => {
            doc.edit_design("", now, |d| ids = d.add_shadow_box(parts, m.of.shadow.picture.as_ref().map(|p| p.id)))
        }
        _ => doc.edit_design("", now, |d| ids = d.add_template(parts)),
    }
    // Pages added along the canvas are brought into view.
    if doc.design().map_or(1, crate::design::pages::count) != pages {
        doc.view.fit_next = true;
    }
    ids
}

/// What a printed template comes to on its pages, and what adding it does to the material.
fn page_rows(ui: &mut Ui, p: &Pages, sheet: &Sheet, design: &Design, which: Which, t: &Tokens) {
    let (one, many) = printed_noun(which);
    let n = |k: usize| if k == 1 { format!("1 {one}") } else { format!("{k} {many}") };
    let (they, them) = if which == Which::DeckBox { ("It goes", "it") } else { ("They go", "them") };
    if which == Which::DeckBox {
        let pages = crate::design::print::page_count(p.count());
        let on = if p.count() > 1 { format!("{pages}, side by side, each {}", sheet.label) } else { sheet.label.clone() };
        note(ui, &format!("It prints on {on}, then it's cut out and its folds are scored."), t);
        if let Some(n) = &p.note {
            note(ui, n, t);
        }
    } else if p.count() > 1 {
        note(
            ui,
            &format!(
                "{} fit on {}, so all {} take {}, side by side. They're added together, print in one go, and are cut a page at a time.",
                n(p.per_page),
                sheet.label,
                p.total,
                crate::design::print::page_count(p.count())
            ),
            t,
        );
    } else {
        note(ui, &format!("{} on {}, printed and then cut out.", n(p.total), sheet.label), t);
    }
    if matches!(which, Which::Papercraft | Which::LifeCounter)
        && let Some(n) = &p.note
    {
        note(ui, n, t);
    }
    if crate::design::print::prints(design) && !design.shapes.is_empty() {
        let next = crate::design::pages::next_free(design) + 1;
        note(ui, &format!("{they} on after what's in the design already, from page {next}."), t);
    }
    if let Some((material, mat)) = sheet.page
        && (material != design.material || mat != design.mat)
    {
        note(ui, &format!("Adding {them} makes the material {}, on the {}, to print on.", sheet.label, mat.label()), t);
    }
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
pub(super) fn section(ui: &mut Ui, doc: &mut Doc, design: &Design, now: f64, t: &Tokens, pending: &mut Vec<String>) {
    // A model just opened, to unfold.
    if let Some(model) = doc.view.open_model.take() {
        let mut s = kept(ui.ctx());
        s.which = Which::Papercraft;
        s.papercraft.model = Some(model);
        ui.data_mut(|d| d.insert_temp(settings_id(), s));
    }
    let asked = std::mem::take(&mut doc.view.open_templates);
    if asked {
        let id = ui.make_persistent_id(SECTION);
        ui.data_mut(|d| d.insert_persisted(id, true));
    }
    let inches = design.inches;
    let picture = super::picture::selected_picture(design, &doc.view.selection).map(|p| (p.id, p.size()));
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
            Which::PillowBox => pillow_rows(ui, &mut s.pillow, inches, t),
            Which::GableBox => gable_rows(ui, &mut s.gable, inches, t),
            Which::HingedBox => box_rows(ui, &mut s.hinged, inches, t),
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
            Which::Dividers => divider_rows(ui, &mut s, inches, t),
            Which::Counters => counter_rows(ui, &mut s.counters, inches, t),
            Which::Jigsaw => jigsaw_rows(ui, &mut s.jigsaw, picture.map(|(_, size)| size), inches, t),
            Which::QrCode => code_rows(ui, &mut s.codes, Code::Qr, inches, t),
            Which::Barcode => code_rows(ui, &mut s.codes, Code::Bar, inches, t),
            Which::Monogram => monogram_rows(ui, &mut s.monogram, inches, t),
            Which::Dice => dice_rows(ui, &mut s.dice, inches, t),
            Which::Cone => rolled_rows(ui, &mut s.rolled, inches, t),
            Which::PopUp => popup_rows(ui, &mut s.popup, inches, t),
            Which::ShadowBox => shadow_rows(ui, &mut s.shadow, inches, t),
            Which::Papercraft => papercraft_rows(ui, &mut s.papercraft, inches, t, pending),
            Which::QuiltBlock => quilt_rows(ui, &mut s.quilt, inches, t),
            Which::LifeCounter => dial_rows(ui, &mut s.dial, picture.is_some(), inches, t),
        }
        note(ui, s.which.about(), t);
        if s.which == Which::PillowBox {
            pillow_note(ui, &s.pillow, inches, t);
        }
        if s.which == Which::GableBox {
            gable_note(ui, &s.gable, inches, t);
        }
        if s.which == Which::HingedBox {
            hinged_note(ui, &s.hinged, inches, t);
        }
        if s.which == Which::DeckBox {
            note(ui, &deck_note(&s.deck, inches), t);
            face_rows(ui, &s.deck, &mut s.face, t);
        }
        // A jigsaw over a picture is the picture's size.
        let over = picture.filter(|_| s.which == Which::Jigsaw);
        let mut making = s.clone();
        if let Some((_, size)) = over {
            making.jigsaw.size = size;
        }
        // A cone or cylinder is split to fit the material it's cut from.
        making.rolled.room = (design.material.w, design.material.h);
        // A shadow box is made from the picture selected.
        if s.which == Which::ShadowBox {
            making.shadow.picture = picture.and_then(|(id, _)| design.get(id)).cloned();
        }
        // A pop-up card stands up the picture or shape selected.
        if s.which == Which::PopUp && s.popup.pops.iter().any(|p| p.kind == Pop::Picture) {
            making.popup.figure = selected_figure(design, &doc.view.selection).cloned();
        }
        // A life counter has the selected picture on its front.
        if s.which == Which::LifeCounter {
            making.dial.picture = picture.and_then(|(id, _)| design.get(id)).cloned();
        }
        if s.which == Which::Jigsaw {
            jigsaw_note(ui, &making.jigsaw, over.is_some(), design, doc, t);
        }
        if let Some(code) = code_of(s.which) {
            code_note(ui, &s.codes, code, inches, t);
        }
        if s.which == Which::Dice {
            dice_note(ui, &s.dice, inches, t);
        }
        if s.which == Which::Cone {
            rolled_note(ui, &making.rolled, inches, t);
        }
        if s.which == Which::PopUp {
            popup_note(ui, &making.popup, t);
        }
        if s.which == Which::ShadowBox {
            shadow_note(ui, &making.shadow, t);
        }
        let sheet = s.prints().then(|| Sheet::for_design(design, &doc.project.layout));
        let m = made(ui.ctx(), &making, design.material.w, sheet);
        let mut add = false;
        match (&m.parts, &m.sheet, &m.pages) {
            (Err(e), _, _) => super::super::inspector::warning(ui, e, t),
            (Ok(_), Some(Ok(sheet)), Some(p)) => {
                let what = named(s.which);
                page_rows(ui, p, sheet, design, s.which, t);
                let label = if p.count() > 1 { format!("Add the {what}, {} pages", p.count()) } else { format!("Add the {what}") };
                add = craft_ui::button(ui, &label, Variant::Primary).clicked();
            }
            (Ok(parts), _, _) => {
                if let Some(b) = template::bounds(parts) {
                    let size = format!("{} × {}", crate::design::length_text(b.w(), inches), crate::design::length_text(b.h(), inches));
                    // Pieces of a cone, of a shadow box or of a quilt block (each fabric is cut on
                    // its own) that each fit but not together go on mats of their own.
                    let room = (design.material.w + 1e-6, design.material.h + 1e-6);
                    let pieces_fit = match s.which {
                        Which::Cone => rolled::make(&making.rolled).is_ok_and(|m| !m.together),
                        Which::ShadowBox => making.shadow.size.0 <= room.0 && making.shadow.size.1 <= room.1,
                        Which::QuiltBlock => (b.w() > room.0 || b.h() > room.1) && each_fabric_fits(parts, room),
                        _ => false,
                    };
                    if pieces_fit {
                        note(ui, &format!("It comes out {size} with its pieces in rows."), t);
                    } else if b.w() > design.material.w + 1e-6 || b.h() > design.material.h + 1e-6 {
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
                    } else if parts.iter().flatten().any(|s| s.op == Op::Score) {
                        note(ui, &format!("It comes out {size}. Folds are scored."), t);
                    } else {
                        note(ui, &format!("It comes out {size}."), t);
                    }
                }
                if let Some(n) = m.pages.as_ref().and_then(|p| p.note.as_ref()) {
                    note(ui, n, t);
                }
                if m.loose > 0 {
                    let pieces = if m.loose == 1 { "1 piece isn't".to_owned() } else { format!("{} pieces aren't", m.loose) };
                    let fix = match s.which {
                        Which::Monogram => "Overlap the letters, or run them into the frame or the bars with a gap less than 0.",
                        _ => "Weld a small shape over each to join it, or choose another font.",
                    };
                    super::super::inspector::warning(
                        ui,
                        &format!("{pieces} joined to the rest, like the dot of an i, and will come loose when it's cut. {fix}"),
                        t,
                    );
                }
                add = craft_ui::button(ui, &format!("Add the {}", named(s.which)), Variant::Primary).clicked();
            }
        }
        ui.data_mut(|d| d.insert_temp(settings_id(), s));
        if add {
            doc.view.selection = add_made(doc, &m, over.map(|(id, _)| id), now);
        }
    });
}

impl App {
    /// Whether a command for a card project's deck can run now; None for other commands.
    pub(in crate::app) fn deck_command_enabled(&self, id: &str) -> Option<bool> {
        let deck = self.doc().is_some_and(|d| !d.project.is_design() && !d.project.cards.is_empty());
        match id {
            "cards.deck_box" => Some(deck),
            "cards.dividers" => Some(deck && !self.jobs.is_running(LOOKUP_JOB)),
            _ => None,
        }
    }

    /// Run a command for a card project's deck. False for other commands.
    pub(in crate::app) fn run_deck_command(&mut self, ctx: &egui::Context, id: &str) -> bool {
        match id {
            "cards.deck_box" => self.deck_box_for_deck(ctx),
            "cards.dividers" => self.look_up_deck(ctx),
            _ => return false,
        }
        true
    }

    /// A new design with a deck box in it for the open project's cards, at their size,
    /// printed with the deck's name and the first card's art (the project's cards offered to
    /// choose another from), and the Templates section open to change it.
    fn deck_box_for_deck(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let Some(d) = self.doc().filter(|d| !d.project.is_design() && !d.project.cards.is_empty()) else { return };
        let (title, layout) = (d.title(), d.project.layout.clone());
        let mut s = kept(ctx);
        s.which = Which::DeckBox;
        s.deck.cards = u32::try_from(d.project.total_cards()).unwrap_or(u32::MAX);
        s.deck.card = crate::layout::card_size(&layout.card).map_or(Deck::default().card, |c| (c.width, c.height));
        let cards = deck_box::cards_of(&d.project);
        let crop = s.face.art.as_ref().map_or_else(Crop::default, |a| a.crop);
        let art = cards.iter().find_map(|(name, path)| CardArt::read(name, path, crop, s.deck.card).ok());
        s.face = DeckFace { print: true, name: title.clone(), cards, art, ..s.face };
        ctx.data_mut(|d| {
            d.insert_temp(settings_id(), s.clone());
            d.remove_temp::<String>(art_error_id());
        });
        let Some(doc) = self.design_for_deck(&title, layout, "deck box") else { return };
        let made = doc.design().map(|design| Sheet::for_design(design, &doc.project.layout).and_then(|sheet| Ok((s.make_on(&sheet)?, sheet))));
        let mut said = None;
        match made {
            Some(Ok((pages, sheet))) => {
                let count = pages.count();
                doc.edit_design("", now, |d| {
                    d.add_printed(pages.pages, &sheet);
                });
                if count > 1 {
                    doc.view.fit_next = true;
                }
                said = pages.note.map(Toast::info);
            }
            Some(Err(e)) => said = Some(Toast::error(e)),
            None => {}
        }
        if let Some(toast) = said {
            self.toasts.push(toast);
        }
    }

    /// Look up the open project's sets and colours on Scryfall, to make dividers for them.
    fn look_up_deck(&mut self, ctx: &egui::Context) {
        if self.jobs.is_running(LOOKUP_JOB) {
            return;
        }
        let Some(d) = self.doc().filter(|d| !d.project.is_design() && !d.project.cards.is_empty()) else { return };
        let (doc, name, cards) = (d.id, d.title(), d.project.cards.clone());
        self.jobs.spawn(ctx, LOOKUP_JOB, true, move |r| {
            let printings = games::printings(&cards);
            let (found, error) = if printings.is_empty() {
                (Vec::new(), None)
            } else {
                r.progress("Looking up the cards\u{2019} sets and colours", None);
                match crate::scryfall::Client::new().cards_at(&printings) {
                    Ok(found) => (found, None),
                    Err(e) => (Vec::new(), Some(e.to_string())),
                }
            };
            if r.cancelled() {
                return Err("Stopped looking up the deck.".into());
            }
            r.send(Msg::DeckLabels { doc, labels: games::deck_labels(&name, &cards, &found), error });
            Ok(())
        });
    }

    /// A new design with dividers in it for a card project's deck, labelled by set (or by
    /// colour, when the cards don't say their sets), on the deck's paper, and the Templates
    /// section open to change them. `error` is why Scryfall couldn't say, if it couldn't.
    pub(in crate::app) fn deck_labels_found(&mut self, ctx: &egui::Context, doc: u64, labels: DeckLabels, error: Option<String>) {
        let now = ctx.input(|i| i.time);
        let Some(d) = self.doc_by_id(doc).filter(|d| !d.project.is_design()) else { return };
        let (title, layout) = (d.title(), d.project.layout.clone());
        let mut s = kept(ctx);
        s.which = Which::Dividers;
        s.deck.card = crate::layout::card_size(&layout.card).map_or(Deck::default().card, |c| (c.width, c.height));
        let lines = if labels.sets.is_empty() { &labels.colours } else { &labels.sets };
        if !lines.is_empty() {
            s.dividers.labels = lines.join("\n");
        }
        let unlabelled = labels.sets.is_empty() && labels.colours.is_empty();
        s.dividers.deck = Some(labels);
        ctx.data_mut(|d| d.insert_temp(settings_id(), s.clone()));
        let Some(doc) = self.design_for_deck(&title, layout, "dividers") else { return };
        let made = doc.design().map(|design| Sheet::for_design(design, &doc.project.layout).and_then(|sheet| Ok((s.make_on(&sheet)?, sheet))));
        let mut said = Vec::new();
        match made {
            Some(Ok((pages, sheet))) => {
                let (per_page, total, count) = (pages.per_page, pages.total, pages.count());
                doc.edit_design("", now, |d| {
                    d.add_printed(pages.pages, &sheet);
                });
                if count > 1 {
                    doc.view.fit_next = true;
                    said.push(Toast::info(format!(
                        "{per_page} of the {total} dividers fit on {}, so they're on {count} pages, side by side. They print in one go.",
                        sheet.label
                    )));
                }
            }
            Some(Err(e)) => said.push(Toast::error(e)),
            None => {}
        }
        if let Some(e) = error {
            said.push(Toast::info(format!(
                "Couldn\u{2019}t look up the cards on Scryfall, so their sets go by their codes and their colours aren\u{2019}t known: {e}"
            )));
        } else if unlabelled {
            said.push(Toast::info(format!(
                "The cards in {title} don\u{2019}t say their sets or colours, so type the dividers\u{2019} labels under Templates."
            )));
        }
        for toast in said {
            self.toasts.push(toast);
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
            if which == Which::ShadowBox {
                assert!(m.parts.unwrap_err().contains("Select the picture"), "a shadow box needs one");
                continue;
            }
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
        // The first card's picture can't be read; the second's can.
        let dir = std::env::temp_dir().join(format!("deck-box-command-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let picture = image::RgbaImage::from_pixel(635, 889, image::Rgba([30, 90, 200, 255]));
        picture.save(dir.join("brainstorm.png")).unwrap();
        let card = |name: &str, copies| CardEntry { copies, ..CardEntry::from_image(&dir.join(name)) };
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
        // Printed with the deck's name, and the art of the first card whose picture reads,
        // the deck's cards offered to choose another.
        assert!(s.face.print && s.face.name == "Mono Blue");
        let names: Vec<&str> = s.face.cards.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["island", "brainstorm"]);
        assert_eq!(s.face.art.as_ref().map(|a| a.name.as_str()), Some("brainstorm"));
        // The box is in it, folds and all, on the deck's A4 paper, as one undo step: too
        // big for the page in one piece, it's in two, each grouped with its folds.
        let design = doc.design().unwrap();
        let inside = s.deck.inside();
        assert_eq!(design.material, crate::design::Material { w: 210.0, h: 297.0 });
        assert!(crate::design::print::check_cut(design, &doc.project.layout).is_ok());
        let pieces: Vec<&crate::design::Shape> = design.shapes.iter().filter(|s| s.print).collect();
        assert_eq!((design.shapes.len(), pieces.len()), (4, 2));
        assert!(design.shapes.iter().all(|s| s.group.is_some()));
        let printed_name = |p: &crate::design::Shape| {
            p.parts.iter().any(|q| matches!(&q.kind, crate::design::Kind::Text(t) if t.text.replace('\n', " ") == "Mono Blue"))
        };
        assert!(pieces.iter().any(|p| printed_name(p) && p.parts.iter().any(|q| matches!(q.kind, crate::design::Kind::Image(_)))));
        let tall: usize = design
            .shapes
            .iter()
            .filter(|s| s.op == crate::design::Op::Score)
            .map(|folds| {
                let back = pieces.iter().find(|p| p.group == folds.group).unwrap().matrix().invert().unwrap();
                folds.polys().iter().filter(|p| ((back.apply(p.pts[1]).1 - back.apply(p.pts[0]).1).abs() - inside.h).abs() < 0.01).count()
            })
            .sum();
        assert_eq!(tall, 4, "the walls are as tall as a sleeved poker card and a little more");
        assert!(inside.h > 88.9 + 3.0 && inside.w > 63.5 + 3.0);
        let doc = app.doc_mut().unwrap();
        assert!(doc.undo());
        assert!(doc.design().unwrap().shapes.is_empty());
        assert!(!doc.can_undo());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_card_project_makes_dividers_for_its_sets_on_a_page_to_print() {
        use crate::design::{Material, print};
        use crate::project::{CardEntry, Project};
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        let mut project = Project { cards: vec![CardEntry::from_image(std::path::Path::new("island.png"))], ..Project::default() };
        project.layout.paper = "a4".into();
        let id = app.new_doc_id();
        let mut doc = Doc::new(id, project, None);
        doc.name = Some("Mono Blue".into());
        app.add_doc(doc);
        assert!(app.command_enabled("cards.dividers"));
        // What the lookup found: two sets, and the colours.
        let labels = DeckLabels {
            name: "Mono Blue".into(),
            sets: vec!["Ice Age".into(), "Modern Horizons 2".into()],
            colours: vec!["Blue".into(), "Colourless".into()],
            unknown: 0,
        };
        app.deck_labels_found(&ctx, id, labels.clone(), None);
        frame(&ctx, &mut app, &mut time);
        assert!(app.designing());
        assert!(!app.command_enabled("cards.dividers"), "not from a design");
        let s = kept(&ctx);
        assert_eq!(s.which, Which::Dividers);
        assert_eq!(s.dividers.labels(), ["Ice Age", "Modern Horizons 2"]);
        assert_eq!(s.dividers.deck.as_ref(), Some(&labels));
        // A design for them, on the deck's A4 paper, that prints and then cuts.
        let doc = app.doc().unwrap();
        assert_eq!(doc.title(), "Mono Blue dividers");
        let design = doc.design().unwrap();
        assert_eq!(design.shapes.len(), 2);
        assert!(design.shapes.iter().all(|s| s.print && s.parts.len() == 3));
        assert_eq!(design.material, Material { w: 210.0, h: 297.0 });
        assert!(print::check(design, &doc.project.layout).is_ok());
        assert_eq!(app.modes(), [Mode::Cards, Mode::Print, Mode::Cut]);
        // Made with the Templates section as it shows them.
        let m = ctx.data(|d| d.get_temp::<Made>(Id::new("design_template_made"))).unwrap();
        assert_eq!(m.pages.as_ref().map(|p| (p.total, p.count())), Some((2, 1)));
        // All in one undo step, the page and all.
        let doc = app.doc_mut().unwrap();
        assert!(doc.undo());
        let design = doc.design().unwrap();
        assert!(design.shapes.is_empty() && design.material == Material::default());
        assert!(!doc.can_undo());
        // Offline, the dividers are by set code, and it says why.
        app.deck_labels_found(&ctx, id, DeckLabels { sets: vec!["ICE".into()], ..labels }, Some("No network.".into()));
        assert!(app.toasts.items().iter().any(|t| t.message.contains("go by their codes and their colours aren\u{2019}t known: No network.")));
        assert_eq!(kept(&ctx).dividers.labels(), ["ICE"]);
    }

    #[test]
    fn a_picture_is_made_into_a_jigsaw_in_one_undo_step() {
        use crate::design::picture::{self, Picture};
        use crate::design::{Kind, Material};
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        app.pending.push("file.new_design".into());
        frame(&ctx, &mut app, &mut time);
        assert!(!app.command_enabled("design.jigsaw"), "no picture");
        let img = image::RgbaImage::from_fn(240, 160, |x, y| image::Rgba([(x % 200) as u8, (y % 200) as u8, 90, 255]));
        let p = Picture::from_bytes(picture::tests::png(&img, Some(50.8))).unwrap();
        let doc = app.doc_mut().unwrap();
        let mut pic = 0;
        doc.edit_design("", 0.0, |d| {
            d.material = Material { w: 215.9, h: 279.4 };
            pic = d.add(Shape { x: 108.0, y: 140.0, ..picture::shape(p, "Beach") });
        });
        doc.view.selection = vec![pic];
        assert!(app.command_enabled("design.jigsaw"));
        app.pending.push("design.jigsaw".into());
        frame(&ctx, &mut app, &mut time);
        assert_eq!(kept(&ctx).which, Which::Jigsaw);
        assert_eq!(app.doc().unwrap().view.selection, [pic], "the picture stays selected");
        frame(&ctx, &mut app, &mut time);
        // Made the picture's size, 240 × 160 pixels at 50.8 to the inch.
        let m = ctx.data(|d| d.get_temp::<Made>(Id::new("design_template_made"))).unwrap();
        assert_eq!(m.of.jigsaw.size, (120.0, 80.0));
        let doc = app.doc_mut().unwrap();
        let ids = add_made(doc, &m, Some(pic), 1.0);
        assert_eq!(ids.len(), 3, "the border, the picture and the lines, grouped");
        let design = doc.design().unwrap();
        assert!(matches!(design.shapes[1].kind, Kind::Image(_)));
        assert!(crate::design::print::check(design, &doc.project.layout).is_ok());
        assert!(doc.undo());
        assert_eq!(doc.design().unwrap().shapes.len(), 1, "taken away in one go");
    }

    #[test]
    fn a_pop_up_card_and_a_shadow_box_are_made_from_what_s_selected_in_one_undo_step() {
        use crate::design::picture::{self, Picture};
        use crate::design::{Kind, Material};
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        app.pending.push("design.templates".into());
        frame(&ctx, &mut app, &mut time);
        let img = image::RgbaImage::from_fn(200, 200, |x, y| {
            image::Rgba(if (x / 50 + y / 50) % 2 == 0 { [30, 30, 30, 255] } else { [230, 230, 230, 255] })
        });
        let p = Picture::from_bytes(picture::tests::png(&img, Some(127.0))).unwrap();
        let doc = app.doc_mut().unwrap();
        let (mut pic, mut heart) = (0, 0);
        doc.edit_design("", 0.0, |d| {
            d.material = Material { w: 304.8, h: 304.8 };
            pic = d.add(Shape { x: 100.0, y: 100.0, ..picture::shape(p, "Checks") });
            heart = d.add(Shape::new(Kind::Heart { w: 30.0, h: 27.0 }, (200.0, 200.0)));
        });
        let made_id = Id::new("design_template_made");
        let make = |ctx: &egui::Context, app: &mut App, time: &mut f64, selected: u64, s: Templates| {
            app.doc_mut().unwrap().view.selection = vec![selected];
            ctx.data_mut(|d| d.insert_temp(settings_id(), s));
            frame(ctx, app, time);
            ctx.data(|d| d.get_temp::<Made>(made_id)).unwrap()
        };

        // A pop-up card standing the heart up.
        let mut s = Templates { which: Which::PopUp, ..Templates::default() };
        s.popup.pops = vec![PopUp::new(Pop::Picture)];
        let m = make(&ctx, &mut app, &mut time, heart, s);
        assert_eq!(m.of.popup.figure.as_ref().map(|f| f.id), Some(heart));
        let doc = app.doc_mut().unwrap();
        let ids = add_made(doc, &m, None, 1.0);
        let design = doc.design().unwrap();
        assert!(ids.contains(&heart) && design.get(heart).unwrap().hidden);
        assert_eq!(design.shapes.len(), 2 + 4 + 2, "the card, its cuts and folds, and the cover");
        assert!(doc.undo());
        assert!(!doc.design().unwrap().get(heart).unwrap().hidden && doc.design().unwrap().shapes.len() == 2, "undone in one go");

        // A shadow box of the picture.
        let s = Templates {
            which: Which::ShadowBox,
            shadow: ShadowBox { size: (60.0, 60.0), frame: 5.0, ..ShadowBox::default() },
            ..Templates::default()
        };
        let m = make(&ctx, &mut app, &mut time, pic, s);
        assert_eq!(m.of.shadow.picture.as_ref().map(|p| p.id), Some(pic));
        let doc = app.doc_mut().unwrap();
        let ids = add_made(doc, &m, None, 1.0);
        assert_eq!(ids.len(), 4 + 3, "four layers and three spacers");
        assert!(doc.design().unwrap().get(pic).unwrap().hidden);
        assert!(doc.undo());
        assert_eq!(doc.design().unwrap().shapes.len(), 2);
    }

    #[test]
    fn a_quilt_block_too_big_together_fits_a_fabric_at_a_time() {
        use crate::design::sewing::{self, Quilt};
        let mat = (304.8 + 1e-6, 304.8 + 1e-6);
        // A 6 in half-square triangle: two 6 7/8 in triangles, one light and one dark, in rows.
        let six = sewing::quilt(&Quilt { size: 6.0 * 25.4, ..Quilt::default() }, 304.8).unwrap();
        let b = template::bounds(&six).unwrap();
        assert!(b.h() > mat.1, "too tall together");
        assert!(each_fabric_fits(&six, mat));
        // Eight blocks: the eight light triangles alone are too big.
        let eight = sewing::quilt(&Quilt { size: 6.0 * 25.4, blocks: 8, ..Quilt::default() }, 304.8).unwrap();
        assert!(!each_fabric_fits(&eight, mat));
    }

    #[test]
    fn a_life_counter_has_the_selected_picture_on_its_front() {
        use crate::design::picture::{self, Picture};
        use crate::design::{Kind, Material, print};
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        app.pending.push("design.templates".into());
        frame(&ctx, &mut app, &mut time);
        let img = image::RgbaImage::from_fn(120, 80, |x, y| image::Rgba([(x % 200) as u8, (y % 200) as u8, 90, 255]));
        let p = Picture::from_bytes(picture::tests::png(&img, Some(50.8))).unwrap();
        let doc = app.doc_mut().unwrap();
        let mut pic = 0;
        doc.edit_design("", 0.0, |d| pic = d.add(Shape { x: 100.0, y: 100.0, ..picture::shape(p, "Dragon") }));
        doc.view.selection = vec![pic];
        ctx.data_mut(|d| d.insert_temp(settings_id(), Templates { which: Which::LifeCounter, ..Templates::default() }));
        frame(&ctx, &mut app, &mut time);
        let m = ctx.data(|d| d.get_temp::<Made>(Id::new("design_template_made"))).unwrap();
        assert!(m.of.dial.picture.is_some(), "made with the picture");
        assert_eq!(m.pages.as_ref().map(|p| (p.total, p.count())), Some((2, 1)));
        let doc = app.doc_mut().unwrap();
        let ids = add_made(doc, &m, None, 1.0);
        assert_eq!(ids.len(), 2, "the back disc and the front");
        let design = doc.design().unwrap();
        assert_eq!(design.material, Material { w: 215.9, h: 279.4 });
        assert!(print::check(design, &doc.project.layout).is_ok());
        let front = design.shapes.iter().find(|s| s.name.starts_with("Front")).unwrap();
        assert!(front.print && front.parts.iter().any(|s| matches!(s.kind, Kind::Image(_))));
        assert!(design.get(pic).is_some(), "the picture itself stays");
        assert!(doc.undo());
        assert_eq!(doc.design().unwrap().shapes.len(), 1);
    }

    #[test]
    fn counters_go_on_a_page_to_print_in_one_undo_step() {
        use crate::design::{Material, print};
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        app.pending.push("design.templates".into());
        frame(&ctx, &mut app, &mut time);
        let mut counters = Counters::default();
        counters.counts[2] = 5;
        ctx.data_mut(|d| d.insert_temp(settings_id(), Templates { which: Which::Counters, counters, ..Templates::default() }));
        frame(&ctx, &mut app, &mut time);
        let m = ctx.data(|d| d.get_temp::<Made>(Id::new("design_template_made"))).unwrap();
        assert_eq!(m.pages.as_ref().map(|p| (p.total, p.count())), Some((15, 1)));
        let Some(Ok(sheet)) = &m.sheet else { panic!("{:?}", m.sheet.as_ref().map(|s| s.as_ref().err())) };
        assert_eq!(sheet.label, "a Letter portrait page", "the 12 in material isn't paper");
        // Added as the button adds them: on a Letter page, to print.
        let doc = app.doc_mut().unwrap();
        let ids = add_made(doc, &m, None, 1.0);
        assert_eq!(ids.len(), 15);
        let design = doc.design().unwrap();
        assert_eq!(design.material, Material { w: 215.9, h: 279.4 });
        assert!(print::check(design, &doc.project.layout).is_ok());
        assert_eq!(design.shapes.iter().filter(|s| s.name.starts_with("Poison")).count(), 5);
        // And taken away again in one go, the material and all.
        assert!(doc.undo());
        assert!(doc.design().unwrap().shapes.is_empty() && doc.design().unwrap().material == Material::default());
        assert!(!doc.can_undo());
        // More than fit on a page: every page of them is added at once.
        let mut many = Counters::default();
        many.counts[2] = MOST_OF_EACH;
        many.counts[3] = MOST_OF_EACH;
        ctx.data_mut(|d| d.insert_temp(settings_id(), Templates { which: Which::Counters, counters: many, ..Templates::default() }));
        frame(&ctx, &mut app, &mut time);
        let m = ctx.data(|d| d.get_temp::<Made>(Id::new("design_template_made"))).unwrap();
        let pages = m.pages.as_ref().map_or(0, Pages::count);
        assert!(pages >= 2, "{pages}");
        let doc = app.doc_mut().unwrap();
        assert_eq!(add_made(doc, &m, None, 2.0).len(), 10 + 2 * MOST_OF_EACH as usize);
        let design = doc.design().unwrap();
        assert_eq!((design.pages, crate::design::pages::filled(design).len()), (pages, pages));
        assert!(print::check(design, &doc.project.layout).is_ok());
        assert!(doc.view.fit_next, "the pages are brought into view");
    }

    #[test]
    fn a_qr_code_prints_on_a_page_or_is_cut_from_vinyl_in_one_undo_step() {
        use crate::design::{Material, print};
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        app.pending.push("design.templates".into());
        frame(&ctx, &mut app, &mut time);
        let made_id = Id::new("design_template_made");
        // Printed: as many as asked for, on a page.
        let codes = Codes { copies: 6, ..Codes::default() };
        ctx.data_mut(|d| d.insert_temp(settings_id(), Templates { which: Which::QrCode, codes: codes.clone(), ..Templates::default() }));
        frame(&ctx, &mut app, &mut time);
        let m = ctx.data(|d| d.get_temp::<Made>(made_id)).unwrap();
        assert_eq!(m.pages.as_ref().map(|p| p.total), Some(6));
        let doc = app.doc_mut().unwrap();
        assert_eq!(add_made(doc, &m, None, 1.0).len(), 6);
        let design = doc.design().unwrap();
        assert_eq!(design.material, Material { w: 215.9, h: 279.4 });
        assert!(print::check(design, &doc.project.layout).is_ok());
        assert!(doc.undo() && doc.design().unwrap().shapes.is_empty() && !doc.can_undo());
        // Cut from vinyl: its squares, one shape, in the middle of the material.
        let codes = Codes { finish: Finish::Cut, qr_size: 90.0, ..codes };
        ctx.data_mut(|d| d.insert_temp(settings_id(), Templates { which: Which::QrCode, codes, ..Templates::default() }));
        frame(&ctx, &mut app, &mut time);
        let m = ctx.data(|d| d.get_temp::<Made>(made_id)).unwrap();
        assert!(m.sheet.is_none());
        let doc = app.doc_mut().unwrap();
        let ids = add_made(doc, &m, None, 2.0);
        let design = doc.design().unwrap();
        assert_eq!((ids.len(), design.shapes.len()), (1, 1));
        assert!(!design.shapes[0].print && design.material == Material::default());
        assert!(doc.undo() && !doc.can_undo());
    }

    #[test]
    fn a_model_opened_is_unfolded_and_added_in_one_undo_step() {
        use crate::design::{Kind, Op, print};
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        assert!(app.command_enabled("design.open_model"));
        app.pending.push("file.new_design".into());
        frame(&ctx, &mut app, &mut time);
        // A pyramid of four triangles, in an STL file.
        let dir = std::env::temp_dir().join(format!("papercraft-model-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = ["0 0 0", "1 0 0", "0.5 0.866 0", "0.5 0.289 0.816"];
        let mut text = String::from("solid pyramid\n");
        for [a, b, c] in [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]] {
            text.push_str(&format!("facet normal 0 0 0\nouter loop\nvertex {}\nvertex {}\nvertex {}\nendloop\nendfacet\n", p[a], p[b], p[c]));
        }
        text.push_str("endsolid pyramid\n");
        let path = dir.join("pyramid.stl");
        std::fs::write(&path, text).unwrap();
        let doc = app.doc().unwrap().id;
        app.import_outlines(doc, &path, 0.0);
        frame(&ctx, &mut app, &mut time);
        let s = kept(&ctx);
        assert_eq!((s.which, s.papercraft.name()), (Which::Papercraft, "pyramid".to_owned()));
        assert_eq!(s.papercraft.solid().faces(), 4);
        let m = ctx.data(|d| d.get_temp::<Made>(Id::new("design_template_made"))).unwrap();
        let pages = m.pages.as_ref().unwrap();
        assert_eq!((pages.total, pages.count()), (1, 1));
        assert_eq!(pages.note.as_deref(), Some("4 faces, unfolded into 1 piece, with 3 edges to glue."));
        // Added as the button adds it: one printed piece, grouped with its folds, on a page.
        let doc = app.doc_mut().unwrap();
        let ids = add_made(doc, &m, None, 1.0);
        let design = doc.design().unwrap();
        assert_eq!(design.units(&ids).len(), 1);
        let piece = design.shapes.iter().find(|s| s.print).unwrap();
        assert_eq!(piece.parts.iter().filter(|s| matches!(s.kind, Kind::Text(_))).count(), 3 * 2 + 1);
        assert!(design.shapes.iter().any(|s| s.op == Op::Score));
        assert!(print::check(design, &doc.project.layout).is_ok());
        assert!(doc.undo() && doc.design().unwrap().shapes.is_empty());
        // Drawn with a pen, it's cut from the material as it is.
        let mut s = kept(&ctx);
        s.papercraft.numbers = papercraft::Numbers::Pen;
        ctx.data_mut(|d| d.insert_temp(settings_id(), s));
        frame(&ctx, &mut app, &mut time);
        let m = ctx.data(|d| d.get_temp::<Made>(Id::new("design_template_made"))).unwrap();
        assert!(m.sheet.is_none() && m.parts.as_ref().is_ok_and(|p| p.len() == 1));
        // A file that isn't a model says why.
        let bad = dir.join("broken.stl");
        std::fs::write(&bad, "solid x\nvertex 1 2\n").unwrap();
        app.import_outlines(app.doc().unwrap().id, &bad, 2.0);
        assert!(app.toasts.items().iter().any(|t| t.message.contains("can't be read")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn gift_boxes_are_cut_with_their_folds_scored_and_added_in_one_undo_step() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        app.pending.push("design.templates".into());
        frame(&ctx, &mut app, &mut time);
        let made_id = Id::new("design_template_made");
        let pillow = |w, l, d| Templates { which: Which::PillowBox, pillow: Pillow { w, l, d }, ..Templates::default() };
        let gable = Templates { which: Which::GableBox, gable: Gable { w: 40.0, d: 30.0, h: 30.0, handle: 20.0 }, ..Templates::default() };
        for s in [
            Templates { which: Which::PillowBox, ..Templates::default() },
            pillow(50.0, 70.0, 20.0),
            Templates { which: Which::GableBox, ..Templates::default() },
            gable,
            Templates { which: Which::HingedBox, ..Templates::default() },
            Templates { which: Which::HingedBox, hinged: BoxSize { w: 30.0, d: 20.0, h: 25.0 }, ..Templates::default() },
        ] {
            let which = s.which;
            ctx.data_mut(|d| d.insert_temp(settings_id(), s));
            frame(&ctx, &mut app, &mut time);
            let m = ctx.data(|d| d.get_temp::<Made>(made_id)).unwrap();
            assert!(m.sheet.is_none(), "{which:?} is cut, not printed");
            let doc = app.doc_mut().unwrap();
            let ids = add_made(doc, &m, None, 1.0);
            let design = doc.design().unwrap();
            assert_eq!(design.units(&ids).len(), 1, "{which:?}: one thing to move about");
            assert!(design.shapes.iter().all(|s| s.op == Op::Cut || s.op == Op::Score) && design.shapes.iter().any(|s| s.op == Op::Score));
            if which == Which::GableBox {
                assert!(design.shapes.iter().any(|s| s.name == "Gable box valley folds" && s.op == Op::Score), "told apart, and scored");
            }
            // As it starts, it fits on the 12 in mat, in the middle of it.
            let b = design.bounds(&ids).unwrap();
            assert!(b.x0 > 0.0 && b.y0 > 0.0 && b.x1 < design.material.w && b.y1 < design.material.h, "{which:?}: {b:?}");
            assert!(doc.undo() && doc.design().unwrap().shapes.is_empty() && !doc.can_undo(), "{which:?}");
        }
    }

    #[test]
    fn a_monogram_is_added_welded_or_as_letters_in_one_undo_step() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        app.pending.push("design.templates".into());
        frame(&ctx, &mut app, &mut time);
        let made_id = Id::new("design_template_made");
        for welded in [true, false] {
            let monogram = Monogram { style: Style::Framed, welded, ..Monogram::default() };
            ctx.data_mut(|d| d.insert_temp(settings_id(), Templates { which: Which::Monogram, monogram, ..Templates::default() }));
            frame(&ctx, &mut app, &mut time);
            let m = ctx.data(|d| d.get_temp::<Made>(made_id)).unwrap();
            assert_eq!(m.loose, 0);
            let doc = app.doc_mut().unwrap();
            let ids = add_made(doc, &m, None, 1.0);
            // One piece, or the frame and three letters grouped.
            let design = doc.design().unwrap();
            assert_eq!(ids.len(), if welded { 1 } else { 4 });
            assert_eq!(design.units(&ids).len(), 1, "one thing to move about");
            assert!(doc.undo() && doc.design().unwrap().shapes.is_empty() && !doc.can_undo());
        }
        // Letters set apart from each other come loose, which it says.
        let monogram = Monogram { spacing: 4.0, ..Monogram::default() };
        ctx.data_mut(|d| d.insert_temp(settings_id(), Templates { which: Which::Monogram, monogram, ..Templates::default() }));
        frame(&ctx, &mut app, &mut time);
        assert_eq!(ctx.data(|d| d.get_temp::<Made>(made_id)).unwrap().loose, 2);
    }
}
