//! Copies of projects with unsaved changes, kept while the app runs so a crash or a power cut
//! loses nothing: the next start opens them again.
//!
//! Each running app writes its own files, named after its process, so two at once don't
//! touch each other's. Files left by an app that's no longer running are what's recovered.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::project::Project;

/// A project's unsaved state, and where it belongs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recovered {
    /// The file it was opened from or last saved to, if any.
    #[serde(default)]
    pub path: Option<PathBuf>,
    /// A name for a project never saved, such as the deck it came from.
    #[serde(default)]
    pub name: Option<String>,
    pub project: Project,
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
    let text = serde_json::to_string(r).map_err(std::io::Error::other)?;
    let path = file_for(dir, std::process::id(), doc);
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)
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
/// from before too. A copy that can't be read is left where it is.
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
        let Ok(r) = serde_json::from_str::<Recovered>(&text) else { continue };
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
