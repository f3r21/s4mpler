//! PROTOTYPE (M0-06, #7): throwaway spike. Answers one question: can
//! Signalsmith Stretch, built through the `cc` crate, prerender a 4-bar
//! 120 BPM loop at 100 BPM fast enough and to the exact length (ADR-0007)?
//!
//! Run: `cargo run --release --manifest-path spikes/s4mpler-stretch/Cargo.toml`

use std::time::Instant;

const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: usize = 2;
const BEATS: usize = 16; // 4 bars of 4/4
const SOURCE_BPM: f64 = 120.0;
const TARGET_BPM: f64 = 100.0;
const RUNS: usize = 5;

unsafe extern "C" {
    fn s4_stretch_exact(
        input: *const f32,
        in_frames: i32,
        output: *mut f32,
        out_frames: i32,
        channels: i32,
        sample_rate: f32,
    ) -> i32;
}

fn frames_per_beat(bpm: f64) -> f64 {
    f64::from(SAMPLE_RATE) * 60.0 / bpm
}

/// A planar stereo loop: a decaying 60 Hz kick with a noise click on every
/// beat over a quiet sustained A-major chord.
fn generate_loop() -> Vec<f32> {
    let beat = frames_per_beat(SOURCE_BPM).round() as usize;
    let frames = beat * BEATS;
    let sr = f64::from(SAMPLE_RATE);
    let mut seed: u32 = 0x1234_5678;
    let mut mono = vec![0.0f32; frames];
    for (i, s) in mono.iter_mut().enumerate() {
        let t = i as f64 / sr;
        let pad = 0.05
            * [220.0, 277.18, 329.63]
                .iter()
                .map(|f| (std::f64::consts::TAU * f * t).sin())
                .sum::<f64>();
        let since = (i % beat) as f64 / sr;
        let kick = 0.8 * (-since * 30.0).exp() * (std::f64::consts::TAU * 60.0 * since).sin();
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = (f64::from(seed >> 8) / f64::from(1u32 << 24)) * 2.0 - 1.0;
        let click = 0.4 * (-since * 400.0).exp() * noise;
        *s = (pad + kick + click) as f32;
    }
    let mut planar = Vec::with_capacity(frames * CHANNELS);
    for _ in 0..CHANNELS {
        planar.extend_from_slice(&mono);
    }
    planar
}

/// First frame near `expected` whose magnitude reaches 30% of the window peak.
fn onset_near(channel: &[f32], expected: usize, radius: usize) -> usize {
    let lo = expected.saturating_sub(radius);
    let hi = (expected + radius).min(channel.len());
    let window = &channel[lo..hi];
    let peak = window.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    lo + window
        .iter()
        .position(|s| s.abs() >= 0.3 * peak)
        .unwrap_or(0)
}

fn onset_errors(channel: &[f32], bpm: f64) -> Vec<i64> {
    let beat = frames_per_beat(bpm);
    let radius = (beat / 4.0) as usize;
    (0..BEATS)
        .map(|b| {
            let expected = (b as f64 * beat).round() as usize;
            onset_near(channel, expected, radius) as i64 - expected as i64
        })
        .collect()
}

fn main() {
    let input = generate_loop();
    let in_frames = input.len() / CHANNELS;
    let expected_out = (in_frames as f64 * SOURCE_BPM / TARGET_BPM).round() as usize;
    let mut output = vec![0.0f32; expected_out * CHANNELS];

    println!("PROTOTYPE s4mpler-stretch (Signalsmith Stretch 1.3.2 via cc)");
    println!(
        "input: {BEATS} beats at {SOURCE_BPM} BPM, {CHANNELS} ch, {SAMPLE_RATE} Hz, {in_frames} frames ({:.3} s)",
        in_frames as f64 / f64::from(SAMPLE_RATE)
    );
    println!("target: {TARGET_BPM} BPM, expected {expected_out} frames");

    let mut times_ms = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        let start = Instant::now();
        // SAFETY: both buffers are planar, `CHANNELS` blocks of exactly the
        // frame counts passed, and live across the call.
        let status = unsafe {
            s4_stretch_exact(
                input.as_ptr(),
                in_frames as i32,
                output.as_mut_ptr(),
                expected_out as i32,
                CHANNELS as i32,
                SAMPLE_RATE as f32,
            )
        };
        times_ms.push(start.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(status, 0, "stretch.exact refused the input");
    }

    let produced = output.len() / CHANNELS;
    let length_error = produced as i64 - expected_out as i64;
    let mut sorted = times_ms.clone();
    sorted.sort_by(f64::total_cmp);
    let audio_s = expected_out as f64 / f64::from(SAMPLE_RATE);
    println!("output: {produced} frames");
    println!("length_error_frames: {length_error}");
    println!(
        "time_ms: first {:.1}, min {:.1}, median {:.1}, max {:.1} over {RUNS} runs",
        times_ms[0],
        sorted[0],
        sorted[RUNS / 2],
        sorted[RUNS - 1]
    );
    println!(
        "realtime_factor (output seconds per wall second, median): {:.0}x",
        audio_s / (sorted[RUNS / 2] / 1000.0)
    );

    let in_onsets = onset_errors(&input[..in_frames], SOURCE_BPM);
    let out_onsets = onset_errors(&output[..expected_out], TARGET_BPM);
    let max_abs = |v: &[i64]| v.iter().map(|e| e.abs()).max().unwrap_or(0);
    println!("input_onset_error_frames (detector bias): {in_onsets:?}");
    println!("output_onset_error_frames: {out_onsets:?}");
    println!(
        "output_onset_max_abs_error_frames: {} ({:.2} ms)",
        max_abs(&out_onsets),
        max_abs(&out_onsets) as f64 * 1000.0 / f64::from(SAMPLE_RATE)
    );
    let peak = output.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    println!("output_peak: {peak:.3}");
}
