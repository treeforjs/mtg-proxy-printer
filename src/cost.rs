//! What printing a project costs: its sheets of paper, and the ink its images take, estimated
//! from how much of each image is coloured in.

use std::path::Path;

use crate::printing::PrintSettings;
use crate::project::Project;

/// The page yields on ink boxes are of ISO/IEC 24711 test pages, which cover about 5% of the
/// page in each of the four inks: a fifth of a page of solid ink in all.
pub const ISO_PAGE_INK: f64 = 0.2;

/// What a run costs, in your own money.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cost {
    pub sheets: usize,
    pub cards: usize,
    /// None when the paper's price isn't known.
    pub paper: Option<f64>,
    /// None when the ink's price isn't known, or the images haven't been measured yet.
    pub ink: Option<f64>,
}

impl Cost {
    /// Paper and ink together, once both are known.
    pub fn total(&self) -> Option<f64> {
        Some(self.paper? + self.ink?)
    }

    /// "Paper 1.25 and ink about 0.30: 1.55 in all, 0.04 a card."
    pub fn describe(&self) -> Option<String> {
        let per_card = |v: f64| if self.cards > 0 { format!(", {:.2} a card", v / self.cards as f64) } else { String::new() };
        Some(match (self.paper, self.ink) {
            (Some(p), Some(i)) => format!("Paper {p:.2} and ink about {i:.2}: {:.2} in all{}.", p + i, per_card(p + i)),
            (Some(p), None) => format!("Paper {p:.2}{}.", per_card(p)),
            (None, Some(i)) => format!("Ink about {i:.2}{}.", per_card(i)),
            (None, None) => return None,
        })
    }
}

/// How many pages of solid ink printing `p` takes, fronts and backs. `ink_of` gives an image's
/// ink coverage (see [`crate::images::ink_coverage`]), or None if it isn't known yet; `back`
/// is the card back's, when card backs print. None until every image needed is known.
pub fn ink_pages(p: &Project, print: &PrintSettings, mut ink_of: impl FnMut(&Path) -> Option<f64>, back: Option<f64>) -> Option<f64> {
    let layout = p.layout().ok()?;
    let page = layout.width * layout.height;
    // Each image fills its card and bleed, cut off where it meets the next card's.
    let card = layout.slots.first().map_or(0.0, |s| s.bleed.w * s.bleed.h) / page;
    let backs = print.prints_backs(p.has_two_sided());
    let mut pages = 0.0;
    for (i, c) in p.cards.iter().enumerate().filter(|(i, _)| !p.prints_behind(*i)) {
        let mut ink = ink_of(&c.image)?;
        if backs {
            ink += match p.back_face_of(i).and_then(|b| p.cards.get(b)) {
                Some(face) => ink_of(&face.image)?,
                None if print.backs.enabled => back?,
                None => 0.0,
            };
        }
        pages += f64::from(c.copies) * card * ink;
    }
    Some(pages)
}

/// What printing every sheet of `p` costs. `ink_pages` as [`ink_pages`] gives it.
pub fn run_cost(p: &Project, print: &PrintSettings, ink_pages: Option<f64>) -> Option<Cost> {
    let layout = p.layout().ok()?;
    let cards = p.total_cards();
    let sheets = layout.sheets_needed(cards);
    let paper = (print.paper.price > 0.0).then_some(print.paper.price * sheets as f64);
    let ink = &print.ink;
    let per_page = (ink.set_price > 0.0 && ink.set_pages > 0).then(|| ink.set_price / f64::from(ink.set_pages) / ISO_PAGE_INK);
    Some(Cost { sheets, cards, paper, ink: per_page.zip(ink_pages).map(|(price, pages)| price * pages) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::images::pixel_ink;
    use crate::project::CardEntry;

    #[test]
    fn colours_take_the_ink_they_would() {
        assert!(pixel_ink(255, 255, 255).abs() < 1e-9);
        assert!((pixel_ink(0, 0, 0) - 1.0).abs() < 1e-9);
        assert!((pixel_ink(255, 0, 0) - 2.0).abs() < 1e-9);
        assert!((pixel_ink(128, 128, 128) - 0.498).abs() < 0.01);
    }

    #[test]
    fn a_run_costs_its_sheets_and_its_ink() {
        let mut p = Project::default();
        p.cards.push(CardEntry { copies: 10, ..CardEntry::from_image(Path::new("/x/a.png")) });
        let mut print = PrintSettings::default();
        print.backs.enabled = false;
        let per_sheet = p.layout().unwrap().per_page();
        // Nothing priced: nothing to say.
        let pages = ink_pages(&p, &print, |_| Some(1.0), None);
        assert_eq!(run_cost(&p, &print, pages).unwrap().describe(), None);

        print.paper.price = 0.25;
        print.ink = crate::printing::InkPrice { set_price: 80.0, set_pages: 6000 };
        let cost = run_cost(&p, &print, pages).unwrap();
        assert_eq!((cost.sheets, cost.cards), (10usize.div_ceil(per_sheet), 10));
        assert!((cost.paper.unwrap() - 0.25 * cost.sheets as f64).abs() < 1e-9);
        // Ten cards of solid ink, each with its bleed about a tenth of a Letter page: about a
        // page of ink, at 80 / 6000 / 0.2 a page.
        let ink = cost.ink.unwrap();
        assert!(ink > 0.06 && ink < 0.07, "{ink}");
        assert!(cost.describe().unwrap().starts_with(&format!("Paper {:.2} and ink about {ink:.2}: ", cost.paper.unwrap())));

        // Card backs add their ink; until the back is measured there's no estimate.
        print.backs.enabled = true;
        assert_eq!(ink_pages(&p, &print, |_| Some(1.0), None), None);
        let both = ink_pages(&p, &print, |_| Some(1.0), Some(1.0)).unwrap();
        assert!((both - 2.0 * pages.unwrap()).abs() < 1e-9);
        // An image not measured yet leaves the ink unknown, and the paper still shows.
        let cost = run_cost(&p, &print, ink_pages(&p, &print, |_| None, Some(1.0))).unwrap();
        assert_eq!(cost.ink, None);
        assert!(cost.describe().unwrap().starts_with("Paper "));
    }
}
