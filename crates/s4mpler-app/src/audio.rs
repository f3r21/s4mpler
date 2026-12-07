//! The audio output: the engine running in a cpal output stream.

use anyhow::Context as _;
use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};
use s4mpler_engine::{Engine, SampleRate, StereoBuffer};

/// The rate the app prefers; the test sound is at this rate.
const PREFERRED_SAMPLE_RATE: SampleRate = SampleRate::from_hz(48_000);
/// Frames per buffer the app prefers, the default of NFR-1.
const PREFERRED_BUFFER_FRAMES: u32 = 128;
const CHANNELS: u16 = 2;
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
    /// Starts the engine, its Pad holding the Chop `chop`, on `host`'s default output device, at a
    /// configuration the device supports (see [`stream_config`]).
    pub fn open(host: &cpal::Host, chop: StereoBuffer) -> anyhow::Result<Self> {
        let device = host
            .default_output_device()
            .context("there is no output device")?;
        let config = stream_config(&device)?;
        let described = format!(
            "{device} at {} Hz, stereo, buffer {:?}",
            config.sample_rate, config.buffer_size
        );
        tracing::info!("opening {described}");
        // The Chop is converted to the device's rate here, off the audio thread.
        let sample_rate = SampleRate::from_hz(config.sample_rate);
        let mut engine = Engine::new(sample_rate, chop.converted_to(sample_rate))?;
        let (commands, mut queue) = rtrb::RingBuffer::new(COMMAND_QUEUE_CAPACITY);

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
            .with_context(|| format!("open {described}"))?;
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

/// A stereo `f32` configuration `device` supports: 48 kHz when offered, otherwise the
/// device's default rate; buffers of 128 frames, or the nearest size the device
/// allows, or the device's default when it doesn't say.
fn stream_config(device: &cpal::Device) -> anyhow::Result<cpal::StreamConfig> {
    let ranges: Vec<_> = device
        .supported_output_configs()
        .with_context(|| format!("list the configurations of {device}"))?
        .filter(|range| {
            range.channels() == CHANNELS && range.sample_format() == cpal::SampleFormat::F32
        })
        .collect();
    let find = |rate| ranges.iter().find(|range| range.contains_rate(rate));
    let (sample_rate, range) = match find(PREFERRED_SAMPLE_RATE.hz()) {
        Some(range) => (PREFERRED_SAMPLE_RATE.hz(), range),
        None => {
            let rate = device
                .default_output_config()
                .with_context(|| format!("read the default configuration of {device}"))?
                .sample_rate();
            let range = find(rate)
                .with_context(|| format!("{device} offers no stereo f32 output at {rate} Hz"))?;
            (rate, range)
        }
    };
    let buffer_size = match *range.buffer_size() {
        cpal::SupportedBufferSize::Range { min, max } => {
            cpal::BufferSize::Fixed(PREFERRED_BUFFER_FRAMES.clamp(min, max))
        }
        cpal::SupportedBufferSize::Unknown => cpal::BufferSize::Default,
    };
    Ok(cpal::StreamConfig {
        channels: CHANNELS,
        sample_rate,
        buffer_size,
    })
}
