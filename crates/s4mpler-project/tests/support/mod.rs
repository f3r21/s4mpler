//! What the tests of undoable commands share.

use s4mpler_project::{Edit, EditError, OpenProject};

/// Applies `edit` to `open`, then checks that undo returns the state before it and redo
/// the state after it (M2-AC-20). Leaves `open` in the state after the edit.
pub fn apply_undo_and_redo(open: &mut OpenProject, edit: Edit) {
    let before = open.project().clone();
    open.apply(edit).expect("edit applies");
    let after = open.project().clone();
    assert_ne!(after, before, "the edit changes the Project");

    assert!(open.undo(), "undo");
    assert_eq!(open.project(), &before, "state after undo");
    assert!(open.redo(), "redo");
    assert_eq!(open.project(), &after, "state after redo");
}

/// Fails unless `open` refuses `edit` with `error` and the Project stays the same.
pub fn assert_refused(open: &mut OpenProject, edit: Edit, error: EditError) {
    let before = open.project().clone();
    assert_eq!(open.apply(edit), Err(error));
    assert_eq!(open.project(), &before, "a refused edit changes nothing");
}
