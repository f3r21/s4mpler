//! Golden WAV files for the offline render seam (ADR-0010 seam 1).
//!
//! `assert_matches_golden` compares a render with `tests/golden/<name>.wav`.
//! With `S4MPLER_BLESS=1` (set by `cargo xtask bless`) it writes the file instead.
//!
//! Engine processing runs under `assert_no_alloc` in tests (ADR-0005): with the
//! allocator below, a heap allocation or deallocation inside it aborts the test binary.

// Each test binary uses only part of this module.
#![allow(dead_code)]

use std::path::PathBuf;

use s4mpler_engine::{SampleRate, StereoBuffer};

#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.wav"))
}

fn wav_spec(sample_rate: SampleRate) -> hound::WavSpec {
    hound::WavSpec {
        channels: 2,
        sample_rate: sample_rate.hz(),
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    }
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

    let mut reader = hound::WavReader::open(&path).unwrap_or_else(|err| {
        panic!(
            "cannot open golden file {}: {err}; run `cargo xtask bless`",
            path.display()
        )
    });
    assert_eq!(
        reader.spec(),
        wav_spec(actual.sample_rate()),
        "WAV format of {name}"
    );
    let expected: Vec<f32> = reader
        .samples::<f32>()
        .collect::<Result<_, _>>()
        .expect("read golden samples");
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
