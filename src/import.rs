//! Card lists from links and files: decks on Moxfield, Archidekt, MTGGoldfish, Deckstats,
//! TappedOut, AetherHub and Scryfall, Cube Cobra cubes, Scryfall searches and single cards, and
//! CSV card lists from any of the usual apps. Each becomes deck lines, which the Scryfall client
//! then finds as usual, so a link, a file and a pasted list behave the same from there on.
//!
//! The sites' formats follow what they answered in 2026 (see mtg_parser's recorded responses).
//! MTGGoldfish, Deckstats and AetherHub sit behind Cloudflare, which may turn the app away: then
//! the message says to use the site's own export and paste that.

use serde_json::Value;

use crate::deck::{self, DeckLine, MAX_COPIES};
use crate::project::CardEntry;
use crate::scryfall::{self, Client, Face, Http, Raw, ScryfallError, SearchCard};

const SCRYFALL_DECKS: &str = "https://api.scryfall.com/decks/";
const MOXFIELD_DECKS: &str = "https://api.moxfield.com/v2/decks/all/";
const CUBECOBRA_CUBES: &str = "https://cubecobra.com/cube/api/cubeJSON/";
const CUBECOBRA_CUBE_PAGES: &str = "https://cubecobra.com/cube/overview/";
const CUBECOBRA_USERS: &str = "https://cubecobra.com/user/view/";
const ARCHIDEKT_DECKS: &str = "https://archidekt.com/api/decks/";
const MTGGOLDFISH_DECKS: &str = "https://www.mtggoldfish.com/deck/component";
const DECKSTATS_DECKS: &str = "https://deckstats.net/decks/";
const TAPPEDOUT_WIDGET: &str = "https://tappedout.net/api/deck/widget/";
const AETHERHUB_DECKS: &str = "https://aetherhub.com/Deck/";
const AETHERHUB_JSON: &str = "https://aetherhub.com/Deck/FetchMtgaDeckJson";
/// Card list files the app reads: CSV exports, and deck lists saved as text.
pub const LIST_EXTENSIONS: [&str; 4] = ["csv", "tsv", "txt", "dec"];
/// Bigger than any card list: a file this size is something else.
const MAX_LIST_BYTES: u64 = 8 * 1024 * 1024;
/// The most cards a search link may bring in at once.
pub const SEARCH_LIMIT: usize = 500;

/// What to say about a link from a site the app can't read.
pub const UNSUPPORTED_LINK: &str = "Links from that site aren't supported. Use Moxfield, Archidekt, MTGGoldfish, Deckstats, TappedOut, \
     AetherHub, Cube Cobra or Scryfall, or export the deck as text or CSV and paste it.";

const MOXFIELD_REFUSED: &str = "Moxfield didn't let the app download this deck. \
     In Moxfield, use Export on the deck to copy it as text, then paste the list here instead.";

/// A link the app knows how to read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    ScryfallDeck(String),
    /// A search; `prints` for every printing of each card rather than one.
    ScryfallSearch {
        query: String,
        prints: bool,
    },
    ScryfallCard {
        set: String,
        number: String,
    },
    Moxfield(String),
    CubeCobra(String),
    /// Someone's profile, which lists their cubes rather than holding cards.
    CubeCobraUser(String),
    Archidekt(String),
    MtgGoldfish(String),
    Deckstats {
        user: String,
        deck: String,
    },
    TappedOut(String),
    /// The path after /Deck/: a name like "mono-red-aggro-123", or Public/123.
    AetherHub(String),
}

impl Link {
    /// What the link points at, in a few words.
    pub fn describe(&self) -> String {
        match self {
            Link::ScryfallDeck(_) => "Scryfall deck".into(),
            Link::ScryfallSearch { query, .. } => format!("Scryfall search for \u{201c}{query}\u{201d}"),
            Link::ScryfallCard { set, number } => format!("Scryfall card {} {number}", set.to_ascii_uppercase()),
            Link::Moxfield(_) => "Moxfield deck".into(),
            Link::CubeCobra(_) => "Cube Cobra cube".into(),
            Link::CubeCobraUser(_) => "Cube Cobra profile".into(),
            Link::Archidekt(_) => "Archidekt deck".into(),
            Link::MtgGoldfish(_) => "MTGGoldfish deck".into(),
            Link::Deckstats { .. } => "Deckstats deck".into(),
            Link::TappedOut(_) => "TappedOut deck".into(),
            Link::AetherHub(_) => "AetherHub deck".into(),
        }
    }

    fn site(&self) -> &'static str {
        match self {
            Link::ScryfallDeck(_) | Link::ScryfallSearch { .. } | Link::ScryfallCard { .. } => "Scryfall",
            Link::Moxfield(_) => "Moxfield",
            Link::CubeCobra(_) | Link::CubeCobraUser(_) => "Cube Cobra",
            Link::Archidekt(_) => "Archidekt",
            Link::MtgGoldfish(_) => "MTGGoldfish",
            Link::Deckstats { .. } => "Deckstats",
            Link::TappedOut(_) => "TappedOut",
            Link::AetherHub(_) => "AetherHub",
        }
    }

    /// What kind of thing the link points at.
    fn noun(&self) -> &'static str {
        match self {
            Link::ScryfallSearch { .. } => "search",
            Link::ScryfallCard { .. } => "card",
            Link::CubeCobra(_) => "cube",
            Link::CubeCobraUser(_) => "profile",
            _ => "deck",
        }
    }
}

/// A cube listed on a Cube Cobra profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CubeSummary {
    pub id: String,
    pub name: String,
    pub cards: u32,
    /// Cube Cobra's category for it, like Vintage or Pauper; may be empty.
    pub category: String,
    /// The Scryfall id of the card whose art the cube shows.
    pub art: Option<String>,
}

impl CubeSummary {
    /// The cube's page, which the importer reads like any cube link.
    pub fn link(&self) -> String {
        format!("{CUBECOBRA_CUBE_PAGES}{}", self.id)
    }

    /// The cube's art from Scryfall, cropped to the illustration.
    pub fn art_url(&self) -> Option<String> {
        let id = self.art.as_deref()?;
        let mut c = id.chars();
        let (a, b) = (c.next()?, c.next()?);
        Some(format!("https://cards.scryfall.io/art_crop/front/{a}/{b}/{id}.jpg"))
    }
}

/// The cubes on a Cube Cobra profile.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CubeProfile {
    /// The profile's username.
    pub name: Option<String>,
    pub cubes: Vec<CubeSummary>,
    /// The page lists only some of the profile's cubes.
    pub more: bool,
}

impl CubeProfile {
    /// Who the cubes belong to, for headings: "cubefan's cubes".
    pub fn heading(&self) -> String {
        match &self.name {
            Some(n) => format!("{n}\u{2019}s cubes"),
            None => "Cubes on this profile".into(),
        }
    }
}

/// What a link held.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    /// The deck or cube's name, when the site has one.
    pub title: Option<String>,
    pub cards: Vec<DeckLine>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportError(pub String);

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ImportError {}

impl From<ScryfallError> for ImportError {
    fn from(e: ScryfallError) -> Self {
        ImportError(e.0)
    }
}

fn err<T>(message: impl Into<String>) -> Result<T, ImportError> {
    Err(ImportError(message.into()))
}

fn is_uuid(s: &str) -> bool {
    let groups: Vec<&str> = s.split('-').collect();
    groups.iter().map(|g| g.len()).eq([8, 4, 4, 4, 12]) && groups.iter().all(|g| g.chars().all(|c| c.is_ascii_hexdigit()))
}

fn is_number(s: &str) -> bool {
    !s.is_empty() && s.len() <= 20 && s.chars().all(|c| c.is_ascii_digit())
}

fn is_slug(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Undo %XX escapes (and + for space in queries). Broken escapes stay as they are.
fn percent_decode(s: &str, plus_is_space: bool) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let hex = |j: usize| bytes.get(j).and_then(|c| (*c as char).to_digit(16));
        match (b, hex(i + 1), hex(i + 2)) {
            (b'%', Some(hi), Some(lo)) => {
                out.push((hi * 16 + lo) as u8);
                i += 3;
            }
            (b'+', _, _) if plus_is_space => {
                out.push(b' ');
                i += 1;
            }
            _ => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == key).map(|(_, v)| percent_decode(v, true))
}

/// The scryfall.com address of a search, which [`detect`] reads back.
pub fn scryfall_search_link(query: &str, prints: bool) -> String {
    let mut q = String::new();
    for b in query.trim().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => q.push(b as char),
            b' ' => q.push('+'),
            _ => q.push_str(&format!("%{b:02X}")),
        }
    }
    let unique = if prints { "&unique=prints" } else { "" };
    format!("https://scryfall.com/search?q={q}{unique}")
}

/// Recognise a pasted link. Anything else (a deck list, say) is None.
pub fn detect(text: &str) -> Option<Link> {
    let s = text.trim();
    if s.is_empty() || s.contains(char::is_whitespace) {
        return None;
    }
    let rest = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")).unwrap_or(s);
    let rest = rest.split('#').next().unwrap_or(rest);
    let (location, query) = rest.split_once('?').unwrap_or((rest, ""));
    let mut parts = location.split('/').filter(|p| !p.is_empty());
    let host = parts.next()?.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let path: Vec<&str> = parts.collect();
    match (host, path.as_slice()) {
        ("scryfall.com", [user, "decks", id, ..]) if user.starts_with('@') && is_uuid(id) => Some(Link::ScryfallDeck(id.to_ascii_lowercase())),
        ("scryfall.com", ["search", ..]) => query_param(query, "q")
            .map(|q| q.trim().to_owned())
            .filter(|q| !q.is_empty())
            .map(|q| Link::ScryfallSearch { query: q, prints: query_param(query, "unique").is_some_and(|u| u.eq_ignore_ascii_case("prints")) }),
        ("scryfall.com", ["card", set, number, ..]) if is_slug(set) => {
            Some(Link::ScryfallCard { set: set.to_ascii_lowercase(), number: percent_decode(number, false) })
        }
        ("moxfield.com", ["decks", id, ..]) if is_slug(id) => Some(Link::Moxfield((*id).to_owned())),
        // Cube pages are /cube/<page>/<id>; /c/<id> is the short form. /cube/deck/… is a drafted deck.
        ("cubecobra.com", ["cube", page, id, ..]) if *page != "deck" && is_slug(id) => Some(Link::CubeCobra((*id).to_owned())),
        ("cubecobra.com", ["c", id, ..]) if is_slug(id) => Some(Link::CubeCobra((*id).to_owned())),
        ("cubecobra.com", ["user", "view", id, ..]) if is_slug(id) => Some(Link::CubeCobraUser((*id).to_owned())),
        ("archidekt.com", ["decks", id, ..]) if is_number(id) => Some(Link::Archidekt((*id).to_owned())),
        ("mtggoldfish.com", ["deck", id, ..] | ["deck", "download" | "arena_download", id, ..]) if is_number(id) => {
            Some(Link::MtgGoldfish((*id).to_owned()))
        }
        // Deck pages are /decks/<user>/<number>-<name>/, older ones /decks/<user>/<number>/.
        ("deckstats.net", ["decks", user, deck, ..])
            if is_number(user)
                && deck.split('-').next().is_some_and(is_number)
                && deck.chars().all(|c| c.is_ascii_alphanumeric() || "-_%.".contains(c)) =>
        {
            Some(Link::Deckstats { user: (*user).to_owned(), deck: (*deck).to_owned() })
        }
        ("tappedout.net", ["mtg-decks", slug, ..]) if is_slug(slug) && *slug != "search" => Some(Link::TappedOut((*slug).to_owned())),
        ("aetherhub.com", [d, rest @ ..])
            if d.eq_ignore_ascii_case("deck")
                && !rest.is_empty()
                && rest.len() <= 2
                && rest.iter().all(|p| is_slug(p))
                && !rest.iter().any(|p| p.eq_ignore_ascii_case("FetchMtgaDeckJson") || p.eq_ignore_ascii_case("MyDecks")) =>
        {
            Some(Link::AetherHub(rest.join("/")))
        }
        _ => None,
    }
}

/// A single web address, supported or not.
pub fn looks_like_link(text: &str) -> bool {
    let s = text.trim();
    !s.contains(char::is_whitespace) && (s.starts_with("http://") || s.starts_with("https://") || s.starts_with("www."))
}

/// Download what a link points at. `progress` gets short status lines.
pub fn fetch<H: Http>(link: &Link, client: &mut Client<H>, progress: &mut dyn FnMut(String)) -> Result<Imported, ImportError> {
    let imported = match link {
        Link::ScryfallDeck(id) => {
            progress("Downloading the Scryfall deck".into());
            let (status, body) = client.get_raw(&format!("{SCRYFALL_DECKS}{id}/export/csv"), &[])?;
            match status {
                200..=299 => card_list_csv(&String::from_utf8_lossy(&body))
                    .ok_or_else(|| ImportError("Scryfall's deck export changed and couldn't be read. Paste the deck list instead.".into()))?,
                404 => return err("That Scryfall deck wasn't found. Check the link, and that the deck is public."),
                s => return err(answered("Scryfall", s)),
            }
        }
        Link::ScryfallSearch { query, prints } => {
            progress(format!("Searching Scryfall for {query}"));
            let mut page = client.search(query, *prints)?;
            if page.total > SEARCH_LIMIT {
                return err(format!(
                    "That search finds {} cards. Narrow it to {SEARCH_LIMIT} or fewer, or pick cards from the search in the Cards panel.",
                    page.total
                ));
            }
            let mut cards: Vec<DeckLine> = Vec::new();
            loop {
                cards.extend(page.cards.iter().map(search_line));
                match page.next.take() {
                    Some(next) if cards.len() < SEARCH_LIMIT => {
                        progress(format!("Searching Scryfall ({} of {} cards)", cards.len(), page.total));
                        page = client.search_more(&next)?;
                    }
                    _ => break,
                }
            }
            Imported { title: None, cards }
        }
        Link::ScryfallCard { set, number } => {
            let name = format!("{} {number}", set.to_ascii_uppercase());
            Imported { title: None, cards: vec![DeckLine { count: 1, name, set: Some(set.clone()), number: Some(number.clone()), id: None }] }
        }
        Link::Moxfield(id) => {
            progress("Downloading the Moxfield deck".into());
            let (status, body) = client.get_raw(&format!("{MOXFIELD_DECKS}{id}"), &[])?;
            match status {
                200..=299 => {}
                404 => return err("That Moxfield deck wasn't found. Check the link, and that the deck is public or unlisted."),
                401 | 403 | 503 => return err(MOXFIELD_REFUSED),
                429 => return err("Moxfield asked us to slow down. Wait a minute and try again."),
                s => return err(answered("Moxfield", s)),
            }
            // A challenge page instead of JSON means the same as a refusal.
            let v: Value = serde_json::from_slice(&body).map_err(|_| ImportError(MOXFIELD_REFUSED.into()))?;
            moxfield_deck(&v)
        }
        Link::CubeCobra(id) => {
            progress("Downloading the Cube Cobra cube".into());
            let (status, body) = match client.get_raw(&format!("{CUBECOBRA_CUBES}{id}"), &[]) {
                Ok(got) => got,
                // A cube downloaded for offline use, with no internet.
                Err(e) if e.is_unreachable() => {
                    let Some(cube) = client.offline_index().and_then(|i| i.cube(id)) else { return Err(e.into()) };
                    progress("No internet: using the cube downloaded for offline use".into());
                    return Ok(cube);
                }
                Err(e) => return Err(e.into()),
            };
            match status {
                200..=299 => {}
                404 => return err("That Cube Cobra cube wasn't found. Check the link, and that the cube is public."),
                429 => return err("Cube Cobra asked us to slow down. Wait a minute and try again."),
                s => return err(answered("Cube Cobra", s)),
            }
            let v: Value = serde_json::from_slice(&body).map_err(|_| ImportError("Cube Cobra sent a cube that couldn't be read.".into()))?;
            cubecobra_cube(&v)
        }
        Link::CubeCobraUser(user) => {
            // A profile holds cubes, not cards: say which cubes there are to import.
            progress("Reading the Cube Cobra profile".into());
            return err(profile_message(&cubecobra_profile(client, user)?));
        }
        Link::Archidekt(id) => {
            progress("Downloading the Archidekt deck".into());
            let body = site_get(client, link, &Raw::get(&format!("{ARCHIDEKT_DECKS}{id}/")))?;
            archidekt_deck(&json_of(link, &body)?)
        }
        Link::MtgGoldfish(id) => {
            progress("Downloading the MTGGoldfish deck".into());
            // The deck table the deck page loads for itself.
            let query = [("id", id.as_str())];
            let req = Raw::get(MTGGOLDFISH_DECKS).query(&query).page().headers(&[("X-Requested-With", "XMLHttpRequest")]);
            let body = site_get(client, link, &req)?;
            mtggoldfish_deck(&String::from_utf8_lossy(&body)).ok_or_else(|| unreadable(link))?
        }
        Link::Deckstats { user, deck } => {
            progress("Downloading the Deckstats deck".into());
            let body = site_get(client, link, &Raw::get(&format!("{DECKSTATS_DECKS}{user}/{deck}")).page())?;
            deckstats_deck(&String::from_utf8_lossy(&body)).ok_or_else(|| unreadable(link))?
        }
        Link::TappedOut(slug) => {
            progress("Downloading the TappedOut deck".into());
            let query = [("deck", slug.as_str()), ("cols", "1")];
            let req = Raw::get(TAPPEDOUT_WIDGET).query(&query).post_form("");
            let body = site_get(client, link, &req)?;
            tappedout_deck(&json_of(link, &body)?)
        }
        Link::AetherHub(path) => {
            progress("Downloading the AetherHub deck".into());
            let page = site_get(client, link, &Raw::get(&format!("{AETHERHUB_DECKS}{path}")).page())?;
            let id = aetherhub_deck_id(&String::from_utf8_lossy(&page)).ok_or_else(|| unreadable(link))?;
            let query = [("deckId", id.as_str()), ("langId", "0"), ("simple", "False")];
            let req = Raw::get(AETHERHUB_JSON).query(&query);
            let body = site_get(client, link, &req)?;
            aetherhub_deck(&json_of(link, &body)?)
        }
    };
    if imported.cards.is_empty() {
        return err(format!("The {} has no cards in it.", link.describe()));
    }
    Ok(imported)
}

/// Whether a path looks like a card list file.
pub fn is_list_file(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| LIST_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// A card list file's text.
pub fn read_list_file(path: &std::path::Path) -> Result<String, ImportError> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let size = std::fs::metadata(path).map_err(|e| ImportError(format!("Couldn't open {name}: {e}")))?.len();
    if size > MAX_LIST_BYTES {
        return err(format!("{name} is too big to be a card list."));
    }
    let bytes = std::fs::read(path).map_err(|e| ImportError(format!("Couldn't read {name}: {e}")))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Cards ready to add, their images on disk.
#[derive(Clone, Debug, Default)]
pub struct Gathered {
    /// The deck or cube's name, when it came from a link that has one.
    pub title: Option<String>,
    pub entries: Vec<CardEntry>,
    /// Names Scryfall didn't know.
    pub missing: Vec<String>,
    /// Lines of a pasted list that weren't cards: (line number, text).
    pub skipped: Vec<(usize, String)>,
    /// Basic lands left out, counting copies.
    pub basics_skipped: u32,
    /// Copies left out as you own them.
    pub owned_skipped: u32,
    /// Scryfall couldn't be reached, so the cards came from those downloaded for offline use,
    /// and `missing` are those that aren't among them.
    pub offline: bool,
}

/// A project entry for one downloaded face.
/// `default_printing`: the list didn't name this printing; Scryfall picked it.
pub fn entry_for(face: &Face, image: std::path::PathBuf, copies: u32, default_printing: bool) -> CardEntry {
    CardEntry {
        name: face.name.clone(),
        image,
        copies,
        set: Some(face.set.clone()),
        number: Some(face.number.clone()),
        default_printing,
        token: false,
        playtest: None,
    }
}

const BASIC_LANDS: [&str; 6] = ["plains", "island", "swamp", "mountain", "forest", "wastes"];

/// The basic lands, snow-covered ones included, which most players already own.
pub fn is_basic_land(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    BASIC_LANDS.contains(&n.strip_prefix("snow-covered ").unwrap_or(&n))
}

/// Choices for [`gather`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GatherOptions {
    /// Leave basic lands out.
    pub skip_basics: bool,
    /// Leave out the copies of each card you own.
    pub owned: Option<crate::collection::Collection>,
    /// The printing to take of a card the list doesn't name one of.
    pub printing: crate::scryfall::PrintingChoice,
}

impl GatherOptions {
    /// A project's note of where its cards came from, `from` being a link or a list file's
    /// path, and these choices, to find them the same way again.
    pub fn source(&self, from: String) -> crate::project::DeckSource {
        crate::project::DeckSource { from, skip_basics: self.skip_basics, skip_owned: self.owned.is_some(), printing: self.printing }
    }
}

/// The cards a project's deck has now, found the way they were the first time. `owned` is
/// your collection, used if the cards you own were left out then.
pub fn regather<H: Http>(
    source: &crate::project::DeckSource,
    owned: Option<crate::collection::Collection>,
    client: &mut Client<H>,
    progress: &mut dyn FnMut(String, Option<f32>),
    cancelled: &dyn Fn() -> bool,
) -> Result<Gathered, ImportError> {
    let text = if detect(&source.from).is_some() {
        source.from.clone()
    } else {
        let path = std::path::Path::new(&source.from);
        if !path.exists() {
            return err(format!("The list this project came from, {}, isn\u{2019}t there any more.", path.display()));
        }
        read_list_file(path)?
    };
    let opts = GatherOptions { skip_basics: source.skip_basics, owned: owned.filter(|_| source.skip_owned), printing: source.printing };
    gather(&text, opts, client, progress, cancelled)
}

/// Whether a deck line said which printing it meant: by Scryfall id, or by a set that Scryfall
/// kept to (it drops a set it doesn't know and finds the card by name).
fn names_printing(line: &DeckLine, face: &Face) -> bool {
    line.id.is_some() || line.set.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(&face.set))
}

/// From pasted text (a supported link or a deck list) to card images on disk.
/// `progress` gets a status line and, when known, how far along (0 to 1).
pub fn gather<H: Http>(
    text: &str,
    opts: GatherOptions,
    client: &mut Client<H>,
    progress: &mut dyn FnMut(String, Option<f32>),
    cancelled: &dyn Fn() -> bool,
) -> Result<Gathered, ImportError> {
    let (title, mut lines, skipped) = if let Some(link) = detect(text) {
        let imported = fetch(&link, client, &mut |s| progress(s, None))?;
        (imported.title, imported.cards, Vec::new())
    } else if looks_like_link(text) {
        return err(UNSUPPORTED_LINK);
    } else if let Some(imported) = card_list_csv(text) {
        if imported.cards.is_empty() {
            return err("That CSV file has no cards in it.");
        }
        (imported.title, imported.cards, Vec::new())
    } else {
        let parsed = deck::parse(text);
        if parsed.cards.is_empty() {
            return err("That list has no cards in it. Write one card per line, like 4 Lightning Bolt.");
        }
        (None, parsed.cards, parsed.skipped)
    };
    let mut basics_skipped = 0;
    if opts.skip_basics {
        lines.retain(|l| {
            let basic = is_basic_land(&l.name);
            if basic {
                basics_skipped += l.count;
            }
            !basic
        });
        if lines.is_empty() {
            return err("That list only has basic lands, and basic lands are set to be skipped.");
        }
    }
    let owned_skipped = opts.owned.as_ref().map_or(0, |c| c.take_owned(&mut lines));
    if lines.is_empty() {
        return err("You own every card in that list, so there are no proxies to make.");
    }
    progress("Looking up cards on Scryfall".into(), None);
    let (mut found, missing) =
        client.resolve(&lines, |d, t| progress(format!("Looking up cards ({d} of {t})"), Some(d as f32 / t.max(1) as f32 * 0.2)))?;
    if !opts.printing.is_default() {
        // The cards the list didn't say which printing of.
        let open = |f: &crate::scryfall::Found| lines.get(f.line).zip(f.faces.first()).is_some_and(|(l, face)| !names_printing(l, face));
        let names: Vec<String> = found.iter().filter(|f| open(f)).filter_map(|f| f.faces.first().map(|face| face.name.clone())).collect();
        if !names.is_empty() {
            progress("Choosing printings".into(), Some(0.2));
            let picked = client.preferred(&names, opts.printing)?;
            for f in found.iter_mut().filter(|f| open(f)) {
                if let Some(faces) = f.faces.first().and_then(|face| picked.get(&crate::scryfall::name_key(&face.name))) {
                    f.faces = faces.clone();
                }
            }
        }
    }
    let total: usize = found.iter().map(|f| f.faces.len()).sum();
    let mut entries = Vec::new();
    let mut missing: Vec<String> = missing.iter().filter_map(|i| lines.get(*i)).map(|l| l.name.clone()).collect();
    let mut done = 0;
    for f in &found {
        let Some(line) = lines.get(f.line) else { continue };
        let mut faces = Vec::new();
        for face in &f.faces {
            if cancelled() {
                return err("Stopped finding cards.");
            }
            progress(format!("Downloading {}", face.name), Some(0.2 + 0.8 * done as f32 / total.max(1) as f32));
            done += 1;
            match client.image(face) {
                Ok(image) => faces.push(entry_for(face, image, line.count, !names_printing(line, face))),
                // With no internet, a card whose download stopped before its image came is missing.
                Err(_) if client.used_offline() => {
                    missing.push(line.name.clone());
                    faces.clear();
                    break;
                }
                Err(e) => return Err(e.into()),
            }
        }
        entries.extend(faces);
    }
    Ok(Gathered { title, entries, missing, skipped, basics_skipped, owned_skipped, offline: client.used_offline() })
}

/// The tokens, emblems and the like that a project's cards make and it doesn't have yet, one
/// of each, with their images on disk.
pub fn gather_tokens<H: Http>(
    cards: &[CardEntry],
    client: &mut Client<H>,
    progress: &mut dyn FnMut(String, Option<f32>),
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<CardEntry>, ImportError> {
    let printings: Vec<(String, String)> = cards.iter().filter(|c| !c.token).filter_map(|c| Some((c.set.clone()?, c.number.clone()?))).collect();
    if printings.is_empty() {
        return err("None of these cards came from Scryfall, so there\u{2019}s no telling what tokens they make.");
    }
    progress("Finding the tokens these cards make".into(), None);
    let tokens = client.tokens_for(&printings).map_err(|e| ImportError(e.to_string()))?;
    let have = |f: &Face| cards.iter().any(|c| c.set.as_deref() == Some(f.set.as_str()) && c.number.as_deref() == Some(f.number.as_str()));
    let new: Vec<&Face> = tokens.iter().filter(|faces| !faces.iter().any(have)).flatten().collect();
    let mut entries = Vec::new();
    for (i, face) in new.iter().enumerate() {
        if cancelled() {
            return err("Stopped finding tokens.");
        }
        progress(format!("Downloading {}", face.name), Some(i as f32 / new.len().max(1) as f32));
        let image = client.image(face).map_err(|e| ImportError(e.to_string()))?;
        entries.push(CardEntry { token: true, ..entry_for(face, image, 1, false) });
    }
    Ok(entries)
}

/// The cubes listed on a Cube Cobra profile.
pub fn cubecobra_profile<H: Http>(client: &mut Client<H>, user: &str) -> Result<CubeProfile, ImportError> {
    let link = Link::CubeCobraUser(user.to_owned());
    let body = site_get(client, &link, &Raw::get(&format!("{CUBECOBRA_USERS}{user}")).page())?;
    let page = String::from_utf8_lossy(&body);
    // A missing profile sends the app on to Cube Cobra's "not found" page.
    if page.contains(r#""pageName":"ErrorPage""#) {
        return err("That Cube Cobra profile wasn't found. Check the link.");
    }
    cubecobra_profile_page(&page).ok_or_else(|| unreadable(&link))
}

/// For the command line, and anything else that can't offer a choice: which cubes to import instead.
pub fn profile_message(p: &CubeProfile) -> String {
    let whose = p.name.as_ref().map_or("a Cube Cobra profile".to_owned(), |n| format!("{n}\u{2019}s Cube Cobra profile"));
    if p.cubes.is_empty() {
        return format!("That\u{2019}s {whose}, and it has no public cubes. Paste a link to a cube instead.");
    }
    let mut out = format!("That\u{2019}s {whose}, not a cube. Import one of its cubes by its link:");
    for c in &p.cubes {
        out.push_str(&format!("\n  {} ({} cards)  {}", c.name, c.cards, c.link()));
    }
    if p.more {
        out.push_str("\n  The profile has more cubes than these; find them on Cube Cobra.");
    }
    out
}

/// A Cube Cobra profile page: the page's data sits in `window.reactProps`, a script object.
pub(crate) fn cubecobra_profile_page(html: &str) -> Option<CubeProfile> {
    let at = html.find("window.reactProps")?;
    let after = html.get(at..)?;
    let v = js_object(after.get(after.find('{')?..)?)?;
    let cubes = v
        .get("cubes")?
        .as_array()?
        .iter()
        .filter_map(|c| {
            let id = c.get("id").and_then(Value::as_str).filter(|s| is_slug(s))?;
            let name = c.get("name").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Untitled cube");
            Some(CubeSummary {
                id: id.to_owned(),
                name: name.to_owned(),
                cards: c.get("cardCount").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).unwrap_or(0),
                category: c.get("categoryOverride").and_then(Value::as_str).unwrap_or_default().trim().to_owned(),
                art: c.pointer("/image/id").and_then(Value::as_str).filter(|s| is_uuid(s)).map(str::to_owned),
            })
        })
        .collect();
    let name = v.pointer("/owner/username").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    let more = v.get("lastKey").is_some_and(|k| !k.is_null());
    Some(CubeProfile { name, cubes, more })
}

/// The object literal at the start of `s`, read as JSON once its bare `undefined`s are `null`s.
fn js_object(s: &str) -> Option<Value> {
    let mut out = String::new();
    let (mut depth, mut in_string, mut escaped) = (0usize, false, false);
    let mut chars = s.char_indices();
    while let Some((i, c)) = chars.next() {
        if in_string {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '{' | '[' => depth += 1,
            '}' | ']' => depth = depth.saturating_sub(1),
            'u' if s.get(i..).is_some_and(|r| r.starts_with("undefined")) => {
                out.push_str("null");
                chars.nth("undefined".len() - 2);
                continue;
            }
            _ => {}
        }
        out.push(c);
        if depth == 0 {
            break;
        }
    }
    serde_json::from_str(&out).ok()
}

/// A deck site's answer, with the usual explanations for the usual failures.
fn site_get<H: Http>(client: &mut Client<H>, link: &Link, req: &Raw) -> Result<Vec<u8>, ImportError> {
    let site = link.site();
    let (status, body) = client.send(req)?;
    match status {
        200..=299 => Ok(body),
        404 => err(format!("That {} wasn't found. Check the link, and that the {} is public.", link.describe(), link.noun())),
        // Cloudflare's checks for browsers answer 403 or 503.
        401 | 403 | 503 if matches!(link, Link::CubeCobraUser(_)) => {
            err("Cube Cobra didn't let the app read this profile. Open the cube you want on Cube Cobra and paste its link instead.")
        }
        401 | 403 | 503 => err(format!(
            "{site} didn't let the app download this {noun}. On the {noun}'s page, use {site}'s export to copy the list as text, \
             then paste it here instead.",
            noun = link.noun()
        )),
        429 => err(format!("{site} asked us to slow down. Wait a minute and try again.")),
        s => err(answered(site, s)),
    }
}

fn unreadable(link: &Link) -> ImportError {
    let site = link.site();
    if matches!(link, Link::CubeCobraUser(_)) {
        return ImportError(
            "Cube Cobra sent a profile page the app couldn't read; the site may have changed. Open the cube you want and paste its link instead."
                .into(),
        );
    }
    ImportError(format!(
        "{site} sent a page the app couldn't read; the site may have changed. Use {site}'s export to copy the {} as text, then paste it here.",
        link.noun()
    ))
}

fn json_of(link: &Link, body: &[u8]) -> Result<Value, ImportError> {
    serde_json::from_slice(body).map_err(|_| unreadable(link))
}

fn answered(site: &str, status: u16) -> String {
    format!("{site} answered with an error ({status}). Try again in a little while.")
}

fn search_line(card: &SearchCard) -> DeckLine {
    DeckLine { count: 1, name: card.name.clone(), set: Some(card.set.clone()), number: Some(card.number.clone()), id: Some(card.id.clone()) }
}

fn clamp_count(n: u64) -> u32 {
    u32::try_from(n).unwrap_or(MAX_COPIES).clamp(1, MAX_COPIES)
}

fn text(v: Option<&Value>, key: &str) -> Option<String> {
    v?.get(key)?.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

/// Add a line, or more copies to an earlier line for the same printing.
fn push_merged(cards: &mut Vec<DeckLine>, line: DeckLine) {
    let same = |c: &&mut DeckLine| match (&c.id, &line.id) {
        (Some(a), Some(b)) => a == b,
        (None, None) => c.name == line.name && c.set == line.set && c.number == line.number,
        _ => false,
    };
    match cards.iter_mut().find(|c| same(c)) {
        Some(c) => c.count = (c.count + line.count).min(MAX_COPIES),
        None => cards.push(line),
    }
}

/// Rows of a CSV file split on `delimiter`: quoted fields, doubled quotes and line breaks
/// inside quotes.
fn csv_rows(text: &str, delimiter: char) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let (mut rows, mut row, mut field) = (Vec::new(), Vec::new(), String::new());
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            (true, '"') => quoted = false,
            (true, c) => field.push(c),
            (false, '"') => quoted = true,
            (false, c) if c == delimiter => row.push(std::mem::take(&mut field)),
            (false, '\r') => {}
            (false, '\n') => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            (false, c) => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|r: &Vec<String>| r.iter().any(|f| !f.trim().is_empty()));
    rows
}

// What card-list columns are called in exports from Moxfield, Archidekt, Deckbox, ManaBox,
// Dragon Shield, TCGplayer, Cube Cobra and Scryfall: lower case, with spaces for _ and -.
// The first name found wins, so TCGplayer's "Simple Name" beats its decorated "Name".
const NAME_COLUMNS: [&str; 5] = ["simple name", "name", "card name", "cardname", "card"];
const COUNT_COLUMNS: [&str; 5] = ["count", "quantity", "qty", "amount", "copies"];
const SET_CODE_COLUMNS: [&str; 4] = ["set code", "edition code", "setcode", "expansion code"];
/// Sometimes a set code, sometimes the set's full name: used only when the value looks like a code.
const SET_COLUMNS: [&str; 3] = ["set", "edition", "expansion"];
const NUMBER_COLUMNS: [&str; 5] = ["collector number", "card number", "collector no", "cn", "number"];
const ID_COLUMNS: [&str; 3] = ["scryfall id", "scryfallid", "scryfall uuid"];
/// Rows whose board or section mentions "maybe" are left out, as is Cube Cobra's maybeboard.
const BOARD_COLUMNS: [&str; 5] = ["section", "board", "category", "categories", "zone"];

fn column_key(header: &str) -> String {
    header.trim().to_lowercase().replace(['_', '-'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Scryfall's set codes are 3 to 6 letters and digits. Sites with their own codes (MTGGoldfish's
/// "UZ" for Urza's Saga) fail this, or name a set Scryfall then doesn't find for the card, which
/// falls back to the card's default printing.
fn looks_like_set_code(s: &str) -> bool {
    scryfall::is_set_code(s)
}

/// The delimiter of a CSV file's header line: commas, semicolons (spreadsheets in many
/// countries) or tabs. A single column uses tabs, so names with commas stay whole.
fn csv_delimiter(header_line: &str) -> char {
    let count = |d: char| header_line.matches(d).count();
    let (commas, semis, tabs) = (count(','), count(';'), count('\t'));
    if commas == 0 && semis == 0 {
        '\t'
    } else if semis > commas && semis >= tabs {
        ';'
    } else if tabs > commas {
        '\t'
    } else {
        ','
    }
}

/// A card list as CSV, from a deck site, a collection app or a spreadsheet: a header row with
/// a name column, then a row per card. None when the text isn't one (a plain deck list, say).
pub fn card_list_csv(text: &str) -> Option<Imported> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let header_line = text.lines().find(|l| !l.trim().is_empty())?;
    let rows = csv_rows(text, csv_delimiter(header_line));
    let (header, data) = rows.split_first()?;
    let keys: Vec<String> = header.iter().map(|h| column_key(h)).collect();
    let find = |names: &[&str]| names.iter().find_map(|n| keys.iter().position(|k| k == n));
    let find_all = |names: &[&str]| names.iter().filter_map(|n| keys.iter().position(|k| k == n)).collect::<Vec<_>>();
    let name_col = find(&NAME_COLUMNS)?;
    let count_col = find(&COUNT_COLUMNS);
    let (code_cols, loose_set_cols) = (find_all(&SET_CODE_COLUMNS), find_all(&SET_COLUMNS));
    let (number_col, id_col) = (find(&NUMBER_COLUMNS), find(&ID_COLUMNS));
    let board_cols = find_all(&BOARD_COLUMNS);
    let maybe_col = keys.iter().position(|k| k == "maybeboard");
    let mut cards = Vec::new();
    for row in data {
        let get = |c: usize| row.get(c).map(|s| s.trim()).filter(|s| !s.is_empty());
        let maybe = board_cols.iter().filter_map(|c| get(*c)).any(|b| b.to_lowercase().contains("maybe"))
            || maybe_col.and_then(get).is_some_and(|m| matches!(m.to_lowercase().as_str(), "true" | "yes" | "1"));
        let Some(name) = get(name_col) else { continue };
        if maybe {
            continue;
        }
        let count = match count_col.and_then(get).map(|c| c.trim_end_matches(['x', 'X']).trim().parse::<u64>()) {
            Some(Ok(0)) => continue,
            Some(Ok(n)) => clamp_count(n),
            _ => 1,
        };
        let set = code_cols
            .iter()
            .find_map(|c| get(*c))
            .filter(|s| looks_like_set_code(s))
            .or_else(|| if code_cols.is_empty() { loose_set_cols.iter().filter_map(|c| get(*c)).find(|s| looks_like_set_code(s)) } else { None })
            .map(str::to_ascii_lowercase);
        let line = DeckLine {
            count,
            name: name.to_owned(),
            number: set.as_ref().and(number_col.and_then(get)).map(str::to_owned),
            set,
            id: id_col.and_then(get).filter(|i| is_uuid(i)).map(str::to_ascii_lowercase),
        };
        push_merged(&mut cards, line);
    }
    Some(Imported { title: None, cards })
}

/// A Moxfield deck, in the v2 shape (boards at the top) or v3 (under "boards").
fn moxfield_deck(v: &Value) -> Imported {
    const BOARDS: [&str; 4] = ["commanders", "companions", "mainboard", "sideboard"];
    let mut cards = Vec::new();
    let mut add = |entry: &Value| {
        let card = entry.get("card");
        let Some(name) = text(card, "name") else { return };
        let count = entry.get("quantity").and_then(Value::as_u64).map_or(1, clamp_count);
        let id = text(card, "scryfall_id").filter(|i| is_uuid(i));
        push_merged(&mut cards, DeckLine { count, name, set: text(card, "set").map(|s| s.to_ascii_lowercase()), number: text(card, "cn"), id });
    };
    for board in BOARDS {
        let entries = v.get("boards").and_then(|b| b.get(board)).and_then(|b| b.get("cards")).or_else(|| v.get(board));
        let Some(entries) = entries.and_then(Value::as_object) else { continue };
        for entry in entries.values() {
            match entry.get("printingData").and_then(Value::as_array) {
                Some(printings) => printings.iter().for_each(&mut add),
                None => add(entry),
            }
        }
    }
    Imported { title: text(Some(v), "name"), cards }
}

/// An Archidekt deck: the cards in categories that count towards the deck, and the sideboard.
/// Cards without a category are in the deck too.
fn archidekt_deck(v: &Value) -> Imported {
    let counted: Vec<String> = v
        .get("categories")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let name = text(Some(c), "name")?;
            let in_deck = c.get("includedInDeck").and_then(Value::as_bool).unwrap_or(false);
            (in_deck || name.eq_ignore_ascii_case("sideboard")).then_some(name)
        })
        .collect();
    let mut cards = Vec::new();
    for entry in v.get("cards").and_then(Value::as_array).into_iter().flatten() {
        let categories: Vec<&str> = entry.get("categories").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        if !categories.is_empty() && !categories.iter().any(|c| counted.iter().any(|k| k == c)) {
            continue;
        }
        let card = entry.get("card");
        let Some(name) = text(card.and_then(|c| c.get("oracleCard")), "name").or_else(|| text(card, "name")) else { continue };
        let count = entry.get("quantity").and_then(Value::as_u64).map_or(1, clamp_count);
        let set = text(card.and_then(|c| c.get("edition")), "editioncode").map(|s| s.to_ascii_lowercase());
        let number = set.as_ref().and(text(card, "collectorNumber"));
        push_merged(&mut cards, DeckLine { count, name, set, number, id: None });
    }
    Imported { title: text(Some(v), "name"), cards }
}

/// Undo HTML's character references: &amp;, &#39;, &#x27; and the like.
fn html_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(rest.get(..i).unwrap_or_default());
        let after = rest.get(i + 1..).unwrap_or_default();
        let entity = after.find(';').filter(|n| *n <= 10).and_then(|n| after.get(..n));
        let ch = entity.and_then(|e| match e {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => {
                let n = e.strip_prefix("#x").or_else(|| e.strip_prefix("#X")).map(|h| u32::from_str_radix(h, 16));
                let n = n.or_else(|| e.strip_prefix('#').map(str::parse::<u32>));
                n.and_then(Result::ok).and_then(char::from_u32)
            }
        });
        match (ch, entity) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = after.get(e.len() + 1..).unwrap_or_default();
            }
            _ => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The text of some HTML: tags dropped, references undone, space tidied.
fn html_text(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    html_unescape(&out).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// An attribute's value in an HTML tag, quoted either way.
fn html_attr(tag: &str, name: &str) -> Option<String> {
    let mut search = tag;
    while let Some(i) = search.find(name) {
        let before = search.get(..i).and_then(|b| b.chars().last());
        let after = search.get(i + name.len()..).unwrap_or_default();
        if before.is_none_or(|c| c.is_whitespace())
            && let Some(v) = after.strip_prefix('=')
        {
            let quote = v.chars().next().filter(|q| *q == '"' || *q == '\'')?;
            let v = v.get(1..)?;
            return v.find(quote).and_then(|end| v.get(..end)).map(html_unescape);
        }
        search = after;
    }
    None
}

/// Boards that aren't part of the deck.
fn is_maybe_board(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("maybe") || n.contains("acquire") || n.contains("wishlist") || n.contains("considering")
}

/// An MTGGoldfish deck table, as the deck page loads it: script that fills in HTML, with a row
/// per card carrying data-card-name and data-card-quantity, and the set in data-card-id.
fn mtggoldfish_deck(script: &str) -> Option<Imported> {
    let html = script.replace("\\'", "'").replace("\\\"", "\"").replace("\\/", "/").replace("\\n", "\n");
    let table = html.find("deck-view-deck-table").and_then(|i| html.get(i..))?;
    let mut cards = Vec::new();
    let mut skipping = false;
    for row in table.split("<tr").skip(1) {
        let (open, inner) = row.split_once('>').unwrap_or((row, ""));
        if open.contains("deck-category-header") {
            skipping = is_maybe_board(&html_text(inner.split("</tr>").next().unwrap_or_default()));
            continue;
        }
        let Some(name) = html_attr(open, "data-card-name").filter(|n| !n.trim().is_empty()) else { continue };
        if skipping {
            continue;
        }
        let count = html_attr(open, "data-card-quantity").and_then(|q| q.trim().parse::<u64>().ok()).map_or(1, clamp_count);
        let set = html_attr(inner, "data-card-id")
            .and_then(|id| id.rsplit_once('[').and_then(|(_, s)| s.split_once(']')).map(|(s, _)| s.trim().to_ascii_lowercase()))
            .filter(|s| looks_like_set_code(s));
        push_merged(&mut cards, DeckLine { count, name: name.trim().to_owned(), set, number: None, id: None });
    }
    Some(Imported { title: None, cards })
}

/// A Deckstats deck page: its data sits in a JSON script tag, a printing per entry.
fn deckstats_deck(page: &str) -> Option<Imported> {
    let start = page.find("data-page=\"app\"")?;
    let from = page.get(start..)?;
    let json = from.get(from.find('>')? + 1..)?;
    let json = json.get(..json.find("</script>")?)?;
    let v: Value = serde_json::from_str(json.trim()).ok()?;
    let props = v.get("props")?;
    let mut cards = Vec::new();
    for e in props.get("entries")?.as_array()? {
        if text(Some(e), "zone").is_some_and(|z| is_maybe_board(&z)) {
            continue;
        }
        let Some(name) = text(Some(e), "name") else { continue };
        let printing = e.get("printing");
        let set = text(printing, "set_abbr").map(|s| s.to_ascii_lowercase()).filter(|s| looks_like_set_code(s));
        let line = DeckLine {
            count: e.get("amount").and_then(Value::as_u64).map_or(1, clamp_count),
            name,
            number: set.as_ref().and(text(printing, "collector_number")),
            set,
            id: text(printing, "scryfall_id").filter(|i| is_uuid(i)).map(|i| i.to_ascii_lowercase()),
        };
        push_merged(&mut cards, line);
    }
    Some(Imported { title: text(props.get("deck"), "name"), cards })
}

/// TappedOut's deck widget: the boards as HTML, a heading and a list of "2x Name" each.
fn tappedout_deck(v: &Value) -> Imported {
    let board = v.get("board").and_then(Value::as_str).unwrap_or_default();
    let mut cards = Vec::new();
    for section in board.split("<h3").skip(1) {
        let heading = html_text(section.split_once('>').map_or("", |(_, r)| r).split("</h3>").next().unwrap_or_default());
        if is_maybe_board(&heading) {
            continue;
        }
        for item in section.split("<li").skip(1).filter(|i| i.contains("tappedout-member")) {
            let inner = item.split_once('>').map_or("", |(_, r)| r);
            let count = inner.split_whitespace().next().and_then(|q| q.trim_end_matches(['x', 'X']).parse::<u64>().ok()).map_or(1, clamp_count);
            let name = inner
                .find("<a ")
                .and_then(|i| inner.get(i..))
                .and_then(|a| a.split_once('>'))
                .map(|(_, r)| html_text(r.split("</a>").next().unwrap_or_default()));
            let Some(name) = name.filter(|n| !n.is_empty()) else { continue };
            push_merged(&mut cards, DeckLine { count, name, set: None, number: None, id: None });
        }
    }
    Imported { title: text(Some(v), "title"), cards }
}

/// The number AetherHub knows a deck by, from its page.
fn aetherhub_deck_id(page: &str) -> Option<String> {
    page.match_indices("data-deckid=\"").find_map(|(i, m)| {
        let v = page.get(i + m.len()..)?;
        let v = v.get(..v.find('"')?)?;
        is_number(v).then(|| v.to_owned())
    })
}

/// AetherHub's deck JSON: entries with a quantity are cards, those without head a section.
fn aetherhub_deck(v: &Value) -> Imported {
    let mut cards = Vec::new();
    let mut skipping = false;
    for e in v.get("convertedDeck").and_then(Value::as_array).into_iter().flatten() {
        let name = text(Some(e), "name");
        match (e.get("quantity").and_then(Value::as_u64).filter(|q| *q > 0), name) {
            (None, Some(section)) => skipping = is_maybe_board(&section),
            (Some(q), Some(name)) if !skipping => {
                let set = text(Some(e), "set").map(|s| s.to_ascii_lowercase()).filter(|s| looks_like_set_code(s));
                let number = set.as_ref().and(text(Some(e), "number"));
                push_merged(&mut cards, DeckLine { count: clamp_count(q), name, set, number, id: None });
            }
            _ => {}
        }
    }
    Imported { title: None, cards }
}

/// A Cube Cobra cube: the mainboard, one line per card with Scryfall's id.
fn cubecobra_cube(v: &Value) -> Imported {
    let cards_value = v.get("cards");
    let board = cards_value.and_then(Value::as_array).or_else(|| cards_value.and_then(|c| c.get("mainboard")).and_then(Value::as_array));
    let mut cards = Vec::new();
    for c in board.into_iter().flatten() {
        let details = c.get("details");
        let id = text(Some(c), "cardID").or_else(|| text(details, "scryfall_id")).filter(|i| is_uuid(i)).map(|i| i.to_ascii_lowercase());
        let name = text(details, "name").or_else(|| text(Some(c), "custom_name")).or_else(|| text(Some(c), "name"));
        let Some(name) = name.or_else(|| id.as_ref().map(|i| format!("Card {i}"))) else { continue };
        let line =
            DeckLine { count: 1, name, set: text(details, "set").map(|s| s.to_ascii_lowercase()), number: text(details, "collector_number"), id };
        push_merged(&mut cards, line);
    }
    Imported { title: text(Some(v), "name"), cards }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    const BOLT: &str = "77c6fa74-5543-42ac-9ead-0e890b188e99";
    const RING: &str = "1499d0f3-0c76-4b1c-95fb-a1fa5d7d2e6e";

    #[test]
    fn detects_supported_links() {
        assert_eq!(detect("https://www.moxfield.com/decks/oEWXWHM5eEGMmopExLWRCA"), Some(Link::Moxfield("oEWXWHM5eEGMmopExLWRCA".into())));
        assert_eq!(detect(" moxfield.com/decks/a-b_c/primer \n"), Some(Link::Moxfield("a-b_c".into())));
        assert_eq!(detect("https://cubecobra.com/cube/list/vintagecube?view=spoiler"), Some(Link::CubeCobra("vintagecube".into())));
        assert_eq!(detect("https://cubecobra.com/cube/overview/1fdv1"), Some(Link::CubeCobra("1fdv1".into())));
        assert_eq!(detect("https://cubecobra.com/c/1fdv1"), Some(Link::CubeCobra("1fdv1".into())));
        assert_eq!(detect("https://cubecobra.com/cube/deck/abc"), None, "a drafted deck isn't a cube");
        assert_eq!(
            detect("https://scryfall.com/@someone/decks/3E3F8810-6143-4036-A5A7-9C9F07A5E2E3/"),
            Some(Link::ScryfallDeck("3e3f8810-6143-4036-a5a7-9c9f07a5e2e3".into()))
        );
        assert_eq!(
            detect("https://scryfall.com/search?as=grid&q=t%3Agoblin+cmc%3C%3D2&order=name"),
            Some(Link::ScryfallSearch { query: "t:goblin cmc<=2".into(), prints: false })
        );
        assert_eq!(
            detect("https://scryfall.com/card/sld/1494%E2%98%85/sol-ring"),
            Some(Link::ScryfallCard { set: "sld".into(), number: "1494\u{2605}".into() })
        );
        assert_eq!(detect("https://scryfall.com/search?q="), None);
        assert_eq!(detect("4 Lightning Bolt"), None);
        assert_eq!(detect("https://example.com/decks/x"), None);
        assert_eq!(detect("https://www.moxfield.com/decks/x\n4 Lightning Bolt"), None, "a list that mentions a link is still a list");
        assert!(looks_like_link(" https://archidekt.com/decks/1 "));
        assert!(!looks_like_link("4 Lightning Bolt"));
    }

    #[test]
    fn search_links_read_back_with_their_printings_choice() {
        for (q, prints) in [("t:goblin cmc<=2", false), ("o:\"draw a card\" & -t:land #50%", true), ("légendaire", false)] {
            let link = scryfall_search_link(q, prints);
            assert!(!link.contains(' ') && !link.contains('"'), "{link}");
            assert_eq!(detect(&link), Some(Link::ScryfallSearch { query: q.into(), prints }), "{link}");
        }
    }

    #[test]
    fn csv_handles_quotes_and_line_breaks() {
        let rows = csv_rows("\u{feff}a,b,c\r\n\"Ezuri, Renegade Leader\",\"say \"\"hi\"\"\",\"two\nlines\"\n\n1,,3", ',');
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1], vec!["Ezuri, Renegade Leader", "say \"hi\"", "two\nlines"]);
        assert_eq!(rows[2], vec!["1", "", "3"]);
    }

    #[test]
    fn reads_scryfall_deck_exports() {
        let csv = format!(
            "section,count,name,mana_cost,type,set,set_code,collector_number,scryfall_id\n\
             commanders,1,\"Atraxa, Praetors' Voice\",,,Commander,cm2,10,\n\
             mainboard,4,Lightning Bolt,{{R}},Instant,Magic 2010,M10,146,{BOLT}\n\
             maybeboard,1,Opt,,,,xln,65,\n\
             sideboard,2,Lightning Bolt,{{R}},Instant,Magic 2010,M10,146,{BOLT}\n"
        );
        let d = card_list_csv(&csv).unwrap();
        assert_eq!(d.cards.len(), 2, "maybeboard skipped, repeats merged");
        assert_eq!(d.cards[0].name, "Atraxa, Praetors' Voice");
        assert_eq!((d.cards[0].set.as_deref(), d.cards[0].number.as_deref(), &d.cards[0].id), (Some("cm2"), Some("10"), &None));
        assert_eq!((d.cards[1].count, d.cards[1].id.as_deref()), (6, Some(BOLT)));
        assert!(card_list_csv("count,set\n1,abc\n").is_none(), "no name column");
    }

    /// (count, name, set, number) of each card.
    fn summary(csv: &str) -> Vec<(u32, String, Option<String>, Option<String>)> {
        card_list_csv(csv).unwrap().cards.into_iter().map(|c| (c.count, c.name, c.set, c.number)).collect()
    }

    fn card(count: u32, name: &str, set: Option<&str>, number: Option<&str>) -> (u32, String, Option<String>, Option<String>) {
        (count, name.into(), set.map(Into::into), number.map(Into::into))
    }

    #[test]
    fn reads_card_list_exports() {
        // Moxfield collection export.
        let moxfield = "\"Count\",\"Tradelist Count\",\"Name\",\"Edition\",\"Condition\",\"Language\",\"Foil\",\"Tags\",\"Last Modified\",\"Collector Number\"\n\
                        \"2\",\"0\",\"Sol Ring\",\"c21\",\"Near Mint\",\"English\",\"\",\"\",\"2024-01-01\",\"263\"\n\
                        \"1\",\"0\",\"Sol Ring\",\"c21\",\"Near Mint\",\"English\",\"foil\",\"\",\"2024-01-01\",\"263\"\n";
        assert_eq!(summary(moxfield), vec![card(3, "Sol Ring", Some("c21"), Some("263"))], "foil and non-foil copies merge");
        // ManaBox, with a Scryfall id.
        let manabox = format!(
            "Name,Set code,Set name,Collector number,Foil,Rarity,Quantity,ManaBox ID,Scryfall ID\nLightning Bolt,M10,Magic 2010,146,normal,common,4,123,{BOLT}\n"
        );
        let d = card_list_csv(&manabox).unwrap();
        assert_eq!((d.cards[0].count, d.cards[0].set.as_deref(), d.cards[0].id.as_deref()), (4, Some("m10"), Some(BOLT)));
        // Deckbox: the edition is a full name, so it's left to Scryfall.
        let deckbox = "Count,Tradelist Count,Name,Edition,Card Number,Condition\n1,0,Black Lotus,Limited Edition Alpha,232,Good\n";
        assert_eq!(summary(deckbox), vec![card(1, "Black Lotus", None, None)]);
        // TCGplayer: the simple name, and the code over the set's name.
        let tcg = "Quantity,Name,Simple Name,Set,Card Number,Set Code\n1,Opt (Showcase),Opt,Ixalan,65,XLN\n";
        assert_eq!(summary(tcg), vec![card(1, "Opt", Some("xln"), Some("65"))]);
        // Cube Cobra: the set column holds codes; its maybeboard is left out.
        let cube = "name,CMC,Type,Color,Set,Collector Number,Rarity,Color Category,status,Finish,board,maybeboard\n\
                    Opt,1,Instant,U,xln,65,common,u,Owned,Non-foil,mainboard,false\n\
                    Ponder,1,Sorcery,U,lrw,79,common,u,Owned,Non-foil,maybeboard,true\n";
        assert_eq!(summary(cube), vec![card(1, "Opt", Some("xln"), Some("65"))]);
        // A spreadsheet saved with semicolons, counts like 4x, and an empty line.
        let semis = "Card Name;Qty;Set\nJace, the Mind Sculptor;2x;WWK\n\nBrainstorm;;\nForest;0;\n";
        assert_eq!(summary(semis), vec![card(2, "Jace, the Mind Sculptor", Some("wwk"), None), card(1, "Brainstorm", None, None)]);
        // A name column alone keeps commas in names.
        assert_eq!(summary("Name\nJace, the Mind Sculptor\n"), vec![card(1, "Jace, the Mind Sculptor", None, None)]);
        // Archidekt: categories mark the maybeboard.
        let archidekt = "Quantity,Name,Edition Code,Collector Number,Categories\n1,Opt,xln,65,Draw\n1,Ponder,lrw,79,Maybeboard\n";
        assert_eq!(summary(archidekt), vec![card(1, "Opt", Some("xln"), Some("65"))]);
    }

    #[test]
    fn deck_lists_arent_mistaken_for_csv() {
        for list in ["4 Lightning Bolt\n2 Counterspell", "1 Jace, the Mind Sculptor\n1 Opt", "Deck\n4 Opt", "", "\n\n"] {
            assert!(card_list_csv(list).is_none(), "{list:?}");
        }
    }

    #[test]
    fn reads_moxfield_v2_and_v3() {
        let entry = |q: u64, name: &str, set: &str, cn: &str, id: &str| json!({ "quantity": q, "card": { "name": name, "set": set, "cn": cn, "scryfall_id": id } });
        let v2 = json!({
            "name": "Burn",
            "commanders": { "Sol Ring": entry(1, "Sol Ring", "C21", "263", RING) },
            "mainboard": {
                "Lightning Bolt": entry(4, "Lightning Bolt", "m10", "146", BOLT),
                "Island": { "printingData": [entry(2, "Island", "unf", "240", ""), entry(3, "Island", "neo", "296", "")] }
            },
            "maybeboard": { "Opt": entry(1, "Opt", "xln", "65", "") },
            "tokens": [{ "name": "Goblin" }]
        });
        let d = moxfield_deck(&v2);
        assert_eq!(d.title.as_deref(), Some("Burn"));
        let names: Vec<(&str, u32)> = d.cards.iter().map(|c| (c.name.as_str(), c.count)).collect();
        assert_eq!(names, vec![("Sol Ring", 1), ("Island", 2), ("Island", 3), ("Lightning Bolt", 4)]);
        assert_eq!(d.cards[0].set.as_deref(), Some("c21"));
        assert_eq!(d.cards[0].id.as_deref(), Some(RING));
        assert_eq!(d.cards[1].id, None, "an empty id isn't kept");

        let v3 =
            json!({ "name": "Burn", "boards": { "mainboard": { "count": 4, "cards": { "x": entry(4, "Lightning Bolt", "m10", "146", BOLT) } } } });
        assert_eq!(moxfield_deck(&v3).cards.len(), 1);
    }

    #[test]
    fn reads_cube_cobra_cubes() {
        let v = json!({
            "name": "My Vintage Cube",
            "cards": {
                "mainboard": [
                    { "cardID": BOLT, "details": { "name": "Lightning Bolt", "set": "M10", "collector_number": "146" } },
                    { "cardID": BOLT },
                    { "cardID": RING },
                    { "cardID": "custom-card", "custom_name": "Homebrew" },
                    { "tags": [] }
                ],
                "maybeboard": [{ "cardID": RING }]
            }
        });
        let d = cubecobra_cube(&v);
        assert_eq!(d.title.as_deref(), Some("My Vintage Cube"));
        assert_eq!(d.cards.len(), 3);
        assert_eq!((d.cards[0].name.as_str(), d.cards[0].count, d.cards[0].set.as_deref()), ("Lightning Bolt", 2, Some("m10")));
        assert_eq!(d.cards[1].name, format!("Card {RING}"));
        assert_eq!((d.cards[2].name.as_str(), &d.cards[2].id), ("Homebrew", &None));
        let old = json!({ "cards": [{ "cardID": BOLT }] });
        assert_eq!(cubecobra_cube(&old).cards.len(), 1, "older exports have a flat card list");
    }

    struct Sites {
        asked: RefCell<Vec<String>>,
        status: u16,
    }

    impl Http for Sites {
        fn post_json(&self, _url: &str, _body: &Value) -> Result<Value, ScryfallError> {
            Ok(json!({ "data": [] }))
        }
        fn get_json(&self, _url: &str, _query: &[(&str, &str)]) -> Result<Option<Value>, ScryfallError> {
            Ok(None)
        }
        fn get_bytes(&self, _url: &str) -> Result<Vec<u8>, ScryfallError> {
            Ok(Vec::new())
        }
        fn send(&self, req: &Raw) -> Result<(u16, Vec<u8>), ScryfallError> {
            let (url, query) = (req.url, req.query);
            let method = if req.form.is_some() { "POST " } else { "" };
            let shown: Vec<String> = query.iter().map(|(k, v)| format!("{k}={v}")).collect();
            let headers: Vec<String> = req.headers.iter().map(|(k, v)| format!(" [{k}: {v}]")).collect();
            let sep = if shown.is_empty() { "" } else { "?" };
            self.asked.borrow_mut().push(format!("{method}{url}{sep}{}{}", shown.join("&"), headers.concat()));
            if self.status != 200 {
                return Ok((self.status, b"<html>Just a moment...</html>".to_vec()));
            }
            let page = |s: &str| Ok((200, s.as_bytes().to_vec()));
            if url == format!("{CUBECOBRA_USERS}me") {
                return page(CUBECOBRA_PROFILE);
            } else if url.starts_with(CUBECOBRA_USERS) {
                return page(r#"<script>window.reactProps = {"title":"404: Page not found","pageName":"ErrorPage"};</script>"#);
            } else if url.starts_with(MTGGOLDFISH_DECKS) {
                return page(GOLDFISH);
            } else if url.starts_with(DECKSTATS_DECKS) {
                return page(DECKSTATS);
            } else if url == format!("{AETHERHUB_DECKS}mono-red") {
                return page(r##"<a href="#embed" data-deckid="mono-red"></a><a class="mtgaExport" data-deckid="495763">"##);
            }
            let body = if url.starts_with(MOXFIELD_DECKS) {
                json!({ "name": "Burn", "mainboard": { "b": { "quantity": 4, "card": { "name": "Lightning Bolt" } } } })
            } else if url.starts_with(CUBECOBRA_CUBES) {
                json!({ "name": "Cube", "cards": { "mainboard": [] } })
            } else if url.starts_with(ARCHIDEKT_DECKS) {
                json!({ "name": "Archie", "categories": [], "cards": [{ "quantity": 1, "categories": [], "card": { "oracleCard": { "name": "Opt" } } }] })
            } else if url.starts_with(TAPPEDOUT_WIDGET) {
                json!({ "title": "Tapped", "board": TAPPEDOUT_BOARD })
            } else if url.starts_with(AETHERHUB_JSON) {
                json!({ "convertedDeck": [{ "quantity": null, "name": "Deck" }, { "quantity": 2, "name": "Opt", "set": "XLN", "number": "65" }] })
            } else if url.ends_with("/cards/search") {
                let total = if query.iter().any(|(_, v)| *v == "t:goblin") { 3 } else { 5000 };
                json!({ "total_cards": total, "has_more": false, "data": [{ "id": BOLT, "name": "Goblin Guide", "set": "zen", "collector_number": "126" }] })
            } else {
                return page("section,count,name\nmainboard,2,Opt\n");
            };
            Ok((200, serde_json::to_vec(&body).unwrap()))
        }
    }

    fn client(status: u16) -> Client<Sites> {
        Client::with_http(Sites { asked: RefCell::new(Vec::new()), status }, "https://api.scryfall.com", None)
    }

    #[test]
    fn lines_without_a_printing_get_scryfalls() {
        let face = Face { name: "Opt".into(), set: "xln".into(), number: "65".into(), face: 0, image_url: String::new() };
        let line = |set: Option<&str>, id: Option<&str>| DeckLine {
            count: 1,
            name: "Opt".into(),
            set: set.map(str::to_owned),
            number: None,
            id: id.map(str::to_owned),
        };
        assert!(!names_printing(&line(None, None), &face), "a bare name leaves the printing to Scryfall");
        assert!(names_printing(&line(Some("XLN"), None), &face));
        assert!(names_printing(&line(None, Some("1b2c")), &face));
        assert!(!names_printing(&line(Some("uz"), None), &face), "a set Scryfall dropped didn't pick the printing");
        let e = entry_for(&face, "/cache/opt.png".into(), 2, true);
        assert_eq!((e.printing().as_deref(), e.copies, e.default_printing), (Some("XLN 65"), 2, true));
    }

    /// Scryfall's collection endpoint for a few cards, their tokens and the basics.
    struct Collection {
        posts: RefCell<Vec<Value>>,
        /// Searches asked for, by their q.
        searches: RefCell<Vec<String>>,
    }

    impl Http for Collection {
        fn post_json(&self, _url: &str, body: &Value) -> Result<Value, ScryfallError> {
            self.posts.borrow_mut().push(body.clone());
            let ids = body.get("identifiers").and_then(Value::as_array).cloned().unwrap_or_default();
            let part = |id: &str, component: &str, name: &str, type_line: &str| json!({ "id": id, "component": component, "name": name, "type_line": type_line });
            let card = |id: &str, name: &str, set: &str, number: &str, oracle: &str, parts: Value| {
                json!({ "id": id, "oracle_id": oracle, "name": name, "set": set, "collector_number": number,
                        "image_uris": { "png": format!("https://img/{set}/{number}.png") }, "all_parts": parts })
            };
            let data: Vec<Value> = ids
                .iter()
                .filter_map(|i| {
                    let (set, number) = (i.get("set").and_then(Value::as_str), i.get("collector_number").and_then(Value::as_str));
                    Some(match (i.get("id").and_then(Value::as_str), set, number, i.get("name").and_then(Value::as_str)) {
                        (_, Some("m13"), Some("180"), _) => card(
                            "thragtusk",
                            "Thragtusk",
                            "m13",
                            "180",
                            "o-tusk",
                            json!([
                                part("thragtusk", "combo_piece", "Thragtusk", "Creature — Beast"),
                                part("beast-a", "token", "Beast", "Token Creature — Beast"),
                            ]),
                        ),
                        (_, Some("ala"), Some("9"), _) => card(
                            "elspeth",
                            "Elspeth, Knight-Errant",
                            "ala",
                            "9",
                            "o-elspeth",
                            json!([
                                part("emblem", "combo_piece", "Elspeth, Knight-Errant Emblem", "Emblem — Elspeth"),
                                part("soldier", "token", "Soldier", "Token Creature — Soldier"),
                                part("other", "combo_piece", "Some Other Card", "Creature — Human"),
                            ]),
                        ),
                        (_, Some("c21"), Some("263"), _) => card("sol", "Sol Ring", "c21", "263", "o-sol", json!([])),
                        (_, Some("m19"), Some("1"), _) => card(
                            "beast-maker",
                            "Beast Maker",
                            "m19",
                            "1",
                            "o-maker",
                            json!([part("beast-b", "token", "Beast", "Token Creature — Beast"),]),
                        ),
                        (Some("beast-a"), ..) => card("beast-a", "Beast", "tm13", "8", "o-beast", json!([])),
                        (Some("beast-b"), ..) => card("beast-b", "Beast", "tm19", "12", "o-beast", json!([])),
                        (Some("emblem"), ..) => card("emblem", "Elspeth, Knight-Errant Emblem", "tala", "1", "o-emblem", json!([])),
                        (Some("soldier"), ..) => card("soldier", "Soldier", "tala", "2", "o-soldier", json!([])),
                        (_, _, _, Some(name)) => card(name, name, "xln", "1", name, json!([])),
                        _ => return None,
                    })
                })
                .collect();
            Ok(json!({ "data": data }))
        }
        fn get_json(&self, _url: &str, _query: &[(&str, &str)]) -> Result<Option<Value>, ScryfallError> {
            Ok(None)
        }
        fn get_bytes(&self, url: &str) -> Result<Vec<u8>, ScryfallError> {
            Ok(url.as_bytes().to_vec())
        }
        fn send(&self, req: &Raw) -> Result<(u16, Vec<u8>), ScryfallError> {
            if !req.url.ends_with("/cards/search") {
                return Ok((404, Vec::new()));
            }
            let q = req.query.iter().find(|(k, _)| *k == "q").map_or("", |(_, v)| *v);
            self.searches.borrow_mut().push(q.to_owned());
            // Opt's first printing, in Invasion.
            let opt = json!({ "id": "opt-inv", "name": "Opt", "set": "inv", "set_name": "Invasion", "collector_number": "64",
                              "released_at": "2000-10-02", "image_uris": { "png": "https://img/inv/64.png" } });
            Ok((200, serde_json::to_vec(&json!({ "data": [opt], "total_cards": 1, "has_more": false })).unwrap_or_default()))
        }
    }

    fn collection_client(name: &str) -> (Client<Collection>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("mtgpp-import-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let http = Collection { posts: RefCell::new(Vec::new()), searches: RefCell::new(Vec::new()) };
        (Client::with_http(http, "https://api", Some(dir.clone())), dir)
    }

    #[test]
    fn basic_lands_can_be_left_out() {
        for name in ["Island", " plains ", "Snow-Covered Forest", "WASTES"] {
            assert!(is_basic_land(name), "{name}");
        }
        for name in ["Snow-Covered Lands", "Islandwalk", "Dryad Arbor", "Prairie Stream", "Snow-Covered"] {
            assert!(!is_basic_land(name), "{name}");
        }
        let (mut c, dir) = collection_client("basics");
        let list = "4 Opt\n10 Island\n2 Snow-Covered Island\n1 Sol Ring";
        let skip = GatherOptions { skip_basics: true, ..Default::default() };
        let got = gather(list, skip.clone(), &mut c, &mut |_, _| {}, &|| false).unwrap();
        let names: Vec<&str> = got.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Opt", "Sol Ring"]);
        assert_eq!(got.basics_skipped, 12, "copies count");
        let got = gather(list, GatherOptions::default(), &mut c, &mut |_, _| {}, &|| false).unwrap();
        assert_eq!((got.entries.len(), got.basics_skipped), (4, 0), "kept when not asked to skip");
        let e = gather("20 Island", skip, &mut c, &mut |_, _| {}, &|| false).unwrap_err();
        assert!(e.0.contains("only has basic lands"), "{e}");
        // Cards you own come out too, copy by copy.
        let owned = crate::collection::Collection::parse("3 Opt\n1 Sol Ring").ok();
        let opts = GatherOptions { skip_basics: true, owned: owned.clone(), ..Default::default() };
        let got = gather(list, opts, &mut c, &mut |_, _| {}, &|| false).unwrap();
        let names: Vec<(&str, u32)> = got.entries.iter().map(|e| (e.name.as_str(), e.copies)).collect();
        assert_eq!((names, got.owned_skipped), (vec![("Opt", 1)], 4));
        let e = gather("2 Opt", GatherOptions { owned, ..Default::default() }, &mut c, &mut |_, _| {}, &|| false).unwrap_err();
        assert!(e.0.contains("You own every card"), "{e}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn printings_follow_the_choice_where_the_list_leaves_it_open() {
        use crate::scryfall::{Prefer, PrintingChoice};
        let (mut c, dir) = collection_client("prefer");
        let list = "4 Opt\n1 Sol Ring (C21) 263";
        // Scryfall's choice: no searching.
        gather(list, GatherOptions::default(), &mut c, &mut |_, _| {}, &|| false).unwrap();
        assert!(c.http_ref().searches.borrow().is_empty());
        let printing = PrintingChoice { prefer: Prefer::Oldest, regular_frame: true };
        let got = gather(list, GatherOptions { printing, ..Default::default() }, &mut c, &mut |_, _| {}, &|| false).unwrap();
        let printings: Vec<(&str, Option<&str>, u32)> = got.entries.iter().map(|e| (e.name.as_str(), e.set.as_deref(), e.copies)).collect();
        // Opt in its oldest printing; Sol Ring in the one the list named.
        assert_eq!(printings, [("Opt", Some("inv"), 4), ("Sol Ring", Some("c21"), 1)]);
        assert!(got.entries.first().is_some_and(|e| e.default_printing), "still the list's to choose");
        let searches = c.http_ref().searches.borrow().clone();
        assert_eq!(searches.len(), 1, "one search for the lot");
        let q = &searches[0];
        assert!(q.starts_with("(!\"Opt\")") && q.contains("prefer:oldest") && q.contains("-border:borderless"), "{q}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tokens_come_one_of_each_and_only_once() {
        let (mut c, dir) = collection_client("tokens");
        let entry = |name: &str, set: &str, number: &str| CardEntry {
            name: name.into(),
            image: format!("/{set}-{number}.png").into(),
            copies: 4,
            set: Some(set.into()),
            number: Some(number.into()),
            default_printing: false,
            token: false,
            playtest: None,
        };
        let mut cards = vec![
            entry("Thragtusk", "m13", "180"),
            entry("Elspeth, Knight-Errant", "ala", "9"),
            entry("Sol Ring", "c21", "263"),
            entry("Beast Maker", "m19", "1"),
            CardEntry::from_image(std::path::Path::new("/art/custom.png")),
        ];
        let tokens = gather_tokens(&cards, &mut c, &mut |_, _| {}, &|| false).unwrap();
        let got: Vec<(&str, &str, u32, bool)> = tokens.iter().map(|t| (t.name.as_str(), t.set.as_deref().unwrap_or(""), t.copies, t.token)).collect();
        assert_eq!(
            got,
            [("Beast", "tm13", 1, true), ("Elspeth, Knight-Errant Emblem", "tala", 1, true), ("Soldier", "tala", 1, true)],
            "both Beasts are the same token; cards an emblem mentions aren't pieces"
        );
        assert!(tokens.iter().all(|t| t.image.is_file()), "images downloaded");
        // Asked again with the tokens in the list: nothing new.
        cards.extend(tokens);
        assert!(gather_tokens(&cards, &mut c, &mut |_, _| {}, &|| false).unwrap().is_empty());
        let posts = c.http_ref().posts.borrow();
        let first = posts.first().and_then(|p| p.get("identifiers")).and_then(Value::as_array).map_or(0, Vec::len);
        assert_eq!(first, 4, "tokens and custom images aren't looked up");
        drop(posts);
        let e = gather_tokens(&[CardEntry::from_image(std::path::Path::new("/a.png"))], &mut c, &mut |_, _| {}, &|| false).unwrap_err();
        assert!(e.0.contains("didn\u{2019}t come from Scryfall") || e.0.contains("came from Scryfall"), "{e}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reads_cube_cobra_profiles() {
        assert_eq!(
            detect("https://cubecobra.com/user/view/0f1e2d3c-4b5a-4968-8776-655443322110"),
            Some(Link::CubeCobraUser("0f1e2d3c-4b5a-4968-8776-655443322110".into()))
        );
        let p = cubecobra_profile_page(CUBECOBRA_PROFILE).unwrap();
        assert_eq!(p.name.as_deref(), Some("cubefan"));
        assert!(!p.more, "an undefined lastKey means no more pages");
        assert_eq!(p.cubes.len(), 2, "a cube with an unusable id is left out");
        let bus = &p.cubes[0];
        assert_eq!((bus.name.as_str(), bus.cards, bus.category.as_str()), ("Peasant Cube", 450, "Pauper"));
        assert_eq!(bus.link(), "https://cubecobra.com/cube/overview/2b7c9e41-5d3a-4f86-9c12-7e5a0b3d8f64");
        assert_eq!(bus.art_url().as_deref(), Some("https://cards.scryfall.io/art_crop/front/9/a/9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d.jpg"));
        assert_eq!((p.cubes[1].name.as_str(), p.cubes[1].art.as_deref()), ("Untitled cube", None));
        assert_eq!(detect(&bus.link()), Some(Link::CubeCobra(bus.id.clone())), "a listed cube imports like any cube link");

        // Fetching a profile says which cubes to import instead.
        let mut c = client(200);
        let e = fetch(&Link::CubeCobraUser("me".into()), &mut c, &mut |_| {}).unwrap_err();
        assert!(e.0.starts_with("That\u{2019}s cubefan\u{2019}s Cube Cobra profile, not a cube."), "{e}");
        assert!(e.0.contains("Peasant Cube (450 cards)  https://cubecobra.com/cube/overview/2b7c9e41"), "{e}");
        let e = fetch(&Link::CubeCobraUser("nobody".into()), &mut c, &mut |_| {}).unwrap_err();
        assert_eq!(e.0, "That Cube Cobra profile wasn't found. Check the link.");
        let e = cubecobra_profile(&mut client(403), "me").unwrap_err();
        assert!(e.0.starts_with("Cube Cobra didn't let the app read this profile."), "{e}");
        let none = CubeProfile { name: None, cubes: Vec::new(), more: false };
        assert_eq!(profile_message(&none), "That\u{2019}s a Cube Cobra profile, and it has no public cubes. Paste a link to a cube instead.");
    }

    #[test]
    fn script_objects_read_as_json() {
        let v = js_object(r#"{"a":undefined,"b":[undefined,"undefined {"],"c":"\"}"} trailing"#).unwrap();
        assert_eq!(v, json!({ "a": null, "b": [null, "undefined {"], "c": "\"}" }));
        assert_eq!(js_object("{\"a\":"), None, "a cut-off object isn't read");
    }

    #[test]
    fn fetches_each_site() {
        let mut c = client(200);
        let mut said = Vec::new();
        let d = fetch(&Link::Moxfield("abc".into()), &mut c, &mut |s| said.push(s)).unwrap();
        assert_eq!((d.title.as_deref(), d.cards.len()), (Some("Burn"), 1));
        assert_eq!(said, vec!["Downloading the Moxfield deck"]);
        let d = fetch(&Link::ScryfallDeck(BOLT.into()), &mut c, &mut |_| {}).unwrap();
        assert_eq!(d.cards[0].count, 2);
        let d = fetch(&Link::ScryfallSearch { query: "t:goblin".into(), prints: false }, &mut c, &mut |_| {}).unwrap();
        assert_eq!(d.cards[0].id.as_deref(), Some(BOLT));
        let d = fetch(&Link::ScryfallCard { set: "lea".into(), number: "161".into() }, &mut c, &mut |_| {}).unwrap();
        assert_eq!(d.cards[0].name, "LEA 161");
        assert_eq!(
            *c.http_ref().asked.borrow(),
            vec![
                format!("{MOXFIELD_DECKS}abc"),
                format!("{SCRYFALL_DECKS}{BOLT}/export/csv"),
                "https://api.scryfall.com/cards/search?q=t:goblin&unique=cards&order=name".to_owned()
            ]
        );
        let e = fetch(&Link::CubeCobra("x".into()), &mut c, &mut |_| {}).unwrap_err();
        assert_eq!(e.0, "The Cube Cobra cube has no cards in it.");
        let e = fetch(&Link::ScryfallSearch { query: "t:creature".into(), prints: false }, &mut c, &mut |_| {}).unwrap_err();
        assert!(e.0.starts_with("That search finds 5000 cards."), "{e}");
    }

    #[test]
    fn explains_refusals() {
        let e = fetch(&Link::Moxfield("abc".into()), &mut client(403), &mut |_| {}).unwrap_err();
        assert_eq!(e.0, MOXFIELD_REFUSED);
        let e = fetch(&Link::CubeCobra("x".into()), &mut client(404), &mut |_| {}).unwrap_err();
        assert!(e.0.starts_with("That Cube Cobra cube wasn't found"));
        let e = fetch(&Link::ScryfallDeck(BOLT.into()), &mut client(500), &mut |_| {}).unwrap_err();
        assert_eq!(e.0, "Scryfall answered with an error (500). Try again in a little while.");
    }

    /// Shaped like the script MTGGoldfish's deck page loads: escaped HTML for a deck table.
    const GOLDFISH: &str = r#" (function() {
  var elem = document.getElementById('x');
  elem.innerHTML = '<div class=\'deck-table-container\'>\n<table class=\'deck-view-deck-table\'>\n<tr class=\'deck-category-header deck-maindeck-summary-header\'>\n<th colspan=\'4\'>\nMaindeck (61)\n<\/th>\n<\/tr>\n<tr class=\'deck-category-header\'>\n<th colspan=\'4\'>\nCommander\n<\/th>\n<\/tr>\n<tr data-card-name=\'Kraum, Ludevic&#39;s Opus\' data-card-quantity=\'1\' data-card-uuid=\'x\'>\n<td class=\'text-end\'>\n1\n<\/td>\n<td class=\'\'>\n<span class=\'card_id card_name\'><a data-card-id=\"Kraum, Ludevic&#39;s Opus &lt;Barnabas Tharmr&gt; [FCA]\" href=\"/price/x\">Kraum, Ludevic&#39;s Opus<\/a><\/span>\n<\/td>\n<\/tr>\n<tr class=\'deck-category-header\'>\n<th colspan=\'4\'>\nLands\n(60)\n<\/th>\n<\/tr>\n<tr data-card-name=\'Island\' data-card-quantity=\'60\'>\n<td>60<\/td>\n<td><span><a data-card-id=\"Island &lt;285&gt; [PRM-ARENA]\">Island<\/a><\/span><\/td>\n<\/tr>\n<tr class=\'deck-category-header\'>\n<th colspan=\'4\'>\nMaybeboard\n<\/th>\n<\/tr>\n<tr data-card-name=\'Opt\' data-card-quantity=\'1\'>\n<td>1<\/td>\n<\/tr>\n<tr class=\'deck-category-header\'>\n<th colspan=\'4\'>\n62 Cards Total\n<\/th>\n<\/tr>\n<\/table>\n<\/div>';
})();"#;

    /// Shaped like a Cube Cobra profile page: a script object, with `undefined`s that JSON lacks.
    const CUBECOBRA_PROFILE: &str = r#"<html><script>window.dataLayer = [];</script><script nonce="x">window.reactProps = {"owner":{"about":"Cube {nights} \"undefined\" here","cubes":[],"username":"cubefan"},"cubes":[
 {"id":"2b7c9e41-5d3a-4f86-9c12-7e5a0b3d8f64","shortId":"","name":"Peasant Cube","cardCount":450,"categoryOverride":"Pauper","image":{"id":"9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d","uri":"x"},"extra":undefined},
 {"id":"6c5d4e3f-2a1b-4c0d-9e8f-7a6b5c4d3e2f","shortId":undefined,"name":"  ","cardCount":360,"categoryOverride":"","image":{"id":"not a card"}},
 {"id":"bad id!","name":"Skipped","cardCount":1}
],"lastKey":undefined,"followersCount":0};</script></body></html>"#;

    /// Shaped like a Deckstats deck page: the deck's data in a JSON script tag.
    const DECKSTATS: &str = r#"<!DOCTYPE html><html><head><script>window.__APP_BASE__ = "";</script></head><body>
<script data-page="app" type="application/json">{"component":"Deck","props":{"deck":{"name":"Three Friends"},"entries":[
 {"zone":"commander","amount":1,"name":"Vial Smasher the Fierce","is_commander":true,"printing":{"set_abbr":"DSC","collector_number":"239","scryfall_id":"0d2e5a8a-7c5d-4c3e-9a6b-1f0e2d3c4b5a"}},
 {"zone":"main","amount":4,"name":"Ad Nauseam","printing":{"set_abbr":"2XM","collector_number":"76","scryfall_id":"not-an-id"}},
 {"zone":"sideboard","amount":1,"name":"Obosh, the Preypiercer","comment":"!Companion"},
 {"zone":"maybeboard","amount":1,"name":"Opt"}
]},"url":"/decks/1/2-x","version":"abc"}</script></body></html>"#;

    /// Shaped like TappedOut's deck widget board.
    const TAPPEDOUT_BOARD: &str = r#"<div class="tappedout-board-col">
    <h3>Sideboard</h3>
    <ul class="tappedout-boardlist">
        <li class="tappedout-member" id="tappedout-boardContainer-obosh">
            1x
<span class="card-type-creature"><a rel="popover" class="card-link" href="http://tappedout.net/mtg-card/obosh/" data-card-alt="MTG Card: Obosh, the Preypiercer">Obosh, the Preypiercer</a><span class="screen hide image-box"></span></span>
        </li>
    </ul>
    <h3 class="tappedout-margin;">Commander</h3>
    <ul class="tappedout-boardlist">
        <li class="tappedout-member" id="tappedout-boardContainer-kraum">
            1x
<span><a rel="popover" class="card-link" href="http://tappedout.net/mtg-card/kraum/">Kraum, Ludevic&#x27;s Opus</a></span>
        </li>
    </ul>
    <h3 class="tappedout-margin;">Land (5)</h3>
    <ul class="tappedout-boardlist">
        <li class="tappedout-member" id="tappedout-boardContainer-snow-covered-island">
            5x
<span><a rel="popover" class="card-link" href="http://tappedout.net/mtg-card/snow-covered-island/">Snow-Covered Island</a></span>
        </li>
    </ul>
    <h3>Maybeboard</h3>
    <ul class="tappedout-boardlist">
        <li class="tappedout-member" id="tappedout-boardContainer-opt">
            1x
<span><a class="card-link" href="http://tappedout.net/mtg-card/opt/">Opt</a></span>
        </li>
    </ul>
</div>"#;

    fn names(d: &Imported) -> Vec<(u32, &str, Option<&str>)> {
        d.cards.iter().map(|c| (c.count, c.name.as_str(), c.set.as_deref())).collect()
    }

    #[test]
    fn detects_more_deck_sites() {
        assert_eq!(detect("https://archidekt.com/decks/1365846/3-amigos"), Some(Link::Archidekt("1365846".into())));
        assert_eq!(detect("https://www.mtggoldfish.com/deck/3935836#paper"), Some(Link::MtgGoldfish("3935836".into())));
        assert_eq!(detect("https://www.mtggoldfish.com/deck/download/3935836"), Some(Link::MtgGoldfish("3935836".into())));
        assert_eq!(detect("https://www.mtggoldfish.com/archetype/modern-burn"), None);
        assert_eq!(
            detect("https://deckstats.net/decks/30198/2034245--mtg-parser-3-amigos/en"),
            Some(Link::Deckstats { user: "30198".into(), deck: "2034245--mtg-parser-3-amigos".into() })
        );
        assert_eq!(detect("https://deckstats.net/decks/30198/"), None);
        assert_eq!(detect("https://tappedout.net/mtg-decks/mtg-parser-3-amigos/"), Some(Link::TappedOut("mtg-parser-3-amigos".into())));
        assert_eq!(detect("https://tappedout.net/mtg-decks/search/"), None);
        assert_eq!(detect("https://aetherhub.com/Deck/mtg-parser-3-amigos"), Some(Link::AetherHub("mtg-parser-3-amigos".into())));
        assert_eq!(detect("https://aetherhub.com/Deck/Public/495763"), Some(Link::AetherHub("Public/495763".into())));
        assert_eq!(detect("https://aetherhub.com/Decks/Standard"), None);
    }

    #[test]
    fn reads_mtggoldfish_tables() {
        let d = mtggoldfish_deck(GOLDFISH).unwrap();
        assert_eq!(names(&d), vec![(1, "Kraum, Ludevic's Opus", Some("fca")), (60, "Island", None)], "maybeboard left out");
        assert!(mtggoldfish_deck("<html>Just a moment...</html>").is_none());
    }

    #[test]
    fn reads_deckstats_pages() {
        let d = deckstats_deck(DECKSTATS).unwrap();
        assert_eq!(d.title.as_deref(), Some("Three Friends"));
        assert_eq!(names(&d), vec![(1, "Vial Smasher the Fierce", Some("dsc")), (4, "Ad Nauseam", Some("2xm")), (1, "Obosh, the Preypiercer", None)]);
        assert_eq!(d.cards[0].id.as_deref(), Some("0d2e5a8a-7c5d-4c3e-9a6b-1f0e2d3c4b5a"));
        assert_eq!((d.cards[1].number.as_deref(), &d.cards[1].id), (Some("76"), &None));
        assert!(deckstats_deck("<html></html>").is_none());
    }

    #[test]
    fn reads_tappedout_boards() {
        let d = tappedout_deck(&json!({ "title": "3 Amigos", "board": TAPPEDOUT_BOARD }));
        assert_eq!(d.title.as_deref(), Some("3 Amigos"));
        assert_eq!(names(&d), vec![(1, "Obosh, the Preypiercer", None), (1, "Kraum, Ludevic's Opus", None), (5, "Snow-Covered Island", None)]);
    }

    #[test]
    fn reads_aetherhub_and_archidekt() {
        assert_eq!(aetherhub_deck_id(r#"<a data-deckid="mtg-x"></a> <a data-deckid="495763">"#).as_deref(), Some("495763"));
        let v = json!({ "convertedDeck": [
            { "quantity": null, "name": "Commander", "set": "", "number": "" },
            { "quantity": 1, "name": "Kraum, Ludevic's Opus", "set": "CMR", "number": "523" },
            { "quantity": null, "name": "", "set": "", "number": "" },
            { "quantity": null, "name": "Maybeboard" },
            { "quantity": 1, "name": "Opt", "set": "XLN", "number": "65" },
            { "quantity": null, "name": "Sideboard" },
            { "quantity": 2, "name": "Duress", "set": "", "number": "" }
        ]});
        let d = aetherhub_deck(&v);
        assert_eq!(names(&d), vec![(1, "Kraum, Ludevic's Opus", Some("cmr")), (2, "Duress", None)]);
        assert_eq!(d.cards[0].number.as_deref(), Some("523"));
        let v = json!({
            "name": "3 Amigos",
            "categories": [
                { "name": "Commander", "includedInDeck": true }, { "name": "Land", "includedInDeck": true },
                { "name": "Sideboard", "includedInDeck": false }, { "name": "Maybeboard", "includedInDeck": false }
            ],
            "cards": [
                { "quantity": 1, "categories": ["Commander"], "card": { "oracleCard": { "name": "Kraum, Ludevic's Opus" }, "edition": { "editioncode": "cmr" }, "collectorNumber": "523" } },
                { "quantity": 5, "categories": ["Land"], "card": { "oracleCard": { "name": "Snow-Covered Island" }, "edition": { "editioncode": "khm" }, "collectorNumber": "277" } },
                { "quantity": 1, "categories": ["Sideboard"], "card": { "oracleCard": { "name": "Duress" } } },
                { "quantity": 1, "categories": ["Maybeboard"], "card": { "oracleCard": { "name": "Opt" } } },
                { "quantity": 1, "categories": [], "card": { "oracleCard": { "name": "Sol Ring" } } }
            ]
        });
        let d = archidekt_deck(&v);
        assert_eq!(d.title.as_deref(), Some("3 Amigos"));
        assert_eq!(
            names(&d),
            vec![(1, "Kraum, Ludevic's Opus", Some("cmr")), (5, "Snow-Covered Island", Some("khm")), (1, "Duress", None), (1, "Sol Ring", None)]
        );
    }

    #[test]
    fn fetches_more_deck_sites() {
        let mut c = client(200);
        let get = |c: &mut Client<Sites>, url: &str| fetch(&detect(url).unwrap(), c, &mut |_| {}).unwrap();
        assert_eq!(get(&mut c, "https://archidekt.com/decks/12/x").title.as_deref(), Some("Archie"));
        assert_eq!(get(&mut c, "https://www.mtggoldfish.com/deck/3935836").cards.len(), 2);
        assert_eq!(get(&mut c, "https://deckstats.net/decks/1/2-x/en").title.as_deref(), Some("Three Friends"));
        assert_eq!(get(&mut c, "https://tappedout.net/mtg-decks/three/").cards.len(), 3);
        assert_eq!(get(&mut c, "https://aetherhub.com/Deck/mono-red").cards[0].count, 2);
        assert_eq!(
            *c.http_ref().asked.borrow(),
            vec![
                format!("{ARCHIDEKT_DECKS}12/"),
                format!("{MTGGOLDFISH_DECKS}?id=3935836 [X-Requested-With: XMLHttpRequest]"),
                format!("{DECKSTATS_DECKS}1/2-x"),
                format!("POST {TAPPEDOUT_WIDGET}?deck=three&cols=1"),
                format!("{AETHERHUB_DECKS}mono-red"),
                format!("{AETHERHUB_JSON}?deckId=495763&langId=0&simple=False"),
            ]
        );
        // Turned away by Cloudflare: say what to do instead.
        let e = fetch(&Link::MtgGoldfish("1".into()), &mut client(403), &mut |_| {}).unwrap_err();
        assert!(e.0.starts_with("MTGGoldfish didn't let the app download this deck. On the deck's page, use MTGGoldfish's export"), "{e}");
        let e = fetch(&Link::TappedOut("x".into()), &mut client(404), &mut |_| {}).unwrap_err();
        assert_eq!(e.0, "That TappedOut deck wasn't found. Check the link, and that the deck is public.");
    }

    #[test]
    fn html_helpers() {
        assert_eq!(
            html_unescape("Kraum, Ludevic&#39;s &amp; &#x27;Opus&#X27; &lt;b&gt; &bogus; & done &#99999999;"),
            "Kraum, Ludevic's & 'Opus' <b> &bogus; & done &#99999999;"
        );
        assert_eq!(html_text("<td>\n  4\n</td><a>Opt</a>"), "4 Opt");
        assert_eq!(html_attr(r#"<tr data-card-name='A &amp; B' data-card-quantity="2">"#, "data-card-name").as_deref(), Some("A & B"));
        assert_eq!(html_attr(r#"<tr xdata-card-name='no' data-card-name='yes'>"#, "data-card-name").as_deref(), Some("yes"));
        assert_eq!(html_attr("<tr data-card-name=bare>", "data-card-name"), None);
    }
}
