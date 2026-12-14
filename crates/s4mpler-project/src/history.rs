//! An open Project with its undo and redo history.

use std::collections::VecDeque;
use std::path::Path;

use crate::project::Undo;
use crate::{
    Applied, Edit, EditError, Hit, PadPress, PatternId, Project, ProjectFileError, Quantize, Source,
};

/// How many edits the history can undo.
pub const HISTORY_DEPTH: usize = 200;

/// A Project being edited: every change goes through [`OpenProject::apply`], so it can
/// be undone and redone. Loading a Project starts with an empty history.
#[derive(Debug)]
pub struct OpenProject {
    project: Project,
    /// Applied edits, oldest first, each with what undoes it.
    undo: VecDeque<(Edit, Undo)>,
    /// Undone edits, most recently undone last.
    redo: Vec<Edit>,
}

impl OpenProject {
    /// Opens `project` with an empty history.
    #[must_use]
    pub fn new(project: Project) -> Self {
        Self {
            project,
            undo: VecDeque::new(),
            redo: Vec::new(),
        }
    }

    /// Loads the Project saved in `folder`, with an empty history.
    pub fn load(folder: &Path) -> Result<Self, ProjectFileError> {
        Project::load(folder).map(Self::new)
    }

    /// Saves the Project into `folder`; see [`Project::save`].
    pub fn save(&self, folder: &Path) -> Result<(), ProjectFileError> {
        self.project.save(folder)
    }

    /// The Project in its current state.
    #[must_use]
    pub fn project(&self) -> &Project {
        &self.project
    }

    /// Applies `edit` and records it in the history, dropping the oldest edit past
    /// [`HISTORY_DEPTH`] and everything that could be redone. A refused edit changes
    /// neither the Project nor the history.
    pub fn apply(&mut self, edit: Edit) -> Result<Applied, EditError> {
        let undo = self.project.apply(&edit)?;
        let applied = undo.applied();
        self.record(edit, undo);
        self.redo.clear();
        Ok(applied)
    }

    /// Records `press` into a Pattern as one edit, moved as `quantize` says, and returns
    /// the Hit it added. Returns `None`, and changes neither the Project nor the history,
    /// when the press was too early in the Count-in or its Pad already has a Hit there.
    ///
    /// Refuses a press whose place is past the Pattern's end, which happens in the pass the
    /// Pattern was shortened in.
    pub fn record_hit(
        &mut self,
        pattern: PatternId,
        press: PadPress,
        quantize: Quantize,
    ) -> Result<Option<Hit>, EditError> {
        let target = self
            .project
            .pattern(pattern)
            .ok_or(EditError::UnknownPattern(pattern))?;
        let Some(hit) = press.to_hit(target, quantize) else {
            return Ok(None);
        };
        if target.find_hit(hit.pad, hit.tick).is_ok() {
            return Ok(None);
        }
        self.apply(Edit::AddHit { pattern, hit })?;
        Ok(Some(hit))
    }

    /// The edit [`OpenProject::undo`] undoes next, if any.
    #[must_use]
    pub fn next_undo(&self) -> Option<&Edit> {
        self.undo.back().map(|(edit, _)| edit)
    }

    /// The edit [`OpenProject::redo`] redoes next, if any.
    #[must_use]
    pub fn next_redo(&self) -> Option<&Edit> {
        self.redo.last()
    }

    /// Undoes the most recent edit. Returns `false` when there is none.
    pub fn undo(&mut self) -> bool {
        let Some((edit, undo)) = self.undo.pop_back() else {
            return false;
        };
        self.project.revert(undo);
        self.redo.push(edit);
        true
    }

    /// Redoes the most recently undone edit. Returns `false` when there is none.
    pub fn redo(&mut self) -> bool {
        let Some(edit) = self.redo.pop() else {
            return false;
        };
        let undo = self.project.apply(&edit).expect(
            "an undone edit applies again: the Project is back in the state it first applied to",
        );
        self.record(edit, undo);
        true
    }

    /// The Sources a redo can bring back: those whose import was undone.
    pub fn undone_sources(&self) -> impl Iterator<Item = &Source> {
        self.redo.iter().filter_map(|edit| match edit {
            Edit::AddSource(source) => Some(source),
            _ => None,
        })
    }

    fn record(&mut self, edit: Edit, undo: Undo) {
        if self.undo.len() == HISTORY_DEPTH {
            self.undo.pop_front();
        }
        self.undo.push_back((edit, undo));
    }
}
