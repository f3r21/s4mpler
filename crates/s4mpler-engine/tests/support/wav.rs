//! Golden WAV files: 32-bit float stereo. Shared by the offline render seam and,
//! through `#[path]`, by the app seam, which compares its captured audio with them.

use std::path::Path;

use s4mpler_engine::{SampleRate, StereoBuffer};

/// The format of every golden WAV file.
pub fn wav_spec(sample_rate: SampleRate) -> hound::WavSpec {
    hound::WavSpec {
        channels: 2,
        sample_rate: sample_rate.hz(),
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    }
}

/// The golden WAV file at `path`.
///
/// # Panics
///
/// If the file can't be read or isn't in the golden format.
pub fn read_golden(path: &Path) -> StereoBuffer {
    let mut reader = hound::WavReader::open(path).unwrap_or_else(|err| {
        panic!(
            "cannot open golden file {}: {err}; run `cargo xtask bless`",
            path.display()
        )
    });
    let spec = reader.spec();
    let sample_rate = SampleRate::from_hz(spec.sample_rate);
    assert_eq!(
        spec,
        wav_spec(sample_rate),
        "WAV format of {}",
        path.display()
    );
    let samples: Vec<f32> = reader
        .samples::<f32>()
        .collect::<Result<_, _>>()
        .expect("read golden samples");
    StereoBuffer::new(sample_rate, samples.as_chunks::<2>().0.to_vec())
}
