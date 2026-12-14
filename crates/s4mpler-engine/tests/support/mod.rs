//! Golden WAV files for the offline render seam (ADR-0010 seam 1).
//!
//! `assert_matches_golden` compares a render with `tests/golden/<name>.wav`.
//! With `S4MPLER_BLESS=1` (set by `cargo xtask bless`) it writes the file instead.
//!
//! Engine processing runs under `assert_no_alloc` in tests (ADR-0005): with the
//! allocator below, a heap allocation or deallocation inside it aborts the test binary.

// Each test binary uses only part of this module.
#![allow(dead_code)]

mod wav;

use std::path::PathBuf;

use s4mpler_engine::{SampleRate, StereoBuffer};
use wav::{read_golden, wav_spec};

#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.wav"))
}

/// Fails unless `actual` matches the golden WAV `name` within `tolerance`
/// (maximum absolute sample difference).
pub fn assert_matches_golden(name: &str, actual: &StereoBuffer, tolerance: f32) {
    let path = golden_path(name);
    if std::env::var_os("S4MPLER_BLESS").is_some() {
        let mut writer = hound::WavWriter::create(&path, wav_spec(actual.sample_rate()))
            .expect("golden directory is writable");
        for frame in actual.frames() {
            writer.write_sample(frame[0]).expect("write golden sample");
            writer.write_sample(frame[1]).expect("write golden sample");
        }
        writer.finalize().expect("finalize golden WAV");
        return;
    }

    let expected = read_golden(&path);
    assert_eq!(
        expected.sample_rate(),
        actual.sample_rate(),
        "sample rate of {name}"
    );
    let expected: Vec<f32> = expected.frames().iter().flatten().copied().collect();
    let actual: Vec<f32> = actual.frames().iter().flatten().copied().collect();
    assert_eq!(actual.len(), expected.len(), "sample count of {name}");
    let (index, difference) = actual
        .iter()
        .zip(&expected)
        .map(|(a, e)| (a - e).abs())
        .enumerate()
        .fold(
            (0, 0.0_f32),
            |max, (i, d)| if d > max.1 { (i, d) } else { max },
        );
    assert!(
        difference <= tolerance,
        "{name}: sample {index} differs by {difference} (tolerance {tolerance})"
    );
}

/// Fails unless `frame` is round(`tick` / 960 × 60 / T × `sample_rate`), with T being
/// `tenths` / 10 BPM and halves rounded up. Checks the definition of rounding on whole
/// numbers instead of dividing: the exact position is `tick` × 600 × rate over
/// 960 × tenths, and it lies from half a frame before `frame` to less than half after.
pub fn assert_frame_of_tick(frame: u64, tick: u64, tenths: u16, sample_rate: SampleRate) {
    assert_frame_of_tenth_ticks(frame, 10 * tick, tenths, sample_rate);
}

/// [`assert_frame_of_tick`] for a position in tenths of a tick, where Swing can put a Hit.
pub fn assert_frame_of_tenth_ticks(
    frame: u64,
    tenth_ticks: u64,
    tenths: u16,
    sample_rate: SampleRate,
) {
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

/// The level of the one-frame Chop of each of Pads A1 to A3, so that a frame tells which of
/// them starts at it.
pub const LEVELS: [f32; 3] = [1.0, 0.5, 0.25];

/// The frames of `output` that sound, each with the Pad number of Bank A whose Chop of a
/// single frame, at its level of [`LEVELS`], starts there.
pub fn starts_in(output: &StereoBuffer) -> Vec<(u64, u8)> {
    (0..)
        .zip(output.frames())
        .filter(|(_, frame)| **frame != [0.0, 0.0])
        .map(|(frame, &[level, _])| {
            let number = (1..).zip(LEVELS).find(|&(_, pad)| pad == level);
            (frame, number.expect("one Pad starts at a time").0)
        })
        .collect()
}

/// The frames at which the level of `output` changes, each with its new level, from
/// silence.
pub fn level_changes(output: &StereoBuffer) -> Vec<(u64, f32)> {
    let mut level = 0.0;
    (0..)
        .zip(output.frames())
        .filter_map(|(frame, &[left, _])| {
            (std::mem::replace(&mut level, left) != left).then_some((frame, left))
        })
        .collect()
}

/// Set in the child process that [`run_in_child_process`] starts.
const CHILD_VARIABLE: &str = "S4MPLER_TEST_CHILD";

/// Whether this test runs as the child of [`run_in_child_process`].
pub fn in_child_process() -> bool {
    std::env::var_os(CHILD_VARIABLE).is_some()
}

/// Runs the test `name` of this test binary alone in a child process and returns what
/// it printed and how it exited. For tests whose expected failure aborts the process.
pub fn run_in_child_process(name: &str) -> std::process::Output {
    std::process::Command::new(std::env::current_exe().expect("path of the test binary"))
        .args(["--exact", name, "--nocapture", "--test-threads=1"])
        .env(CHILD_VARIABLE, "1")
        .output()
        .expect("start the test binary as a child")
}
