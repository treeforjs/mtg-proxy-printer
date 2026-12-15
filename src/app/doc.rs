//! One open project: its file, undo history, the sheet on screen and the selection.

use std::ops::Range;
use std::path::{Path, PathBuf};

use super::design::View;
use crate::layout::{LayoutError, PageLayout};
use crate::project::{Project, ProjectError, SheetMarks};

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
    /// The sheets to print when only some are wanted (0-based); None for all of them.
    pub range: Option<Range<usize>>,
    /// Counts changes, so an autosave can tell whether it has the latest.
    pub revision: u64,
    /// The revision of the copy kept in case of a crash, if one is kept.
    pub autosaved: Option<u64>,
    /// Where a design's canvas looks, and what's selected on it.
    pub view: View,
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
            range: None,
            revision: 0,
            autosaved: None,
            view: View::default(),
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
        let sheets = self.sheets();
        self.sheet = self.sheet.min(sheets.saturating_sub(1));
        if let Some(r) = &mut self.range {
            r.end = r.end.min(sheets);
        }
        if self.range.as_ref().is_some_and(|r| r.is_empty()) {
            self.range = None;
        }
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
        self.project.edited_from(&before);
        let coalesce = !key.is_empty() && self.last_edit.is_some_and(|(k, t)| k == key && now - t < COALESCE_SECONDS);
        if !coalesce {
            self.undo.push(before);
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
        }
        self.last_edit = (!key.is_empty()).then_some((key, now));
        self.redo.clear();
        self.changed();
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
        let current = std::mem::replace(&mut self.project, prev);
        self.after_history(&current);
        self.redo.push(current);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else { return false };
        let current = std::mem::replace(&mut self.project, next);
        self.after_history(&current);
        self.undo.push(current);
        true
    }

    /// What's been done to the sheets isn't undone: it carries over to every sheet that
    /// prints the same.
    fn after_history(&mut self, before: &Project) {
        self.project.carry_progress(before);
        self.last_edit = None;
        self.changed();
        self.relayout();
    }

    /// Unsaved changes, newer than any autosave.
    fn changed(&mut self) {
        self.dirty = true;
        self.revision += 1;
    }

    /// Save the project to `path`. When the file there was saved by another version of the
    /// app, it's kept beside it, and where is returned.
    pub fn save_to(&mut self, path: &Path) -> Result<Option<PathBuf>, ProjectError> {
        let kept = self.project.save(path)?;
        self.path = Some(path.to_path_buf());
        self.dirty = false;
        Ok(kept)
    }

    /// Change what's been done to `sheets`. Not an undo step, but saved with the project.
    pub fn mark(&mut self, sheets: Range<usize>, f: impl Fn(&mut SheetMarks)) {
        let sheets = sheets.start..sheets.end.min(self.sheets());
        if self.project.mark(sheets, f) {
            self.changed();
        }
    }

    /// The sheets chosen to print: the range, or every sheet.
    pub fn print_range(&self) -> Range<usize> {
        self.range.clone().unwrap_or(0..self.sheets())
    }

    /// From the first sheet that still needs its front printed (or its back, once every front
    /// is printed and `backs` print) to the last sheet: where a run left off. None when it's
    /// all done.
    pub fn rest(&self, backs: bool) -> Option<Range<usize>> {
        let sheets = self.sheets();
        let first = |undone: &dyn Fn(SheetMarks) -> bool| (0..sheets).find(|&s| undone(self.project.marks(s)));
        let start = first(&|m| !m.front).or_else(|| if backs { first(&|m| !m.back) } else { None })?;
        Some(start..sheets)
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

    #[test]
    fn progress_survives_edits_and_undo_where_sheets_print_the_same() {
        let mut d = Doc::new(1, Project::default(), None);
        d.edit(|p| p.cards.push(CardEntry { copies: 20, ..card("a") }));
        d.dirty = false;
        d.mark(0..9, |m| m.front = true);
        assert!(d.dirty, "saved with the project");
        assert_eq!(d.project.progress.len(), 3, "only the sheets there are");
        assert_eq!(d.undo.len(), 1, "marking isn't an undo step");
        assert_eq!(d.rest(true), Some(0..3), "every front printed: the backs are next");
        assert_eq!(d.rest(false), None);

        d.edit(|p| p.cards.push(card("b")));
        assert!(d.project.marks(1).front && !d.project.marks(2).front, "b lands on the last sheet");
        d.mark(0..1, |m| m.cut = true);
        assert!(d.undo());
        assert!(d.project.marks(0).cut, "done since the edit, on a sheet the undo doesn't change");
        assert!(d.project.marks(2).front, "the last sheet as it was, when its front was printed");
        assert!(d.redo());
        assert!(d.project.marks(0).cut && !d.project.marks(2).front);
        assert_eq!(d.rest(false), Some(2..3));

        d.range = Some(1..3);
        d.edit(|p| p.cards.clear());
        assert_eq!(d.range, None, "no sheets left to choose from");
        assert_eq!(d.print_range(), 0..0);
    }
}
