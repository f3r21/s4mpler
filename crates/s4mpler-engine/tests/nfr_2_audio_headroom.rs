//! NFR-2 as a benchmark with a fixed threshold (M2-AC-23): while 64 Voices sound from a
//! dense Pattern, rendering one 128-frame buffer takes at most 25% of its real-time
//! duration at the 99th percentile, over 10 minutes of offline render. Master FX don't
//! exist yet; M6-AC-09 repeats the check with them on.
//!
//! The 10 minutes are always rendered three times, each time by a new engine, so a buffer
//! is the same work in every render. The 99th percentile is taken over the fastest of the
//! three times of each buffer: what interrupts one render rarely slows the same buffer of
//! the other two, while a buffer that the engine itself always renders slowly stays slow.
//! Slowness that comes and goes can hide, so each render's own times are printed too.
//!
//! Drives [`Engine`] directly, which the maintainer approved under ADR-0010 for this
//! benchmark: the offline render doesn't tell how long each buffer took.
//!
//! Timing means nothing in a debug build, so the test is ignored by `cargo test`;
//! `cargo xtask ci` runs it with the optimised `benchmark` profile and `--ignored`.

mod support;

use std::time::{Duration, Instant};

use s4mpler_engine::{
    Bars, Engine, Filter, FilterType, FrameCount, Hit, PADS_PER_BANK, Pad, PadId, PadSettings,
    Pads, Pattern, ProjectTempo, RenderSettings, SampleRate, StereoBuffer, Tick, TickCount,
    TimeSignature, Velocity, render_pattern_offline,
};

const SAMPLE_RATE: SampleRate = SampleRate::from_hz(48_000);
/// Frames per buffer.
const BUFFER: usize = 128;
/// Frames of one render: 10 minutes.
const FRAMES: usize = 10 * 60 * 48_000;
/// NFR-2's budget for the 99th percentile: a quarter of the 2.667 ms a buffer lasts.
const BUDGET: Duration = Duration::from_nanos(666_666);

/// One bar of 4/4 at 120 BPM: 2 s.
const PASS: usize = 96_000;
/// Ticks in a 1/16, the Pattern's Step.
const STEP: u32 = 240;

/// How far the mix of the 64 Pads may be from the sum of each Pad alone, per sample.
const TOLERANCE: f32 = 1e-4;
/// What each Pad alone reaches in every buffer at least, so that a Voice missing from the
/// mix can't hide in [`TOLERANCE`].
const AUDIBLE: f32 = 10.0 * TOLERANCE;

/// A looping Pad, different for each `index` from 0 to 63: noise of 0.1 to 0.26 s, off its
/// own pitch and through a filter. Its Voices loop before the next Hit restarts them when
/// that comes 1/4 later, as most do in [`dense_pattern`].
fn looping_pad(index: usize) -> Pad {
    // xorshift, from a different seed for each Pad.
    let mut state = 0x2545_f491_u32 ^ index as u32;
    let mut noise = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        0.2 * (state as f32 / u32::MAX as f32 - 0.5)
    };
    let length = 4_800 + 120 * index;
    let chop = (0..length).map(|_| [noise(), noise()]).collect();
    Pad {
        chop: Some(StereoBuffer::new(SAMPLE_RATE, chop)),
        settings: PadSettings {
            semitones: (index % 15) as i8 - 7,
            cents: 13,
            filter: Filter {
                filter_type: if index.is_multiple_of(2) {
                    FilterType::LowPass
                } else {
                    FilterType::HighPass
                },
                cutoff: 500.0 + 100.0 * index as f32,
                resonance: 30.0,
            },
            looping: true,
            ..PadSettings::default()
        },
    }
}

/// One bar that starts all 64 Pads, then restarts the 16 Pads of one Bank at every 1/16,
/// the Banks in turn.
fn dense_pattern() -> Pattern {
    let hits = (0..16).flat_map(|step: usize| {
        PadId::all()
            .enumerate()
            .filter(move |(index, _)| step == 0 || index / PADS_PER_BANK == step % 4)
            .map(move |(_, pad)| Hit {
                tick: Tick(step as u32 * STEP),
                pad,
                velocity: Velocity::MAX,
                length: TickCount(STEP),
            })
    });
    let bars = Bars::new(1).expect("a Pattern has 1 to 4 bars");
    Pattern::new(bars, TimeSignature::FourFour, hits.collect()).expect("the Hits fit")
}

/// The first two passes of the mix: the sum of every Pad of `pads` playing `pattern` alone.
/// Fails unless each of them sounds in every buffer.
fn sum_of_each_pad_alone(pads: &Pads, pattern: &Pattern, tempo: ProjectTempo) -> Vec<[f32; 2]> {
    let settings = RenderSettings {
        sample_rate: SAMPLE_RATE,
        buffer_size: FrameCount(BUFFER),
        length: FrameCount(2 * PASS),
    };
    let mut sum = vec![[0.0; 2]; 2 * PASS];
    for (id, pad) in pads.iter() {
        let mut alone = Pads::new();
        alone[id] = pad.clone();
        let audio = render_pattern_offline(settings, &alone, pattern, tempo, &[])
            .expect("rates match")
            .audio;
        for (index, buffer) in audio.frames().chunks(BUFFER).enumerate() {
            let peak = buffer
                .as_flattened()
                .iter()
                .fold(0.0, |a: f32, b| a.max(b.abs()));
            assert!(
                peak >= AUDIBLE,
                "Pad {id} peaks at {peak} in buffer {index}"
            );
        }
        for (sum, frame) in sum.iter_mut().zip(audio.frames()) {
            *sum = [sum[0] + frame[0], sum[1] + frame[1]];
        }
    }
    sum
}

/// Renders 10 minutes of `pads` playing `pattern` with a new engine and returns how long
/// each buffer took, in the order they were rendered. Fails unless every buffer matches `expected`, the first two passes of the mix.
fn time_per_buffer(
    pads: &Pads,
    pattern: &Pattern,
    tempo: ProjectTempo,
    expected: &[[f32; 2]],
) -> Vec<Duration> {
    let mut engine = Engine::new(SAMPLE_RATE, pads.clone()).expect("rates match");
    assert_eq!(engine.play_pattern(pattern.clone(), tempo), None);

    let mut times = Vec::with_capacity(FRAMES / BUFFER);
    let mut out = [[0.0; 2]; BUFFER];
    for start in (0..FRAMES).step_by(BUFFER) {
        let started = Instant::now();
        engine.process(&mut out);
        times.push(started.elapsed());

        // Every pass after the first starts while the Voices of the one before fade out,
        // so they all sound like the second. Each Pad is in the mix as it is alone: none
        // of the 64 Voices is missing or stolen.
        let at = if start < PASS {
            start
        } else {
            PASS + start % PASS
        };
        for (frame, expected) in out.iter().zip(&expected[at..]) {
            for (sample, expected) in frame.iter().zip(expected) {
                assert!(
                    (sample - expected).abs() <= TOLERANCE,
                    "64 Voices sound in the buffer at frame {start}: {sample}, not {expected}"
                );
            }
        }
    }
    times
}

/// Prints the median, the 99th percentile and the maximum of the `times` per buffer of
/// `what`, and returns the 99th percentile.
fn print_p99(what: &str, mut times: Vec<Duration>) -> Duration {
    times.sort();
    let p99 = times[times.len() * 99 / 100];
    let share = 100.0 * p99.as_secs_f64() * f64::from(SAMPLE_RATE.hz()) / BUFFER as f64;
    println!(
        "NFR-2 time per buffer, 64 Voices, {what}: median {:?}, p99 {p99:?} \
         ({share:.1}% of real time), max {:?}",
        times[times.len() / 2],
        times[times.len() - 1]
    );
    p99
}

#[test]
#[ignore = "benchmark: cargo xtask ci runs it with the benchmark profile"]
fn m2_ac_23_rendering_64_voices_takes_at_most_a_quarter_of_real_time() {
    let mut pads = Pads::new();
    for (index, pad) in PadId::all().enumerate() {
        pads[pad] = looping_pad(index);
    }
    let pattern = dense_pattern();
    let tempo = ProjectTempo::from_tenths(1_200).expect("120 BPM");
    let expected = sum_of_each_pad_alone(&pads, &pattern, tempo);

    let mut fastest = vec![Duration::MAX; FRAMES / BUFFER];
    for render in 1..=3 {
        let times = time_per_buffer(&pads, &pattern, tempo, &expected);
        assert_eq!(times.len(), fastest.len(), "every buffer is timed");
        for (fastest, &time) in fastest.iter_mut().zip(&times) {
            *fastest = time.min(*fastest);
        }
        print_p99(&format!("render {render} of 3"), times);
    }

    let p99 = print_p99("each buffer's fastest of 3", fastest);
    assert!(
        p99 <= BUDGET,
        "the 99th percentile of each buffer's fastest time is {p99:?}, over NFR-2's {BUDGET:?}"
    );
}
