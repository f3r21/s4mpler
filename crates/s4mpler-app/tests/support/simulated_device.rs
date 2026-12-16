//! A cpal output device that renders only when a test asks, and keeps what it played.
//!
//! The app opens it like any device through the custom cpal host from [`SimulatedDevice::host`].
//! It offers one channel count and sample format, a range of sample rates and a range of
//! buffer sizes: by default stereo `f32` at 48 kHz in buffers of [`BUFFER_FRAMES`], or what
//! [`SimulatedDevice::offering`], [`SimulatedDevice::offering_format`] or
//! [`SimulatedDevice::named`] sets. [`SimulatedDevice::host_of`] puts several devices on
//! one host.
//!
//! The device runs the app's audio callbacks, and none of its own code, under
//! `assert_no_alloc` (ADR-0005): with the allocator of the test support, an allocation or
//! a free inside one aborts the test binary.

// The `unsafe` rule of `CONTRIBUTING.md` allows it in audio-device glue.
#![allow(unsafe_code)]

use std::{
    fmt,
    hash::{Hash, Hasher},
    ops::RangeInclusive,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use cpal::{
    Data, DeviceDescription, DeviceDescriptionBuilder, DeviceId, Error, ErrorKind, FrameCount,
    InputCallbackInfo, OutputCallbackInfo, OutputStreamTimestamp, SampleFormat, SizedSample,
    StreamConfig, StreamInstant, SupportedBufferSize, SupportedStreamConfig,
    SupportedStreamConfigRange,
    platform::CustomHost,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

/// Frames per buffer the default simulated device asks for.
pub const BUFFER_FRAMES: usize = 128;
const BUFFER_FRAME_COUNT: FrameCount = BUFFER_FRAMES as FrameCount;
const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
const NAME: &str = "Simulated output";

type OutputCallback = Box<dyn FnMut(&mut Data, &OutputCallbackInfo) + Send>;
type ErrorCallback = Box<dyn FnMut(Error) + Send>;

/// The output stream built on the device: its data and error callbacks, its frames per
/// buffer, its sample rate, and which of the streams built on the device it is.
struct OpenStream {
    callback: OutputCallback,
    error_callback: ErrorCallback,
    buffer_frames: usize,
    sample_rate: u32,
    generation: u64,
}

struct Shared {
    name: String,
    channels: u16,
    sample_format: SampleFormat,
    /// Sample rates the device accepts; the first is its default.
    sample_rates: RangeInclusive<u32>,
    /// Buffer sizes the device accepts; the first is its default.
    buffer_frames: RangeInclusive<FrameCount>,
    /// The latest stream built on the device; building another replaces it.
    stream: Mutex<Option<OpenStream>>,
    streams_built: AtomicU64,
    playing: AtomicBool,
    frames_rendered: Mutex<u64>,
    /// Frames of time that passed on the device's clock since its last buffer.
    frames_since_buffer: Mutex<u64>,
    /// Frames between a buffer being asked for and being heard.
    output_latency: AtomicU64,
}

/// The simulated output device. Clones share the same device.
#[derive(Clone)]
pub struct SimulatedDevice(Arc<Shared>);

impl SimulatedDevice {
    /// A device offering stereo `f32` at 48 kHz in buffers of [`BUFFER_FRAMES`].
    pub fn new() -> Self {
        Self::offering(SAMPLE_RATE, BUFFER_FRAME_COUNT..=BUFFER_FRAME_COUNT)
    }

    /// A device offering only stereo `f32` at `sample_rate` and buffers of
    /// `buffer_frames`, whose default buffer is the smallest of them.
    pub fn offering(sample_rate: u32, buffer_frames: RangeInclusive<FrameCount>) -> Self {
        Self::named(NAME, sample_rate..=sample_rate, buffer_frames)
    }

    /// A device called `name` offering only stereo `f32` at `sample_rates` and buffers of
    /// `buffer_frames`, whose defaults are the lowest of each.
    pub fn named(
        name: &str,
        sample_rates: RangeInclusive<u32>,
        buffer_frames: RangeInclusive<FrameCount>,
    ) -> Self {
        Self::with(
            name,
            CHANNELS,
            SampleFormat::F32,
            sample_rates,
            buffer_frames,
        )
    }

    /// A device offering only `channels` channels of `sample_format` samples, at 48 kHz
    /// in buffers of [`BUFFER_FRAMES`].
    pub fn offering_format(channels: u16, sample_format: SampleFormat) -> Self {
        Self::with(
            NAME,
            channels,
            sample_format,
            SAMPLE_RATE..=SAMPLE_RATE,
            BUFFER_FRAME_COUNT..=BUFFER_FRAME_COUNT,
        )
    }

    fn with(
        name: &str,
        channels: u16,
        sample_format: SampleFormat,
        sample_rates: RangeInclusive<u32>,
        buffer_frames: RangeInclusive<FrameCount>,
    ) -> Self {
        Self(Arc::new(Shared {
            name: name.to_owned(),
            channels,
            sample_format,
            sample_rates,
            buffer_frames,
            stream: Mutex::new(None),
            streams_built: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            frames_rendered: Mutex::new(0),
            frames_since_buffer: Mutex::new(0),
            output_latency: AtomicU64::new(0),
        }))
    }

    /// A cpal host whose only device, and default output device, is this one.
    pub fn host(&self) -> cpal::Host {
        Self::host_of(std::slice::from_ref(self))
    }

    /// A cpal host with `devices`, whose default output device is the first.
    pub fn host_of(devices: &[SimulatedDevice]) -> cpal::Host {
        cpal::Host::from(CustomHost::from_host(SimulatedHost(devices.to_vec())))
    }

    /// Whether a stream built on the device is playing.
    pub fn is_playing(&self) -> bool {
        self.0.playing.load(Ordering::SeqCst)
    }

    /// Lets `frames` frames of time pass on the device's clock without a buffer, as
    /// between two callbacks of a real device: the stream's `now` moves on, the next
    /// buffer is still asked for where the last one ended.
    pub fn let_time_pass(&self, frames: u64) {
        *self.0.frames_since_buffer.lock().expect("clock lock") += frames;
    }

    /// Makes every buffer asked for from now on be heard `frames` frames later, as on a real
    /// device; without it, a buffer is heard as it is asked for.
    pub fn set_output_latency(&self, frames: u64) {
        self.0.output_latency.store(frames, Ordering::SeqCst);
    }

    /// How many output streams have been built on the device.
    pub fn streams_built(&self) -> u64 {
        self.0.streams_built.load(Ordering::SeqCst)
    }

    /// Asks the app's stream for one buffer, as the device's audio thread would,
    /// and returns the stereo frames it played.
    ///
    /// # Panics
    ///
    /// If the device isn't stereo `f32`, no stream was built on it or the stream
    /// isn't playing.
    pub fn render_buffer(&self) -> Vec<[f32; 2]> {
        assert_eq!(self.0.channels, CHANNELS, "the device is stereo");
        self.render_samples::<f32>().as_chunks::<2>().0.to_vec()
    }

    /// Asks the app's stream for one buffer, as the device's audio thread would,
    /// and returns the interleaved samples it played.
    ///
    /// # Panics
    ///
    /// If `T` isn't the device's sample format, no stream was built on the device or
    /// the stream isn't playing.
    pub fn render_samples<T: SizedSample>(&self) -> Vec<T> {
        self.render_frames(None)
    }

    /// Asks the app's stream for a buffer of no frames, as the device's audio thread may: the
    /// app applies what it was sent, and renders nothing.
    ///
    /// # Panics
    ///
    /// If the device isn't `f32`, no stream was built on it or the stream isn't playing.
    pub fn render_empty_buffer(&self) {
        self.render_frames::<f32>(Some(0));
    }

    /// Asks the app's stream for a buffer of `frames`, or of the stream's buffer size when it
    /// is `None`, and returns the interleaved samples it played.
    fn render_frames<T: SizedSample>(&self, frames: Option<usize>) -> Vec<T> {
        assert_eq!(
            T::FORMAT,
            self.0.sample_format,
            "the device's sample format"
        );
        assert!(self.is_playing(), "the app's output stream isn't playing");
        let mut stream = self.0.stream.lock().expect("stream lock");
        let OpenStream {
            callback,
            buffer_frames,
            sample_rate,
            ..
        } = stream
            .as_mut()
            .expect("the app built no output stream on the simulated device");
        let buffer_frames = frames.unwrap_or(*buffer_frames);
        let sample_rate = *sample_rate;

        let mut samples = vec![T::EQUILIBRIUM; buffer_frames * usize::from(self.0.channels)];
        // SAFETY: `samples` holds `samples.len()` initialised values of `T`, whose format
        // is `T::FORMAT`, outlives `data`, and is not accessed while `data` exists.
        let mut data =
            unsafe { Data::from_parts(samples.as_mut_ptr().cast(), samples.len(), T::FORMAT) };
        let mut frames_rendered = self.0.frames_rendered.lock().expect("frame count lock");
        let now = instant_at(*frames_rendered, sample_rate);
        let timestamp = OutputStreamTimestamp {
            callback: now,
            playback: instant_at(
                *frames_rendered + self.0.output_latency.load(Ordering::SeqCst),
                sample_rate,
            ),
        };
        let info = OutputCallbackInfo::new(timestamp);
        assert_no_alloc::assert_no_alloc(|| callback(&mut data, &info));
        *frames_rendered += buffer_frames as u64;
        *self.0.frames_since_buffer.lock().expect("clock lock") = 0;

        samples
    }

    /// Reports `error` to the app's stream through its error callback, as the device's
    /// audio thread would.
    ///
    /// # Panics
    ///
    /// If no stream was built on the device.
    pub fn report_error(&self, error: Error) {
        let mut stream = self.0.stream.lock().expect("stream lock");
        let OpenStream { error_callback, .. } = stream
            .as_mut()
            .expect("the app built no output stream on the simulated device");
        assert_no_alloc::assert_no_alloc(|| error_callback(error));
    }
}

fn instant_at(frames: u64, sample_rate: u32) -> StreamInstant {
    let duration = Duration::from_secs_f64(frames as f64 / f64::from(sample_rate));
    StreamInstant::new(duration.as_secs(), duration.subsec_nanos())
}

impl PartialEq for SimulatedDevice {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for SimulatedDevice {}

impl Hash for SimulatedDevice {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.0).hash(state);
    }
}

impl fmt::Debug for SimulatedDevice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SimulatedDevice")
    }
}

impl fmt::Display for SimulatedDevice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.name)
    }
}

impl SimulatedDevice {
    fn output_config_range(&self) -> SupportedStreamConfigRange {
        SupportedStreamConfigRange::new(
            self.0.channels,
            *self.0.sample_rates.start(),
            *self.0.sample_rates.end(),
            SupportedBufferSize::Range {
                min: *self.0.buffer_frames.start(),
                max: *self.0.buffer_frames.end(),
            },
            self.0.sample_format,
        )
    }
}

impl DeviceTrait for SimulatedDevice {
    type SupportedInputConfigs = std::iter::Empty<SupportedStreamConfigRange>;
    type SupportedOutputConfigs = std::iter::Once<SupportedStreamConfigRange>;
    type Stream = SimulatedStream;

    fn description(&self) -> Result<DeviceDescription, Error> {
        Ok(DeviceDescriptionBuilder::new(self.0.name.clone()).build())
    }

    fn id(&self) -> Result<DeviceId, Error> {
        Err(Error::new(ErrorKind::UnsupportedOperation))
    }

    fn supported_input_configs(&self) -> Result<Self::SupportedInputConfigs, Error> {
        Ok(std::iter::empty())
    }

    fn supported_output_configs(&self) -> Result<Self::SupportedOutputConfigs, Error> {
        Ok(std::iter::once(self.output_config_range()))
    }

    fn default_input_config(&self) -> Result<SupportedStreamConfig, Error> {
        Err(Error::new(ErrorKind::UnsupportedConfig))
    }

    fn default_output_config(&self) -> Result<SupportedStreamConfig, Error> {
        Ok(self
            .output_config_range()
            .with_sample_rate(*self.0.sample_rates.start()))
    }

    fn build_input_stream_raw<D, E>(
        &self,
        _: StreamConfig,
        _: SampleFormat,
        _: D,
        _: E,
        _: Option<Duration>,
    ) -> Result<Self::Stream, Error>
    where
        D: FnMut(&Data, &InputCallbackInfo) + Send + 'static,
        E: FnMut(Error) + Send + 'static,
    {
        Err(Error::new(ErrorKind::UnsupportedConfig))
    }

    fn build_output_stream_raw<D, E>(
        &self,
        config: StreamConfig,
        sample_format: SampleFormat,
        data_callback: D,
        error_callback: E,
        _: Option<Duration>,
    ) -> Result<Self::Stream, Error>
    where
        D: FnMut(&mut Data, &OutputCallbackInfo) + Send + 'static,
        E: FnMut(Error) + Send + 'static,
    {
        let buffer_frames = match config.buffer_size {
            cpal::BufferSize::Default => Some(*self.0.buffer_frames.start()),
            cpal::BufferSize::Fixed(frames) => {
                Some(frames).filter(|frames| self.0.buffer_frames.contains(frames))
            }
        };
        let supported = config.channels == self.0.channels
            && self.0.sample_rates.contains(&config.sample_rate)
            && sample_format == self.0.sample_format;
        let Some(buffer_frames) = buffer_frames.filter(|_| supported) else {
            return Err(Error::new(ErrorKind::UnsupportedConfig));
        };
        let generation = self.0.streams_built.fetch_add(1, Ordering::SeqCst) + 1;
        *self.0.stream.lock().expect("stream lock") = Some(OpenStream {
            callback: Box::new(data_callback),
            error_callback: Box::new(error_callback),
            buffer_frames: buffer_frames as usize,
            sample_rate: config.sample_rate,
            generation,
        });
        self.0.playing.store(false, Ordering::SeqCst);
        Ok(SimulatedStream {
            device: self.clone(),
            generation,
        })
    }
}

/// The stream the app holds; dropping it removes its callback, unless a later stream
/// built on the device has replaced it already.
pub struct SimulatedStream {
    device: SimulatedDevice,
    generation: u64,
}

impl SimulatedStream {
    /// Runs `change` on the device if this stream is still the device's stream.
    fn if_current(&self, change: impl FnOnce(&Shared, &mut Option<OpenStream>)) {
        let shared = &self.device.0;
        if let Ok(mut stream) = shared.stream.lock()
            && stream
                .as_ref()
                .is_some_and(|stream| stream.generation == self.generation)
        {
            change(shared, &mut stream);
        }
    }
}

impl StreamTrait for SimulatedStream {
    fn play(&self) -> Result<(), Error> {
        self.if_current(|shared, _| shared.playing.store(true, Ordering::SeqCst));
        Ok(())
    }

    fn pause(&self) -> Result<(), Error> {
        self.if_current(|shared, _| shared.playing.store(false, Ordering::SeqCst));
        Ok(())
    }

    fn now(&self) -> StreamInstant {
        let shared = &self.device.0;
        let rate = shared
            .stream
            .lock()
            .expect("stream lock")
            .as_ref()
            .map_or(*shared.sample_rates.start(), |stream| stream.sample_rate);
        instant_at(
            *shared.frames_rendered.lock().expect("frame count lock")
                + *shared.frames_since_buffer.lock().expect("clock lock"),
            rate,
        )
    }

    fn buffer_size(&self) -> Result<FrameCount, Error> {
        let stream = self.device.0.stream.lock().expect("stream lock");
        let frames = stream.as_ref().map_or(0, |stream| stream.buffer_frames);
        Ok(frames as FrameCount)
    }
}

impl Drop for SimulatedStream {
    fn drop(&mut self) {
        self.if_current(|shared, stream| {
            shared.playing.store(false, Ordering::SeqCst);
            *stream = None;
        });
    }
}

#[derive(Clone)]
struct SimulatedHost(Vec<SimulatedDevice>);

impl HostTrait for SimulatedHost {
    type Device = SimulatedDevice;
    type Devices = std::vec::IntoIter<SimulatedDevice>;

    fn is_available() -> bool {
        true
    }

    fn devices(&self) -> Result<Self::Devices, Error> {
        Ok(self.0.clone().into_iter())
    }

    fn default_input_device(&self) -> Option<Self::Device> {
        None
    }

    fn default_output_device(&self) -> Option<Self::Device> {
        self.0.first().cloned()
    }
}
