//! The WAV files of an Export: 24-bit integer, 16-bit integer with TPDF dither, or 32-bit
//! float.

use std::io;
use std::path::Path;

use s4mpler_engine::StereoBuffer;
use s4mpler_project::Channels;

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

/// The most bytes of a WAV file's header that the size in its header counts: that of a
/// `WAVE_FORMAT_EXTENSIBLE` file, which 24-bit and 32-bit float files are.
const MAX_HEADER: usize = 60;

impl WavFormat {
    /// The most frames of stereo audio a WAV file in this format holds: the sizes in its header
    /// are 32-bit, so its samples and the header that those sizes count take less than 4 GiB.
    #[must_use]
    pub const fn max_frames(self) -> usize {
        let bytes_per_sample = match self {
            Self::Int24 => 3,
            Self::Int16 => 2,
            Self::Float32 => 4,
        };
        (u32::MAX as usize - MAX_HEADER) / (2 * bytes_per_sample)
    }
}

/// Writes `audio` to `path` as a WAV file of `channels` in `format` at the audio's sample rate,
/// replacing any file there: both channels of `audio` in a stereo file, and its left channel,
/// where `audio` holds a mono Source on both, in a mono one. An integer format takes 1.0 to
/// 2^(bits − 1) steps and clips what goes past full scale.
///
/// A 16-bit file draws its dither from `dither_stream`: files written from different streams
/// get independent dither, so that summed they add it as noise of their own, and the same audio
/// from the same stream always makes the same file.
///
/// # Errors
///
/// [`io::ErrorKind::FileTooLarge`], before any file is made, when `audio` has more frames than
/// a WAV file of `channels` in `format` holds, twice [`WavFormat::max_frames`] for mono;
/// otherwise the error of creating or writing the file.
pub fn write_wav(
    path: &Path,
    audio: &StereoBuffer,
    channels: Channels,
    format: WavFormat,
    dither_stream: u64,
) -> io::Result<()> {
    let count = u16::from(channels);
    if audio.frames().len() * usize::from(count) > 2 * format.max_frames() {
        return Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            "the audio is longer than a WAV file holds",
        ));
    }
    let (bits_per_sample, sample_format) = match format {
        WavFormat::Int24 => (24, hound::SampleFormat::Int),
        WavFormat::Int16 => (16, hound::SampleFormat::Int),
        WavFormat::Float32 => (32, hound::SampleFormat::Float),
    };
    let spec = hound::WavSpec {
        channels: count,
        sample_rate: audio.sample_rate().hz(),
        bits_per_sample,
        sample_format,
    };
    let mut writer = hound::WavWriter::create(path, spec).map_err(io_error)?;
    let mut dither = Tpdf::new(dither_stream);
    let samples = audio
        .frames()
        .iter()
        .flat_map(|frame| &frame[..usize::from(count)]);
    for &sample in samples {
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
/// −1 to 1 step. Drawn from xorshift64*, from a seed of its stream.
struct Tpdf(u64);

impl Tpdf {
    /// The dither of `stream`, from a seed that splitmix64 mixes out of it, so that every
    /// stream starts from its own place and draws values of its own.
    fn new(stream: u64) -> Self {
        let mut seed = stream.wrapping_add(0x9e37_79b9_7f4a_7c15);
        seed = (seed ^ (seed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        seed = (seed ^ (seed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        // xorshift64* stays at zero from a seed of zero.
        Self((seed ^ (seed >> 31)).max(1))
    }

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
