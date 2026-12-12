//! A project: the cards to print and the sheet layout, saved as a `.mtgproxy` JSON file.
//! Machine settings (printer, blade, calibration) live with the app, not the project.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::cutpaths;
use crate::cutter::CutJob;
use crate::cutter::gpgl::CutSettings;
use crate::images::{self, ColorAdjust, PreparedImage};
use crate::layout::{LayoutError, LayoutSettings, PageLayout, compute_layout};
use crate::pdf::{self, BackPages, Flip, PdfOptions, Sides, SlotFill};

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
    /// A token, emblem or the like that the other cards make, rather than a card of the deck.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub token: bool,
}

impl CardEntry {
    pub fn from_image(path: &Path) -> Self {
        let name = path.file_stem().map(|s| s.to_string_lossy().replace(['_', '-'], " ")).unwrap_or_else(|| "Card".into());
        Self { name, image: path.to_path_buf(), copies: 1, set: None, number: None, default_printing: false, token: false }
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

/// A card back to print behind every card.
#[derive(Clone, Debug, PartialEq)]
pub struct CardBack {
    pub image: PathBuf,
    pub flip: Flip,
    /// Moves every back on its page (mm, right and down positive).
    pub nudge: (f64, f64),
}

/// How to make a sheets PDF, beyond the cards themselves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetsOptions {
    pub color: ColorAdjust,
    pub back: Option<CardBack>,
    pub sides: Sides,
    /// Just this sheet (0-based), rather than every sheet.
    pub sheet: Option<usize>,
}

/// The colour settings a colour test sheet tries, in reading order: brightness steps of 10
/// across each row, starting one step below `base`, and saturation 15 higher on each row down.
/// The second card of the first row is `base` itself.
pub fn color_variants(base: ColorAdjust, cols: usize, count: usize) -> Vec<ColorAdjust> {
    let cols = cols.max(1);
    (0..count)
        .map(|i| {
            let (col, row) = ((i % cols) as i32, (i / cols) as i32);
            ColorAdjust { brightness: base.brightness + (col - 1) * 10, saturation: base.saturation + row * 15, ..base }.clamped()
        })
        .collect()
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
        for c in &mut p.cards {
            c.image = crate::paths::follow_rename(&c.image);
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
    pub fn sheets_pdf(&self, title: &str, opts: &SheetsOptions, mut progress: impl FnMut(usize, usize)) -> Result<Vec<u8>, ProjectError> {
        let layout = self.layout()?;
        let flat = self.flat_cards();
        if flat.is_empty() {
            return Err(ProjectError("Add some cards first.".into()));
        }
        let count = layout.sheets_needed(flat.len());
        if let Some(s) = opts.sheet.filter(|s| *s >= count) {
            return Err(ProjectError(format!("There's no sheet {}.", s + 1)));
        }
        if opts.sides != Sides::Fronts && opts.back.is_none() {
            return Err(ProjectError("Card backs are turned off.".into()));
        }
        let fronts = opts.sides != Sides::Backs;
        let mut prepared: Vec<PreparedImage> = Vec::new();
        let mut index_of: Vec<Option<usize>> = Vec::with_capacity(self.cards.len());
        for (i, c) in self.cards.iter().enumerate() {
            progress(i, self.cards.len());
            if c.copies == 0 || !fronts {
                index_of.push(None);
                continue;
            }
            match images::prepare_file(&c.image, layout.card.width, layout.card.height, layout.bleed, opts.color) {
                Ok(img) => {
                    prepared.push(img);
                    index_of.push(Some(prepared.len() - 1));
                }
                Err(_) => index_of.push(None),
            }
        }
        let backs = match &opts.back {
            Some(b) if opts.sides != Sides::Fronts => {
                let img = images::prepare_file(&b.image, layout.card.width, layout.card.height, layout.bleed, opts.color)
                    .map_err(|e| ProjectError(format!("Couldn't use the card back: {}", e.0)))?;
                prepared.push(img);
                Some(BackPages { image: prepared.len() - 1, flip: b.flip, nudge: b.nudge })
            }
            _ => None,
        };
        progress(self.cards.len(), self.cards.len());
        let wanted: Vec<usize> = match opts.sheet {
            Some(s) => vec![s],
            None => (0..count).collect(),
        };
        let sheets: Vec<Vec<SlotFill>> = wanted
            .iter()
            .map(|&s| {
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
        let pdf_opts = PdfOptions {
            title: title.to_owned(),
            cut_lines: self.cut_lines,
            footer: true,
            sides: opts.sides,
            backs,
            first_sheet: opts.sheet.unwrap_or(0),
            total_sheets: count,
        };
        Ok(pdf::sheets_pdf(&layout, &prepared, &sheets, self.layout.printer_margin_mm, &pdf_opts))
    }

    /// A colour test sheet: one card in every slot, each at one of [`color_variants`] around
    /// `base`, labelled with its settings, to print and compare.
    pub fn color_test_pdf(&self, entry: usize, base: ColorAdjust, mut progress: impl FnMut(usize, usize)) -> Result<Vec<u8>, ProjectError> {
        let layout = self.layout()?;
        let card = self.cards.get(entry).ok_or_else(|| ProjectError("Choose a card for the colour test first.".into()))?;
        let variants = color_variants(base, layout.cols, layout.per_page());
        let mut prepared = Vec::new();
        let mut sheet = Vec::new();
        for (i, v) in variants.iter().enumerate() {
            progress(i, variants.len());
            let img = images::prepare_file(&card.image, layout.card.width, layout.card.height, layout.bleed, *v)
                .map_err(|e| ProjectError(format!("Couldn't use the image of {}: {}", card.name, e.0)))?;
            prepared.push(img);
            sheet.push(SlotFill::Labelled(
                prepared.len() - 1,
                format!("{}. Brightness {:+}", i + 1, v.brightness),
                format!("Contrast {:+}, saturation {:+}", v.contrast, v.saturation),
            ));
        }
        progress(variants.len(), variants.len());
        let opts = PdfOptions { title: format!("Colour test - {}", card.name), ..PdfOptions::default() };
        Ok(pdf::sheets_pdf(&layout, &prepared, &[sheet], self.layout.printer_margin_mm, &opts))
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
        let pdf = p.sheets_pdf("Test", &SheetsOptions::default(), |_, _| {}).unwrap();
        assert!(String::from_utf8_lossy(&pdf).contains("/Count 2"));
        assert_eq!(p.cut_job(1, &CutSettings::default()).unwrap().paths.len(), 2);
        assert!(p.cut_job(2, &CutSettings::default()).is_err());
    }

    fn pages(pdf: &[u8]) -> usize {
        let text = String::from_utf8_lossy(pdf);
        text.split("/Count ").nth(1).and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next()).and_then(|n| n.parse().ok()).unwrap()
    }

    #[test]
    fn backs_follow_their_fronts_or_print_alone() {
        let dir = std::env::temp_dir().join(format!("mtgpp-backs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let image = dir.join("back.png");
        image::RgbaImage::from_pixel(63, 88, image::Rgba([90, 60, 30, 255])).save(&image).unwrap();
        let mut p = Project::default();
        p.cards.push(CardEntry { copies: 9, ..CardEntry::from_image(Path::new("/nope/missing.png")) });
        let back = Some(CardBack { image, flip: Flip::SideToSide, nudge: (0.0, 0.0) });
        let pdf = |sides, sheet, back: &Option<CardBack>| {
            p.sheets_pdf("Deck", &SheetsOptions { sides, sheet, back: back.clone(), ..Default::default() }, |_, _| {})
        };

        let both = pdf(Sides::Both, None, &back).unwrap();
        assert_eq!(pages(&both), 4, "each sheet followed by its back");
        let text = String::from_utf8_lossy(&both);
        assert!(text.contains("back of sheet 2 of 2") && text.contains("sheet 1 of 2"));
        assert_eq!(text.matches("/Subtype /Image").count(), 1, "one back image, shared");
        assert_eq!(pages(&pdf(Sides::Backs, None, &back).unwrap()), 2);
        let one = pdf(Sides::Backs, Some(1), &back).unwrap();
        assert_eq!(pages(&one), 1);
        assert!(String::from_utf8_lossy(&one).contains("back of sheet 2 of 2"), "numbered as in the whole deck");
        assert_eq!(pages(&pdf(Sides::Fronts, Some(0), &None).unwrap()), 1);

        assert!(pdf(Sides::Backs, None, &None).unwrap_err().0.contains("turned off"));
        assert!(pdf(Sides::Fronts, Some(2), &None).unwrap_err().0.contains("no sheet 3"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn colour_variants_step_around_the_current_settings() {
        let base = ColorAdjust { brightness: 10, contrast: 5, saturation: 0, ..Default::default() };
        let v = color_variants(base, 3, 9);
        assert_eq!(v.len(), 9);
        assert_eq!(v[1], base, "the second card prints as things are now");
        assert_eq!((v[0].brightness, v[2].brightness), (0, 20));
        assert_eq!((v[3].saturation, v[6].saturation), (15, 30));
        assert!(v.iter().all(|c| c.contrast == 5));
        let edge = color_variants(ColorAdjust { brightness: 50, saturation: 45, ..base }, 3, 9);
        assert!(edge.iter().all(|c| c.brightness <= ColorAdjust::LIMIT && c.saturation <= ColorAdjust::LIMIT), "kept in range");
    }

    #[test]
    fn colour_test_is_one_labelled_sheet() {
        let dir = std::env::temp_dir().join(format!("mtgpp-colour-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let image = dir.join("bolt.png");
        image::RgbaImage::from_pixel(63, 88, image::Rgba([200, 40, 30, 255])).save(&image).unwrap();
        let mut p = Project::default();
        p.cards.push(CardEntry::from_image(&image));
        let pdf = p.color_test_pdf(0, ColorAdjust::default(), |_, _| {}).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(pages(&pdf), 1);
        assert!(text.contains("2. Brightness +0") && text.contains("Contrast +0, saturation +15"));
        assert!(p.color_test_pdf(3, ColorAdjust::default(), |_, _| {}).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
