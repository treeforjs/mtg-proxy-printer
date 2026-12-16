//! The files the app saves, and how they're read and written: projects and designs, the
//! settings, the collection, the copies kept in case of a crash, the cut history, the cards
//! downloaded for offline use and the hardware checklist's results. `docs/file-format.md`
//! describes each of them.
//!
//! Every file says which version of its format it's in, as two numbers: `format`, the major
//! version, and `format_minor`. A file of an older major version is brought up to date one
//! version at a time, by the steps in [`STEPS`], before it's read. A newer major version is
//! refused, as what it says may not mean what this version would take it to. A newer minor
//! version only adds things an older version can do without, so it's read, and what it added
//! is kept to be written back (see [`Unknown`]).

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A version of a file's format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
}

impl std::fmt::Display for Version {
    /// "2", or "2.1" once there's a minor version.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.minor == 0 { write!(f, "{}", self.major) } else { write!(f, "{}.{}", self.major, self.minor) }
    }
}

/// The kinds of file the app saves, each with versions of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A project of cards (`.mtgproxy`) or a design (`.mcdesign`).
    Project,
    /// `settings.json`, the settings that belong to the computer.
    Settings,
    /// `collection.json`, the cards you own.
    Collection,
    /// A copy of a project with unsaved changes, kept in case of a crash.
    Recovery,
    /// `history.json`, the cuts and prints done.
    History,
    /// A set, cube or project's cards downloaded for offline use, in `offline/downloads`.
    Offline,
    /// `hardware-checklist.json`, what's been done and written down in the hardware checklist.
    Checklist,
}

impl Kind {
    /// The version this app writes.
    pub const fn current(self) -> Version {
        match self {
            Kind::Project => Version { major: 2, minor: 0 },
            Kind::Settings => Version { major: 1, minor: 1 },
            Kind::Collection | Kind::Recovery | Kind::History | Kind::Offline | Kind::Checklist => Version { major: 1, minor: 0 },
        }
    }
}

/// A step that brings a file of one major version up to the next.
pub struct Step {
    pub kind: Kind,
    /// The major version it starts from; it ends at the next.
    pub from: u32,
    pub run: fn(&mut Map<String, Value>),
}

/// Every step there is, for every kind of file. A file is brought up to date by each step from
/// its own version to the current one, in turn.
pub const STEPS: &[Step] = &[Step { kind: Kind::Project, from: 1, run: project_1_to_2 }];

/// Projects, format 1 to 2. Format 2 is format 1 as it was at the end, with `format_minor`
/// beside `format`, and every field means what it did. The one change: a textured-foil
/// project saved before there was a choice of foils named only how the foil went on, and the
/// foil is now named for itself.
fn project_1_to_2(doc: &mut Map<String, Value>) {
    if let Some(Value::String(foil)) = doc.get_mut("texture").and_then(|t| t.get_mut("foil")) {
        let named = match foil.as_str() {
            "laminate" => "holo-laminate",
            "stock" => "metallic-stock",
            "sticker" => "gold-mirror",
            _ => return,
        };
        *foil = named.to_owned();
    }
}

/// Why a file couldn't be read.
#[derive(Debug, PartialEq)]
pub enum Problem {
    /// A newer version of the app saved it, in a major version of the format this one can't read.
    Newer(Version),
    /// It isn't a file of this kind, or it's damaged.
    Unreadable(String),
}

impl Problem {
    /// What to tell you about `file`, a project or design that couldn't be opened.
    pub fn about(&self, file: &Path) -> String {
        match self {
            Problem::Newer(_) => format!("{} was saved by a newer version of MagicCraft. Update MagicCraft to open it.", file.display()),
            Problem::Unreadable(e) => format!("{} isn't a project file: {e}", file.display()),
        }
    }
}

impl From<serde_json::Error> for Problem {
    fn from(e: serde_json::Error) -> Self {
        Problem::Unreadable(e.to_string())
    }
}

/// The version a file says it's in: `format` and `format_minor`, 1 and 0 when it doesn't say,
/// as nothing saved before them did.
fn version_in(doc: &Map<String, Value>) -> Result<Version, Problem> {
    let number = |key: &str, missing: u32| match doc.get(key) {
        None => Ok(missing),
        Some(v) => v.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| Problem::Unreadable(format!("its {key} isn't a version number"))),
    };
    Ok(Version { major: number("format", 1)?, minor: number("format_minor", 0)? })
}

/// Read a file of `kind` from its JSON: an older version brought up to date first, a newer
/// minor version read with what it added kept. `T` is what the current version holds.
pub fn read<T: DeserializeOwned + Serialize>(kind: Kind, mut doc: Value) -> Result<(T, Unknown), Problem> {
    let Value::Object(map) = &mut doc else { return Err(Problem::Unreadable("it isn't a JSON object".into())) };
    let was = version_in(map)?;
    map.remove("format");
    map.remove("format_minor");
    let now = kind.current();
    if was.major > now.major {
        return Err(Problem::Newer(was));
    }
    for major in was.major..now.major {
        let step = STEPS
            .iter()
            .find(|s| s.kind == kind && s.from == major)
            .ok_or_else(|| Problem::Unreadable(format!("its format, {major}, is older than any this version reads")))?;
        (step.run)(map);
    }
    if was.major == now.major && was.minor > now.minor {
        let value = T::deserialize(&doc)?;
        let unknown = Unknown::between(&doc, &serde_json::to_value(&value)?);
        Ok((value, unknown))
    } else {
        Ok((serde_json::from_value(doc)?, Unknown::default()))
    }
}

/// A file as it's saved, its version first.
#[derive(Serialize)]
struct Versioned<'a, T> {
    format: u32,
    format_minor: u32,
    #[serde(flatten)]
    content: &'a T,
}

/// `value` as a file of `kind`, with its version and what `unknown` kept put back.
pub fn to_value<T: Serialize>(kind: Kind, value: &T, unknown: &Unknown) -> Result<Value, String> {
    let now = kind.current();
    let mut doc = serde_json::to_value(Versioned { format: now.major, format_minor: now.minor, content: value }).map_err(|e| e.to_string())?;
    unknown.put_back(&mut doc);
    Ok(doc)
}

/// The text of `value` saved as a file of `kind`, laid out with a line to each field when
/// `pretty`. Its fields are in the order `T` has them, unless `unknown` has any to put back.
pub fn to_text<T: Serialize>(kind: Kind, value: &T, unknown: &Unknown, pretty: bool) -> Result<String, String> {
    let now = kind.current();
    let text = if unknown.is_empty() {
        let doc = Versioned { format: now.major, format_minor: now.minor, content: value };
        if pretty { serde_json::to_string_pretty(&doc) } else { serde_json::to_string(&doc) }
    } else {
        let doc = to_value(kind, value, unknown)?;
        if pretty { serde_json::to_string_pretty(&doc) } else { serde_json::to_string(&doc) }
    };
    text.map_err(|e| e.to_string())
}

/// One step on the way to a field: a key, or the thing in a list with this `id`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum At {
    Key(String),
    Id(Value),
}

/// The fields of a file from a newer minor version that this version doesn't know, kept to be
/// written back when it's saved, each where it was: under the same keys, and in a list of
/// things with ids (a design's shapes, your materials), on the thing with the same id. A field
/// on a thing in a list without ids, such as a project's cards, can't be followed as the list
/// changes, and isn't kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unknown(Vec<(Vec<At>, String, Value)>);

impl Unknown {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// What `read` has that `known`, the same file read and written again, doesn't.
    fn between(read: &Value, known: &Value) -> Self {
        let mut out = Unknown::default();
        let mut path = Vec::new();
        out.collect(read, known, &mut path);
        out
    }

    fn collect(&mut self, read: &Value, known: &Value, path: &mut Vec<At>) {
        match (read, known) {
            (Value::Object(r), Value::Object(k)) => {
                for (key, v) in r {
                    match k.get(key) {
                        None => self.0.push((path.clone(), key.clone(), v.clone())),
                        Some(kv) => {
                            path.push(At::Key(key.clone()));
                            self.collect(v, kv, path);
                            path.pop();
                        }
                    }
                }
            }
            (Value::Array(r), Value::Array(k)) => {
                for (v, kv) in r.iter().zip(k) {
                    if let Some(id) = v.get("id").filter(|id| kv.get("id") == Some(*id)) {
                        path.push(At::Id(id.clone()));
                        self.collect(v, kv, path);
                        path.pop();
                    }
                }
            }
            _ => {}
        }
    }

    /// Put each field back where it was, if what it was on is still there and hasn't a field of
    /// that name already.
    fn put_back(&self, doc: &mut Value) {
        for (path, key, v) in &self.0 {
            let mut at = Some(&mut *doc);
            for step in path {
                at = at.and_then(|here| match step {
                    At::Key(k) => here.get_mut(k),
                    At::Id(id) => here.as_array_mut().and_then(|list| list.iter_mut().find(|e| e.get("id") == Some(id))),
                });
            }
            if let Some(Value::Object(m)) = at
                && !m.contains_key(key)
            {
                m.insert(key.clone(), v.clone());
            }
        }
    }
}

/// The version of the file at `bytes`, if it's a JSON object, whether or not it's one of ours.
fn version_of(bytes: &[u8]) -> Option<Version> {
    #[derive(Deserialize)]
    struct Versions {
        format: Option<u32>,
        format_minor: Option<u32>,
    }
    let v: Versions = serde_json::from_slice(bytes).ok()?;
    Some(Version { major: v.format.unwrap_or(1), minor: v.format_minor.unwrap_or(0) })
}

/// Where the file at `path`, of version `v`, is kept when it's saved over in another version:
/// beside it, as `NAME.format-1-backup.EXT`, or `NAME.format-1-backup-2.EXT` and on when there's
/// one already.
pub fn backup_path(path: &Path, v: Version) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let named = |n: u32| {
        let more = if n > 1 { format!("-{n}") } else { String::new() };
        path.with_file_name(format!("{stem}.format-{v}-backup{more}{ext}"))
    };
    (1..1000).map(named).find(|p| !p.exists()).unwrap_or_else(|| named(1000))
}

/// Save `bytes` as the file of `kind` at `path`, safely (see [`write_atomic`]). If the file
/// there is in another version of the format, it's copied beside it first (see
/// [`backup_path`]), so the version of the app that saved it can still open it; that copy is
/// returned.
pub fn save(path: &Path, kind: Kind, bytes: &[u8]) -> std::io::Result<Option<PathBuf>> {
    let kept = match std::fs::read(path) {
        Ok(old) => match version_of(&old).filter(|v| *v != kind.current()) {
            Some(v) => {
                let to = backup_path(path, v);
                write_atomic(&to, &old)?;
                Some(to)
            }
            None => None,
        },
        Err(_) => None,
    };
    write_atomic(path, bytes)?;
    Ok(kept)
}

/// Write `bytes` to `path` so that it's never left half written, whatever happens on the way:
/// into a new file in the same folder, which is flushed to the disk and then takes the place of
/// the old one, and the folder flushed so it stays there. A link is followed, to the file it
/// points to.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let linked = std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
    let path = if linked { std::fs::canonicalize(path)? } else { path.to_path_buf() };
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let written = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        if let Ok(was) = std::fs::metadata(&path) {
            f.set_permissions(was.permissions())?;
        }
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, &path)?;
        // Not every file system can flush a folder; the file itself is on the disk already.
        if let Ok(d) = std::fs::File::open(&dir) {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("magiccraft-fileformat-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    struct Thing {
        name: String,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        parts: Vec<Part>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        tags: Vec<Tag>,
    }

    #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    struct Part {
        id: u64,
        size: f64,
    }

    #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    struct Tag {
        word: String,
    }

    #[test]
    fn every_kind_has_a_step_from_each_older_major_version() {
        for kind in [Kind::Project, Kind::Settings, Kind::Collection, Kind::Recovery, Kind::History, Kind::Offline, Kind::Checklist] {
            for from in 1..kind.current().major {
                assert_eq!(STEPS.iter().filter(|s| s.kind == kind && s.from == from).count(), 1, "{kind:?} from {from}");
            }
        }
        assert!(STEPS.iter().all(|s| s.from >= 1 && s.from < s.kind.current().major), "no step past the current version");
    }

    #[test]
    fn projects_1_to_2_name_each_foil_for_itself() {
        for (was, now) in [("laminate", "holo-laminate"), ("stock", "metallic-stock"), ("sticker", "gold-mirror"), ("gold-mirror", "gold-mirror")] {
            let mut doc = json!({ "cards": [], "texture": { "foil": was, "pattern": "lines" } });
            if let Value::Object(m) = &mut doc {
                project_1_to_2(m);
            }
            assert_eq!(doc, json!({ "cards": [], "texture": { "foil": now, "pattern": "lines" } }));
        }
        // Everything else is left as it was.
        let mut doc = json!({ "cards": [{ "name": "Opt", "image": "opt.png", "copies": 1 }], "cut_lines": true, "two_sided_faces": true });
        let before = doc.clone();
        if let Value::Object(m) = &mut doc {
            project_1_to_2(m);
        }
        assert_eq!(doc, before);
        // And an old textured-foil project reads as the foil it was.
        let (p, _) = read::<crate::project::Project>(Kind::Project, json!({ "format": 1, "texture": { "foil": "sticker" } })).unwrap();
        assert_eq!(p.texture.map(|t| t.foil), Some(crate::texture::Foil::GoldMirror));
    }

    #[test]
    fn versions_are_written_first_and_read_back() {
        let thing = Thing { name: "Box".into(), ..Thing::default() };
        let text = to_text(Kind::Project, &thing, &Unknown::default(), true).unwrap();
        assert!(text.starts_with("{\n  \"format\": 2,\n  \"format_minor\": 0,\n  \"name\": \"Box\""), "{text}");
        let doc: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(read::<Thing>(Kind::Project, doc).unwrap(), (thing.clone(), Unknown::default()));
        // A file that doesn't say is the first version.
        let (old, _) = read::<Thing>(Kind::Settings, json!({ "name": "Box" })).unwrap();
        assert_eq!(old, thing);
        assert_eq!(to_text(Kind::Collection, &thing, &Unknown::default(), false).unwrap(), r#"{"format":1,"format_minor":0,"name":"Box"}"#);
    }

    #[test]
    fn newer_major_versions_are_refused_and_anything_else_unreadable_says_so() {
        let newer = read::<Thing>(Kind::Project, json!({ "format": 3, "format_minor": 1, "name": "Box" }));
        assert_eq!(newer, Err(Problem::Newer(Version { major: 3, minor: 1 })));
        let said = newer.unwrap_err().about(Path::new("/decks/Box.mtgproxy"));
        assert_eq!(said, "/decks/Box.mtgproxy was saved by a newer version of MagicCraft. Update MagicCraft to open it.");
        assert!(matches!(read::<Thing>(Kind::Settings, json!({ "format": 2 })), Err(Problem::Newer(_))));
        assert!(matches!(read::<Thing>(Kind::Project, json!({ "format": 0 })), Err(Problem::Unreadable(_))));
        assert!(matches!(read::<Thing>(Kind::Project, json!({ "format": "two" })), Err(Problem::Unreadable(_))));
        assert!(matches!(read::<Thing>(Kind::Project, json!([1, 2])), Err(Problem::Unreadable(_))));
        assert!(matches!(read::<Thing>(Kind::Project, json!({ "name": 5 })), Err(Problem::Unreadable(_))));
    }

    #[test]
    fn a_newer_minor_version_keeps_what_it_added() {
        let doc = json!({
            "format": 2, "format_minor": 3, "name": "Box", "glitter": true,
            "parts": [{ "id": 7, "size": 1.0, "shine": "lots" }, { "id": 8, "size": 2.0 }],
            "tags": [{ "word": "a", "colour": "red" }],
        });
        let (mut thing, unknown) = read::<Thing>(Kind::Project, doc).unwrap();
        assert_eq!(thing.parts.len(), 2);
        assert!(!unknown.is_empty());
        // The parts change order and one goes; what's left keeps what it had.
        thing.parts.reverse();
        thing.parts.push(Part { id: 9, size: 3.0 });
        thing.name = "Crate".into();
        let saved: Value = serde_json::from_str(&to_text(Kind::Project, &thing, &unknown, true).unwrap()).unwrap();
        assert_eq!(saved["format_minor"], json!(0), "saved as this version writes it");
        assert_eq!(saved["name"], json!("Crate"));
        assert_eq!(saved["glitter"], json!(true));
        assert_eq!(saved["parts"], json!([{ "id": 8, "size": 2.0 }, { "id": 7, "size": 1.0, "shine": "lots" }, { "id": 9, "size": 3.0 }]));
        // A list without ids can't be followed, so what was added to its things goes.
        assert_eq!(saved["tags"], json!([{ "word": "a" }]));
        // With the part gone, so is what was added to it.
        thing.parts.retain(|p| p.id != 7);
        let saved = to_value(Kind::Project, &thing, &unknown).unwrap();
        assert!(!saved.to_string().contains("shine"));
        // A newer minor version with nothing this version doesn't know has nothing to keep.
        let (_, unknown) = read::<Thing>(Kind::Project, json!({ "format": 2, "format_minor": 1, "name": "Box" })).unwrap();
        assert!(unknown.is_empty());
    }

    #[test]
    fn saves_go_whole_or_not_at_all_and_keep_an_older_file() {
        let dir = temp_dir("save");
        let file = dir.join("deck.mtgproxy");
        assert_eq!(save(&file, Kind::Project, b"{\"format\":2,\"format_minor\":0}").unwrap(), None, "nothing there before");
        assert_eq!(save(&file, Kind::Project, b"{\"format\":2,\"format_minor\":0,\"cards\":[]}").unwrap(), None, "the same version");
        // An older file is kept, once.
        std::fs::write(&file, "{\"format\":1,\"cards\":[]}").unwrap();
        let kept = save(&file, Kind::Project, b"{\"format\":2}").unwrap();
        assert_eq!(kept, Some(dir.join("deck.format-1-backup.mtgproxy")));
        assert_eq!(std::fs::read_to_string(dir.join("deck.format-1-backup.mtgproxy")).unwrap(), "{\"format\":1,\"cards\":[]}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"format\":2}");
        assert_eq!(save(&file, Kind::Project, b"{\"format\":2}").unwrap(), None);
        // Another older one beside it doesn't replace the first.
        std::fs::write(&file, "{\"format\":1}").unwrap();
        assert_eq!(save(&file, Kind::Project, b"{\"format\":2}").unwrap(), Some(dir.join("deck.format-1-backup-2.mtgproxy")));
        // Settings that don't say are 1.0, older than this version's, so they're kept too.
        let settings = dir.join("settings.json");
        std::fs::write(&settings, "{\"cut\":{}}").unwrap();
        assert_eq!(save(&settings, Kind::Settings, b"{\"format\":1}").unwrap(), Some(dir.join("settings.format-1-backup.json")));
        std::fs::write(&settings, "{\"format\":2,\"format_minor\":5}").unwrap();
        assert_eq!(save(&settings, Kind::Settings, b"{\"format\":1}").unwrap(), Some(dir.join("settings.format-2.5-backup.json")));
        // Anything else there is saved over, as before.
        std::fs::write(&file, "not json").unwrap();
        assert_eq!(save(&file, Kind::Project, b"{}").unwrap(), None);
        // No temporary file is left behind, and the file keeps who may read it.
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
        write_atomic(&file, b"again").unwrap();
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o640);
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(names.iter().all(|n| !n.ends_with(".tmp")), "{names:?}");
        // A link is saved through, to the file it points to.
        let link = dir.join("link.mtgproxy");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        write_atomic(&link, b"through").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "through");
        // A folder that isn't there fails, and leaves nothing.
        assert!(write_atomic(&dir.join("gone").join("x.json"), b"x").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
