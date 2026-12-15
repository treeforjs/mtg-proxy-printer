//! Things for card games: a deck box sized for a deck and the sleeves it's in.

use super::Shape;
use super::geom::{self, Affine};
use super::template::{self, BoxSize, GAP_MM, MIN_MM};

/// A bare card's thickness. Magic cards are printed on card of about 0.3 mm (12 pt), so
/// 100 of them stack to about 31 mm.
pub const CARD_MM: f64 = 0.31;
/// A card in a penny sleeve: the film is thin, about 0.04 mm a side, so 100 stack to about
/// 40 mm.
pub const PENNY_MM: f64 = 0.40;
/// A card in a standard sleeve (Dragon Shield, Ultra Pro and the like, about 0.15 mm a
/// side): 100 stack to about 62 mm, as measured decks of 100 do (60 to 65 mm).
pub const STANDARD_MM: f64 = 0.62;
/// A card in a perfect-fit inner sleeve inside a standard one: 100 stack to about 75 mm.
pub const DOUBLE_MM: f64 = 0.75;
/// How much bigger a penny sleeve is than its card, across and down: they're sold as
/// 2⅝ × 3⅝ in (about 66.5 × 92 mm) for 63 × 88 mm cards.
pub const PENNY_GROWS_MM: (f64, f64) = (3.5, 4.0);
/// How much bigger a standard sleeve is: 66 × 91 mm for 63 × 88 mm cards.
pub const STANDARD_GROWS_MM: (f64, f64) = (3.0, 3.0);
/// How much bigger the outer sleeve of a double-sleeved card is: about 67 × 92 mm.
pub const DOUBLE_GROWS_MM: (f64, f64) = (4.0, 4.0);
/// Room left round the deck, across and down, so it slides in and out.
pub const ROOM_MM: f64 = 2.0;
/// Room left for this many cards more than the deck, so it isn't a squeeze.
pub const SPARE_CARDS: u32 = 5;

/// What the cards are in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sleeves {
    None,
    Penny,
    #[default]
    Standard,
    Double,
}

impl Sleeves {
    pub const ALL: [Sleeves; 4] = [Sleeves::None, Sleeves::Penny, Sleeves::Standard, Sleeves::Double];

    pub fn label(self) -> &'static str {
        match self {
            Sleeves::None => "No sleeves",
            Sleeves::Penny => "Penny sleeves",
            Sleeves::Standard => "Standard sleeves",
            Sleeves::Double => "Double-sleeved",
        }
    }

    /// One card's thickness in them, in millimetres.
    pub fn thickness(self) -> f64 {
        match self {
            Sleeves::None => CARD_MM,
            Sleeves::Penny => PENNY_MM,
            Sleeves::Standard => STANDARD_MM,
            Sleeves::Double => DOUBLE_MM,
        }
    }

    /// The size of a card `w` × `h` in them.
    pub fn sleeved(self, (w, h): (f64, f64)) -> (f64, f64) {
        let (gw, gh) = match self {
            Sleeves::None => (0.0, 0.0),
            Sleeves::Penny => PENNY_GROWS_MM,
            Sleeves::Standard => STANDARD_GROWS_MM,
            Sleeves::Double => DOUBLE_GROWS_MM,
        };
        (w + gw, h + gh)
    }
}

/// How a deck box closes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeckStyle {
    /// A tuck box, the cards standing up in it, taken out at the top.
    #[default]
    Tuck,
    /// A box with a lid that slips over it, the cards lying flat in it.
    Lid,
}

impl DeckStyle {
    pub const ALL: [DeckStyle; 2] = [DeckStyle::Tuck, DeckStyle::Lid];

    pub fn label(self) -> &'static str {
        match self {
            DeckStyle::Tuck => "Tuck box",
            DeckStyle::Lid => "With a lid",
        }
    }
}

/// A deck: the size of its cards, how many there are, and what they're in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Deck {
    /// A card's width and height, in millimetres, unsleeved.
    pub card: (f64, f64),
    pub cards: u32,
    pub sleeves: Sleeves,
    pub style: DeckStyle,
}

impl Default for Deck {
    fn default() -> Self {
        Self { card: (63.0, 88.0), cards: 60, sleeves: Sleeves::Standard, style: DeckStyle::Tuck }
    }
}

impl Deck {
    /// How thick the deck is, with room for [`SPARE_CARDS`] more.
    pub fn stack(&self) -> f64 {
        f64::from(self.cards.saturating_add(SPARE_CARDS)) * self.sleeves.thickness()
    }

    /// The inside of a box it slides into, with [`ROOM_MM`] to spare round the cards: a tuck
    /// box as wide as a card, as deep as the deck and as tall as a card; a box with a lid as
    /// wide and deep as a card lying flat, and as tall as the deck.
    pub fn inside(&self) -> BoxSize {
        let (w, h) = self.sleeves.sleeved(self.card);
        let stack = self.stack().max(MIN_MM);
        match self.style {
            DeckStyle::Tuck => BoxSize { w: w + ROOM_MM, d: stack, h: h + ROOM_MM },
            DeckStyle::Lid => BoxSize { w: w + ROOM_MM, d: h + ROOM_MM, h: stack },
        }
    }
}

/// A box for the deck, as a tuck box or a box with a lid, turned or with the lid below the
/// box when that fits `material_w` and side by side doesn't.
pub fn deck_box(deck: &Deck, material_w: f64) -> Result<Vec<Vec<Shape>>, String> {
    if deck.cards == 0 {
        return Err("A deck box needs at least one card in it.".into());
    }
    let (w, h) = deck.card;
    if w.is_nan() || h.is_nan() || w < 20.0 || h < 20.0 {
        return Err("A card needs to be at least 20 mm each way.".into());
    }
    let inside = deck.inside();
    let wide = |parts: &[Vec<Shape>]| template::bounds(parts).is_some_and(|b| b.w() > material_w + 1e-6);
    match deck.style {
        DeckStyle::Tuck => {
            let part: Vec<Shape> =
                template::tuck_box(&inside)?.into_iter().map(|s| Shape { name: s.name.replacen("Tuck box", "Deck box", 1), ..s }).collect();
            let turned = vec![turned(&part)];
            let parts = vec![part];
            Ok(if wide(&parts) && !wide(&turned) { turned } else { parts })
        }
        DeckStyle::Lid => {
            // Half as deep as the box, to lift off easily.
            let mut parts = template::lid_box(&inside, (inside.h / 2.0).max(10.0))?;
            if wide(&parts)
                && let (Some(b), Some(l)) =
                    (template::bounds(parts.get(..1).unwrap_or_default()), template::bounds(parts.get(1..).unwrap_or_default()))
            {
                let (dx, dy) = (b.x0 - l.x0, b.y1 + GAP_MM - l.y0);
                for s in parts.iter_mut().skip(1).flatten() {
                    s.x += dx;
                    s.y += dy;
                }
            }
            Ok(parts)
        }
    }
}

/// The shapes turned a quarter, as outlines (and folds) of their own.
fn turned(part: &[Shape]) -> Vec<Shape> {
    part.iter().map(|s| Shape { op: s.op, ..Shape::from_path(&geom::transform(&s.world(), &Affine::rotate(90.0)), &s.name) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::template::{Templates, Which};
    use crate::design::{Design, Op};

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn sleeved_decks_of_60_and_100_fit_their_box_with_room() {
        for cards in [60, 100] {
            let deck = Deck { cards, ..Deck::default() };
            let inside = deck.inside();
            let (w, h) = Sleeves::Standard.sleeved((63.0, 88.0));
            assert_eq!((w, h), (66.0, 91.0));
            assert!(near(inside.w, w + ROOM_MM) && near(inside.h, h + ROOM_MM), "{inside:?}");
            // The deck, with room for a few more.
            let deck_mm = f64::from(cards) * STANDARD_MM;
            assert!(inside.d > deck_mm + 2.0 && inside.d < deck_mm + 5.0, "{cards}: {}", inside.d);
            // 100 standard-sleeved cards stack to 60 to 65 mm.
            if cards == 100 {
                assert!((60.0..=65.0).contains(&deck_mm));
            }
            // The tuck box made to it: its front as wide as the inside, and as tall.
            let parts = deck_box(&deck, 304.8).unwrap();
            let [outline, creases] = parts[0].as_slice() else { panic!("{parts:?}") };
            assert!(outline.op == Op::Cut && creases.op == Op::Score && outline.name == "Deck box");
            let lines = creases.polys();
            let tall = lines.iter().filter(|p| near((p.pts[1].1 - p.pts[0].1).abs(), inside.h)).count();
            assert_eq!(tall, 4, "the walls fold at the card's height and a little more");
            assert!(template::bounds(&parts).unwrap().w() <= 304.8, "fits a 12 in mat");
        }
    }

    #[test]
    fn double_sleeves_make_a_bigger_box_than_none() {
        let bare = Deck { cards: 100, sleeves: Sleeves::None, ..Deck::default() }.inside();
        let double = Deck { cards: 100, sleeves: Sleeves::Double, ..Deck::default() }.inside();
        assert!(double.w > bare.w && double.h > bare.h && double.d > bare.d * 2.0, "{bare:?} {double:?}");
        // A hundred bare cards stack to about 31 mm, double-sleeved to about 75.
        assert!(near(100.0 * CARD_MM, 31.0) && near(100.0 * DOUBLE_MM, 75.0));
        // Too wide for 12 in side by side, a box for 100 double-sleeved cards is turned.
        let parts = deck_box(&Deck { cards: 100, sleeves: Sleeves::Double, ..Deck::default() }, 304.8).unwrap();
        let b = template::bounds(&parts).unwrap();
        assert!(b.w() <= 304.8 && b.h() > 304.8, "{b:?}");
        assert!(parts[0].iter().any(|s| s.op == Op::Score));
    }

    #[test]
    fn a_deck_box_with_a_lid_holds_the_cards_flat() {
        let deck = Deck { style: DeckStyle::Lid, ..Deck::default() };
        let inside = deck.inside();
        assert!(near(inside.w, 68.0) && near(inside.d, 93.0) && near(inside.h, 65.0 * STANDARD_MM), "{inside:?}");
        let parts = deck_box(&deck, 304.8).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[1][0].name, "Lid");
        // A bigger deck: the lid goes below the box rather than beside it.
        let big = deck_box(&Deck { cards: 100, sleeves: Sleeves::Double, ..deck }, 304.8).unwrap();
        let (b, l) = (template::bounds(&big[..1]).unwrap(), template::bounds(&big[1..]).unwrap());
        assert!(l.y0 >= b.y1 && near(l.x0, b.x0), "{b:?} {l:?}");
        // A few cards still make a box: it's never less than the smallest a box can be.
        assert!(deck_box(&Deck { cards: 3, ..deck }, 304.8).is_ok());
        assert!(deck_box(&Deck { cards: 0, ..deck }, 304.8).is_err());
        assert!(deck_box(&Deck { card: (10.0, 88.0), ..deck }, 304.8).is_err());
    }

    #[test]
    fn a_deck_box_is_a_template() {
        let t = Templates { which: Which::DeckBox, ..Templates::default() };
        let parts = t.make(304.8).unwrap();
        let mut d = Design::default();
        let ids = d.add_template(parts);
        assert_eq!(ids.len(), 2);
        assert!(d.get(ids[0]).unwrap().group.is_some());
    }
}
