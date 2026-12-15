//! The WAV files of an Export: 24-bit integer, 16-bit integer with TPDF dither, or 32-bit
//! float.

use std::io;
use std::path::Path;

use s4mpler_engine::StereoBuffer;

/// The sample format of an exported WAV file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WavFormat {
    /// 24-bit integer.
    #[default]
    Int24,
    /// 16-bit integer, with TPDF dither.
    Int16,
    /// 32-bit float: the samples as they are.
    Float32,
}

/// Writes `audio` to `path` as a stereo WAV file in `format` at the audio's sample rate,
/// replacing any file there. An integer format takes 1.0 to 2^(bits − 1) steps and clips
/// what goes past full scale.
///
/// # Errors
///
/// The error of creating or writing the file.
pub fn write_wav(path: &Path, audio: &StereoBuffer, format: WavFormat) -> io::Result<()> {
    let (bits_per_sample, sample_format) = match format {
        WavFormat::Int24 => (24, hound::SampleFormat::Int),
        WavFormat::Int16 => (16, hound::SampleFormat::Int),
        WavFormat::Float32 => (32, hound::SampleFormat::Float),
    };
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: audio.sample_rate().hz(),
        bits_per_sample,
        sample_format,
    };
    let mut writer = hound::WavWriter::create(path, spec).map_err(io_error)?;
    let mut dither = Tpdf::default();
    for &sample in audio.frames().as_flattened() {
        match format {
            WavFormat::Int24 => writer.write_sample(quantize(sample, 24, 0.0)),
            WavFormat::Int16 => writer.write_sample(quantize(sample, 16, dither.next())),
            WavFormat::Float32 => writer.write_sample(sample),
        }
        .map_err(io_error)?;
    }
    writer.finalize().map_err(io_error)
}

/// `sample` as a `bits`-bit integer: rounded to the nearest step after `dither` steps are
/// added, and clipped to the integer's range.
fn quantize(sample: f32, bits: u32, dither: f64) -> i32 {
    let full_scale = f64::from(1_u32 << (bits - 1));
    let steps = (f64::from(sample) * full_scale + dither).round();
    // In range after `clamp`, so the cast is exact.
    steps.clamp(-full_scale, full_scale - 1.0) as i32
}

/// Triangular dither: the sum of two independent values spread evenly over one step, from
/// −1 to 1 step. Drawn from xorshift64*, from the same seed for every file, so the same
/// audio always makes the same file.
struct Tpdf(u64);

impl Default for Tpdf {
    fn default() -> Self {
        Self(0x9e37_79b9_7f4a_7c15)
    }
}

impl Tpdf {
    /// The next dither value, in steps.
    fn next(&mut self) -> f64 {
        self.uniform() + self.uniform() - 1.0
    }

    /// The next value spread evenly from 0 up to 1.
    fn uniform(&mut self) -> f64 {
        let mut state = self.0;
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        self.0 = state;
        // The top 53 bits, as many as an f64 holds exactly.
        (state.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) as f64 / (1_u64 << 53) as f64
    }
}

/// The I/O error inside `error`, or `error` as one.
fn io_error(error: hound::Error) -> io::Error {
    match error {
        hound::Error::IoError(error) => error,
        other => io::Error::other(other),
    }
}
