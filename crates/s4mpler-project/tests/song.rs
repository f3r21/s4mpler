//! Project seam (ADR-0010 seam 3): the Song and its Song Entries, edited through
//! undoable commands.

mod support;

use s4mpler_project::{Edit, EditError, OpenProject, PatternId, Project, Repeats, SongEntry};
use support::{apply_undo_and_redo, assert_refused};

fn entry(pattern: PatternId, repeats: u8) -> SongEntry {
    SongEntry {
        pattern,
        repeats: Repeats::new(repeats).expect("1 to 99 repeats"),
    }
}

/// A Project with two Patterns whose Song holds each `(pattern, repeats)` of `entries`,
/// where `pattern` is 0 or 1, and the ids of the Patterns.
fn song_of(entries: &[(usize, u8)]) -> (OpenProject, [PatternId; 2]) {
    let mut open = OpenProject::new(Project::new());
    open.apply(Edit::CreatePattern).expect("create a Pattern");
    let [first, second] = open.project().patterns() else {
        panic!("two Patterns");
    };
    let ids = [first.id, second.id];
    for &(pattern, repeats) in entries {
        open.apply(Edit::AddSongEntry(entry(ids[pattern], repeats)))
            .expect("add Song Entry");
    }
    (open, ids)
}

#[test]
fn a_new_project_has_an_empty_song() {
    assert_eq!(Project::new().song(), []);
}

#[test]
fn m2_ac_20_add_song_entry_adds_it_after_the_others_and_undoes() {
    let (mut open, [first, second]) = song_of(&[(1, 4)]);

    apply_undo_and_redo(&mut open, Edit::AddSongEntry(entry(first, 2)));

    assert_eq!(open.project().song(), [entry(second, 4), entry(first, 2)]);
}

#[test]
fn m2_ac_20_insert_song_entry_adds_it_before_the_one_at_its_index_and_undoes() {
    for (index, repeats) in [(0, [9, 1, 2]), (1, [1, 9, 2]), (2, [1, 2, 9])] {
        let (mut open, [first, _]) = song_of(&[(0, 1), (0, 2)]);
        let insert = |index| Edit::InsertSongEntry {
            index,
            entry: entry(first, 9),
        };

        apply_undo_and_redo(&mut open, insert(index));

        let expected = repeats.map(|repeats| entry(first, repeats));
        assert_eq!(open.project().song(), expected, "at {index}");
        assert_refused(&mut open, insert(4), EditError::NoSongEntry(4));
    }
}

#[test]
fn m2_ac_19_a_257th_song_entry_is_refused() {
    let (mut open, [first, _]) = song_of(&[(0, 1); 256]);
    assert_eq!(open.project().song().len(), 256);

    assert_refused(
        &mut open,
        Edit::AddSongEntry(entry(first, 1)),
        EditError::TooManySongEntries,
    );
    assert_refused(
        &mut open,
        Edit::InsertSongEntry {
            index: 0,
            entry: entry(first, 1),
        },
        EditError::TooManySongEntries,
    );
}

#[test]
fn m2_ac_19_a_song_entry_repeats_1_to_99_times() {
    assert!(Repeats::new(0).is_err());
    assert!(Repeats::new(1).is_ok());
    assert!(Repeats::new(99).is_ok());
    assert!(Repeats::new(100).is_err());
}

#[test]
fn a_song_entry_of_an_unknown_pattern_is_refused() {
    let (mut open, [first, _]) = song_of(&[]);
    open.apply(Edit::DeletePattern(first)).expect("delete");

    assert_refused(
        &mut open,
        Edit::AddSongEntry(entry(first, 1)),
        EditError::UnknownPattern(first),
    );
}

#[test]
fn m2_ac_20_remove_song_entry_undoes_and_redoes() {
    let (mut open, [first, second]) = song_of(&[(0, 1), (1, 2), (0, 3)]);

    apply_undo_and_redo(&mut open, Edit::RemoveSongEntry(1));

    assert_eq!(open.project().song(), [entry(first, 1), entry(first, 3)]);
    assert_eq!(open.project().patterns().len(), 2, "the Pattern stays");
    assert!(open.project().pattern(second).is_some());
    assert_refused(
        &mut open,
        Edit::RemoveSongEntry(2),
        EditError::NoSongEntry(2),
    );
}

#[test]
fn m2_ac_20_move_song_entry_undoes_and_redoes() {
    for (from, to, repeats) in [
        (0, 2, [2, 3, 1, 4]),
        (3, 1, [1, 4, 2, 3]),
        (0, 3, [2, 3, 4, 1]),
        (3, 0, [4, 1, 2, 3]),
    ] {
        let (mut open, [first, _]) = song_of(&[(0, 1), (0, 2), (0, 3), (0, 4)]);

        apply_undo_and_redo(&mut open, Edit::MoveSongEntry { from, to });

        let expected = repeats.map(|repeats| entry(first, repeats));
        assert_eq!(open.project().song(), expected, "from {from} to {to}");
    }
}

#[test]
fn moving_a_song_entry_from_or_to_past_the_end_is_refused() {
    let (mut open, _) = song_of(&[(0, 1), (1, 2)]);

    for (from, to) in [(2, 0), (0, 2)] {
        assert_refused(
            &mut open,
            Edit::MoveSongEntry { from, to },
            EditError::NoSongEntry(2),
        );
    }
}

#[test]
fn m2_ac_20_set_song_entry_repeats_undoes_and_redoes() {
    let (mut open, [first, second]) = song_of(&[(0, 1), (1, 2)]);
    let repeats = Repeats::new(99).expect("1 to 99 repeats");

    apply_undo_and_redo(&mut open, Edit::SetSongEntryRepeats { index: 1, repeats });

    assert_eq!(open.project().song(), [entry(first, 1), entry(second, 99)]);
    assert_refused(
        &mut open,
        Edit::SetSongEntryRepeats { index: 2, repeats },
        EditError::NoSongEntry(2),
    );
}

#[test]
fn m2_ac_20_delete_pattern_removes_its_song_entries_and_undo_puts_them_back_in_their_places() {
    let (mut open, [first, second]) = song_of(&[(0, 1), (1, 2), (0, 3), (0, 4), (1, 5)]);

    apply_undo_and_redo(&mut open, Edit::DeletePattern(first));

    assert!(open.project().pattern(first).is_none());
    assert_eq!(open.project().song(), [entry(second, 2), entry(second, 5)]);
}
