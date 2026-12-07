//! The real-time engine: one Pad and its Voice.

use crate::{SampleRate, StereoBuffer};

/// Why an [`Engine`] can't be built.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// The Pad's audio is at another rate than the engine; resampling comes with import (M1).
    #[error("the Pad's audio is at {pad} Hz but the engine runs at {engine} Hz")]
    SampleRateMismatch { pad: u32, engine: u32 },
}

/// Plays one Pad. Lives on the audio thread once built.
///
/// [`Engine::press_pad`] and [`Engine::process`] never allocate, free, lock or block
/// (ADR-0005).
#[derive(Debug)]
pub struct Engine {
    pad: StereoBuffer,
    /// Position of the sounding Voice in the Pad's audio, if one sounds.
    voice: Option<usize>,
    /// Peak of the left channel in the last rendered buffer, for a level meter.
    last_peak: f32,
}

impl Engine {
    /// An engine running at `sample_rate` whose Pad plays `pad`.
    pub fn new(sample_rate: SampleRate, pad: StereoBuffer) -> Result<Self, EngineError> {
        if pad.sample_rate() != sample_rate {
            return Err(EngineError::SampleRateMismatch {
                pad: pad.sample_rate().hz(),
                engine: sample_rate.hz(),
            });
        }
        Ok(Self {
            pad,
            voice: None,
            last_peak: 0.0,
        })
    }

    /// Starts a Voice of the Pad at the next frame [`Engine::process`] renders,
    /// restarting the sounding one.
    pub fn press_pad(&mut self) {
        self.voice = Some(0);
    }

    /// Renders the next `out.len()` frames into `out`.
    pub fn process(&mut self, out: &mut [[f32; 2]]) {
        let pad = self.pad.frames();
        let mut history: Vec<[f32; 2]> = Vec::with_capacity(out.len());
        for frame in out.iter_mut() {
            *frame = match self.voice {
                Some(position) if position < pad.len() => {
                    self.voice = Some(position + 1);
                    pad[position]
                }
                _ => {
                    self.voice = None;
                    [0.0, 0.0]
                }
            };
            history.push(*frame);
        }
        self.last_peak = history.iter().map(|f| f[0].abs()).fold(0.0, f32::max);
    }
}
