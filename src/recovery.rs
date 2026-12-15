//! Copies of projects with unsaved changes, kept while the app runs so a crash or a power cut
//! loses nothing: the next start opens them again.
//!
//! Each running app writes its own files, named after its process, so two at once don't
//! touch each other's. Files left by an app that's no longer running are what's recovered.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::fileformat::{self, Kind, Problem, Unknown};
use crate::project::Project;

/// A project's unsaved state, and where it belongs.
#[derive(Clone, Debug, PartialEq)]
pub struct Recovered {
    /// The file it was opened from or last saved to, if any.
    pub path: Option<PathBuf>,
    /// A name for a project never saved, such as the deck it came from.
    pub name: Option<String>,
    pub project: Project,
}

/// A copy as it's saved: the project inside it is saved as its own file would be, with its
/// own version, so it's read the same way.
#[derive(Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    path: Option<PathBuf>,
    #[serde(default)]
    name: Option<String>,
    project: Value,
}

/// The text a copy is saved as.
fn to_text(r: &Recovered) -> Result<String, String> {
    let project = fileformat::to_value(Kind::Project, &r.project, &r.project.unknown)?;
    fileformat::to_text(Kind::Recovery, &Saved { path: r.path.clone(), name: r.name.clone(), project }, &Unknown::default(), false)
}

/// A copy from the text it was saved as, brought up to date if an older version of the app
/// wrote it.
fn from_text(text: &str) -> Result<Recovered, Problem> {
    let (saved, _) = fileformat::read::<Saved>(Kind::Recovery, serde_json::from_str(text)?)?;
    Ok(Recovered { path: saved.path, name: saved.name, project: Project::from_document(saved.project)? })
}

/// Where the copies go.
pub fn dir() -> Option<PathBuf> {
    crate::paths::data_dir().map(|d| d.join("recovery"))
}

fn file_for(dir: &Path, pid: u32, doc: u64) -> PathBuf {
    dir.join(format!("{pid}-{doc}.json"))
}

/// Keep a copy of project `doc` of this app. Image paths stay absolute, so the copy works
/// wherever the project is saved later.
pub fn write(dir: &Path, doc: u64, r: &Recovered) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let text = to_text(r).map_err(std::io::Error::other)?;
    fileformat::write_atomic(&file_for(dir, std::process::id(), doc), text.as_bytes())
}

/// Drop the copy of project `doc`: it was saved, or closed on purpose.
pub fn remove(dir: &Path, doc: u64) {
    let _ = std::fs::remove_file(file_for(dir, std::process::id(), doc));
}

/// Drop every copy this app made, when it closes normally.
pub fn remove_all_mine(dir: &Path) {
    let mine = format!("{}-", std::process::id());
    for path in files(dir) {
        if path.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&mine)) {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    out.sort();
    out
}

/// The process that wrote a copy, from its name.
fn writer(path: &Path) -> Option<u32> {
    path.file_stem()?.to_string_lossy().split_once('-')?.0.parse().ok()
}

/// Whether another copy of this app is running as process `pid`. Process numbers are used
/// again, so one that's running something else doesn't count.
fn another_app(pid: u32) -> bool {
    let name = |p: &str| std::fs::read_to_string(Path::new("/proc").join(p).join("comm")).ok();
    pid != std::process::id() && name(&pid.to_string()).is_some_and(|n| Some(n) == name("self"))
}

/// The copies left by apps no longer running, read and then deleted: the caller opens them,
/// and they're written again under this app's name while they're still unsaved. Called when
/// the app starts, before it has written any, so one under its own process number is left
/// from before too. A copy that can't be read, such as one a newer version of the app left, is
/// left where it is.
pub fn take_orphans(dir: &Path) -> Vec<Recovered> {
    take_orphans_where(dir, another_app)
}

fn take_orphans_where(dir: &Path, alive: impl Fn(u32) -> bool) -> Vec<Recovered> {
    let mut out = Vec::new();
    for path in files(dir) {
        if writer(&path).is_none_or(&alive) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let Ok(r) = from_text(&text) else { continue };
        out.push(r);
        let _ = std::fs::remove_file(&path);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::CardEntry;

    #[test]
    fn copies_are_recovered_once_their_app_is_gone() {
        let dir = std::env::temp_dir().join(format!("mtgpp-recovery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut project = Project::default();
        project.cards.push(CardEntry::from_image(Path::new("/cache/bolt.png")));
        let r = Recovered { path: None, name: Some("Burn".into()), project };
        write(&dir, 7, &r).unwrap();
        write(&dir, 8, &r).unwrap();
        remove(&dir, 8);
        assert_eq!(files(&dir).len(), 1);

        // Its app is still running: nothing to recover yet.
        assert!(take_orphans_where(&dir, |_| true).is_empty());
        assert!(!another_app(std::process::id()) && !another_app(1), "this process, and init");
        // Once it's gone, the copy comes back with absolute image paths, and is taken.
        let back = take_orphans_where(&dir, |_| false);
        assert_eq!(back, vec![r.clone()]);
        assert_eq!(back[0].project.cards[0].image, PathBuf::from("/cache/bolt.png"));
        assert!(files(&dir).is_empty());

        write(&dir, 9, &r).unwrap();
        std::fs::write(dir.join("123-1.json"), "not json").unwrap();
        remove_all_mine(&dir);
        assert_eq!(files(&dir), vec![dir.join("123-1.json")], "another app's file stays");
        assert!(take_orphans_where(&dir, |_| false).is_empty(), "unreadable: left alone");
        let _ = std::fs::remove_dir_all(dir);
    }
}
