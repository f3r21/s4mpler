//! Media for s4mpler: decoding Source files through Symphonia, the converted copy at the
//! engine rate through rubato, the content hash a Project keeps for each Source, the
//! peak pyramid every waveform view draws from, and the MIDI, SFZ and WAV files of an Export.
//!
//! No UI lives here. Every position and length inside a Source is a [`SourceFrames`]
//! (see `docs/specs/v1-overview.md`).

mod convert;
mod midi;
mod peaks;
mod sfz;
mod wav;

use std::time::Duration;

use s4mpler_engine::{SampleRate, StereoBuffer};
use s4mpler_project::SourceFrames;
use sha2::{Digest as _, Sha256};

use convert::{Conversion, Converter, Job};
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::packet::Packet;

pub use midi::midi_file;
pub use peaks::{BUCKET_FRAMES, PeakPyramid, PendingPeaks};
pub use sfz::sfz_file;
pub use wav::{WavFormat, write_wav};

/// The longest Source s4mpler takes (`docs/specs/v1-overview.md`, Limits).
pub const MAX_SOURCE_DURATION: Duration = Duration::from_secs(15 * 60);

/// Why a file can't become a Source.
#[derive(Debug, thiserror::Error)]
pub enum DecodeError {
    /// The file lasts longer than [`MAX_SOURCE_DURATION`].
    #[error("it lasts {} frames at {sample_rate} Hz, longer than 15 minutes", .frames.0)]
    TooLong {
        /// Its length.
        frames: SourceFrames,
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
        let time_base = track.time_base;
        // Demuxing is quick; decoding is most of an import (NFR-4), so the packets are
        // gathered first and decoded in parallel.
        let mut packets = Vec::new();
        let mut duration: u64 = 0;
        while let Some(packet) = format.next_packet().map_err(undecodable)? {
            if packet.track_id != track_id {
                continue;
            }
            duration = duration.saturating_add(packet.dur.get());
            if let Some(time_base) = time_base {
                // Refused before decoding, rather than after decoding hours of audio.
                let frames = u128::from(duration)
                    * u128::from(time_base.numer.get())
                    * u128::from(sample_rate)
                    / u128::from(time_base.denom.get());
                check_length(u64::try_from(frames).unwrap_or(u64::MAX), sample_rate)?;
            }
            packets.push(packet);
        }
        let (channels, samples) = decode_packets(&params, &packets)?;
        check_length((samples.len() / channels) as u64, sample_rate)?;
        Ok(Self {
            sample_rate,
            channels,
            samples,
        })
    }

    /// Decodes `bytes` as [`SourceAudio::decode`] does, and returns with the audio its
    /// [`SourceAudio::playback_copy`] at `rate`.
    ///
    /// # Errors
    ///
    /// As [`SourceAudio::decode`].
    pub fn decode_playable(
        bytes: Vec<u8>,
        extension: Option<&str>,
        rate: SampleRate,
    ) -> Result<(Self, StereoBuffer), DecodeError> {
        let audio = Self::decode(bytes, extension)?;
        let playback = audio.playback_copy(rate);
        Ok((audio, playback))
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
    pub fn frames(&self) -> SourceFrames {
        SourceFrames((self.samples.len() / self.channels) as u64)
    }

    /// The audio as the engine plays it: stereo at `rate`, converted by rubato's FFT
    /// resampler, with a mono Source on both channels. Takes time and allocates; call it
    /// off the audio thread, again whenever the device rate changes.
    #[must_use]
    pub fn playback_copy(&self, rate: SampleRate) -> StereoBuffer {
        let conversion = Conversion::new(self.sample_rate, rate.hz());
        let frames = self.frames().0 as usize;
        if frames == 0 {
            return StereoBuffer::new(rate, Vec::new());
        }
        if conversion.is_identity() {
            return self
                .stereo_range(SourceFrames(0), self.frames())
                .expect("the whole Source is a range of it");
        }
        // Converting is most of an import's time (NFR-4): segments of every channel
        // convert in parallel.
        let converter = Converter::new(conversion, self.channels);
        let segments: Vec<_> = conversion.segments(frames).collect();
        for (index, &segment) in segments.iter().enumerate() {
            let needed = conversion.needed(segment, frames);
            let last = index + 1 == segments.len();
            hand_in(
                &converter,
                &self.samples,
                self.channels,
                segment,
                needed,
                last,
            );
        }
        StereoBuffer::new(rate, converter.finish(conversion.output_len(frames)))
    }

    /// The frames from `start` up to `end`, stereo at the Source's own rate, a mono
    /// Source on both channels. `None` unless `start <= end <=`
    /// [`SourceAudio::frames`].
    fn stereo_range(&self, start: SourceFrames, end: SourceFrames) -> Option<StereoBuffer> {
        let channels = self.channels;
        let first = usize::try_from(start.0).ok()?.checked_mul(channels)?;
        let last = usize::try_from(end.0).ok()?.checked_mul(channels)?;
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
    pub fn mixed(&self, frame: SourceFrames) -> Option<f32> {
        let first = usize::try_from(frame.0).ok()?.checked_mul(self.channels)?;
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
    pub fn nearest_zero_crossing(
        &self,
        SourceFrames(frame): SourceFrames,
        SourceFrames(within): SourceFrames,
    ) -> Option<SourceFrames> {
        let mixed = |frame: u64| self.mixed(SourceFrames(frame));
        let is_crossing = |boundary: u64| {
            let before = boundary.checked_sub(1).and_then(mixed);
            match (before, mixed(boundary)) {
                (Some(before), Some(after)) => before * after <= 0.0,
                _ => false,
            }
        };
        let nearest = (0..=within).find_map(|distance| {
            let earlier = frame.checked_sub(distance).filter(|&b| is_crossing(b));
            earlier.or_else(|| Some(frame + distance).filter(|&b| is_crossing(b)))
        });
        nearest.map(SourceFrames)
    }
}

/// The samples of `channel` of interleaved `samples` of `channels` channels, from frame
/// `start` up to `end`.
fn channel_of(
    samples: &[f32],
    channels: usize,
    channel: usize,
    start: usize,
    end: usize,
) -> Vec<f32> {
    samples[start * channels..end * channels]
        .iter()
        .skip(channel)
        .step_by(channels)
        .copied()
        .collect()
}

/// Hands `segment` of every channel of interleaved `samples` to `converter`, with the
/// frames `needed` around it.
fn hand_in(
    converter: &Converter,
    samples: &[f32],
    channels: usize,
    segment: (usize, usize),
    needed: (usize, usize),
    last: bool,
) {
    for channel in 0..channels {
        converter.push(Job {
            channel,
            segment,
            needed,
            input: channel_of(samples, channels, channel, needed.0, needed.1),
            last,
        });
    }
}

/// The fewest packets one thread decodes: fewer go to one thread, which saves starting
/// decoders for short files.
const MIN_CHUNK_PACKETS: usize = 256;

/// The packets before its own that a thread decoding a later chunk decodes and throws
/// away. A decoder's state reaches back one or two packets (an MP3's bit reservoir and
/// filter bank, the overlap of an MDCT), so after these its output is the same as a
/// decoder that started at the first packet.
const WARM_UP_PACKETS: usize = 8;

/// A chunk's channel count, `None` when it decoded nothing, and interleaved samples.
type DecodedChunk = (Option<usize>, Vec<f32>);

/// Decodes `packets` of a codec with `params`, split into consecutive chunks that decode
/// in parallel, and returns the channel count and the interleaved samples.
fn decode_packets(
    params: &AudioCodecParameters,
    packets: &[Packet],
) -> Result<(usize, Vec<f32>), DecodeError> {
    let threads = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(packets.len() / MIN_CHUNK_PACKETS)
        .max(1);
    let chunk = packets.len().div_ceil(threads).max(1);
    let decoded: Vec<Result<DecodedChunk, DecodeError>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..packets.len())
            .step_by(chunk)
            .map(|start| {
                let end = (start + chunk).min(packets.len());
                scope.spawn(move || decode_chunk(params, packets, start, end))
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("a decoding thread doesn't panic"))
            .collect()
    });
    let mut channels = None;
    let mut parts = Vec::with_capacity(decoded.len());
    for part in decoded {
        let (count, samples) = part?;
        if let Some(count) = count
            && *channels.get_or_insert(count) != count
        {
            return Err(DecodeError::Undecodable(
                "the channel count changes".to_owned(),
            ));
        }
        parts.push(samples);
    }
    let channels = channels.ok_or_else(|| DecodeError::Undecodable("no audio".to_owned()))?;
    Ok((channels, parts.concat()))
}

/// Decodes `packets[start..end]` with a decoder of its own, which first decodes and
/// throws away up to [`WARM_UP_PACKETS`] packets before `start`. Returns the channel
/// count, `None` when the chunk decoded nothing, and the interleaved samples.
fn decode_chunk(
    params: &AudioCodecParameters,
    packets: &[Packet],
    start: usize,
    end: usize,
) -> Result<DecodedChunk, DecodeError> {
    let undecodable = |err: SymphoniaError| DecodeError::Undecodable(err.to_string());
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(undecodable)?;
    let warm_up = start.saturating_sub(WARM_UP_PACKETS);
    let mut channels = None;
    let mut samples = Vec::new();
    let mut packet_samples = Vec::new();
    for (index, packet) in packets[warm_up..end].iter().enumerate() {
        let warming_up = warm_up + index < start;
        let decoded = match decoder.decode(packet) {
            Ok(decoded) => decoded,
            // The first packets of a warm-up may lack the data before them.
            Err(_) if warming_up => continue,
            Err(err) => return Err(undecodable(err)),
        };
        if warming_up {
            continue;
        }
        let count = decoded.spec().channels().count();
        check_channels(count)?;
        if *channels.get_or_insert(count) != count {
            return Err(DecodeError::Undecodable(
                "the channel count changes".to_owned(),
            ));
        }
        decoded.copy_to_vec_interleaved(&mut packet_samples);
        samples.extend_from_slice(&packet_samples);
    }
    Ok((channels, samples))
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
            frames: SourceFrames(frames),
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
