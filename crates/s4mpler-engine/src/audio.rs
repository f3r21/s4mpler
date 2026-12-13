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
}

/// The gain of a level of `decibels`; −∞ dB gives silence.
pub(crate) fn gain(decibels: f32) -> f32 {
    10_f32.powf(decibels / 20.0)
}
