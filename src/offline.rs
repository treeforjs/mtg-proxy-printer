//! Cards downloaded ahead of time, to add and print with no internet: a whole set, a Cube Cobra
//! cube or the cards in a project, each card's data and its images.
//!
//! They're kept in the app's data folder (`~/.local/share/magiccraft/offline`), not the cache,
//! so deleting the cache leaves them. Each download is a file of its own in `downloads`, saved
//! as `docs/file-format.md` describes; the images are in `images`, named as the cache names
//! them and shared between downloads. When Scryfall can't be reached,
//! [`crate::scryfall::Client`] looks here instead, through an [`Index`] of every card in them.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::deck::DeckLine;
use crate::fileformat::{self, Kind, Problem, Unknown};
use crate::import::Imported;
use crate::scryfall::{self, Client, Face, Found, Http, Prefer, PrintingChoice, ScryfallError, SearchCard, SearchPage};

/// Images downloaded at once: Scryfall's image servers aren't rate-limited, but a few at a time
/// is plenty.
pub const IMAGES_AT_ONCE: usize = 4;
/// About how big a card image is: Scryfall's PNGs of cards from Wilds of Eldraine (September
/// 2023) on are smaller than older ones. Sampled in December 2026: most newer ones are 0.4 MB,
/// with a few as big as the older ones' 1.5 to 1.8 MB.
pub const NEWER_IMAGE_BYTES: u64 = 550_000;
pub const OLDER_IMAGE_BYTES: u64 = 1_600_000;
const SMALLER_IMAGES_FROM: &str = "2023-09";
/// For a card whose set isn't known.
const ANY_IMAGE_BYTES: u64 = 1_200_000;
/// A card's data, in its download's file.
const CARD_DATA_BYTES: u64 = 450;

/// The folder they're kept in: in the app's data folder, or a folder of the tests' own.
pub fn default_dir() -> Option<PathBuf> {
    #[cfg(test)]
    return Some(std::env::temp_dir().join(format!("magiccraft-offline-tests-{}", std::process::id())));
    #[cfg(not(test))]
    crate::paths::data_dir().map(|d| d.join("offline"))
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// What a download is of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Of {
    #[default]
    Set,
    Cube,
    Project,
}

impl Of {
    pub fn label(self) -> &'static str {
        match self {
            Of::Set => "Set",
            Of::Cube => "Cube",
            Of::Project => "Project",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Of::Set => "set",
            Of::Cube => "cube",
            Of::Project => "project",
        }
    }
}

/// One face of a card: its name, and where its image comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Side {
    pub name: String,
    pub image: String,
}

/// A card as it's kept: what searching, choosing printings and adding cards need of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    /// Scryfall's id for the printing.
    pub id: String,
    /// Scryfall's id for the card, the same in every printing.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub oracle_id: String,
    pub name: String,
    pub set: String,
    pub set_name: String,
    pub number: String,
    /// When the printing came out: "2024-06-14".
    #[serde(skip_serializing_if = "String::is_empty")]
    pub released: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub type_line: String,
    /// The faces that print, front first.
    pub faces: Vec<Side>,
    /// The Scryfall ids of the tokens, emblems and the like it makes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
    /// A token, emblem or the like: left out of searches that don't ask for them.
    #[serde(skip_serializing_if = "is_false")]
    pub token: bool,
    /// A promo, a boxed drop, a reprint on The List or the like, which choosing the oldest or
    /// newest printing passes over.
    #[serde(skip_serializing_if = "is_false")]
    pub promo: bool,
    /// In a showcase, borderless, extended-art, full-art or inverted frame.
    #[serde(skip_serializing_if = "is_false")]
    pub special_frame: bool,
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_owned()
}

fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

impl Card {
    /// A card from Scryfall's description of it; None when it has no image to print.
    pub fn from_json(v: &Value) -> Option<Card> {
        let id = text(v, "id");
        let faces: Vec<Side> = scryfall::faces(v).into_iter().map(|f| Side { name: f.name, image: f.image_url }).collect();
        if id.is_empty() || faces.is_empty() {
            return None;
        }
        let (layout, set_type, set) = (text(v, "layout"), text(v, "set_type"), text(v, "set"));
        let effects: Vec<&str> =
            v.get("frame_effects").and_then(Value::as_array).map(|e| e.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        Some(Card {
            id,
            oracle_id: text(v, "oracle_id"),
            name: text(v, "name"),
            set_name: text(v, "set_name"),
            number: text(v, "collector_number"),
            released: text(v, "released_at"),
            type_line: text(v, "type_line"),
            faces,
            parts: scryfall::pieces(v),
            token: matches!(layout.as_str(), "token" | "double_faced_token" | "emblem") || set_type == "token",
            promo: flag(v, "promo") || matches!(set_type.as_str(), "promo" | "box" | "memorabilia" | "funny") || set == "plst",
            special_frame: text(v, "border_color") == "borderless"
                || flag(v, "full_art")
                || effects.iter().any(|e| matches!(*e, "showcase" | "extendedart" | "inverted")),
            set,
        })
    }

    /// Its faces, as the rest of the app knows them.
    pub fn faces(&self) -> Vec<Face> {
        self.faces
            .iter()
            .enumerate()
            .map(|(i, s)| Face { name: s.name.clone(), set: self.set.clone(), number: self.number.clone(), face: i, image_url: s.image.clone() })
            .collect()
    }

    /// As a search result.
    pub fn search_card(&self) -> SearchCard {
        SearchCard {
            id: self.id.clone(),
            name: self.name.clone(),
            set: self.set.clone(),
            set_name: self.set_name.clone(),
            number: self.number.clone(),
            released: self.released.clone(),
            preview_url: self.faces.first().map(|f| f.image.clone()),
            faces: self.faces(),
        }
    }

    /// Whether `name` names this card: its whole name, its front face's, or either face's.
    fn named(&self, name: &str) -> bool {
        let key = scryfall::name_key(name);
        scryfall::name_key(&self.name) == key
            || self.name.eq_ignore_ascii_case(name.trim())
            || self.faces.iter().any(|f| f.name.eq_ignore_ascii_case(name.trim()))
    }

    /// The same card in every printing.
    fn card_key(&self) -> String {
        if self.oracle_id.is_empty() { scryfall::name_key(&self.name) } else { self.oracle_id.clone() }
    }
}

/// A line of a cube's list, kept to import the cube with no internet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub count: u32,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub set: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

impl From<&DeckLine> for Line {
    fn from(l: &DeckLine) -> Self {
        Line { count: l.count, name: l.name.clone(), set: l.set.clone(), number: l.number.clone(), id: l.id.clone() }
    }
}

impl From<&Line> for DeckLine {
    fn from(l: &Line) -> Self {
        DeckLine { count: l.count.max(1), name: l.name.clone(), set: l.set.clone(), number: l.number.clone(), id: l.id.clone() }
    }
}

/// One download: what it's of, and its cards.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Download {
    pub of: Of,
    /// The set's code, the cube's id on Cube Cobra, or the project's name.
    pub key: String,
    /// The set's or cube's name, or the project's.
    pub name: String,
    /// When it was downloaded, in seconds since 1970.
    pub at: u64,
    /// Every image came: it wasn't stopped part way, and none failed.
    pub complete: bool,
    /// The tokens its cards make came too.
    pub tokens: bool,
    /// A cube's list, with how many of each card.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub list: Vec<Line>,
    pub cards: Vec<Card>,
    #[serde(skip)]
    pub unknown: Unknown,
}

/// A name made safe for a file name: "Izzet Tempo" is "izzet-tempo".
fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.trim().chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').chars().take(60).collect::<String>();
    if out.is_empty() { "cards".into() } else { out }
}

impl Download {
    /// A download from the text of its file, brought up to date if an older version of the app
    /// saved it.
    pub fn from_text(text: &str) -> Result<Self, Problem> {
        let (mut d, unknown) = fileformat::read::<Download>(Kind::Offline, serde_json::from_str(text)?)?;
        d.unknown = unknown;
        Ok(d)
    }

    /// The text of its file, on one line.
    pub fn to_text(&self) -> Result<String, String> {
        fileformat::to_text(Kind::Offline, self, &self.unknown, false)
    }

    /// Its file's name: "set-mh3.json", "cube-vintage.json", "project-izzet-tempo.json".
    pub fn file_name(&self) -> String {
        format!("{}-{}.json", self.of.word(), slug(&self.key))
    }

    /// The image files its cards need, by name.
    pub fn image_names(&self) -> HashSet<String> {
        self.cards.iter().flat_map(Card::faces).map(|f| f.cache_name()).collect()
    }

    /// How many of its cards are tokens and the like.
    pub fn token_count(&self) -> usize {
        self.cards.iter().filter(|c| c.token).count()
    }
}

/// A download as the list of them shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed {
    /// Its file in `downloads`.
    pub file: String,
    pub of: Of,
    pub key: String,
    pub name: String,
    pub at: u64,
    pub cards: usize,
    pub tokens: usize,
    /// Images there, of those its cards need.
    pub images: usize,
    pub faces: usize,
    /// Its images' and its file's size.
    pub bytes: u64,
    pub complete: bool,
    /// Why it couldn't be read, such as being saved by a newer version.
    pub problem: Option<String>,
}

/// Where downloads are kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Store {
    dir: PathBuf,
}

/// Link `from` to `to`, or copy it when a link can't be made (another file system, say), so the
/// file is in both places for the space of one.
pub fn link_or_copy(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if std::fs::hard_link(from, to).is_ok() {
        return Ok(());
    }
    let tmp = to.with_extension("part");
    std::fs::copy(from, &tmp)?;
    std::fs::rename(tmp, to)
}

/// A card image a project needs, gone from the cache (deleted, say), put back from the
/// downloads when it's among them, so the project prints as it did. Whether it's there now.
pub fn restore(path: &Path) -> bool {
    match (Store::open(), crate::paths::cache_dir()) {
        (Some(store), Some(cache)) => restore_in(path, &store, &cache.join("scryfall")),
        _ => false,
    }
}

fn restore_in(path: &Path, store: &Store, cache: &Path) -> bool {
    if path.is_file() {
        return true;
    }
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else { return false };
    let kept = store.images().join(name);
    dir == cache && kept.is_file() && link_or_copy(&kept, path).is_ok()
}

fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

impl Store {
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Store { dir: dir.into() }
    }

    /// The app's own.
    pub fn open() -> Option<Self> {
        default_dir().map(Store::at)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn downloads(&self) -> PathBuf {
        self.dir.join("downloads")
    }

    /// Where the images are.
    pub fn images(&self) -> PathBuf {
        self.dir.join("images")
    }

    /// Where a face's image goes.
    pub fn image_path(&self, face: &Face) -> PathBuf {
        self.images().join(face.cache_name())
    }

    /// A face's image, if it's been downloaded.
    pub fn image(&self, face: &Face) -> Option<PathBuf> {
        Some(self.image_path(face)).filter(|p| p.is_file())
    }

    /// Save a download, in place of any other of the same thing.
    pub fn save(&self, d: &Download) -> Result<PathBuf, String> {
        let dir = self.downloads();
        std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make {}: {e}", dir.display()))?;
        let path = dir.join(d.file_name());
        let text = d.to_text()?;
        // Saved over as it is, whatever version saved it: a download can always be made again.
        fileformat::write_atomic(&path, text.as_bytes()).map_err(|e| format!("Couldn't save {}: {e}", path.display()))?;
        Ok(path)
    }

    /// Every download's file, by name, in order, and what's in it or why it can't be read.
    fn read_all(&self) -> Vec<(String, Result<Download, String>)> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(self.downloads())
            .map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect())
            .unwrap_or_default();
        files.sort();
        files
            .into_iter()
            .filter_map(|p| {
                let name = p.file_name()?.to_string_lossy().into_owned();
                if name.starts_with('.') {
                    return None;
                }
                let read = std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| {
                    Download::from_text(&t).map_err(|e| match e {
                        Problem::Newer(_) => "Saved by a newer version of MagicCraft.".to_owned(),
                        Problem::Unreadable(e) => format!("Can\u{2019}t be read: {e}"),
                    })
                });
                Some((name, read))
            })
            .collect()
    }

    /// Every download that can be read.
    pub fn load_all(&self) -> Vec<Download> {
        self.read_all().into_iter().filter_map(|(_, d)| d.ok()).collect()
    }

    /// The download in file `file`.
    pub fn load(&self, file: &str) -> Result<Download, String> {
        let text = std::fs::read_to_string(self.downloads().join(file)).map_err(|e| e.to_string())?;
        Download::from_text(&text).map_err(|e| match e {
            Problem::Newer(_) => "It was saved by a newer version of MagicCraft.".to_owned(),
            Problem::Unreadable(e) => e,
        })
    }

    /// What's been downloaded, newest first, with each one's size.
    pub fn list(&self) -> Vec<Listed> {
        let mut out: Vec<Listed> = self
            .read_all()
            .into_iter()
            .map(|(file, d)| {
                let own = file_size(&self.downloads().join(&file));
                match d {
                    Ok(d) => {
                        let names = d.image_names();
                        let sizes: Vec<u64> = names.iter().map(|n| self.images().join(n)).filter(|p| p.is_file()).map(|p| file_size(&p)).collect();
                        Listed {
                            file,
                            of: d.of,
                            key: d.key.clone(),
                            name: d.name.clone(),
                            at: d.at,
                            cards: d.cards.len() - d.token_count(),
                            tokens: d.token_count(),
                            images: sizes.len(),
                            faces: names.len(),
                            bytes: own + sizes.iter().sum::<u64>(),
                            complete: d.complete && sizes.len() == names.len(),
                            problem: None,
                        }
                    }
                    Err(problem) => Listed { name: file.clone(), file, bytes: own, problem: Some(problem), ..Listed::default() },
                }
            })
            .collect();
        out.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.name.cmp(&b.name)));
        out
    }

    /// Everything kept, images shared between downloads counted once.
    pub fn total_bytes(&self) -> u64 {
        let files = |dir: PathBuf| std::fs::read_dir(dir).map(|d| d.flatten().map(|e| file_size(&e.path())).sum::<u64>()).unwrap_or(0);
        files(self.downloads()) + files(self.images())
    }

    /// Remove a download, and the images no other download needs. Returns the space freed.
    pub fn remove(&self, file: &str) -> Result<u64, String> {
        if file.contains('/') || file.starts_with('.') {
            return Err(format!("{file} isn\u{2019}t a download."));
        }
        let path = self.downloads().join(file);
        let all = self.read_all();
        let mine = all.iter().find(|(f, _)| f == file).and_then(|(_, d)| d.as_ref().ok()).map(Download::image_names).unwrap_or_default();
        let others: Vec<HashSet<String>> =
            all.iter().filter(|(f, _)| f != file).filter_map(|(_, d)| d.as_ref().ok()).map(Download::image_names).collect();
        let mut freed = file_size(&path);
        std::fs::remove_file(&path)
            .or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
            .map_err(|e| format!("Couldn\u{2019}t remove {}: {e}", path.display()))?;
        let mut gone: Vec<PathBuf> = mine.iter().filter(|n| !others.iter().any(|o| o.contains(*n))).map(|n| self.images().join(n)).collect();
        // The card back goes with the last download, and anything a download stopped part way left.
        if all.len() <= 1 {
            gone.push(self.images().join(scryfall::CARD_BACK_FILE));
            if let Ok(dir) = std::fs::read_dir(self.images()) {
                gone.extend(dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "part")));
            }
        }
        for p in gone {
            let size = file_size(&p);
            if std::fs::remove_file(&p).is_ok() {
                freed += size;
            }
        }
        Ok(freed)
    }

    /// Every card downloaded, to look up.
    pub fn index(&self) -> Index {
        Index::of(&self.load_all())
    }
}

/// Every card downloaded, to look up by id, printing and name.
#[derive(Clone, Debug, Default)]
pub struct Index {
    cards: Vec<Card>,
    by_id: HashMap<String, usize>,
    by_printing: HashMap<(String, String), usize>,
    by_name: HashMap<String, Vec<usize>>,
    /// Each cube: its key, name and list.
    cubes: Vec<(String, String, Vec<Line>)>,
}

/// Whether `a` should come before `b` as the printing to take when a list names only the card:
/// a card before a token, a set release before a promo, a regular frame before another, then the
/// newest.
fn better(a: &Card, b: &Card) -> std::cmp::Ordering {
    (a.token, a.promo, a.special_frame).cmp(&(b.token, b.promo, b.special_frame)).then_with(|| b.released.cmp(&a.released))
}

impl Index {
    pub fn of(downloads: &[Download]) -> Index {
        let mut index = Index::default();
        for d in downloads {
            for c in &d.cards {
                if index.by_id.contains_key(&c.id.to_ascii_lowercase()) {
                    continue;
                }
                let i = index.cards.len();
                index.by_id.insert(c.id.to_ascii_lowercase(), i);
                index.by_printing.insert((c.set.to_ascii_lowercase(), c.number.to_ascii_lowercase()), i);
                let mut names = vec![scryfall::name_key(&c.name), c.name.to_lowercase()];
                names.extend(c.faces.iter().map(|f| f.name.to_lowercase()));
                names.sort();
                names.dedup();
                for n in names {
                    index.by_name.entry(n).or_default().push(i);
                }
                index.cards.push(c.clone());
            }
            if d.of == Of::Cube {
                index.cubes.push((d.key.clone(), d.name.clone(), d.list.clone()));
            }
        }
        index
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// How many cards there are, tokens left out.
    pub fn len(&self) -> usize {
        self.cards.iter().filter(|c| !c.token).count()
    }

    fn get(&self, i: usize) -> Option<&Card> {
        self.cards.get(i)
    }

    /// Every printing of the card `name` names, newest first.
    fn printings_of(&self, name: &str) -> Vec<&Card> {
        let key = name.trim().to_lowercase();
        let mut found: Vec<&Card> = [scryfall::name_key(name), key]
            .iter()
            .filter_map(|k| self.by_name.get(k))
            .flatten()
            .filter_map(|&i| self.get(i))
            .filter(|c| c.named(name))
            .collect();
        found.sort_by(|a, b| b.released.cmp(&a.released).then_with(|| a.set.cmp(&b.set)).then_with(|| a.number.cmp(&b.number)));
        found.dedup_by(|a, b| a.id == b.id);
        found
    }

    /// The card a deck line names: the printing it names, or failing that the one to take of
    /// the card (see [`better`]), in its set when it names one.
    fn find(&self, line: &DeckLine) -> Option<&Card> {
        if let Some(c) = line.id.as_ref().and_then(|id| self.by_id.get(&id.to_ascii_lowercase())).and_then(|&i| self.get(i)) {
            return Some(c);
        }
        if let (Some(set), Some(number)) = (&line.set, &line.number)
            && let Some(c) = self.by_printing.get(&(set.to_ascii_lowercase(), number.to_ascii_lowercase())).and_then(|&i| self.get(i))
        {
            return Some(c);
        }
        let mut named = self.printings_of(&line.name);
        named.sort_by(|a, b| better(a, b));
        if let Some(set) = &line.set
            && let Some(c) = named.iter().find(|c| c.set.eq_ignore_ascii_case(set))
        {
            return Some(c);
        }
        named.first().copied()
    }

    /// Deck lines looked up, as [`Client::resolve`] does: what was found, by line, and the
    /// lines that weren't.
    pub fn resolve(&self, lines: &[DeckLine]) -> (Vec<Found>, Vec<usize>) {
        let (mut found, mut missing) = (Vec::new(), Vec::new());
        for (i, line) in lines.iter().enumerate() {
            match self.find(line) {
                Some(c) => found.push(Found { line: i, faces: c.faces() }),
                None => missing.push(i),
            }
        }
        (found, missing)
    }

    /// The printing `choice` prefers of each card named, by front name in lower case, as
    /// [`Client::preferred`] gives them.
    pub fn preferred(&self, names: &[String], choice: PrintingChoice) -> HashMap<String, Vec<Face>> {
        let mut out = HashMap::new();
        for name in names {
            let mut all: Vec<&Card> = self.printings_of(name).into_iter().filter(|c| !c.token).collect();
            if choice.prefer != Prefer::Scryfall {
                all.retain(|c| !c.promo);
            }
            if choice.regular_frame {
                all.retain(|c| !c.special_frame);
            }
            let pick = match choice.prefer {
                Prefer::Scryfall => all.into_iter().min_by(|a, b| better(a, b)),
                Prefer::Oldest => all.into_iter().filter(|c| !c.released.is_empty()).min_by(|a, b| a.released.cmp(&b.released)),
                Prefer::Newest => all.into_iter().max_by(|a, b| a.released.cmp(&b.released)),
            };
            if let Some(c) = pick {
                out.insert(scryfall::name_key(&c.name), c.faces());
            }
        }
        out
    }

    /// The tokens and the like these printings (set, collector number) make, among those
    /// downloaded: one of each, as [`Client::tokens_for`] gives them.
    pub fn tokens_for(&self, printings: &[(String, String)]) -> Vec<Vec<Face>> {
        let mut seen: Vec<String> = Vec::new();
        let mut out = Vec::new();
        for (set, number) in printings {
            let Some(card) = self.by_printing.get(&(set.to_ascii_lowercase(), number.to_ascii_lowercase())).and_then(|&i| self.get(i)) else {
                continue;
            };
            for id in &card.parts {
                let Some(token) = self.by_id.get(&id.to_ascii_lowercase()).and_then(|&i| self.get(i)) else { continue };
                let key = if token.oracle_id.is_empty() { format!("{}|{}", token.name, token.type_line) } else { token.oracle_id.clone() };
                if !seen.contains(&key) {
                    seen.push(key);
                    out.push(token.faces());
                }
            }
        }
        out
    }

    /// The cards a search finds, by name, set and type (see [`Query`]): one printing of each
    /// card, or every printing with `all_prints`, by name.
    pub fn search(&self, query: &str, all_prints: bool) -> SearchPage {
        let q = Query::parse(query);
        let mut hits: Vec<&Card> = self.cards.iter().filter(|c| q.matches(c)).collect();
        if !all_prints {
            let mut best: HashMap<String, &Card> = HashMap::new();
            for c in hits {
                let slot = best.entry(c.card_key()).or_insert(c);
                if better(c, slot).is_lt() {
                    *slot = c;
                }
            }
            hits = best.into_values().collect();
        }
        hits.sort_by(|a, b| {
            a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| b.released.cmp(&a.released)).then_with(|| a.set.cmp(&b.set))
        });
        let mut warnings = Vec::new();
        if !q.ignored.is_empty() {
            warnings.push(format!("Without the internet, only names, sets (e:) and types (t:) are searched. Left out: {}.", q.ignored.join(" ")));
        }
        let cards: Vec<SearchCard> = hits.iter().map(|c| c.search_card()).collect();
        SearchPage { total: cards.len(), cards, next: None, warnings, offline: true }
    }

    /// Every printing of a card downloaded, newest first, as [`Client::printings`] gives them.
    pub fn printings(&self, name: &str) -> Result<SearchPage, ScryfallError> {
        let cards: Vec<SearchCard> = self.printings_of(name).iter().map(|c| c.search_card()).collect();
        if cards.is_empty() {
            return Err(ScryfallError(format!(
                "{} isn\u{2019}t among the cards downloaded for offline use, and Scryfall can\u{2019}t be reached.",
                name.trim()
            )));
        }
        Ok(SearchPage { total: cards.len(), cards, next: None, warnings: Vec::new(), offline: true })
    }

    /// A cube downloaded before, by its id on Cube Cobra.
    pub fn cube(&self, id: &str) -> Option<Imported> {
        let (_, name, list) = self.cubes.iter().find(|(key, _, _)| key.eq_ignore_ascii_case(id))?;
        Some(Imported { title: Some(name.clone()).filter(|n| !n.is_empty()), cards: list.iter().map(DeckLine::from).collect() })
    }
}

/// What a search asks for, read from Scryfall's syntax as far as names, sets and types go.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    terms: Vec<Term>,
    /// What's left out: anything else Scryfall would understand.
    pub ignored: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Term {
    not: bool,
    what: What,
    text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    /// Part of the name.
    Name,
    /// The whole name: `!"Lightning Bolt"`.
    Exact,
    /// `e:mh3`, `set:"modern horizons"`: the set's code, or part of its name.
    Set,
    /// `t:goblin`: part of the type line.
    Type,
}

/// The words of a search, a quoted phrase being one word.
fn words(query: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    for c in query.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                word.push(c);
            }
            c if c.is_whitespace() && !quoted => {
                if !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
            }
            c => word.push(c),
        }
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

impl Query {
    pub fn parse(query: &str) -> Query {
        let mut q = Query::default();
        for word in words(query) {
            let bare = word.trim_matches(|c| c == '(' || c == ')');
            if bare.is_empty() || bare.eq_ignore_ascii_case("and") {
                continue;
            }
            let (not, rest) = match bare.strip_prefix('-') {
                Some(r) if !r.is_empty() => (true, r),
                _ => (false, bare),
            };
            let unquote = |s: &str| s.trim_matches('"').trim().to_lowercase();
            let term = if let Some(name) = rest.strip_prefix('!') {
                Some((What::Exact, unquote(name)))
            } else if let Some((key, value)) = rest.split_once(':').filter(|(k, _)| !k.contains('"')) {
                match key.to_ascii_lowercase().as_str() {
                    "e" | "s" | "set" | "edition" => Some((What::Set, unquote(value))),
                    "t" | "type" => Some((What::Type, unquote(value))),
                    "n" | "name" => Some((What::Name, unquote(value))),
                    _ => None,
                }
            } else if rest.eq_ignore_ascii_case("or") || (!rest.starts_with('"') && rest.contains(['<', '>', '='])) {
                None
            } else {
                Some((What::Name, unquote(rest)))
            };
            match term {
                Some((what, text)) if !text.is_empty() => q.terms.push(Term { not, what, text }),
                Some(_) => {}
                None => q.ignored.push(word.clone()),
            }
        }
        q
    }

    /// Whether it asks for a type or a set, so tokens can be among what it finds.
    fn wants_tokens(&self) -> bool {
        self.terms.iter().any(|t| !t.not && matches!(t.what, What::Set | What::Type))
    }

    fn matches(&self, c: &Card) -> bool {
        if self.terms.is_empty() || (c.token && !self.wants_tokens()) {
            return false;
        }
        self.terms.iter().all(|t| {
            let hit = match t.what {
                What::Name => c.name.to_lowercase().contains(&t.text),
                What::Exact => scryfall::name_key(&c.name) == scryfall::name_key(&t.text) || c.name.to_lowercase() == t.text,
                What::Set => c.set.eq_ignore_ascii_case(&t.text) || (t.text.len() > 3 && c.set_name.to_lowercase().contains(&t.text)),
                What::Type => c.type_line.to_lowercase().contains(&t.text),
            };
            hit != t.not
        })
    }
}

/// A set on Scryfall, to choose one to download.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetInfo {
    pub code: String,
    pub name: String,
    /// "2024-06-14".
    pub released: String,
    pub cards: usize,
}

impl SetInfo {
    /// "MH3".
    pub fn code_upper(&self) -> String {
        self.code.to_ascii_uppercase()
    }

    /// Whether `filter` finds it: each word in its name or its code.
    pub fn matches(&self, filter: &str) -> bool {
        let (name, code) = (self.name.to_lowercase(), self.code.to_lowercase());
        filter.to_lowercase().split_whitespace().all(|w| name.contains(w) || code == w || code.starts_with(w))
    }
}

/// Scryfall's list of sets: the paper ones with cards, newest first. Tokens come with their
/// cards' sets, and sets only online have nothing to print.
pub fn parse_sets(v: &Value) -> Vec<SetInfo> {
    let mut sets: Vec<SetInfo> = v
        .get("data")
        .and_then(Value::as_array)
        .map(|d| {
            d.iter()
                .filter(|s| !flag(s, "digital") && text(s, "set_type") != "token")
                .map(|s| SetInfo {
                    code: text(s, "code"),
                    name: text(s, "name"),
                    released: text(s, "released_at"),
                    cards: s.get("card_count").and_then(Value::as_u64).map_or(0, |n| usize::try_from(n).unwrap_or(0)),
                })
                .filter(|s| s.cards > 0 && scryfall::is_set_code(&s.code))
                .collect()
        })
        .unwrap_or_default();
    sets.sort_by(|a, b| b.released.cmp(&a.released).then_with(|| a.name.cmp(&b.name)));
    sets
}

/// How long the list of sets is kept before it's asked for again.
const SETS_KEPT: Duration = Duration::from_secs(24 * 60 * 60);

/// Scryfall's list of sets, kept a day in `cache` (as `sets.json`), and the one kept used when
/// Scryfall can't be reached.
pub fn set_list<H: Http>(client: &mut Client<H>) -> Result<Vec<SetInfo>, String> {
    let kept = client.cache_dir().map(|d| d.join("sets.json"));
    let read = |p: &Path| std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).map(|v| parse_sets(&v));
    let fresh = kept.as_deref().and_then(|p| std::fs::metadata(p).ok()).and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok());
    if let (Some(p), Some(age)) = (&kept, fresh)
        && age < SETS_KEPT
        && let Some(sets) = read(p).filter(|s| !s.is_empty())
    {
        return Ok(sets);
    }
    let url = format!("{}/sets", client.api());
    match client.get_raw(&url, &[]) {
        Ok((200, body)) => {
            let v: Value = serde_json::from_slice(&body).map_err(|_| "Scryfall sent a list of sets that couldn\u{2019}t be read.".to_owned())?;
            if let Some(p) = &kept {
                let _ = scryfall::write_atomic(p, &body);
            }
            Ok(parse_sets(&v))
        }
        Ok((status, _)) => kept.as_deref().and_then(read).ok_or_else(|| format!("Scryfall answered {status} when asked for its sets.")),
        Err(e) => kept.as_deref().and_then(read).ok_or_else(|| e.to_string()),
    }
}

/// About how big a card's image is, by when its printing came out.
pub fn image_bytes(released: Option<&str>) -> u64 {
    match released {
        Some(r) if r >= SMALLER_IMAGES_FROM => NEWER_IMAGE_BYTES,
        Some(r) if !r.is_empty() => OLDER_IMAGE_BYTES,
        _ => ANY_IMAGE_BYTES,
    }
}

/// About how much a download takes, worked out before it starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Estimate {
    pub cards: usize,
    /// Images to download: those already on the computer aren't.
    pub images: usize,
    pub bytes: u64,
}

impl Estimate {
    /// A set's cards: one image each (double-faced cards have two, but few sets have many).
    pub fn set(set: &SetInfo) -> Estimate {
        let n = set.cards;
        Estimate { cards: n, images: n, bytes: n as u64 * (image_bytes(Some(&set.released)) + CARD_DATA_BYTES) }
    }

    /// A list's cards, each by the set it names when `released` knows when that came out.
    pub fn lines(lines: &[DeckLine], released: &dyn Fn(&str) -> Option<String>) -> Estimate {
        let mut seen = HashSet::new();
        let mut e = Estimate::default();
        for l in lines {
            let key = l.id.clone().unwrap_or_else(|| format!("{}|{:?}|{:?}", scryfall::name_key(&l.name), l.set, l.number));
            if seen.insert(key) {
                e.cards += 1;
                e.images += 1;
                e.bytes += image_bytes(l.set.as_deref().and_then(released).as_deref()) + CARD_DATA_BYTES;
            }
        }
        e
    }

    /// A project's cards from Scryfall: each face counts, unless its image is already in the
    /// cache or downloaded (`have`).
    pub fn project(cards: &[crate::project::CardEntry], released: &dyn Fn(&str) -> Option<String>, have: &dyn Fn(&Path) -> bool) -> Estimate {
        let mut seen = HashSet::new();
        let mut e = Estimate::default();
        for c in cards.iter().filter(|c| c.playtest.is_none()) {
            let (Some(set), Some(number)) = (&c.set, &c.number) else { continue };
            if !seen.insert((set.to_ascii_lowercase(), number.clone(), c.name.to_lowercase())) {
                continue;
            }
            e.cards += 1;
            e.bytes += CARD_DATA_BYTES;
            if !have(&c.image) {
                e.images += 1;
                e.bytes += image_bytes(released(set).as_deref());
            }
        }
        e
    }
}

/// "412 MB", "1.3 GB", "640 KB".
pub fn size_text(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e9 {
        format!("{:.1} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.0} MB", b / 1e6)
    } else {
        format!("{:.0} KB", (b / 1e3).max(1.0))
    }
}

/// What to download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Want {
    /// A set, by its code: every printing in it.
    Set { code: String, name: String },
    /// A Cube Cobra cube, by its id, and its list if it's been read already.
    Cube { id: String, name: Option<String>, lines: Option<Vec<DeckLine>> },
    /// A project's cards: their printings (set, collector number).
    Project { name: String, printings: Vec<(String, String)> },
}

impl Want {
    /// The same download again, to bring it up to date.
    pub fn again(d: &Download) -> Want {
        match d.of {
            Of::Set => Want::Set { code: d.key.clone(), name: d.name.clone() },
            Of::Cube => Want::Cube { id: d.key.clone(), name: Some(d.name.clone()), lines: None },
            Of::Project => Want::Project {
                name: d.key.clone(),
                printings: d.cards.iter().filter(|c| !c.token).map(|c| (c.set.clone(), c.number.clone())).collect(),
            },
        }
    }
}

/// What a download came to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub of: Of,
    pub name: String,
    pub cards: usize,
    pub tokens: usize,
    /// Images downloaded now, and their size.
    pub downloaded: usize,
    pub bytes: u64,
    /// Images that were on the computer already.
    pub had: usize,
    /// Images that couldn't be downloaded.
    pub failed: usize,
    /// Cards in a cube's list Scryfall didn't know.
    pub missing: Vec<String>,
    /// It was stopped part way, or the connection went.
    pub stopped: bool,
    /// Everything it takes now.
    pub total_bytes: u64,
}

impl Summary {
    /// What to tell you.
    pub fn message(&self) -> String {
        let tokens = match self.tokens {
            0 => String::new(),
            1 => " and 1 token".to_owned(),
            n => format!(" and {n} tokens"),
        };
        let cards = if self.cards == 1 { "1 card".to_owned() } else { format!("{} cards", self.cards) };
        let mut out = if self.stopped {
            format!("Stopped downloading {}: {} of its images came. Update it to download the rest.", self.name, self.had + self.downloaded)
        } else {
            format!("Downloaded {} for offline use: {cards}{tokens}, {}.", self.name, size_text(self.total_bytes))
        };
        if self.failed > 0 {
            let what = if self.failed == 1 { "1 image".to_owned() } else { format!("{} images", self.failed) };
            out.push_str(&format!(" {what} couldn\u{2019}t be downloaded; update it to try again."));
        }
        if !self.missing.is_empty() {
            let names = self.missing.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
            let more = if self.missing.len() > 5 { format!(" and {} more", self.missing.len() - 5) } else { String::new() };
            out.push_str(&format!(" Not found on Scryfall: {names}{more}."));
        }
        out
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Download what `want` asks for into `store`: each card's data, in pages and batches as
/// Scryfall asks, and then its images, a few at a time. The download is saved before its
/// images come, so one stopped part way (by `cancelled`, a lost connection or the computer
/// stopping) is listed, to update later. `progress` gets a line and how far along (0 to 1).
pub fn download<H: Http + Sync>(
    want: &Want,
    tokens: bool,
    client: &mut Client<H>,
    store: &Store,
    progress: &mut dyn FnMut(String, Option<f32>),
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Summary, String> {
    let stopped = || "Stopped downloading.".to_owned();
    let (of, key, mut name, mut list) = match want {
        Want::Set { code, name } => (Of::Set, code.to_ascii_lowercase(), name.clone(), Vec::new()),
        Want::Cube { id, name, lines } => (Of::Cube, id.clone(), name.clone().unwrap_or_default(), lines.clone().unwrap_or_default()),
        Want::Project { name, .. } => (Of::Project, name.clone(), name.clone(), Vec::new()),
    };
    let mut missing = Vec::new();
    // The cards' data.
    let json: Vec<Value> = match want {
        Want::Set { code, .. } => {
            progress(format!("Looking up the cards in {name}"), None);
            let query = format!("e:{}", code.to_ascii_lowercase());
            client
                .search_all(&query, "prints", &mut |n, total| progress(format!("Looking up the cards in {name} ({n} of {total})"), None))
                .map_err(|e| e.0)?
        }
        Want::Cube { id, .. } => {
            if list.is_empty() {
                progress("Reading the cube from Cube Cobra".into(), None);
                let got = crate::import::fetch(&crate::import::Link::CubeCobra(id.clone()), client, &mut |s| progress(s, None)).map_err(|e| e.0)?;
                if name.is_empty() {
                    name = got.title.clone().unwrap_or_default();
                }
                list = got.cards;
            }
            if cancelled() {
                return Err(stopped());
            }
            let (found, lost) = client
                .lookup(&list, &mut |n, total| progress(format!("Looking up the cube\u{2019}s cards ({n} of {total})"), None))
                .map_err(|e| e.0)?;
            missing = lost.iter().filter_map(|&i| list.get(i)).map(|l| l.name.clone()).collect();
            found.into_iter().map(|(_, v)| v).collect()
        }
        Want::Project { printings, .. } => {
            progress(format!("Looking up the cards in {name}"), None);
            client.cards_at(printings).map_err(|e| e.0)?
        }
    };
    if name.is_empty() {
        name = if of == Of::Cube { format!("Cube {key}") } else { key.to_ascii_uppercase() };
    }
    let mut cards: Vec<Card> = Vec::new();
    for c in json.iter().filter_map(Card::from_json) {
        if !cards.iter().any(|k| k.id == c.id) {
            cards.push(c);
        }
    }
    if cards.is_empty() {
        return Err(format!("Scryfall has no cards to print in {name}."));
    }
    if cancelled() {
        return Err(stopped());
    }
    // The tokens and the like they make.
    if tokens {
        let mut ids: Vec<String> = cards.iter().flat_map(|c| c.parts.iter().cloned()).collect();
        ids.sort();
        ids.dedup();
        ids.retain(|id| !cards.iter().any(|c| c.id.eq_ignore_ascii_case(id)));
        if !ids.is_empty() {
            progress(format!("Looking up the tokens {name} makes"), None);
            let found = client.cards_by_id(&ids).map_err(|e| e.0)?;
            for mut c in found.iter().filter_map(Card::from_json) {
                c.token = true;
                cards.push(c);
            }
        }
    }
    let mut d = Download {
        of,
        key: key.clone(),
        name: name.clone(),
        at: now(),
        complete: false,
        tokens,
        list: if of == Of::Cube { list.iter().map(Line::from).collect() } else { Vec::new() },
        cards,
        unknown: Unknown::default(),
    };
    // A download of the same thing before keeps its unknown fields.
    if let Ok(old) = store.load(&d.file_name()) {
        d.unknown = old.unknown;
    }
    store.save(&d)?;
    // The images: those on the computer already are linked or copied, the rest downloaded.
    let mut faces: Vec<Face> = d.cards.iter().flat_map(Card::faces).collect();
    faces.sort_by_key(Face::cache_name);
    faces.dedup_by_key(|f| f.cache_name());
    let mut had = 0;
    let mut wanted: Vec<(String, PathBuf)> = Vec::new();
    for f in &faces {
        let to = store.image_path(f);
        if to.is_file() {
            had += 1;
            continue;
        }
        let cached = client.cache_dir().map(|c| c.join(f.cache_name())).filter(|p| p.is_file());
        if let Some(from) = cached
            && link_or_copy(&from, &to).is_ok()
        {
            had += 1;
            continue;
        }
        wanted.push((f.image_url.clone(), to));
    }
    let got = fetch_images(client.http(), &wanted, had, faces.len(), progress, cancelled);
    // The standard card back, for printing the backs with no internet.
    let back = store.images().join(scryfall::CARD_BACK_FILE);
    if !back.is_file()
        && !got.stopped
        && let Ok(p) = client.card_back()
    {
        let _ = link_or_copy(&p, &back);
    }
    d.complete = !got.stopped && got.failed == 0;
    store.save(&d)?;
    let tokens = d.token_count();
    let size = d.image_names().iter().map(|n| file_size(&store.images().join(n))).sum::<u64>() + file_size(&store.downloads().join(d.file_name()));
    Ok(Summary {
        of,
        name,
        cards: d.cards.len() - tokens,
        tokens,
        downloaded: got.done,
        bytes: got.bytes,
        had,
        failed: got.failed,
        missing,
        stopped: got.stopped,
        total_bytes: size,
    })
}

/// What fetching images came to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fetched {
    pub done: usize,
    pub bytes: u64,
    pub failed: usize,
    /// Stopped by `cancelled`, or because the connection went.
    pub stopped: bool,
}

/// Download each (url, path), [`IMAGES_AT_ONCE`] at a time, telling `progress` how many of
/// `total` are there (`had` were before), until they're all done, `cancelled` says stop or the
/// connection goes.
pub fn fetch_images<H: Http + Sync>(
    http: &H,
    wanted: &[(String, PathBuf)],
    had: usize,
    total: usize,
    progress: &mut dyn FnMut(String, Option<f32>),
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Fetched {
    let next = AtomicUsize::new(0);
    let (done, failed, bytes) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicU64::new(0));
    let lost = AtomicBool::new(false);
    let working = AtomicUsize::new(IMAGES_AT_ONCE.min(wanted.len()));
    let report = |progress: &mut dyn FnMut(String, Option<f32>)| {
        let there = had + done.load(Ordering::Relaxed);
        let size = size_text(bytes.load(Ordering::Relaxed));
        progress(format!("Downloading images: {there} of {total} ({size})"), Some(there as f32 / total.max(1) as f32));
    };
    std::thread::scope(|s| {
        for _ in 0..IMAGES_AT_ONCE.min(wanted.len()) {
            s.spawn(|| {
                loop {
                    if cancelled() || lost.load(Ordering::Relaxed) {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((url, path)) = wanted.get(i) else { break };
                    match http.get_bytes(url) {
                        Ok(b) => match scryfall::write_atomic(path, &b) {
                            Ok(()) => {
                                done.fetch_add(1, Ordering::Relaxed);
                                bytes.fetch_add(b.len() as u64, Ordering::Relaxed);
                            }
                            Err(_) => {
                                failed.fetch_add(1, Ordering::Relaxed);
                            }
                        },
                        Err(e) => {
                            if e.is_unreachable() {
                                lost.store(true, Ordering::Relaxed);
                            }
                            failed.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
                working.fetch_sub(1, Ordering::Relaxed);
            });
        }
        while working.load(Ordering::Relaxed) > 0 {
            report(progress);
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    report(progress);
    let stopped = cancelled() || lost.load(Ordering::Relaxed);
    Fetched { done: done.load(Ordering::Relaxed), bytes: bytes.load(Ordering::Relaxed), failed: failed.load(Ordering::Relaxed), stopped }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scryfall::Raw;
    use serde_json::json;
    use std::time::Instant;

    /// A new empty folder for one test.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("magiccraft-offline-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn card(set: &str, number: &str, name: &str, released: &str) -> Value {
        json!({
            "id": format!("{set}-{number}"), "oracle_id": format!("oracle-{}", name.to_lowercase()), "name": name,
            "set": set, "set_name": format!("Set {}", set.to_uppercase()), "collector_number": number,
            "released_at": released, "type_line": "Creature \u{2014} Goblin", "layout": "normal", "set_type": "expansion",
            "image_uris": { "png": format!("https://img/{set}/{number}.png") }
        })
    }

    fn unreachable() -> ScryfallError {
        ScryfallError("Couldn't reach Scryfall: io: no network. Check the internet connection.".into())
    }

    /// Scryfall, Cube Cobra and the image servers, as far as these tests go: two cards to a
    /// search page, and every request noted with when it came.
    struct Fake {
        cards: Vec<Value>,
        cube: Vec<Value>,
        down: AtomicBool,
        asked: std::sync::Mutex<Vec<(String, Instant)>>,
        posted: std::sync::Mutex<Vec<usize>>,
        images: std::sync::Arc<AtomicUsize>,
        at_once: AtomicUsize,
        most_at_once: AtomicUsize,
    }

    impl Fake {
        fn new(cards: Vec<Value>) -> Self {
            Fake {
                cards,
                cube: Vec::new(),
                down: AtomicBool::new(false),
                asked: std::sync::Mutex::new(Vec::new()),
                posted: std::sync::Mutex::new(Vec::new()),
                images: std::sync::Arc::new(AtomicUsize::new(0)),
                at_once: AtomicUsize::new(0),
                most_at_once: AtomicUsize::new(0),
            }
        }

        fn note(&self, what: String) -> Result<(), ScryfallError> {
            self.asked.lock().unwrap().push((what, Instant::now()));
            if self.down.load(Ordering::Relaxed) { Err(unreachable()) } else { Ok(()) }
        }

        fn asked(&self) -> Vec<String> {
            self.asked.lock().unwrap().iter().map(|(a, _)| a.clone()).collect()
        }

        fn find(&self, id: &Value) -> Option<Value> {
            let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_lowercase);
            self.cards
                .iter()
                .find(|c| match (s(id, "id"), s(id, "set"), s(id, "collector_number"), s(id, "name")) {
                    (Some(i), ..) => s(c, "id") == Some(i),
                    (None, Some(set), Some(n), _) => s(c, "set") == Some(set) && s(c, "collector_number") == Some(n),
                    (None, set, None, Some(name)) => s(c, "name") == Some(name) && set.is_none_or(|x| s(c, "set") == Some(x)),
                    _ => false,
                })
                .cloned()
        }

        fn page(&self, set: &str, page: usize) -> Value {
            let all: Vec<&Value> = self.cards.iter().filter(|c| c["set"] == json!(set)).collect();
            let data: Vec<&Value> = all.iter().skip((page - 1) * 2).take(2).copied().collect();
            let more = all.len() > page * 2;
            json!({ "total_cards": all.len(), "has_more": more, "next_page": format!("https://api/cards/search?page={}&set={set}", page + 1), "data": data })
        }
    }

    impl Http for Fake {
        fn post_json(&self, url: &str, body: &Value) -> Result<Value, ScryfallError> {
            self.note(format!("POST {url}"))?;
            let ids = body["identifiers"].as_array().cloned().unwrap_or_default();
            assert!(ids.len() <= 75, "Scryfall takes 75 at most");
            self.posted.lock().unwrap().push(ids.len());
            Ok(json!({ "data": ids.iter().filter_map(|i| self.find(i)).collect::<Vec<_>>() }))
        }

        fn get_json(&self, url: &str, _query: &[(&str, &str)]) -> Result<Option<Value>, ScryfallError> {
            self.note(format!("GET {url}"))?;
            Ok(None)
        }

        fn get_bytes(&self, url: &str) -> Result<Vec<u8>, ScryfallError> {
            if self.down.load(Ordering::Relaxed) {
                return Err(unreachable());
            }
            let now = self.at_once.fetch_add(1, Ordering::SeqCst) + 1;
            self.most_at_once.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(15));
            self.at_once.fetch_sub(1, Ordering::SeqCst);
            self.images.fetch_add(1, Ordering::SeqCst);
            if url.contains("broken") {
                return Err(ScryfallError("Image not found".into()));
            }
            Ok(format!("png of {url}").into_bytes())
        }

        fn send(&self, req: &Raw) -> Result<(u16, Vec<u8>), ScryfallError> {
            let q = req.query.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&");
            self.note(format!("GET {}?{q}", req.url))?;
            let body = if req.url.starts_with("https://api/cards/search") {
                match req.query.iter().find(|(k, _)| *k == "q") {
                    Some((_, q)) => self.page(q.trim_start_matches("e:"), 1),
                    None => {
                        let (_, rest) = req.url.split_once("page=").unwrap();
                        let (n, set) = rest.split_once("&set=").unwrap();
                        self.page(set, n.parse().unwrap())
                    }
                }
            } else if req.url.ends_with("/sets") {
                json!({ "data": [
                    { "code": "tst", "name": "Test Set", "released_at": "2024-06-14", "card_count": 5, "set_type": "expansion" },
                    { "code": "old", "name": "Old Set", "released_at": "1999-01-01", "card_count": 3, "set_type": "expansion" },
                    { "code": "ttst", "name": "Test Set Tokens", "released_at": "2024-06-14", "card_count": 1, "set_type": "token" },
                    { "code": "ytst", "name": "Online Only", "released_at": "2024-06-14", "card_count": 9, "digital": true }
                ] })
            } else if req.url.contains("cubecobra.com") {
                json!({ "name": "Goblin Cube", "cards": { "mainboard": self.cube } })
            } else {
                return Ok((404, b"{}".to_vec()));
            };
            Ok((200, serde_json::to_vec(&body).unwrap()))
        }
    }

    /// A set of five cards, one of them double-faced and one making a token.
    fn test_set() -> Vec<Value> {
        let mut cards: Vec<Value> = (1..=4).map(|i| card("tst", &i.to_string(), &format!("Goblin {i}"), "2024-06-14")).collect();
        cards[1]["all_parts"] = json!([{ "component": "token", "id": "ttst-1", "type_line": "Token Creature \u{2014} Goblin" }]);
        let mut dfc = card("tst", "5", "Delver of Secrets // Insectile Aberration", "2024-06-14");
        dfc.as_object_mut().unwrap().remove("image_uris");
        dfc["card_faces"] = json!([
            { "name": "Delver of Secrets", "image_uris": { "png": "https://img/tst/5a.png" } },
            { "name": "Insectile Aberration", "image_uris": { "png": "https://img/tst/5b.png" } }
        ]);
        cards.push(dfc);
        let mut token = card("ttst", "1", "Goblin", "2024-06-14");
        token["layout"] = json!("token");
        token["type_line"] = json!("Token Creature \u{2014} Goblin");
        cards.push(token);
        cards
    }

    fn client(fake: Fake, dir: &Path) -> Client<Fake> {
        Client::with_http(fake, "https://api", Some(dir.join("cache"))).with_offline(Some(Store::at(dir.join("offline"))))
    }

    fn set_want() -> Want {
        Want::Set { code: "TST".into(), name: "Test Set".into() }
    }

    #[test]
    fn a_set_comes_a_page_at_a_time_with_its_tokens_and_images() {
        let dir = scratch("set");
        let mut c = client(Fake::new(test_set()), &dir);
        let store = Store::at(dir.join("offline"));
        let mut lines = Vec::new();
        let summary = download(&set_want(), true, &mut c, &store, &mut |l, _| lines.push(l), &|| false).unwrap();
        assert_eq!((summary.cards, summary.tokens, summary.downloaded, summary.had, summary.failed), (5, 1, 7, 0, 0));
        assert!(!summary.stopped);
        assert_eq!(summary.message(), format!("Downloaded Test Set for offline use: 5 cards and 1 token, {}.", size_text(summary.total_bytes)));
        // Three pages of the search, each the one before pointed to, then the token in one batch.
        let api: Vec<String> = c.http_ref().asked().into_iter().filter(|a| a.contains("https://api/")).collect();
        assert_eq!(
            api,
            vec![
                "GET https://api/cards/search?q=e:tst&unique=prints&order=set",
                "GET https://api/cards/search?page=2&set=tst?",
                "GET https://api/cards/search?page=3&set=tst?",
                "POST https://api/cards/collection",
            ]
        );
        // Spaced out as Scryfall asks: no more than ten a second.
        let times: Vec<Instant> = c.http_ref().asked.lock().unwrap().iter().map(|(_, t)| *t).collect();
        for pair in times.windows(2) {
            assert!(pair[1] - pair[0] >= Duration::from_millis(95), "{:?}", pair[1] - pair[0]);
        }
        // Seven images and the card back, a few at once but never more than four.
        assert_eq!(c.http_ref().images.load(Ordering::SeqCst), 8);
        let most = c.http_ref().most_at_once.load(Ordering::SeqCst);
        assert!((2..=IMAGES_AT_ONCE).contains(&most), "{most} at once");
        assert!(lines.iter().any(|l| l == "Downloading images: 7 of 7 (0 KB)" || l.starts_with("Downloading images: 7 of 7")), "{lines:?}");
        // Saved, and listed.
        let listed = store.list();
        assert_eq!(listed.len(), 1);
        let l = &listed[0];
        assert_eq!((l.file.as_str(), l.of, l.name.as_str(), l.cards, l.tokens, l.images, l.faces), ("set-tst.json", Of::Set, "Test Set", 5, 1, 7, 7));
        assert!(l.complete && l.problem.is_none() && l.bytes > 0);
        assert!(store.images().join(scryfall::CARD_BACK_FILE).is_file());
        let d = store.load("set-tst.json").unwrap();
        assert!(d.tokens && d.complete);
        assert_eq!(d.cards.iter().find(|c| c.id == "tst-2").unwrap().parts, vec!["ttst-1".to_owned()]);
        assert!(d.cards.iter().find(|c| c.id == "ttst-1").unwrap().token);
        // Again: nothing to download, as every image is there.
        let again = download(&Want::again(&d), true, &mut c, &store, &mut |_, _| {}, &|| false).unwrap();
        assert_eq!((again.downloaded, again.had), (0, 7));
        assert_eq!(store.list().len(), 1, "it takes the old one's place");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_cube_is_looked_up_in_batches_of_75() {
        let dir = scratch("cube");
        let cards: Vec<Value> = (0..160)
            .map(|i| {
                let mut c = card("cub", &i.to_string(), &format!("Card {i}"), "2010-01-01");
                c["id"] = json!(format!("00000000-0000-0000-0000-{i:012}"));
                c
            })
            .collect();
        let mut fake = Fake::new(cards.clone());
        fake.cube = cards.iter().map(|c| json!({ "cardID": c["id"], "details": { "name": c["name"] } })).collect();
        fake.cube.push(json!({ "cardID": "00000000-0000-0000-0000-999999999999", "details": { "name": "Unknown Card" } }));
        let mut c = client(fake, &dir);
        let store = Store::at(dir.join("offline"));
        let want = Want::Cube { id: "goblins".into(), name: None, lines: None };
        let summary = download(&want, false, &mut c, &store, &mut |_, _| {}, &|| false).unwrap();
        assert_eq!(*c.http_ref().posted.lock().unwrap(), vec![75, 75, 11], "batches of 75, not a request a card");
        assert_eq!((summary.name.as_str(), summary.cards, summary.downloaded), ("Goblin Cube", 160, 160));
        assert_eq!(summary.missing, vec!["Unknown Card".to_owned()]);
        assert!(summary.message().ends_with("Not found on Scryfall: Unknown Card."), "{}", summary.message());
        let d = store.load("cube-goblins.json").unwrap();
        assert_eq!((d.of, d.list.len(), d.cards.len()), (Of::Cube, 161, 160));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stopping_part_way_keeps_what_came_to_finish_later() {
        let dir = scratch("stop");
        let mut c = client(Fake::new(test_set()), &dir);
        let store = Store::at(dir.join("offline"));
        let images = |c: &Client<Fake>| c.http_ref().images.load(Ordering::SeqCst);
        // Stop once two images have come.
        let came = c.http_ref().images.clone();
        let stop = move || came.load(Ordering::SeqCst) >= 2;
        let summary = download(&set_want(), true, &mut c, &store, &mut |_, _| {}, &stop).unwrap();
        assert!(summary.stopped);
        let came = images(&c);
        assert!((2..2 + IMAGES_AT_ONCE).contains(&came), "{came}");
        assert!(summary.message().starts_with("Stopped downloading Test Set:"), "{}", summary.message());
        let l = &store.list()[0];
        assert!(!l.complete && l.images < l.faces, "{l:?}");
        assert!(!store.images().join(scryfall::CARD_BACK_FILE).exists(), "nothing more once stopped");
        // Stopped before the images: nothing kept but what came.
        let early = download(&set_want(), true, &mut c, &store, &mut |_, _| {}, &|| true);
        assert_eq!(early.unwrap_err(), "Stopped downloading.");
        // Updated, it downloads only the rest.
        let before = images(&c);
        let d = store.load(&l.file).unwrap();
        let rest = download(&Want::again(&d), true, &mut c, &store, &mut |_, _| {}, &|| false).unwrap();
        assert_eq!(rest.had, l.images);
        assert_eq!(images(&c) - before, 7 - l.images + 1, "the rest, and the card back");
        assert!(store.list()[0].complete);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_lost_connection_stops_the_images_and_a_broken_one_is_counted() {
        let dir = scratch("lost");
        let mut cards = test_set();
        cards[0]["image_uris"]["png"] = json!("https://img/broken.png");
        let mut c = client(Fake::new(cards), &dir);
        let store = Store::at(dir.join("offline"));
        let s = download(&set_want(), false, &mut c, &store, &mut |_, _| {}, &|| false).unwrap();
        assert_eq!((s.failed, s.stopped, s.downloaded), (1, false, 5));
        assert!(s.message().contains("1 image couldn\u{2019}t be downloaded; update it to try again."));
        assert!(!store.list()[0].complete);
        // The connection goes before the images.
        let mut images = Vec::new();
        for i in 0..6 {
            images.push((format!("https://img/{i}.png"), store.images().join(format!("x-{i}-0.png"))));
        }
        c.http_ref().down.store(true, Ordering::Relaxed);
        let got = fetch_images(c.http_ref(), &images, 0, 6, &mut |_, _| {}, &|| false);
        assert!(got.stopped && got.done == 0 && got.failed <= IMAGES_AT_ONCE, "{got:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn removing_a_download_keeps_the_images_another_needs() {
        let dir = scratch("remove");
        let mut c = client(Fake::new(test_set()), &dir);
        let store = Store::at(dir.join("offline"));
        download(&set_want(), true, &mut c, &store, &mut |_, _| {}, &|| false).unwrap();
        let project = Want::Project { name: "Goblin Deck".into(), printings: vec![("tst".into(), "1".into()), ("tst".into(), "2".into())] };
        download(&project, false, &mut c, &store, &mut |_, _| {}, &|| false).unwrap();
        assert_eq!(c.http_ref().images.load(Ordering::SeqCst), 8, "the project's images were there already");
        let names: Vec<String> = store.list().iter().map(|l| l.file.clone()).collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&"project-goblin-deck.json".to_owned()));
        let image = |n: &str| store.images().join(format!("tst-{n}-0.png"));
        let total = store.total_bytes();
        let freed = store.remove("set-tst.json").unwrap();
        assert!(freed > 0 && store.total_bytes() == total - freed);
        assert!(image("1").is_file() && image("2").is_file(), "the project still needs these");
        assert!(!image("3").exists() && !store.images().join("ttst-1-0.png").exists());
        assert!(store.images().join(scryfall::CARD_BACK_FILE).is_file(), "kept while there's a download");
        assert_eq!(store.list().len(), 1);
        store.remove("project-goblin-deck.json").unwrap();
        assert!(store.list().is_empty());
        assert_eq!(std::fs::read_dir(store.images()).unwrap().count(), 0, "the last one takes everything");
        assert!(store.remove("../settings.json").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sizes_are_estimated_before_downloading() {
        let new = SetInfo { code: "blb".into(), name: "Bloomburrow".into(), released: "2024-08-02".into(), cards: 100 };
        let old = SetInfo { code: "m10".into(), name: "Magic 2010".into(), released: "2009-07-17".into(), cards: 100 };
        assert_eq!(Estimate::set(&new), Estimate { cards: 100, images: 100, bytes: 100 * (NEWER_IMAGE_BYTES + CARD_DATA_BYTES) });
        assert_eq!(Estimate::set(&old).bytes, 100 * (OLDER_IMAGE_BYTES + CARD_DATA_BYTES));
        assert_eq!(size_text(Estimate::set(&new).bytes), "55 MB");
        assert_eq!(size_text(Estimate::set(&old).bytes), "160 MB");
        assert_eq!((size_text(1_234_000_000), size_text(5_000), size_text(10)), ("1.2 GB".into(), "5 KB".into(), "1 KB".into()));
        // A list: by each card's set, when it says, and each card once.
        let released = |set: &str| (set == "blb").then(|| "2024-08-02".to_owned());
        let lines = crate::deck::parse("1 Mabel (BLB) 1\n1 Mabel (BLB) 1\n2 Opt\n1 Bolt (LEA) 161\n").cards;
        let e = Estimate::lines(&lines, &released);
        assert_eq!((e.cards, e.images), (3, 3));
        assert_eq!(e.bytes, NEWER_IMAGE_BYTES + ANY_IMAGE_BYTES * 2 + 3 * CARD_DATA_BYTES);
        // A project: only the images not on the computer yet.
        let dir = scratch("estimate");
        std::fs::write(dir.join("have.png"), b"x").unwrap();
        let entry = |name: &str, set: &str, image: &str| crate::project::CardEntry {
            name: name.into(),
            set: Some(set.into()),
            number: Some("1".into()),
            ..crate::project::CardEntry::from_image(&dir.join(image))
        };
        let cards = vec![
            entry("A", "blb", "have.png"),
            entry("B", "blb", "gone.png"),
            entry("B", "blb", "gone.png"),
            crate::project::CardEntry::from_image(&dir.join("mine.png")),
        ];
        let e = Estimate::project(&cards, &released, &|p: &Path| p.is_file());
        assert_eq!((e.cards, e.images, e.bytes), (2, 1, NEWER_IMAGE_BYTES + 2 * CARD_DATA_BYTES));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_list_of_sets_is_kept_a_day_and_used_offline() {
        let dir = scratch("sets");
        let mut c = client(Fake::new(Vec::new()), &dir);
        let sets = set_list(&mut c).unwrap();
        assert_eq!(sets.iter().map(|s| s.code.as_str()).collect::<Vec<_>>(), vec!["tst", "old"], "paper sets, newest first; no tokens");
        assert!(sets[0].matches("test") && sets[0].matches("TST") && sets[0].matches("t") && !sets[1].matches("test"));
        assert_eq!(set_list(&mut c).unwrap(), sets);
        assert_eq!(c.http_ref().asked().len(), 1, "kept for a day");
        c.http_ref().down.store(true, Ordering::Relaxed);
        let old = std::time::SystemTime::now() - Duration::from_secs(3 * 24 * 3600);
        std::fs::File::options().write(true).open(dir.join("cache").join("sets.json")).unwrap().set_modified(old).unwrap();
        assert_eq!(set_list(&mut c).unwrap(), sets, "an old list beats none");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A store with the test set downloaded, and a client that can't reach Scryfall.
    fn offline_client(name: &str) -> (PathBuf, Client<Fake>) {
        let dir = scratch(name);
        let mut fake = Fake::new(test_set());
        fake.cards.push(card("old", "7", "Goblin 1", "1999-01-01"));
        let mut old_promo = card("old", "8", "Goblin 1", "1998-01-01");
        old_promo["promo"] = json!(true);
        fake.cards.push(old_promo);
        fake.cube = vec![json!({ "details": { "name": "Goblin 3", "set": "tst", "collector_number": "3" } })];
        let mut c = client(fake, &dir);
        let store = Store::at(dir.join("offline"));
        download(&set_want(), true, &mut c, &store, &mut |_, _| {}, &|| false).unwrap();
        let old = Want::Project { name: "Old".into(), printings: vec![("old".into(), "7".into()), ("old".into(), "8".into())] };
        download(&old, false, &mut c, &store, &mut |_, _| {}, &|| false).unwrap();
        download(&Want::Cube { id: "goblins".into(), name: None, lines: None }, false, &mut c, &store, &mut |_, _| {}, &|| false).unwrap();
        // A fresh client, its cache emptied, with no internet.
        let _ = std::fs::remove_dir_all(dir.join("cache"));
        let fake = Fake::new(Vec::new());
        fake.down.store(true, Ordering::Relaxed);
        (dir.clone(), client(fake, &dir))
    }

    #[test]
    fn with_no_internet_a_list_comes_from_the_downloads() {
        let (dir, mut c) = offline_client("resolve");
        let list = "4 goblin 1\n1 Goblin 2 (TST) 2\n1 Insectile Aberration\n2 Lightning Bolt\n1 Goblin 3 (OLD) 99\n";
        let got = crate::import::gather(list, crate::import::GatherOptions::default(), &mut c, &mut |_, _| {}, &|| false).unwrap();
        assert!(got.offline && c.used_offline());
        assert_eq!(got.missing, vec!["Lightning Bolt".to_owned()], "not downloaded: missing, not an error");
        let printings: Vec<(String, String, u32, bool)> =
            got.entries.iter().map(|e| (e.name.clone(), e.printing().unwrap(), e.copies, e.default_printing)).collect();
        assert_eq!(
            printings,
            vec![
                ("Goblin 1".into(), "TST 1".into(), 4, true),
                ("Goblin 2".into(), "TST 2".into(), 1, false),
                ("Delver of Secrets".into(), "TST 5".into(), 1, true),
                ("Insectile Aberration".into(), "TST 5".into(), 1, true),
                ("Goblin 3".into(), "TST 3".into(), 1, true),
            ],
            "the newest printing that isn't a promo, unless the list names one"
        );
        // The images are linked into the cache, so a project doesn't point into the downloads.
        for e in &got.entries {
            assert!(e.image.starts_with(dir.join("cache")) && e.image.is_file(), "{}", e.image.display());
        }
        // Choosing the oldest printing instead.
        let opts = crate::import::GatherOptions { printing: PrintingChoice { prefer: Prefer::Oldest, regular_frame: false }, ..Default::default() };
        let got = crate::import::gather("1 Goblin 1", opts, &mut c, &mut |_, _| {}, &|| false).unwrap();
        assert_eq!(got.entries[0].printing().as_deref(), Some("OLD 7"), "the oldest that isn't a promo");
        // A cube downloaded before, by its link.
        let got =
            crate::import::gather("https://cubecobra.com/cube/overview/goblins", Default::default(), &mut c, &mut |_, _| {}, &|| false).unwrap();
        assert_eq!((got.title.as_deref(), got.entries.len()), (Some("Goblin Cube"), 1));
        let other = crate::import::gather("https://cubecobra.com/c/elves", Default::default(), &mut c, &mut |_, _| {}, &|| false);
        assert!(scryfall::is_unreachable_message(&other.unwrap_err().0), "a cube not downloaded: the network's error");
        // Tokens.
        let tokens = c.tokens_for(&[("tst".into(), "2".into())]).unwrap();
        assert_eq!(tokens.iter().map(|t| t[0].name.as_str()).collect::<Vec<_>>(), vec!["Goblin"]);
        // A card whose image isn't there says so plainly.
        let face =
            Face { name: "Lightning Bolt".into(), set: "lea".into(), number: "161".into(), face: 0, image_url: "https://img/lea/161.png".into() };
        assert_eq!(
            c.image(&face).unwrap_err().0,
            "Lightning Bolt (LEA 161) isn\u{2019}t downloaded for offline use, and Scryfall can\u{2019}t be reached."
        );
        // With nothing downloaded, the network's error, as before.
        let fake = Fake::new(Vec::new());
        fake.down.store(true, Ordering::Relaxed);
        let mut bare = Client::with_http(fake, "https://api", None).with_offline(Some(Store::at(dir.join("empty"))));
        assert!(bare.resolve(&crate::deck::parse("1 Goblin 1").cards, |_, _| {}).unwrap_err().is_unreachable());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn with_no_internet_search_and_printings_look_in_the_downloads() {
        let (dir, mut c) = offline_client("search");
        let names = |p: &SearchPage| p.cards.iter().map(|c| format!("{} {}", c.name, c.printing())).collect::<Vec<_>>();
        let page = c.search("goblin", false).unwrap();
        assert!(page.offline && page.next.is_none() && page.warnings.is_empty());
        assert_eq!(names(&page), vec!["Goblin 1 TST 1", "Goblin 2 TST 2", "Goblin 3 TST 3", "Goblin 4 TST 4"], "one of each, no tokens");
        assert_eq!(page.total, 4);
        let page = c.search("goblin 1", true).unwrap();
        assert_eq!(names(&page), vec!["Goblin 1 TST 1", "Goblin 1 OLD 7", "Goblin 1 OLD 8"], "every printing, newest first");
        assert_eq!(names(&c.search("e:old", true).unwrap()), vec!["Goblin 1 OLD 7", "Goblin 1 OLD 8"]);
        assert_eq!(names(&c.search("t:token", false).unwrap()), vec!["Goblin TTST 1"]);
        assert_eq!(names(&c.search("t:goblin -e:tst -e:ttst", false).unwrap()), vec!["Goblin 1 OLD 7"]);
        assert_eq!(names(&c.search("!\"delver of secrets\"", false).unwrap()), vec!["Delver of Secrets // Insectile Aberration TST 5"]);
        let page = c.search("goblin cmc<=2 c:r", false).unwrap();
        assert_eq!(page.total, 4);
        assert_eq!(page.warnings, vec!["Without the internet, only names, sets (e:) and types (t:) are searched. Left out: cmc<=2 c:r.".to_owned()]);
        assert_eq!(c.search("set:\"set tst\"", false).unwrap().total, 5);
        // Printings, by either face's name.
        assert_eq!(names(&c.printings("Goblin 1").unwrap()), vec!["Goblin 1 TST 1", "Goblin 1 OLD 7", "Goblin 1 OLD 8"]);
        assert_eq!(c.printings("insectile aberration").unwrap().total, 1);
        assert_eq!(
            c.printings("Lightning Bolt").unwrap_err().0,
            "Lightning Bolt isn\u{2019}t among the cards downloaded for offline use, and Scryfall can\u{2019}t be reached."
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn searches_read_names_sets_and_types() {
        let q = Query::parse("goblin -t:token e:MH3 \"guide of\" !\"Lightning Bolt\" (or) cmc>2 o:draw and");
        let terms: Vec<(bool, What, &str)> = q.terms.iter().map(|t| (t.not, t.what, t.text.as_str())).collect();
        assert_eq!(
            terms,
            vec![
                (false, What::Name, "goblin"),
                (true, What::Type, "token"),
                (false, What::Set, "mh3"),
                (false, What::Name, "guide of"),
                (false, What::Exact, "lightning bolt"),
            ]
        );
        assert_eq!(q.ignored, vec!["(or)", "cmc>2", "o:draw"]);
        assert!(Query::parse("").terms.is_empty());
    }

    #[test]
    fn a_download_reads_back_and_keeps_what_a_newer_version_added() {
        let text = r#"{"format":1,"format_minor":2,"of":"cube","key":"goblins","name":"Goblin Cube","at":1796000000,"complete":true,"tokens":false,"sparkle":1,"list":[{"count":2,"name":"Goblin 1","id":"tst-1"}],"cards":[{"id":"tst-1","name":"Goblin 1","set":"tst","set_name":"Test","number":"1","faces":[{"name":"Goblin 1","image":"https://img/tst/1.png"}]}]}"#;
        let d = Download::from_text(text).unwrap();
        assert_eq!((d.of, d.file_name().as_str(), d.list[0].count, d.cards[0].faces().len()), (Of::Cube, "cube-goblins.json", 2, 1));
        let again = d.to_text().unwrap();
        assert!(again.contains(r#""format_minor":0"#) && again.contains(r#""sparkle":1"#), "{again}");
        assert!(matches!(Download::from_text(r#"{"format":2}"#), Err(Problem::Newer(_))));
        let index = Index::of(&[d]);
        let cube = index.cube("GOBLINS").unwrap();
        assert_eq!((cube.title.as_deref(), cube.cards.len(), cube.cards[0].count), (Some("Goblin Cube"), 1, 2));
        assert_eq!(slug(" Izzet Tempo (v2)! "), "izzet-tempo-v2");
        assert_eq!(slug("///"), "cards");
    }

    #[test]
    fn a_projects_image_comes_back_from_the_downloads() {
        let dir = scratch("restore");
        let store = Store::at(dir.join("offline"));
        let cache = dir.join("cache").join("scryfall");
        std::fs::create_dir_all(store.images()).unwrap();
        std::fs::write(store.images().join("tst-1-0.png"), b"png").unwrap();
        assert!(restore_in(&cache.join("tst-1-0.png"), &store, &cache));
        assert_eq!(std::fs::read(cache.join("tst-1-0.png")).unwrap(), b"png");
        assert!(!restore_in(&cache.join("tst-2-0.png"), &store, &cache), "not downloaded");
        assert!(!restore_in(&dir.join("mine").join("tst-1-0.png"), &store, &cache), "only the cache's own");
        let _ = std::fs::remove_dir_all(dir);
    }
}
