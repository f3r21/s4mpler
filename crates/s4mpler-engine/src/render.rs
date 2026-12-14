//! Offline render: the engine driven by timed events instead of a device.

use crate::{Engine, EngineError, FrameCount, OutputFrame, PadId, Pads, SampleRate, StereoBuffer};

/// Something that happens to a Pad at a given output frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadEvent {
    /// `pad` is pressed: a Voice of it starts at `at`.
    Press { pad: PadId, at: OutputFrame },
    /// `pad` is released at `at`: its Voices enter release if it is a Gate Pad.
    Release { pad: PadId, at: OutputFrame },
    /// `pad` is stopped at `at`: every Voice of it fades out within 2 ms.
    Stop { pad: PadId, at: OutputFrame },
}

impl PadEvent {
    fn at(self) -> OutputFrame {
        match self {
            Self::Press { at, .. } | Self::Release { at, .. } | Self::Stop { at, .. } => at,
        }
    }
}

/// How an offline render runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderSettings {
    /// The rate the engine runs at.
    pub sample_rate: SampleRate,
    /// Frames per call to the engine, as an audio device would ask for them.
    pub buffer_size: FrameCount,
    /// Frames to render in total.
    pub length: FrameCount,
}

/// Renders `length` frames of `pads`, with `events` applied at their frames, through the
/// same processing as the audio device.
///
/// Events may come in any order.
///
/// # Panics
///
/// If `settings.buffer_size` is zero.
pub fn render_offline(
    settings: RenderSettings,
    pads: &Pads,
    events: &[PadEvent],
) -> Result<StereoBuffer, EngineError> {
    let (FrameCount(buffer_size), FrameCount(length)) = (settings.buffer_size, settings.length);
    assert!(buffer_size > 0, "buffer size must not be zero");
    let mut engine = Engine::new(settings.sample_rate, pads.clone())?;
    let mut events = events.to_vec();
    events.sort_by_key(|event| event.at());
    let mut events = events.into_iter().peekable();

    let mut out = vec![[0.0; 2]; length];
    for (index, buffer) in out.chunks_mut(buffer_size).enumerate() {
        let buffer_start = (index * buffer_size) as u64;
        // Events are sorted, so each one falls at or after `done` in this buffer.
        let mut done = 0;
        while let Some(event) = events.next_if(|e| e.at().0 < buffer_start + buffer.len() as u64) {
            let offset = (event.at().0 - buffer_start) as usize;
            engine.process(&mut buffer[done..offset]);
            done = offset;
            match event {
                PadEvent::Press { pad, .. } => engine.press_pad(pad),
                PadEvent::Release { pad, .. } => engine.release_pad(pad),
                PadEvent::Stop { pad, .. } => engine.stop_pad(pad),
            }
        }
        engine.process(&mut buffer[done..]);
    }
    Ok(StereoBuffer::new(settings.sample_rate, out))
}
