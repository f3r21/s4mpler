//! Project seam (ADR-0010 seam 3): recording Hits into a Pattern with Overdub and
//! Quantize.

use s4mpler_project::{
    Bank, Bars, Edit, EditError, Hit, OpenProject, PadId, PadPress, PatternId, PatternTime,
    Project, Quantize, Ticks, TimeSignature, Velocity,
};

fn pad(bank: Bank, number: u8) -> PadId {
    PadId::new(bank, number).expect("a Pad number from 1 to 16")
}

/// A Project whose only Pattern has `bars` bars of `time_signature`, and its id.
fn pattern_of(bars: u8, time_signature: TimeSignature) -> (OpenProject, PatternId) {
    let mut open = OpenProject::new(Project::new());
    let pattern = open.project().patterns()[0].id;
    let bars = Bars::new(bars).expect("1 to 4 bars");
    open.apply(Edit::SetPatternBars { pattern, bars })
        .expect("set bars");
    open.apply(Edit::SetTimeSignature {
        pattern,
        time_signature,
    })
    .expect("set Time Signature");
    (open, pattern)
}

fn hits(open: &OpenProject, pattern: PatternId) -> &[Hit] {
    &open.project().pattern(pattern).expect("the Pattern").hits
}

/// The length of a pass of `bars` bars of `time_signature`, from the bar lengths in the
/// M2 spec.
fn pass_length((bars, time_signature): (u8, TimeSignature)) -> Ticks {
    let bar = match time_signature {
        TimeSignature::ThreeFour | TimeSignature::SixEight => 2880,
        TimeSignature::FourFour => 3840,
        TimeSignature::FiveFour => 4800,
        TimeSignature::SevenEight => 3360,
    };
    Ticks(u32::from(bars) * bar)
}

/// A press of One-shot Pad A1 at `tick` of a pass of one bar of 4/4.
fn one_shot(tick: f64) -> PadPress {
    PadPress {
        pad: pad(Bank::A, 1),
        pressed: PatternTime(tick),
        pass_length: pass_length(ONE_BAR),
        released: None,
    }
}

/// The only Hit that recording `press`, in a pass of the Pattern's length, leaves in an
/// empty Pattern, or `None` when it leaves none.
fn recorded(
    (bars, time_signature): (u8, TimeSignature),
    press: PadPress,
    quantize: Quantize,
) -> Option<Hit> {
    let (mut open, pattern) = pattern_of(bars, time_signature);
    let press = PadPress {
        pass_length: pass_length((bars, time_signature)),
        ..press
    };
    let hit = open
        .record_hit(pattern, press, quantize)
        .expect("the Pattern takes the Hit");
    assert_eq!(hits(&open, pattern), hit.as_slice());
    hit
}

const ONE_BAR: (u8, TimeSignature) = (1, TimeSignature::FourFour);

#[test]
fn m2_ac_06_a_recorded_hit_moves_to_the_nearest_step() {
    // Early and late presses around the second Step boundary of each resolution.
    for (quantize, early, late, step) in [
        (Quantize::Quarter, 1440.1, 2399.9, 1920),
        (Quantize::Eighth, 720.1, 1199.9, 960),
        (Quantize::Sixteenth, 360.1, 599.9, 480),
        (Quantize::ThirtySecond, 180.1, 299.9, 240),
        (Quantize::EighthTriplet, 480.1, 799.9, 640),
        (Quantize::SixteenthTriplet, 240.1, 399.9, 320),
    ] {
        for pressed in [early, f64::from(step), late] {
            let hit = recorded(ONE_BAR, one_shot(pressed), quantize).expect("a Hit");
            assert_eq!(hit.tick, Ticks(step), "{quantize:?} pressed at {pressed}");
        }
    }
}

/// The tick where recording a One-shot press at `pressed` stores its Hit, if it does.
fn tick_of(pattern: (u8, TimeSignature), pressed: f64, quantize: Quantize) -> Option<u32> {
    recorded(pattern, one_shot(pressed), quantize).map(|hit| hit.tick.0)
}

#[test]
fn m2_ac_06_a_hit_nearest_to_the_patterns_end_wraps_to_step_0() {
    use TimeSignature::{FourFour, SevenEight, SixEight};
    // One bar of 7/8 ends at 3360, inside a Step of 1/4 (2880 to 3840) and of 1/8T
    // (3200 to 3520).
    for (pattern, quantize, last_step, last_to_stay, first_to_wrap) in [
        ((1, FourFour), Quantize::Sixteenth, 3600, 3719.9, 3720.1),
        ((4, FourFour), Quantize::Quarter, 14400, 14879.9, 14880.1),
        (
            (1, SixEight),
            Quantize::SixteenthTriplet,
            2720,
            2799.9,
            2800.1,
        ),
        ((1, SevenEight), Quantize::Quarter, 2880, 3119.9, 3120.1),
        (
            (1, SevenEight),
            Quantize::EighthTriplet,
            3200,
            3279.9,
            3280.1,
        ),
    ] {
        let tick = |pressed| tick_of(pattern, pressed, quantize);
        assert_eq!(
            tick(last_to_stay),
            Some(last_step),
            "{pattern:?} {quantize:?}"
        );
        assert_eq!(tick(first_to_wrap), Some(0), "{pattern:?} {quantize:?}");
    }
}

#[test]
fn m2_ac_06_only_the_last_half_step_of_the_count_in_is_stored() {
    for (quantize, too_early, early) in [
        (Quantize::Quarter, -480.1, -479.9),
        (Quantize::Sixteenth, -120.1, -119.9),
        (Quantize::SixteenthTriplet, -80.1, -79.9),
    ] {
        assert_eq!(tick_of(ONE_BAR, too_early, quantize), None, "{quantize:?}");
        assert_eq!(tick_of(ONE_BAR, early, quantize), Some(0), "{quantize:?}");
    }
    assert_eq!(tick_of(ONE_BAR, -3840.0, Quantize::Sixteenth), None);
}

#[test]
fn m2_ac_07_without_quantize_a_hit_is_stored_at_the_nearest_tick() {
    for (pressed, tick) in [
        (0.0, Some(0)),
        (0.4, Some(0)),
        (0.6, Some(1)),
        (1234.4, Some(1234)),
        (3839.4, Some(3839)),
        // Nearest to the Pattern's end, which is the start of the next pass.
        (3839.6, Some(0)),
        // In the Count-in.
        (-0.1, None),
        (-1.0, None),
    ] {
        assert_eq!(tick_of(ONE_BAR, pressed, Quantize::Off), tick, "{pressed}");
    }
}

/// The length of the Hit that Gate Pad A1 records when held from `pressed` to `released`.
fn gate_length(
    pattern: (u8, TimeSignature),
    (pressed, released): (f64, f64),
    quantize: Quantize,
) -> u32 {
    let press = PadPress {
        released: Some(PatternTime(released)),
        ..one_shot(pressed)
    };
    recorded(pattern, press, quantize).expect("a Hit").length.0
}

#[test]
fn m2_ac_08_a_gate_pads_hit_stores_how_long_it_was_held_in_whole_steps() {
    for (quantize, held, length) in [
        // At least one Step.
        (Quantize::Sixteenth, (0.0, 1.0), 240),
        (Quantize::Sixteenth, (0.0, 359.9), 240),
        (Quantize::Sixteenth, (0.0, 360.1), 480),
        (Quantize::EighthTriplet, (0.0, 799.9), 640),
        (Quantize::EighthTriplet, (0.0, 800.1), 960),
        // The time held counts, not the Steps nearest to the press and the release.
        (Quantize::Sixteenth, (110.0, 370.0), 240),
        // From the Count-in.
        (Quantize::Sixteenth, (-100.0, 300.0), 480),
        // Across the loop point at 3840.
        (Quantize::Sixteenth, (3600.0, 4320.0), 720),
        (Quantize::Sixteenth, (3800.0, 4280.0), 480),
    ] {
        assert_eq!(
            gate_length(ONE_BAR, held, quantize),
            length,
            "{quantize:?} held {held:?}"
        );
    }
}

#[test]
fn m2_ac_08_without_quantize_a_gate_pads_hit_stores_the_held_ticks() {
    for (held, length) in [
        // At least 1 tick.
        ((10.0, 10.2), 1),
        ((10.0, 110.4), 100),
        ((10.0, 110.6), 101),
        // Across the loop point at 3840.
        ((3800.0, 3900.0), 100),
    ] {
        assert_eq!(
            gate_length(ONE_BAR, held, Quantize::Off),
            length,
            "{held:?}"
        );
    }
}

#[test]
fn m2_ac_08_a_gate_pad_held_longer_than_a_pass_stores_the_patterns_length() {
    use TimeSignature::{FourFour, SevenEight};
    for (pattern, released, quantize, length) in [
        (ONE_BAR, 3840.0, Quantize::Sixteenth, 3840),
        (ONE_BAR, 10_000.0, Quantize::Sixteenth, 3840),
        (ONE_BAR, 10_000.0, Quantize::Off, 3840),
        ((4, FourFour), 100_000.0, Quantize::Quarter, 15_360),
        // 3.5 Steps of 1/4.
        ((1, SevenEight), 4000.0, Quantize::Quarter, 3360),
    ] {
        assert_eq!(
            gate_length(pattern, (0.0, released), quantize),
            length,
            "{pattern:?} {quantize:?} released at {released}"
        );
    }
}

#[test]
fn m2_ac_08_a_one_shot_pads_hit_stores_one_step() {
    for (quantize, length) in [
        (Quantize::Quarter, 960),
        (Quantize::Eighth, 480),
        (Quantize::Sixteenth, 240),
        (Quantize::ThirtySecond, 120),
        (Quantize::EighthTriplet, 320),
        (Quantize::SixteenthTriplet, 160),
        (Quantize::Off, 240),
    ] {
        let hit = recorded(ONE_BAR, one_shot(0.0), quantize).expect("a Hit");
        assert_eq!(hit.length, Ticks(length), "{quantize:?}");
    }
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

#[test]
fn m2_ac_05_recording_adds_a_hit_at_velocity_100_and_keeps_the_others() {
    let (a1, a2) = (pad(Bank::A, 1), pad(Bank::A, 2));
    let (mut open, pattern) = pattern_of(1, TimeSignature::FourFour);
    for hit in [hit(480, a2), hit(960, a1)] {
        open.apply(Edit::AddHit { pattern, hit }).expect("add Hit");
    }

    let recorded = open.record_hit(pattern, one_shot(470.0), Quantize::Sixteenth);

    assert_eq!(recorded, Ok(Some(hit(480, a1))));
    assert_eq!(
        hits(&open, pattern),
        [hit(480, a1), hit(480, a2), hit(960, a1)]
    );
}

#[test]
fn m2_ac_05_recording_onto_a_hit_of_the_same_pad_keeps_that_hit() {
    let (mut open, pattern) = pattern_of(1, TimeSignature::FourFour);
    let existing = Hit {
        velocity: Velocity::MAX,
        length: Ticks(960),
        ..hit(480, pad(Bank::A, 1))
    };
    let add = Edit::AddHit {
        pattern,
        hit: existing,
    };
    open.apply(add).expect("add Hit");
    open.apply(Edit::CreatePattern).expect("create a Pattern");
    assert!(open.undo());

    let recorded = open.record_hit(pattern, one_shot(470.0), Quantize::Sixteenth);

    assert_eq!(recorded, Ok(None));
    assert_eq!(hits(&open, pattern), [existing]);
    assert!(open.redo(), "the history stays as it was");
}

#[test]
fn m2_ac_20_each_recorded_hit_undoes_and_redoes_on_its_own() {
    let a1 = pad(Bank::A, 1);
    let (mut open, pattern) = pattern_of(1, TimeSignature::FourFour);
    for pressed in [-50.0, 1000.0] {
        open.record_hit(pattern, one_shot(pressed), Quantize::Sixteenth)
            .expect("record");
    }
    let both = [hit(0, a1), hit(960, a1)];
    assert_eq!(hits(&open, pattern), both);

    assert!(open.undo());
    assert_eq!(hits(&open, pattern), &both[..1]);
    assert!(open.undo());
    assert_eq!(hits(&open, pattern), []);
    assert!(open.redo());
    assert_eq!(hits(&open, pattern), &both[..1]);
    assert!(open.redo());
    assert_eq!(hits(&open, pattern), both);
}

#[test]
fn recording_into_a_deleted_pattern_is_refused() {
    let (mut open, pattern) = pattern_of(1, TimeSignature::FourFour);
    open.apply(Edit::CreatePattern).expect("create a Pattern");
    open.apply(Edit::DeletePattern(pattern)).expect("delete");

    assert_eq!(
        open.record_hit(pattern, one_shot(0.0), Quantize::Sixteenth),
        Err(EditError::UnknownPattern(pattern))
    );
}

/// Records `press` into an empty Pattern that had `before` when the pass started and was
/// changed to `after` during it.
fn recorded_after_change(
    before: (u8, TimeSignature),
    after: (u8, TimeSignature),
    press: PadPress,
    quantize: Quantize,
) -> Result<Option<Hit>, EditError> {
    let (mut open, pattern) = pattern_of(after.0, after.1);
    let press = PadPress {
        pass_length: pass_length(before),
        ..press
    };
    let recorded = open.record_hit(pattern, press, quantize);
    let stored = recorded.as_ref().ok().copied().flatten();
    assert_eq!(hits(&open, pattern), stored.as_slice());
    recorded
}

#[test]
fn m2_ac_06_a_press_near_the_end_of_a_pass_wraps_after_the_patterns_length_changed() {
    use TimeSignature::{FourFour, SevenEight};
    for (before, after, quantize, last_to_stay, last_step, first_to_wrap) in [
        // Lengthened: the pass still ends at 3840, where the second bar now starts.
        (
            (1, FourFour),
            (2, FourFour),
            Quantize::Sixteenth,
            3719.9,
            3600,
            3720.1,
        ),
        // 7/8 to 4/4: the pass still ends at 3360, inside a Step of 1/4.
        (
            (1, SevenEight),
            (1, FourFour),
            Quantize::Quarter,
            3119.9,
            2880,
            3120.1,
        ),
        (
            (1, FourFour),
            (2, FourFour),
            Quantize::Off,
            3839.4,
            3839,
            3839.6,
        ),
    ] {
        let tick = |pressed| {
            recorded_after_change(before, after, one_shot(pressed), quantize)
                .map(|hit| hit.map(|hit| hit.tick.0))
        };
        assert_eq!(tick(last_to_stay), Ok(Some(last_step)), "{quantize:?}");
        assert_eq!(tick(first_to_wrap), Ok(Some(0)), "{quantize:?}");
    }
}

#[test]
fn m2_ac_06_in_the_pass_a_pattern_was_shortened_in_only_presses_near_its_end_wrap() {
    use TimeSignature::FourFour;
    // The pass still ends at 7680; the Pattern now ends at 3840.
    let record = |pressed| {
        recorded_after_change(
            (2, FourFour),
            (1, FourFour),
            one_shot(pressed),
            Quantize::Sixteenth,
        )
        .map(|hit| hit.map(|hit| hit.tick.0))
    };
    assert_eq!(record(3719.9), Ok(Some(3600)));
    // Nearest to a Step of the second bar, which the Pattern no longer has.
    assert_eq!(record(3720.1), Err(EditError::HitPastEnd(Ticks(3840))));
    assert_eq!(record(5000.0), Err(EditError::HitPastEnd(Ticks(5040))));
    assert_eq!(record(7559.9), Err(EditError::HitPastEnd(Ticks(7440))));
    assert_eq!(record(7560.1), Ok(Some(0)));
}

#[test]
fn m2_ac_08_a_gate_pads_hit_is_capped_at_the_length_the_pattern_changed_to() {
    use TimeSignature::FourFour;
    let held = |before, after| {
        let press = PadPress {
            released: Some(PatternTime(4800.0)),
            ..one_shot(0.0)
        };
        recorded_after_change(before, after, press, Quantize::Sixteenth)
            .map(|hit| hit.map(|hit| hit.length.0))
    };
    assert_eq!(held((1, FourFour), (2, FourFour)), Ok(Some(4800)));
    assert_eq!(held((2, FourFour), (1, FourFour)), Ok(Some(3840)));
}
