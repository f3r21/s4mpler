//! Seam 1 of ADR-0010: offline render of the Metronome and the Count-in (#83). Expected
//! frames come from the formula of the M2 spec (#78) in whole numbers, or are worked out by
//! hand.

mod support;

use s4mpler_engine::{
    Bank, Bars, FrameCount, Hit, Metronome, OutputFrame, PadEvent, PadId, Pads, Pattern,
    ProjectTempo, RenderSettings, SampleRate, StereoBuffer, Swing, SwingAmount, SwingResolution,
    Tick, TickCount, TimeSignature, Velocity, VoiceMode, render_offline, render_pattern_offline,
};
use support::assert_frame_of_tick;

const SAMPLE_RATE: SampleRate = SampleRate::from_hz(48_000);

fn settings(length: usize) -> RenderSettings {
    RenderSettings {
        sample_rate: SAMPLE_RATE,
        buffer_size: FrameCount(128),
        length: FrameCount(length),
    }
}

/// The tempo of `tenths` tenths of a BPM.
fn tempo(tenths: u16) -> ProjectTempo {
    ProjectTempo::from_tenths(tenths).expect("tempos run from 40 to 250 BPM")
}

/// A Pattern of `count` bars of `time_signature` without Hits.
fn empty_pattern(count: u8, time_signature: TimeSignature) -> Pattern {
    let bars = Bars::new(count).expect("a Pattern has 1 to 4 bars");
    Pattern::new(bars, time_signature, Vec::new()).expect("no Hit to refuse")
}

/// The Metronome turned on at 0 dB, or off, from `at`.
fn set_metronome(on: bool, at: u64) -> PadEvent {
    PadEvent::SetMetronome {
        metronome: Metronome { on, volume: 0.0 },
        at: OutputFrame(at),
    }
}

/// The frames at which a sound starts in `output` after at least 10 ms of silence, or at
/// its beginning, each with the peak level of the sound.
fn sounds(output: &StereoBuffer) -> Vec<(u64, f32)> {
    let gap = output.sample_rate().hz() as usize / 100;
    let mut sounds: Vec<(u64, f32)> = Vec::new();
    let mut silent = gap;
    for (frame, &[left, right]) in (0..).zip(output.frames()) {
        assert_eq!(left, right, "frame {frame}: clicks are in the centre");
        if left == 0.0 {
            silent += 1;
            continue;
        }
        if silent >= gap {
            sounds.push((frame, 0.0));
        }
        silent = 0;
        let (_, peak) = sounds.last_mut().expect("a sound started");
        *peak = peak.max(left.abs());
    }
    sounds
}

/// Every Time Signature with the beats of its bar, from the spec: how many, and how long
/// each is in ticks.
const BEATS: [(TimeSignature, u64, u64); 5] = [
    (TimeSignature::ThreeFour, 3, 960),
    (TimeSignature::FourFour, 4, 960),
    (TimeSignature::FiveFour, 5, 960),
    (TimeSignature::SixEight, 6, 480),
    (TimeSignature::SevenEight, 7, 480),
];

#[test]
fn m2_ac_10_the_metronome_clicks_on_every_beat_of_the_denominator_louder_on_beat_1() {
    for (time_signature, beats, ticks) in BEATS {
        // At 250 BPM and 48 kHz a tick is 12 frames. Two bars play twice.
        let length = 4 * beats * ticks * 12;

        let output = render_pattern_offline(
            settings(length as usize),
            &Pads::new(),
            &empty_pattern(2, time_signature),
            tempo(2_500),
            &[set_metronome(true, 0)],
        )
        .expect("rates match")
        .audio;

        let sounds = sounds(&output);
        let frames: Vec<u64> = sounds.iter().map(|&(frame, _)| frame).collect();
        let expected: Vec<u64> = (0..4 * beats).map(|beat| beat * ticks * 12).collect();
        assert_eq!(frames, expected, "{time_signature:?}");
        for (beat, &(_, peak)) in (0..).zip(&sounds) {
            if beat % beats == 0 {
                assert_eq!(peak, sounds[0].1, "{time_signature:?}: beat 1 of a bar");
            } else {
                assert_eq!(peak, sounds[1].1, "{time_signature:?}: another beat");
            }
        }
        assert!(sounds[0].1 > 1.5 * sounds[1].1, "beat 1 is louder");
    }
}

/// The peak levels of a click on beat 1 of a bar and on another beat, at 0 dB.
const ACCENT: f32 = 0.5;
const BEAT: f32 = 0.25;
/// The level of the one-frame Chop of [`one_frame_pads`].
const PAD: f32 = 1.0;

fn a1() -> PadId {
    PadId::new(Bank::A, 1).expect("Pad numbers run from 1 to 16")
}

/// Pads whose Pad A1 holds a Chop of a single frame.
fn one_frame_pads() -> Pads {
    let mut pads = Pads::new();
    pads[a1()].chop = Some(StereoBuffer::new(SAMPLE_RATE, vec![[PAD, PAD]]));
    pads
}

/// A Pattern of one bar of `time_signature` with a Hit of Pad A1 at each of `ticks`.
fn pattern_of(time_signature: TimeSignature, ticks: &[u32]) -> Pattern {
    let hits = ticks.iter().map(|&tick| Hit {
        tick: Tick(tick),
        pad: a1(),
        velocity: Velocity::MAX,
        length: TickCount(240),
    });
    let one = Bars::new(1).expect("a Pattern has 1 to 4 bars");
    Pattern::new(one, time_signature, hits.collect()).expect("the Hits fit")
}

/// `pattern` starts with a Count-in at `at`, at `tenths` tenths of a BPM.
fn count_in(pattern: &Pattern, tenths: u16, at: u64) -> PadEvent {
    PadEvent::CountIn {
        pattern: pattern.clone(),
        tempo: tempo(tenths),
        at: OutputFrame(at),
    }
}

/// The sounds in `length` frames of [`one_frame_pads`] with `events`.
fn sounds_of(events: &[PadEvent], length: usize) -> Vec<(u64, f32)> {
    let output = render_offline(settings(length), &one_frame_pads(), events)
        .expect("rates match")
        .audio;
    sounds(&output)
}

#[test]
fn m2_ac_04_the_count_in_is_one_bar_of_metronome_then_the_pattern_from_its_start() {
    // At 93.7 BPM and 48 kHz a beat of 960 ticks is 30 736.39 frames and the bar 122 945.57:
    // the Pattern starts at 122 946 and its second pass at 245 891.14. The Metronome is off,
    // so it clicks in the Count-in only.
    let pattern = pattern_of(TimeSignature::FourFour, &[0, 960]);

    assert_eq!(
        sounds_of(&[count_in(&pattern, 937, 0)], 250_000),
        [
            (0, ACCENT),
            (30_736, BEAT),
            (61_473, BEAT),
            (92_209, BEAT),
            (122_946, PAD),
            (153_682, PAD),
            (245_891, PAD)
        ]
    );
}

fn press(at: u64) -> PadEvent {
    PadEvent::Press {
        pad: a1(),
        velocity: Velocity::MAX,
        at: OutputFrame(at),
    }
}

#[test]
fn m2_ac_04_m2_ac_10_beats_are_at_their_exact_frames_through_the_count_in_and_every_pass() {
    const BARS: u64 = 5;
    for sample_rate in [SampleRate::from_hz(44_100), SAMPLE_RATE] {
        for tenths in [400, 937, 1_200, 2_499] {
            for (time_signature, beats, ticks) in BEATS {
                // The whole frames in the bars, which leave out the next one.
                let length = BARS * beats * ticks * 600 * u64::from(sample_rate.hz())
                    / (960 * u64::from(tenths));
                let settings = RenderSettings {
                    sample_rate,
                    ..settings(length as usize)
                };
                let events = [
                    set_metronome(true, 0),
                    count_in(&empty_pattern(1, time_signature), tenths, 0),
                ];

                let output = render_offline(settings, &Pads::new(), &events)
                    .expect("rates match")
                    .audio;

                let sounds = sounds(&output);
                assert_eq!(sounds.len() as u64, BARS * beats, "{time_signature:?}");
                for (beat, (frame, peak)) in (0..).zip(sounds) {
                    assert_frame_of_tick(frame, beat * ticks, tenths, sample_rate);
                    let level = if beat % beats == 0 { ACCENT } else { BEAT };
                    assert_eq!(peak, level, "beat {beat} of {time_signature:?}");
                }
            }
        }
    }
}

#[test]
fn m2_ac_10_swing_does_not_move_the_metronome() {
    // Swing at 1/8 and 75% plays a Hit on the second beat of 6/8 240 ticks late, at tick
    // 720. At 250 BPM and 48 kHz a tick is 12 frames.
    let swung = pattern_of(TimeSignature::SixEight, &[480]).with_swing(Swing {
        amount: SwingAmount::new(75).expect("Swing goes from 50% to 75%"),
        resolution: SwingResolution::Eighth,
    });

    let output = render_pattern_offline(
        settings(17_000),
        &one_frame_pads(),
        &swung,
        tempo(2_500),
        &[set_metronome(true, 0)],
    )
    .expect("rates match")
    .audio;

    assert_eq!(
        sounds(&output),
        [(0, ACCENT), (5_760, BEAT), (8_640, PAD), (11_520, BEAT)]
    );
}

#[test]
fn m2_ac_10_the_metronome_has_its_own_volume_and_switch() {
    // At 250 BPM and 48 kHz a beat of 4/4 is 11 520 frames. Each change is at the frame of a
    // beat and holds for it. +6 dB is a gain of 1.995 26 and −6 dB one of 0.501 19.
    let metronome = |on, volume, beat: u64| PadEvent::SetMetronome {
        metronome: Metronome { on, volume },
        at: OutputFrame(beat * 11_520),
    };
    let events = [
        metronome(true, 6.0, 1),
        metronome(true, -6.0, 2),
        metronome(false, 6.0, 3),
        metronome(true, f32::NEG_INFINITY, 4),
        metronome(true, 0.0, 5),
    ];

    let output = render_pattern_offline(
        settings(6 * 11_520),
        &Pads::new(),
        &empty_pattern(1, TimeSignature::FourFour),
        tempo(2_500),
        &events,
    )
    .expect("rates match")
    .audio;

    let sounds = sounds(&output);
    let expected = [(11_520, 0.498_815), (23_040, 0.125_297), (57_600, BEAT)];
    assert_eq!(sounds.len(), expected.len(), "{sounds:?}");
    for ((frame, peak), (expected_frame, level)) in sounds.into_iter().zip(expected) {
        assert_eq!(frame, expected_frame);
        assert!((peak - level).abs() < 1e-5, "{peak} at {frame}");
    }
}

#[test]
fn issue_83_pads_can_be_played_during_the_count_in() {
    let pattern = pattern_of(TimeSignature::ThreeFour, &[0]);

    // At 250 BPM a beat is 11 520 frames.
    assert_eq!(
        sounds_of(&[count_in(&pattern, 2_500, 0), press(5_000)], 35_000),
        [
            (0, ACCENT),
            (5_000, PAD),
            (11_520, BEAT),
            (23_040, BEAT),
            (34_560, PAD)
        ]
    );
}

#[test]
fn issue_83_stopping_during_the_count_in_plays_neither_clicks_nor_hits() {
    let pattern = pattern_of(TimeSignature::FourFour, &[0]);
    let stop = PadEvent::StopPlayback {
        at: OutputFrame(11_520),
    };

    assert_eq!(
        sounds_of(&[count_in(&pattern, 2_500, 0), stop], 100_000),
        [(0, ACCENT)]
    );
}

#[test]
fn issue_83_the_count_in_follows_a_tempo_change() {
    let pattern = pattern_of(TimeSignature::ThreeFour, &[0]);
    let slower = PadEvent::SetTempo {
        tempo: tempo(1_250),
        at: OutputFrame(17_280),
    };

    // A beat is 11 520 frames at 250 BPM and 23 040 at 125: the tempo halves in the middle
    // of the second beat, whose other half lasts 11 520.
    assert_eq!(
        sounds_of(&[count_in(&pattern, 2_500, 0), slower], 52_000),
        [(0, ACCENT), (11_520, BEAT), (28_800, BEAT), (51_840, PAD)]
    );
}

#[test]
fn issue_83_a_count_in_replaces_the_pattern_that_plays() {
    let playing = pattern_of(TimeSignature::FourFour, &[0, 960, 1_920]);
    let next = pattern_of(TimeSignature::ThreeFour, &[0]);

    // A beat is 11 520 frames: the Count-in starts in the middle of the second one.
    let output = render_pattern_offline(
        settings(52_000),
        &one_frame_pads(),
        &playing,
        tempo(2_500),
        &[count_in(&next, 2_500, 17_280)],
    )
    .expect("rates match")
    .audio;

    assert_eq!(
        sounds(&output),
        [
            (0, PAD),
            (11_520, PAD),
            (17_280, ACCENT),
            (28_800, BEAT),
            (40_320, BEAT),
            (51_840, PAD)
        ]
    );
}

fn queue(pattern: &Pattern, at: u64) -> PadEvent {
    PadEvent::QueuePattern {
        pattern: pattern.clone(),
        at: OutputFrame(at),
    }
}

#[test]
fn issue_83_the_metronome_follows_the_time_signature_of_a_queued_pattern() {
    // At 250 BPM a quarter is 11 520 frames and an eighth 5760. The Count-in ends in the
    // 3/4 it started in, at 34 560, where the first pass of the 6/8 Pattern starts.
    let events = [
        set_metronome(true, 0),
        count_in(&empty_pattern(1, TimeSignature::ThreeFour), 2_500, 0),
        queue(&empty_pattern(1, TimeSignature::SixEight), 100),
    ];

    assert_eq!(
        sounds_of(&events, 70_000),
        [
            (0, ACCENT),
            (11_520, BEAT),
            (23_040, BEAT),
            (34_560, ACCENT),
            (40_320, BEAT),
            (46_080, BEAT),
            (51_840, BEAT),
            (57_600, BEAT),
            (63_360, BEAT),
            (69_120, ACCENT)
        ]
    );
}

/// The Count-in of a bar of 3/4 at 250 BPM, without its Hits.
const COUNT_IN: [(u64, f32); 3] = [(0, ACCENT), (11_520, BEAT), (23_040, BEAT)];

#[test]
fn m2_ac_11_an_edit_during_the_count_in_plays_from_the_first_pass() {
    let pattern = pattern_of(TimeSignature::ThreeFour, &[0]);
    let edited = pattern_of(TimeSignature::ThreeFour, &[0, 960]);

    // At 250 BPM a beat is 11 520 frames: the passes start at 34 560 and 69 120. An edit at
    // the frame a pass starts still makes that pass.
    for (at, hits) in [
        (0, &[34_560, 46_080, 69_120, 80_640][..]),
        (100, &[34_560, 46_080, 69_120, 80_640]),
        (34_559, &[34_560, 46_080, 69_120, 80_640]),
        (34_560, &[34_560, 46_080, 69_120, 80_640]),
        (34_561, &[34_560, 69_120, 80_640]),
    ] {
        let mut expected = COUNT_IN.to_vec();
        expected.extend(hits.iter().map(|&frame| (frame, PAD)));
        assert_eq!(
            sounds_of(&[count_in(&pattern, 2_500, 0), queue(&edited, at)], 81_000),
            expected,
            "edited at {at}"
        );
    }
}

#[test]
fn m2_ac_14_the_last_pattern_chosen_during_the_count_in_plays_once_it_ends() {
    let first = pattern_of(TimeSignature::ThreeFour, &[0]);
    let second = pattern_of(TimeSignature::FourFour, &[0, 960]);
    let third = pattern_of(TimeSignature::SevenEight, &[480]);
    let events = [
        count_in(&first, 2_500, 0),
        queue(&second, 100),
        queue(&third, 20_000),
    ];

    let render = render_offline(settings(81_000), &one_frame_pads(), &events).expect("rates match");

    // At 250 BPM an eighth is 5760 frames: passes of 7/8 start at 34 560 and 74 880.
    let mut expected = COUNT_IN.to_vec();
    expected.extend([(40_320, PAD), (80_640, PAD)]);
    assert_eq!(sounds(&render.audio), expected);
    // The second was replaced before it played, so only the first comes back.
    assert_eq!(render.released_patterns, 1);
}

#[test]
fn issue_83_stopping_the_count_in_hands_back_a_queued_pattern_that_never_plays() {
    let first = pattern_of(TimeSignature::ThreeFour, &[0]);
    let second = pattern_of(TimeSignature::ThreeFour, &[0, 960]);
    let events = [
        count_in(&first, 2_500, 0),
        queue(&second, 100),
        PadEvent::StopPlayback {
            at: OutputFrame(5_000),
        },
        count_in(&first, 2_500, 10_000),
    ];

    let render = render_offline(settings(90_000), &one_frame_pads(), &events).expect("rates match");

    assert_eq!(
        sounds(&render.audio),
        [
            (0, ACCENT),
            (10_000, ACCENT),
            (21_520, BEAT),
            (33_040, BEAT),
            (44_560, PAD),
            (79_120, PAD)
        ]
    );
    assert_eq!(render.released_patterns, 1);
}

/// 64 Voices sound through the first click, and more presses steal some of them while it
/// sounds: the output is that of the Voices alone plus that of the clicks alone.
#[test]
fn issue_83_clicks_are_not_voices() {
    let mut pads = Pads::new();
    pads[a1()].chop = Some(StereoBuffer::new(
        SAMPLE_RATE,
        vec![[1.0 / 128.0; 2]; 20_000],
    ));
    pads[a1()].settings.voice_mode = VoiceMode::Poly;
    let mut presses: Vec<PadEvent> = (0..64).map(|_| press(0)).collect();
    presses.extend((0..10).map(|index| press(100 + index)));
    let render = |pads: &Pads, on: bool| {
        let mut events = vec![set_metronome(on, 0)];
        events.extend(presses.clone());
        render_pattern_offline(
            settings(15_000),
            pads,
            &empty_pattern(1, TimeSignature::FourFour),
            tempo(2_500),
            &events,
        )
        .expect("rates match")
        .audio
    };

    let (both, voices, clicks) = (
        render(&pads, true),
        render(&pads, false),
        render(&Pads::new(), true),
    );

    assert_eq!(voices.frames()[50], [0.5; 2], "64 Voices");
    assert_eq!(sounds(&clicks), [(0, ACCENT), (11_520, BEAT)]);
    for (frame, both) in both.frames().iter().enumerate() {
        let sum = voices.frames()[frame][0] + clicks.frames()[frame][0];
        assert!((both[0] - sum).abs() < 1e-5, "frame {frame}: {both:?}");
    }
}

#[test]
fn issue_83_the_metronome_and_the_count_in_render_the_same_audio_at_any_buffer_size() {
    let pattern = pattern_of(TimeSignature::SevenEight, &[0, 7, 480, 3_359]);
    let slower = PadEvent::SetTempo {
        tempo: tempo(1_201),
        at: OutputFrame(50_001),
    };
    // At 250 BPM the Count-in ends at frame 40 320, a multiple of 128.
    let events = [
        count_in(&empty_pattern(1, TimeSignature::SevenEight), 2_500, 0),
        queue(&pattern, 1_000),
        press(5_760),
        set_metronome(true, 40_320),
        slower,
        set_metronome(false, 150_000),
    ];
    let render = |buffer_size| {
        let settings = RenderSettings {
            buffer_size: FrameCount(buffer_size),
            ..settings(200_000)
        };
        render_offline(settings, &one_frame_pads(), &events)
            .expect("rates match")
            .audio
    };

    let expected = render(128);

    assert_eq!(expected.frames()[40_320], [PAD + ACCENT; 2]);
    for buffer_size in [1, 7, 64, 441, 4_096, 200_000] {
        assert!(
            render(buffer_size) == expected,
            "buffers of {buffer_size} frames sound different from buffers of 128"
        );
    }
}
