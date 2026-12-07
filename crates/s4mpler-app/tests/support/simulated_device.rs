//! A cpal output device that renders only when a test asks, and keeps what it played.
//!
//! The app opens it like any device through the custom cpal host from [`SimulatedDevice::host`].
//! It offers stereo `f32` at one sample rate and a range of buffer sizes: by default
//! 48 kHz in buffers of [`BUFFER_FRAMES`], or what [`SimulatedDevice::offering`] sets.

use std::{
    fmt,
    hash::{Hash, Hasher},
    ops::RangeInclusive,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use cpal::{
    Data, DeviceDescription, DeviceDescriptionBuilder, DeviceId, Error, ErrorKind, FrameCount,
    InputCallbackInfo, OutputCallbackInfo, OutputStreamTimestamp, SampleFormat, StreamConfig,
    StreamInstant, SupportedBufferSize, SupportedStreamConfig, SupportedStreamConfigRange,
    platform::CustomHost,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

/// Frames per buffer the default simulated device asks for.
pub const BUFFER_FRAMES: usize = 128;
const BUFFER_FRAME_COUNT: FrameCount = BUFFER_FRAMES as FrameCount;
const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u16 = 2;

type OutputCallback = Box<dyn FnMut(&mut Data, &OutputCallbackInfo) + Send>;

/// The output stream built on the device: its callback and its frames per buffer.
struct OpenStream {
    callback: OutputCallback,
    buffer_frames: usize,
}

struct Shared {
    sample_rate: u32,
    /// Buffer sizes the device accepts; the first is its default.
    buffer_frames: RangeInclusive<FrameCount>,
    stream: Mutex<Option<OpenStream>>,
    playing: AtomicBool,
    frames_rendered: Mutex<u64>,
}

/// The simulated output device. Clones share the same device.
#[derive(Clone)]
pub struct SimulatedDevice(Arc<Shared>);

impl SimulatedDevice {
    /// A device offering 48 kHz in buffers of [`BUFFER_FRAMES`].
    pub fn new() -> Self {
        Self::offering(SAMPLE_RATE, BUFFER_FRAME_COUNT..=BUFFER_FRAME_COUNT)
    }

    /// A device offering only `sample_rate` and buffers of `buffer_frames`, whose
    /// default buffer is the smallest of them.
    pub fn offering(sample_rate: u32, buffer_frames: RangeInclusive<FrameCount>) -> Self {
        Self(Arc::new(Shared {
            sample_rate,
            buffer_frames,
            stream: Mutex::new(None),
            playing: AtomicBool::new(false),
            frames_rendered: Mutex::new(0),
        }))
    }

    /// A cpal host whose only device, and default output device, is this one.
    pub fn host(&self) -> cpal::Host {
        cpal::Host::from(CustomHost::from_host(SimulatedHost(self.clone())))
    }

    /// Asks the app's stream for one buffer, as the device's audio thread would,
    /// and returns the frames it played.
    ///
    /// # Panics
    ///
    /// If no stream was built on the device or the stream isn't playing.
    pub fn render_buffer(&self) -> Vec<[f32; 2]> {
        assert!(
            self.0.playing.load(Ordering::SeqCst),
            "the app's output stream isn't playing"
        );
        let mut stream = self.0.stream.lock().expect("stream lock");
        let OpenStream {
            callback,
            buffer_frames,
        } = stream
            .as_mut()
            .expect("the app built no output stream on the simulated device");
        let buffer_frames = *buffer_frames;

        let mut samples = vec![0.0_f32; buffer_frames * usize::from(CHANNELS)];
        // SAFETY: `samples` holds `samples.len()` initialised f32 values, outlives `data`,
        // and is not accessed while `data` exists.
        let mut data = unsafe {
            Data::from_parts(
                samples.as_mut_ptr().cast(),
                samples.len(),
                SampleFormat::F32,
            )
        };
        let mut frames_rendered = self.0.frames_rendered.lock().expect("frame count lock");
        let now = instant_at(*frames_rendered, self.0.sample_rate);
        let timestamp = OutputStreamTimestamp {
            callback: now,
            playback: now,
        };
        callback(&mut data, &OutputCallbackInfo::new(timestamp));
        *frames_rendered += buffer_frames as u64;

        samples.as_chunks::<2>().0.to_vec()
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
        f.write_str("Simulated output")
    }
}

impl SimulatedDevice {
    fn output_config_range(&self) -> SupportedStreamConfigRange {
        SupportedStreamConfigRange::new(
            CHANNELS,
            self.0.sample_rate,
            self.0.sample_rate,
            SupportedBufferSize::Range {
                min: *self.0.buffer_frames.start(),
                max: *self.0.buffer_frames.end(),
            },
            SampleFormat::F32,
        )
    }
}

impl DeviceTrait for SimulatedDevice {
    type SupportedInputConfigs = std::iter::Empty<SupportedStreamConfigRange>;
    type SupportedOutputConfigs = std::iter::Once<SupportedStreamConfigRange>;
    type Stream = SimulatedStream;

    fn description(&self) -> Result<DeviceDescription, Error> {
        Ok(DeviceDescriptionBuilder::new("Simulated output").build())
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
            .with_sample_rate(self.0.sample_rate))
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
        _: E,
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
        let supported = config.channels == CHANNELS
            && config.sample_rate == self.0.sample_rate
            && sample_format == SampleFormat::F32;
        let Some(buffer_frames) = buffer_frames.filter(|_| supported) else {
            return Err(Error::new(ErrorKind::UnsupportedConfig));
        };
        *self.0.stream.lock().expect("stream lock") = Some(OpenStream {
            callback: Box::new(data_callback),
            buffer_frames: buffer_frames as usize,
        });
        Ok(SimulatedStream(self.clone()))
    }
}

/// The stream the app holds; dropping it removes the callback.
pub struct SimulatedStream(SimulatedDevice);

impl StreamTrait for SimulatedStream {
    fn play(&self) -> Result<(), Error> {
        self.0.0.playing.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn pause(&self) -> Result<(), Error> {
        self.0.0.playing.store(false, Ordering::SeqCst);
        Ok(())
    }

    fn now(&self) -> StreamInstant {
        let device = &self.0.0;
        instant_at(
            *device.frames_rendered.lock().expect("frame count lock"),
            device.sample_rate,
        )
    }

    fn buffer_size(&self) -> Result<FrameCount, Error> {
        let stream = self.0.0.stream.lock().expect("stream lock");
        let frames = stream.as_ref().map_or(0, |stream| stream.buffer_frames);
        Ok(frames as FrameCount)
    }
}

impl Drop for SimulatedStream {
    fn drop(&mut self) {
        self.0.0.playing.store(false, Ordering::SeqCst);
        if let Ok(mut stream) = self.0.0.stream.lock() {
            *stream = None;
        }
    }
}

#[derive(Clone)]
struct SimulatedHost(SimulatedDevice);

impl HostTrait for SimulatedHost {
    type Device = SimulatedDevice;
    type Devices = std::iter::Once<SimulatedDevice>;

    fn is_available() -> bool {
        true
    }

    fn devices(&self) -> Result<Self::Devices, Error> {
        Ok(std::iter::once(self.0.clone()))
    }

    fn default_input_device(&self) -> Option<Self::Device> {
        None
    }

    fn default_output_device(&self) -> Option<Self::Device> {
        Some(self.0.clone())
    }
}
