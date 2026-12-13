//! A project's cards as a list to paste into, or upload to, a deck site.

use serde::{Deserialize, Serialize};

use crate::project::CardEntry;

/// The kinds of list the deck sites take.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListFormat {
    /// "4 Lightning Bolt (2X2) 117": keeps the printings.
    #[default]
    Printings,
    /// "4 Lightning Bolt".
    Names,
    /// One name per line, repeated for each copy.
    CubeCobra,
    /// Count, name, set and collector number, for spreadsheets and collection sites.
    Csv,
}

impl ListFormat {
    pub const ALL: [ListFormat; 4] = [ListFormat::Printings, ListFormat::Names, ListFormat::CubeCobra, ListFormat::Csv];

    pub fn label(self) -> &'static str {
        match self {
            ListFormat::Printings => "Moxfield, Archidekt, AetherHub",
            ListFormat::Names => "MTGGoldfish, TappedOut, Deckstats",
            ListFormat::CubeCobra => "Cube Cobra",
            ListFormat::Csv => "CSV spreadsheet",
        }
    }

    /// How the list reads, and where it goes.
    pub fn hint(self) -> &'static str {
        match self {
            ListFormat::Printings => "Count, name, set and number, so the site shows the same printings. Paste it into the site's deck import.",
            ListFormat::Names => "Count and name. Paste it into the site's deck import; it picks the printings.",
            ListFormat::CubeCobra => "One name for each card. Paste it into your cube's bulk add.",
            ListFormat::Csv => "Count, name, set and collector number in columns, for a spreadsheet or a collection site.",
        }
    }

    /// The word for it on the command line.
    pub fn key(self) -> &'static str {
        match self {
            ListFormat::Printings => "printings",
            ListFormat::Names => "names",
            ListFormat::CubeCobra => "cubecobra",
            ListFormat::Csv => "csv",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.key().eq_ignore_ascii_case(key.trim()))
    }

    pub fn extension(self) -> &'static str {
        if self == ListFormat::Csv { "csv" } else { "txt" }
    }
}

/// One line of a list: a card and how many.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListLine {
    pub count: u32,
    pub name: String,
    pub set: String,
    pub number: String,
}

/// A project's cards as deck sites count them, and what had to be left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardList {
    pub lines: Vec<ListLine>,
    /// Copies of tokens and emblems, which aren't part of a deck.
    pub tokens: u32,
    /// Copies of cards with images of your own, which no site can look up.
    pub own_images: u32,
}

impl CardList {
    /// Every card of the project once: the back faces of double-faced cards are left out, and
    /// copies of the same printing are counted together.
    pub fn of(cards: &[CardEntry]) -> Self {
        let mut list = CardList::default();
        // (set, number) -> the name of the card's front face, and its line.
        let mut seen: Vec<(String, String, String, usize)> = Vec::new();
        for c in cards.iter().filter(|c| c.copies > 0) {
            if c.token {
                list.tokens += c.copies;
                continue;
            }
            let (Some(set), Some(number)) = (&c.set, &c.number) else {
                list.own_images += c.copies;
                continue;
            };
            let set = set.to_ascii_lowercase();
            match seen.iter().find(|(s, n, _, _)| *s == set && n == number) {
                // Another face of a card already listed.
                Some((_, _, name, _)) if !name.eq_ignore_ascii_case(&c.name) => {}
                Some(&(_, _, _, line)) => {
                    if let Some(l) = list.lines.get_mut(line) {
                        l.count += c.copies;
                    }
                }
                None => {
                    seen.push((set.clone(), number.clone(), c.name.clone(), list.lines.len()));
                    list.lines.push(ListLine { count: c.copies, name: c.name.clone(), set, number: number.clone() });
                }
            }
        }
        list
    }

    pub fn total(&self) -> u32 {
        self.lines.iter().map(|l| l.count).sum()
    }

    /// The list as text in `format`, ending in a newline. Names-only formats merge printings
    /// of the same card.
    pub fn render(&self, format: ListFormat) -> String {
        let mut out = String::new();
        match format {
            ListFormat::Printings => {
                for l in &self.lines {
                    out.push_str(&format!("{} {} ({}) {}\n", l.count, l.name, l.set.to_ascii_uppercase(), l.number));
                }
            }
            ListFormat::Names => {
                for (count, name) in self.by_name() {
                    out.push_str(&format!("{count} {name}\n"));
                }
            }
            ListFormat::CubeCobra => {
                for (count, name) in self.by_name() {
                    for _ in 0..count {
                        out.push_str(name);
                        out.push('\n');
                    }
                }
            }
            ListFormat::Csv => {
                out.push_str("Count,Name,Set,Collector Number\n");
                for l in &self.lines {
                    out.push_str(&format!(
                        "{},{},{},{}\n",
                        l.count,
                        csv_field(&l.name),
                        csv_field(&l.set.to_ascii_uppercase()),
                        csv_field(&l.number)
                    ));
                }
            }
        }
        out
    }

    /// Counts by card name, in the order the names first appear.
    fn by_name(&self) -> Vec<(u32, &str)> {
        let mut out: Vec<(u32, &str)> = Vec::new();
        for l in &self.lines {
            match out.iter_mut().find(|(_, n)| n.eq_ignore_ascii_case(&l.name)) {
                Some((count, _)) => *count += l.count,
                None => out.push((l.count, &l.name)),
            }
        }
        out
    }

    /// What was left out, as a sentence, or None.
    pub fn left_out(&self) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        match self.tokens {
            0 => {}
            1 => parts.push("1 token".into()),
            n => parts.push(format!("{n} tokens")),
        }
        match self.own_images {
            0 => {}
            1 => parts.push("1 card with your own image".into()),
            n => parts.push(format!("{n} cards with your own images")),
        }
        (!parts.is_empty()).then(|| format!("Left out: {}.", parts.join(" and ")))
    }
}

/// A CSV field, quoted when it has to be.
fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn card(name: &str, copies: u32, set: Option<&str>, number: Option<&str>) -> CardEntry {
        CardEntry {
            name: name.into(),
            image: PathBuf::from(format!("/img/{name}.png")),
            copies,
            set: set.map(Into::into),
            number: number.map(Into::into),
            default_printing: false,
            token: false,
            playtest: None,
        }
    }

    fn deck() -> Vec<CardEntry> {
        vec![
            card("Lightning Bolt", 3, Some("2x2"), Some("117")),
            card("Delver of Secrets", 2, Some("isd"), Some("51")),
            card("Insectile Aberration", 2, Some("isd"), Some("51")),
            card("Lightning Bolt", 1, Some("m10"), Some("146")),
            card("Lightning Bolt", 1, Some("2X2"), Some("117")),
            card("My Alter", 1, None, None),
            CardEntry { token: true, ..card("Spirit", 2, Some("tavr"), Some("3")) },
            card("Counterspell, Again", 1, Some("plst"), Some("ME4-45")),
            card("Gone", 0, Some("abc"), Some("1")),
        ]
    }

    #[test]
    fn lists_cards_once_without_back_faces_tokens_or_own_images() {
        let l = CardList::of(&deck());
        let names: Vec<(u32, &str)> = l.lines.iter().map(|l| (l.count, l.name.as_str())).collect();
        assert_eq!(names, [(4, "Lightning Bolt"), (2, "Delver of Secrets"), (1, "Lightning Bolt"), (1, "Counterspell, Again")]);
        assert_eq!((l.total(), l.tokens, l.own_images), (8, 2, 1));
        assert_eq!(l.left_out().as_deref(), Some("Left out: 2 tokens and 1 card with your own image."));
        assert_eq!(CardList::of(&[card("Opt", 1, Some("xln"), Some("65"))]).left_out(), None);
    }

    #[test]
    fn renders_each_format() {
        let l = CardList::of(&deck());
        assert_eq!(
            l.render(ListFormat::Printings),
            "4 Lightning Bolt (2X2) 117\n2 Delver of Secrets (ISD) 51\n1 Lightning Bolt (M10) 146\n1 Counterspell, Again (PLST) ME4-45\n"
        );
        assert_eq!(l.render(ListFormat::Names), "5 Lightning Bolt\n2 Delver of Secrets\n1 Counterspell, Again\n");
        assert_eq!(l.render(ListFormat::CubeCobra).lines().filter(|n| *n == "Lightning Bolt").count(), 5);
        assert_eq!(l.render(ListFormat::CubeCobra).lines().count(), 8);
        let csv = l.render(ListFormat::Csv);
        assert!(csv.starts_with("Count,Name,Set,Collector Number\n4,Lightning Bolt,2X2,117\n"));
        assert!(csv.contains("1,\"Counterspell, Again\",PLST,ME4-45\n"));
    }

    /// The cards in a list, read the way the app reads pasted lists.
    fn read(text: &str) -> Vec<crate::deck::DeckLine> {
        crate::import::card_list_csv(text).map_or_else(|| crate::deck::parse(text).cards, |i| i.cards)
    }

    #[test]
    fn lists_read_back_as_the_same_cards() {
        let l = CardList::of(&deck());
        for format in [ListFormat::Names, ListFormat::CubeCobra] {
            let back = read(&l.render(format));
            assert_eq!(back.iter().map(|d| d.count).sum::<u32>(), l.total(), "{format:?}");
            assert!(back.iter().all(|d| d.set.is_none()));
        }
        for format in [ListFormat::Printings, ListFormat::Csv] {
            let back = read(&l.render(format));
            let got: Vec<(u32, String, Option<String>, Option<String>)> =
                back.into_iter().map(|d| (d.count, d.name, d.set.map(|s| s.to_ascii_lowercase()), d.number)).collect();
            let want: Vec<(u32, String, Option<String>, Option<String>)> =
                l.lines.iter().map(|x| (x.count, x.name.clone(), Some(x.set.clone()), Some(x.number.clone()))).collect();
            assert_eq!(got, want, "{format:?}");
        }
    }

    #[test]
    fn formats_have_keys_for_the_command_line() {
        for f in ListFormat::ALL {
            assert_eq!(ListFormat::from_key(f.key()), Some(f));
        }
        assert_eq!(ListFormat::from_key("CubeCobra"), Some(ListFormat::CubeCobra));
        assert_eq!(ListFormat::from_key("arena"), None);
    }
}
