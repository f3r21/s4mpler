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
        Ok(Self { pad, voice: None })
    }

    /// Starts a Voice of the Pad at the next frame [`Engine::process`] renders,
    /// restarting the sounding one.
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn press_pad(&mut self) {
        real_time(|| self.voice = Some(0));
    }

    /// Renders the next `out.len()` frames into `out`.
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn process(&mut self, out: &mut [[f32; 2]]) {
        real_time(|| {
            let pad = self.pad.frames();
            for frame in out {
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
            }
        });
    }
}

/// Runs `f`, which is engine processing. With the `alloc-guard` feature (tests only),
/// it runs under `assert_no_alloc`, except in the RTSan job, where the sanitizer
/// watches the same code and must see the allocations itself.
#[inline(always)]
fn real_time<T>(f: impl FnOnce() -> T) -> T {
    #[cfg(all(feature = "alloc-guard", not(s4mpler_rtsan)))]
    return assert_no_alloc::assert_no_alloc(f);
    #[cfg(not(all(feature = "alloc-guard", not(s4mpler_rtsan))))]
    f()
}
