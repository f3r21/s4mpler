//! The audio output: the engine running in a cpal output stream.

use anyhow::Context as _;
use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};
use cpal::{FromSample, SampleFormat, SizedSample};
use s4mpler_engine::{Engine, PadId, Pads, SampleRate};

/// The rate the app prefers; the test sound is at this rate.
const PREFERRED_SAMPLE_RATE: SampleRate = SampleRate::from_hz(48_000);
/// Frames per buffer the app prefers, the default of NFR-1.
const PREFERRED_BUFFER_FRAMES: u32 = 128;
/// The channel count the engine renders; devices with others get a converted copy.
const ENGINE_CHANNELS: u16 = 2;
/// Commands waiting for the audio thread; a full queue drops new ones.
const COMMAND_QUEUE_CAPACITY: usize = 64;
/// Stream errors waiting to be logged; a full queue drops new ones.
const ERROR_QUEUE_CAPACITY: usize = 64;
/// Frames the engine renders per step of the audio callback, into a buffer on the
/// stack; a longer device buffer takes several steps.
const RENDER_STEP_FRAMES: usize = 256;

/// What the UI asks of the engine, sent through a lock-free queue (ADR-0005).
#[derive(Clone, Copy, Debug)]
pub enum PadCommand {
    /// Starts a Voice of the Pad.
    Press(PadId),
    /// Starts the release of the Pad's Voices if it is a Gate Pad.
    Release(PadId),
    /// Fades out every Voice of the Pad within 2 ms.
    Stop(PadId),
}

/// A playing output stream, the queue that sends commands to its engine and the
/// queue its errors come back through.
pub struct AudioOutput {
    commands: rtrb::Producer<PadCommand>,
    errors: rtrb::Consumer<cpal::Error>,
    sample_rate: SampleRate,
    _stream: cpal::Stream,
}

impl AudioOutput {
    /// Starts the engine playing `pads` on `host`'s default output device, at a
    /// configuration the device supports (see [`stream_config`]).
    pub fn open(host: &cpal::Host, pads: &Pads) -> anyhow::Result<Self> {
        let device = host
            .default_output_device()
            .context("there is no output device")?;
        let (config, sample_format) = stream_config(&device)?;
        let described = format!(
            "{device} at {} Hz, {} channel(s) of {sample_format}, buffer {:?}",
            config.sample_rate, config.channels, config.buffer_size
        );
        tracing::info!("opening {described}");
        // The Chops are converted to the device's rate here, off the audio thread.
        let sample_rate = SampleRate::from_hz(config.sample_rate);
        let mut pads = pads.clone();
        for pad in PadId::all() {
            if let Some(chop) = &mut pads[pad].chop {
                *chop = chop.converted_to(sample_rate);
            }
        }
        let engine = Engine::new(sample_rate, pads)?;
        let (commands, queue) = rtrb::RingBuffer::new(COMMAND_QUEUE_CAPACITY);
        let renderer = Renderer {
            engine,
            commands: queue,
            channels: usize::from(config.channels),
        };
        let (errors_in, errors) = rtrb::RingBuffer::new(ERROR_QUEUE_CAPACITY);

        let stream = match sample_format {
            SampleFormat::I8 => build_stream::<i8>(&device, config, renderer, errors_in),
            SampleFormat::I16 => build_stream::<i16>(&device, config, renderer, errors_in),
            SampleFormat::I32 => build_stream::<i32>(&device, config, renderer, errors_in),
            SampleFormat::I64 => build_stream::<i64>(&device, config, renderer, errors_in),
            SampleFormat::U8 => build_stream::<u8>(&device, config, renderer, errors_in),
            SampleFormat::U16 => build_stream::<u16>(&device, config, renderer, errors_in),
            SampleFormat::U32 => build_stream::<u32>(&device, config, renderer, errors_in),
            SampleFormat::U64 => build_stream::<u64>(&device, config, renderer, errors_in),
            SampleFormat::F32 => build_stream::<f32>(&device, config, renderer, errors_in),
            SampleFormat::F64 => build_stream::<f64>(&device, config, renderer, errors_in),
            other => anyhow::bail!("stream_config chose {other}, which it never offers"),
        }
        .with_context(|| format!("open {described}"))?;
        stream.play().context("start the audio output")?;
        Ok(Self {
            commands,
            errors,
            sample_rate,
            _stream: stream,
        })
    }

    /// The rate the engine renders at: the device's.
    pub fn sample_rate(&self) -> SampleRate {
        self.sample_rate
    }

    /// Sends `command` to the engine, which applies it before the next buffer it
    /// renders.
    pub fn send(&mut self, command: PadCommand) {
        if self.commands.push(command).is_err() {
            tracing::warn!("engine command queue full; {command:?} dropped");
        }
    }

    /// Logs the errors the stream reported since the last call. Call it from the UI
    /// thread: cpal may report errors on the audio thread, which must not log.
    pub fn log_errors(&mut self) {
        while let Ok(err) = self.errors.pop() {
            tracing::error!("audio output failed: {err}");
        }
    }
}

fn build_stream<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut renderer: Renderer,
    mut errors: rtrb::Producer<cpal::Error>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| renderer.render(data),
        // cpal's CoreAudio host can call this on the audio thread (a processor
        // overload, a failed timestamp), so it only queues the error for
        // `AudioOutput::log_errors` (ADR-0005).
        move |err| {
            let _ = errors.push(err);
        },
        None,
    )
}

/// The engine as the audio callback drives it, with the commands for it and the
/// device's channel count.
struct Renderer {
    engine: Engine,
    commands: rtrb::Consumer<PadCommand>,
    channels: usize,
}

impl Renderer {
    /// Fills `data`, interleaved frames of `self.channels` samples, with the engine's
    /// output. A mono device gets the mean of left and right; a device with more than
    /// two channels gets left and right on its first two and silence on the others.
    ///
    /// Runs on the audio thread: no allocation, lock, I/O or logging (ADR-0005).
    fn render<T: SizedSample + FromSample<f32>>(&mut self, data: &mut [T]) {
        while let Ok(command) = self.commands.pop() {
            match command {
                PadCommand::Press(pad) => self.engine.press_pad(pad),
                PadCommand::Release(pad) => self.engine.release_pad(pad),
                PadCommand::Stop(pad) => self.engine.stop_pad(pad),
            }
        }
        let mut stereo = [[0.0_f32; 2]; RENDER_STEP_FRAMES];
        for out in data.chunks_mut(RENDER_STEP_FRAMES * self.channels) {
            let stereo = &mut stereo[..out.len() / self.channels];
            self.engine.process(stereo);
            for (frame, &[left, right]) in out.chunks_exact_mut(self.channels).zip(&*stereo) {
                match frame {
                    [mono] => *mono = to_sample((left + right) * 0.5),
                    [first, second, others @ ..] => {
                        *first = to_sample(left);
                        *second = to_sample(right);
                        others.fill(T::EQUILIBRIUM);
                    }
                    [] => {}
                }
            }
        }
    }
}

/// `sample` in the device's format, clipped to full scale first so integer formats
/// saturate instead of wrapping.
fn to_sample<T: FromSample<f32>>(sample: f32) -> T {
    T::from_sample_(sample.clamp(-1.0, 1.0))
}

/// Whether the app can write `format`: every PCM format cpal offers whose conversion
/// from `f32` saturates.
fn is_writable(format: SampleFormat) -> bool {
    use SampleFormat::*;
    matches!(
        format,
        I8 | I16 | I32 | I64 | U8 | U16 | U32 | U64 | F32 | F64
    )
}

/// A configuration `device` supports, and its sample format: 48 kHz when offered,
/// otherwise the device's default rate; stereo `f32` when offered at that rate,
/// otherwise the closest the device has (stereo first, then `f32`); buffers of 128
/// frames, or the nearest size the device allows, or the device's default when it
/// doesn't say.
fn stream_config(
    device: &cpal::Device,
) -> anyhow::Result<(cpal::StreamConfig, cpal::SampleFormat)> {
    let ranges: Vec<_> = device
        .supported_output_configs()
        .with_context(|| format!("list the configurations of {device}"))?
        .filter(|range| range.channels() > 0 && is_writable(range.sample_format()))
        .collect();
    let best = |rate| {
        ranges
            .iter()
            .filter(|range| range.contains_rate(rate))
            .max_by_key(|range| {
                (
                    range.channels() == ENGINE_CHANNELS,
                    range.sample_format() == SampleFormat::F32,
                )
            })
    };
    let (sample_rate, range) = match best(PREFERRED_SAMPLE_RATE.hz()) {
        Some(range) => (PREFERRED_SAMPLE_RATE.hz(), range),
        None => {
            let rate = device
                .default_output_config()
                .with_context(|| format!("read the default configuration of {device}"))?
                .sample_rate();
            let range = best(rate)
                .with_context(|| format!("{device} offers no PCM output at {rate} Hz"))?;
            (rate, range)
        }
    };
    let buffer_size = match *range.buffer_size() {
        cpal::SupportedBufferSize::Range { min, max } => {
            cpal::BufferSize::Fixed(PREFERRED_BUFFER_FRAMES.clamp(min, max))
        }
        cpal::SupportedBufferSize::Unknown => cpal::BufferSize::Default,
    };
    let config = cpal::StreamConfig {
        channels: range.channels(),
        sample_rate,
        buffer_size,
    };
    Ok((config, range.sample_format()))
}
