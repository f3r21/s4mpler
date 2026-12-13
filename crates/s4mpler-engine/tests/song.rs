//! Seam 1 of ADR-0010: offline render of the Song (#84), and what the engine reports about it
//! (#106). Expected frames come from the formula of the M2 spec (#78) in whole numbers, or are
//! worked out by hand.

mod support;

use std::time::Duration;

use s4mpler_engine::{
    Bank, Bars, Engine, FrameCount, Hit, Metronome, OutputFrame, PadEvent, PadId, PadSettings,
    Pads, Pattern, ProjectTempo, RenderSettings, Repeats, SampleRate, Song, SongEntry,
    SongProgress, StereoBuffer, Swing, SwingAmount, SwingResolution, Tick, TickCount,
    TimeSignature, TriggerMode, Velocity, VoiceMode, render_offline, render_pattern_offline,
};
use support::{LEVELS, assert_frame_of_tenth_ticks, level_changes, starts_in};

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

/// Pads whose Pads A1 to A3 hold a Chop of a single frame at their level of [`LEVELS`],
/// so that a frame tells which of them starts at it.
fn leveled_pads(sample_rate: SampleRate) -> Pads {
    let mut pads = Pads::new();
    for (number, level) in (1..).zip(LEVELS) {
        pads[pad(number)].chop = Some(StereoBuffer::new(sample_rate, vec![[level; 2]]));
    }
    pads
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
    for (number, level) in [(1, GATE), (2, LOOPING), (3, ONE_SHOT)] {
        let mut pads = sustained_pads();
        pads[pad(number)].settings.release = Duration::from_millis(10);
        let song = song(&[(
            &pattern(1, TimeSignature::FourFour, vec![hit(number, 1_920, 7_680)]),
            1,
        )]);

        let output = render_offline(settings(100_000), &pads, &[play(&song, 0, 2_500, 0)])
            .expect("rates match")
            .audio;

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

/// `song`, the playing one with edited Patterns, is queued at `at`.
fn queue(song: &Song, at: u64) -> PadEvent {
    PadEvent::QueueSong {
        song: song.clone(),
        at: OutputFrame(at),
    }
}

#[test]
fn m2_ac_11_an_edited_pattern_plays_from_the_next_pass_of_the_song() {
    let [first, second] = [1, 2].map(|number| pattern_of(1, TimeSignature::FourFour, number, &[0]));
    // At 250 BPM and 48 kHz a tick is 12 frames: a bar of 4/4 is 46 080 frames and one of 3/4
    // 34 560. The edited Patterns are Pad A3's and the first one is shorter.
    let first_edited = pattern_of(1, TimeSignature::ThreeFour, 3, &[0]);
    let second_edited = pattern_of(1, TimeSignature::FourFour, 3, &[0, 960]);
    let playing = song(&[(&first, 2), (&second, 2)]);
    let edited = song(&[(&first_edited, 2), (&second_edited, 2)]);

    for (edited_at, expected) in [
        // In the first pass, or at the frame the second one starts.
        (
            &[100, 46_079, 46_080][..],
            &[
                (0, 1),
                (46_080, 3),
                (80_640, 3),
                (92_160, 3),
                (126_720, 3),
                (138_240, 3),
            ][..],
        ),
        // In the last pass of the first entry, or at the frame the second entry starts: its
        // first pass is the next one.
        (
            &[46_081, 92_159, 92_160],
            &[
                (0, 1),
                (46_080, 1),
                (92_160, 3),
                (103_680, 3),
                (138_240, 3),
                (149_760, 3),
            ],
        ),
        (
            &[92_161],
            &[(0, 1), (46_080, 1), (92_160, 2), (138_240, 3), (149_760, 3)],
        ),
        // In the last pass of the Song, or after its end, there is no next one.
        (
            &[138_241, 200_000],
            &[(0, 1), (46_080, 1), (92_160, 2), (138_240, 2)],
        ),
    ] {
        for &at in edited_at {
            assert_eq!(
                starts(&[play(&playing, 0, 2_500, 0), queue(&edited, at)], 500_000),
                expected,
                "edited at {at}"
            );
        }
    }
}

#[test]
fn m2_ac_11_the_last_of_several_edits_in_one_pass_plays_and_each_song_comes_back() {
    let [first, second, third] =
        [1, 2, 3].map(|number| pattern_of(1, TimeSignature::FourFour, number, &[0]));
    let events = [
        play(&song(&[(&first, 3)]), 0, 2_500, 0),
        queue(&song(&[(&second, 3)]), 100),
        queue(&song(&[(&third, 3)]), 100),
        queue(&song(&[(&second, 3)]), 200),
        queue(&song(&[(&third, 3)]), 50_000),
    ];

    let render = render_offline(settings(300_000), &leveled_pads(SAMPLE_RATE), &events)
        .expect("rates match");

    // At 250 BPM a pass is 46 080 frames.
    assert_eq!(starts_in(&render.audio), [(0, 1), (46_080, 2), (92_160, 3)]);
    // Those replaced before they played are not counted.
    assert_eq!(render.released_songs, 2, "the first and the second");
}

/// Changes to the list of Song Entries apply the next time the Song starts.
#[test]
fn issue_84_a_queued_song_changes_neither_the_number_of_entries_nor_their_repeats() {
    let [first, second, third] =
        [1, 2, 3].map(|number| pattern_of(1, TimeSignature::FourFour, number, &[0]));
    let playing = song(&[(&first, 2), (&second, 1)]);
    let unchanged = [(0, 1), (46_080, 1), (92_160, 2)];

    for (queued, expected) in [
        // Other repeats: the Song plays its own, with the edited Patterns.
        (
            song(&[(&third, 1), (&second, 9)]),
            [(0, 1), (46_080, 3), (92_160, 2)],
        ),
        // An entry more or less: nothing changes.
        (song(&[(&third, 2), (&third, 1), (&third, 1)]), unchanged),
        (song(&[(&third, 2)]), unchanged),
        (song(&[]), unchanged),
    ] {
        assert_eq!(
            starts(&[play(&playing, 0, 2_500, 0), queue(&queued, 100)], 500_000),
            expected,
            "{queued:?}"
        );
    }

    // A Song that can't be queued leaves an edit queued before in place.
    let events = [
        play(&playing, 0, 2_500, 0),
        queue(&song(&[(&third, 2), (&second, 1)]), 100),
        queue(&song(&[(&second, 1)]), 200),
    ];
    assert_eq!(starts(&events, 500_000), [(0, 1), (46_080, 3), (92_160, 2)]);
}

#[test]
fn issue_84_stopping_hands_back_a_queued_song_that_never_plays() {
    let [first, edited] = [1, 2].map(|number| pattern_of(1, TimeSignature::FourFour, number, &[0]));
    let (playing, edited) = (song(&[(&first, 2)]), song(&[(&edited, 2)]));
    // Stopped or started again before the next pass, it doesn't play the edit; nor does it play
    // one queued while no Song plays.
    for (end, expected) in [
        (stop(40_000), &[(0, 1), (200_000, 1), (246_080, 1)][..]),
        (
            play(&playing, 0, 2_500, 40_000),
            &[(0, 1), (40_000, 1), (86_080, 1), (200_000, 1), (246_080, 1)],
        ),
    ] {
        let events = [
            play(&playing, 0, 2_500, 0),
            queue(&edited, 100),
            end,
            queue(&edited, 150_000),
            play(&playing, 0, 2_500, 200_000),
        ];

        let render = |length| {
            render_offline(settings(length), &leveled_pads(SAMPLE_RATE), &events)
                .expect("rates match")
        };

        assert_eq!(starts_in(&render(400_000).audio), expected);
        for length in [40_001, 400_000] {
            assert_eq!(render(length).released_songs, 1, "in {length} frames");
        }
    }
}

#[test]
fn issue_84_an_edit_of_the_song_leaves_a_pattern_that_plays_in_a_loop_unchanged() {
    let [looping, edited] =
        [1, 2].map(|number| pattern_of(1, TimeSignature::FourFour, number, &[0]));
    let events = [
        play(&song(&[(&looping, 1)]), 0, 2_500, 0),
        PadEvent::CountIn {
            pattern: looping,
            tempo: tempo(2_500),
            at: OutputFrame(0),
        },
        queue(&song(&[(&edited, 1)]), 50_000),
    ];

    // The Count-in clicks from frame 0 to 36 000: what follows is the Pattern alone.
    let output = render_offline(settings(150_000), &leveled_pads(SAMPLE_RATE), &events)
        .expect("rates match")
        .audio;

    for frame in [46_080, 92_160, 138_240] {
        assert_eq!(output.frames()[frame], [LEVELS[0]; 2], "frame {frame}");
    }
}

#[test]
fn issue_84_new_playback_and_a_stop_release_voices_that_play_out_after_the_songs_end() {
    // The One-shot Pad starts at frame 23 040 with a Chop of 60 000 frames, and the Song ends
    // at 46 080: it would sound until 83 040.
    let empty = pattern_of(1, TimeSignature::FourFour, 1, &[]);
    for next in [
        stop(60_000),
        play(&song(&[(&empty, 1)]), 0, 2_500, 60_000),
        PadEvent::CountIn {
            pattern: empty,
            tempo: tempo(2_500),
            at: OutputFrame(60_000),
        },
    ] {
        let events = [
            PadEvent::SetMetronome {
                metronome: Metronome {
                    on: false,
                    volume: f32::NEG_INFINITY,
                },
                at: OutputFrame(0),
            },
            play(&sustained_song(), 0, 2_500, 0),
            next,
        ];

        let levels = levels(&sustained_pads(), &events, 100_000);

        assert_eq!(
            levels[levels.len() - 2..],
            [(46_080, ONE_SHOT), (60_000, 0.0)]
        );
    }
}

/// Drives [`Engine`] directly, which the maintainer approved under ADR-0010 for this test:
/// the offline render has no event that changes Pad Settings.
#[test]
fn issue_84_a_one_shot_pad_turned_gate_after_the_songs_end_releases_the_voice_at_once() {
    let a3 = pad(3);
    let pads = sustained_pads();
    let mut engine = Engine::new(SAMPLE_RATE, pads.clone()).expect("rates match");
    let mut out = vec![[0.0; 2]; 60_000];

    assert_eq!(engine.play_song(sustained_song(), 0, tempo(2_500)), None);
    engine.process(&mut out);
    assert_eq!(out[59_999], [ONE_SHOT; 2], "it plays out");
    engine.set_pad_settings(
        a3,
        PadSettings {
            trigger_mode: TriggerMode::Gate,
            ..pads[a3].settings
        },
    );
    engine.process(&mut out);

    assert_eq!(out[0], [0.0; 2]);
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
    let playing = song(&[(&first, 2), (&second, 1)]);
    let straight = pattern_of(1, TimeSignature::SevenEight, 1, &[0, 240, 3_000]);
    let first_edited = song(&[(&straight, 2), (&second, 1)]);
    let longer = pattern_of(1, TimeSignature::FourFour, 2, &[0, 3_600]);
    let second_edited = song(&[(&straight, 2), (&longer, 1)]);
    let events = [
        PadEvent::SetMetronome {
            metronome: Metronome {
                on: true,
                volume: 0.0,
            },
            at: OutputFrame(0),
        },
        play(&playing, 0, 2_500, 0),
        press(1, 80_640),
        PadEvent::SetTempo {
            tempo: tempo(937),
            at: OutputFrame(90_001),
        },
        // In the first pass, and at the frame the first entry ends.
        queue(&first_edited, 100),
        queue(&second_edited, 80_640),
        release(1, 170_001),
        play(&playing, 1, 1_201, 250_001),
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

/// An engine that plays `song` from its first entry at 250 BPM, where a tick is 12 frames.
///
/// The tests of #106 drive [`Engine`] directly, which the maintainer approved under ADR-0010
/// for that ticket: the offline render returns only audio, not what the engine reports.
fn engine_playing(song: &Song) -> Engine {
    let mut engine = Engine::new(SAMPLE_RATE, sustained_pads()).expect("rates match");
    assert_eq!(engine.play_song(song.clone(), 0, tempo(2_500)), None);
    engine
}

/// What `engine` reports about the Song after one buffer of `frames` frames.
fn progress_after(engine: &mut Engine, frames: usize) -> Option<SongProgress> {
    engine.process(&mut vec![[0.0; 2]; frames]);
    engine.song_progress()
}

/// The report while the `repeat`th pass of the Song Entry at index `entry` plays.
fn playing(entry: usize, repeat: u8) -> Option<SongProgress> {
    Some(SongProgress::Playing { entry, repeat })
}

#[test]
fn issue_106_the_engine_reports_each_entry_and_each_repeat_of_it_from_the_chosen_entry_on() {
    let four_four = pattern_of(1, TimeSignature::FourFour, 1, &[0]);
    let seven_eight = pattern_of(1, TimeSignature::SevenEight, 2, &[0]);
    // The same Pattern in two entries in a row: each of them is reported.
    let song = song(&[(&four_four, 2), (&seven_eight, 1), (&seven_eight, 3)]);
    let all = [
        playing(0, 1),
        playing(0, 2),
        playing(1, 1),
        playing(2, 1),
        playing(2, 2),
        playing(2, 3),
        Some(SongProgress::Ended),
    ];

    for (from, expected) in [(0, &all[..]), (1, &all[2..]), (2, &all[3..])] {
        let mut engine = Engine::new(SAMPLE_RATE, sustained_pads()).expect("rates match");
        assert_eq!(engine.song_progress(), None, "nothing played yet");
        assert_eq!(engine.play_song(song.clone(), from, tempo(2_500)), None);

        let mut reports = vec![engine.song_progress()];
        for _ in 0..2_500 {
            reports.push(progress_after(&mut engine, 128));
        }
        reports.dedup();

        assert_eq!(reports, expected, "from the entry at index {from}");
    }
}

/// Two passes of a bar of 4/4, then one of 3/4: they start at frames 0, 46 080 and 92 160, and
/// the Song ends at 126 720.
fn two_entries() -> Song {
    let first = pattern_of(1, TimeSignature::FourFour, 1, &[0, 960]);
    let second = pattern_of(1, TimeSignature::ThreeFour, 2, &[0]);
    song(&[(&first, 2), (&second, 1)])
}

#[test]
fn issue_106_the_report_changes_with_the_buffer_that_renders_the_frame_of_the_change() {
    for (change, before, after) in [
        (46_080, playing(0, 1), playing(0, 2)),
        (92_160, playing(0, 2), playing(1, 1)),
        (126_720, playing(1, 1), Some(SongProgress::Ended)),
    ] {
        // Where the frame of the change is in a buffer of 128 frames: at its start, in the
        // middle, the last one, and the first one after it.
        for (offset, in_the_buffer) in [(0, after), (64, after), (127, after), (128, before)] {
            let mut engine = engine_playing(&two_entries());

            let reports = [change - offset, 128, 128].map(|n| progress_after(&mut engine, n));

            assert_eq!(
                reports,
                [before, in_the_buffer, after],
                "frame {change} at {offset} in the buffer"
            );
        }
    }
}

#[test]
fn issue_106_the_song_is_reported_ended_while_one_shot_voices_play_out_and_after() {
    // The Song ends at frame 46 080, and the One-shot Pad sounds until 83 040.
    let mut engine = engine_playing(&sustained_song());
    let mut out = vec![[0.0; 2]; 60_000];

    engine.process(&mut out);
    assert_eq!(out[59_999], [ONE_SHOT; 2], "it plays out");
    assert_eq!(engine.song_progress(), Some(SongProgress::Ended));

    engine.process(&mut out);
    assert_eq!(out[59_999], [0.0; 2], "it is over");
    assert_eq!(engine.song_progress(), Some(SongProgress::Ended));
}

#[test]
fn issue_106_a_stopped_or_replaced_song_is_told_apart_from_one_that_ended_by_itself() {
    let ended = Some(SongProgress::Ended);
    let looping = || pattern_of(4, TimeSignature::FourFour, 1, &[0]);
    let long = || song(&[(&looping(), 1), (&looping(), 2)]);
    let play_song = |engine: &mut Engine, song, from| {
        drop(engine.play_song(song, from, tempo(2_500)));
    };
    // What the user does, and what the engine reports from then on: when the Song still
    // plays, and when it ended by itself before.
    type Action<'a> = &'a dyn Fn(&mut Engine);
    let actions: [(&str, Action, _, _); 6] = [
        ("stop", &|engine| engine.stop_playback(), None, ended),
        (
            "play a Pattern",
            &|engine| drop(engine.play_pattern(looping(), tempo(2_500))),
            None,
            None,
        ),
        (
            "count in",
            &|engine| drop(engine.count_in_pattern(looping(), tempo(2_500))),
            None,
            None,
        ),
        (
            "play an empty Song",
            &|engine| play_song(engine, song(&[]), 0),
            None,
            None,
        ),
        (
            "play from an entry that does not exist",
            &|engine| play_song(engine, two_entries(), 2),
            None,
            None,
        ),
        (
            "play a Song again",
            &|engine| play_song(engine, long(), 1),
            playing(1, 1),
            playing(1, 1),
        ),
    ];

    for (name, action, after_playing, after_the_end) in actions {
        for (frames, before, expected) in [
            (50_000, playing(0, 2), after_playing),
            (130_000, ended, after_the_end),
        ] {
            let mut engine = engine_playing(&two_entries());
            assert_eq!(progress_after(&mut engine, frames), before);

            action(&mut engine);

            // At once, after the next buffer and after the Count-in, which is 46 080 frames.
            assert_eq!(engine.song_progress(), expected, "{name} at {frames}");
            for frames in [128, 50_000] {
                let reported = progress_after(&mut engine, frames);
                assert_eq!(reported, expected, "{name}, {frames} frames later");
            }
        }
    }
}

#[test]
fn issue_106_an_edit_queued_or_taken_up_leaves_the_entry_and_the_repeat_reported() {
    let edited = pattern_of(1, TimeSignature::ThreeFour, 3, &[0]);
    let mut engine = engine_playing(&two_entries());
    assert_eq!(progress_after(&mut engine, 50_000), playing(0, 2));

    // The Song keeps its own repeats, whatever the ones queued.
    let queued = song(&[(&edited, 1), (&edited, 9)]);
    assert_eq!(engine.queue_song(queued), None);
    assert_eq!(engine.song_progress(), playing(0, 2), "queued");
    assert_eq!(progress_after(&mut engine, 42_000), playing(0, 2));

    // The edit plays from the second entry, at frame 92 160 and for 34 560 frames.
    assert_eq!(
        progress_after(&mut engine, 1_000),
        playing(1, 1),
        "taken up"
    );
    assert!(engine.released_song().is_some());
    assert_eq!(engine.song_progress(), playing(1, 1), "handed back");
    assert_eq!(progress_after(&mut engine, 33_000), playing(1, 1));
    assert_eq!(
        progress_after(&mut engine, 1_000),
        Some(SongProgress::Ended)
    );
}
