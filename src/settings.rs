//! Settings that belong to this computer and its machines rather than to a project:
//! the printer, the blade and the cutter's calibration. Shared by the app and the command line.
//! Saved as `settings.json` (see `docs/file-format.md`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::cutter::gpgl::CutSettings;
use crate::fileformat::{self, Kind, Problem, Unknown};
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
    /// The cutter chosen in the Cut step when more than one was found, as
    /// `cutter::FoundCutter::id` gives it: `usb:SERIAL` or `bluetooth:ADDRESS`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cutter: Option<String>,
    /// How much you have of the materials you keep count of, by id. A paper's is kept with
    /// the paper.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stock: Vec<crate::stock::Stock>,
    /// What settings saved by a newer version of the app had that this one doesn't know, to
    /// save with the rest.
    #[serde(skip)]
    pub unknown: Unknown,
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
        Self::load_noting().0
    }

    /// The saved settings, or the defaults if there are none or they can't be read, and what to
    /// tell you when they were saved by a newer version of the app: this one can't read them,
    /// and starts from its defaults instead.
    pub fn load_noting() -> (Self, Option<String>) {
        let text = Self::path().and_then(|p| std::fs::read_to_string(p).ok());
        let (mut s, note) = match text.as_deref().map(Self::from_text) {
            Some(Ok(s)) => (s, None),
            Some(Err(Problem::Newer(v))) => (Self::default(), Some(Self::newer(v))),
            Some(Err(Problem::Unreadable(_))) | None => (Self::default(), None),
        };
        // Files kept in the app's own folders before it was renamed.
        for p in &mut s.recent {
            *p = crate::paths::follow_rename(p);
        }
        if let Some(back) = &mut s.print.backs.image {
            *back = crate::paths::follow_rename(back);
        }
        (s, note)
    }

    /// What to tell you when the settings were saved by a newer version of the app, in version
    /// `v` of their format.
    fn newer(v: fileformat::Version) -> String {
        let kept = Self::path().map(|p| fileformat::backup_path(&p, v)).and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
        let kept = kept.map_or_else(String::new, |n| format!(" It keeps them as {n} when it saves its own."));
        format!("Your settings were saved by a newer version of MagicCraft, so this one starts from its defaults.{kept}")
    }

    /// Settings from the text of their file, brought up to date if an older version of the app
    /// saved them.
    pub fn from_text(text: &str) -> Result<Self, Problem> {
        let (mut s, unknown) = fileformat::read::<Settings>(Kind::Settings, serde_json::from_str(text)?)?;
        s.unknown = unknown;
        Ok(s)
    }

    /// The text of their file.
    pub fn to_text(&self) -> Result<String, String> {
        fileformat::to_text(Kind::Settings, self, &self.unknown, true)
    }

    /// Save them. Settings there that another version of the app saved, in another version of
    /// their format, are kept beside them first, in a file of their own.
    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = Self::path() else { return Err(std::io::Error::other("HOME isn't set")) };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = self.to_text().map_err(std::io::Error::other)?;
        fileformat::save(&path, Kind::Settings, text.as_bytes()).map(|_| ())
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
    fn newer_settings_are_refused_or_kept_whole() {
        assert!(matches!(Settings::from_text(r#"{"format": 2, "cut": {"force": 12}}"#), Err(Problem::Newer(_))));
        assert!(Settings::newer(fileformat::Version { major: 2, minor: 0 }).starts_with("Your settings were saved by a newer version of MagicCraft"));
        // A newer minor version's settings keep what this version doesn't know, wherever it was.
        let text = r#"{"format": 1, "format_minor": 9, "cut": {"force": 12, "wobble": 3},
            "materials": [{"id": "own-1", "name": "Felt", "tool": "rotary", "holder": 1, "depth": 0, "force": 20, "speed": 3, "passes": 1, "nap": "long"}],
            "sound": "chime"}"#;
        let mut s = Settings::from_text(text).unwrap();
        assert_eq!((s.cut.force, s.materials.len()), (12, 1));
        s.cut.force = 14;
        let saved: serde_json::Value = serde_json::from_str(&s.to_text().unwrap()).unwrap();
        assert_eq!((saved["format"].as_u64(), saved["format_minor"].as_u64()), (Some(1), Some(u64::from(Kind::Settings.current().minor))));
        assert_eq!((saved["cut"]["force"].as_u64(), saved["cut"]["wobble"].as_u64()), (Some(14), Some(3)));
        assert_eq!((saved["materials"][0]["nap"].as_str(), saved["sound"].as_str()), (Some("long"), Some("chime")));
        assert_eq!(Settings::from_text(&s.to_text().unwrap()).unwrap().cut.force, 14);
    }

    #[test]
    fn stock_is_kept_with_the_settings() {
        let mut s = Settings::default();
        crate::stock::set_material(&mut s.stock, "vinyl", Some(crate::stock::Stock::roll("", 1450.0, 304.8)));
        s.print.paper.stock = Some(crate::stock::Stock::sheets("", 40));
        let text = s.to_text().unwrap();
        assert!(text.contains("\"stock\": [\n    {\n      \"id\": \"vinyl\",\n      \"roll\""), "{text}");
        assert_eq!(Settings::from_text(&text).unwrap(), s);
        // Settings from before there was stock have none, and settings without it save none.
        let old = Settings::from_text(r#"{"format": 1, "format_minor": 0, "print": {"paper": {"name": "Matte"}}}"#).unwrap();
        assert!(old.stock.is_empty() && old.print.paper.stock.is_none());
        assert!(!Settings::default().to_text().unwrap().contains("\"stock\""));
    }

    #[test]
    fn old_or_partial_files_still_load() {
        let s: Settings = serde_json::from_str(r#"{"cut":{"force":12}}"#).unwrap();
        assert_eq!(s.cut.force, 12);
        assert_eq!(s.cut.speed, CutSettings::default().speed);
    }
}
