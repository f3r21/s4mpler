//! Golden WAV files for the offline render seam (ADR-0010 seam 1).
//!
//! `assert_matches_golden` compares a render with `tests/golden/<name>.wav`.
//! With `S4MPLER_BLESS=1` (set by `cargo xtask bless`) it writes the file instead.

use std::path::PathBuf;

use s4mpler_engine::{SampleRate, StereoBuffer};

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
