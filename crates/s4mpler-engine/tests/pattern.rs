//! Seam 1 of ADR-0010: offline render of a Pattern playing in a loop (#79), of changes to
//! it while it plays (#81) and of its Swing (#82). Expected frames come from the formula of
//! the M2 spec (#78) in whole numbers, or are worked out by hand.

mod support;

use std::time::Duration;

use s4mpler_engine::{
    Bank, Bars, ChokeGroup, Engine, FrameCount, Hit, OutputFrame, PadEvent, PadId, Pads, Pattern,
    PatternError, ProjectTempo, RenderSettings, SampleRate, StereoBuffer, Swing, SwingAmount,
    SwingResolution, Tick, TickCount, TimeSignature, TriggerMode, Velocity, VoiceMode,
    render_offline, render_pattern_offline,
};

const SAMPLE_RATE: SampleRate = SampleRate::from_hz(48_000);

fn settings(length: usize) -> RenderSettings {
    RenderSettings {
        sample_rate: SAMPLE_RATE,
        buffer_size: FrameCount(128),
        length: FrameCount(length),
    }
}

fn pad(bank: Bank, number: u8) -> PadId {
    PadId::new(bank, number).expect("Pad numbers run from 1 to 16")
}

fn velocity(value: u8) -> Velocity {
    Velocity::new(value).expect("velocities run from 1 to 127")
}

/// A Chop of `length` frames of `level` on both channels.
fn constant(level: f32, length: usize) -> StereoBuffer {
    StereoBuffer::new(SAMPLE_RATE, vec![[level, level]; length])
}

/// Velocities and the level each gives below velocity 127, in dB: 40 · log10(v / 127),
/// worked out apart from the engine.
const VELOCITY_LEVELS: [(u8, f64); 4] = [(127, 0.0), (100, -4.1522), (64, -11.9050), (1, -84.1521)];

/// Fails unless `sample` is `decibels` above or below `full`, within 0.01 dB.
fn assert_decibels(sample: f32, full: f32, decibels: f64, what: &str) {
    let actual = 20.0 * (f64::from(sample) / f64::from(full)).log10();
    assert!(
        (actual - decibels).abs() <= 0.01,
        "{what}: {actual} dB, expected {decibels} dB"
    );
}

#[test]
fn issue_79_a_press_plays_its_pad_at_the_gain_of_its_velocity() {
    let a1 = pad(Bank::A, 1);
    let mut pads = Pads::new();
    pads[a1].chop = Some(constant(0.5, 100));
    // −20 dB is a gain of 0.1; L50 halves the right channel.
    pads[a1].settings.volume = -20.0;
    pads[a1].settings.pan = -50;

    for (value, decibels) in VELOCITY_LEVELS {
        let press = PadEvent::Press {
            pad: a1,
            velocity: velocity(value),
            at: OutputFrame(0),
        };

        let output = render_offline(settings(100), &pads, &[press])
            .expect("rates match")
            .audio;

        let [left, right] = output.frames()[50];
        assert_decibels(left, 0.05, decibels, &format!("velocity {value}, left"));
        assert_decibels(right, 0.025, decibels, &format!("velocity {value}, right"));
    }
}

/// Every Time Signature and its bar in ticks, from the spec.
const BARS_IN_TICKS: [(TimeSignature, u32); 5] = [
    (TimeSignature::ThreeFour, 2_880),
    (TimeSignature::FourFour, 3_840),
    (TimeSignature::FiveFour, 4_800),
    (TimeSignature::SixEight, 2_880),
    (TimeSignature::SevenEight, 3_360),
];

/// The tempo of `tenths` tenths of a BPM.
fn tempo(tenths: u16) -> ProjectTempo {
    ProjectTempo::from_tenths(tenths).expect("tempos run from 40 to 250 BPM")
}

fn bars(count: u8) -> Bars {
    Bars::new(count).expect("a Pattern has 1 to 4 bars")
}

/// A Hit of `pad` at `tick`, a 1/16 long, at full velocity.
fn hit(tick: u32, pad: PadId) -> Hit {
    Hit {
        tick: Tick(tick),
        pad,
        velocity: Velocity::MAX,
        length: TickCount(240),
    }
}

/// Pads whose Pad A1 holds a Chop of a single frame, so that every frame that sounds is
/// the start of a Voice.
fn one_frame_pads(sample_rate: SampleRate) -> Pads {
    let mut pads = Pads::new();
    pads[pad(Bank::A, 1)].chop = Some(StereoBuffer::new(sample_rate, vec![[1.0, 1.0]]));
    pads
}

/// The frames at which Pad A1 starts while a Pattern of `bars` of `time_signature` with
/// a Hit of it at each of `ticks` plays for `length` frames.
fn starts(
    sample_rate: SampleRate,
    length: usize,
    tenths: u16,
    (count, time_signature): (u8, TimeSignature),
    ticks: &[u32],
) -> Vec<u64> {
    let hits = ticks.iter().map(|&tick| hit(tick, pad(Bank::A, 1)));
    let pattern = Pattern::new(bars(count), time_signature, hits.collect()).expect("the Hits fit");
    starts_of(&pattern, sample_rate, length, tenths)
}

/// [`starts`] of a `pattern` with Hits of Pad A1 only.
fn starts_of(pattern: &Pattern, sample_rate: SampleRate, length: usize, tenths: u16) -> Vec<u64> {
    let settings = RenderSettings {
        sample_rate,
        buffer_size: FrameCount(128),
        length: FrameCount(length),
    };
    let output = render_pattern_offline(
        settings,
        &one_frame_pads(sample_rate),
        pattern,
        tempo(tenths),
        &[],
    )
    .expect("rates match")
    .audio;
    (0..)
        .zip(output.frames())
        .filter(|(_, frame)| **frame != [0.0, 0.0])
        .map(|(frame, _)| frame)
        .collect()
}

/// The level of the one-frame Chop of each Pad of [`leveled_pads`], A1 to A3.
const LEVELS: [f32; 3] = [1.0, 0.5, 0.25];

/// Pads whose Pads A1 to A3 hold a Chop of a single frame at their level of [`LEVELS`],
/// so that a frame tells which of them start at it.
fn leveled_pads() -> Pads {
    let mut pads = Pads::new();
    for (number, level) in (1..).zip(LEVELS) {
        pads[pad(Bank::A, number)].chop = Some(constant(level, 1));
    }
    pads
}

/// A Pattern of `count` bars of `time_signature` with a Hit of Pad `number` of Bank A at
/// each of `ticks`.
fn pattern_of(count: u8, time_signature: TimeSignature, number: u8, ticks: &[u32]) -> Pattern {
    let hits = ticks.iter().map(|&tick| hit(tick, pad(Bank::A, number)));
    Pattern::new(bars(count), time_signature, hits.collect()).expect("the Hits fit")
}

fn queue(pattern: &Pattern, at: u64) -> PadEvent {
    PadEvent::QueuePattern {
        pattern: pattern.clone(),
        at: OutputFrame(at),
    }
}

fn set_tempo(tenths: u16, at: u64) -> PadEvent {
    PadEvent::SetTempo {
        tempo: tempo(tenths),
        at: OutputFrame(at),
    }
}

/// The frames that sound, each with the Pad number of Bank A that starts there, while
/// `pattern` plays from `tenths` for `length` frames of [`leveled_pads`] with `events`.
fn starts_with(
    pattern: &Pattern,
    tenths: u16,
    events: &[PadEvent],
    length: usize,
) -> Vec<(u64, u8)> {
    let output = render_pattern_offline(
        settings(length),
        &leveled_pads(),
        pattern,
        tempo(tenths),
        events,
    )
    .expect("rates match")
    .audio;
    (0..)
        .zip(output.frames())
        .filter(|(_, frame)| **frame != [0.0, 0.0])
        .map(|(frame, &[level, _])| {
            let number = (1..).zip(LEVELS).find(|&(_, pad)| pad == level);
            (frame, number.expect("one Pad starts at a time").0)
        })
        .collect()
}

/// Fails unless `frame` is round(`tick` / 960 × 60 / T × `sample_rate`), with T being
/// `tenths` / 10 BPM and halves rounded up. Checks the definition of rounding on whole
/// numbers instead of dividing: the exact position is `tick` × 600 × rate over
/// 960 × tenths, and it lies from half a frame before `frame` to less than half after.
fn assert_frame_of_tick(frame: u64, tick: u64, tenths: u16, sample_rate: SampleRate) {
    assert_frame_of_tenth_ticks(frame, 10 * tick, tenths, sample_rate);
}

/// [`assert_frame_of_tick`] for a position in tenths of a tick, where Swing can put a Hit.
fn assert_frame_of_tenth_ticks(frame: u64, tenth_ticks: u64, tenths: u16, sample_rate: SampleRate) {
    let exact = i128::from(tenth_ticks) * 60 * i128::from(sample_rate.hz());
    let one_frame = 960 * i128::from(tenths);
    let twice_the_error = 2 * (exact - i128::from(frame) * one_frame);
    assert!(
        (-one_frame..one_frame).contains(&twice_the_error),
        "tick {} at {tenths} tenths of a BPM and {} Hz started at frame {frame}, not at {}",
        tenth_ticks as f64 / 10.0,
        sample_rate.hz(),
        exact as f64 / one_frame as f64
    );
}

#[test]
fn m2_ac_03_a_hit_starts_at_the_frame_of_its_tick_at_every_tempo_and_time_signature() {
    for sample_rate in [SampleRate::from_hz(44_100), SAMPLE_RATE] {
        for tenths in [400, 937, 1_200, 2_500] {
            for (time_signature, bar) in BARS_IN_TICKS {
                // On and off the Steps, triplets included, up to the last tick.
                let ticks = [
                    0,
                    1,
                    16,
                    240,
                    333,
                    640,
                    bar - 1,
                    bar,
                    bar + 161,
                    2 * bar - 1,
                ];
                // The whole frames in two bars, which leave out the next pass's first Hit.
                let pass = u64::from(2 * bar) * 600 * u64::from(sample_rate.hz())
                    / (960 * u64::from(tenths));

                let starts = starts(
                    sample_rate,
                    pass as usize,
                    tenths,
                    (2, time_signature),
                    &ticks,
                );

                assert_eq!(starts.len(), ticks.len(), "{time_signature:?}: {starts:?}");
                for (&start, tick) in starts.iter().zip(ticks) {
                    assert_frame_of_tick(start, tick.into(), tenths, sample_rate);
                }
            }
        }
    }
}

#[test]
fn m2_ac_03_hits_at_93_7_bpm_start_at_the_frames_worked_out_by_hand() {
    // 93.7 BPM at 48 kHz is 32.017 075 8 frames per tick. At 120 BPM and 44.1 kHz it is
    // 22.968 75, so tick 16 is at 367.5.
    let four_four = (1, TimeSignature::FourFour);

    assert_eq!(
        starts(
            SAMPLE_RATE,
            122_900,
            937,
            four_four,
            &[0, 1, 240, 960, 1_920]
        ),
        [0, 32, 7_684, 30_736, 61_473]
    );
    assert_eq!(
        starts(
            SampleRate::from_hz(44_100),
            1_000,
            1_200,
            four_four,
            &[0, 16]
        ),
        [0, 368],
        "halves round up"
    );
}

#[test]
fn m2_ac_02_passes_start_one_pattern_length_apart_rounded_once_per_hit() {
    // One bar of 4/4 at 93.7 BPM is 122 945.57 frames. Adding a rounded length per pass
    // would start the third pass at 245 892.
    assert_eq!(
        starts(
            SAMPLE_RATE,
            500_000,
            937,
            (1, TimeSignature::FourFour),
            &[0]
        ),
        [0, 122_946, 245_891, 368_837, 491_782]
    );
}

#[test]
fn m2_ac_02_a_pattern_of_any_length_and_time_signature_loops_without_drift() {
    const PASSES: u64 = 6;
    for (time_signature, bar) in BARS_IN_TICKS {
        for count in 1..=4 {
            let pass = u64::from(bar) * u64::from(count);
            let ticks = [0, bar / 2 + 1, bar * u32::from(count) - 1];
            // Up to just before the pass after the last.
            let length = PASSES * pass * 600 * 48_000 / (960 * 2_499);

            let starts = starts(
                SAMPLE_RATE,
                length as usize,
                2_499,
                (count, time_signature),
                &ticks,
            );

            let expected: Vec<u64> = (0..PASSES)
                .flat_map(|index| ticks.map(|tick| index * pass + u64::from(tick)))
                .collect();
            assert_eq!(
                starts.len(),
                expected.len(),
                "{count} bars of {time_signature:?}"
            );
            for (start, tick) in starts.into_iter().zip(expected) {
                assert_frame_of_tick(start, tick, 2_499, SAMPLE_RATE);
            }
        }
    }
}

#[test]
fn m2_ac_12_a_hit_plays_its_pad_at_the_gain_of_its_velocity() {
    let a1 = pad(Bank::A, 1);
    let mut pads = Pads::new();
    pads[a1].chop = Some(constant(0.5, 100));
    // −20 dB is a gain of 0.1; L50 halves the right channel.
    pads[a1].settings.volume = -20.0;
    pads[a1].settings.pan = -50;
    // At 120 BPM and 48 kHz a 1/16 of 240 ticks is 6000 frames.
    let hits = (0..).zip(VELOCITY_LEVELS).map(|(step, (value, _))| Hit {
        velocity: velocity(value),
        ..hit(step * 240, a1)
    });
    let pattern =
        Pattern::new(bars(1), TimeSignature::FourFour, hits.collect()).expect("the Hits fit");

    let output = render_pattern_offline(settings(24_000), &pads, &pattern, tempo(1_200), &[])
        .expect("rates match")
        .audio;

    for (step, (value, decibels)) in VELOCITY_LEVELS.into_iter().enumerate() {
        let [left, right] = output.frames()[step * 6_000 + 50];
        assert_decibels(left, 0.05, decibels, &format!("velocity {value}, left"));
        assert_decibels(right, 0.025, decibels, &format!("velocity {value}, right"));
    }
}

/// Three Pads of one Choke Group: each start stops the others, so the Pad that goes on
/// sounding is the one that started last.
#[test]
fn issue_79_hits_at_the_same_tick_start_in_pad_order() {
    let (a1, b3, d16) = (pad(Bank::A, 1), pad(Bank::B, 3), pad(Bank::D, 16));
    let mut pads = Pads::new();
    for (pad, level) in [(a1, 0.1), (b3, 0.2), (d16, 0.4)] {
        pads[pad].chop = Some(constant(level, 2_000));
        pads[pad].settings.choke_group = ChokeGroup::new(1);
    }
    let hits = vec![hit(0, d16), hit(0, a1), hit(0, b3)];
    let pattern = Pattern::new(bars(1), TimeSignature::FourFour, hits).expect("the Hits fit");

    let output = render_pattern_offline(settings(1_000), &pads, &pattern, tempo(1_200), &[])
        .expect("rates match")
        .audio;

    for frame in 96..1_000 {
        assert_eq!(
            output.frames()[frame],
            [0.4, 0.4],
            "frame {frame}: D16 alone"
        );
    }
}

/// Hits beside keyboard presses, some of them at the frame of a Hit of the same Choke
/// Group, over several passes: how the device slices time must not be heard.
#[test]
fn issue_79_a_pattern_renders_the_same_audio_at_any_buffer_size() {
    let (a1, a2, b1) = (pad(Bank::A, 1), pad(Bank::A, 2), pad(Bank::B, 1));
    let mut pads = Pads::new();
    for (pad, level) in [(a1, 0.1), (a2, 0.2), (b1, 0.05)] {
        pads[pad].chop = Some(constant(level, 9_000));
    }
    pads[a1].settings.choke_group = ChokeGroup::new(1);
    pads[a2].settings.choke_group = ChokeGroup::new(1);
    pads[b1].settings.voice_mode = VoiceMode::Poly;
    pads[b1].settings.semitones = 5;
    let hits = vec![
        hit(0, a1),
        hit(0, b1),
        hit(241, a2),
        hit(1_000, b1),
        hit(2_879, a1),
    ];
    let pattern = Pattern::new(bars(1), TimeSignature::ThreeFour, hits).expect("the Hits fit");
    // At 250 BPM and 48 kHz a tick is 12 frames and the pass 34 560, which is a multiple
    // of 128: the presses at 34 560 and 2892 fall on Hits, the first on a buffer's start.
    let press = |pad, at| PadEvent::Press {
        pad,
        velocity: velocity(100),
        at: OutputFrame(at),
    };
    let events = [press(a1, 2_892), press(a2, 34_560), press(b1, 40_001)];
    let render = |buffer_size| {
        let settings = RenderSettings {
            buffer_size: FrameCount(buffer_size),
            ..settings(120_000)
        };
        render_pattern_offline(settings, &pads, &pattern, tempo(2_500), &events)
            .expect("rates match")
            .audio
    };

    let expected = render(128);

    assert!(
        expected.frames()[34_560 * 3] != [0.0, 0.0],
        "the fourth pass"
    );
    for buffer_size in [1, 7, 64, 441, 4_096, 120_000] {
        assert!(
            render(buffer_size) == expected,
            "buffers of {buffer_size} frames sound different from buffers of 128"
        );
    }
}

#[test]
fn issue_79_a_pattern_without_hits_is_silent() {
    let pattern =
        Pattern::new(bars(1), TimeSignature::FourFour, Vec::new()).expect("no Hit to refuse");

    let output = render_pattern_offline(
        settings(1_000),
        &one_frame_pads(SAMPLE_RATE),
        &pattern,
        tempo(1_200),
        &[],
    )
    .expect("rates match")
    .audio;

    assert!(output.frames().iter().all(|&frame| frame == [0.0, 0.0]));
}

#[test]
fn issue_79_a_pattern_refuses_hits_past_its_end_and_two_hits_of_a_pad_at_one_tick() {
    let (a1, a2) = (pad(Bank::A, 1), pad(Bank::A, 2));
    let seven_eight = |hits| Pattern::new(bars(1), TimeSignature::SevenEight, hits);

    assert!(seven_eight(vec![hit(3_359, a1), hit(3_359, a2)]).is_ok());
    assert_eq!(
        seven_eight(vec![hit(0, a1), hit(3_360, a2)]),
        Err(PatternError::HitPastEnd {
            pad: a2,
            tick: Tick(3_360),
        })
    );
    assert_eq!(
        seven_eight(vec![hit(7, a1), hit(0, a1), hit(7, a1)]),
        Err(PatternError::DuplicateHit {
            pad: a1,
            tick: Tick(7),
        })
    );
}

#[test]
fn issue_79_values_outside_the_specs_ranges_are_refused() {
    assert!(Velocity::new(0).is_none() && Velocity::new(128).is_none());
    assert!(Bars::new(0).is_none() && Bars::new(5).is_none());
    assert!(ProjectTempo::from_tenths(399).is_none() && ProjectTempo::from_tenths(2_501).is_none());
}

#[test]
fn m2_ac_11_an_edited_pattern_plays_from_the_start_of_the_next_pass() {
    // At 250 BPM and 48 kHz a tick is 12 frames: the bar of 4/4 is 46 080.
    let playing = pattern_of(1, TimeSignature::FourFour, 1, &[0, 1_920]);
    // 7/8 is shorter, at 40 320 frames, and two bars of 6/8 longer, at 69 120.
    let shorter = pattern_of(1, TimeSignature::SevenEight, 2, &[0, 240, 3_000]);
    let longer = pattern_of(2, TimeSignature::SixEight, 2, &[10, 5_759]);

    assert_eq!(
        starts_with(&playing, 2_500, &[queue(&shorter, 100)], 89_281),
        [
            (0, 1),
            (23_040, 1),
            (46_080, 2),
            (48_960, 2),
            (82_080, 2),
            (86_400, 2),
            (89_280, 2)
        ]
    );
    assert_eq!(
        starts_with(&playing, 2_500, &[queue(&longer, 100)], 115_321),
        [(0, 1), (23_040, 1), (46_200, 2), (115_188, 2), (115_320, 2)]
    );
}

#[test]
fn m2_ac_14_choosing_again_before_the_pass_ends_replaces_the_queued_pattern() {
    let [first, second, third] =
        [1, 2, 3].map(|number| pattern_of(1, TimeSignature::FourFour, number, &[0, 1_920]));

    // The last frame of the pass, and twice at one frame.
    for events in [
        [queue(&second, 100), queue(&third, 46_079)],
        [queue(&second, 100), queue(&third, 100)],
    ] {
        assert_eq!(
            starts_with(&first, 2_500, &events, 69_121),
            [(0, 1), (23_040, 1), (46_080, 3), (69_120, 3)]
        );
    }
}

#[test]
fn m2_ac_14_a_queued_pattern_starts_where_the_next_pass_would() {
    // One bar of 4/4 at 93.7 BPM is 122 945.57 frames, so the passes start at 122 946,
    // 245 891 and 368 837. A change applies before the Hits at its frame: at the frame a
    // pass starts, it still makes that pass.
    let next = pattern_of(1, TimeSignature::FourFour, 2, &[0]);
    for (playing, played) in [
        // Every change comes after its last Hit.
        (pattern_of(1, TimeSignature::FourFour, 1, &[0]), true),
        (pattern_of(1, TimeSignature::FourFour, 1, &[]), false),
    ] {
        for (at, first) in [
            (50_000, 122_946),
            (122_945, 122_946),
            (122_946, 122_946),
            (122_947, 245_891),
            (245_891, 245_891),
        ] {
            let expected: Vec<(u64, u8)> = [0, 122_946, 245_891, 368_837]
                .into_iter()
                .filter(|&start| start >= first || played)
                .map(|start| (start, if start < first { 1 } else { 2 }))
                .collect();

            assert_eq!(
                starts_with(&playing, 937, &[queue(&next, at)], 400_000),
                expected,
                "queued at {at}"
            );
        }
    }
}

#[test]
fn m2_ac_15_a_new_tempo_goes_on_from_the_exact_position_reached() {
    // At 48 kHz a tick is 24 frames at 125 BPM and 12 at 250. After one frame, tick 1 is
    // 23/24 of a tick away: 11.5 frames, so it is at 12.5, and the next ones at 24.5, 36.5.
    let ticks = pattern_of(1, TimeSignature::FourFour, 1, &[0, 1, 2, 3]);
    assert_eq!(
        starts_with(&ticks, 1_250, &[set_tempo(2_500, 1)], 1_000),
        [(0, 1), (13, 1), (25, 1), (37, 1)],
        "halves round up"
    );
    // At 120 BPM a tick is 25 frames and at 60 it is 50: from 0.4 ticks, tick 1 is 30 away.
    assert_eq!(
        starts_with(&ticks, 1_200, &[set_tempo(600, 10)], 1_000),
        [(0, 1), (40, 1), (90, 1), (140, 1)]
    );
    // A change at the first frame: as if playback had started at the new tempo.
    assert_eq!(
        starts_with(&ticks, 1_200, &[set_tempo(600, 0)], 1_000),
        [(0, 1), (50, 1), (100, 1), (150, 1)]
    );
}

#[test]
fn m2_ac_15_a_hit_due_at_the_frame_of_a_tempo_change_still_starts_there_once() {
    // The second pass starts at 122 945.571, so at frame 122 946. The slower tempo takes
    // effect at that frame, 0.429 frames into the pass, which are 1.005 frames at 40 BPM:
    // the third pass, 288 000 frames long, starts at 410 944.995. Counting from the
    // rounded frame would give 410 946.
    let pattern = pattern_of(1, TimeSignature::FourFour, 1, &[0]);

    assert_eq!(
        starts_with(&pattern, 937, &[set_tempo(400, 122_946)], 500_000),
        [(0, 1), (122_946, 1), (410_945, 1)]
    );
}

/// Walks the render frame by frame with the position as a whole number of 1/(600 × rate)
/// ticks, of which a frame at `tenths` / 10 BPM lasts 960 × `tenths`. A Hit starts at the
/// first frame that is less than half a frame before it.
#[test]
fn m2_ac_15_no_error_builds_up_over_many_tempo_changes_and_passes() {
    const LENGTH: usize = 1_500_000;
    const TICK: i64 = 600 * 48_000;
    let ticks = [0, 1, 333, 1_441, 2_879];
    let pattern = pattern_of(1, TimeSignature::ThreeFour, 1, &ticks);
    let tempos = [937, 2_499, 401, 1_203, 1_777, 2_500, 613];
    // About 4000 changes, at all places of a buffer.
    let changes: Vec<(u64, u16)> = (1..LENGTH as u64 / 373)
        .zip(tempos.into_iter().cycle())
        .map(|(index, tenths)| (index * 373, tenths))
        .collect();
    let events: Vec<PadEvent> = changes
        .iter()
        .map(|&(at, tenths)| set_tempo(tenths, at))
        .collect();

    let mut expected = Vec::new();
    let mut hits = (0..).flat_map(|pass| ticks.map(|tick| pass * 2_880 + i64::from(tick)));
    let mut next = hits.next().expect("passes never end");
    let (mut position, mut tenths) = (0, 1_200);
    let mut changes = changes.into_iter().peekable();
    for frame in 0..LENGTH as u64 {
        if let Some((_, new)) = changes.next_if(|&(at, _)| at == frame) {
            tenths = new;
        }
        let one_frame = 960 * i64::from(tenths);
        // Exactly half a frame away is not near enough: halves round up.
        if 2 * (next * TICK - position) < one_frame {
            expected.push((frame, 1));
            next = hits.next().expect("passes never end");
        }
        position += one_frame;
    }

    assert!(expected.len() > 50, "ten passes: {}", expected.len());
    assert_eq!(starts_with(&pattern, 1_200, &events, LENGTH), expected);
}

#[test]
fn issue_81_changes_while_a_pattern_plays_render_the_same_audio_at_any_buffer_size() {
    let mut pads = Pads::new();
    for (number, level) in (1..).zip(LEVELS) {
        pads[pad(Bank::A, number)].chop = Some(constant(level / 8.0, 9_000));
        pads[pad(Bank::A, number)].settings.voice_mode = VoiceMode::Poly;
    }
    let playing = pattern_of(1, TimeSignature::ThreeFour, 1, &[0, 241, 2_879]);
    let second = pattern_of(1, TimeSignature::SevenEight, 2, &[0, 7, 1_000]);
    let third = pattern_of(2, TimeSignature::SixEight, 3, &[3, 5_759]);
    // At 250 BPM the first pass ends at 34 560, a multiple of 128.
    let events = [
        queue(&second, 34_560),
        set_tempo(937, 34_560),
        set_tempo(1_201, 40_001),
        queue(&playing, 60_000),
        queue(&third, 60_001),
        set_tempo(2_499, 130_000),
    ];
    let render = |buffer_size| {
        let settings = RenderSettings {
            buffer_size: FrameCount(buffer_size),
            ..settings(250_000)
        };
        render_pattern_offline(settings, &pads, &playing, tempo(2_500), &events)
            .expect("rates match")
            .audio
    };

    let expected = render(128);

    assert_eq!(expected.frames()[34_560], [0.0625 + 0.125; 2], "the second");
    for buffer_size in [1, 7, 64, 441, 4_096, 250_000] {
        assert!(
            render(buffer_size) == expected,
            "buffers of {buffer_size} frames sound different from buffers of 128"
        );
    }
}

#[test]
fn issue_81_changes_without_a_playing_pattern_do_nothing() {
    let pattern = pattern_of(1, TimeSignature::FourFour, 1, &[0]);
    let events = [queue(&pattern, 0), set_tempo(2_500, 0)];

    let output = render_offline(settings(50_000), &leveled_pads(), &events)
        .expect("rates match")
        .audio;

    assert!(output.frames().iter().all(|&frame| frame == [0.0, 0.0]));
}

/// The engine hands back each Pattern it stops playing: processing aborts this test binary
/// if it frees one itself (ADR-0005).
#[test]
fn issue_81_a_replaced_pattern_comes_back_once_the_queued_one_plays() {
    let [first, second, third] =
        [1, 2, 3].map(|number| pattern_of(1, TimeSignature::FourFour, number, &[0]));
    // At 250 BPM a pass is 46 080 frames. The second is replaced before it plays, so only
    // the first and then the third stop playing.
    let events = [
        queue(&second, 100),
        queue(&third, 200),
        queue(&first, 50_000),
    ];

    for (length, released) in [
        (46_080, 0),
        (46_081, 1),
        (92_160, 1),
        (92_161, 2),
        (200_000, 2),
    ] {
        let output = render_pattern_offline(
            settings(length),
            &leveled_pads(),
            &first,
            tempo(2_500),
            &events,
        )
        .expect("rates match");

        assert_eq!(output.released_patterns, released, "in {length} frames");
    }
    assert_eq!(
        starts_with(&first, 2_500, &events, 200_000),
        [(0, 1), (46_080, 3), (92_160, 1), (138_240, 1), (184_320, 1)]
    );
}

/// Drives [`Engine`] directly, which the maintainer approved under ADR-0010 for the two
/// cases the offline render can't reach: it never plays a second Pattern, and it takes
/// every Pattern back at once. Like a render, it aborts this test binary if the engine
/// allocates or frees (ADR-0005).
#[test]
fn issue_81_every_pattern_comes_back_once_when_replaced_early_or_taken_back_late() {
    let [first, second, third] =
        [1, 2, 3].map(|number| pattern_of(1, TimeSignature::FourFour, number, &[0]));
    // At 250 BPM and 48 kHz a pass is 46 080 frames.
    let mut pass = vec![[0.0; 2]; 46_080];

    // The third plays from its start while the second is queued.
    let mut engine = Engine::new(SAMPLE_RATE, leveled_pads()).expect("rates match");
    assert_eq!(engine.play_pattern(first.clone(), tempo(2_500)), None);
    assert_eq!(engine.queue_pattern(second.clone()), None);
    assert_eq!(
        engine.play_pattern(third.clone(), tempo(2_500)),
        Some(first.clone())
    );
    assert_eq!(engine.released_pattern(), Some(second.clone()));
    for _ in 0..2 {
        engine.process(&mut pass);
        assert_eq!(pass[0], [LEVELS[2]; 2], "the third loops");
        assert_eq!(engine.released_pattern(), None, "both came back already");
    }

    // The third is queued while the first, which the second replaced, was not taken back.
    let mut engine = Engine::new(SAMPLE_RATE, leveled_pads()).expect("rates match");
    assert_eq!(engine.play_pattern(first.clone(), tempo(2_500)), None);
    assert_eq!(engine.queue_pattern(second.clone()), None);
    for level in &LEVELS[..2] {
        engine.process(&mut pass);
        assert_eq!(pass[0], [*level; 2], "the first, then the second");
    }
    assert_eq!(engine.queue_pattern(third), Some(first));
    assert_eq!(engine.released_pattern(), None, "the second still plays");
    engine.process(&mut pass);
    assert_eq!(pass[0], [LEVELS[2]; 2], "the third plays");
    assert_eq!(engine.released_pattern(), Some(second));
    assert_eq!(engine.released_pattern(), None, "both came back already");
}

/// A Hit of `pad` at `tick`, `length` ticks long, at full velocity.
fn long_hit(tick: u32, length: u32, pad: PadId) -> Hit {
    Hit {
        length: TickCount(length),
        ..hit(tick, pad)
    }
}

/// Pads whose Pad A1 is a Gate Pad with a Chop of `length` frames at full level.
fn gate_pads(sample_rate: SampleRate, length: usize) -> Pads {
    let mut pads = Pads::new();
    let a1 = &mut pads[pad(Bank::A, 1)];
    a1.chop = Some(StereoBuffer::new(sample_rate, vec![[1.0, 1.0]; length]));
    a1.settings.trigger_mode = TriggerMode::Gate;
    pads
}

/// The frames at which the level of `output` changes, each with its new level, from
/// silence.
fn level_changes(output: &StereoBuffer) -> Vec<(u64, f32)> {
    let mut level = 0.0;
    (0..)
        .zip(output.frames())
        .filter_map(|(frame, &[left, _])| {
            (std::mem::replace(&mut level, left) != left).then_some((frame, left))
        })
        .collect()
}

#[test]
fn issue_80_a_gate_pads_hit_enters_release_its_length_after_its_start() {
    let a1 = pad(Bank::A, 1);
    // With the default release of 0, a Voice ends at the frame it enters release.
    for (sample_rate, tenths, hit, expected) in [
        // 93.7 BPM at 48 kHz is 32.017 075 8 frames per tick. The Hit lasts 480 ticks and
        // ends 240 ticks into the next pass: ticks 3600 to 4080, then 7440 to 7920.
        (
            SAMPLE_RATE,
            937,
            long_hit(3_600, 480, a1),
            [
                (115_261, 1.0),
                (130_630, 0.0),
                (238_207, 1.0),
                (253_575, 0.0),
            ]
            .as_slice(),
        ),
        // At 120 BPM and 44.1 kHz tick 16 is at 367.5 and tick 32 at 735. Counting a
        // rounded length from the rounded start would give 736.
        (
            SampleRate::from_hz(44_100),
            1_200,
            long_hit(16, 16, a1),
            [(368, 1.0), (735, 0.0)].as_slice(),
        ),
    ] {
        let pattern =
            Pattern::new(bars(1), TimeSignature::FourFour, vec![hit]).expect("the Hit fits");
        let settings = RenderSettings {
            sample_rate,
            length: FrameCount(expected.last().expect("the Hit ends").0 as usize + 1_000),
            ..settings(0)
        };

        let output = render_pattern_offline(
            settings,
            &gate_pads(sample_rate, 200_000),
            &pattern,
            tempo(tenths),
            &[],
        )
        .expect("rates match")
        .audio;

        assert_eq!(level_changes(&output), expected, "{tenths} tenths of a BPM");
    }
}

/// Renders [`gate_pads`] with Pad A1 in Poly, changed by `change`, while a bar of 4/4 with
/// one Hit of A1 from tick 0 to 240 plays at 250 BPM, where a tick is 12 frames: the Hit
/// ends at frame 2880. Returns the level changes of `length` frames.
fn levels_beside_a_hit(
    change: impl Fn(&mut Pads),
    events: &[PadEvent],
    length: usize,
) -> Vec<(u64, f32)> {
    let a1 = pad(Bank::A, 1);
    let mut pads = gate_pads(SAMPLE_RATE, 20_000);
    pads[a1].settings.voice_mode = VoiceMode::Poly;
    change(&mut pads);
    let pattern = Pattern::new(bars(1), TimeSignature::FourFour, vec![long_hit(0, 240, a1)])
        .expect("the Hit fits");
    let output = render_pattern_offline(settings(length), &pads, &pattern, tempo(2_500), events)
        .expect("rates match")
        .audio;
    level_changes(&output)
}

fn press_a1(at: u64) -> PadEvent {
    PadEvent::Press {
        pad: pad(Bank::A, 1),
        velocity: Velocity::MAX,
        at: OutputFrame(at),
    }
}

fn release_a1(at: u64) -> PadEvent {
    PadEvent::Release {
        pad: pad(Bank::A, 1),
        at: OutputFrame(at),
    }
}

#[test]
fn issue_80_releasing_a_pad_key_leaves_the_voices_of_hits_unchanged() {
    assert_eq!(
        levels_beside_a_hit(|_| (), &[press_a1(1_000), release_a1(2_000)], 10_000),
        [(0, 1.0), (1_000, 2.0), (2_000, 1.0), (2_880, 0.0)]
    );
}

#[test]
fn issue_80_the_end_of_a_hit_leaves_the_voices_of_keys_unchanged() {
    assert_eq!(
        levels_beside_a_hit(|_| (), &[press_a1(1_000), release_a1(4_000)], 10_000),
        [(0, 1.0), (1_000, 2.0), (2_880, 1.0), (4_000, 0.0)]
    );
}

fn stop_pattern(at: u64) -> PadEvent {
    PadEvent::StopPattern {
        at: OutputFrame(at),
    }
}

#[test]
fn m2_ac_24_stopping_playback_releases_every_voice_started_by_a_hit() {
    let one_shot = |pads: &mut Pads| {
        pads[pad(Bank::A, 1)].settings.trigger_mode = TriggerMode::OneShot;
    };
    let looping_one_shot = |pads: &mut Pads| {
        one_shot(pads);
        pads[pad(Bank::A, 1)].settings.looping = true;
    };

    assert_eq!(
        levels_beside_a_hit(|_| (), &[stop_pattern(1_500)], 100_000),
        [(0, 1.0), (1_500, 0.0)],
        "Gate"
    );
    assert_eq!(
        levels_beside_a_hit(one_shot, &[stop_pattern(5_000)], 100_000),
        [(0, 1.0), (5_000, 0.0)],
        "One-shot"
    );
    assert_eq!(
        levels_beside_a_hit(looping_one_shot, &[stop_pattern(5_000)], 100_000),
        [(0, 1.0), (5_000, 0.0)],
        "looping One-shot"
    );
}

#[test]
fn issue_80_stopping_playback_leaves_the_voices_of_keys_unchanged() {
    // The key is still held when playback stops, and works as before afterwards.
    let events = [
        press_a1(1_000),
        stop_pattern(1_500),
        release_a1(4_000),
        press_a1(5_000),
        release_a1(6_000),
    ];

    assert_eq!(
        levels_beside_a_hit(|_| (), &events, 100_000),
        [
            (0, 1.0),
            (1_000, 2.0),
            (1_500, 1.0),
            (4_000, 0.0),
            (5_000, 1.0),
            (6_000, 0.0)
        ]
    );
}

#[test]
fn issue_80_the_length_of_a_hit_has_no_effect_on_a_one_shot_pad() {
    // The Chop of 20 000 frames plays whole, in both passes of 46 080 frames.
    assert_eq!(
        levels_beside_a_hit(
            |pads| pads[pad(Bank::A, 1)].settings.trigger_mode = TriggerMode::OneShot,
            &[],
            90_000
        ),
        [(0, 1.0), (20_000, 0.0), (46_080, 1.0), (66_080, 0.0)]
    );
}

#[test]
fn m2_ac_24_a_voice_released_by_stopping_falls_over_the_release_of_its_pad() {
    // 10 ms are 480 frames.
    let pads = |mode| {
        move |pads: &mut Pads| {
            let settings = &mut pads[pad(Bank::A, 1)].settings;
            settings.trigger_mode = mode;
            settings.release = Duration::from_millis(10);
        }
    };
    for mode in [TriggerMode::Gate, TriggerMode::OneShot] {
        let levels = levels_beside_a_hit(pads(mode), &[stop_pattern(1_500)], 10_000);

        let level_at = |frame| levels.iter().find(|&&(at, _)| at == frame);
        assert_eq!(level_at(1_740), Some(&(1_740, 0.5)), "halfway, {mode:?}");
        assert_eq!(levels.last(), Some(&(1_980, 0.0)), "{mode:?}");
    }
}

#[test]
fn issue_80_a_hit_longer_than_a_pass_goes_on_beside_the_one_of_the_next_pass() {
    let a1 = pad(Bank::A, 1);
    let mut pads = gate_pads(SAMPLE_RATE, 200_000);
    pads[a1].settings.voice_mode = VoiceMode::Poly;
    let playing = Pattern::new(
        bars(1),
        TimeSignature::FourFour,
        vec![long_hit(0, 5_760, a1)],
    )
    .expect("the Hit fits");
    let empty = pattern_of(1, TimeSignature::SevenEight, 1, &[]);

    // At 250 BPM a pass is 46 080 frames and the Hit lasts one and a half. From the third
    // pass another Pattern plays, and the second Hit still ends in it.
    let output = render_pattern_offline(
        settings(200_000),
        &pads,
        &playing,
        tempo(2_500),
        &[queue(&empty, 50_000)],
    )
    .expect("rates match")
    .audio;

    assert_eq!(
        level_changes(&output),
        [(0, 1.0), (46_080, 2.0), (69_120, 1.0), (115_200, 0.0)]
    );
}

#[test]
fn issue_80_the_length_of_a_hit_follows_a_tempo_change() {
    // The Hit lasts 240 ticks: 100 at 12 frames each, and 140 at 24 from frame 1200.
    assert_eq!(
        levels_beside_a_hit(|_| (), &[set_tempo(1_250, 1_200)], 10_000),
        [(0, 1.0), (4_560, 0.0)]
    );
}

/// A Mono Pad whose Hit ends where its next one starts. With a release of 0, the first
/// Voice is over at that frame; stopped before it was released, it would fade beside the
/// second for 2 ms.
#[test]
fn issue_80_at_one_frame_releases_come_before_new_hits() {
    let a1 = pad(Bank::A, 1);
    let hits = vec![
        long_hit(0, 240, a1),
        Hit {
            velocity: velocity(64),
            ..long_hit(240, 240, a1)
        },
    ];
    let pattern = Pattern::new(bars(1), TimeSignature::FourFour, hits).expect("the Hits fit");

    let output = render_pattern_offline(
        settings(10_000),
        &gate_pads(SAMPLE_RATE, 20_000),
        &pattern,
        tempo(2_500),
        &[],
    )
    .expect("rates match")
    .audio;

    let [first, second, end] = level_changes(&output)[..] else {
        panic!("one level per Hit: {:?}", level_changes(&output));
    };
    assert_eq!((first, second.0, end), ((0, 1.0), 2_880, (5_760, 0.0)));
    assert_decibels(second.1, 1.0, VELOCITY_LEVELS[2].1, "the second Hit");
}

#[test]
fn issue_80_stopping_hands_back_a_queued_pattern_and_plays_no_more_hits() {
    let [first, second] =
        [1, 2].map(|number| pattern_of(1, TimeSignature::FourFour, number, &[0, 240]));
    // Stopped at the frame of the second Hit; the Pattern queued after that has nothing to
    // follow.
    let events = [
        queue(&second, 100),
        stop_pattern(2_880),
        queue(&second, 3_000),
    ];

    assert_eq!(starts_with(&first, 2_500, &events, 100_000), [(0, 1)]);
    let output = render_pattern_offline(
        settings(100_000),
        &leveled_pads(),
        &first,
        tempo(2_500),
        &events,
    )
    .expect("rates match");
    assert_eq!(output.released_patterns, 1);
}

#[test]
fn issue_80_gate_lengths_and_stopping_render_the_same_audio_at_any_buffer_size() {
    let (a1, a2) = (pad(Bank::A, 1), pad(Bank::A, 2));
    let mut pads = gate_pads(SAMPLE_RATE, 200_000);
    pads[a1].settings.voice_mode = VoiceMode::Poly;
    pads[a1].settings.release = Duration::from_millis(20);
    pads[a2].chop = Some(constant(0.25, 5_000));
    pads[a2].settings.looping = true;
    pads[a2].settings.release = Duration::from_millis(20);
    // At 250 BPM a tick is 12 frames: the first Hit ends at 2880 and the last one 1200
    // frames into the next pass, which starts at 34 560.
    let hits = vec![
        long_hit(0, 240, a1),
        hit(240, a2),
        long_hit(2_000, 7, a1),
        long_hit(2_700, 280, a1),
    ];
    let pattern = Pattern::new(bars(1), TimeSignature::ThreeFour, hits).expect("the Hits fit");
    let events = [
        press_a1(2_880),
        set_tempo(937, 36_000),
        release_a1(40_001),
        stop_pattern(150_000),
    ];
    let render = |buffer_size| {
        let settings = RenderSettings {
            buffer_size: FrameCount(buffer_size),
            ..settings(160_000)
        };
        render_pattern_offline(settings, &pads, &pattern, tempo(2_500), &events)
            .expect("rates match")
            .audio
    };

    let expected = render(128);

    assert!(expected.frames()[150_000] != [0.0, 0.0], "stopped sounding");
    assert_eq!(expected.frames()[151_000], [0.0, 0.0], "released");
    for buffer_size in [1, 7, 64, 441, 4_096, 160_000] {
        assert!(
            render(buffer_size) == expected,
            "buffers of {buffer_size} frames sound different from buffers of 128"
        );
    }
}

/// Renders the next `length` frames of `engine`, in buffers of 128.
fn process(engine: &mut Engine, length: usize) -> StereoBuffer {
    let mut out = vec![[0.0; 2]; length];
    for buffer in out.chunks_mut(128) {
        engine.process(buffer);
    }
    StereoBuffer::new(SAMPLE_RATE, out)
}

/// Drives [`Engine`] directly, which the maintainer approved under ADR-0010: the offline
/// render never plays a second Pattern.
#[test]
fn issue_80_playing_another_pattern_releases_the_voices_of_hits_and_not_those_of_keys() {
    let (a1, a2) = (pad(Bank::A, 1), pad(Bank::A, 2));
    let mut pads = gate_pads(SAMPLE_RATE, 100_000);
    pads[a1].settings.voice_mode = VoiceMode::Poly;
    pads[a2].chop = Some(constant(0.25, 100_000));
    pads[a2].settings.looping = true;
    // At 250 BPM a tick is 12 frames: the Hit of A1 would end at frame 24 000.
    let first = Pattern::new(
        bars(1),
        TimeSignature::FourFour,
        vec![long_hit(0, 2_000, a1), hit(0, a2)],
    )
    .expect("the Hits fit");
    let second = pattern_of(1, TimeSignature::FourFour, 1, &[100]);
    let mut engine = Engine::new(SAMPLE_RATE, pads).expect("rates match");

    assert_eq!(engine.play_pattern(first.clone(), tempo(2_500)), None);
    engine.press_pad(a1, Velocity::MAX);
    let before = process(&mut engine, 1_000);
    assert_eq!(engine.play_pattern(second, tempo(2_500)), Some(first));
    let after = process(&mut engine, 10_000);

    assert_eq!(level_changes(&before), [(0, 2.25)], "a key and two Hits");
    // The key alone, then the Hit of the second Pattern from tick 100 to 340.
    assert_eq!(
        level_changes(&after),
        [(0, 1.0), (1_200, 2.0), (4_080, 1.0)]
    );
}

/// Drives [`Engine`] directly, which the maintainer approved under ADR-0010: the offline
/// render has no event that changes Pad Settings.
#[test]
fn issue_80_a_one_shot_pad_turned_gate_after_its_hit_ended_releases_the_voice_at_once() {
    let a1 = pad(Bank::A, 1);
    let gate = gate_pads(SAMPLE_RATE, 20_000);
    let mut one_shot = gate.clone();
    one_shot[a1].settings.trigger_mode = TriggerMode::OneShot;
    // At 250 BPM a tick is 12 frames: the Hit ends at frame 2880.
    let pattern = pattern_of(1, TimeSignature::FourFour, 1, &[0]);

    for (turned_at, changes_after) in [
        // After the end of the Hit: silent from the first frame on.
        (5_000, vec![]),
        // Before it: the Hit still ends at its length.
        (1_000, vec![(0, 1.0), (1_880, 0.0)]),
    ] {
        let mut engine = Engine::new(SAMPLE_RATE, one_shot.clone()).expect("rates match");
        assert_eq!(engine.play_pattern(pattern.clone(), tempo(2_500)), None);
        let before = process(&mut engine, turned_at);
        engine.set_pad_settings(a1, gate[a1].settings);
        let after = process(&mut engine, 10_000);

        assert_eq!(level_changes(&before), [(0, 1.0)], "turned at {turned_at}");
        assert_eq!(
            level_changes(&after),
            changes_after,
            "turned at {turned_at}"
        );
    }
}

/// 64 Voices, all silent but the oldest, a tail in release. One of them ends without a
/// release at the frame a Hit starts, so the Hit takes its place and not the tail's.
#[test]
fn issue_80_a_hit_takes_the_place_of_a_voice_that_ends_at_its_frame() {
    let [tail, held, ends, starts] = [1, 2, 3, 4].map(|number| pad(Bank::A, number));
    let mut pads = Pads::new();
    for (pad, level) in [(tail, 1.0), (held, 0.0), (ends, 0.0), (starts, 0.0)] {
        pads[pad].chop = Some(constant(level, 100_000));
        pads[pad].settings.trigger_mode = TriggerMode::Gate;
        pads[pad].settings.voice_mode = VoiceMode::Poly;
    }
    // 1 s is 48 000 frames.
    pads[tail].settings.release = Duration::from_secs(1);
    let press = |pad| PadEvent::Press {
        pad,
        velocity: Velocity::MAX,
        at: OutputFrame(0),
    };
    let mut events = vec![press(tail)];
    events.extend((0..62).map(|_| press(held)));
    events.push(PadEvent::Release {
        pad: tail,
        at: OutputFrame(0),
    });
    // At 250 BPM a tick is 12 frames: the first Hit ends at frame 2880.
    let hits = vec![hit(0, ends), hit(240, starts)];
    let pattern = Pattern::new(bars(1), TimeSignature::FourFour, hits).expect("the Hits fit");

    let output = render_pattern_offline(settings(13_000), &pads, &pattern, tempo(2_500), &events)
        .expect("rates match")
        .audio;

    assert_eq!(
        output.frames()[12_000],
        [0.75; 2],
        "a quarter into the release"
    );
}

fn swing(percent: u8, resolution: SwingResolution) -> Swing {
    Swing {
        amount: SwingAmount::new(percent).expect("Swing goes from 50% to 75%"),
        resolution,
    }
}

#[test]
fn m2_ac_09_swung_hits_start_at_the_frames_worked_out_by_hand() {
    // At 62% a 1/16 of 240 ticks is delayed by 0.24 × 240 = 57.6 ticks and a 1/8 of 480 by
    // 115.2. At 93.7 BPM and 48 kHz a tick is 32.017 075 8 frames: tick 297.6 is at 9528.28
    // and tick 595.2 at 19 056.56. Rounding the delay to 58 or 115 ticks would give 9541
    // and 19 050.
    let straight = pattern_of(1, TimeSignature::FourFour, 1, &[0, 240, 480, 960]);

    let sixteenths = straight
        .clone()
        .with_swing(swing(62, SwingResolution::Sixteenth));
    assert_eq!(
        starts_with(&sixteenths, 937, &[], 40_000),
        [(0, 1), (9_528, 1), (15_368, 1), (30_736, 1)]
    );

    let eighths = straight.with_swing(swing(62, SwingResolution::Eighth));
    assert_eq!(
        starts_with(&eighths, 937, &[], 40_000),
        [(0, 1), (7_684, 1), (19_057, 1), (30_736, 1)]
    );
}

#[test]
fn m2_ac_09_odd_steps_are_counted_from_the_start_of_each_bar() {
    // A bar of 7/8 has seven 1/8 Steps, so the second one starts on the eighth Step of the
    // Pattern, and it is not late. At 75% every second Step of a bar is 240 ticks late.
    let steps: Vec<u32> = (0..14).map(|step| step * 480).collect();
    let pattern = pattern_of(2, TimeSignature::SevenEight, 1, &steps)
        .with_swing(swing(75, SwingResolution::Eighth));

    let first_bar = [0, 720, 960, 1_680, 1_920, 2_640, 2_880];
    let second_bar = [3_360, 4_080, 4_320, 5_040, 5_280, 6_000, 6_240];
    let next_pass = [6_720, 7_440];
    // At 250 BPM and 48 kHz a tick is 12 frames.
    let expected: Vec<(u64, u8)> = [&first_bar[..], &second_bar, &next_pass]
        .concat()
        .into_iter()
        .map(|tick| (tick * 12, 1))
        .collect();
    assert_eq!(starts_with(&pattern, 2_500, &[], 7_500 * 12), expected);
}

#[test]
fn m2_ac_09_hits_off_the_odd_steps_play_on_time_also_before_a_swung_one() {
    // At 75% the Hit at tick 240 plays at tick 360, after those that follow it closely.
    let others = [239, 241, 359, 361, 480].map(|tick| hit(tick, pad(Bank::A, 2)));
    let mut hits = vec![hit(240, pad(Bank::A, 1))];
    hits.extend(others);
    let pattern = Pattern::new(bars(1), TimeSignature::FourFour, hits)
        .expect("the Hits fit")
        .with_swing(swing(75, SwingResolution::Sixteenth));

    // At 250 BPM and 48 kHz a tick is 12 frames.
    assert_eq!(
        starts_with(&pattern, 2_500, &[], 6_000),
        [
            (2_868, 2),
            (2_892, 2),
            (4_308, 2),
            (4_320, 1),
            (4_332, 2),
            (5_760, 2)
        ]
    );
}

/// Two Pads of one Choke Group: each start stops the other, so the Pad that goes on
/// sounding is the one that started last.
#[test]
fn m2_ac_09_a_swung_hit_starts_in_pad_order_with_the_one_it_lands_on() {
    let (a1, a2) = (pad(Bank::A, 1), pad(Bank::A, 2));
    let mut pads = Pads::new();
    for (pad, level) in [(a1, 0.1), (a2, 0.2)] {
        pads[pad].chop = Some(constant(level, 2_000));
        pads[pad].settings.choke_group = ChokeGroup::new(1);
    }
    for (swung, on_time) in [(a1, a2), (a2, a1)] {
        // At 75% tick 240 plays at tick 360: frame 4320 at 250 BPM.
        let hits = vec![hit(240, swung), hit(360, on_time)];
        let pattern = Pattern::new(bars(1), TimeSignature::FourFour, hits)
            .expect("the Hits fit")
            .with_swing(swing(75, SwingResolution::Sixteenth));

        let output = render_pattern_offline(settings(6_000), &pads, &pattern, tempo(2_500), &[])
            .expect("rates match")
            .audio;

        assert_eq!(output.frames()[4_319], [0.0; 2]);
        assert_eq!(output.frames()[5_000], [0.2; 2], "A2, with {swung} swung");
    }
}

#[test]
fn m2_ac_09_a_swung_gate_hit_keeps_its_length() {
    let a1 = pad(Bank::A, 1);
    for (percent, tenths, hit, expected) in [
        // At 62% tick 240 plays at tick 297.6 and ends at 537.6: at 93.7 BPM, with
        // 32.017 075 8 frames per tick, frames 9528.28 and 17 212.38.
        (
            62,
            937,
            long_hit(240, 240, a1),
            [(9_528, 1.0), (17_212, 0.0)],
        ),
        // At 75% tick 3600 plays at tick 3720 and ends at 4200, in the next pass: at 250
        // BPM a tick is 12 frames.
        (
            75,
            2_500,
            long_hit(3_600, 480, a1),
            [(44_640, 1.0), (50_400, 0.0)],
        ),
    ] {
        let pattern = Pattern::new(bars(1), TimeSignature::FourFour, vec![hit])
            .expect("the Hit fits")
            .with_swing(swing(percent, SwingResolution::Sixteenth));

        let output = render_pattern_offline(
            settings(60_000),
            &gate_pads(SAMPLE_RATE, 100_000),
            &pattern,
            tempo(tenths),
            &[],
        )
        .expect("rates match")
        .audio;

        assert_eq!(level_changes(&output), expected, "at {percent}%");
    }
}

#[test]
fn issue_82_swing_outside_50_to_75_percent_is_refused() {
    assert!(SwingAmount::new(49).is_none() && SwingAmount::new(76).is_none());
}

/// Percentages of Swing and how late each plays an odd 1/16 and an odd 1/8, in tenths of a
/// tick: (2 × swing − 1) × 240 and × 480 ticks, worked out by hand.
const DELAYS_IN_TENTH_TICKS: [(u8, u64, u64); 5] = [
    (50, 0, 0),
    (51, 48, 96),
    (62, 576, 1_152),
    (67, 816, 1_632),
    (75, 1_200, 2_400),
];

#[test]
fn m2_ac_09_swing_delays_odd_steps_at_every_tempo_without_drift() {
    const PASSES: u64 = 3;
    // Ticks of a bar of 4/4, each with whether it is an odd 1/16 and an odd 1/8.
    let hits = [
        (0, false, false),
        (240, true, false),
        (480, false, true),
        (1_200, true, false),
        (1_921, false, false),
        (2_400, false, true),
        (3_120, true, false),
        (3_360, false, true),
    ];
    for sample_rate in [SampleRate::from_hz(44_100), SAMPLE_RATE] {
        for tenths in [400, 937, 1_200, 2_500] {
            for (percent, late_sixteenth, late_eighth) in DELAYS_IN_TENTH_TICKS {
                for resolution in [SwingResolution::Sixteenth, SwingResolution::Eighth] {
                    let ticks = hits.map(|(tick, _, _)| tick);
                    let pattern = pattern_of(1, TimeSignature::FourFour, 1, &ticks)
                        .with_swing(swing(percent, resolution));
                    // The whole frames in the passes, which leave out the next one.
                    let length = PASSES * 3_840 * 600 * u64::from(sample_rate.hz())
                        / (960 * u64::from(tenths));

                    let starts = starts_of(&pattern, sample_rate, length as usize, tenths);

                    let expected: Vec<u64> = (0..PASSES)
                        .flat_map(|pass| {
                            hits.map(|(tick, odd_sixteenth, odd_eighth)| {
                                let late = match resolution {
                                    SwingResolution::Sixteenth if odd_sixteenth => late_sixteenth,
                                    SwingResolution::Eighth if odd_eighth => late_eighth,
                                    _ => 0,
                                };
                                10 * (pass * 3_840 + u64::from(tick)) + late
                            })
                        })
                        .collect();
                    assert_eq!(starts.len(), expected.len(), "{percent}% {resolution:?}");
                    for (start, tenth_ticks) in starts.into_iter().zip(expected) {
                        assert_frame_of_tenth_ticks(start, tenth_ticks, tenths, sample_rate);
                    }
                }
            }
        }
    }
}

#[test]
fn m2_ac_09_a_pattern_with_swing_renders_the_same_audio_at_any_buffer_size() {
    let a1 = pad(Bank::A, 1);
    let mut pads = gate_pads(SAMPLE_RATE, 20_000);
    pads[a1].settings.voice_mode = VoiceMode::Poly;
    // At 250 BPM and 75% tick 2640 plays at tick 2760; the queued Pattern is straight.
    let hits = vec![hit(0, a1), hit(240, a1), hit(300, a1), hit(2_640, a1)];
    let pattern = Pattern::new(bars(1), TimeSignature::ThreeFour, hits)
        .expect("the Hits fit")
        .with_swing(swing(75, SwingResolution::Sixteenth));
    let straight = pattern_of(1, TimeSignature::ThreeFour, 1, &[0, 240]);
    // The tempo changes at tick 300, between where the Hit at 240 is and where it plays.
    let events = [set_tempo(937, 3_600), queue(&straight, 50_000)];
    let render = |buffer_size| {
        let settings = RenderSettings {
            buffer_size: FrameCount(buffer_size),
            ..settings(120_000)
        };
        render_pattern_offline(settings, &pads, &pattern, tempo(2_500), &events)
            .expect("rates match")
            .audio
    };

    let expected = render(128);

    // At 93.7 BPM, with 32.017 075 8 frames per tick, tick 2760 is at frame 82 362.
    assert_eq!(expected.frames()[82_361], [0.0; 2], "before the last Hit");
    assert_eq!(expected.frames()[82_362], [1.0; 2], "the last Hit");
    for buffer_size in [1, 7, 64, 441, 4_096, 120_000] {
        assert!(
            render(buffer_size) == expected,
            "buffers of {buffer_size} frames sound different from buffers of 128"
        );
    }
}

#[test]
fn m2_ac_09_a_tempo_change_while_a_swung_hit_is_due_moves_it() {
    // At 75% tick 240 plays at tick 360. At 250 BPM a tick is 12 frames, so the tempo
    // changes at tick 300; the 60 ticks left last 24 frames each at 125 BPM.
    let pattern = pattern_of(1, TimeSignature::FourFour, 1, &[240])
        .with_swing(swing(75, SwingResolution::Sixteenth));

    assert_eq!(
        starts_with(&pattern, 2_500, &[set_tempo(1_250, 3_600)], 20_000),
        [(5_040, 1)]
    );
}
