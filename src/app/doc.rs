//! One open project: its file, undo history, the sheet on screen and the selection.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::layout::{LayoutError, PageLayout};
use crate::project::{Project, ProjectError};

const UNDO_LIMIT: usize = 100;
/// Edits with the same key closer together than this are one undo step (a drag, typing).
const COALESCE_SECONDS: f64 = 1.0;

pub struct Doc {
    pub id: u64,
    pub project: Project,
    pub path: Option<PathBuf>,
    /// A name for an unsaved project, such as the deck it was imported from.
    pub name: Option<String>,
    pub dirty: bool,
    undo: Vec<Project>,
    redo: Vec<Project>,
    last_edit: Option<(&'static str, f64)>,
    /// The sheet on screen (0-based).
    pub sheet: usize,
    /// The selected card entry.
    pub selected: Option<usize>,
    pub layout: Result<PageLayout, LayoutError>,
    /// Sheets sent to the printer / cut in this session.
    pub printed: bool,
    pub cut: BTreeSet<usize>,
}

impl Doc {
    pub fn new(id: u64, project: Project, path: Option<PathBuf>) -> Self {
        let layout = project.layout();
        Self {
            id,
            project,
            path,
            name: None,
            dirty: false,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: None,
            sheet: 0,
            selected: None,
            layout,
            printed: false,
            cut: BTreeSet::new(),
        }
    }

    pub fn open(id: u64, path: &Path) -> Result<Self, ProjectError> {
        Ok(Self::new(id, Project::load(path)?, Some(path.to_path_buf())))
    }

    pub fn title(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .or_else(|| self.name.clone())
            .unwrap_or_else(|| "Untitled".into())
    }

    pub fn sheets(&self) -> usize {
        self.layout.as_ref().map_or(0, |l| l.sheets_needed(self.project.total_cards()))
    }

    pub fn relayout(&mut self) {
        self.layout = self.project.layout();
        self.sheet = self.sheet.min(self.sheets().saturating_sub(1));
        if self.selected.is_some_and(|s| s >= self.project.cards.len()) {
            self.selected = None;
        }
    }

    /// Change the project as one undo step.
    pub fn edit(&mut self, f: impl FnOnce(&mut Project)) {
        self.edit_keyed("", 0.0, f);
    }

    /// Change the project; consecutive edits with the same non-empty `key` within a second of
    /// each other share one undo step.
    pub fn edit_keyed(&mut self, key: &'static str, now: f64, f: impl FnOnce(&mut Project)) {
        let before = self.project.clone();
        f(&mut self.project);
        if self.project == before {
            return;
        }
        let coalesce = !key.is_empty() && self.last_edit.is_some_and(|(k, t)| k == key && now - t < COALESCE_SECONDS);
        if !coalesce {
            self.undo.push(before);
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
        }
        self.last_edit = (!key.is_empty()).then_some((key, now));
        self.redo.clear();
        self.dirty = true;
        self.cut.clear();
        self.printed = false;
        self.relayout();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(&mut self.project, prev));
        self.after_history();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(&mut self.project, next));
        self.after_history();
        true
    }

    fn after_history(&mut self) {
        self.last_edit = None;
        self.dirty = true;
        self.relayout();
    }

    pub fn save_to(&mut self, path: &Path) -> Result<(), ProjectError> {
        self.project.save(path)?;
        self.path = Some(path.to_path_buf());
        self.dirty = false;
        Ok(())
    }

    /// The entry index of the card in `slot` of the sheet on screen.
    pub fn entry_at(&self, slot: usize) -> Option<usize> {
        let per = self.layout.as_ref().ok()?.per_page();
        self.project.flat_cards().get(self.sheet * per + slot).copied()
    }

    /// The first sheet showing entry `e`.
    pub fn sheet_of(&self, e: usize) -> Option<usize> {
        let per = self.layout.as_ref().ok()?.per_page().max(1);
        self.project.flat_cards().iter().position(|&x| x == e).map(|i| i / per)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::CardEntry;

    fn card(n: &str) -> CardEntry {
        CardEntry::from_image(Path::new(&format!("/x/{n}.png")))
    }

    #[test]
    fn undo_and_redo_restore_the_project() {
        let mut d = Doc::new(1, Project::default(), None);
        d.edit(|p| p.cards.push(card("a")));
        d.edit(|p| p.cards.push(card("b")));
        assert!(d.undo());
        assert_eq!(d.project.cards.len(), 1);
        assert!(d.redo());
        assert_eq!(d.project.cards.len(), 2);
        assert!(!d.redo());
    }

    #[test]
    fn drags_are_one_undo_step() {
        let mut d = Doc::new(1, Project::default(), None);
        for (i, t) in [0.0, 0.1, 0.2, 0.3].iter().enumerate() {
            d.edit_keyed("bleed", *t, |p| p.layout.bleed_mm = 1.0 + i as f64 * 0.1);
        }
        d.edit_keyed("bleed", 5.0, |p| p.layout.bleed_mm = 2.0);
        assert!(d.undo());
        assert!((d.project.layout.bleed_mm - 1.3).abs() < 1e-9);
        assert!(d.undo());
        assert!((d.project.layout.bleed_mm - 1.0).abs() < 1e-9);
        assert!(!d.can_undo());
    }

    #[test]
    fn no_op_edits_leave_no_history() {
        let mut d = Doc::new(1, Project::default(), None);
        d.edit(|_| {});
        assert!(!d.can_undo() && !d.dirty);
    }

    #[test]
    fn slots_map_to_entries_across_sheets() {
        let mut d = Doc::new(1, Project::default(), None);
        d.edit(|p| {
            p.cards.push(CardEntry { copies: 7, ..card("a") });
            p.cards.push(CardEntry { copies: 3, ..card("b") });
        });
        assert_eq!(d.sheets(), 2);
        assert_eq!(d.entry_at(7), Some(1));
        d.sheet = 1;
        assert_eq!(d.entry_at(1), Some(1));
        assert_eq!(d.entry_at(2), None);
        assert_eq!(d.sheet_of(1), Some(0));
    }
}
