//! Offline render: the engine driven by timed events instead of a device.

use crate::{Engine, EngineError, FrameCount, OutputFrame, SampleRate, StereoBuffer};

/// Something that happens to the Pad at a given output frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadEvent {
    /// The Pad is pressed: a Voice starts at `at`.
    Press { at: OutputFrame },
}

impl PadEvent {
    fn at(self) -> OutputFrame {
        match self {
            Self::Press { at } => at,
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

/// Renders `length` frames of the Pad holding the Chop `chop`, with `events` applied at their
/// frames, through the same processing as the audio device.
///
/// Events may come in any order.
///
/// # Panics
///
/// If `settings.buffer_size` is zero.
pub fn render_offline(
    settings: RenderSettings,
    chop: &StereoBuffer,
    events: &[PadEvent],
) -> Result<StereoBuffer, EngineError> {
    let (FrameCount(buffer_size), FrameCount(length)) = (settings.buffer_size, settings.length);
    assert!(buffer_size > 0, "buffer size must not be zero");
    let mut engine = Engine::new(settings.sample_rate, chop.clone())?;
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
                PadEvent::Press { .. } => engine.press_pad(),
            }
        }
        engine.process(&mut buffer[done..]);
    }
    Ok(StereoBuffer::new(settings.sample_rate, out))
}
