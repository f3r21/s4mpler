//! Audio buffers and the units that describe them.

/// A sample rate in hertz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SampleRate(u32);

impl SampleRate {
    /// A sample rate of `hz` frames per second.
    pub const fn from_hz(hz: u32) -> Self {
        Self(hz)
    }

    /// Frames per second.
    pub const fn hz(self) -> u32 {
        self.0
    }
}

/// A position in the engine's output, in frames since rendering started.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OutputFrame(pub u64);

/// A number of frames: a buffer size or a length of audio.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FrameCount(pub usize);

/// Stereo audio in memory: frames of `[left, right]` 32-bit float samples.
#[derive(Clone, Debug, PartialEq)]
pub struct StereoBuffer {
    sample_rate: SampleRate,
    frames: Vec<[f32; 2]>,
}

impl StereoBuffer {
    /// Audio at `sample_rate` made of `frames`.
    pub fn new(sample_rate: SampleRate, frames: Vec<[f32; 2]>) -> Self {
        Self {
            sample_rate,
            frames,
        }
    }

    /// The sample rate the frames are meant to be played at.
    pub fn sample_rate(&self) -> SampleRate {
        self.sample_rate
    }

    /// The frames, `[left, right]` each.
    pub fn frames(&self) -> &[[f32; 2]] {
        &self.frames
    }

    /// The same audio at `sample_rate`: same pitch and length, by linear interpolation.
    ///
    /// Allocates; never call it from engine processing (ADR-0005). Good enough for the
    /// test sound; Source import brings proper sample-rate conversion (M1).
    pub fn converted_to(&self, sample_rate: SampleRate) -> StereoBuffer {
        let (from, to) = (
            u64::from(self.sample_rate.hz()),
            u64::from(sample_rate.hz()),
        );
        if from == to || self.frames.is_empty() {
            return StereoBuffer::new(sample_rate, self.frames.clone());
        }
        let length = (self.frames.len() as u64 * to + to / 2) / from;
        let frames = (0..length)
            .map(|n| {
                // Output frame `n` sits at source position `n * from / to`.
                let position = n * from;
                let index = (position / to) as usize;
                let fraction = (position % to) as f32 / to as f32;
                let current = self.frames[index];
                let next = self.frames.get(index + 1).copied().unwrap_or(current);
                [0, 1]
                    .map(|channel| current[channel] + (next[channel] - current[channel]) * fraction)
            })
            .collect();
        StereoBuffer::new(sample_rate, frames)
    }
}
