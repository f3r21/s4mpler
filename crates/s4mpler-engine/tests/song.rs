//! Seam 1 of ADR-0010: offline render of the Song (#84). Expected frames come from the
//! formula of the M2 spec (#78) in whole numbers, or are worked out by hand.

mod support;

use std::time::Duration;

use s4mpler_engine::{
    Bank, Bars, FrameCount, Hit, Metronome, OutputFrame, PadEvent, PadId, Pads, Pattern,
    ProjectTempo, RenderSettings, Repeats, SampleRate, Song, SongEntry, StereoBuffer, Swing,
    SwingAmount, SwingResolution, Tick, TickCount, TimeSignature, TriggerMode, Velocity, VoiceMode,
    render_offline, render_pattern_offline,
};
use support::assert_frame_of_tenth_ticks;

const SAMPLE_RATE: SampleRate = SampleRate::from_hz(48_000);

fn settings(length: usize) -> RenderSettings {
    RenderSettings {
        sample_rate: SAMPLE_RATE,
        buffer_size: FrameCount(128),
        length: FrameCount(length),
    }
}

/// Pad `number` of Bank A.
fn pad(number: u8) -> PadId {
    PadId::new(Bank::A, number).expect("Pad numbers run from 1 to 16")
}

/// The tempo of `tenths` tenths of a BPM.
fn tempo(tenths: u16) -> ProjectTempo {
    ProjectTempo::from_tenths(tenths).expect("tempos run from 40 to 250 BPM")
}

/// A Hit of Pad `number` from `tick`, `length` ticks long, at full velocity.
fn hit(number: u8, tick: u32, length: u32) -> Hit {
    Hit {
        tick: Tick(tick),
        pad: pad(number),
        velocity: Velocity::MAX,
        length: TickCount(length),
    }
}

/// A Pattern of `count` bars of `time_signature` with `hits`.
fn pattern(count: u8, time_signature: TimeSignature, hits: Vec<Hit>) -> Pattern {
    let bars = Bars::new(count).expect("a Pattern has 1 to 4 bars");
    Pattern::new(bars, time_signature, hits).expect("the Hits fit")
}

/// [`pattern`] with a Hit of Pad `number`, a 1/16 long, at each of `ticks`.
fn pattern_of(count: u8, time_signature: TimeSignature, number: u8, ticks: &[u32]) -> Pattern {
    let hits = ticks.iter().map(|&tick| hit(number, tick, 240));
    pattern(count, time_signature, hits.collect())
}

/// A Song that plays each Pattern as many times as it says.
fn song(entries: &[(&Pattern, u8)]) -> Song {
    Song {
        entries: entries
            .iter()
            .map(|&(pattern, repeats)| SongEntry {
                pattern: pattern.clone(),
                repeats: Repeats::new(repeats).expect("an entry repeats 1 to 99 times"),
            })
            .collect(),
    }
}

/// `song` plays from the entry at index `from`, at `tenths` tenths of a BPM, from `at` on.
fn play(song: &Song, from: usize, tenths: u16, at: u64) -> PadEvent {
    PadEvent::PlaySong {
        song: song.clone(),
        from,
        tempo: tempo(tenths),
        at: OutputFrame(at),
    }
}

/// The level of the one-frame Chop of each Pad of [`leveled_pads`], A1 to A3.
const LEVELS: [f32; 3] = [1.0, 0.5, 0.25];

/// Pads whose Pads A1 to A3 hold a Chop of a single frame at their level of [`LEVELS`],
/// so that a frame tells which of them starts at it.
fn leveled_pads(sample_rate: SampleRate) -> Pads {
    let mut pads = Pads::new();
    for (number, level) in (1..).zip(LEVELS) {
        pads[pad(number)].chop = Some(StereoBuffer::new(sample_rate, vec![[level; 2]]));
    }
    pads
}

/// The frames of `output` that sound, each with the Pad of [`leveled_pads`] that starts
/// there.
fn starts_in(output: &StereoBuffer) -> Vec<(u64, u8)> {
    (0..)
        .zip(output.frames())
        .filter(|(_, frame)| **frame != [0.0, 0.0])
        .map(|(frame, &[level, _])| {
            let number = (1..).zip(LEVELS).find(|&(_, pad)| pad == level);
            (frame, number.expect("one Pad starts at a time").0)
        })
        .collect()
}

/// [`starts_in`] `length` frames of [`leveled_pads`] with `events`.
fn starts(events: &[PadEvent], length: usize) -> Vec<(u64, u8)> {
    let output = render_offline(settings(length), &leveled_pads(SAMPLE_RATE), events)
        .expect("rates match")
        .audio;
    starts_in(&output)
}

#[test]
fn m2_ac_17_the_song_plays_each_entry_its_repeats_in_order_then_stops() {
    let four_four = pattern_of(1, TimeSignature::FourFour, 1, &[0, 3_839]);
    let seven_eight = pattern_of(1, TimeSignature::SevenEight, 2, &[0]);
    let six_eight = pattern_of(2, TimeSignature::SixEight, 3, &[0, 5_759]);
    // The first Pattern comes back at the end.
    let song = song(&[
        (&four_four, 2),
        (&seven_eight, 1),
        (&six_eight, 3),
        (&four_four, 1),
    ]);

    // The passes start at ticks 0, 3840, 7680, 11 040, 16 800, 22 560 and 28 320, and the
    // Song ends at 32 160. At 250 BPM and 48 kHz a tick is 12 frames.
    let expected = [
        (0, 1),
        (3_839, 1),
        (3_840, 1),
        (7_679, 1),
        (7_680, 2),
        (11_040, 3),
        (16_799, 3),
        (16_800, 3),
        (22_559, 3),
        (22_560, 3),
        (28_319, 3),
        (28_320, 1),
        (32_159, 1),
    ];
    assert_eq!(
        starts(&[play(&song, 0, 2_500, 0)], 1_000_000),
        expected.map(|(tick, number)| (tick * 12, number))
    );
}

#[test]
fn m2_ac_18_the_song_starts_from_the_chosen_entry() {
    let first = pattern_of(1, TimeSignature::FourFour, 1, &[0]);
    let second = pattern_of(1, TimeSignature::SevenEight, 2, &[0]);
    let third = pattern_of(1, TimeSignature::ThreeFour, 3, &[0, 2_879]);
    let song = song(&[(&first, 3), (&second, 2), (&third, 1)]);

    // At 250 BPM and 48 kHz a tick is 12 frames and the bars are 46 080, 40 320 and 34 560.
    for (from, expected) in [
        (
            0,
            &[
                (0, 1),
                (46_080, 1),
                (92_160, 1),
                (138_240, 2),
                (178_560, 2),
                (218_880, 3),
                (253_428, 3),
            ][..],
        ),
        (1, &[(0, 2), (40_320, 2), (80_640, 3), (115_188, 3)]),
        (2, &[(0, 3), (34_548, 3)]),
        // There is no fourth entry.
        (3, &[]),
    ] {
        assert_eq!(
            starts(&[play(&song, from, 2_500, 0)], 500_000),
            expected,
            "from the entry at index {from}"
        );
    }
}

#[test]
fn issue_84_an_empty_song_plays_nothing_in_place_of_what_played() {
    let playing = pattern_of(1, TimeSignature::FourFour, 1, &[0, 960]);

    // At 250 BPM a quarter is 11 520 frames.
    let output = render_pattern_offline(
        settings(200_000),
        &leveled_pads(SAMPLE_RATE),
        &playing,
        tempo(2_500),
        &[play(&song(&[]), 0, 2_500, 5_000)],
    )
    .expect("rates match")
    .audio;

    assert_eq!(starts_in(&output), [(0, 1)]);
}

#[test]
fn issue_84_repeats_outside_1_to_99_are_refused() {
    assert!(Repeats::new(0).is_none() && Repeats::new(100).is_none());
}

/// 130 passes of every Time Signature and length, with and without Swing. A pass is at the
/// sum of the bars before it in ticks, so an error of a thousandth of a frame per pass would
/// move the last Hits.
#[test]
fn m2_ac_17_no_error_builds_up_over_a_long_song_of_mixed_patterns() {
    let swing = |percent, resolution| Swing {
        amount: SwingAmount::new(percent).expect("Swing goes from 50% to 75%"),
        resolution,
    };
    // Bars, Time Signature, the pass in ticks, Swing, repeats, and the Hits: where each is
    // stored, in ticks, and where it plays, in tenths of a tick. (2 × swing − 1) × the Step is
    // 57.6 ticks at 62% and 1/16, and 240 at 75% and 1/8.
    type Entry = (u8, TimeSignature, u64, Option<Swing>, u8, [(u32, u64); 3]);
    let entries: [Entry; 5] = [
        (
            1,
            TimeSignature::FourFour,
            3_840,
            None,
            33,
            [(0, 0), (1_921, 19_210), (3_839, 38_390)],
        ),
        (
            1,
            TimeSignature::SevenEight,
            3_360,
            Some(swing(62, SwingResolution::Sixteenth)),
            29,
            [(0, 0), (240, 2_976), (3_120, 31_776)],
        ),
        (
            3,
            TimeSignature::SixEight,
            8_640,
            None,
            17,
            [(1, 10), (4_000, 40_000), (8_639, 86_390)],
        ),
        (
            1,
            TimeSignature::FiveFour,
            4_800,
            Some(swing(75, SwingResolution::Eighth)),
            20,
            [(0, 0), (480, 7_200), (4_320, 45_600)],
        ),
        (
            1,
            TimeSignature::ThreeFour,
            2_880,
            None,
            31,
            [(0, 0), (7, 70), (2_879, 28_790)],
        ),
    ];
    let patterns = entries.map(|(count, time_signature, _, swing, _, hits)| {
        let pattern = pattern_of(count, time_signature, 1, &hits.map(|(tick, _)| tick));
        swing.map_or(pattern.clone(), |swing| pattern.with_swing(swing))
    });
    let song = {
        let repeats = entries.map(|(_, _, _, _, repeats, _)| repeats);
        let entries: Vec<(&Pattern, u8)> = patterns.iter().zip(repeats).collect();
        song(&entries)
    };
    let mut expected = Vec::new();
    let mut pass_start = 0;
    for (_, _, pass, _, repeats, hits) in entries {
        for _ in 0..repeats {
            expected.extend(hits.map(|(_, tenth_ticks)| 10 * pass_start + tenth_ticks));
            pass_start += pass;
        }
    }

    for (sample_rate, tenths) in [
        (SampleRate::from_hz(44_100), 2_499),
        (SAMPLE_RATE, 2_499),
        (SAMPLE_RATE, 1_777),
    ] {
        // A second more than the whole Song.
        let length = pass_start * 600 * u64::from(sample_rate.hz()) / (960 * u64::from(tenths))
            + u64::from(sample_rate.hz());
        let settings = RenderSettings {
            sample_rate,
            ..settings(length as usize)
        };

        let output = render_offline(
            settings,
            &leveled_pads(sample_rate),
            &[play(&song, 0, tenths, 0)],
        )
        .expect("rates match")
        .audio;

        let starts = starts_in(&output);
        assert_eq!(starts.len(), expected.len(), "{tenths} tenths of a BPM");
        for ((frame, _), &tenth_ticks) in starts.into_iter().zip(&expected) {
            assert_frame_of_tenth_ticks(frame, tenth_ticks, tenths, sample_rate);
        }
    }
}

/// The level of each Pad of [`sustained_pads`], A1 to A3, and of a key: sums of them tell
/// which sound.
const GATE: f32 = 1.0;
const LOOPING: f32 = 0.5;
const ONE_SHOT: f32 = 0.25;

/// Pads that go on sounding: A1 is a Gate Pad and A2 a looping One-shot Pad, with a Chop of
/// 200 000 frames each, and A3 a One-shot Pad with one of 60 000.
fn sustained_pads() -> Pads {
    let mut pads = Pads::new();
    for (number, level, length) in [
        (1, GATE, 200_000),
        (2, LOOPING, 200_000),
        (3, ONE_SHOT, 60_000),
    ] {
        pads[pad(number)].chop = Some(StereoBuffer::new(SAMPLE_RATE, vec![[level; 2]; length]));
        pads[pad(number)].settings.voice_mode = VoiceMode::Poly;
    }
    pads[pad(1)].settings.trigger_mode = TriggerMode::Gate;
    pads[pad(2)].settings.looping = true;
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

/// [`level_changes`] of `length` frames of `pads` with `events`.
fn levels(pads: &Pads, events: &[PadEvent], length: usize) -> Vec<(u64, f32)> {
    let output = render_offline(settings(length), pads, events)
        .expect("rates match")
        .audio;
    level_changes(&output)
}

fn press(number: u8, at: u64) -> PadEvent {
    PadEvent::Press {
        pad: pad(number),
        velocity: Velocity::MAX,
        at: OutputFrame(at),
    }
}

fn release(number: u8, at: u64) -> PadEvent {
    PadEvent::Release {
        pad: pad(number),
        at: OutputFrame(at),
    }
}

fn stop(at: u64) -> PadEvent {
    PadEvent::StopPlayback {
        at: OutputFrame(at),
    }
}

/// A Song of one bar of 4/4, which is 46 080 frames at 250 BPM, where a tick is 12 frames.
/// The Pads of [`sustained_pads`] start at ticks 0, 960 and 1920 (frames 0, 11 520 and
/// 23 040), and the Hit of the Gate Pad lasts for two bars.
fn sustained_song() -> Song {
    let hits = vec![hit(1, 0, 7_680), hit(2, 960, 240), hit(3, 1_920, 240)];
    song(&[(&pattern(1, TimeSignature::FourFour, hits), 1)])
}

#[test]
fn issue_84_at_the_songs_own_end_looping_and_gate_voices_enter_release_and_others_play_out() {
    let events = [play(&sustained_song(), 0, 2_500, 0)];

    // With the default release of 0, a Voice ends at the frame it enters release.
    assert_eq!(
        levels(&sustained_pads(), &events, 400_000),
        [
            (0, GATE),
            (11_520, GATE + LOOPING),
            (23_040, GATE + LOOPING + ONE_SHOT),
            (46_080, ONE_SHOT),
            (83_040, 0.0)
        ]
    );
}

#[test]
fn issue_84_at_the_songs_own_end_voices_fall_over_the_release_of_their_pad() {
    // 10 ms are 480 frames.
    for number in [1, 2, 3] {
        let mut pads = sustained_pads();
        pads[pad(number)].settings.release = Duration::from_millis(10);
        let song = song(&[(
            &pattern(1, TimeSignature::FourFour, vec![hit(number, 1_920, 7_680)]),
            1,
        )]);

        let output = render_offline(settings(100_000), &pads, &[play(&song, 0, 2_500, 0)])
            .expect("rates match")
            .audio;

        let level = LEVELS[usize::from(number) - 1];
        let [at_the_end, halfway, over] =
            [46_080, 46_320, 46_560].map(|frame| output.frames()[frame][0]);
        let expected = if number == 3 {
            [level; 3]
        } else {
            [level, level / 2.0, 0.0]
        };
        assert_eq!([at_the_end, halfway, over], expected, "Pad A{number}");
    }
}

#[test]
fn issue_84_the_songs_own_end_leaves_the_voices_of_keys_unchanged() {
    let empty = song(&[(&pattern_of(1, TimeSignature::FourFour, 1, &[]), 1)]);
    let events = [
        play(&empty, 0, 2_500, 0),
        press(1, 1_000),
        press(2, 2_000),
        release(1, 60_000),
    ];

    assert_eq!(
        levels(&sustained_pads(), &events, 100_000),
        [(1_000, GATE), (2_000, GATE + LOOPING), (60_000, LOOPING)]
    );
}

#[test]
fn m2_ac_24_stopping_the_song_releases_every_voice_started_by_a_hit() {
    let events = [
        play(&sustained_song(), 0, 2_500, 0),
        press(2, 30_000),
        stop(40_000),
    ];

    assert_eq!(
        levels(&sustained_pads(), &events, 200_000),
        [
            (0, GATE),
            (11_520, GATE + LOOPING),
            (23_040, GATE + LOOPING + ONE_SHOT),
            (30_000, GATE + LOOPING + ONE_SHOT + LOOPING),
            (40_000, LOOPING)
        ],
        "only the Voice of the key goes on"
    );
}

#[test]
fn issue_84_a_stopped_song_plays_no_more_entries_and_can_start_again() {
    let first = pattern_of(1, TimeSignature::FourFour, 1, &[0]);
    let second = pattern_of(1, TimeSignature::FourFour, 2, &[0]);
    let song = song(&[(&first, 1), (&second, 1)]);

    // At 250 BPM a pass is 46 080 frames: the Song is stopped at the frame the second entry
    // starts, then starts over, and once more in the middle of its second entry.
    let events = [
        play(&song, 0, 2_500, 0),
        stop(46_080),
        play(&song, 0, 2_500, 100_000),
        play(&song, 1, 2_500, 150_000),
    ];
    assert_eq!(
        starts(&events, 500_000),
        [(0, 1), (100_000, 1), (146_080, 2), (150_000, 2)]
    );
}

/// A Gate Pad's Hit can last past the end of its entry, as past the end of a pass.
#[test]
fn m2_ac_17_voices_go_on_from_one_entry_into_the_next() {
    let gate = pattern(1, TimeSignature::FourFour, vec![hit(1, 3_360, 960)]);
    let one_shot = pattern(1, TimeSignature::SevenEight, vec![hit(3, 1_920, 240)]);
    let empty = pattern_of(2, TimeSignature::SixEight, 1, &[]);
    let song = song(&[(&gate, 1), (&one_shot, 1), (&empty, 1)]);

    // The Gate Hit lasts from tick 3360 to 4320, 480 ticks into the second entry, whose Hit
    // is at tick 5760. At 250 BPM a tick is 12 frames.
    assert_eq!(
        levels(&sustained_pads(), &[play(&song, 0, 2_500, 0)], 400_000),
        [
            (40_320, GATE),
            (51_840, 0.0),
            (69_120, ONE_SHOT),
            (129_120, 0.0)
        ]
    );
}

#[test]
fn m2_ac_10_the_metronome_follows_the_time_signature_of_each_entry_and_stops_with_the_song() {
    let empty = |time_signature| pattern_of(1, time_signature, 1, &[]);
    let song = song(&[
        (&empty(TimeSignature::ThreeFour), 2),
        (&empty(TimeSignature::SixEight), 1),
    ]);
    let events = [
        PadEvent::SetMetronome {
            metronome: Metronome {
                on: true,
                volume: 0.0,
            },
            at: OutputFrame(0),
        },
        play(&song, 0, 2_500, 0),
    ];

    let output = render_offline(settings(300_000), &Pads::new(), &events)
        .expect("rates match")
        .audio;

    // A click starts at its peak: 0.5 on beat 1 and 0.25 on the others. It lasts 1440 frames.
    let clicks: Vec<(u64, f32)> = level_changes(&output)
        .into_iter()
        .filter(|(frame, _)| frame % 5_760 == 0)
        .collect();
    // At 250 BPM a quarter is 11 520 frames and an eighth 5760.
    assert_eq!(
        clicks,
        [
            (0, 0.5),
            (11_520, 0.25),
            (23_040, 0.25),
            (34_560, 0.5),
            (46_080, 0.25),
            (57_600, 0.25),
            (69_120, 0.5),
            (74_880, 0.25),
            (80_640, 0.25),
            (86_400, 0.25),
            (92_160, 0.25),
            (97_920, 0.25)
        ]
    );
    let last_click = 97_920 + 1_440;
    assert!(
        output.frames()[last_click..]
            .iter()
            .all(|&frame| frame == [0.0; 2]),
        "no click at the Song's end or after it"
    );
}

#[test]
fn m2_ac_15_a_new_tempo_moves_the_rest_of_the_song() {
    let first = pattern_of(1, TimeSignature::FourFour, 1, &[0]);
    let second = pattern(1, TimeSignature::ThreeFour, vec![hit(1, 0, 7_680)]);
    let song = song(&[(&first, 2), (&second, 1)]);
    let events = [
        play(&song, 0, 2_500, 0),
        PadEvent::SetTempo {
            tempo: tempo(1_250),
            at: OutputFrame(69_120),
        },
    ];

    // At 250 BPM a tick is 12 frames and at 125 it is 24. The tempo halves in the middle of
    // the second pass, whose other 1920 ticks last 46 080 frames; the last pass lasts 69 120.
    let mut pads = sustained_pads();
    pads[pad(1)].settings.voice_mode = VoiceMode::Mono;
    assert_eq!(
        starts(&events, 400_000),
        [(0, 1), (46_080, 1), (115_200, 1)]
    );
    assert_eq!(
        levels(&pads, &events, 400_000).last(),
        Some(&(184_320, 0.0)),
        "the Song's end releases the Gate Pad"
    );
}

#[test]
fn issue_84_the_song_replaces_the_pattern_that_plays_and_hands_back_a_queued_one() {
    let [looping, queued, entry] =
        [1, 2, 3].map(|number| pattern_of(1, TimeSignature::FourFour, number, &[0, 1_920]));
    let events = [
        PadEvent::QueuePattern {
            pattern: queued,
            at: OutputFrame(100),
        },
        play(&song(&[(&entry, 1)]), 0, 2_500, 10_000),
    ];

    let render = render_pattern_offline(
        settings(300_000),
        &leveled_pads(SAMPLE_RATE),
        &looping,
        tempo(2_500),
        &events,
    )
    .expect("rates match");

    // At 250 BPM half a bar is 23 040 frames.
    assert_eq!(starts_in(&render.audio), [(0, 1), (10_000, 3), (33_040, 3)]);
    assert_eq!(render.released_patterns, 1, "the queued one");
}

#[test]
fn m2_ac_17_a_pattern_chosen_while_the_song_plays_leaves_the_song_unchanged() {
    let [first, second, chosen] =
        [1, 2, 3].map(|number| pattern_of(1, TimeSignature::FourFour, number, &[0]));
    let events = [
        play(&song(&[(&first, 2), (&second, 1)]), 0, 2_500, 0),
        PadEvent::QueuePattern {
            pattern: chosen.clone(),
            at: OutputFrame(100),
        },
        play(&song(&[(&second, 1)]), 0, 2_500, 200_000),
    ];

    let render = render_pattern_offline(
        settings(300_000),
        &leveled_pads(SAMPLE_RATE),
        &chosen,
        tempo(2_500),
        &events,
    )
    .expect("rates match");

    // At 250 BPM a pass is 46 080 frames.
    assert_eq!(
        starts_in(&render.audio),
        [(0, 1), (46_080, 1), (92_160, 2), (200_000, 2)]
    );
    assert_eq!(render.released_patterns, 0, "it came back at once");
}

#[test]
fn issue_84_a_count_in_replaces_the_song_that_plays() {
    let entry = pattern_of(1, TimeSignature::FourFour, 1, &[0, 960, 1_920]);
    let next = pattern_of(1, TimeSignature::ThreeFour, 2, &[0]);
    let events = [
        play(&song(&[(&entry, 9)]), 0, 2_500, 0),
        // Silent, so that only Hits sound.
        PadEvent::SetMetronome {
            metronome: Metronome {
                on: false,
                volume: f32::NEG_INFINITY,
            },
            at: OutputFrame(0),
        },
        PadEvent::CountIn {
            pattern: next,
            tempo: tempo(2_500),
            at: OutputFrame(17_280),
        },
    ];

    // At 250 BPM a quarter is 11 520 frames and the bar of 3/4 is 34 560.
    assert_eq!(
        starts(&events, 90_000),
        [(0, 1), (11_520, 1), (51_840, 2), (86_400, 2)]
    );
}

#[test]
fn m2_ac_17_the_song_renders_the_same_audio_at_any_buffer_size() {
    let mut pads = sustained_pads();
    for number in 1..=3 {
        pads[pad(number)].settings.release = Duration::from_millis(20);
    }
    let first = pattern(
        1,
        TimeSignature::SevenEight,
        vec![hit(1, 0, 240), hit(3, 240, 240), hit(1, 3_359, 100)],
    )
    .with_swing(Swing {
        amount: SwingAmount::new(62).expect("Swing goes from 50% to 75%"),
        resolution: SwingResolution::Sixteenth,
    });
    let second = pattern(
        1,
        TimeSignature::ThreeFour,
        vec![hit(1, 0, 5_000), hit(2, 1_000, 240), hit(3, 2_000, 240)],
    );
    // At 250 BPM the first entry ends at 80 640, a multiple of 128.
    let song = song(&[(&first, 2), (&second, 1)]);
    let events = [
        PadEvent::SetMetronome {
            metronome: Metronome {
                on: true,
                volume: 0.0,
            },
            at: OutputFrame(0),
        },
        play(&song, 0, 2_500, 0),
        press(1, 80_640),
        PadEvent::SetTempo {
            tempo: tempo(937),
            at: OutputFrame(90_001),
        },
        release(1, 170_001),
        play(&song, 1, 1_201, 250_001),
        stop(300_001),
    ];
    let render = |buffer_size| {
        let settings = RenderSettings {
            buffer_size: FrameCount(buffer_size),
            ..settings(310_000)
        };
        render_offline(settings, &pads, &events)
            .expect("rates match")
            .audio
    };

    let expected = render(128);

    for buffer_size in [1, 7, 64, 441, 4_096, 310_000] {
        assert!(
            render(buffer_size) == expected,
            "buffers of {buffer_size} frames sound different from buffers of 128"
        );
    }
}
