//! Seam 1 of ADR-0010: the composite M2 scenarios of the verification ticket (#137), written
//! from the M2 spec (#78) and its notes alone. A 6/8 Pattern with Swing is chained with a 4/4
//! one in a Song, and a Count-in leads into Patterns that are edited, replaced, slowed down
//! and stopped. Every frame is compared with Voices placed by the spec's formula in whole
//! numbers, not only the frames at which something starts.

mod support;

use std::ops::Range;

use s4mpler_engine::{
    Bank, Bars, FrameCount, Hit, Metronome, OutputFrame, PadEvent, PadId, Pads, Pattern,
    ProjectTempo, RenderSettings, Repeats, SampleRate, Song, SongEntry, StereoBuffer, Swing,
    SwingAmount, SwingResolution, Tick, TickCount, TimeSignature, TriggerMode, Velocity,
    render_offline,
};

/// 93.7 BPM, in tenths.
const TEMPO: u16 = 937;
/// The ticks of a bar, from the spec: numerator × 3840 / denominator.
const SIX_EIGHT: u64 = 2_880;
const FOUR_FOUR: u64 = 3_840;

/// The frames of the Chops of the short Pads, A1 and A3.
const SHORT: u64 = 50;
/// The level of the Chop of each of Pads A1 to A4, so that a sum of them tells which sound.
/// A1 and A3 are short One-shot Pads, A2 is a Gate Pad with a Chop longer than the render,
/// and A4 a looping One-shot Pad with one of [`LOOP`] frames.
const LEVELS: [f64; 4] = [0.5, 0.25, 0.125, 0.0625];
const LOOP: usize = 60_000;

fn pad(number: u8) -> PadId {
    PadId::new(Bank::A, number).expect("Pad numbers run from 1 to 16")
}

fn tempo(tenths: u16) -> ProjectTempo {
    ProjectTempo::from_tenths(tenths).expect("tempos run from 40 to 250 BPM")
}

fn pads(sample_rate: SampleRate, length: usize) -> Pads {
    let mut pads = Pads::new();
    for (number, level) in (1..).zip(LEVELS) {
        let frames = match number {
            2 => length + 1,
            4 => LOOP,
            _ => SHORT as usize,
        };
        pads[pad(number)].chop = Some(StereoBuffer::new(
            sample_rate,
            vec![[level as f32; 2]; frames],
        ));
    }
    pads[pad(2)].settings.trigger_mode = TriggerMode::Gate;
    pads[pad(4)].settings.looping = true;
    pads
}

fn hit(number: u8, tick: u32, velocity: u8, length: u32) -> Hit {
    Hit {
        tick: Tick(tick),
        pad: pad(number),
        velocity: Velocity::new(velocity).expect("velocities run from 1 to 127"),
        length: TickCount(length),
    }
}

/// One bar of `time_signature` with `hits`.
fn bar(time_signature: TimeSignature, hits: Vec<Hit>) -> Pattern {
    let one = Bars::new(1).expect("a Pattern has 1 to 4 bars");
    Pattern::new(one, time_signature, hits).expect("the Hits fit")
}

/// `pattern` with Swing 62% at 1/16, which delays an odd 1/16 by (2 × 0.62 − 1) × 240 = 57.6
/// ticks.
fn swung(pattern: Pattern) -> Pattern {
    pattern.with_swing(Swing {
        amount: SwingAmount::new(62).expect("Swing goes from 50% to 75%"),
        resolution: SwingResolution::Sixteenth,
    })
}

/// `numerator` / `denominator` rounded to the nearest whole number, halves up: the whole part,
/// and one more if at least half is left.
fn round(numerator: u128, denominator: u128) -> u64 {
    let (whole, rest) = (numerator / denominator, numerator % denominator);
    let rounded = if rest >= denominator - rest {
        whole + 1
    } else {
        whole
    };
    u64::try_from(rounded).expect("it is a frame")
}

/// The frame of a position in tenths of a tick, where Swing can put a Hit:
/// round(t / 960 × 60 / T × sample rate).
fn frame(tenth_ticks: u64, tenths: u16, sample_rate: SampleRate) -> u64 {
    round(
        u128::from(tenth_ticks) * 60 * u128::from(sample_rate.hz()),
        960 * u128::from(tenths),
    )
}

/// One Voice: the frames it sounds in, from the first to the one after the last, its Pad and
/// its velocity.
type Voice = (u64, u64, u8, u8);

/// `voices` mixed into `length` frames: each at (velocity / 127)² times the level of its Pad.
fn mix(voices: &[Voice], length: usize) -> Vec<f64> {
    let mut mixed = vec![0.0; length];
    for &(start, end, number, velocity) in voices {
        let gain = (f64::from(velocity) / 127.0).powi(2);
        let level = LEVELS[usize::from(number) - 1] * gain;
        for sample in &mut mixed[start as usize..(end as usize).min(length)] {
            *sample += level;
        }
    }
    mixed
}

/// Fails unless `output` is `expected` in `frames`.
#[track_caller]
fn assert_sounds_as(output: &StereoBuffer, expected: &[f64], frames: Range<usize>) {
    assert_eq!(output.frames().len(), expected.len());
    for frame in frames {
        let ([left, right], expected) = (output.frames()[frame], expected[frame]);
        // Less than 0.01 dB (M2-AC-12) of the quietest Voice below.
        assert!(
            (f64::from(left) - expected).abs() <= 1e-5 && left == right,
            "frame {frame}: {left} and {right}, expected {expected}"
        );
    }
}

/// The frames at which a click starts in `clicks`, after at least 10 ms of silence, each with
/// its peak.
fn clicks_in(clicks: impl Iterator<Item = f32>) -> Vec<(u64, f32)> {
    let mut found: Vec<(u64, f32)> = Vec::new();
    let mut silent = 480;
    for (frame, sample) in (0..).zip(clicks) {
        // Taking the Hits out of a mix leaves rounding errors.
        if sample.abs() < 1e-5 {
            silent += 1;
            continue;
        }
        if silent >= 480 {
            found.push((frame, 0.0));
        }
        silent = 0;
        let (_, peak) = found.last_mut().expect("a click started");
        *peak = peak.max(sample.abs());
    }
    found
}

/// Fails unless `clicks` are at the beats `expected`, each a frame and whether it is beat 1,
/// and each beat 1 is louder than every other beat.
#[track_caller]
fn assert_beats(clicks: &[(u64, f32)], expected: &[(u64, bool)]) {
    let frames: Vec<u64> = clicks.iter().map(|&(frame, _)| frame).collect();
    let beats: Vec<u64> = expected.iter().map(|&(frame, _)| frame).collect();
    assert_eq!(frames, beats);
    let peaks = |first: bool| {
        let beats = clicks.iter().zip(expected);
        beats.filter_map(move |(&(_, peak), &(_, is_first))| (is_first == first).then_some(peak))
    };
    let quietest_first = peaks(true).fold(f32::INFINITY, f32::min);
    let loudest_other = peaks(false).fold(0.0, f32::max);
    assert!(quietest_first > loudest_other, "beat 1 is louder");
}

/// M2-AC-02, 03, 09, 10, 12, 17 and 18, and the notes on Gate Hits across entries, on the
/// Song's own end and on the Metronome, together.
#[test]
fn m2_verification_m2_ac_09_m2_ac_17_a_song_of_a_swung_6_8_and_a_4_4_pattern_sounds_as_specified() {
    let six_eight = swung(bar(
        TimeSignature::SixEight,
        vec![
            hit(1, 0, 127, 240),
            hit(3, 240, 64, 240),
            hit(3, 960, 64, 240),
            hit(1, 1_440, 100, 240),
            // Across the loop point, into the next pass or entry.
            hit(2, 2_640, 100, 720),
        ],
    ));
    let four_four = bar(
        TimeSignature::FourFour,
        vec![
            hit(1, 0, 127, 240),
            hit(3, 240, 64, 240),
            hit(1, 1_920, 100, 240),
            hit(2, 3_120, 127, 480),
        ],
    );
    // Where each Hit plays in its pass and how long it lasts, in tenths of a tick.
    let six_eight_plays: &[(u64, u64, u8, u8)] = &[
        (0, 0, 1, 127),
        (2_976, 0, 3, 64),
        (9_600, 0, 3, 64),
        (14_400, 0, 1, 100),
        (26_976, 7_200, 2, 100),
    ];
    let four_four_plays: &[(u64, u64, u8, u8)] = &[
        (0, 0, 1, 127),
        (2_400, 0, 3, 64),
        (19_200, 0, 1, 100),
        (31_200, 4_800, 2, 127),
    ];
    let entry = |pattern: &Pattern, repeats| SongEntry {
        pattern: pattern.clone(),
        repeats: Repeats::new(repeats).expect("an entry repeats 1 to 99 times"),
    };
    let song = Song {
        entries: vec![
            entry(&six_eight, 2),
            entry(&four_four, 1),
            entry(&six_eight, 1),
        ],
    };
    // A bar in ticks, its beats, its Hits, and the entry it belongs to.
    let passes = [
        (SIX_EIGHT, 6, six_eight_plays, 0),
        (SIX_EIGHT, 6, six_eight_plays, 0),
        (FOUR_FOUR, 4, four_four_plays, 1),
        (SIX_EIGHT, 6, six_eight_plays, 2),
    ];

    for sample_rate in [44_100, 48_000].map(SampleRate::from_hz) {
        for from in 0..3 {
            let at = |tenth_ticks| frame(tenth_ticks, TEMPO, sample_rate);
            let mut voices: Vec<Voice> = Vec::new();
            let mut beats = Vec::new();
            let mut start = 0;
            for (ticks, count, plays, _) in passes.iter().filter(|pass| pass.3 >= from) {
                for &(tick, length, number, velocity) in *plays {
                    let first = at(10 * start + tick);
                    let end = if number == 2 {
                        at(10 * start + tick + length)
                    } else {
                        first + SHORT
                    };
                    voices.push((first, end, number, velocity));
                }
                beats.extend(
                    (0..*count).map(|beat| (at(10 * (start + beat * ticks / count)), beat == 0)),
                );
                start += ticks;
            }
            // The Song's own end releases the Gate Pad, whose release is 0.
            let end = at(10 * start);
            for voice in &mut voices {
                if voice.2 == 2 {
                    voice.1 = voice.1.min(end);
                }
            }
            let length = end as usize + 10_000;

            let render = |metronome, buffer_size| {
                let settings = RenderSettings {
                    sample_rate,
                    buffer_size: FrameCount(buffer_size),
                    length: FrameCount(length),
                };
                let events = [
                    PadEvent::SetMetronome {
                        metronome: Metronome {
                            on: metronome,
                            volume: 0.0,
                        },
                        at: OutputFrame(0),
                    },
                    PadEvent::PlaySong {
                        song: song.clone(),
                        from,
                        tempo: tempo(TEMPO),
                        at: OutputFrame(0),
                    },
                ];
                render_offline(settings, &pads(sample_rate, length), &events)
                    .expect("rates match")
                    .audio
            };

            let output = render(false, 128);
            assert_sounds_as(&output, &mix(&voices, length), 0..length);
            assert!(render(false, 441) == output, "at another buffer size");
            let with_metronome = render(true, 128);
            let clicks = with_metronome.frames().iter().zip(output.frames());
            assert_beats(
                &clicks_in(clicks.map(|(with, without)| with[0] - without[0])),
                &beats,
            );
        }
    }
}

/// M2-AC-04, 09, 11, 14, 15 and 24, and the notes on changes during the Count-in, together: a
/// 6/8 Pattern edited during its Count-in, a 4/4 one queued in its second pass, a new tempo
/// in that one while a Gate Pad sounds, then stop.
#[test]
fn m2_verification_m2_ac_14_m2_ac_15_m2_ac_24_a_pattern_edited_replaced_slowed_and_stopped() {
    const RATE: SampleRate = SampleRate::from_hz(48_000);
    const SLOWER: u16 = 701;
    // Worked out by hand: a tick is 32.017 075 8 frames, so a bar of 6/8 ends at 92 209.18 and
    // tick 297.6 is at 9528.28.
    assert_eq!(frame(28_800, TEMPO, RATE), 92_209);
    assert_eq!(frame(2_976, TEMPO, RATE), 9_528);
    let hits = vec![hit(1, 0, 127, 240), hit(3, 720, 127, 240)];
    let counted_in = swung(bar(TimeSignature::SixEight, hits.clone()));
    let mut edited = hits;
    edited.push(hit(2, 2_640, 64, 480));
    let edited = swung(bar(TimeSignature::SixEight, edited));
    let next = bar(
        TimeSignature::FourFour,
        vec![
            hit(4, 0, 127, 240),
            hit(2, 960, 127, 960),
            hit(1, 2_400, 127, 240),
        ],
    );

    // In ticks: the Count-in, two passes of 6/8, then the 4/4 Pattern.
    let second_pass = 2 * SIX_EIGHT;
    let four_four = 3 * SIX_EIGHT;
    let before = |ticks: u64| frame(10 * ticks, TEMPO, RATE);
    // In the middle of the Gate Hit of the 4/4 Pattern.
    let slower_at = before(four_four + 1_500);
    // What is left at the change, in units of 1 / (60 × rate) of a tenth of a tick, of which a
    // frame is 960 × tempo.
    let after = |ticks: u64| {
        let target = u128::from(10 * ticks) * 60 * u128::from(RATE.hz());
        let reached = u128::from(slower_at) * 960 * u128::from(TEMPO);
        slower_at + round(target - reached, 960 * u128::from(SLOWER))
    };
    let stop_at = after(four_four + 2_400) + 5_000;
    let pressed_at = stop_at - 1_000;
    let length = stop_at as usize + 20_000;
    let events = [
        PadEvent::CountIn {
            pattern: counted_in,
            tempo: tempo(TEMPO),
            at: OutputFrame(0),
        },
        PadEvent::QueuePattern {
            pattern: edited,
            at: OutputFrame(before(1_000)),
        },
        PadEvent::QueuePattern {
            pattern: next,
            at: OutputFrame(before(second_pass + 1_000)),
        },
        PadEvent::SetTempo {
            tempo: tempo(SLOWER),
            at: OutputFrame(slower_at),
        },
        PadEvent::Press {
            pad: pad(2),
            velocity: Velocity::MAX,
            at: OutputFrame(pressed_at),
        },
        PadEvent::StopPlayback {
            at: OutputFrame(stop_at),
        },
    ];

    let mut voices: Vec<Voice> = Vec::new();
    for pass in [SIX_EIGHT, second_pass] {
        let kick = before(pass);
        // An odd 1/16: 777.6 ticks into the pass.
        let hat = frame(10 * pass + 7_776, TEMPO, RATE);
        let held = [26_976, 26_976 + 4_800].map(|tick| frame(10 * pass + tick, TEMPO, RATE));
        voices.push((kick, kick + SHORT, 1, 127));
        voices.push((hat, hat + SHORT, 3, 127));
        voices.push((held[0], held[1], 2, 64));
    }
    let kick = after(four_four + 2_400);
    voices.extend([
        (before(four_four), stop_at, 4, 127),
        (before(four_four + 960), after(four_four + 1_920), 2, 127),
        (kick, kick + SHORT, 1, 127),
        // The Voice of a key goes on.
        (pressed_at, length as u64, 2, 127),
    ]);

    let settings = RenderSettings {
        sample_rate: RATE,
        buffer_size: FrameCount(128),
        length: FrameCount(length),
    };
    let output = render_offline(settings, &pads(RATE, length), &events)
        .expect("rates match")
        .audio;

    let count_in = before(SIX_EIGHT) as usize;
    let expected = mix(&voices, length);
    // A4 loops once before the stop. Near the joint its 10 ms crossfade (M1) can only lift its
    // level, up to √2 times; everywhere else the level is the Chop's.
    let joint = before(four_four) as usize + LOOP;
    let crossfade = joint - 480..joint + 480;
    assert!(crossfade.end < stop_at as usize && stop_at as usize - joint < LOOP - 480);
    assert_sounds_as(&output, &expected, count_in..crossfade.start);
    for frame in crossfade.clone() {
        let lift = f64::from(output.frames()[frame][0]) - expected[frame];
        assert!(
            (-1e-5..LEVELS[3] * 0.415).contains(&lift),
            "frame {frame} of the crossfade: {lift} over {}",
            expected[frame]
        );
    }
    assert_sounds_as(&output, &expected, crossfade.end..length);
    let clicks = output.frames()[..count_in].iter().map(|&[left, _]| left);
    let beats: Vec<(u64, bool)> = (0..6).map(|beat| (before(beat * 480), beat == 0)).collect();
    assert_beats(&clicks_in(clicks), &beats);
}
