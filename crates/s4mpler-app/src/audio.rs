//! The audio output: the engine running in a cpal output stream.

use anyhow::Context as _;
use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};
use s4mpler_engine::{Engine, SampleRate, StereoBuffer};

/// The rate the app asks the output device for; the test sound is at this rate.
const SAMPLE_RATE: u32 = 48_000;
/// Frames per buffer, the default of NFR-1.
const BUFFER_FRAMES: u32 = 128;
/// Commands waiting for the audio thread; a full queue drops new presses.
const COMMAND_QUEUE_CAPACITY: usize = 64;

/// What the UI asks of the engine, sent through a lock-free queue (ADR-0005).
enum EngineCommand {
    PressPad,
}

/// A playing output stream and the queue that sends commands to its engine.
pub struct AudioOutput {
    commands: rtrb::Producer<EngineCommand>,
    _stream: cpal::Stream,
}

impl AudioOutput {
    /// Starts the engine, playing `pad`, on `host`'s default output device.
    pub fn open(host: &cpal::Host, pad: StereoBuffer) -> anyhow::Result<Self> {
        let device = host
            .default_output_device()
            .context("there is no output device")?;
        let mut engine = Engine::new(SampleRate::from_hz(SAMPLE_RATE), pad)?;
        let (commands, mut queue) = rtrb::RingBuffer::new(COMMAND_QUEUE_CAPACITY);
        let config = cpal::StreamConfig {
            channels: 2,
            sample_rate: SAMPLE_RATE,
            buffer_size: cpal::BufferSize::Fixed(BUFFER_FRAMES),
        };

        // Runs on the audio thread: no allocation, lock, I/O or logging (ADR-0005).
        let process = move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
            while let Ok(command) = queue.pop() {
                match command {
                    EngineCommand::PressPad => engine.press_pad(),
                }
            }
            let (frames, _) = data.as_chunks_mut::<2>();
            engine.process(frames);
        };
        let stream = device
            .build_output_stream(
                config,
                process,
                |err| tracing::error!("audio output failed: {err}"),
                None,
            )
            .with_context(|| format!("open {device} at {SAMPLE_RATE} Hz, stereo"))?;
        stream.play().context("start the audio output")?;
        Ok(Self {
            commands,
            _stream: stream,
        })
    }

    /// Starts a Voice of the Pad in the next buffer the engine renders.
    pub fn press_pad(&mut self) {
        if self.commands.push(EngineCommand::PressPad).is_err() {
            tracing::warn!("engine command queue full; Pad press dropped");
        }
    }
}
