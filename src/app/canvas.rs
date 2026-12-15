//! The canvas: the sheet as it will print, with the cut lines in the Cut step.

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};

use craft_ui::tokens::{radius, space, type_size};
use craft_ui::{EmptyState, Tip, Tokens, Variant};

use super::commands::Mode;
use super::doc::Doc;
use super::thumbs::{Thumb, Thumbs};
use crate::cutpaths;
use crate::cutter::gpgl::CutSettings;
use crate::images;

/// The printed page and marks are content, drawn the same in every appearance.
const PAPER: Color32 = Color32::from_rgb(0xFC, 0xFC, 0xFA);
const INK: Color32 = Color32::from_rgb(0x10, 0x10, 0x10);
const PAD: f32 = space::XXL;
const PAGER_H: f32 = 40.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Select(Option<usize>),
    AddCards,
    Copies(usize, u32),
    Remove(usize),
    Replace(usize),
    Printing(usize),
    Reprint(usize),
    Sheet(usize),
}

/// Millimetres on the sheet to points on screen.
#[derive(Clone, Copy)]
struct Mapping {
    origin: Pos2,
    scale: f32,
}

impl Mapping {
    fn pos(&self, x: f64, y: f64) -> Pos2 {
        self.origin + vec2(x as f32 * self.scale, y as f32 * self.scale)
    }

    fn rect(&self, r: &crate::layout::Rect) -> Rect {
        Rect::from_min_max(self.pos(r.x, r.y), self.pos(r.x2(), r.y2()))
    }
}

fn floating_frame(ui: &Ui, rect: Rect, t: &Tokens) {
    let p = ui.painter();
    p.rect(rect.translate(vec2(0.0, 3.0)), CornerRadius::same(radius::LG), t.shadow, Stroke::NONE, StrokeKind::Inside);
    p.rect(rect, CornerRadius::same(radius::LG), t.surface_raised, Stroke::new(1.0, t.border), StrokeKind::Inside);
}

/// `grooves`: the textured foil's grooves over the whole page, shown in the Cut step.
pub fn show(
    ui: &mut Ui,
    doc: &Doc,
    thumbs: &mut Thumbs,
    mode: Mode,
    cut: &CutSettings,
    grooves: Option<&egui::TextureHandle>,
    t: &Tokens,
) -> Vec<Action> {
    let mut actions = Vec::new();
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, t.bg);

    if doc.project.cards.is_empty() {
        ui.scope_builder(UiBuilder::new().max_rect(full.shrink(PAD)), |ui| {
            ui.add_space((full.height() * 0.22).max(0.0));
            let e = EmptyState {
                icon: Some("layout-grid"),
                title: "No cards yet",
                body: "Paste a deck list or add card images, and they're laid out on sheets ready to print and cut.",
                action: Some("Add cards"),
            };
            if craft_ui::empty_state(ui, &e).is_some_and(|r| r.clicked()) {
                actions.push(Action::AddCards);
            }
        });
        return actions;
    }
    let layout = match &doc.layout {
        Ok(l) => l,
        Err(e) => {
            ui.scope_builder(UiBuilder::new().max_rect(full.shrink(PAD)), |ui| {
                ui.add_space((full.height() * 0.22).max(0.0));
                craft_ui::empty_state(ui, &EmptyState { icon: Some("triangle-alert"), title: "No card fits on the sheet", body: &e.0, action: None });
            });
            return actions;
        }
    };

    let sheets = doc.sheets();
    let top_reserve = if sheets > 1 { PAGER_H + space::SM } else { 0.0 };
    let area = Rect::from_min_max(full.min + vec2(PAD, PAD + top_reserve), full.max - vec2(PAD, PAD));
    let scale = (area.width() / layout.width as f32).min(area.height() / layout.height as f32).max(0.01);
    let size = vec2(layout.width as f32, layout.height as f32) * scale;
    let paper = Rect::from_center_size(area.center(), size);
    let m = Mapping { origin: paper.min, scale };
    let painter = ui.painter().with_clip_rect(full);
    painter.rect_filled(paper.translate(vec2(0.0, 2.0)).expand(1.0), CornerRadius::same(2), t.shadow);
    painter.rect_filled(paper, CornerRadius::same(2), PAPER);

    let resp = ui.interact(paper, ui.id().with("sheet"), Sense::click());
    super::access::canvas(&resp, || {
        let on = layout.cards_on_sheet(doc.sheet, doc.project.total_cards()).len();
        let selected = doc.selected.and_then(|e| doc.project.cards.get(e)).map(|c| format!(" {} is selected.", c.name)).unwrap_or_default();
        format!("Sheet {} of {}, {} on it.{selected}", doc.sheet + 1, sheets, super::plural(on, "card"))
    });
    let hover = resp.hover_pos();
    let corner = (layout.corner_radius as f32 * scale).round().clamp(0.0, 255.0) as u8;
    let mut hovered_slot = None;
    let mut selected_rect: Option<Rect> = None;

    for (j, slot) in layout.slots.iter().enumerate() {
        let trim = m.rect(&slot.trim);
        let Some(e) = doc.entry_at(j) else {
            painter.rect_stroke(trim, CornerRadius::same(corner), Stroke::new(1.0, t.border.gamma_multiply(0.6)), StrokeKind::Inside);
            continue;
        };
        let Some(card) = doc.project.cards.get(e) else { continue };
        match thumbs.get(&card.image) {
            Thumb::Ready { texture, size } => {
                let dest = if images::has_source_bleed(size[0], size[1], layout.card.width, layout.card.height) {
                    trim.expand(images::SOURCE_BLEED_MM as f32 * scale)
                } else {
                    trim
                };
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.with_clip_rect(trim.intersect(full)).image(texture.id(), dest, uv, Color32::WHITE);
                if doc.project.proxy_mark == crate::pdf::ProxyMark::Front {
                    draw_proxy_mark(&painter, trim, scale);
                }
            }
            Thumb::Loading => {
                painter.rect_filled(trim, CornerRadius::same(corner), t.hover);
                draw_name(&painter, trim, &card.name, None, t);
            }
            Thumb::Failed => {
                painter.rect_filled(trim, CornerRadius::same(corner), t.hover);
                draw_name(&painter, trim, &card.name, Some("Image missing"), t);
            }
        }
        if hover.is_some_and(|p| trim.contains(p)) {
            hovered_slot = Some((j, e));
        }
        if doc.selected == Some(e) {
            painter.rect_stroke(trim.expand(2.0), CornerRadius::same(corner.saturating_add(2)), Stroke::new(2.0, t.accent), StrokeKind::Outside);
            if selected_rect.is_none() {
                selected_rect = Some(trim);
            }
        }
    }
    if let Some((j, e)) = hovered_slot
        && doc.selected != Some(e)
        && let Some(slot) = layout.slots.get(j)
    {
        painter.rect_stroke(
            m.rect(&slot.trim).expand(2.0),
            CornerRadius::same(corner.saturating_add(2)),
            Stroke::new(1.0, t.accent),
            StrokeKind::Outside,
        );
    }
    for r in layout.marks.rects() {
        painter.rect_filled(m.rect(&r), 0.0, INK);
    }
    if mode == Mode::Cut {
        if let Some(g) = grooves {
            let page = m.rect(&crate::layout::Rect::new(0.0, 0.0, layout.width, layout.height));
            painter.with_clip_rect(full).image(g.id(), page, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        let on_sheet = layout.cards_on_sheet(doc.sheet, doc.project.total_cards()).len();
        let slots: Vec<usize> = (0..on_sheet).collect();
        let stroke = Stroke::new(1.5, t.accent);
        let correction = cut.correction();
        for path in cutpaths::sheet_cut_paths(layout, &slots, 1, 0.0) {
            let pts: Vec<Pos2> = path
                .iter()
                .map(|&(x, y)| {
                    let (cx, cy) = correction.apply_on_page(&layout.marks, x, y);
                    m.pos(cx, cy)
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
        }
    }
    // Clicked with the pointer: Enter on the sheet leaves the card chosen.
    if resp.clicked_by(egui::PointerButton::Primary) {
        actions.push(Action::Select(hovered_slot.map(|(_, e)| e)));
    }
    if resp.has_focus() {
        // Tabbed to: the arrows go from card to card, rather than moving the focus on.
        let filter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, escape: false, tab: false };
        ui.memory_mut(|mem| mem.set_focus_lock_filter(resp.id, filter));
        if let Some(e) = arrowed(ui, doc, layout, m) {
            actions.push(Action::Select(Some(e)));
        }
    }
    if let Some((_, e)) = hovered_slot {
        let name = doc.project.cards.get(e).map(|c| c.name.clone()).unwrap_or_default();
        resp.on_hover_text_at_pointer(name);
    }

    if sheets > 1 {
        pager(ui, doc, sheets, pos2(full.center().x, full.top() + PAD * 0.5), t, &mut actions);
    }
    if mode == Mode::Cards
        && let (Some(e), Some(card_rect)) = (doc.selected, selected_rect)
    {
        action_bar(ui, doc, e, card_rect, full, t, &mut actions);
    }
    actions
}

/// The card an arrow key goes to from the one chosen. Left and right go back and on through
/// the sheet past the chosen card's other copies; up and down go to the nearest card above or
/// below. With no card on this sheet chosen, any arrow chooses the first.
fn arrowed(ui: &Ui, doc: &Doc, layout: &crate::layout::PageLayout, m: Mapping) -> Option<usize> {
    use egui::{Key, Modifiers};
    let pressed = ui.input_mut(|i| {
        [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown].into_iter().filter(|k| i.consume_key(Modifiers::NONE, *k)).last()
    })?;
    let cards: Vec<(usize, Pos2)> =
        layout.slots.iter().enumerate().filter_map(|(j, slot)| Some((doc.entry_at(j)?, m.rect(&slot.trim).center()))).collect();
    let Some((at, &(chosen, from))) = cards.iter().enumerate().find(|(_, (e, _))| Some(*e) == doc.selected) else {
        return cards.first().map(|(e, _)| *e);
    };
    let other = |(e, _): &&(usize, Pos2)| *e != chosen;
    match pressed {
        Key::ArrowRight => cards.iter().skip(at).find(other).map(|(e, _)| *e),
        Key::ArrowLeft => cards.iter().take(at).rev().find(other).map(|(e, _)| *e),
        _ => {
            let down = if pressed == Key::ArrowDown { 1.0 } else { -1.0 };
            let half = cards.iter().map(|(_, p)| (p.y - from.y).abs()).filter(|d| *d > 1.0).fold(f32::MAX, f32::min) / 2.0;
            cards
                .iter()
                .filter(other)
                .filter(|(_, p)| (p.y - from.y) * down > half)
                .min_by(|(_, a), (_, b)| {
                    let score = |p: &Pos2| (p.y - from.y).abs() + 2.0 * (p.x - from.x).abs();
                    score(a).total_cmp(&score(b))
                })
                .map(|(e, _)| *e)
        }
    }
}

/// The proxy mark, as the PDF draws it: a small white label at the bottom of the card.
fn draw_proxy_mark(p: &egui::Painter, trim: Rect, scale: f32) {
    use crate::pdf::{PROXY_MARK_H_MM, PROXY_MARK_INSET_MM, PROXY_MARK_TEXT};
    // 5.5 point type, in millimetres, at the canvas's scale.
    let size = (5.5 * 25.4 / 72.0 * scale).max(4.0);
    let galley = p.layout_no_wrap(PROXY_MARK_TEXT.to_owned(), craft_ui::fonts::semibold(p.ctx(), size), Color32::BLACK);
    let (h, w) = (PROXY_MARK_H_MM as f32 * scale, galley.size().x + 2.0 * scale);
    let bottom = trim.bottom() - PROXY_MARK_INSET_MM as f32 * scale;
    let label = Rect::from_min_max(pos2(trim.center().x - w / 2.0, bottom - h), pos2(trim.center().x + w / 2.0, bottom));
    p.rect_filled(label, 0.0, Color32::WHITE);
    p.galley(label.center() - galley.size() / 2.0, galley, Color32::BLACK);
}

fn draw_name(p: &egui::Painter, r: Rect, name: &str, note: Option<&str>, t: &Tokens) {
    let galley = p.layout(name.to_owned(), craft_ui::fonts::regular(type_size::SMALL), t.text_muted, (r.width() - 8.0).max(8.0));
    let y = r.center().y - galley.size().y / 2.0;
    p.galley(pos2(r.center().x - galley.size().x / 2.0, y), galley.clone(), t.text_muted);
    if let Some(note) = note {
        p.text(pos2(r.center().x, y + galley.size().y + 4.0), Align2::CENTER_TOP, note, craft_ui::fonts::regular(type_size::CAPTION), note_colour(t));
    }
}

/// The colour of a card's note: the warning colour, where it's dark (or light) enough against
/// the card's grey to read, or the text's.
pub(super) fn note_colour(t: &Tokens) -> Color32 {
    if craft_ui::contrast(t.warning, t.hover) >= 4.5 { t.warning } else { t.text }
}

fn pager(ui: &mut Ui, doc: &Doc, sheets: usize, top_centre: Pos2, t: &Tokens, actions: &mut Vec<Action>) {
    let label = match doc.project.marks(doc.sheet).summary() {
        Some(done) => format!("Sheet {} of {}  ·  {done}", doc.sheet + 1, sheets),
        None => format!("Sheet {} of {}", doc.sheet + 1, sheets),
    };
    let font = craft_ui::fonts::medium(ui.ctx(), type_size::BODY);
    let text_w = ui.painter().layout_no_wrap(label.clone(), font.clone(), t.text).size().x;
    let h = t.control_height();
    let w = text_w + 2.0 * h + 4.0 * space::SM;
    let rect = Rect::from_min_size(pos2(top_centre.x - w / 2.0, top_centre.y - 4.0), vec2(w, h + 8.0));
    floating_frame(ui, rect, t);
    ui.scope_builder(UiBuilder::new().max_rect(rect.shrink2(vec2(space::XS, 4.0))), |ui| {
        ui.horizontal_centered(|ui| {
            ui.add_enabled_ui(doc.sheet > 0, |ui| {
                if craft_ui::icon_button(ui, "chevron-left", &Tip::new("Previous sheet").shortcut("Page Up"), false).clicked() {
                    actions.push(Action::Sheet(doc.sheet.saturating_sub(1)));
                }
            });
            ui.add_space(space::XS);
            ui.label(egui::RichText::new(label).font(font).color(t.text));
            ui.add_space(space::XS);
            ui.add_enabled_ui(doc.sheet + 1 < sheets, |ui| {
                if craft_ui::icon_button(ui, "chevron-right", &Tip::new("Next sheet").shortcut("Page Down"), false).clicked() {
                    actions.push(Action::Sheet(doc.sheet + 1));
                }
            });
        });
    });
}

fn action_bar(ui: &mut Ui, doc: &Doc, e: usize, card: Rect, bounds: Rect, t: &Tokens, actions: &mut Vec<Action>) {
    let Some(entry) = doc.project.cards.get(e) else { return };
    let h = t.control_height();
    let size = vec2(if entry.set.is_some() { 654.0 } else { 538.0 }, h + 12.0);
    let mut y = card.bottom() + space::SM;
    if y + size.y > bounds.bottom() - space::SM {
        y = card.top() - space::SM - size.y;
    }
    // Keep it inside the canvas; in a canvas narrower than the bar, pin it to the left edge.
    let x = (card.center().x - size.x / 2.0).min(bounds.right() - space::SM - size.x).max(bounds.left() + space::SM);
    let rect = Rect::from_min_size(pos2(x, y), size);
    floating_frame(ui, rect, t);
    ui.scope_builder(UiBuilder::new().max_rect(rect.shrink2(vec2(6.0, 6.0))), |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = space::XS;
            ui.add_enabled_ui(entry.copies > 1, |ui| {
                if craft_ui::icon_button(ui, "minus", &Tip::new("One copy fewer"), false).clicked() {
                    actions.push(Action::Copies(e, entry.copies.saturating_sub(1).max(1)));
                }
            });
            let copies = if entry.copies == 1 { "1 copy".to_owned() } else { format!("{} copies", entry.copies) };
            let label = ui.painter().layout_no_wrap(copies.clone(), craft_ui::fonts::regular(type_size::BODY), t.text);
            let (r, resp) = ui.allocate_exact_size(vec2(label.size().x.max(58.0), h), Sense::hover());
            super::access::text(&resp, &copies);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, copies, craft_ui::fonts::regular(type_size::BODY), t.text);
            if craft_ui::icon_button(ui, "plus", &Tip::new("One copy more"), false).clicked() {
                actions.push(Action::Copies(e, entry.copies.saturating_add(1).min(crate::deck::MAX_COPIES)));
            }
            ui.add_space(space::XS);
            ui.separator();
            if entry.set.is_some()
                && craft_ui::button_with_icon(ui, Some("layers"), "Printing", Variant::Ghost)
                    .on_hover_text("Choose another printing of this card")
                    .clicked()
            {
                actions.push(Action::Printing(e));
            }
            if craft_ui::button_with_icon(ui, Some("printer"), "Reprint", Variant::Ghost)
                .on_hover_text("Add a copy to the Reprints project, to print and cut it again")
                .clicked()
            {
                actions.push(Action::Reprint(e));
            }
            if craft_ui::button_with_icon(ui, Some("replace"), "Replace image", Variant::Ghost).clicked() {
                actions.push(Action::Replace(e));
            }
            if craft_ui::button_with_icon(ui, Some("trash-2"), "Remove", Variant::Ghost).clicked() {
                actions.push(Action::Remove(e));
            }
        });
    });
}
