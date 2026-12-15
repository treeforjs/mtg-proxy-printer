//! A project: the cards to print and the sheet layout, saved as a `.mtgproxy` JSON file
//! (see `docs/file-format.md`). Machine settings (printer, blade, calibration) live with the
//! app, not the project.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::cutpaths;
use crate::cutter::CutJob;
use crate::cutter::gpgl::CutSettings;
use crate::fileformat::{self, Kind, Problem, Unknown};
use crate::images::{self, ColorAdjust, PreparedImage};
use crate::layout::{LayoutError, LayoutSettings, PageLayout, compute_layout};
use crate::pdf::{self, BackPages, Flip, PdfOptions, ProxyMark, Sides, SlotFill};
use crate::scryfall::PrintingChoice;

pub const EXTENSION: &str = "mtgproxy";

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
    /// A playtest card the app drew, and what it says, to change it later.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playtest: Option<crate::playtest::PlaytestCard>,
}

impl CardEntry {
    pub fn from_image(path: &Path) -> Self {
        let name = path.file_stem().map(|s| s.to_string_lossy().replace(['_', '-'], " ")).unwrap_or_else(|| "Card".into());
        Self { name, image: path.to_path_buf(), copies: 1, set: None, number: None, default_printing: false, token: false, playtest: None }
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

/// What to tell you when saving kept the file there as another version of the app saved it.
pub fn kept_note(kept: &Path) -> String {
    let name = kept.file_name().map_or_else(|| kept.display().to_string(), |n| n.to_string_lossy().into_owned());
    format!("Saved. The file as another version of MagicCraft saved it is kept as {name}, for that version to open.")
}

/// Whether two entries are faces of one card: the same printing, set and collector number.
fn same_printing(a: &CardEntry, b: &CardEntry) -> bool {
    match (&a.set, &a.number, &b.set, &b.number) {
        (Some(s1), Some(n1), Some(s2), Some(n2)) => s1.eq_ignore_ascii_case(s2) && n1 == n2,
        _ => false,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub cards: Vec<CardEntry>,
    pub layout: LayoutSettings,
    pub cut_lines: bool,
    /// Double-faced cards print as one card with the back face behind the front, on the back
    /// of the sheet, rather than each face as a card of its own. On for new projects; off in
    /// projects saved before it existed, so their sheets don't change.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub two_sided_faces: bool,
    /// A small "PROXY" label on every card, on its front or its back.
    #[serde(default, skip_serializing_if = "ProxyMark::is_off")]
    pub proxy_mark: ProxyMark,
    /// How far each sheet has got (by sheet, 0-based), so a run can be picked up where it
    /// stopped. Sheets past the end have nothing done.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub progress: Vec<SheetMarks>,
    /// The deck the cards came from, to look at again for what's changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<DeckSource>,
    /// A design of your own, laid out on the mat, rather than cards on sheets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub design: Option<crate::design::Design>,
    /// Grooves pressed into foil over the printed cards, when they're textured foil.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture: Option<crate::texture::Texture>,
    /// The material the cards are cut from, by id, when it isn't the one the paper in the
    /// printer is cut as: laminated card stock for a textured foil project, say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut_material: Option<String>,
    /// What a file saved by a newer version of the app had that this one doesn't know, to save
    /// with the rest.
    #[serde(skip)]
    pub unknown: Unknown,
}

/// Where a project's cards came from, and how they were found, to find them the same way again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckSource {
    /// The deck's link, or the path of its card list file.
    pub from: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skip_basics: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skip_owned: bool,
    #[serde(default, skip_serializing_if = "PrintingChoice::is_default")]
    pub printing: PrintingChoice,
}

impl DeckSource {
    /// "Moxfield deck", or the list file's name.
    pub fn describe(&self) -> String {
        match crate::import::detect(&self.from) {
            Some(link) => link.describe(),
            None => Path::new(&self.from).file_name().map_or_else(|| self.from.clone(), |n| n.to_string_lossy().into_owned()),
        }
    }
}

/// How a deck now differs from the project made from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeckChanges {
    /// The cards it has more of, each face with the copies to add.
    pub added: Vec<CardEntry>,
    /// The cards it has fewer of, and how many fewer.
    pub cut: Vec<(String, u32)>,
}

impl DeckChanges {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.cut.is_empty()
    }

    /// The new cards, one line each with their copies: "2 Ragavan, Nimble Pilferer".
    pub fn added_lines(&self) -> Vec<(String, u32)> {
        let p = Project { cards: self.added.clone(), ..Project::default() };
        p.groups().into_iter().filter_map(|g| p.cards.get(g.start)).map(|c| (c.name.clone(), c.copies)).collect()
    }

    /// Copies added, and copies cut.
    pub fn counts(&self) -> (u32, u32) {
        let added = self.added_lines().iter().map(|(_, n)| n).sum();
        (added, self.cut.iter().map(|(_, n)| n).sum())
    }
}

impl Default for Project {
    fn default() -> Self {
        Self {
            cards: Vec::new(),
            layout: LayoutSettings::default(),
            cut_lines: false,
            two_sided_faces: true,
            proxy_mark: ProxyMark::Off,
            progress: Vec::new(),
            source: None,
            design: None,
            texture: None,
            cut_material: None,
            unknown: Unknown::default(),
        }
    }
}

/// What's been done to a sheet: its front printed, its back printed, and cut out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetMarks {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub front: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub back: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

impl SheetMarks {
    pub fn any(self) -> bool {
        self != Self::default()
    }

    /// A word or two for how far the sheet has got, if anywhere.
    pub fn summary(self) -> Option<&'static str> {
        Some(match (self.front, self.back, self.cut) {
            (_, _, true) => "cut",
            (true, true, false) => "printed both sides",
            (true, false, false) => "printed",
            (false, true, false) => "back printed",
            (false, false, false) => return None,
        })
    }
}

/// The sheets a range covers, for messages: "sheet 3", "sheets 9 to 15".
pub fn sheets_label(sheets: &Range<usize>) -> String {
    match sheets.len() {
        0 => "no sheets".to_owned(),
        1 => format!("sheet {}", sheets.start + 1),
        _ => format!("sheets {} to {}", sheets.start + 1, sheets.end),
    }
}

/// What to print on the backs of the sheets.
#[derive(Clone, Debug, PartialEq)]
pub struct CardBack {
    /// The card back behind every card; None for no card back, when only double-faced cards'
    /// back faces print on the backs.
    pub image: Option<PathBuf>,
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
    /// Just these sheets (0-based), rather than every sheet.
    pub sheets: Option<Range<usize>>,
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
    /// A new, empty design.
    pub fn new_design() -> Self {
        Project { design: Some(crate::design::Design::default()), ..Project::default() }
    }

    /// Whether this is a design of your own rather than cards.
    pub fn is_design(&self) -> bool {
        self.design.is_some()
    }

    /// The extension the project saves with.
    pub fn extension(&self) -> &'static str {
        if self.is_design() { crate::design::EXTENSION } else { EXTENSION }
    }

    /// Open the project or design at `path`, brought up to date if an older version of the app
    /// saved it.
    pub fn load(path: &Path) -> Result<Self, ProjectError> {
        let text = std::fs::read_to_string(path).map_err(|e| ProjectError(format!("Couldn't open {}: {e}", path.display())))?;
        let doc = serde_json::from_str(&text).map_err(|e| ProjectError(format!("{} isn't a project file: {e}", path.display())))?;
        let mut p = Self::from_document(doc).map_err(|e| ProjectError(e.about(path)))?;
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
            if !c.image.is_file() {
                crate::offline::restore(&c.image);
            }
        }
        Ok(p)
    }

    /// A project from the JSON of its file, as it is: brought up to date, but with image paths
    /// left as they're written.
    pub fn from_document(doc: serde_json::Value) -> Result<Self, Problem> {
        let (mut p, unknown) = fileformat::read::<Project>(Kind::Project, doc)?;
        p.unknown = unknown;
        Ok(p)
    }

    /// Save to `path`, with image paths beside it written relative to it. When the file there
    /// was saved by another version of the app, it's kept beside it, and where is returned.
    pub fn save(&self, path: &Path) -> Result<Option<PathBuf>, ProjectError> {
        let mut copy = self.clone();
        if let Some(dir) = path.parent() {
            for c in &mut copy.cards {
                if let Ok(rel) = c.image.strip_prefix(dir) {
                    c.image = rel.to_path_buf();
                }
            }
        }
        let text = fileformat::to_text(Kind::Project, &copy, &copy.unknown, true).map_err(ProjectError)?;
        fileformat::save(path, Kind::Project, text.as_bytes()).map_err(|e| ProjectError(format!("Couldn't save {}: {e}", path.display())))
    }

    /// How many cards print: double-faced cards printed two-sided count once.
    pub fn total_cards(&self) -> usize {
        self.cards.iter().enumerate().filter(|(i, _)| !self.prints_behind(*i)).map(|(_, c)| c.copies as usize).sum()
    }

    /// The entry index of every card printed on the fronts, in order. A back face printed
    /// behind its front isn't among them.
    pub fn flat_cards(&self) -> Vec<usize> {
        self.cards.iter().enumerate().filter(|(i, _)| !self.prints_behind(*i)).flat_map(|(i, c)| std::iter::repeat_n(i, c.copies as usize)).collect()
    }

    /// Whether entry `i` is the back face of the entry before it: the second face of a
    /// double-faced card, which the import puts right after the front.
    pub fn is_back_face(&self, i: usize) -> bool {
        let face = |i: usize| self.cards.get(i);
        let follows = |i: usize| i > 0 && matches!((face(i - 1), face(i)), (Some(a), Some(b)) if same_printing(a, b));
        follows(i) && !follows(i - 1)
    }

    /// Whether entry `i` prints behind its front rather than as a card of its own.
    pub fn prints_behind(&self, i: usize) -> bool {
        self.two_sided_faces && self.is_back_face(i)
    }

    /// The entry printed behind entry `i`: its back face, when double-faced cards are two-sided.
    pub fn back_face_of(&self, i: usize) -> Option<usize> {
        (self.two_sided_faces && !self.is_back_face(i) && self.is_back_face(i + 1)).then_some(i + 1)
    }

    /// The front of a back face printed behind it.
    pub fn front_of(&self, i: usize) -> Option<usize> {
        self.prints_behind(i).then(|| i - 1)
    }

    /// Whether any card printed has a back face behind it, so the backs must print even with no
    /// card back.
    pub fn has_two_sided(&self) -> bool {
        self.cards.iter().enumerate().any(|(i, c)| c.copies > 0 && self.back_face_of(i).is_some())
    }

    pub fn layout(&self) -> Result<PageLayout, LayoutError> {
        compute_layout(&self.layout)
    }

    /// The entries of each card, in order: one entry, or a double-faced card's front and its
    /// back face.
    pub fn groups(&self) -> Vec<Range<usize>> {
        let mut out: Vec<Range<usize>> = Vec::new();
        for i in 0..self.cards.len() {
            match out.last_mut() {
                Some(last) if self.is_back_face(i) => last.end = i + 1,
                _ => out.push(i..i + 1),
            }
        }
        out
    }

    /// Cards whose images print under [`images::LOW_DPI`] at card size, each with how many dots
    /// per inch it gets. `size` gives an image's size in pixels, or None when it can't be read.
    pub fn low_resolution(&self, mut size: impl FnMut(&Path) -> Option<(u32, u32)>) -> Vec<(usize, f64)> {
        let Some(card) = crate::layout::card_size(&self.layout.card) else { return Vec::new() };
        self.cards
            .iter()
            .enumerate()
            .filter_map(|(i, c)| Some((i, images::print_dpi(size(&c.image)?, (card.width, card.height)))))
            .filter(|(_, dpi)| *dpi < images::LOW_DPI)
            .collect()
    }

    /// How many more cards fit on the last sheet without starting another.
    pub fn empty_spots(&self) -> usize {
        let per = self.layout().map_or(0, |l| l.per_page());
        let total = self.total_cards();
        if per == 0 || total == 0 { 0 } else { (per - total % per) % per }
    }

    /// One project with the cards of every one of `projects`, in order, to print them in one
    /// run. It takes the first one's layout and settings; a card in more than one is there
    /// once, with its copies added up. Nothing is ticked off.
    pub fn combine(projects: &[&Project]) -> Project {
        let mut out = projects.first().map(|p| p.with_cards(Vec::new())).unwrap_or_default();
        for p in projects {
            for g in p.groups() {
                out.add_card(p.cards.get(g).unwrap_or_default());
            }
        }
        out
    }

    /// A project with this one's layout and settings and these cards, from no deck and with
    /// nothing done.
    pub fn with_cards(&self, cards: Vec<CardEntry>) -> Project {
        Project { cards, progress: Vec::new(), source: None, ..self.clone() }
    }

    /// Copies of each card, by [`crate::collection::key`], tokens left out.
    fn card_counts(&self) -> BTreeMap<String, u32> {
        let mut counts = BTreeMap::new();
        for g in self.groups() {
            if let Some(c) = self.cards.get(g.start).filter(|c| !c.token) {
                *counts.entry(crate::collection::key(&c.name)).or_default() += c.copies;
            }
        }
        counts
    }

    /// How `deck`, the cards the project's deck has now, differs from the project: the cards
    /// it has more copies of, and those it has fewer of. Printings don't count, only names, so
    /// a card whose printing was chosen here isn't new. Tokens are left out.
    pub fn changes_to(&self, deck: &[CardEntry]) -> DeckChanges {
        let deck = Project { cards: deck.to_vec(), ..Project::default() };
        let (had, has) = (self.card_counts(), deck.card_counts());
        // Copies of each card the project has, still to match against the deck's.
        let mut unmatched = had.clone();
        let mut added = Vec::new();
        for g in deck.groups() {
            let faces = deck.cards.get(g).unwrap_or_default();
            let Some(first) = faces.first().filter(|c| !c.token) else { continue };
            let left = unmatched.entry(crate::collection::key(&first.name)).or_default();
            let matched = (*left).min(first.copies);
            *left -= matched;
            let extra = first.copies - matched;
            if extra > 0 {
                added.extend(faces.iter().map(|f| CardEntry { copies: extra, ..f.clone() }));
            }
        }
        let mut cut = Vec::new();
        let mut seen = HashSet::new();
        for g in self.groups() {
            let Some(c) = self.cards.get(g.start).filter(|c| !c.token) else { continue };
            let k = crate::collection::key(&c.name);
            let (before, now) = (had.get(&k).copied().unwrap_or(0), has.get(&k).copied().unwrap_or(0));
            if before > now && seen.insert(k) {
                cut.push((c.name.clone(), before - now));
            }
        }
        DeckChanges { added, cut }
    }

    /// Bring the project in line with its deck: take out the copies cut from it, the last ones
    /// first, and add the new cards after the others.
    pub fn apply_changes(&mut self, changes: &DeckChanges) {
        let mut emptied = Vec::new();
        for (name, copies) in &changes.cut {
            let (k, mut left) = (crate::collection::key(name), *copies);
            for g in self.groups().into_iter().rev() {
                let Some(first) = self.cards.get(g.start).filter(|c| !c.token && c.copies > 0 && crate::collection::key(&c.name) == k) else {
                    continue;
                };
                let take = left.min(first.copies);
                for c in self.cards.iter_mut().take(g.end).skip(g.start) {
                    c.copies = c.copies.saturating_sub(take);
                }
                if self.cards.get(g.start).is_some_and(|c| c.copies == 0) {
                    emptied.push(g);
                }
                left -= take;
                if left == 0 {
                    break;
                }
            }
        }
        emptied.sort_by_key(|g| std::cmp::Reverse(g.start));
        for g in emptied {
            if g.end <= self.cards.len() {
                self.cards.drain(g);
            }
        }
        let added = Project { cards: changes.added.clone(), ..Project::default() };
        for g in added.groups() {
            self.add_card(added.cards.get(g).unwrap_or_default());
        }
    }

    /// Add the card with `faces` (its entries) after the others, or add its copies to the same
    /// card already here.
    fn add_card(&mut self, faces: &[CardEntry]) {
        let same = |cards: &[CardEntry]| cards.len() == faces.len() && cards.iter().zip(faces).all(|(a, b)| a.image == b.image);
        match self.groups().into_iter().find(|g| self.cards.get(g.clone()).is_some_and(same)) {
            Some(g) => {
                let extra = faces.first().map_or(0, |f| f.copies);
                for c in self.cards.iter_mut().take(g.end).skip(g.start) {
                    c.copies = c.copies.saturating_add(extra).min(crate::deck::MAX_COPIES);
                }
            }
            None => self.cards.extend_from_slice(faces),
        }
    }

    /// Fill the empty spots on the last sheet with copies of the cards `offered` (each card up
    /// to its copies, in order), after every other card so none already placed moves. Returns
    /// how many copies of each card in `offered` went in, by [`Project::groups`].
    pub fn fill(&mut self, offered: &[CardEntry]) -> Vec<u32> {
        let source = Project { cards: offered.to_vec(), ..Project::default() };
        let mut used = Vec::new();
        for g in source.groups() {
            let faces = source.cards.get(g).unwrap_or_default();
            let wanted = faces.first().map_or(0, |c| c.copies);
            let mut n = 0;
            while n < wanted && self.empty_spots() > 0 && self.append_one(faces) {
                n += 1;
            }
            used.push(n);
        }
        used
    }

    /// One more copy of the card with `faces` after every other card: on the last entries when
    /// they're the same card, or as new ones. False, and nothing changed, if it would start
    /// another sheet, or would read as part of the card before it.
    fn append_one(&mut self, faces: &[CardEntry]) -> bool {
        let before = (self.cards.clone(), self.layout().map_or(0, |l| l.sheets_needed(self.total_cards())));
        let same = |cards: &[CardEntry]| cards.len() == faces.len() && cards.iter().zip(faces).all(|(a, b)| a.image == b.image);
        let last = self.groups().pop().unwrap_or_default();
        if self.cards.get(last.clone()).is_some_and(same) {
            for c in self.cards.iter_mut().skip(last.start) {
                c.copies = c.copies.saturating_add(1);
            }
        } else {
            let start = self.cards.len();
            self.cards.extend(faces.iter().map(|f| CardEntry { copies: 1, ..f.clone() }));
            if self.groups().pop() != Some(start..self.cards.len()) {
                self.cards = before.0;
                return false;
            }
        }
        if self.layout().map_or(0, |l| l.sheets_needed(self.total_cards())) > before.1 {
            self.cards = before.0;
            return false;
        }
        true
    }

    /// What's been done to sheet `s`.
    pub fn marks(&self, s: usize) -> SheetMarks {
        self.progress.get(s).copied().unwrap_or_default()
    }

    /// Change what's been done to each of `sheets`. Returns whether anything changed.
    pub fn mark(&mut self, sheets: Range<usize>, f: impl Fn(&mut SheetMarks)) -> bool {
        let before = self.progress.clone();
        if self.progress.len() < sheets.end {
            self.progress.resize(sheets.end, SheetMarks::default());
        }
        for m in self.progress.iter_mut().take(sheets.end).skip(sheets.start) {
            f(m);
        }
        while self.progress.last().is_some_and(|m| !m.any()) {
            self.progress.pop();
        }
        self.progress != before
    }

    /// What each card printed shows, front and back, in sheet order: two sheets that show the
    /// same print the same.
    fn faces(&self) -> Vec<(&Path, Option<&Path>)> {
        let image = |i: usize| self.cards.get(i).map_or(Path::new(""), |c| c.image.as_path());
        self.flat_cards().into_iter().map(|e| (image(e), self.back_face_of(e).map(image))).collect()
    }

    /// After an edit: each sheet that still prints the same as in `before` keeps what was done
    /// to it; the others, changed, have nothing done.
    pub fn edited_from(&mut self, before: &Project) {
        self.progress.clear();
        self.carry_progress(before);
    }

    /// Bring what's been done over from `before` to each sheet that prints the same as there.
    /// The other sheets keep their own: after an undo, what was done to them as they were.
    pub fn carry_progress(&mut self, before: &Project) {
        if before.progress.is_empty() && self.progress.is_empty() {
            return;
        }
        let per = match self.layout() {
            Ok(l) if self.layout == before.layout && self.cut_lines == before.cut_lines => l.per_page().max(1),
            _ => return,
        };
        let (old, new) = (before.faces(), self.faces());
        let mut old_sheets = old.chunks(per);
        let mut progress: Vec<SheetMarks> =
            new.chunks(per).enumerate().map(|(s, cards)| if old_sheets.next() == Some(cards) { before.marks(s) } else { self.marks(s) }).collect();
        while progress.last().is_some_and(|m| !m.any()) {
            progress.pop();
        }
        self.progress = progress;
    }

    /// Prepare the images and build the sheets PDF. `progress(done, total)` reports image prep.
    pub fn sheets_pdf(&self, title: &str, opts: &SheetsOptions, mut progress: impl FnMut(usize, usize)) -> Result<Vec<u8>, ProjectError> {
        let layout = self.layout()?;
        let flat = self.flat_cards();
        if flat.is_empty() {
            return Err(ProjectError("Add some cards first.".into()));
        }
        let count = layout.sheets_needed(flat.len());
        let wanted = match &opts.sheets {
            Some(r) => check_sheets(r, count)?,
            None => 0..count,
        };
        let backs_wanted = opts.sides != Sides::Fronts;
        let card_back = opts.back.as_ref().and_then(|b| b.image.as_ref());
        if backs_wanted && (opts.back.is_none() || (card_back.is_none() && !self.has_two_sided())) {
            return Err(ProjectError("Card backs are turned off.".into()));
        }
        let fronts = opts.sides != Sides::Backs;
        let on_sheet = |s: usize| layout.cards_on_sheet(s, flat.len()).filter_map(|k| flat.get(k).copied()).collect::<Vec<usize>>();
        // Only the cards on the sheets wanted, and a back face when its front's back prints.
        let mut needed = vec![false; self.cards.len()];
        for e in wanted.clone().flat_map(on_sheet) {
            let face = if backs_wanted { self.back_face_of(e) } else { None };
            for i in [fronts.then_some(e), face].into_iter().flatten() {
                if let Some(n) = needed.get_mut(i) {
                    *n = true;
                }
            }
        }
        // Several at once: decoding, resizing and compressing each takes a while.
        let ready = images::in_parallel(
            self.cards.len(),
            |i| {
                let c = self.cards.get(i).filter(|_| needed.get(i).copied().unwrap_or(false))?;
                images::prepare_file(&c.image, layout.card.width, layout.card.height, layout.bleed, opts.color).ok()
            },
            |i| progress(i, self.cards.len()),
        );
        let mut prepared: Vec<PreparedImage> = Vec::new();
        let mut index_of: Vec<Option<usize>> = Vec::with_capacity(self.cards.len());
        for img in ready {
            index_of.push(img.map(|img| {
                prepared.push(img);
                prepared.len() - 1
            }));
        }
        let card_back = match card_back {
            Some(image) if backs_wanted => {
                let img = images::prepare_file(image, layout.card.width, layout.card.height, layout.bleed, opts.color)
                    .map_err(|e| ProjectError(format!("Couldn't use the card back: {}", e.0)))?;
                prepared.push(img);
                Some(prepared.len() - 1)
            }
            _ => None,
        };
        progress(self.cards.len(), self.cards.len());
        let backs = opts.back.as_ref().filter(|_| backs_wanted).map(|b| BackPages {
            images: wanted
                .clone()
                .map(|s| {
                    on_sheet(s)
                        .into_iter()
                        .map(|e| match self.back_face_of(e) {
                            Some(face) => index_of.get(face).copied().flatten(),
                            None => card_back,
                        })
                        .collect()
                })
                .collect(),
            flip: b.flip,
            nudge: b.nudge,
        });
        let sheets: Vec<Vec<SlotFill>> = wanted
            .clone()
            .map(|s| {
                on_sheet(s)
                    .into_iter()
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
            first_sheet: wanted.start,
            total_sheets: count,
            proxy_mark: self.proxy_mark,
        };
        Ok(pdf::sheets_pdf(&layout, &prepared, &sheets, self.layout.printer_margin_mm, &pdf_opts))
    }

    /// A colour test sheet: one card in every slot, each at one of [`color_variants`] around
    /// `base`, labelled with its settings, to print and compare.
    pub fn color_test_pdf(&self, entry: usize, base: ColorAdjust, mut progress: impl FnMut(usize, usize)) -> Result<Vec<u8>, ProjectError> {
        let layout = self.layout()?;
        let card = self.cards.get(entry).ok_or_else(|| ProjectError("Choose a card for the colour test first.".into()))?;
        let variants = color_variants(base, layout.cols, layout.per_page());
        let ready = images::in_parallel(
            variants.len(),
            |i| images::prepare_file(&card.image, layout.card.width, layout.card.height, layout.bleed, variants.get(i).copied().unwrap_or(base)),
            |i| progress(i, variants.len()),
        );
        let mut prepared = Vec::new();
        let mut sheet = Vec::new();
        for (i, (v, img)) in variants.iter().zip(ready).enumerate() {
            let img = img.map_err(|e| ProjectError(format!("Couldn't use the image of {}: {}", card.name, e.0)))?;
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

/// That `sheets` (0-based) are some of the `count` sheets there are.
pub fn check_sheets(sheets: &Range<usize>, count: usize) -> Result<Range<usize>, ProjectError> {
    if sheets.is_empty() {
        return Err(ProjectError("Choose at least one sheet.".into()));
    }
    if sheets.end > count {
        return Err(ProjectError(match (sheets.len(), count) {
            (1, _) => format!("There's no sheet {}.", sheets.start + 1),
            (_, 1) => "There's only 1 sheet.".to_owned(),
            _ => format!("There are only {count} sheets."),
        }));
    }
    Ok(sheets.clone())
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
        assert!(!text.contains("proxy_mark"), "left out while off");
        assert_eq!(Project::load(&file).unwrap(), p);
        p.proxy_mark = ProxyMark::Back;
        p.save(&file).unwrap();
        assert!(std::fs::read_to_string(&file).unwrap().contains("\"proxy_mark\": \"back\""));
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
        let back = Some(CardBack { image: Some(image), flip: Flip::SideToSide, nudge: (0.0, 0.0) });
        let pdf = |sides, sheets, back: &Option<CardBack>| {
            p.sheets_pdf("Deck", &SheetsOptions { sides, sheets, back: back.clone(), ..Default::default() }, |_, _| {})
        };

        let both = pdf(Sides::Both, None, &back).unwrap();
        assert_eq!(pages(&both), 4, "each sheet followed by its back");
        let text = String::from_utf8_lossy(&both);
        assert!(text.contains("back of sheet 2 of 2") && text.contains("sheet 1 of 2"));
        assert_eq!(text.matches("/Subtype /Image").count(), 1, "one back image, shared");
        assert_eq!(pages(&pdf(Sides::Backs, None, &back).unwrap()), 2);
        let one = pdf(Sides::Backs, Some(1..2), &back).unwrap();
        assert_eq!(pages(&one), 1);
        assert!(String::from_utf8_lossy(&one).contains("back of sheet 2 of 2"), "numbered as in the whole deck");
        assert_eq!(pages(&pdf(Sides::Fronts, Some(0..1), &None).unwrap()), 1);

        assert!(pdf(Sides::Backs, None, &None).unwrap_err().0.contains("turned off"));
        assert!(pdf(Sides::Fronts, Some(2..3), &None).unwrap_err().0.contains("no sheet 3"));
        assert!(pdf(Sides::Fronts, Some(1..3), &None).unwrap_err().0.contains("only 2 sheets"));
        let _ = std::fs::remove_dir_all(dir);
    }

    fn face(name: &str, set: &str, number: &str, image: &Path) -> CardEntry {
        CardEntry { set: Some(set.into()), number: Some(number.into()), name: name.into(), ..CardEntry::from_image(image) }
    }

    #[test]
    fn back_faces_print_behind_their_fronts() {
        let img = Path::new("/nope/x.png");
        let mut p = Project {
            cards: vec![
                CardEntry { copies: 2, ..face("Delver of Secrets", "isd", "51", img) },
                CardEntry { copies: 2, ..face("Insectile Aberration", "ISD", "51", img) },
                face("Opt", "xln", "65", img),
                face("Own image", "", "", img),
            ],
            ..Default::default()
        };
        p.cards[3].set = None;
        assert!(p.two_sided_faces, "on for new projects");
        assert!(!p.is_back_face(0) && p.is_back_face(1) && !p.is_back_face(2) && !p.is_back_face(3));
        assert_eq!((p.back_face_of(0), p.back_face_of(1), p.back_face_of(2)), (Some(1), None, None));
        assert_eq!((p.front_of(1), p.front_of(0)), (Some(0), None));
        assert!(p.has_two_sided());
        assert_eq!(p.flat_cards(), vec![0, 0, 2, 3], "the back face isn't a card of its own");
        assert_eq!(p.total_cards(), 4);

        p.two_sided_faces = false;
        assert_eq!(p.flat_cards(), vec![0, 0, 1, 1, 2, 3], "off: each face is a card");
        assert!(!p.has_two_sided() && p.back_face_of(0).is_none() && p.front_of(1).is_none());
        assert!(p.is_back_face(1), "still a back face, just printed as a card");

        // Only pairs: a third entry of the same printing is a card of its own.
        let three = Project { cards: vec![face("A", "s", "1", img), face("B", "s", "1", img), face("C", "s", "1", img)], ..Default::default() };
        assert_eq!(three.flat_cards(), vec![0, 2]);
    }

    #[test]
    fn projects_saved_before_two_sided_faces_keep_their_sheets() {
        let old: Project = serde_json::from_str(r#"{"format":1,"cards":[]}"#).unwrap();
        assert!(!old.two_sided_faces);
        let saved = serde_json::to_string(&Project::default()).unwrap();
        assert!(saved.contains("\"two_sided_faces\":true"));
        let off = serde_json::to_string(&Project { two_sided_faces: false, ..Project::default() }).unwrap();
        assert!(!off.contains("two_sided_faces"), "off is saved as before");
    }

    #[test]
    fn double_faced_backs_print_with_or_without_a_card_back() {
        let dir = std::env::temp_dir().join(format!("mtgpp-dfc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = |name: &str, shade: u8| {
            let path = dir.join(name);
            image::RgbaImage::from_pixel(63, 88, image::Rgba([shade, 60, 30, 255])).save(&path).unwrap();
            path
        };
        let p = Project {
            cards: vec![
                CardEntry { copies: 2, ..face("Delver of Secrets", "isd", "51", &png("front.png", 10)) },
                CardEntry { copies: 2, ..face("Insectile Aberration", "isd", "51", &png("back-face.png", 20)) },
                face("Opt", "xln", "65", &png("opt.png", 30)),
            ],
            ..Default::default()
        };
        let card_back = png("card-back.png", 40);
        let opts = |sides, image: Option<PathBuf>| SheetsOptions {
            sides,
            back: Some(CardBack { image, flip: Flip::SideToSide, nudge: (0.0, 0.0) }),
            ..Default::default()
        };
        let images = |pdf: &[u8]| String::from_utf8_lossy(pdf).matches("/Subtype /Image").count();

        let both = p.sheets_pdf("Deck", &opts(Sides::Both, Some(card_back.clone())), |_, _| {}).unwrap();
        assert_eq!(pages(&both), 2, "three cards on one sheet, and its back");
        assert_eq!(images(&both), 4, "front, Opt, the back face and the card back, each once");
        let fronts = p.sheets_pdf("Deck", &SheetsOptions::default(), |_, _| {}).unwrap();
        assert_eq!(images(&fronts), 2, "the fronts don't need the back face");

        // No card back: only the double-faced card's back is printed.
        let only = p.sheets_pdf("Deck", &opts(Sides::Backs, None), |_, _| {}).unwrap();
        assert_eq!((pages(&only), images(&only)), (1, 1));
        let both_faces_apart = Project { two_sided_faces: false, ..p.clone() };
        assert!(both_faces_apart.sheets_pdf("Deck", &opts(Sides::Backs, None), |_, _| {}).unwrap_err().0.contains("turned off"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_range_of_sheets_prints_only_those_cards() {
        let dir = std::env::temp_dir().join(format!("mtgpp-range-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Project::default();
        let per = p.layout().unwrap().per_page() as u32;
        for (n, shade) in [("a", 10), ("b", 20), ("c", 30), ("d", 40)] {
            let path = dir.join(format!("{n}.png"));
            image::RgbaImage::from_pixel(63, 88, image::Rgba([shade, 60, 30, 255])).save(&path).unwrap();
            p.cards.push(CardEntry { copies: per, ..CardEntry::from_image(&path) });
        }
        let pdf = |sheets| p.sheets_pdf("Deck", &SheetsOptions { sheets, ..Default::default() }, |_, _| {}).unwrap();
        let middle = pdf(Some(1..3));
        let text = String::from_utf8_lossy(&middle);
        assert_eq!(pages(&middle), 2);
        assert!(text.contains("sheet 2 of 4") && text.contains("sheet 3 of 4") && !text.contains("sheet 1 of 4"));
        assert_eq!(text.matches("/Subtype /Image").count(), 2, "only b and c are on sheets 2 and 3");
        assert_eq!(pages(&pdf(None)), 4);
        assert!(check_sheets(&Range { start: 2, end: 1 }, 4).unwrap_err().0.contains("at least one"));
        assert!(check_sheets(&(0..2), 1).unwrap_err().0.contains("only 1 sheet"));
        assert_eq!(sheets_label(&(8..15)), "sheets 9 to 15");
        assert_eq!(sheets_label(&(2..3)), "sheet 3");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn many_cards_print_in_their_places() {
        let dir = std::env::temp_dir().join(format!("mtgpp-many-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Project::default();
        for i in 0..30u8 {
            let path = dir.join(format!("{i}.png"));
            // Two have no image: they print as placeholders.
            if i != 5 && i != 17 {
                image::RgbaImage::from_pixel(63, 88, image::Rgba([i * 8, 255 - i * 8, 90, 255])).save(&path).unwrap();
            }
            p.cards.push(CardEntry::from_image(&path));
        }
        let layout = p.layout().unwrap();
        let mut said = Vec::new();
        let pdf = p.sheets_pdf("Deck", &SheetsOptions::default(), |done, of| said.push((done, of))).unwrap();
        assert_eq!(said, (0..=30).map(|done| (done, 30)).collect::<Vec<_>>(), "progress card by card");
        // Each card's image, prepared on its own, is in the PDF once and in the order of the cards.
        let mut at = 0;
        for (i, c) in p.cards.iter().enumerate() {
            let Ok(img) = images::prepare_file(&c.image, layout.card.width, layout.card.height, layout.bleed, ColorAdjust::default()) else {
                assert!(i == 5 || i == 17);
                continue;
            };
            let found = pdf[at..].windows(img.jpeg.len()).position(|w| w == img.jpeg.as_slice());
            assert!(found.is_some(), "card {i} in its place");
            at += found.unwrap_or(0) + img.jpeg.len();
        }
        assert_eq!(String::from_utf8_lossy(&pdf).matches("/Subtype /Image").count(), 28);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn progress_stays_with_sheets_that_print_the_same() {
        let card = |n: &str, copies| CardEntry { copies, ..CardEntry::from_image(Path::new(&format!("/x/{n}.png"))) };
        let per = Project::default().layout().unwrap().per_page() as u32;
        // A sheet of a, a sheet of b, and two c.
        let mut p = Project { cards: vec![card("a", per), card("b", per), card("c", 2)], ..Default::default() };
        assert!(p.mark(0..3, |m| m.front = true));
        assert!(p.mark(1..2, |m| m.cut = true));
        assert!(!p.mark(1..2, |m| m.cut = true), "no change");
        assert_eq!(p.marks(1), SheetMarks { front: true, back: false, cut: true });
        assert_eq!(p.marks(7), SheetMarks::default());

        // One more c lands on the last sheet: the first two still print the same.
        let before = p.clone();
        if let Some(c) = p.cards.get_mut(2) {
            c.copies = 3;
        }
        p.edited_from(&before);
        assert_eq!(p.progress.len(), 2);
        assert!(p.marks(0).front && p.marks(1).cut && !p.marks(2).front);

        // Another image for b changes its sheet.
        let before = p.clone();
        if let Some(b) = p.cards.get_mut(1) {
            b.image = "/x/other.png".into();
        }
        p.edited_from(&before);
        assert_eq!(p.progress, [SheetMarks { front: true, ..Default::default() }]);

        // Undone: the sheets as they were get back what was done to them.
        let mut undone = before.clone();
        undone.carry_progress(&p);
        assert_eq!(undone.progress, before.progress);

        // A layout change starts every sheet again.
        let before = p.clone();
        p.layout.bleed_mm += 0.5;
        p.edited_from(&before);
        assert!(p.progress.is_empty());

        // Saved with the project, and only when there's some.
        assert!(!serde_json::to_string(&p).unwrap().contains("progress"));
        p.mark(1..2, |m| m.back = true);
        let text = serde_json::to_string(&p).unwrap();
        assert!(text.contains(r#""progress":[{},{"back":true}]"#), "{text}");
        let back: Project = serde_json::from_str(&text).unwrap();
        assert_eq!(back.marks(1), SheetMarks { back: true, ..Default::default() });
        p.mark(0..2, |m| *m = SheetMarks::default());
        assert!(p.progress.is_empty(), "nothing done is nothing saved");
    }

    #[test]
    fn combined_projects_keep_every_card_once() {
        let card = |name: &str, copies| CardEntry { copies, ..CardEntry::from_image(Path::new(&format!("/x/{name}.png"))) };
        let face = |name: &str, n: &str, copies| CardEntry { set: Some("s".into()), number: Some(n.into()), ..card(name, copies) };
        let mut a = Project { cards: vec![card("sol", 1), face("delver", "1", 2), face("aberration", "1", 2)], ..Project::default() };
        a.layout.bleed_mm = 2.0;
        a.mark(0..1, |m| m.front = true);
        let b = Project { cards: vec![card("bolt", 4), face("delver", "1", 1), face("aberration", "1", 1), card("sol", 3)], ..Project::default() };
        let c = Project::combine(&[&a, &b]);
        let names: Vec<(&str, u32)> = c.cards.iter().map(|e| (e.name.as_str(), e.copies)).collect();
        assert_eq!(names, [("sol", 4), ("delver", 3), ("aberration", 3), ("bolt", 4)]);
        assert_eq!(c.back_face_of(1), Some(2), "the double-faced card stays together");
        assert_eq!((c.layout.bleed_mm, c.progress.len()), (2.0, 0), "the first one's layout, nothing ticked");
        assert_eq!(c.total_cards(), a.total_cards() + b.total_cards());
    }

    #[test]
    fn a_deck_changed_since_the_project_adds_and_cuts_by_name() {
        let card = |name: &str, copies| CardEntry { copies, ..CardEntry::from_image(Path::new(&format!("/x/{name}.png"))) };
        let face = |name: &str, n: &str, copies| CardEntry { set: Some("s".into()), number: Some(n.into()), ..card(name, copies) };
        let token = CardEntry { token: true, ..card("goblin", 2) };
        let project = Project {
            cards: vec![
                card("Sol Ring", 1),
                card("Opt", 4),
                face("Delver of Secrets", "1", 2),
                face("Insectile Aberration", "1", 2),
                token,
                card("Bolt", 2),
            ],
            ..Project::default()
        };
        // Another printing of Sol Ring, one Opt fewer, Delver gone, two more Bolts, and Fire // Ice.
        let deck = vec![
            CardEntry { image: "/y/sol.png".into(), ..card("Sol Ring", 1) },
            card("Opt", 3),
            card("Bolt", 4),
            CardEntry { name: "Fire // Ice".into(), ..face("fire", "2", 1) },
        ];
        let changes = project.changes_to(&deck);
        assert_eq!(changes.added_lines(), [("Bolt".to_owned(), 2), ("Fire // Ice".to_owned(), 1)]);
        assert_eq!(changes.cut, [("Opt".to_owned(), 1), ("Delver of Secrets".to_owned(), 2)]);
        assert_eq!(changes.counts(), (3, 3));

        let mut updated = project.clone();
        updated.apply_changes(&changes);
        let names: Vec<(&str, u32)> = updated.cards.iter().map(|e| (e.name.as_str(), e.copies)).collect();
        assert_eq!(names, [("Sol Ring", 1), ("Opt", 3), ("goblin", 2), ("Bolt", 4), ("Fire // Ice", 1)], "the token stays");
        assert!(updated.changes_to(&deck).is_empty(), "it now matches the deck");
        assert!(project.changes_to(&project.cards).is_empty());
    }

    #[test]
    fn low_resolution_images_are_found_at_card_size() {
        let mut p = Project::default();
        for n in ["large", "small", "unreadable"] {
            p.cards.push(CardEntry::from_image(Path::new(&format!("/x/{n}.png"))));
        }
        let size = |path: &Path| match path.file_stem()?.to_str()? {
            "large" => Some((672, 936)),
            "small" => Some((300, 418)),
            _ => None,
        };
        // Scryfall's large image is about 270 dpi on a Magic card; 300 pixels across is 121.
        let low = p.low_resolution(size);
        assert_eq!(low.len(), 1);
        assert_eq!(low[0].0, 1);
        assert!((low[0].1 - 300.0 / (63.0 / 25.4)).abs() < 0.5, "{low:?}");
        assert!(images::print_dpi((672, 936), (63.0, 88.0)) > 260.0);
        // The same image on a smaller card prints sharper.
        p.layout.card = "japanese".into();
        assert!(p.low_resolution(size).first().is_some_and(|(_, dpi)| *dpi > low[0].1));
    }

    #[test]
    fn filling_the_last_sheet_adds_after_every_card() {
        let img = |n: &str| PathBuf::from(format!("/x/{n}.png"));
        let per = Project::default().layout().unwrap().per_page();
        let mut p = Project {
            cards: vec![
                CardEntry { copies: per as u32, ..CardEntry::from_image(&img("a")) },
                CardEntry { copies: 2, ..face("Delver of Secrets", "isd", "51", &img("d0")) },
                CardEntry { copies: 2, ..face("Insectile Aberration", "isd", "51", &img("d1")) },
            ],
            ..Default::default()
        };
        assert_eq!(p.groups(), vec![0..1, 1..3]);
        assert_eq!(p.empty_spots(), per - 2);
        let first_sheet: Vec<usize> = p.flat_cards().into_iter().take(per).collect();

        // A Delver more lands on the end of the Delvers, both faces.
        let delver = [p.cards[1].clone(), p.cards[2].clone()].map(|c| CardEntry { copies: 1, ..c });
        assert_eq!(p.fill(&delver), vec![1]);
        assert_eq!((p.cards.len(), p.cards[1].copies, p.cards[2].copies), (3, 3, 3));

        // Tokens go on as new entries, as many as fit, and the first sheet doesn't change.
        let tokens: Vec<CardEntry> = (0..per).map(|i| CardEntry { token: true, ..CardEntry::from_image(&img(&format!("t{i}"))) }).collect();
        let used = p.fill(&tokens);
        assert_eq!(used.iter().sum::<u32>() as usize, per - 3);
        assert_eq!(p.empty_spots(), 0);
        assert_eq!(p.layout().unwrap().sheets_needed(p.total_cards()), 2, "no third sheet");
        assert_eq!(p.flat_cards().into_iter().take(per).collect::<Vec<_>>(), first_sheet);
        assert!(p.fill(&delver).iter().all(|&n| n == 0), "full");

        // A card that would read as the back face of the one before it isn't added.
        let mut q = Project { cards: vec![face("Opt", "xln", "65", &img("opt"))], ..Default::default() };
        assert_eq!(q.fill(&[face("Not Opt", "xln", "65", &img("other"))]), vec![0]);
        assert_eq!(q.cards.len(), 1);
        // The same card again is one entry with another copy.
        assert_eq!(q.fill(&[CardEntry { copies: 3, ..face("Opt", "xln", "65", &img("opt")) }]), vec![3]);
        assert_eq!((q.cards.len(), q.cards[0].copies), (1, 4));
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
