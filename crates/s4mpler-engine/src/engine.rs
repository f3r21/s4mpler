//! The real-time engine: 64 Pads and the Voices they start.

use std::time::Duration;

use crate::{PadId, Pads, SampleRate, TriggerMode, VoiceMode};

/// At most this many Voices sound at once.
pub const MAX_VOICES: usize = 64;
/// How long a stopped Voice takes to fade out: by Mono restart, a Choke Group or a
/// stop-Pad event.
const STOP_FADE: Duration = Duration::from_millis(2);

/// Why an [`Engine`] can't be built.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// A Chop must be converted to the engine rate before the engine gets it.
    #[error("the Chop of Pad {pad} is at {chop} Hz but the engine runs at {engine} Hz")]
    SampleRateMismatch { pad: PadId, chop: u32, engine: u32 },
}

/// What a Voice is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Playing at full level.
    Sounding,
    /// Falling to silence after a Gate Pad was released.
    Release,
    /// Fading out over [`STOP_FADE`] because it was stopped.
    Stopping,
}

/// One sounding instance of a Pad's Chop.
#[derive(Clone, Copy, Debug)]
struct Voice {
    pad: PadId,
    /// When the Voice started, in Voices started by the engine: lower is older.
    started: u64,
    /// The next frame of the Chop to play.
    position: usize,
    stage: Stage,
    /// The fall to silence the Voice is in, if any.
    fade: Option<Fade>,
}

/// A linear fall from a level to silence.
#[derive(Clone, Copy, Debug)]
struct Fade {
    from: f32,
    /// Frames from `from` to silence.
    length: usize,
    /// Frames of the fall played so far.
    elapsed: usize,
}

impl Fade {
    /// The level of the next frame; silence once the fall is over.
    fn gain(self) -> f32 {
        let remaining = self.length.saturating_sub(self.elapsed);
        self.from * remaining as f32 / self.length.max(1) as f32
    }
}

impl Voice {
    fn new(pad: PadId, started: u64) -> Self {
        Self {
            pad,
            started,
            position: 0,
            stage: Stage::Sounding,
            fade: None,
        }
    }

    /// The level of the next frame, from 0 to 1.
    fn gain(&self) -> f32 {
        self.fade.map_or(1.0, Fade::gain)
    }

    /// Makes the Voice fall linearly from its level to silence over `frames` frames,
    /// or ends it at once when `frames` is zero.
    fn fade_out(&mut self, frames: usize) {
        self.fade = Some(Fade {
            from: self.gain(),
            length: frames,
            elapsed: 0,
        });
    }
}

/// Plays the 64 Pads. Lives on the audio thread once built.
///
/// Every method but [`Engine::new`] runs on the audio thread and never allocates,
/// frees, locks or blocks (ADR-0005).
#[derive(Debug)]
pub struct Engine {
    sample_rate: SampleRate,
    pads: Pads,
    /// Free slots are `None`; the order of slots means nothing.
    voices: [Option<Voice>; MAX_VOICES],
    /// Voices started so far.
    started: u64,
}

impl Engine {
    /// An engine running at `sample_rate` playing `pads`, whose Chops must be at that
    /// rate.
    pub fn new(sample_rate: SampleRate, pads: Pads) -> Result<Self, EngineError> {
        for (pad, content) in pads.iter() {
            if let Some(chop) = &content.chop
                && chop.sample_rate() != sample_rate
            {
                return Err(EngineError::SampleRateMismatch {
                    pad,
                    chop: chop.sample_rate().hz(),
                    engine: sample_rate.hz(),
                });
            }
        }
        Ok(Self {
            sample_rate,
            pads,
            voices: [None; MAX_VOICES],
            started: 0,
        })
    }

    /// Starts a Voice of `pad` at the next frame [`Engine::process`] renders. A Pad
    /// without a Chop stays silent. When [`MAX_VOICES`] already sound, the oldest
    /// Voice in release or fading out or, if none is, the oldest Voice stops at once to
    /// make room.
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn press_pad(&mut self, pad: PadId) {
        real_time(|| {
            let settings = self.pads[pad].settings;
            if self.pads[pad].chop.is_none() {
                return;
            }
            if settings.voice_mode == VoiceMode::Mono {
                self.stop_voices(|voice, _| voice == pad);
            }
            if let Some(group) = settings.choke_group {
                self.stop_voices(|voice, pads| {
                    voice != pad && pads[voice].settings.choke_group == Some(group)
                });
            }
            let slot = self.free_slot();
            self.voices[slot] = Some(Voice::new(pad, self.started));
            self.started += 1;
        });
    }

    /// Starts the release stage of the sounding Voices of `pad` if it is a Gate Pad.
    /// Releasing a One-shot Pad has no effect.
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn release_pad(&mut self, pad: PadId) {
        real_time(|| {
            let settings = self.pads[pad].settings;
            if settings.trigger_mode != TriggerMode::Gate {
                return;
            }
            let frames = self.frames_in(settings.release);
            for voice in self.voices.iter_mut().flatten() {
                if voice.pad == pad && voice.stage == Stage::Sounding {
                    voice.stage = Stage::Release;
                    voice.fade_out(frames);
                }
            }
        });
    }

    /// Fades out every Voice of `pad` within 2 ms.
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn stop_pad(&mut self, pad: PadId) {
        real_time(|| self.stop_voices(|voice, _| voice == pad));
    }

    /// Renders the next `out.len()` frames into `out`.
    #[cfg_attr(s4mpler_rtsan, sanitize(realtime = "nonblocking"))]
    pub fn process(&mut self, out: &mut [[f32; 2]]) {
        real_time(|| {
            out.fill([0.0, 0.0]);
            for slot in &mut self.voices {
                let Some(voice) = slot else { continue };
                let Some(chop) = &self.pads[voice.pad].chop else {
                    *slot = None;
                    continue;
                };
                let chop = chop.frames();
                for frame in out.iter_mut() {
                    let Some(&[left, right]) = chop.get(voice.position) else {
                        *slot = None;
                        break;
                    };
                    if voice.fade.is_some_and(|fade| fade.elapsed >= fade.length) {
                        *slot = None;
                        break;
                    }
                    let gain = voice.gain();
                    frame[0] += left * gain;
                    frame[1] += right * gain;
                    voice.position += 1;
                    if let Some(fade) = &mut voice.fade {
                        fade.elapsed += 1;
                    }
                }
            }
        });
    }
}

impl Engine {
    /// The index of a free Voice slot, stopping a Voice to free one if needed.
    fn free_slot(&self) -> usize {
        let oldest = |in_release: bool| {
            self.voices
                .iter()
                .enumerate()
                .filter_map(|(slot, voice)| Some((slot, (*voice)?)))
                .filter(|(_, voice)| !in_release || voice.stage != Stage::Sounding)
                .min_by_key(|(_, voice)| voice.started)
                .map(|(slot, _)| slot)
        };
        self.voices
            .iter()
            .position(Option::is_none)
            .or_else(|| oldest(true))
            .or_else(|| oldest(false))
            .expect("with every slot taken, some Voice is the oldest")
    }

    /// Fades out, over [`STOP_FADE`], every Voice not already stopping whose Pad
    /// `stops` accepts, given the Pads.
    fn stop_voices(&mut self, stops: impl Fn(PadId, &Pads) -> bool) {
        let frames = self.frames_in(STOP_FADE).max(1);
        for voice in self.voices.iter_mut().flatten() {
            if voice.stage != Stage::Stopping && stops(voice.pad, &self.pads) {
                voice.stage = Stage::Stopping;
                voice.fade_out(frames);
            }
        }
    }

    /// `duration` in whole frames at the engine rate, rounded down.
    fn frames_in(&self, duration: Duration) -> usize {
        (duration.as_secs_f64() * f64::from(self.sample_rate.hz())) as usize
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
