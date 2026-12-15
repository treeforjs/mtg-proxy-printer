//! Card images from Scryfall (https://scryfall.com/docs/api), cached on disk.
//!
//! Deck lines are looked up in batches of up to 75 with the collection endpoint; names it
//! doesn't know are retried one at a time with fuzzy matching. Requests are spaced out as
//! Scryfall asks, and every image is downloaded only once. When Scryfall can't be reached, the
//! cards downloaded for offline use (see [`crate::offline`]) stand in for it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::deck::DeckLine;
use crate::paths;

pub const API: &str = "https://api.scryfall.com";
const USER_AGENT: &str = concat!("MagicCraft/", env!("CARGO_PKG_VERSION"));
const BATCH: usize = 75;
const SPACING: Duration = Duration::from_millis(100);

#[derive(Debug)]
pub struct ScryfallError(pub String);

impl std::fmt::Display for ScryfallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ScryfallError {}

/// How every message about a site that couldn't be reached ends.
const CHECK_CONNECTION: &str = "Check the internet connection.";

impl ScryfallError {
    /// The site never answered: no internet, or it's down. Not an answer that was an error.
    pub fn is_unreachable(&self) -> bool {
        is_unreachable_message(&self.0)
    }
}

/// Whether a message says a site couldn't be reached (see [`ScryfallError::is_unreachable`]).
pub fn is_unreachable_message(message: &str) -> bool {
    message.ends_with(CHECK_CONNECTION)
}

/// One printable face of a card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    pub name: String,
    pub set: String,
    pub number: String,
    /// 0 for the front.
    pub face: usize,
    pub image_url: String,
}

impl Face {
    /// File name in the image cache.
    pub fn cache_name(&self) -> String {
        let clean = |s: &str| s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect::<String>();
        format!("{}-{}-{}.png", clean(&self.set), clean(&self.number), self.face)
    }
}

/// Which printing to take of a card when a list doesn't say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PrintingChoice {
    pub prefer: Prefer,
    /// Only printings in a regular frame: no showcase, borderless, extended-art, full-art or
    /// inverted frames.
    pub regular_frame: bool,
}

/// Which of a card's printings comes first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Prefer {
    /// The one Scryfall picks: usually the newest in a regular frame.
    #[default]
    Scryfall,
    /// The first printing.
    Oldest,
    Newest,
}

impl Prefer {
    pub const ALL: [Prefer; 3] = [Prefer::Scryfall, Prefer::Oldest, Prefer::Newest];

    pub fn label(self) -> &'static str {
        match self {
            Prefer::Scryfall => "Scryfall's choice",
            Prefer::Oldest => "Oldest",
            Prefer::Newest => "Newest",
        }
    }
}

impl PrintingChoice {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The search terms that pick the printing.
    fn terms(&self) -> String {
        let mut t = vec!["game:paper"];
        match self.prefer {
            Prefer::Scryfall => {}
            Prefer::Oldest => t.push("prefer:oldest"),
            Prefer::Newest => t.push("prefer:newest"),
        }
        // Set releases rather than promos, The List's reprints, boxed drops like Secret Lair,
        // gold-bordered memorabilia or joke sets, which Scryfall's own choice passes over too.
        if self.prefer != Prefer::Scryfall {
            t.extend(["-is:promo", "-set:plst", "-st:box", "-st:memorabilia", "-st:funny"]);
        }
        if self.regular_frame {
            t.extend(["-is:showcase", "-border:borderless", "-frame:extendedart", "-is:fullart", "-frame:inverted"]);
        }
        t.join(" ")
    }
}

/// Searches are kept to about this many characters, well inside what Scryfall takes.
const SEARCH_LENGTH: usize = 700;

/// What a deck line resolved to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub line: usize,
    pub faces: Vec<Face>,
}

/// The card object of each deck line Scryfall knew, by line index, and the lines it didn't.
pub type LookedUp = (Vec<(usize, Value)>, Vec<usize>);

/// The HTTP calls the client needs, so tests can stand in for the network.
pub trait Http {
    fn post_json(&self, url: &str, body: &Value) -> Result<Value, ScryfallError>;
    /// None for 404.
    fn get_json(&self, url: &str, query: &[(&str, &str)]) -> Result<Option<Value>, ScryfallError>;
    fn get_bytes(&self, url: &str) -> Result<Vec<u8>, ScryfallError>;
    /// Any request, with the status left to the caller. Err only when it never got an answer.
    fn send(&self, req: &Raw) -> Result<(u16, Vec<u8>), ScryfallError>;
}

/// What JSON and CSV endpoints are asked for.
const ACCEPT_DATA: &str = "application/json, text/csv;q=0.9, */*;q=0.8";
/// What web pages are asked for.
pub const ACCEPT_PAGE: &str = "text/html, application/xhtml+xml;q=0.9, */*;q=0.8";

/// A request whose answer the caller reads itself: a deck site's page or export, say.
#[derive(Clone, Copy, Debug)]
pub struct Raw<'a> {
    pub url: &'a str,
    pub query: &'a [(&'a str, &'a str)],
    pub accept: &'a str,
    /// Extra headers some sites want, like X-Requested-With.
    pub headers: &'a [(&'a str, &'a str)],
    /// A form body to POST. None to GET.
    pub form: Option<&'a str>,
}

impl<'a> Raw<'a> {
    pub fn get(url: &'a str) -> Self {
        Raw { url, query: &[], accept: ACCEPT_DATA, headers: &[], form: None }
    }

    pub fn query(self, query: &'a [(&'a str, &'a str)]) -> Self {
        Raw { query, ..self }
    }

    pub fn page(self) -> Self {
        Raw { accept: ACCEPT_PAGE, ..self }
    }

    pub fn headers(self, headers: &'a [(&'a str, &'a str)]) -> Self {
        Raw { headers, ..self }
    }

    pub fn post_form(self, form: &'a str) -> Self {
        Raw { form: Some(form), ..self }
    }
}

pub struct UreqHttp {
    agent: ureq::Agent,
}

/// An HTTPS client that names the app, giving up after `timeout`. HTTP errors come back as
/// responses, for the caller to read.
// ring keeps the build free of cmake and aws-lc. Rustls deprecates it only because it lacks
// post-quantum key exchange, which downloading public card images doesn't need.
#[allow(deprecated)]
pub fn https_agent(timeout: Duration) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder().tls_config(tls).user_agent(USER_AGENT).timeout_global(Some(timeout)).http_status_as_error(false).build().into()
}

impl UreqHttp {
    pub fn new() -> Self {
        Self { agent: https_agent(Duration::from_secs(60)) }
    }

    fn check(resp: ureq::http::Response<ureq::Body>, url: &str) -> Result<Option<ureq::http::Response<ureq::Body>>, ScryfallError> {
        let status = resp.status().as_u16();
        match status {
            200..=299 => Ok(Some(resp)),
            404 => Ok(None),
            429 => Err(slow_down()),
            _ => {
                let mut resp = resp;
                let detail = resp
                    .body_mut()
                    .read_json::<Value>()
                    .ok()
                    .and_then(|v| v.get("details").and_then(Value::as_str).map(str::to_owned))
                    .unwrap_or_default();
                Err(ScryfallError(format!("Scryfall answered {status} for {url}. {detail}").trim_end().to_owned()))
            }
        }
    }
}

impl Default for UreqHttp {
    fn default() -> Self {
        Self::new()
    }
}

fn net_error(e: ureq::Error) -> ScryfallError {
    ScryfallError(format!("Couldn't reach Scryfall: {e}. {CHECK_CONNECTION}"))
}

/// "moxfield.com" from "https://api.moxfield.com/v2/…", for messages.
pub fn site_of(url: &str) -> &str {
    let host = url.split_once("://").map_or(url, |(_, rest)| rest).split(['/', '?', '#']).next().unwrap_or("");
    match host.rmatch_indices('.').nth(1) {
        Some((i, _)) => host.get(i + 1..).unwrap_or(host),
        None => host,
    }
}

impl Http for UreqHttp {
    fn post_json(&self, url: &str, body: &Value) -> Result<Value, ScryfallError> {
        let resp = self.agent.post(url).header("Accept", "application/json;q=0.9,*/*;q=0.8").send_json(body).map_err(net_error)?;
        let Some(mut resp) = Self::check(resp, url)? else { return Err(ScryfallError(format!("Scryfall has no {url}"))) };
        resp.body_mut().read_json().map_err(net_error)
    }

    fn get_json(&self, url: &str, query: &[(&str, &str)]) -> Result<Option<Value>, ScryfallError> {
        let mut req = self.agent.get(url).header("Accept", "application/json;q=0.9,*/*;q=0.8");
        for (k, v) in query {
            req = req.query(*k, *v);
        }
        let resp = req.call().map_err(net_error)?;
        match Self::check(resp, url)? {
            Some(mut r) => r.body_mut().read_json().map(Some).map_err(net_error),
            None => Ok(None),
        }
    }

    fn get_bytes(&self, url: &str) -> Result<Vec<u8>, ScryfallError> {
        let resp = self.agent.get(url).call().map_err(net_error)?;
        let Some(mut resp) = Self::check(resp, url)? else { return Err(ScryfallError(format!("Image not found: {url}"))) };
        resp.body_mut().with_config().limit(20 * 1024 * 1024).read_to_vec().map_err(net_error)
    }

    fn send(&self, r: &Raw) -> Result<(u16, Vec<u8>), ScryfallError> {
        let unreachable = |e: ureq::Error| ScryfallError(format!("Couldn't reach {}: {e}. {CHECK_CONNECTION}", site_of(r.url)));
        let resp = match r.form {
            None => {
                let mut req = self.agent.get(r.url).header("Accept", r.accept);
                for (k, v) in r.query {
                    req = req.query(*k, *v);
                }
                for (k, v) in r.headers {
                    req = req.header(*k, *v);
                }
                req.call()
            }
            Some(form) => {
                let mut req = self.agent.post(r.url).header("Accept", r.accept).header("Content-Type", "application/x-www-form-urlencoded");
                for (k, v) in r.query {
                    req = req.query(*k, *v);
                }
                for (k, v) in r.headers {
                    req = req.header(*k, *v);
                }
                req.send(form)
            }
        };
        let mut resp = resp.map_err(unreachable)?;
        let status = resp.status().as_u16();
        let body = resp.body_mut().with_config().limit(32 * 1024 * 1024).read_to_vec().map_err(unreachable)?;
        Ok((status, body))
    }
}

/// Whether Scryfall could know `s` as a set code: 3 to 6 letters and digits. Anything else in an
/// identifier makes Scryfall refuse the whole batch.
pub fn is_set_code(s: &str) -> bool {
    (3..=6).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric())
}

/// The identifier the collection endpoint wants for a deck line.
pub fn identifier(line: &DeckLine) -> Value {
    if let Some(id) = &line.id {
        return json!({ "id": id });
    }
    let set = line.set.as_ref().filter(|s| is_set_code(s));
    let number = line.number.as_ref().filter(|n| !n.trim().is_empty() && n.len() <= 16);
    match (set, number) {
        (Some(set), Some(number)) => json!({ "set": set, "collector_number": number }),
        (Some(set), None) => json!({ "name": front_name(&line.name), "set": set }),
        _ => json!({ "name": front_name(&line.name) }),
    }
}

/// "Brazen Borrower // Petty Theft" is found as "Brazen Borrower".
/// A card's name to look it up by: its front face's, in lower case.
pub fn name_key(name: &str) -> String {
    front_name(name).to_lowercase()
}

fn front_name(name: &str) -> &str {
    name.split(" // ").next().unwrap_or(name).trim()
}

fn same_name(a: &str, b: &str) -> bool {
    front_name(a).eq_ignore_ascii_case(front_name(b))
}

fn str_field<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Does this card from Scryfall answer this deck line?
pub fn matches(card: &Value, line: &DeckLine) -> bool {
    if let Some(id) = &line.id {
        return str_field(card, "id").eq_ignore_ascii_case(id);
    }
    let set_ok = line.set.as_deref().is_none_or(|s| str_field(card, "set").eq_ignore_ascii_case(s));
    match &line.number {
        Some(n) => set_ok && str_field(card, "collector_number").eq_ignore_ascii_case(n),
        None => set_ok && same_name(str_field(card, "name"), &line.name),
    }
}

/// The printable faces of a card object, front first.
pub fn faces(card: &Value) -> Vec<Face> {
    let (set, number) = (str_field(card, "set").to_owned(), str_field(card, "collector_number").to_owned());
    let png = |v: &Value| v.get("image_uris").and_then(|u| u.get("png").or_else(|| u.get("large"))).and_then(Value::as_str).map(str::to_owned);
    if let Some(url) = png(card) {
        return vec![Face { name: str_field(card, "name").to_owned(), set, number, face: 0, image_url: url }];
    }
    card.get("card_faces")
        .and_then(Value::as_array)
        .map(|fs| {
            fs.iter()
                .enumerate()
                .filter_map(|(i, f)| {
                    Some(Face { name: str_field(f, "name").to_owned(), set: set.clone(), number: number.clone(), face: i, image_url: png(f)? })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// What a card's `all_parts` calls the pieces it makes, and the type lines that mark a piece
/// to print rather than another card it mentions.
const PIECE_COMPONENTS: [&str; 2] = ["token", "combo_piece"];
const PIECE_TYPES: [&str; 4] = ["Token", "Emblem", "Dungeon", "Card"];

/// The Scryfall ids of the tokens, emblems, dungeons and markers (the Monarch, the Ring…) a
/// card makes, from its `all_parts`.
pub fn pieces(card: &Value) -> Vec<String> {
    let own = str_field(card, "id");
    card.get("all_parts")
        .and_then(Value::as_array)
        .map(|parts| {
            parts
                .iter()
                .filter(|p| PIECE_COMPONENTS.contains(&str_field(p, "component")))
                .filter(|p| PIECE_TYPES.iter().any(|t| str_field(p, "type_line").starts_with(t)))
                .map(|p| str_field(p, "id").to_owned())
                .filter(|id| !id.is_empty() && id != own)
                .collect()
        })
        .unwrap_or_default()
}

/// Scryfall's standard card back, in the same format as card images.
pub const CARD_BACK_URL: &str = "https://backs.scryfall.io/png/0/a/0aeebaf5-8c7d-4636-9e82-8c27447861f7.png";
pub const CARD_BACK_FILE: &str = "card-back-0aeebaf5.png";

/// A card in search results.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchCard {
    pub id: String,
    pub name: String,
    pub set: String,
    pub set_name: String,
    pub number: String,
    /// When the printing came out, as Scryfall writes it: "2009-07-17".
    pub released: String,
    /// A mid-size image of the front, for the results grid.
    pub preview_url: Option<String>,
    pub faces: Vec<Face>,
}

impl SearchCard {
    pub fn from_json(card: &Value) -> Option<Self> {
        let id = str_field(card, "id");
        if id.is_empty() {
            return None;
        }
        let normal = |v: &Value| {
            let uris = v.get("image_uris")?;
            uris.get("normal").or_else(|| uris.get("large")).or_else(|| uris.get("small")).and_then(Value::as_str).map(str::to_owned)
        };
        let preview_url = normal(card).or_else(|| card.get("card_faces").and_then(Value::as_array).and_then(|f| f.first()).and_then(normal));
        Some(Self {
            id: id.to_owned(),
            name: str_field(card, "name").to_owned(),
            set: str_field(card, "set").to_owned(),
            set_name: str_field(card, "set_name").to_owned(),
            number: str_field(card, "collector_number").to_owned(),
            released: str_field(card, "released_at").to_owned(),
            preview_url,
            faces: faces(card),
        })
    }

    /// "LEA 161".
    pub fn printing(&self) -> String {
        format!("{} {}", self.set.to_ascii_uppercase(), self.number)
    }

    /// The year it came out, when known.
    pub fn year(&self) -> Option<&str> {
        self.released.get(..4).filter(|y| y.chars().all(|c| c.is_ascii_digit()))
    }

    /// File name of the preview in the cache.
    pub fn preview_name(&self) -> String {
        let id: String = self.id.chars().filter(|c| c.is_ascii_hexdigit() || *c == '-').collect();
        format!("{id}.jpg")
    }
}

/// One page of search results.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchPage {
    pub cards: Vec<SearchCard>,
    /// Matches in all pages.
    pub total: usize,
    /// Where the next page is, if there is one.
    pub next: Option<String>,
    /// Parts of the query Scryfall ignored.
    pub warnings: Vec<String>,
    /// Scryfall couldn't be reached, so these are from the cards downloaded for offline use.
    pub offline: bool,
}

fn slow_down() -> ScryfallError {
    ScryfallError("Scryfall asked us to slow down. Wait a minute and try again.".into())
}

fn parse_search(status: u16, body: &[u8]) -> Result<SearchPage, ScryfallError> {
    let v: Option<Value> = serde_json::from_slice(body).ok();
    let details = v.as_ref().map(|v| str_field(v, "details").to_owned()).unwrap_or_default();
    match status {
        200 => {
            let v = v.ok_or_else(|| ScryfallError("Scryfall sent search results that couldn't be read.".into()))?;
            let cards = v.get("data").and_then(Value::as_array).map(|d| d.iter().filter_map(SearchCard::from_json).collect()).unwrap_or_default();
            let total = v.get("total_cards").and_then(Value::as_u64).map_or(0, |n| usize::try_from(n).unwrap_or(usize::MAX));
            let more = v.get("has_more").and_then(Value::as_bool).unwrap_or(false);
            let next = Some(str_field(&v, "next_page").to_owned()).filter(|n| more && !n.is_empty());
            let warnings = v
                .get("warnings")
                .and_then(Value::as_array)
                .map(|w| w.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                .unwrap_or_default();
            Ok(SearchPage { cards, total, next, warnings, offline: false })
        }
        // Scryfall answers a search that matches nothing with 404.
        404 => Ok(SearchPage::default()),
        400 | 422 => Err(ScryfallError(if details.is_empty() { "Scryfall didn't understand that search.".into() } else { details })),
        429 => Err(slow_down()),
        _ => Err(ScryfallError(format!("Scryfall answered {status} to the search. {details}").trim_end().to_owned())),
    }
}

/// A search results page from its JSON, as Scryfall sends it.
pub fn search_page(body: &[u8]) -> Result<SearchPage, ScryfallError> {
    parse_search(200, body)
}

/// Where search previews are kept.
pub fn previews_dir() -> Option<PathBuf> {
    paths::cache_dir().map(|d| d.join("scryfall").join("previews"))
}

/// Download `url` to `path`, replacing it in one step.
pub fn download_to(http: &impl Http, url: &str, path: &Path) -> Result<(), ScryfallError> {
    let bytes = http.get_bytes(url)?;
    write_atomic(path, &bytes).map_err(|e| ScryfallError(format!("Couldn't save {}: {e}", path.display())))
}

pub struct Client<H: Http> {
    http: H,
    api: String,
    cache: Option<PathBuf>,
    last: Option<Instant>,
    /// The cards downloaded for offline use, to fall back on when Scryfall can't be reached.
    offline: Option<crate::offline::Store>,
    /// What they hold, read the first time it's needed.
    index: Option<crate::offline::Index>,
    /// Something came from them rather than from Scryfall.
    used_offline: bool,
}

/// The standard card back, if it's been downloaded.
pub fn cached_card_back() -> Option<PathBuf> {
    paths::cache_dir().map(|d| d.join("scryfall").join(CARD_BACK_FILE)).filter(|p| p.is_file())
}

impl Client<UreqHttp> {
    pub fn new() -> Self {
        Self::with_http(UreqHttp::new(), API, paths::cache_dir().map(|d| d.join("scryfall"))).with_offline(crate::offline::Store::open())
    }
}

impl Default for Client<UreqHttp> {
    fn default() -> Self {
        Self::new()
    }
}

impl<H: Http> Client<H> {
    pub fn with_http(http: H, api: &str, cache: Option<PathBuf>) -> Self {
        Self { http, api: api.trim_end_matches('/').to_owned(), cache, last: None, offline: None, index: None, used_offline: false }
    }

    /// Fall back on the cards downloaded for offline use in `store` when Scryfall can't be
    /// reached.
    pub fn with_offline(mut self, store: Option<crate::offline::Store>) -> Self {
        self.offline = store;
        self.index = None;
        self
    }

    /// The HTTP client, for downloads that run several at once.
    pub fn http(&self) -> &H {
        &self.http
    }

    /// Scryfall's API, as asked: "https://api.scryfall.com".
    pub fn api(&self) -> &str {
        &self.api
    }

    /// Where downloaded images are cached.
    pub fn cache_dir(&self) -> Option<&Path> {
        self.cache.as_deref()
    }

    /// Whether anything so far came from the cards downloaded for offline use, Scryfall being
    /// out of reach.
    pub fn used_offline(&self) -> bool {
        self.used_offline
    }

    /// The cards downloaded for offline use, if there are any.
    pub fn offline_index(&mut self) -> Option<&crate::offline::Index> {
        if self.index.is_none() {
            self.index = self.offline.as_ref().map(crate::offline::Store::index);
        }
        self.index.as_ref().filter(|i| !i.is_empty())
    }

    /// `e`, unless it says Scryfall couldn't be reached and there are cards downloaded for
    /// offline use: then what `f` finds among them.
    fn or_offline<T>(&mut self, e: ScryfallError, f: impl FnOnce(&crate::offline::Index) -> Result<T, ScryfallError>) -> Result<T, ScryfallError> {
        if !e.is_unreachable() {
            return Err(e);
        }
        let found = match self.offline_index() {
            Some(index) => f(index),
            None => return Err(e),
        };
        self.used_offline = true;
        found
    }

    fn pace(&mut self) {
        if let Some(t) = self.last {
            let wait = SPACING.saturating_sub(t.elapsed());
            if !wait.is_zero() {
                std::thread::sleep(wait);
            }
        }
        self.last = Some(Instant::now());
    }

    /// Look up deck lines. Returns what was found (by line index) and the lines that weren't.
    pub fn resolve(&mut self, lines: &[DeckLine], mut progress: impl FnMut(usize, usize)) -> Result<(Vec<Found>, Vec<usize>), ScryfallError> {
        let (cards, missing) = match self.lookup(lines, &mut progress) {
            Ok(got) => got,
            Err(e) => return self.or_offline(e, |index| Ok(index.resolve(lines))),
        };
        let mut found = Vec::new();
        let mut still_missing = missing;
        for (i, card) in cards {
            match faces(&card) {
                f if !f.is_empty() => found.push(Found { line: i, faces: f }),
                _ => still_missing.push(i),
            }
        }
        still_missing.sort_unstable();
        Ok((found, still_missing))
    }

    /// The card object each deck line names, by line index, and the lines Scryfall didn't
    /// know: in batches of up to 75, then each miss on its own with fuzzy matching.
    pub fn lookup(&mut self, lines: &[DeckLine], progress: &mut dyn FnMut(usize, usize)) -> Result<LookedUp, ScryfallError> {
        let mut found: Vec<(usize, Value)> = Vec::new();
        let mut missing: Vec<usize> = Vec::new();
        let indices: Vec<usize> = (0..lines.len()).collect();
        for (batch_no, batch) in indices.chunks(BATCH).enumerate() {
            progress(batch_no * BATCH, lines.len());
            let mut ids: Vec<Value> = Vec::new();
            for &i in batch {
                if let Some(l) = lines.get(i) {
                    let id = identifier(l);
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
            }
            self.pace();
            let resp = self.http.post_json(&format!("{}/cards/collection", self.api), &json!({ "identifiers": ids }))?;
            let data = resp.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
            for &i in batch {
                let Some(line) = lines.get(i) else { continue };
                match data.iter().find(|c| matches(c, line) && !faces(c).is_empty()) {
                    Some(card) => found.push((i, card.clone())),
                    None => missing.push(i),
                }
            }
        }
        // Retry the misses with fuzzy matching, which forgives typos and partial names.
        let mut still_missing = Vec::new();
        for i in missing {
            let Some(line) = lines.get(i) else { continue };
            self.pace();
            let set = line.set.as_deref().filter(|s| is_set_code(s));
            let mut query = vec![("fuzzy", front_name(&line.name))];
            if let Some(set) = set {
                query.push(("set", set));
            }
            let mut card = self.http.get_json(&format!("{}/cards/named", self.api), &query)?;
            if card.is_none() && set.is_some() {
                // A set Scryfall doesn't know (a full set name, a typo): any printing beats none.
                self.pace();
                card = self.http.get_json(&format!("{}/cards/named", self.api), &[("fuzzy", front_name(&line.name))])?;
            }
            match card.filter(|c| !faces(c).is_empty()) {
                Some(c) => found.push((i, c)),
                None => still_missing.push(i),
            }
        }
        progress(lines.len(), lines.len());
        found.sort_by_key(|f| f.0);
        Ok((found, still_missing))
    }

    #[cfg(test)]
    pub(crate) fn http_ref(&self) -> &H {
        &self.http
    }

    /// Any GET, spaced out like every other request.
    pub fn get_raw(&mut self, url: &str, query: &[(&str, &str)]) -> Result<(u16, Vec<u8>), ScryfallError> {
        self.send(&Raw::get(url).query(query))
    }

    /// Any request, spaced out like every other.
    pub fn send(&mut self, req: &Raw) -> Result<(u16, Vec<u8>), ScryfallError> {
        self.pace();
        self.http.send(req)
    }

    /// The printing `choice` prefers of each card `names` names (front faces' names), by front
    /// name in lower case, a few searches for the lot. Cards no printing suits are left out.
    pub fn preferred(&mut self, names: &[String], choice: PrintingChoice) -> Result<HashMap<String, Vec<Face>>, ScryfallError> {
        match self.preferred_online(names, choice) {
            Err(e) => self.or_offline(e, |index| Ok(index.preferred(names, choice))),
            got => got,
        }
    }

    fn preferred_online(&mut self, names: &[String], choice: PrintingChoice) -> Result<HashMap<String, Vec<Face>>, ScryfallError> {
        let terms = choice.terms();
        // Exact names; a name with a quote mark in it can't go in one, so it keeps its printing.
        let mut exact: Vec<String> = names.iter().filter(|n| !n.contains('"')).map(|n| format!("!\"{}\"", front_name(n))).collect();
        exact.dedup();
        let mut batches: Vec<Vec<String>> = Vec::new();
        for e in exact {
            match batches.last_mut() {
                Some(b) if b.iter().map(|x| x.len() + 4).sum::<usize>() + e.len() < SEARCH_LENGTH => b.push(e),
                _ => batches.push(vec![e]),
            }
        }
        let mut out = HashMap::new();
        for b in batches {
            let query = format!("({}) {terms}", b.join(" or "));
            let (status, body) = self.get_raw(&format!("{}/cards/search", self.api), &[("q", &query), ("unique", "cards")])?;
            let mut page = parse_search(status, &body)?;
            loop {
                for card in &page.cards {
                    out.insert(name_key(&card.name), card.faces.clone());
                }
                match page.next.take() {
                    Some(next) => page = self.search_more(&next)?,
                    None => break,
                }
            }
        }
        Ok(out)
    }

    /// The first page of a search in Scryfall's syntax. `all_prints` lists every printing
    /// rather than one per card.
    pub fn search(&mut self, query: &str, all_prints: bool) -> Result<SearchPage, ScryfallError> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(SearchPage::default());
        }
        let unique = if all_prints { "prints" } else { "cards" };
        match self.get_raw(&format!("{}/cards/search", self.api), &[("q", q), ("unique", unique), ("order", "name")]) {
            Ok((status, body)) => parse_search(status, &body),
            Err(e) => self.or_offline(e, |index| Ok(index.search(q, all_prints))),
        }
    }

    /// Every card a search finds, as Scryfall describes them, a page after another: for
    /// downloading a whole set. `page` hears how many have come of how many.
    pub fn search_all(&mut self, query: &str, unique: &str, page: &mut dyn FnMut(usize, usize)) -> Result<Vec<Value>, ScryfallError> {
        let prefix = format!("{}/", self.api);
        let mut url = format!("{}/cards/search", self.api);
        let mut query: Vec<(&str, &str)> = vec![("q", query), ("unique", unique), ("order", "set")];
        let mut cards = Vec::new();
        loop {
            let (status, body) = self.get_raw(&url, &query)?;
            let v: Value = match status {
                200 => serde_json::from_slice(&body).map_err(|_| ScryfallError("Scryfall sent search results that couldn't be read.".into()))?,
                404 => return Ok(cards),
                _ => {
                    return Err(parse_search(status, &body)
                        .err()
                        .unwrap_or_else(|| ScryfallError(format!("Scryfall answered {status} to the search."))));
                }
            };
            cards.extend(v.get("data").and_then(Value::as_array).cloned().unwrap_or_default());
            let total = v.get("total_cards").and_then(Value::as_u64).map_or(cards.len(), |n| usize::try_from(n).unwrap_or(usize::MAX));
            page(cards.len(), total);
            let more = v.get("has_more").and_then(Value::as_bool).unwrap_or(false);
            match v.get("next_page").and_then(Value::as_str) {
                Some(next) if more && next.starts_with(&prefix) => {
                    url = next.to_owned();
                    query.clear();
                }
                Some(_) if more => return Err(ScryfallError("Scryfall pointed the next page somewhere unexpected.".into())),
                _ => return Ok(cards),
            }
        }
    }

    /// The page a previous page's `next` points at.
    pub fn search_more(&mut self, next: &str) -> Result<SearchPage, ScryfallError> {
        if !next.starts_with(&format!("{}/", self.api)) {
            return Err(ScryfallError("Scryfall pointed the next page somewhere unexpected.".into()));
        }
        let (status, body) = self.get_raw(next, &[])?;
        parse_search(status, &body)
    }

    /// Every printing of a card, newest first, a page at a time. `name` may be either face's.
    pub fn printings(&mut self, name: &str) -> Result<SearchPage, ScryfallError> {
        let name = name.trim();
        match self.printings_online(name) {
            Err(e) => self.or_offline(e, |index| index.printings(name)),
            got => got,
        }
    }

    fn printings_online(&mut self, name: &str) -> Result<SearchPage, ScryfallError> {
        let named = format!("{}/cards/named", self.api);
        let mut card = None;
        for mode in ["exact", "fuzzy"] {
            let (status, body) = self.get_raw(&named, &[(mode, name)])?;
            match status {
                200 => {
                    card = serde_json::from_slice::<Value>(&body).ok();
                    break;
                }
                404 => {}
                429 => return Err(slow_down()),
                s => return Err(ScryfallError(format!("Scryfall answered {s} when asked about {name}."))),
            }
        }
        let card = card.ok_or_else(|| ScryfallError(format!("Scryfall doesn\u{2019}t know a card called {name}.")))?;
        let prints = str_field(&card, "prints_search_uri");
        if !prints.starts_with(&format!("{}/", self.api)) {
            return Err(ScryfallError(format!("Scryfall didn\u{2019}t say where the printings of {name} are.")));
        }
        let (status, body) = self.get_raw(prints, &[])?;
        parse_search(status, &body)
    }

    /// Card objects for these identifiers, asked for in batches. Cards Scryfall doesn't know are
    /// left out.
    fn collection(&mut self, identifiers: &[Value]) -> Result<Vec<Value>, ScryfallError> {
        let mut out = Vec::new();
        for batch in identifiers.chunks(BATCH) {
            self.pace();
            let resp = self.http.post_json(&format!("{}/cards/collection", self.api), &json!({ "identifiers": batch }))?;
            out.extend(resp.get("data").and_then(Value::as_array).cloned().unwrap_or_default());
        }
        Ok(out)
    }

    /// The card objects with these Scryfall ids, each asked for once. Ones Scryfall doesn't know
    /// are left out.
    pub fn cards_by_id(&mut self, ids: &[String]) -> Result<Vec<Value>, ScryfallError> {
        let mut wanted: Vec<Value> = Vec::new();
        for id in ids {
            let id = json!({ "id": id });
            if !wanted.contains(&id) {
                wanted.push(id);
            }
        }
        self.collection(&wanted)
    }

    /// The card objects of these printings (set, collector number), each asked for once. Ones
    /// Scryfall doesn't know are left out.
    pub fn cards_at(&mut self, printings: &[(String, String)]) -> Result<Vec<Value>, ScryfallError> {
        let mut ids: Vec<Value> = Vec::new();
        for (set, number) in printings {
            let id = json!({ "set": set.to_lowercase(), "collector_number": number });
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        self.collection(&ids)
    }

    /// The tokens, emblems and the like that these printings (set, collector number) make: one
    /// of each, front first, in the order the cards name them.
    pub fn tokens_for(&mut self, printings: &[(String, String)]) -> Result<Vec<Vec<Face>>, ScryfallError> {
        match self.tokens_online(printings) {
            Err(e) => self.or_offline(e, |index| Ok(index.tokens_for(printings))),
            got => got,
        }
    }

    fn tokens_online(&mut self, printings: &[(String, String)]) -> Result<Vec<Vec<Face>>, ScryfallError> {
        let mut ids: Vec<Value> = Vec::new();
        for (set, number) in printings {
            let id = json!({ "set": set, "collector_number": number });
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        let mut wanted: Vec<Value> = Vec::new();
        for card in self.collection(&ids)? {
            for id in pieces(&card) {
                let id = json!({ "id": id });
                if !wanted.contains(&id) {
                    wanted.push(id);
                }
            }
        }
        // Different cards point at different printings of the same token: keep one of each.
        let mut seen: Vec<String> = Vec::new();
        let mut out = Vec::new();
        for token in self.collection(&wanted)? {
            let key = match str_field(&token, "oracle_id") {
                "" => format!("{}|{}", str_field(&token, "name"), str_field(&token, "type_line")),
                id => id.to_owned(),
            };
            let f = faces(&token);
            if !f.is_empty() && !seen.contains(&key) {
                seen.push(key);
                out.push(f);
            }
        }
        Ok(out)
    }

    /// The standard card back, downloading it the first time.
    pub fn card_back(&mut self) -> Result<PathBuf, ScryfallError> {
        let dir = self.cache.clone().ok_or_else(|| ScryfallError("No cache folder: HOME isn't set.".into()))?;
        let path = dir.join(CARD_BACK_FILE);
        if path.is_file() {
            return Ok(path);
        }
        if let Some(kept) = self.offline.as_ref().map(|s| s.images().join(CARD_BACK_FILE)).filter(|p| p.is_file()) {
            return Ok(if crate::offline::link_or_copy(&kept, &path).is_ok() { path } else { kept });
        }
        self.pace();
        let bytes = self.http.get_bytes(CARD_BACK_URL)?;
        write_atomic(&path, &bytes).map_err(|e| ScryfallError(format!("Couldn't save the card back: {e}")))?;
        Ok(path)
    }

    /// The local file for a face, downloading it the first time. One downloaded for offline use
    /// is linked into the cache (or copied), so a project never points into the downloads and
    /// removing them leaves it be.
    pub fn image(&mut self, face: &Face) -> Result<PathBuf, ScryfallError> {
        let dir = self.cache.clone().ok_or_else(|| ScryfallError("No cache folder: HOME isn't set.".into()))?;
        let path = dir.join(face.cache_name());
        if path.is_file() {
            return Ok(path);
        }
        if let Some(kept) = self.offline.as_ref().and_then(|s| s.image(face)) {
            return Ok(if crate::offline::link_or_copy(&kept, &path).is_ok() { path } else { kept });
        }
        self.pace();
        let bytes = match self.http.get_bytes(&face.image_url) {
            Ok(bytes) => bytes,
            Err(e) if e.is_unreachable() && self.offline_index().is_some() => {
                let printing = format!("{} {}", face.set.to_ascii_uppercase(), face.number);
                return Err(ScryfallError(format!(
                    "{} ({printing}) isn\u{2019}t downloaded for offline use, and Scryfall can\u{2019}t be reached.",
                    face.name
                )));
            }
            Err(e) => return Err(e),
        };
        write_atomic(&path, &bytes).map_err(|e| ScryfallError(format!("Couldn't save {}: {e}", path.display())))?;
        Ok(path)
    }
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::parse;
    use std::cell::RefCell;

    fn card(name: &str, set: &str, number: &str) -> Value {
        json!({
            "id": format!("{set}-{number}"), "name": name, "set": set, "collector_number": number,
            "image_uris": { "png": format!("https://img/{set}/{number}.png"), "normal": format!("https://img/{set}/{number}.jpg") }
        })
    }

    fn mock() -> Mock {
        Mock { posts: RefCell::new(vec![]), gets: RefCell::new(vec![]) }
    }

    #[test]
    fn search_pages_through_results() {
        let mut c = Client::with_http(mock(), "https://api", None);
        let page = c.search("  t:goblin ", false).unwrap();
        assert_eq!(page.total, 3);
        assert_eq!(page.cards.len(), 2, "cards without an id are dropped");
        assert_eq!(page.cards[0].printing(), "ZEN 125");
        assert_eq!(page.cards[0].preview_url.as_deref(), Some("https://img/zen/125.jpg"));
        assert_eq!(page.cards[1].preview_url.as_deref(), Some("https://img/51a.jpg"), "double-faced cards preview the front");
        assert_eq!(page.cards[1].faces.len(), 2);
        assert_eq!(page.warnings.len(), 1);
        let next = page.next.unwrap();
        let more = c.search_more(&next).unwrap();
        assert_eq!(more.cards[0].name, "Goblin Guide");
        assert_eq!(more.next, None);
        assert!(c.search_more("https://elsewhere.example/cards?page=2").is_err(), "paging stays on Scryfall");
        assert_eq!(c.http.gets.borrow()[0], "https://api/cards/search t:goblin");
    }

    #[test]
    fn printings_follow_scryfalls_list_of_prints() {
        let mut c = Client::with_http(mock(), "https://api", None);
        let page = c.printings(" Bolt ").unwrap();
        assert_eq!((page.total, page.cards.len()), (2, 2));
        assert_eq!((page.cards[0].printing(), page.cards[0].year()), ("M10 146".to_owned(), Some("2009")));
        assert_eq!(page.cards[1].year(), None, "no release date, no year");
        assert_eq!(
            *c.http.gets.borrow(),
            vec![
                "https://api/cards/named exact=Bolt",
                "https://api/cards/named fuzzy=Bolt",
                "https://api/cards/search?order=released&q=oracleid%3Ax&unique=prints"
            ],
            "an exact name first, then Scryfall's best guess"
        );
        let e = c.printings("Insectile Aberration").unwrap_err();
        assert_eq!(e.0, "Scryfall didn\u{2019}t say where the printings of Insectile Aberration are.", "the list stays on Scryfall");
        assert_eq!(c.printings("Nothing").unwrap_err().0, "Scryfall doesn\u{2019}t know a card called Nothing.");
    }

    #[test]
    fn search_without_matches_or_with_bad_syntax() {
        let mut c = Client::with_http(mock(), "https://api", None);
        assert_eq!(c.search("zzzz", true).unwrap(), SearchPage::default());
        assert_eq!(c.search("bad(", false).unwrap_err().0, "All of your terms were ignored.");
        assert_eq!(c.search("   ", false).unwrap(), SearchPage::default());
        assert_eq!(c.http.gets.borrow().len(), 2, "an empty search asks nothing");
    }

    #[test]
    fn ids_pick_exact_printings() {
        let l = DeckLine { count: 1, name: "Bolt".into(), id: Some("lea-161".into()), ..Default::default() };
        assert_eq!(identifier(&l), json!({ "id": "lea-161" }));
        assert!(matches(&card("Lightning Bolt", "lea", "161"), &l));
        assert!(!matches(&card("Lightning Bolt", "m10", "146"), &l));
    }

    #[test]
    fn sites_for_messages() {
        assert_eq!(site_of("https://api.moxfield.com/v2/decks/all/x"), "moxfield.com");
        assert_eq!(site_of("https://cubecobra.com/cube/api/cubeJSON/x"), "cubecobra.com");
        assert_eq!(site_of("localhost"), "localhost");
    }

    struct Mock {
        posts: RefCell<Vec<Value>>,
        gets: RefCell<Vec<String>>,
    }

    impl Http for Mock {
        fn post_json(&self, _url: &str, body: &Value) -> Result<Value, ScryfallError> {
            self.posts.borrow_mut().push(body.clone());
            Ok(json!({
                "data": [
                    card("Lightning Bolt", "lea", "161"),
                    card("Sol Ring", "c21", "263"),
                    {
                        "name": "Brazen Borrower // Petty Theft", "set": "eld", "collector_number": "39",
                        "image_uris": { "png": "https://img/eld/39.png" }
                    },
                    {
                        "name": "Delver of Secrets // Insectile Aberration", "set": "isd", "collector_number": "51",
                        "card_faces": [
                            { "name": "Delver of Secrets", "image_uris": { "png": "https://img/isd/51a.png" } },
                            { "name": "Insectile Aberration", "image_uris": { "png": "https://img/isd/51b.png" } }
                        ]
                    }
                ],
                "not_found": [{ "name": "Lightnig Helix" }, { "name": "Nonsense Card" }]
            }))
        }

        fn get_json(&self, _url: &str, query: &[(&str, &str)]) -> Result<Option<Value>, ScryfallError> {
            let name = query.first().map(|q| q.1).unwrap_or("");
            self.gets.borrow_mut().push(name.to_owned());
            Ok((name == "Lightnig Helix").then(|| card("Lightning Helix", "rav", "213")))
        }

        fn get_bytes(&self, _url: &str) -> Result<Vec<u8>, ScryfallError> {
            Ok(b"png".to_vec())
        }

        fn send(&self, req: &Raw) -> Result<(u16, Vec<u8>), ScryfallError> {
            let (url, query) = (req.url, req.query);
            if url.ends_with("/cards/named") {
                let (mode, name) = query.first().copied().unwrap_or_default();
                self.gets.borrow_mut().push(format!("{url} {mode}={name}"));
                let prints = match (mode, name) {
                    ("fuzzy", "Bolt") => "https://api/cards/search?order=released&q=oracleid%3Ax&unique=prints",
                    ("exact", "Insectile Aberration") => "https://elsewhere.example/cards/search",
                    _ => return Ok((404, br#"{"object":"error"}"#.to_vec())),
                };
                let body = json!({ "name": "Lightning Bolt", "prints_search_uri": prints });
                return Ok((200, serde_json::to_vec(&body).unwrap()));
            }
            if url.contains("oracleid") {
                self.gets.borrow_mut().push(url.to_owned());
                let mut m10 = card("Lightning Bolt", "m10", "146");
                m10["released_at"] = json!("2009-07-17");
                let body = json!({ "total_cards": 2, "has_more": false, "data": [m10, card("Lightning Bolt", "lea", "161")] });
                return Ok((200, serde_json::to_vec(&body).unwrap()));
            }
            let q = query.iter().find(|(k, _)| *k == "q").map_or("", |p| p.1);
            self.gets.borrow_mut().push(format!("{url} {q}"));
            let (status, body) = if url.ends_with("page=2") {
                (200, json!({ "total_cards": 3, "has_more": false, "data": [card("Goblin Guide", "zen", "126")] }))
            } else {
                match q {
                    "t:goblin" => (
                        200,
                        json!({
                            "total_cards": 3, "has_more": true, "next_page": "https://api/cards/search?page=2",
                            "warnings": ["Invalid expression \"x:y\" was ignored."],
                            "data": [
                                card("Goblin Bushwhacker", "zen", "125"),
                                {
                                    "id": "dfc", "name": "Delver of Secrets // Insectile Aberration", "set": "isd", "set_name": "Innistrad",
                                    "collector_number": "51",
                                    "card_faces": [
                                        { "name": "Delver of Secrets", "image_uris": { "png": "https://img/51a.png", "normal": "https://img/51a.jpg" } },
                                        { "name": "Insectile Aberration", "image_uris": { "png": "https://img/51b.png", "normal": "https://img/51b.jpg" } }
                                    ]
                                },
                                { "name": "No id" }
                            ]
                        }),
                    ),
                    "bad(" => (400, json!({ "object": "error", "details": "All of your terms were ignored." })),
                    _ => (404, json!({ "object": "error", "details": "Your query didn't match any cards." })),
                }
            };
            Ok((status, serde_json::to_vec(&body).unwrap()))
        }
    }

    #[test]
    fn resolves_batches_then_fuzzy_misses() {
        let deck = parse(
            "4 Lightning Bolt\n1 Sol Ring (C21) 263\n1 Brazen Borrower // Petty Theft\n1 Delver of Secrets\n2 Lightnig Helix\n1 Nonsense Card\n2 Lightning Bolt\n",
        );
        let mut c = Client::with_http(mock(), "https://api", None);
        let (found, missing) = c.resolve(&deck.cards, |_, _| {}).unwrap();
        assert_eq!(found.iter().map(|f| f.line).collect::<Vec<_>>(), vec![0, 1, 2, 3, 4, 6]);
        assert_eq!(missing, vec![5]);
        assert_eq!(found[3].faces.len(), 2, "double-faced cards print both faces");
        assert_eq!(found[4].faces[0].name, "Lightning Helix");
        let ids = c.http.posts.borrow()[0]["identifiers"].as_array().unwrap().len();
        assert_eq!(ids, 6, "repeated lines are asked for once");
        assert_eq!(*c.http.gets.borrow(), vec!["Lightnig Helix", "Nonsense Card"]);
    }

    #[test]
    fn identifiers_prefer_set_and_number() {
        let l = DeckLine { count: 1, name: "Sol Ring".into(), set: Some("c21".into()), number: Some("263".into()), id: None };
        assert_eq!(identifier(&l), json!({ "set": "c21", "collector_number": "263" }));
        let l = DeckLine { count: 1, name: "Fire // Ice".into(), set: None, number: None, id: None };
        assert_eq!(identifier(&l), json!({ "name": "Fire" }));
        // A code Scryfall can't have would make it refuse the whole batch.
        let l = DeckLine { count: 1, name: "Opt".into(), set: Some("uz".into()), number: Some("65".into()), id: None };
        assert_eq!(identifier(&l), json!({ "name": "Opt" }));
    }

    #[test]
    fn images_are_cached() {
        let dir = std::env::temp_dir().join(format!("mtgpp-test-{}", std::process::id()));
        let mut c = Client::with_http(mock(), "https://api", Some(dir.clone()));
        let face = Face { name: "X".into(), set: "plst".into(), number: "M19/261★".into(), face: 1, image_url: "u".into() };
        let p = c.image(&face).unwrap();
        assert_eq!(p.file_name().unwrap(), "plst-M19_261_-1.png");
        assert_eq!(std::fs::read(&p).unwrap(), b"png");
        let _ = std::fs::remove_dir_all(dir);
    }
}
