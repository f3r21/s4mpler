//! Seam 3 of ADR-0010: composite M1 scenarios (#42), written from the M1 spec (#22)
//! alone. Each one combines several features in one editing session; every expected
//! Pad, boundary and state is a hand-checked literal taken from the spec's rules.

use s4mpler_project::{
    Bank, Channels, ChokeGroup, Chop, ContentHash, Edit, EditError, OpenProject, PadId,
    PadSettings, Project, Release, Source, SourceFrames, SourceId, TriggerMode, VoiceMode,
};

fn pad(bank: Bank, number: u8) -> PadId {
    PadId::new(bank, number).expect("Pads are 1 to 16")
}

fn source(id: u32, file_name: &str, channels: Channels, length: u64) -> Source {
    Source {
        id: SourceId(id),
        file_name: file_name.to_owned(),
        content_hash: ContentHash(format!("sha256:{file_name}")),
        sample_rate: 48_000,
        channels,
        length: SourceFrames(length),
    }
}

fn chop(source: u32, start: u64, end: u64) -> Chop {
    Chop {
        source: SourceId(source),
        start: SourceFrames(start),
        end: SourceFrames(end),
    }
}

/// Creates `chop` with Pad A1 selected in Bank A, as the Chop View does after a tap.
fn create(chop: Chop) -> Edit {
    Edit::CreateChop {
        chop,
        selected: pad(Bank::A, 1),
        bank: Bank::A,
    }
}

/// Applies `edit`, and returns the Project as it is afterwards.
fn apply(open: &mut OpenProject, edit: Edit) -> Project {
    open.apply(edit).expect("the edit applies");
    open.project().clone()
}

fn chop_on(project: &Project, pad: PadId) -> Option<Chop> {
    project.pad(pad).chop
}

/// The spec's example session, as edits: two Sources; the first tapped into 5 Chops,
/// a range of the second made into a Chop; A1 and A2 in Choke Group 1; A3 set to
/// Gate, loop and reverse; A3 moved to the empty B1; A6 and A2 swapped; A4's
/// boundaries moved; A5's Chop deleted. Returns the Project after every edit, the
/// empty Project first.
fn editing_session(open: &mut OpenProject) -> Vec<Project> {
    let mut states = vec![open.project().clone()];
    states.push(apply(
        open,
        Edit::AddSource(source(0, "drums.wav", Channels::Stereo, 48_000)),
    ));
    states.push(apply(
        open,
        Edit::AddSource(source(1, "bass.wav", Channels::Mono, 48_000)),
    ));
    // Five taps at 40, 80, … buffers of 128 frames and a stop at 240: five Chops,
    // each landing on the next empty Pad of Bank A after the selected A1.
    for tap in 0..5_u64 {
        states.push(apply(
            open,
            create(chop(0, 5_120 * (tap + 1), 5_120 * (tap + 2))),
        ));
    }
    states.push(apply(open, create(chop(1, 12_000, 24_000))));
    let choke = PadSettings {
        choke_group: ChokeGroup::new(1).expect("group 1 exists"),
        ..PadSettings::default()
    };
    for number in [1, 2] {
        states.push(apply(
            open,
            Edit::SetPadSettings {
                pad: pad(Bank::A, number),
                settings: choke,
            },
        ));
    }
    states.push(apply(
        open,
        Edit::SetPadSettings {
            pad: pad(Bank::A, 3),
            settings: gate_loop_reverse(),
        },
    ));
    states.push(apply(
        open,
        Edit::MovePad {
            from: pad(Bank::A, 3),
            to: pad(Bank::B, 1),
        },
    ));
    states.push(apply(
        open,
        Edit::MovePad {
            from: pad(Bank::A, 6),
            to: pad(Bank::A, 2),
        },
    ));
    states.push(apply(
        open,
        Edit::SetChopBoundaries {
            pad: pad(Bank::A, 4),
            start: SourceFrames(20_000),
            end: SourceFrames(26_000),
        },
    ));
    states.push(apply(
        open,
        Edit::DeleteChop {
            pad: pad(Bank::A, 5),
        },
    ));
    states
}

fn gate_loop_reverse() -> PadSettings {
    PadSettings {
        trigger_mode: TriggerMode::Gate,
        voice_mode: VoiceMode::Poly,
        looping: true,
        reverse: true,
        release: Release::new(0.01).expect("10 ms is a release"),
        ..PadSettings::default()
    }
}

/// The Pads at the end of [`editing_session`], from the spec's rules: a move onto an
/// empty Pad leaves the source Pad empty, a move onto a full Pad swaps the two, and
/// deleting a Chop empties its Pad.
#[test]
fn m1_ac_07_m1_ac_31_an_editing_session_leaves_every_chop_where_the_spec_puts_it() {
    let mut open = OpenProject::new(Project::new());
    editing_session(&mut open);
    let project = open.project();

    assert_eq!(
        chop_on(project, pad(Bank::A, 1)),
        Some(chop(0, 5_120, 10_240))
    );
    assert_eq!(
        chop_on(project, pad(Bank::A, 2)),
        Some(chop(1, 12_000, 24_000)),
        "A2 holds the swapped-in Chop of the second Source"
    );
    assert_eq!(
        project.pad(pad(Bank::A, 2)).settings,
        PadSettings::default(),
        "A6's default Pad Settings came along"
    );
    assert_eq!(
        chop_on(project, pad(Bank::A, 6)),
        Some(chop(0, 10_240, 15_360))
    );
    assert_eq!(
        project.pad(pad(Bank::A, 6)).settings.choke_group,
        ChokeGroup::new(1).expect("group 1 exists"),
        "A2's Choke Group went with its Chop to A6"
    );
    assert_eq!(chop_on(project, pad(Bank::A, 3)), None, "A3 moved to B1");
    assert_eq!(
        chop_on(project, pad(Bank::B, 1)),
        Some(chop(0, 15_360, 20_480))
    );
    assert_eq!(project.pad(pad(Bank::B, 1)).settings, gate_loop_reverse());
    assert_eq!(
        chop_on(project, pad(Bank::A, 4)),
        Some(chop(0, 20_000, 26_000))
    );
    assert_eq!(
        chop_on(project, pad(Bank::A, 5)),
        None,
        "A5's Chop is deleted"
    );
    let holding: Vec<PadId> = PadId::all()
        .filter(|&id| project.pad(id).chop.is_some())
        .collect();
    assert_eq!(holding.len(), 5, "six Chops made, one deleted: {holding:?}");
}

/// Undo walks the session back one state at a time to the empty Project, redo walks it
/// forward again, and the result saves and loads equal; the loaded Project has no
/// history.
#[test]
fn m1_ac_21_m1_ac_23_an_editing_session_undoes_to_empty_redoes_and_survives_save_and_load() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    let mut open = OpenProject::new(Project::new());
    let states = editing_session(&mut open);

    for (step, expected) in states.iter().rev().skip(1).enumerate() {
        assert!(open.undo(), "undo {step} has an edit to undo");
        assert_eq!(open.project(), expected, "after undo {step}");
    }
    assert!(!open.undo(), "nothing is left to undo");
    assert_eq!(*open.project(), Project::new());
    for (step, expected) in states.iter().skip(1).enumerate() {
        assert!(open.redo(), "redo {step} has an edit to redo");
        assert_eq!(open.project(), expected, "after redo {step}");
    }
    assert!(!open.redo(), "nothing is left to redo");

    open.save(&folder).expect("the Project saves");
    let mut loaded = OpenProject::load(&folder).expect("the Project loads");
    assert_eq!(loaded.project(), open.project());
    assert!(!loaded.undo(), "loading a Project clears history");
}

/// A refused edit in the middle of a session neither changes the Project nor enters
/// the history: the next undo takes back the edit before it, and redo is kept.
#[test]
fn m1_ac_10_m1_ac_21_a_refused_edit_mid_session_leaves_project_and_history_alone() {
    let mut open = OpenProject::new(Project::new());
    let states = editing_session(&mut open);
    assert!(open.undo(), "undo the deletion of A5's Chop");
    let before = open.project().clone();

    for refused in [
        create(chop(0, 30_000, 30_000)),
        create(chop(0, 40_000, 48_001)),
        create(chop(7, 0, 100)),
        Edit::DeleteChop {
            pad: pad(Bank::A, 3),
        },
    ] {
        assert!(
            open.apply(refused.clone()).is_err(),
            "{refused:?} is refused"
        );
        assert_eq!(*open.project(), before, "{refused:?} changes nothing");
    }

    assert!(open.redo(), "the refused edits kept the redo");
    assert_eq!(open.project(), states.last().expect("a final state"));
    assert!(open.undo() && open.undo());
    assert_eq!(open.project(), &states[states.len() - 3]);
}

/// 64 Chops fill Bank A, then B, C and D in Pad order; a 65th fails and leaves the
/// Project unchanged; with two Pads emptied, a new Chop goes to the current Bank's
/// next empty Pad first, and from a full Bank D on to the following Banks.
#[test]
fn m1_ac_10_sixty_four_chops_fill_every_bank_in_order_and_a_65th_fails() {
    let mut open = OpenProject::new(Project::new());
    open.apply(Edit::AddSource(source(
        0,
        "long.wav",
        Channels::Stereo,
        480_000,
    )))
    .expect("the Source is new");
    for index in 0..64_u64 {
        open.apply(create(chop(0, index * 100, index * 100 + 50)))
            .expect("an empty Pad is left");
    }
    for (index, id) in (0_u64..).zip(PadId::all()) {
        assert_eq!(
            chop_on(open.project(), id),
            Some(chop(0, index * 100, index * 100 + 50)),
            "Chop {index} is on {id:?}"
        );
    }
    let full = open.project().clone();

    assert_eq!(
        open.apply(create(chop(0, 0, 10))),
        Err(EditError::AllPadsHoldChops)
    );
    assert_eq!(*open.project(), full, "the 65th Chop changes nothing");

    open.apply(Edit::DeleteChop {
        pad: pad(Bank::A, 3),
    })
    .expect("A3 holds a Chop");
    open.apply(Edit::DeleteChop {
        pad: pad(Bank::C, 5),
    })
    .expect("C5 holds a Chop");
    open.apply(Edit::CreateChop {
        chop: chop(0, 1, 2),
        selected: pad(Bank::C, 1),
        bank: Bank::C,
    })
    .expect("C5 is empty");
    assert_eq!(
        chop_on(open.project(), pad(Bank::C, 5)),
        Some(chop(0, 1, 2))
    );
    open.apply(Edit::CreateChop {
        chop: chop(0, 3, 4),
        selected: pad(Bank::D, 16),
        bank: Bank::D,
    })
    .expect("A3 is empty");
    assert_eq!(
        chop_on(open.project(), pad(Bank::A, 3)),
        Some(chop(0, 3, 4))
    );
    assert_eq!(
        open.apply(create(chop(0, 0, 10))),
        Err(EditError::AllPadsHoldChops)
    );

    for _ in 0..4 {
        assert!(open.undo());
    }
    assert_eq!(
        *open.project(),
        full,
        "four undos return to the full Project"
    );
}

/// Saved after the session, edited further, then given a recovery copy: the folder
/// offers the newer recovery copy, which holds the further edits, while `project.json`
/// still holds the saved state; saving again makes `project.json` the newest.
#[test]
fn m1_ac_24_a_recovery_copy_written_after_a_save_holds_the_later_edits() {
    let temp = tempfile::tempdir().expect("a temporary folder");
    let folder = temp.path().join("Beat.s4mpler");
    let mut open = OpenProject::new(Project::new());
    editing_session(&mut open);
    open.save(&folder).expect("the Project saves");
    let saved = open.project().clone();
    assert!(!Project::has_newer_recovery(&folder));

    open.apply(Edit::SetPadSettings {
        pad: pad(Bank::A, 1),
        settings: gate_loop_reverse(),
    })
    .expect("A1 exists");
    open.project()
        .save_recovery(&folder)
        .expect("the recovery copy is written");

    assert!(Project::has_newer_recovery(&folder));
    assert_eq!(
        &Project::load_recovery(&folder).expect("the recovery copy loads"),
        open.project()
    );
    assert_eq!(Project::load(&folder).expect("project.json loads"), saved);

    open.save(&folder).expect("the Project saves again");
    assert!(!Project::has_newer_recovery(&folder));
    assert_eq!(&Project::load(&folder).expect("loads"), open.project());
}
