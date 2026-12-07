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
    /// The file's audio is encrypted by a DRM scheme, such as Apple FairPlay.
    #[error("it is DRM-protected")]
    DrmProtected,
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
    /// than two channels, is DRM-protected, or can't be decoded.
    pub fn decode(bytes: Vec<u8>, extension: Option<&str>) -> Result<Self, DecodeError> {
        if is_drm_protected(&bytes) {
            return Err(DecodeError::DrmProtected);
        }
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
        // Converting is most of an import's time (NFR-4): one thread per channel.
        let converted: Vec<Vec<f32>> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..self.channels)
                .map(|channel| scope.spawn(move || self.channel_at(channel, rate.hz())))
                .collect();
            threads
                .into_iter()
                .map(|thread| {
                    thread
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                })
                .collect()
        });
        let frames = match converted.as_slice() {
            [mono] => mono.iter().map(|&mono| [mono, mono]).collect(),
            [left, right] => left
                .iter()
                .zip(right)
                .map(|(&left, &right)| [left, right])
                .collect(),
            _ => unreachable!("a SourceAudio has one or two channels"),
        };
        StereoBuffer::new(rate, frames)
    }

    /// The frames from `start` up to `end`, stereo at the Source's own rate, a mono
    /// Source on both channels: the audio of a Chop. `None` unless `start <= end <=`
    /// [`SourceAudio::frames`].
    #[must_use]
    pub fn stereo_range(&self, start: u64, end: u64) -> Option<StereoBuffer> {
        let channels = self.channels;
        let first = usize::try_from(start).ok()?.checked_mul(channels)?;
        let last = usize::try_from(end).ok()?.checked_mul(channels)?;
        let samples = self.samples.get(first..last)?;
        let frames = samples
            .chunks_exact(channels)
            .map(|frame| match *frame {
                [mono] => [mono, mono],
                [left, right] => [left, right],
                _ => unreachable!("a SourceAudio has one or two channels"),
            })
            .collect();
        Some(StereoBuffer::new(
            SampleRate::from_hz(self.sample_rate),
            frames,
        ))
    }

    /// Frame `frame` with its channels mixed to one, from −1 to 1; `None` past the end.
    #[must_use]
    pub fn mixed(&self, frame: u64) -> Option<f32> {
        let first = usize::try_from(frame).ok()?.checked_mul(self.channels)?;
        let samples = self.samples.get(first..first + self.channels)?;
        Some(samples.iter().sum::<f32>() / self.channels as f32)
    }

    /// The zero crossing nearest to the boundary before frame `frame`, at most `within`
    /// frames away, the earlier one of two as near; `None` if there is none.
    ///
    /// A boundary sits between two frames, and it is a zero crossing when the channels
    /// mixed to one change sign across it or are zero on either side. The Source's own
    /// start and end are not crossings.
    #[must_use]
    pub fn nearest_zero_crossing(&self, frame: u64, within: u64) -> Option<u64> {
        let is_crossing = |boundary: u64| {
            let before = boundary.checked_sub(1).and_then(|frame| self.mixed(frame));
            match (before, self.mixed(boundary)) {
                (Some(before), Some(after)) => before * after <= 0.0,
                _ => false,
            }
        };
        (0..=within).find_map(|distance| {
            let earlier = frame.checked_sub(distance).filter(|&b| is_crossing(b));
            earlier.or_else(|| Some(frame + distance).filter(|&b| is_crossing(b)))
        })
    }

    /// The samples of `channel` at `rate`.
    fn channel_at(&self, channel: usize, rate: u32) -> Vec<f32> {
        let samples: Vec<f32> = self
            .samples
            .iter()
            .skip(channel)
            .step_by(self.channels)
            .copied()
            .collect();
        let frames = samples.len();
        if rate == self.sample_rate || frames == 0 {
            return samples;
        }
        let mut resampler = Fft::<f32>::new(
            self.sample_rate as usize,
            rate as usize,
            RESAMPLER_CHUNK_FRAMES,
            1,
            FixedSync::Input,
        )
        .expect("rubato takes any two non-zero rates");
        let input =
            InterleavedSlice::new(&samples, 1, frames).expect("the samples hold whole frames");
        let mut converted = resampler
            .process_all(&input, frames, None)
            .expect("the output buffer is sized by rubato itself")
            .take_data();
        // rubato rounds the length up; keep the length closest to the same duration.
        let (from, to) = (u64::from(self.sample_rate), u64::from(rate));
        let length = (frames as u64 * to + from / 2) / from;
        converted.truncate(length as usize);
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

/// Sample description types that mean an MPEG-4 track is encrypted: Apple FairPlay
/// (`drms`, iTunes Store purchases before 2009) and Common Encryption (`enca`,
/// ISO/IEC 23001-7).
const PROTECTED_SAMPLE_ENTRIES: [&[u8; 4]; 2] = [b"drms", b"enca"];

/// Boxes on the path from an MPEG-4 file's top level to its sample descriptions.
const PATH_TO_SAMPLE_DESCRIPTIONS: [&[u8; 4]; 5] = [b"moov", b"trak", b"mdia", b"minf", b"stbl"];

/// Whether `bytes` are an MPEG-4 file (ISO/IEC 14496-12) with an encrypted track.
/// Other formats s4mpler reads carry no DRM.
fn is_drm_protected(bytes: &[u8]) -> bool {
    bytes.get(4..8) == Some(b"ftyp") && has_protected_sample_entry(bytes)
}

/// Whether the boxes in `bytes` hold, under `moov/trak/mdia/minf/stbl/stsd`, a sample
/// description of a protected type.
fn has_protected_sample_entry(bytes: &[u8]) -> bool {
    boxes(bytes).any(|(kind, body)| {
        if PATH_TO_SAMPLE_DESCRIPTIONS.contains(&kind) {
            has_protected_sample_entry(body)
        } else if kind == b"stsd" {
            // Version, flags and entry count come before the sample descriptions.
            body.get(8..).is_some_and(|entries| {
                boxes(entries).any(|(kind, _)| PROTECTED_SAMPLE_ENTRIES.contains(&kind))
            })
        } else {
            false
        }
    })
}

/// The boxes laid end to end in `bytes`, as type and body; stops at the first box that
/// does not fit.
fn boxes(mut bytes: &[u8]) -> impl Iterator<Item = (&[u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        let size = u32::from_be_bytes(*bytes.first_chunk::<4>()?);
        let kind = bytes.get(4..8)?.first_chunk::<4>()?;
        let (header, size) = match size {
            0 => (8, bytes.len() as u64),
            1 => (16, u64::from_be_bytes(*bytes.get(8..)?.first_chunk::<8>()?)),
            size => (8, u64::from(size)),
        };
        let size = usize::try_from(size).ok()?;
        let body = bytes.get(header..size)?;
        bytes = &bytes[size..];
        Some((kind, body))
    })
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
