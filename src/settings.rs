//! Settings that belong to this computer and its machines rather than to a project:
//! the printer, the blade and the cutter's calibration. Shared by the app and the command line.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::cutter::gpgl::CutSettings;
use crate::paths;
use crate::printing::PrintSettings;

const MAX_RECENT: usize = 8;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub cut: CutSettings,
    pub print: PrintSettings,
    pub scan: crate::scanner::ScanSettings,
    pub theme: craft_ui::Theme,
    /// Recently opened projects, newest first.
    pub recent: Vec<PathBuf>,
    /// Leave basic lands out when finding cards.
    pub skip_basics: bool,
    /// Leave out the cards in your collection when finding cards.
    pub skip_owned: bool,
    /// The printing to take of a card a list doesn't name one of.
    pub printing: crate::scryfall::PrintingChoice,
    /// The kind of card list last exported.
    pub list_format: crate::export::ListFormat,
    pub setup: Setup,
    /// Looking for new releases.
    pub updates: crate::updates::Updates,
    /// The stylus that presses textured foil: the tool holder it's in. Its force, speed and
    /// passes are each foil's own, as it starts or as you set it (`foil_stylus`).
    pub stylus: crate::texture::Stylus,
    /// The stylus as you've set it for each foil, where that isn't how the foil starts.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub foil_stylus: Vec<crate::texture::Tuned>,
    /// Wait after the cutter reads a sheet's marks, to peel off a sticky note that covered the
    /// card beside a mark.
    pub pause_after_marks: bool,
    /// Your own materials, and your changes to the built-in ones.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub materials: Vec<crate::materials::Material>,
    /// The material the blade settings were filled in from, by id, while they're its.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cut_material: Option<String>,
}

/// What's been done of the one-time setup, for the checklist on Home. Steps the settings
/// show by themselves, such as a calibration, count as done without these.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Setup {
    /// The checklist is hidden from Home.
    pub hidden: bool,
    pub cutter_found: bool,
    pub test_cut: bool,
    /// Calibration readings applied, even ones that changed nothing.
    pub calibrated: bool,
    /// Back alignment readings applied, likewise.
    pub backs_aligned: bool,
    /// A colour test printed.
    pub color_checked: bool,
}

impl Settings {
    pub fn path() -> Option<PathBuf> {
        paths::config_dir().map(|d| d.join("settings.json"))
    }

    /// The saved settings, or the defaults if there are none or they can't be read.
    pub fn load() -> Self {
        let mut s: Self = Self::path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        // Files kept in the app's own folders before it was renamed.
        for p in &mut s.recent {
            *p = crate::paths::follow_rename(p);
        }
        if let Some(back) = &mut s.print.backs.image {
            *back = crate::paths::follow_rename(back);
        }
        s
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = Self::path() else { return Err(std::io::Error::other("HOME isn't set")) };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, path)
    }

    pub fn add_recent(&mut self, path: PathBuf) {
        self.recent.retain(|p| *p != path);
        self.recent.insert(0, path);
        self.recent.truncate(MAX_RECENT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_projects_are_unique_and_capped() {
        let mut s = Settings::default();
        for i in 0..10 {
            s.add_recent(PathBuf::from(format!("/p{i}")));
        }
        s.add_recent(PathBuf::from("/p5"));
        assert_eq!(s.recent.len(), MAX_RECENT);
        assert_eq!(s.recent[0], PathBuf::from("/p5"));
        assert_eq!(s.recent.iter().filter(|p| p.as_path() == std::path::Path::new("/p5")).count(), 1);
    }

    #[test]
    fn old_or_partial_files_still_load() {
        let s: Settings = serde_json::from_str(r#"{"cut":{"force":12}}"#).unwrap();
        assert_eq!(s.cut.force, 12);
        assert_eq!(s.cut.speed, CutSettings::default().speed);
    }
}
