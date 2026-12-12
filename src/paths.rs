//! Where the app keeps its files (XDG base directories).

use std::path::PathBuf;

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
