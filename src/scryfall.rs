//! Card images from Scryfall (https://scryfall.com/docs/api), cached on disk.
//!
//! Deck lines are looked up in batches of up to 75 with the collection endpoint; names it
//! doesn't know are retried one at a time with fuzzy matching. Requests are spaced out as
//! Scryfall asks, and every image is downloaded only once.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::deck::DeckLine;
use crate::paths;

pub const API: &str = "https://api.scryfall.com";
const USER_AGENT: &str = concat!("MTGProxyPrinter/", env!("CARGO_PKG_VERSION"));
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

/// What a deck line resolved to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub line: usize,
    pub faces: Vec<Face>,
}

/// The HTTP calls the client needs, so tests can stand in for the network.
pub trait Http {
    fn post_json(&self, url: &str, body: &Value) -> Result<Value, ScryfallError>;
    /// None for 404.
    fn get_json(&self, url: &str, query: &[(&str, &str)]) -> Result<Option<Value>, ScryfallError>;
    fn get_bytes(&self, url: &str) -> Result<Vec<u8>, ScryfallError>;
}

pub struct UreqHttp {
    agent: ureq::Agent,
}

impl UreqHttp {
    // ring keeps the build free of cmake and aws-lc. Rustls deprecates it only because it lacks
    // post-quantum key exchange, which downloading public card images doesn't need.
    #[allow(deprecated)]
    pub fn new() -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::Rustls)
            .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .build();
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            .user_agent(USER_AGENT)
            .timeout_global(Some(Duration::from_secs(60)))
            .http_status_as_error(false)
            .build();
        Self { agent: config.into() }
    }

    fn check(resp: ureq::http::Response<ureq::Body>, url: &str) -> Result<Option<ureq::http::Response<ureq::Body>>, ScryfallError> {
        let status = resp.status().as_u16();
        match status {
            200..=299 => Ok(Some(resp)),
            404 => Ok(None),
            429 => Err(ScryfallError("Scryfall asked us to slow down. Wait a minute and try again.".into())),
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
    ScryfallError(format!("Couldn't reach Scryfall: {e}. Check the internet connection."))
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
}

/// The identifier the collection endpoint wants for a deck line.
pub fn identifier(line: &DeckLine) -> Value {
    match (&line.set, &line.number) {
        (Some(set), Some(number)) => json!({ "set": set, "collector_number": number }),
        (Some(set), None) => json!({ "name": front_name(&line.name), "set": set }),
        _ => json!({ "name": front_name(&line.name) }),
    }
}

/// "Brazen Borrower // Petty Theft" is found as "Brazen Borrower".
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

pub struct Client<H: Http> {
    http: H,
    api: String,
    cache: Option<PathBuf>,
    last: Option<Instant>,
}

impl Client<UreqHttp> {
    pub fn new() -> Self {
        Self::with_http(UreqHttp::new(), API, paths::cache_dir().map(|d| d.join("scryfall")))
    }
}

impl Default for Client<UreqHttp> {
    fn default() -> Self {
        Self::new()
    }
}

impl<H: Http> Client<H> {
    pub fn with_http(http: H, api: &str, cache: Option<PathBuf>) -> Self {
        Self { http, api: api.trim_end_matches('/').to_owned(), cache, last: None }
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
        let mut found: Vec<Found> = Vec::new();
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
                match data.iter().find(|c| matches(c, line)).map(faces) {
                    Some(f) if !f.is_empty() => found.push(Found { line: i, faces: f }),
                    _ => missing.push(i),
                }
            }
        }
        // Retry the misses with fuzzy matching, which forgives typos and partial names.
        let mut still_missing = Vec::new();
        for i in missing {
            let Some(line) = lines.get(i) else { continue };
            self.pace();
            let mut query = vec![("fuzzy", front_name(&line.name))];
            if let Some(set) = &line.set {
                query.push(("set", set.as_str()));
            }
            let card = self.http.get_json(&format!("{}/cards/named", self.api), &query)?;
            match card.as_ref().map(faces) {
                Some(f) if !f.is_empty() => found.push(Found { line: i, faces: f }),
                _ => still_missing.push(i),
            }
        }
        progress(lines.len(), lines.len());
        found.sort_by_key(|f| f.line);
        Ok((found, still_missing))
    }

    /// The local file for a face, downloading it the first time.
    pub fn image(&mut self, face: &Face) -> Result<PathBuf, ScryfallError> {
        let dir = self.cache.clone().ok_or_else(|| ScryfallError("No cache folder: HOME isn't set.".into()))?;
        let path = dir.join(face.cache_name());
        if path.is_file() {
            return Ok(path);
        }
        self.pace();
        let bytes = self.http.get_bytes(&face.image_url)?;
        write_atomic(&path, &bytes).map_err(|e| ScryfallError(format!("Couldn't save {}: {e}", path.display())))?;
        Ok(path)
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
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
        json!({ "name": name, "set": set, "collector_number": number, "image_uris": { "png": format!("https://img/{set}/{number}.png") } })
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
    }

    #[test]
    fn resolves_batches_then_fuzzy_misses() {
        let deck = parse(
            "4 Lightning Bolt\n1 Sol Ring (C21) 263\n1 Brazen Borrower // Petty Theft\n1 Delver of Secrets\n2 Lightnig Helix\n1 Nonsense Card\n2 Lightning Bolt\n",
        );
        let mock = Mock { posts: RefCell::new(vec![]), gets: RefCell::new(vec![]) };
        let mut c = Client::with_http(mock, "https://api", None);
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
        let l = DeckLine { count: 1, name: "Sol Ring".into(), set: Some("c21".into()), number: Some("263".into()) };
        assert_eq!(identifier(&l), json!({ "set": "c21", "collector_number": "263" }));
        let l = DeckLine { count: 1, name: "Fire // Ice".into(), set: None, number: None };
        assert_eq!(identifier(&l), json!({ "name": "Fire" }));
    }

    #[test]
    fn images_are_cached() {
        let dir = std::env::temp_dir().join(format!("mtgpp-test-{}", std::process::id()));
        let mock = Mock { posts: RefCell::new(vec![]), gets: RefCell::new(vec![]) };
        let mut c = Client::with_http(mock, "https://api", Some(dir.clone()));
        let face = Face { name: "X".into(), set: "plst".into(), number: "M19/261★".into(), face: 1, image_url: "u".into() };
        let p = c.image(&face).unwrap();
        assert_eq!(p.file_name().unwrap(), "plst-M19_261_-1.png");
        assert_eq!(std::fs::read(&p).unwrap(), b"png");
        let _ = std::fs::remove_dir_all(dir);
    }
}
