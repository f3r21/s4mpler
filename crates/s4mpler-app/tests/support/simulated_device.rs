//! A cpal output device that renders only when a test asks, and keeps what it played.
//!
//! The app opens it like any device through the custom cpal host from [`SimulatedDevice::host`].
//! It offers one configuration: stereo `f32` at 48 kHz in buffers of [`BUFFER_FRAMES`].

use std::{
    fmt,
    hash::{Hash, Hasher},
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

/// Frames per buffer the simulated device asks for.
pub const BUFFER_FRAMES: usize = 128;
const BUFFER_FRAME_COUNT: FrameCount = BUFFER_FRAMES as FrameCount;
const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u16 = 2;

type OutputCallback = Box<dyn FnMut(&mut Data, &OutputCallbackInfo) + Send>;

#[derive(Default)]
struct Shared {
    callback: Mutex<Option<OutputCallback>>,
    playing: AtomicBool,
    frames_rendered: Mutex<u64>,
}

/// The simulated output device. Clones share the same device.
#[derive(Clone, Default)]
pub struct SimulatedDevice(Arc<Shared>);

impl SimulatedDevice {
    pub fn new() -> Self {
        Self::default()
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
        let mut callback = self.0.callback.lock().expect("callback lock");
        let callback = callback
            .as_mut()
            .expect("the app built no output stream on the simulated device");

        let mut samples = vec![0.0_f32; BUFFER_FRAMES * usize::from(CHANNELS)];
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
        let now = instant_at(*frames_rendered);
        let timestamp = OutputStreamTimestamp {
            callback: now,
            playback: now,
        };
        callback(&mut data, &OutputCallbackInfo::new(timestamp));
        *frames_rendered += BUFFER_FRAMES as u64;

        samples.as_chunks::<2>().0.to_vec()
    }
}

fn instant_at(frames: u64) -> StreamInstant {
    let duration = Duration::from_secs_f64(frames as f64 / f64::from(SAMPLE_RATE));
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

fn output_config_range() -> SupportedStreamConfigRange {
    SupportedStreamConfigRange::new(
        CHANNELS,
        SAMPLE_RATE,
        SAMPLE_RATE,
        SupportedBufferSize::Range {
            min: BUFFER_FRAME_COUNT,
            max: BUFFER_FRAME_COUNT,
        },
        SampleFormat::F32,
    )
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
        Ok(std::iter::once(output_config_range()))
    }

    fn default_input_config(&self) -> Result<SupportedStreamConfig, Error> {
        Err(Error::new(ErrorKind::UnsupportedConfig))
    }

    fn default_output_config(&self) -> Result<SupportedStreamConfig, Error> {
        Ok(output_config_range().with_sample_rate(SAMPLE_RATE))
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
        let supported = config.channels == CHANNELS
            && config.sample_rate == SAMPLE_RATE
            && sample_format == SampleFormat::F32
            && matches!(
                config.buffer_size,
                cpal::BufferSize::Default | cpal::BufferSize::Fixed(BUFFER_FRAME_COUNT)
            );
        if !supported {
            return Err(Error::new(ErrorKind::UnsupportedConfig));
        }
        *self.0.callback.lock().expect("callback lock") = Some(Box::new(data_callback));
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
        instant_at(*self.0.0.frames_rendered.lock().expect("frame count lock"))
    }

    fn buffer_size(&self) -> Result<FrameCount, Error> {
        Ok(BUFFER_FRAME_COUNT)
    }
}

impl Drop for SimulatedStream {
    fn drop(&mut self) {
        self.0.0.playing.store(false, Ordering::SeqCst);
        if let Ok(mut callback) = self.0.0.callback.lock() {
            *callback = None;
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
