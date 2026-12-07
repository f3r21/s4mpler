//! Media for s4mpler: decoding Source files through Symphonia, the converted copy at the
//! engine rate through rubato, the content hash a Project keeps for each Source, and
//! the peak pyramid every waveform view draws from.
//!
//! No UI and no Project types live here (see `docs/specs/v1-overview.md`).

mod peaks;

use std::time::Duration;

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler as _};
use s4mpler_engine::{SampleRate, StereoBuffer};
use sha2::{Digest as _, Sha256};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

pub use peaks::{BUCKET_FRAMES, PeakPyramid, PendingPeaks};

/// The longest Source s4mpler takes (`docs/specs/v1-overview.md`, Limits).
pub const MAX_SOURCE_DURATION: Duration = Duration::from_secs(15 * 60);

/// Frames per chunk of the sample-rate converter.
const RESAMPLER_CHUNK_FRAMES: usize = 1024;

/// Why a file can't become a Source.
#[derive(Debug, thiserror::Error)]
pub enum DecodeError {
    /// The file lasts longer than [`MAX_SOURCE_DURATION`].
    #[error("it lasts {frames} frames at {sample_rate} Hz, longer than 15 minutes")]
    TooLong {
        /// Its length in frames.
        frames: u64,
        /// Its frames per second.
        sample_rate: u32,
    },
    /// The file has more than two channels.
    #[error("it has {0} channels")]
    TooManyChannels(usize),
    /// The file is not audio Symphonia can decode with the formats this build has.
    #[error("it can't be decoded: {0}")]
    Undecodable(String),
}

/// A Source's audio as decoded: 32-bit float at the file's own rate, one or two
/// channels, interleaved.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceAudio {
    sample_rate: u32,
    channels: usize,
    samples: Vec<f32>,
}

impl SourceAudio {
    /// Decodes `bytes`, the whole content of an audio file. `extension` (without the dot)
    /// helps pick the format; the content decides.
    ///
    /// # Errors
    ///
    /// [`DecodeError`] when the file lasts longer than [`MAX_SOURCE_DURATION`], has more
    /// than two channels, or can't be decoded.
    pub fn decode(bytes: Vec<u8>, extension: Option<&str>) -> Result<Self, DecodeError> {
        let undecodable = |err: SymphoniaError| DecodeError::Undecodable(err.to_string());
        let stream =
            MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
        let mut hint = Hint::new();
        if let Some(extension) = extension {
            hint.with_extension(extension);
        }
        let mut format = symphonia::default::get_probe()
            .probe(
                &hint,
                stream,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(undecodable)?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| DecodeError::Undecodable("no audio track".to_owned()))?;
        let track_id = track.id;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|params| params.audio())
            .ok_or_else(|| DecodeError::Undecodable("no audio codec".to_owned()))?
            .clone();
        let sample_rate = params
            .sample_rate
            .ok_or_else(|| DecodeError::Undecodable("no sample rate".to_owned()))?;
        if let Some(channels) = &params.channels {
            check_channels(channels.count())?;
        }
        if let Some(frames) = track.num_frames {
            check_length(frames, sample_rate)?;
        }
        let mut decoder = symphonia::default::get_codecs()
            .make_audio_decoder(&params, &AudioDecoderOptions::default())
            .map_err(undecodable)?;

        let mut samples = Vec::new();
        let mut channels = None;
        let mut packet_samples = Vec::new();
        while let Some(packet) = format.next_packet().map_err(undecodable)? {
            if packet.track_id != track_id {
                continue;
            }
            let decoded = decoder.decode(&packet).map_err(undecodable)?;
            let count = decoded.spec().channels().count();
            check_channels(count)?;
            if *channels.get_or_insert(count) != count {
                return Err(DecodeError::Undecodable(
                    "the channel count changes".to_owned(),
                ));
            }
            decoded.copy_to_vec_interleaved(&mut packet_samples);
            samples.extend_from_slice(&packet_samples);
            check_length((samples.len() / count) as u64, sample_rate)?;
        }
        let channels = channels.ok_or_else(|| DecodeError::Undecodable("no audio".to_owned()))?;
        Ok(Self {
            sample_rate,
            channels,
            samples,
        })
    }

    /// Stereo audio already decoded: `frames` at `sample_rate`.
    #[must_use]
    pub fn from_stereo(audio: &StereoBuffer) -> Self {
        Self {
            sample_rate: audio.sample_rate().hz(),
            channels: 2,
            samples: audio.frames().as_flattened().to_vec(),
        }
    }

    /// Frames per second of the file.
    #[must_use]
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// 1 (mono) or 2 (stereo).
    #[must_use]
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Length in frames.
    #[must_use]
    pub fn frames(&self) -> u64 {
        (self.samples.len() / self.channels) as u64
    }

    /// The audio as the engine plays it: stereo at `rate`, converted by rubato's FFT
    /// resampler, with a mono Source on both channels. Takes time and allocates; call it
    /// off the audio thread, again whenever the device rate changes.
    #[must_use]
    pub fn playback_copy(&self, rate: SampleRate) -> StereoBuffer {
        let converted = self.converted_to(rate.hz());
        let frames = if self.channels == 1 {
            converted.iter().map(|&mono| [mono, mono]).collect()
        } else {
            converted.as_chunks::<2>().0.to_vec()
        };
        StereoBuffer::new(rate, frames)
    }

    /// The interleaved samples at `rate`.
    fn converted_to(&self, rate: u32) -> Vec<f32> {
        let frames = self.samples.len() / self.channels;
        if rate == self.sample_rate || frames == 0 {
            return self.samples.clone();
        }
        let mut resampler = Fft::<f32>::new(
            self.sample_rate as usize,
            rate as usize,
            RESAMPLER_CHUNK_FRAMES,
            self.channels,
            FixedSync::Input,
        )
        .expect("rubato takes any two non-zero rates");
        let input = InterleavedSlice::new(&self.samples, self.channels, frames)
            .expect("the samples hold whole frames");
        let mut converted = resampler
            .process_all(&input, frames, None)
            .expect("the output buffer is sized by rubato itself")
            .take_data();
        // rubato rounds the length up; keep the length closest to the same duration.
        let (from, to) = (u64::from(self.sample_rate), u64::from(rate));
        let length = (frames as u64 * to + from / 2) / from;
        converted.truncate(length as usize * self.channels);
        converted
    }
}

/// Refuses more than two channels.
fn check_channels(count: usize) -> Result<(), DecodeError> {
    match count {
        1 | 2 => Ok(()),
        0 => Err(DecodeError::Undecodable("no channels".to_owned())),
        more => Err(DecodeError::TooManyChannels(more)),
    }
}

/// Refuses more than [`MAX_SOURCE_DURATION`] of frames.
fn check_length(frames: u64, sample_rate: u32) -> Result<(), DecodeError> {
    if frames > MAX_SOURCE_DURATION.as_secs() * u64::from(sample_rate) {
        Err(DecodeError::TooLong {
            frames,
            sample_rate,
        })
    } else {
        Ok(())
    }
}

/// The content hash a Project keeps for a Source file: `sha256:` and the SHA-256 of
/// `bytes` in lowercase hexadecimal.
#[must_use]
pub fn content_hash(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hash = String::from("sha256:");
    for byte in digest.iter() {
        hash.push_str(&format!("{byte:02x}"));
    }
    hash
}
