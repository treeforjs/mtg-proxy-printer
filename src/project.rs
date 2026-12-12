//! A project: the cards to print and the sheet layout, saved as a `.mtgproxy` JSON file.
//! Machine settings (printer, blade, calibration) live with the app, not the project.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::cutpaths;
use crate::cutter::CutJob;
use crate::cutter::gpgl::CutSettings;
use crate::images::{self, PreparedImage};
use crate::layout::{LayoutError, LayoutSettings, PageLayout, compute_layout};
use crate::pdf::{self, PdfOptions, SlotFill};

pub const EXTENSION: &str = "mtgproxy";
const FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CardEntry {
    pub name: String,
    pub image: PathBuf,
    pub copies: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    /// The list didn't say which printing, so this is the one Scryfall picked.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default_printing: bool,
}

impl CardEntry {
    pub fn from_image(path: &Path) -> Self {
        let name = path.file_stem().map(|s| s.to_string_lossy().replace(['_', '-'], " ")).unwrap_or_else(|| "Card".into());
        Self { name, image: path.to_path_buf(), copies: 1, set: None, number: None, default_printing: false }
    }

    /// "Sol Ring · C21 263"
    pub fn printing(&self) -> Option<String> {
        let set = self.set.as_ref()?.to_ascii_uppercase();
        Some(match &self.number {
            Some(n) => format!("{set} {n}"),
            None => set,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub format: u32,
    pub cards: Vec<CardEntry>,
    pub layout: LayoutSettings,
    pub cut_lines: bool,
}

impl Default for Project {
    fn default() -> Self {
        Self { format: FORMAT, cards: Vec::new(), layout: LayoutSettings::default(), cut_lines: false }
    }
}

#[derive(Debug)]
pub struct ProjectError(pub String);

impl std::fmt::Display for ProjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ProjectError {}

impl From<LayoutError> for ProjectError {
    fn from(e: LayoutError) -> Self {
        ProjectError(e.0)
    }
}

impl Project {
    pub fn load(path: &Path) -> Result<Self, ProjectError> {
        let text = std::fs::read_to_string(path).map_err(|e| ProjectError(format!("Couldn't open {}: {e}", path.display())))?;
        let mut p: Project = serde_json::from_str(&text).map_err(|e| ProjectError(format!("{} isn't a project file: {e}", path.display())))?;
        if p.format > FORMAT {
            return Err(ProjectError(format!("{} was made by a newer version of the app.", path.display())));
        }
        // Image paths are stored relative to the project when they sit beside it.
        if let Some(dir) = path.parent() {
            for c in &mut p.cards {
                if c.image.is_relative() {
                    c.image = dir.join(&c.image);
                }
            }
        }
        Ok(p)
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectError> {
        let mut copy = self.clone();
        copy.format = FORMAT;
        if let Some(dir) = path.parent() {
            for c in &mut copy.cards {
                if let Ok(rel) = c.image.strip_prefix(dir) {
                    c.image = rel.to_path_buf();
                }
            }
        }
        let text = serde_json::to_string_pretty(&copy).map_err(|e| ProjectError(e.to_string()))?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, text)
            .and_then(|()| std::fs::rename(&tmp, path))
            .map_err(|e| ProjectError(format!("Couldn't save {}: {e}", path.display())))
    }

    pub fn total_cards(&self) -> usize {
        self.cards.iter().map(|c| c.copies as usize).sum()
    }

    /// The entry index of every printed card, in order.
    pub fn flat_cards(&self) -> Vec<usize> {
        self.cards.iter().enumerate().flat_map(|(i, c)| std::iter::repeat_n(i, c.copies as usize)).collect()
    }

    pub fn layout(&self) -> Result<PageLayout, LayoutError> {
        compute_layout(&self.layout)
    }

    /// Prepare every image and build the sheets PDF. `progress(done, total)` reports image prep.
    pub fn sheets_pdf(&self, title: &str, mut progress: impl FnMut(usize, usize)) -> Result<Vec<u8>, ProjectError> {
        let layout = self.layout()?;
        let flat = self.flat_cards();
        if flat.is_empty() {
            return Err(ProjectError("Add some cards first.".into()));
        }
        let mut prepared: Vec<PreparedImage> = Vec::new();
        let mut index_of: Vec<Option<usize>> = Vec::with_capacity(self.cards.len());
        for (i, c) in self.cards.iter().enumerate() {
            progress(i, self.cards.len());
            if c.copies == 0 {
                index_of.push(None);
                continue;
            }
            match images::prepare_file(&c.image, layout.card.width, layout.card.height, layout.bleed) {
                Ok(img) => {
                    prepared.push(img);
                    index_of.push(Some(prepared.len() - 1));
                }
                Err(_) => index_of.push(None),
            }
        }
        progress(self.cards.len(), self.cards.len());
        let sheets: Vec<Vec<SlotFill>> = (0..layout.sheets_needed(flat.len()))
            .map(|s| {
                layout
                    .cards_on_sheet(s, flat.len())
                    .filter_map(|k| flat.get(k).copied())
                    .map(|e| match index_of.get(e).copied().flatten() {
                        Some(i) => SlotFill::Image(i),
                        None => SlotFill::Missing(self.cards.get(e).map(|c| c.name.clone()).unwrap_or_default()),
                    })
                    .collect()
            })
            .collect();
        let opts = PdfOptions { title: title.to_owned(), cut_lines: self.cut_lines, footer: true };
        Ok(pdf::sheets_pdf(&layout, &prepared, &sheets, self.layout.printer_margin_mm, &opts))
    }

    /// The cut job for one sheet (0-based).
    pub fn cut_job(&self, sheet: usize, settings: &CutSettings) -> Result<CutJob, ProjectError> {
        let layout = self.layout()?;
        let range = layout.cards_on_sheet(sheet, self.total_cards());
        if range.is_empty() {
            return Err(ProjectError(format!("There's no sheet {}.", sheet + 1)));
        }
        let slots: Vec<usize> = (0..range.len()).collect();
        let paths = cutpaths::sheet_cut_paths(&layout, &slots, settings.passes, settings.overcut_mm);
        Ok(CutJob { paths, marks: Some(layout.marks), settings: settings.clone() })
    }
}

/// The cut job for the calibration sheet: one pass of slits.
pub fn calibration_job(layout: &PageLayout, settings: &CutSettings) -> CutJob {
    let s = CutSettings { passes: 1, ..settings.clone() };
    CutJob { paths: crate::calibration::target_cut_paths(layout), marks: Some(layout.marks), settings: s }
}

/// A test cut: one card outline near the top-left corner of a blank sheet, with no marks to
/// find, so the cutter can be tried before anything is printed. Uses the blade settings as
/// they are, so it also shows whether they cut through the stock.
pub fn test_cut_job(layout: &PageLayout, settings: &CutSettings) -> CutJob {
    let paths = cutpaths::test_cut_paths(layout.card.width, layout.card.height, layout.corner_radius, settings.passes, settings.overcut_mm);
    CutJob { paths, marks: None, settings: settings.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_expand_in_order() {
        let mut p = Project::default();
        p.cards.push(CardEntry { copies: 2, ..CardEntry::from_image(Path::new("/a/Sol_Ring.png")) });
        p.cards.push(CardEntry { copies: 1, ..CardEntry::from_image(Path::new("/a/opt.png")) });
        assert_eq!(p.flat_cards(), vec![0, 0, 1]);
        assert_eq!(p.cards[0].name, "Sol Ring");
    }

    #[test]
    fn default_printings_are_saved_only_when_set() {
        let mut c = CardEntry::from_image(Path::new("/a/opt.png"));
        assert!(!serde_json::to_string(&c).unwrap().contains("default_printing"), "older projects read the same");
        c.default_printing = true;
        let back: CardEntry = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert!(back.default_printing);
    }

    #[test]
    fn saves_relative_paths_and_loads_them_back() {
        let dir = std::env::temp_dir().join(format!("mtgpp-proj-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("img")).unwrap();
        let mut p = Project::default();
        p.cards.push(CardEntry::from_image(&dir.join("img/x.png")));
        p.cards.push(CardEntry::from_image(Path::new("/elsewhere/y.png")));
        let file = dir.join("deck.mtgproxy");
        p.save(&file).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("\"img/x.png\"") && text.contains("\"/elsewhere/y.png\""));
        assert_eq!(Project::load(&file).unwrap(), p);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_images_become_placeholders() {
        let mut p = Project::default();
        p.cards.push(CardEntry { copies: 9, ..CardEntry::from_image(Path::new("/nope/missing.png")) });
        let pdf = p.sheets_pdf("Test", |_, _| {}).unwrap();
        assert!(String::from_utf8_lossy(&pdf).contains("/Count 2"));
        assert_eq!(p.cut_job(1, &CutSettings::default()).unwrap().paths.len(), 2);
        assert!(p.cut_job(2, &CutSettings::default()).is_err());
    }
}
