//! Low-ink copies: a project's cards drawn as text, black on white, from Scryfall's card text,
//! to playtest a deck for a fraction of the ink a full-colour proxy takes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::playtest::PlaytestCard;
use crate::project::{CardEntry, Project};
use crate::scryfall::{Client, Http};

/// A project's low-ink copy.
#[derive(Clone, Debug)]
pub struct LowInk {
    pub project: Project,
    /// Cards drawn as text, counting copies, and a card's faces once.
    pub drawn: usize,
    /// Cards Scryfall has no text for, your own images say, left as they were.
    pub kept: Vec<String>,
}

/// A copy of `project` with each card drawn as text in `dir`. Cards from Scryfall get their
/// text from it; playtest cards lose their frame and art; anything else stays as it was. The
/// sheets' progress and the deck it came from aren't copied.
pub fn copy<H: Http>(
    project: &Project,
    client: &mut Client<H>,
    dir: &Path,
    progress: &mut dyn FnMut(String, Option<f32>),
    cancelled: &dyn Fn() -> bool,
) -> Result<LowInk, String> {
    let size = crate::layout::card_size(&project.layout.card).map_or((63.0, 88.0), |c| (c.width, c.height));
    let printings: Vec<(String, String)> =
        project.cards.iter().filter(|c| c.playtest.is_none()).filter_map(|c| Some((c.set.clone()?, c.number.clone()?))).collect();
    let found = if printings.is_empty() {
        Vec::new()
    } else {
        progress("Looking up the cards\u{2019} text".into(), None);
        client.cards_at(&printings).map_err(|e| e.to_string())?
    };
    let key = |set: &str, number: &str| (set.to_lowercase(), number.to_owned());
    let text: HashMap<(String, String), Value> = found
        .into_iter()
        .map(|c| (key(c.get("set").and_then(Value::as_str).unwrap_or(""), c.get("collector_number").and_then(Value::as_str).unwrap_or("")), c))
        .collect();
    // Each card is drawn once, however many entries it has.
    let mut drawn_at: HashMap<String, PathBuf> = HashMap::new();
    let (mut cards, mut kept) = (Vec::with_capacity(project.cards.len()), Vec::<CardEntry>::new());
    let total = project.cards.len().max(1);
    for (i, entry) in project.cards.iter().enumerate() {
        if cancelled() {
            return Err("Stopped making the low-ink copy.".into());
        }
        let card = match (&entry.playtest, &entry.set, &entry.number) {
            (Some(p), _, _) => Some(PlaytestCard { low_ink: true, art: None, ..p.clone() }),
            (None, Some(set), Some(number)) => text.get(&key(set, number)).map(|c| PlaytestCard::from_scryfall(c, &entry.name)),
            _ => None,
        };
        let Some(card) = card else {
            kept.push(entry.clone());
            cards.push(entry.clone());
            continue;
        };
        progress(format!("Drawing {}", entry.name), Some(i as f32 / total as f32));
        let said = serde_json::to_string(&card).unwrap_or_default();
        let image = match drawn_at.get(&said) {
            Some(path) => path.clone(),
            None => {
                let path = card.save(size, dir)?;
                drawn_at.insert(said, path.clone());
                path
            }
        };
        // The text is the same in every printing: nothing to choose.
        cards.push(CardEntry { image, playtest: Some(card), default_printing: false, ..entry.clone() });
    }
    let project = project.with_cards(cards);
    let drawn = project.total_cards().saturating_sub(project.with_cards(kept.clone()).total_cards());
    Ok(LowInk { project, drawn, kept: kept.into_iter().map(|c| c.name).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scryfall::{Raw, ScryfallError};
    use serde_json::json;

    struct Cards;

    impl Http for Cards {
        fn post_json(&self, _url: &str, body: &Value) -> Result<Value, ScryfallError> {
            let ids = body.get("identifiers").and_then(Value::as_array).cloned().unwrap_or_default();
            let data: Vec<Value> = ids
                .iter()
                .filter_map(|i| match (i.get("set")?.as_str()?, i.get("collector_number")?.as_str()?) {
                    ("lea", "161") => Some(json!({
                        "name": "Lightning Bolt", "set": "lea", "collector_number": "161", "layout": "normal",
                        "mana_cost": "{R}", "type_line": "Instant", "oracle_text": "Lightning Bolt deals 3 damage to any target.",
                        "image_uris": { "png": "https://img/lea/161.png" }
                    })),
                    ("isd", "51") => Some(json!({
                        "name": "Delver of Secrets // Insectile Aberration", "set": "isd", "collector_number": "51", "layout": "transform",
                        "card_faces": [
                            { "name": "Delver of Secrets", "mana_cost": "{U}", "type_line": "Creature \u{2014} Human Wizard",
                              "oracle_text": "At the beginning of your upkeep, look at the top card of your library.",
                              "power": "1", "toughness": "1", "image_uris": { "png": "https://img/isd/51a.png" } },
                            { "name": "Insectile Aberration", "mana_cost": "", "type_line": "Creature \u{2014} Human Insect",
                              "oracle_text": "Flying", "power": "3", "toughness": "2", "image_uris": { "png": "https://img/isd/51b.png" } }
                        ]
                    })),
                    _ => None,
                })
                .collect();
            Ok(json!({ "data": data }))
        }
        fn get_json(&self, _url: &str, _query: &[(&str, &str)]) -> Result<Option<Value>, ScryfallError> {
            Ok(None)
        }
        fn get_bytes(&self, _url: &str) -> Result<Vec<u8>, ScryfallError> {
            Ok(Vec::new())
        }
        fn send(&self, _req: &Raw) -> Result<(u16, Vec<u8>), ScryfallError> {
            Ok((404, Vec::new()))
        }
    }

    fn entry(name: &str, set: &str, number: &str, copies: u32) -> CardEntry {
        CardEntry {
            name: name.into(),
            copies,
            set: Some(set.into()),
            number: Some(number.into()),
            default_printing: true,
            ..CardEntry::from_image(Path::new("/nowhere/card.png"))
        }
    }

    /// Cards become text, each face of a two-sided card its own side; the faces still pair up,
    /// and cards Scryfall doesn't know stay as they were.
    #[test]
    fn a_project_is_copied_as_text() {
        let dir = std::env::temp_dir().join(format!("magiccraft-lowink-{}", std::process::id()));
        let mut client = Client::with_http(Cards, "https://api.test", None);
        let project = Project {
            cards: vec![
                entry("Lightning Bolt", "LEA", "161", 4),
                entry("Delver of Secrets", "isd", "51", 2),
                entry("Insectile Aberration", "isd", "51", 2),
                CardEntry { copies: 3, ..CardEntry::from_image(Path::new("/home/me/my-card.png")) },
                entry("Lightning Bolt", "lea", "161", 1),
            ],
            two_sided_faces: true,
            ..Project::default()
        };
        let copy = copy(&project, &mut client, &dir, &mut |_, _| {}, &|| false).unwrap();
        assert_eq!((copy.drawn, copy.kept.as_slice()), (7, ["my card".to_owned()].as_slice()));
        let cards = &copy.project.cards;
        let said = |i: usize| cards.get(i).and_then(|c| c.playtest.clone()).unwrap();
        assert_eq!((said(0).name.as_str(), said(0).cost.as_str(), said(0).low_ink), ("Lightning Bolt", "{R}", true));
        assert_eq!((said(1).name.as_str(), said(1).pt.as_str()), ("Delver of Secrets", "1/1"));
        assert_eq!((said(2).name.as_str(), said(2).text.as_str(), said(2).pt.as_str()), ("Insectile Aberration", "Flying", "3/2"));
        assert!(cards.get(3).is_some_and(|c| c.playtest.is_none() && c.image == Path::new("/home/me/my-card.png")));
        // Same names, copies and printings, so the faces still pair up; one image per card.
        let first = cards.first().unwrap();
        assert_eq!((first.name.as_str(), first.copies, first.set.as_deref(), first.default_printing), ("Lightning Bolt", 4, Some("LEA"), false));
        assert_eq!(cards.get(4).map(|c| &c.image), Some(&first.image));
        assert!(first.image.starts_with(&dir) && first.image.exists());
        assert_eq!(copy.project.groups().len(), project.groups().len());
        let _ = std::fs::remove_dir_all(dir);
    }
}
