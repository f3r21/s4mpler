//! Seam 1 of ADR-0010: offline render of a Pattern playing in a loop (#79). Expected
//! frames come from the formula of the M2 spec (#78) in whole numbers, or are worked out
//! by hand.

mod support;

use s4mpler_engine::{
    Bank, Bars, ChokeGroup, FrameCount, Hit, OutputFrame, PadEvent, PadId, Pads, Pattern,
    PatternError, ProjectTempo, RenderSettings, SampleRate, StereoBuffer, Tick, TimeSignature,
    Velocity, VoiceMode, render_offline, render_pattern_offline,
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

/// A Hit of `pad` at `tick`, at full velocity.
fn hit(tick: u32, pad: PadId) -> Hit {
    Hit {
        tick: Tick(tick),
        pad,
        velocity: Velocity::MAX,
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
    let settings = RenderSettings {
        sample_rate,
        buffer_size: FrameCount(128),
        length: FrameCount(length),
    };
    let output = render_pattern_offline(
        settings,
        &one_frame_pads(sample_rate),
        &pattern,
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

/// Fails unless `frame` is round(`tick` / 960 × 60 / T × `sample_rate`), with T being
/// `tenths` / 10 BPM and halves rounded up. Checks the definition of rounding on whole
/// numbers instead of dividing: the exact position is `tick` × 600 × rate over
/// 960 × tenths, and it lies from half a frame before `frame` to less than half after.
fn assert_frame_of_tick(frame: u64, tick: u64, tenths: u16, sample_rate: SampleRate) {
    let exact = i128::from(tick) * 600 * i128::from(sample_rate.hz());
    let one_frame = 960 * i128::from(tenths);
    let twice_the_error = 2 * (exact - i128::from(frame) * one_frame);
    assert!(
        (-one_frame..one_frame).contains(&twice_the_error),
        "tick {tick} at {tenths} tenths of a BPM and {} Hz started at frame {frame}, not at {}",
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
