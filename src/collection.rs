//! Your own cards, imported from a collection app's export, so the proxies for a deck can
//! leave out the cards you already have. Saved as `collection.json` (see
//! `docs/file-format.md`).

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::deck::DeckLine;
use crate::fileformat::{self, Kind, Problem, Unknown};

/// How many of each card you own.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    /// Copies by card, under [`key`].
    pub cards: BTreeMap<String, u32>,
}

/// A card's name as the collection keeps it: its front face's, in lower case, so "Delver of
/// Secrets // Insectile Aberration" and "Delver of Secrets" are the same card.
pub fn key(name: &str) -> String {
    name.split(" // ").next().unwrap_or(name).trim().to_lowercase()
}

impl Collection {
    pub fn path() -> Option<PathBuf> {
        crate::paths::data_dir().map(|d| d.join("collection.json"))
    }

    /// The saved collection, if there is one this version can read.
    pub fn load() -> Option<Self> {
        Self::from_text(&std::fs::read_to_string(Self::path()?).ok()?).ok()
    }

    /// A collection from the text of its file, brought up to date if an older version of the app
    /// saved it.
    pub fn from_text(text: &str) -> Result<Self, Problem> {
        Ok(fileformat::read::<Collection>(Kind::Collection, serde_json::from_str(text)?)?.0)
    }

    /// The text of its file.
    pub fn to_text(&self) -> Result<String, String> {
        fileformat::to_text(Kind::Collection, self, &Unknown::default(), false)
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path().ok_or("HOME isn't set.")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = self.to_text()?;
        fileformat::save(&path, Kind::Collection, text.as_bytes()).map(|_| ()).map_err(|e| format!("Couldn't save your collection: {e}"))
    }

    /// Forget the saved collection.
    pub fn remove() -> Result<(), String> {
        match Self::path().map(std::fs::remove_file) {
            Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Couldn't forget your collection: {e}")),
            _ => Ok(()),
        }
    }

    /// A collection from a collection app's CSV export (ManaBox, Moxfield, Deckbox, Archidekt
    /// and the like) or a plain list of cards, one per line.
    pub fn parse(text: &str) -> Result<Self, String> {
        let lines = match crate::import::card_list_csv(text) {
            Some(imported) => imported.cards,
            None => crate::deck::parse(text).cards,
        };
        let mut cards = BTreeMap::new();
        for l in &lines {
            let n: &mut u32 = cards.entry(key(&l.name)).or_default();
            *n = n.saturating_add(l.count);
        }
        if cards.is_empty() {
            return Err("That file has no cards in it. Export your collection as CSV from the app you keep it in.".into());
        }
        Ok(Self { cards })
    }

    /// Every card counted, copies included.
    pub fn total(&self) -> u32 {
        self.cards.values().fold(0, |a, n| a.saturating_add(*n))
    }

    /// Take the copies you own out of `lines`, dropping cards you have all you need of.
    /// Returns how many copies came out.
    pub fn take_owned(&self, lines: &mut Vec<DeckLine>) -> u32 {
        // What's left to use of each card, as a list can name one card on more than one line.
        let mut left: HashMap<String, u32> = HashMap::new();
        let mut taken = 0;
        for l in lines.iter_mut() {
            let k = key(&l.name);
            let have = left.entry(k.clone()).or_insert_with(|| self.cards.get(&k).copied().unwrap_or(0));
            let used = (*have).min(l.count);
            *have -= used;
            l.count -= used;
            taken += used;
        }
        lines.retain(|l| l.count > 0);
        taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(count: u32, name: &str) -> DeckLine {
        DeckLine { count, name: name.into(), ..Default::default() }
    }

    #[test]
    fn collections_read_from_csv_exports_and_lists() {
        // ManaBox's export: a row per printing, so a card can be on more than one.
        let manabox = "Name,Set code,Set name,Collector number,Foil,Rarity,Quantity,ManaBox ID\n\
                       Lightning Bolt,2X2,Double Masters 2022,117,normal,uncommon,2,1\n\
                       Lightning Bolt,M10,Magic 2010,146,foil,common,1,2\n\
                       \"Delver of Secrets // Insectile Aberration\",ISD,Innistrad,51,normal,common,1,3\n";
        let c = Collection::parse(manabox).unwrap();
        assert_eq!(c.cards.get("lightning bolt"), Some(&3));
        assert_eq!(c.cards.get("delver of secrets"), Some(&1));
        assert_eq!(c.total(), 4);
        let list = Collection::parse("4 Sol Ring\n1 Island\n").unwrap();
        assert_eq!((list.cards.get("sol ring"), list.total()), (Some(&4), 5));
        assert!(Collection::parse("Name,Quantity\n").is_err());
    }

    #[test]
    fn owned_copies_come_out_of_a_list() {
        let c = Collection::parse("3 Lightning Bolt\n1 Delver of Secrets\n5 Sol Ring\n").unwrap();
        let mut lines = vec![
            line(4, "Lightning Bolt"),
            line(1, "Delver of Secrets // Insectile Aberration"),
            line(2, "Opt"),
            line(1, "sol ring"),
            line(1, "Lightning Bolt"),
        ];
        assert_eq!(c.take_owned(&mut lines), 5);
        // One Bolt still to proxy, and the second line's Bolt, as the three owned are used up.
        assert_eq!(lines, [line(1, "Lightning Bolt"), line(2, "Opt"), line(1, "Lightning Bolt")]);
    }
}
