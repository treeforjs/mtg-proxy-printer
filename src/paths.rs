//! Where the app keeps its files (XDG base directories).

use std::path::{Path, PathBuf};

pub const APP_DIR: &str = "magiccraft";

/// The folder name before the app was renamed MagicCraft.
const OLD_APP_DIR: &str = "mtg-proxy-printer";

fn xdg(var: &str, fallback: &str) -> Option<PathBuf> {
    let base = std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(fallback)))?;
    let dir = base.join(APP_DIR);
    // Settings, images and projects from before the rename move across the first time.
    let old = base.join(OLD_APP_DIR);
    if !dir.exists() && old.is_dir() {
        let _ = std::fs::rename(&old, &dir);
    }
    Some(dir)
}

/// A path saved before the rename, inside the old folder (`.../mtg-proxy-printer/...`), that
/// has since moved: where it is now. Other paths come back as they are.
pub fn follow_rename(path: &Path) -> PathBuf {
    if path.exists() {
        return path.to_path_buf();
    }
    let mut moved = PathBuf::new();
    let mut found = false;
    for part in path.components() {
        if !found && part.as_os_str() == OLD_APP_DIR {
            moved.push(APP_DIR);
            found = true;
        } else {
            moved.push(part);
        }
    }
    if found && moved.exists() { moved } else { path.to_path_buf() }
}

/// Downloaded card images and prepared print images. Safe to delete.
pub fn cache_dir() -> Option<PathBuf> {
    xdg("XDG_CACHE_HOME", ".cache")
}

/// Projects saved without a chosen location.
pub fn data_dir() -> Option<PathBuf> {
    xdg("XDG_DATA_HOME", ".local/share")
}

/// Machine settings: printer, blade and calibration.
pub fn config_dir() -> Option<PathBuf> {
    xdg("XDG_CONFIG_HOME", ".config")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_into_the_old_folder_follow_it() {
        let base = std::env::temp_dir().join(format!("mtgpp-rename-{}", std::process::id()));
        let new = base.join(APP_DIR).join("scryfall");
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join("card.png"), b"x").unwrap();
        let old = base.join(OLD_APP_DIR).join("scryfall").join("card.png");
        assert_eq!(follow_rename(&old), new.join("card.png"));
        let gone = base.join(OLD_APP_DIR).join("scryfall").join("other.png");
        assert_eq!(follow_rename(&gone), gone, "nothing there either: left alone");
        let mine = base.join("mine.png");
        assert_eq!(follow_rename(&mine), mine);
        let _ = std::fs::remove_dir_all(&base);
    }
}
