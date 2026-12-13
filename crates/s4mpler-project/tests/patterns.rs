//! Project seam (ADR-0010 seam 3): Patterns, their Hits, the Project Tempo and the
//! Metronome volume, edited through undoable commands.

use s4mpler_project::{
    Bank, Bars, Edit, EditError, Hit, OpenProject, PadId, Pattern, PatternId, Project,
    ProjectTempo, Swing, SwingAmount, SwingResolution, Ticks, TimeSignature, Velocity, Volume,
};

/// Fails unless `pattern` is as M2-AC-01 says a new one is.
fn assert_is_new(pattern: &Pattern) {
    assert_eq!(pattern.bars.get(), 1);
    assert_eq!(pattern.time_signature, TimeSignature::FourFour);
    assert_eq!(pattern.swing.amount.get(), 50);
    assert_eq!(pattern.swing.resolution, SwingResolution::Sixteenth);
    assert_eq!(pattern.hits, []);
}

/// Applies `edit` to `open`, then checks that undo returns the state before it and redo
/// the state after it (M2-AC-20). Leaves `open` in the state after the edit.
fn apply_undo_and_redo(open: &mut OpenProject, edit: Edit) {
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
fn assert_refused(open: &mut OpenProject, edit: Edit, error: EditError) {
    let before = open.project().clone();
    assert_eq!(open.apply(edit), Err(error));
    assert_eq!(open.project(), &before, "a refused edit changes nothing");
}

fn names(open: &OpenProject) -> Vec<&str> {
    let patterns = open.project().patterns().iter();
    patterns.map(|pattern| pattern.name.as_str()).collect()
}

/// A Project with two Patterns, "Pattern 1" and "Pattern 2", and their ids.
fn two_patterns() -> (OpenProject, [PatternId; 2]) {
    let mut open = OpenProject::new(Project::new());
    open.apply(Edit::CreatePattern).expect("create a Pattern");
    let [first, second] = open.project().patterns() else {
        panic!("two Patterns");
    };
    let ids = [first.id, second.id];
    (open, ids)
}

#[test]
fn m2_ac_01_a_new_project_has_one_new_pattern() {
    let project = Project::new();

    let [pattern] = project.patterns() else {
        panic!("one Pattern, not {}", project.patterns().len());
    };
    assert_is_new(pattern);
}

#[test]
fn m2_ac_01_m2_ac_20_create_pattern_adds_a_new_pattern_and_undoes() {
    let mut open = OpenProject::new(Project::new());
    let id = open.project().next_pattern_id();

    apply_undo_and_redo(&mut open, Edit::CreatePattern);

    assert_eq!(names(&open), ["Pattern 1", "Pattern 2"]);
    assert_is_new(open.project().pattern(id).expect("the id given beforehand"));
}

#[test]
fn m2_ac_01_a_100th_pattern_is_refused() {
    let mut open = OpenProject::new(Project::new());
    for _ in 2..=99 {
        open.apply(Edit::CreatePattern).expect("up to 99 Patterns");
    }
    assert_eq!(open.project().patterns().len(), 99);

    assert_refused(&mut open, Edit::CreatePattern, EditError::TooManyPatterns);
}

#[test]
fn m2_ac_20_duplicate_pattern_adds_an_equal_pattern_after_it_and_undoes() {
    let (mut open, first) = pattern_with(&[hit(0, pad(Bank::A, 1))]);
    let id = open.project().next_pattern_id();

    apply_undo_and_redo(&mut open, Edit::DuplicatePattern(first));

    assert_eq!(names(&open), ["Pattern 1", "Pattern 1 copy", "Pattern 2"]);
    let copy = open.project().pattern(id).expect("the id given beforehand");
    let original = open.project().pattern(first).expect("still there");
    assert_eq!(
        copy,
        &Pattern {
            id,
            name: "Pattern 1 copy".into(),
            ..original.clone()
        }
    );
}

#[test]
fn m2_ac_01_duplicating_one_of_99_patterns_is_refused() {
    let (mut open, [first, _]) = two_patterns();
    for _ in 3..=99 {
        open.apply(Edit::DuplicatePattern(first))
            .expect("up to 99 Patterns");
    }

    assert_refused(
        &mut open,
        Edit::DuplicatePattern(first),
        EditError::TooManyPatterns,
    );
}

#[test]
fn m2_ac_20_rename_pattern_undoes_and_redoes() {
    let (mut open, [first, _]) = two_patterns();

    apply_undo_and_redo(
        &mut open,
        Edit::RenamePattern {
            pattern: first,
            name: "Verse".into(),
        },
    );

    assert_eq!(names(&open), ["Verse", "Pattern 2"]);
}

#[test]
fn m2_ac_20_delete_pattern_removes_it_and_undo_puts_it_back_in_its_place() {
    let (mut open, [first, second]) = two_patterns();

    apply_undo_and_redo(&mut open, Edit::DeletePattern(first));

    assert_eq!(names(&open), ["Pattern 2"]);
    assert_refused(
        &mut open,
        Edit::DeletePattern(second),
        EditError::LastPattern,
    );
}

#[test]
fn edits_of_a_deleted_pattern_are_refused() {
    let (mut open, [first, _]) = two_patterns();
    open.apply(Edit::DeletePattern(first)).expect("delete");

    let rename = Edit::RenamePattern {
        pattern: first,
        name: "Gone".into(),
    };
    for edit in [
        Edit::DuplicatePattern(first),
        rename,
        Edit::DeletePattern(first),
    ] {
        assert_refused(&mut open, edit, EditError::UnknownPattern(first));
    }
}

fn pad(bank: Bank, number: u8) -> PadId {
    PadId::new(bank, number).expect("a Pad number from 1 to 16")
}

/// A Hit of one 1/16 at velocity 100.
fn hit(tick: u32, pad: PadId) -> Hit {
    Hit {
        tick: Ticks(tick),
        pad,
        velocity: Velocity::new(100).expect("a velocity"),
        length: Ticks(240),
    }
}

/// A Project whose first Pattern holds `hits`, and the id of that Pattern.
fn pattern_with(hits: &[Hit]) -> (OpenProject, PatternId) {
    let (mut open, [pattern, _]) = two_patterns();
    for &hit in hits {
        open.apply(Edit::AddHit { pattern, hit }).expect("add Hit");
    }
    (open, pattern)
}

fn hits(open: &OpenProject, pattern: PatternId) -> &[Hit] {
    &open.project().pattern(pattern).expect("the Pattern").hits
}

#[test]
fn m2_ac_20_add_hit_keeps_hits_in_order_of_tick_then_pad_and_undoes() {
    let (a1, d16) = (pad(Bank::A, 1), pad(Bank::D, 16));
    let (mut open, pattern) = pattern_with(&[hit(960, d16), hit(0, d16)]);

    apply_undo_and_redo(
        &mut open,
        Edit::AddHit {
            pattern,
            hit: hit(960, a1),
        },
    );

    assert_eq!(
        hits(&open, pattern),
        [hit(0, d16), hit(960, a1), hit(960, d16)]
    );
}

#[test]
fn a_second_hit_of_a_pad_at_a_tick_is_refused() {
    let a1 = pad(Bank::A, 1);
    let (mut open, pattern) = pattern_with(&[hit(480, a1)]);
    let louder = Hit {
        velocity: Velocity::MAX,
        ..hit(480, a1)
    };

    let tick = Ticks(480);
    assert_refused(
        &mut open,
        Edit::AddHit {
            pattern,
            hit: louder,
        },
        EditError::DuplicateHit { pad: a1, tick },
    );
}

#[test]
fn a_hit_past_the_end_of_its_pattern_is_refused() {
    let a1 = pad(Bank::A, 1);
    // One bar of 4/4 is 3840 ticks, so its last tick is 3839.
    let (mut open, pattern) = pattern_with(&[hit(3839, a1)]);

    let past_end = Edit::AddHit {
        pattern,
        hit: hit(3840, a1),
    };
    assert_refused(&mut open, past_end, EditError::HitPastEnd(Ticks(3840)));
}

#[test]
fn m2_ac_20_remove_hit_undoes_and_redoes() {
    let (a1, a2) = (pad(Bank::A, 1), pad(Bank::A, 2));
    let (mut open, pattern) = pattern_with(&[hit(0, a1), hit(0, a2), hit(240, a1)]);
    let remove = Edit::RemoveHit {
        pattern,
        pad: a1,
        tick: Ticks(0),
    };

    apply_undo_and_redo(&mut open, remove.clone());

    assert_eq!(hits(&open, pattern), [hit(0, a2), hit(240, a1)]);
    let tick = Ticks(0);
    assert_refused(&mut open, remove, EditError::NoHit { pad: a1, tick });
}

#[test]
fn m2_ac_20_set_hit_velocity_undoes_and_redoes() {
    let (a1, a2) = (pad(Bank::A, 1), pad(Bank::A, 2));
    let (mut open, pattern) = pattern_with(&[hit(0, a1), hit(0, a2)]);
    let velocity = Velocity::new(1).expect("a velocity");

    apply_undo_and_redo(
        &mut open,
        Edit::SetHitVelocity {
            pattern,
            pad: a2,
            tick: Ticks(0),
            velocity,
        },
    );

    let changed = Hit {
        velocity,
        ..hit(0, a2)
    };
    assert_eq!(hits(&open, pattern), [hit(0, a1), changed]);
}

#[test]
fn m2_ac_20_set_hit_length_undoes_and_redoes() {
    let (a1, a2) = (pad(Bank::A, 1), pad(Bank::A, 2));
    let (mut open, pattern) = pattern_with(&[hit(0, a1), hit(0, a2)]);
    let set_length = |length| Edit::SetHitLength {
        pattern,
        pad: a2,
        tick: Ticks(0),
        length,
    };

    apply_undo_and_redo(&mut open, set_length(Ticks(1)));

    let changed = Hit {
        length: Ticks(1),
        ..hit(0, a2)
    };
    assert_eq!(hits(&open, pattern), [hit(0, a1), changed]);
}

#[test]
fn velocity_is_1_to_127() {
    assert!(Velocity::new(0).is_err());
    assert!(Velocity::new(1).is_ok());
    assert!(Velocity::new(127).is_ok());
    assert!(Velocity::new(128).is_err());
}

#[test]
fn m2_ac_16_m2_ac_20_shortening_a_pattern_removes_the_hits_past_its_end_and_undo_restores_them() {
    let (a1, b2) = (pad(Bank::A, 1), pad(Bank::B, 2));
    let (mut open, pattern) = pattern_with(&[]);
    let set_bars = |count| Edit::SetPatternBars {
        pattern,
        bars: Bars::new(count).expect("1 to 4 bars"),
    };
    let longer = open.apply(set_bars(4)).expect("4 bars");
    assert_eq!(longer.hits_past_end, 0);
    // Two bars of 4/4 end at tick 7680, four at 15360.
    let all = [
        hit(0, a1),
        hit(7679, a1),
        hit(7680, a1),
        hit(7680, b2),
        hit(15359, b2),
    ];
    for hit in all {
        open.apply(Edit::AddHit { pattern, hit }).expect("add Hit");
    }

    let shorter = open.apply(set_bars(2)).expect("2 bars");

    assert_eq!(shorter.hits_past_end, 3);
    assert_eq!(hits(&open, pattern), &all[..2]);
    assert!(open.undo());
    assert_eq!(hits(&open, pattern), all);
    apply_undo_and_redo(&mut open, set_bars(2));
}

#[test]
fn m2_ac_16_m2_ac_20_changing_the_time_signature_removes_the_hits_past_the_new_end() {
    // Around the end of one bar of each Time Signature, in a bar of 5/4.
    let ticks = [2879, 2880, 3359, 3360, 3839, 3840, 4799];
    for (time_signature, kept) in [
        (TimeSignature::ThreeFour, 1),
        (TimeSignature::FourFour, 5),
        (TimeSignature::SixEight, 1),
        (TimeSignature::SevenEight, 3),
    ] {
        let (mut open, pattern) = pattern_with(&[]);
        let set = |time_signature| Edit::SetTimeSignature {
            pattern,
            time_signature,
        };
        open.apply(set(TimeSignature::FiveFour)).expect("5/4");
        let all = ticks.map(|tick| hit(tick, pad(Bank::C, 3)));
        for hit in all {
            open.apply(Edit::AddHit { pattern, hit }).expect("add Hit");
        }

        let applied = open.apply(set(time_signature)).expect("Time Signature");

        assert_eq!(applied.hits_past_end, 7 - kept, "{time_signature:?}");
        assert_eq!(hits(&open, pattern), &all[..kept], "{time_signature:?}");
        assert!(open.undo());
        assert_eq!(hits(&open, pattern), all, "{time_signature:?} undone");
        apply_undo_and_redo(&mut open, set(time_signature));
    }
}

#[test]
fn m2_ac_16_only_hits_past_a_new_end_count_as_removed() {
    let a1 = pad(Bank::A, 1);
    let (mut open, pattern) = pattern_with(&[hit(0, a1)]);
    let remove = Edit::RemoveHit {
        pattern,
        pad: a1,
        tick: Ticks(0),
    };

    let applied = open.apply(remove).expect("remove Hit");

    assert_eq!(applied.hits_past_end, 0);
}

#[test]
fn bars_are_1_to_4() {
    assert!(Bars::new(0).is_err());
    assert!(Bars::new(1).is_ok());
    assert!(Bars::new(4).is_ok());
    assert!(Bars::new(5).is_err());
}

#[test]
fn m2_ac_20_set_swing_undoes_and_redoes() {
    let (mut open, [first, second]) = two_patterns();
    let swing = Swing {
        amount: SwingAmount::new(62).expect("a Swing amount"),
        resolution: SwingResolution::Eighth,
    };

    apply_undo_and_redo(
        &mut open,
        Edit::SetSwing {
            pattern: first,
            swing,
        },
    );

    let swing_of = |id| open.project().pattern(id).expect("the Pattern").swing;
    assert_eq!(swing_of(first), swing);
    assert_eq!(swing_of(second), Swing::default());
}

#[test]
fn swing_is_50_to_75_percent() {
    assert!(SwingAmount::new(49).is_err());
    assert!(SwingAmount::new(50).is_ok());
    assert!(SwingAmount::new(75).is_ok());
    assert!(SwingAmount::new(76).is_err());
}

#[test]
fn m2_ac_20_set_project_tempo_undoes_and_redoes() {
    let mut open = OpenProject::new(Project::new());
    assert_eq!(open.project().tempo().tenths(), 1200, "120.0 BPM");
    let tempo = ProjectTempo::from_tenths(937).expect("93.7 BPM");

    apply_undo_and_redo(&mut open, Edit::SetProjectTempo(tempo));

    assert_eq!(open.project().tempo(), tempo);
}

#[test]
fn project_tempo_is_40_to_250_bpm() {
    let error = ProjectTempo::from_tenths(399).expect_err("39.9 BPM");
    assert_eq!(error.to_string(), "Project Tempo 39.9 is outside 40 to 250");
    assert!(ProjectTempo::from_tenths(400).is_ok());
    assert!(ProjectTempo::from_tenths(2500).is_ok());
    assert!(ProjectTempo::from_tenths(2501).is_err());
}

#[test]
fn m2_ac_20_set_metronome_volume_undoes_and_redoes() {
    let mut open = OpenProject::new(Project::new());
    assert_eq!(open.project().metronome_volume().decibels(), 0.0);

    apply_undo_and_redo(&mut open, Edit::SetMetronomeVolume(Volume::SILENT));

    assert_eq!(open.project().metronome_volume(), Volume::SILENT);
}

#[test]
fn a_hit_lasts_1_to_19200_ticks() {
    // The longest Pattern, 4 bars of 5/4, is 4 × 5 × 960 = 19200 ticks.
    let a1 = pad(Bank::A, 1);
    let tick = Ticks(0);
    for length in [Ticks(1), Ticks(19_200)] {
        let (mut open, pattern) = pattern_with(&[]);
        let hit = Hit {
            length,
            ..hit(0, a1)
        };
        open.apply(Edit::AddHit { pattern, hit }).expect("add Hit");
        assert_eq!(hits(&open, pattern), [hit]);
    }
    let (mut open, pattern) = pattern_with(&[hit(0, a1)]);
    let set_length = |length| Edit::SetHitLength {
        pattern,
        pad: a1,
        tick,
        length,
    };
    for length in [Ticks(0), Ticks(19_201)] {
        let add = Edit::AddHit {
            pattern,
            hit: Hit {
                length,
                ..hit(240, a1)
            },
        };
        for edit in [add, set_length(length)] {
            assert_refused(&mut open, edit, EditError::InvalidHitLength(length));
        }
    }
    open.apply(set_length(Ticks(19_200))).expect("the longest");
    assert_eq!(hits(&open, pattern)[0].length, Ticks(19_200));
}
